//! Pushes and pulls of objects: the shortest list of them in one zone that gives the player
//! something new to do, or a new way out of the zone.
//!
//! The search uses a small grid of the zone, with a flood fill for each layout of the
//! objects. The goals and the ways of the whole game are looked up only for a layout that
//! opens new cells, or that changes a cell that a script looks at.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};

use da_engine::{Heading, OBJECT_LAYER, Position, Trigger, ZoneState};
use da_formats::action::{Action, Command};
use da_formats::opcode::{conditions as c, instructions as i};
use da_formats::zone_extras::hotspot_kind;

use crate::goals::{Key, trigger_cells, zone_goals};
use crate::route::{Atlas, FLOOR_LAYER, HEADINGS, Move, Node, Routes, Spot};

/// The search looks at this many layouts of one zone at most: first in a quick search of
/// all zones, then in a deep one.
pub const QUICK: usize = 30_000;
pub const DEEP: usize = 300_000;
/// A hotspot of this kind does not stop the hero from following the object.
const KIND_TO_ENTER: u32 = 12;

/// The moves of the pushes.
pub struct Shove {
    pub way: Vec<(Spot, Move)>,
    /// Where the hero is after the last move.
    pub end: Spot,
    pub key: Key,
    /// After a push that fills more of a pattern: the count of each pattern.
    pub filled: Filled,
}

/// For each script with a pattern (by its number in the zone), the number of its cells
/// that have their tile.
pub type Filled = BTreeMap<usize, usize>;

/// Cells of a zone: one bit for each, in rows.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Bits([u32; Self::ROWS]);

impl Bits {
    /// More than the rows and the columns of the largest zone (18).
    const ROWS: usize = 24;
    const NONE: Self = Self([0; Self::ROWS]);

    fn of(width: usize, cells: impl IntoIterator<Item = usize>) -> Self {
        let mut bits = Self::NONE;
        for cell in cells {
            bits.0[cell / width] |= 1 << (cell % width);
        }
        bits
    }

    fn all(width: usize, cells: &[bool]) -> Self {
        let set = cells.iter().enumerate().filter(|(_, is)| **is);
        Self::of(width, set.map(|(cell, _)| cell))
    }

    const fn has(&self, width: usize, cell: usize) -> bool {
        self.0[cell / width] & (1 << (cell % width)) != 0
    }

    fn first(&self, width: usize) -> Option<usize> {
        let row = self.0.iter().position(|&bits| bits != 0)?;
        Some(row * width + self.0[row].trailing_zeros() as usize)
    }

    fn is_empty(&self) -> bool {
        *self == Self::NONE
    }

    fn and(&self, other: &Self) -> Self {
        Self(std::array::from_fn(|row| self.0[row] & other.0[row]))
    }

    fn or(&self, other: &Self) -> Self {
        Self(std::array::from_fn(|row| self.0[row] | other.0[row]))
    }

    fn without(&self, other: &Self) -> Self {
        Self(std::array::from_fn(|row| self.0[row] & !other.0[row]))
    }

    /// These cells and the eight cells around each. The bits past the last column are no
    /// cells: all users look only at cells of the zone.
    fn wider(&self) -> Self {
        let wide = |row: usize| self.0[row] | self.0[row] << 1 | self.0[row] >> 1;
        Self(std::array::from_fn(|row| {
            let above = if row > 0 { wide(row - 1) } else { 0 };
            let below = if row + 1 < Self::ROWS {
                wide(row + 1)
            } else {
                0
            };
            above | wide(row) | below
        }))
    }

    /// The cells that these reach over cells of `through`. The way goes on only from cells
    /// of `open`.
    fn spread(&self, through: &Self, open: &Self) -> Self {
        let mut all = *self;
        loop {
            let before = all;
            for row in (0..Self::ROWS).chain((0..Self::ROWS).rev()) {
                let on = |row: usize| all.0[row] & open.0[row];
                let above = if row > 0 { on(row - 1) } else { 0 };
                let below = if row + 1 < Self::ROWS { on(row + 1) } else { 0 };
                let from = above | on(row) | below;
                all.0[row] |= (from | from << 1 | from >> 1) & through.0[row];
            }
            if all == before {
                return all;
            }
        }
    }
}

/// The cells of a zone without the objects that the hero can push.
struct Grid {
    width: usize,
    height: usize,
    /// The hero can stand there.
    free: Vec<bool>,
    /// The hero can go on from there: no door, no tunnel and no raft.
    open: Vec<bool>,
    floor: Vec<bool>,
    /// The hero follows a pushed object from there (`World::push`).
    follows: Vec<bool>,
    /// The hero can end a pull there: no hotspot takes him away.
    plain: Vec<bool>,
    /// A script looks at the object on the cell.
    watched: Vec<usize>,
    free_bits: Bits,
    open_bits: Bits,
}

/// The cells that the hero can reach, each with the cell before it.
struct Flood {
    before: Vec<Option<usize>>,
    start: usize,
}

struct Layout {
    /// The cells of the objects, in the order of the first layout.
    objects: Vec<u16>,
    hero: usize,
    before: Option<usize>,
    /// The cell of the hero at the push, and the push.
    push: Option<(usize, Move)>,
    pushes: usize,
}

impl Grid {
    fn new(atlas: &Atlas, zone: u16, state: &ZoneState) -> Self {
        let (width, height) = (state.zone.width, state.zone.height);
        let cells = || (0..height).flat_map(move |y| (0..width).map(move |x| Position { x, y }));
        let leaves = atlas.leaves_at(zone);
        let mut watched: Vec<usize> = atlas
            .actions(zone)
            .iter()
            .flat_map(|action| &action.conditions)
            .filter_map(|condition| {
                let (x, y) = match (condition.opcode, condition.arguments) {
                    (c::TILE_AT_IS, [_, x, y, layer, _])
                        if usize::try_from(layer).ok() == Some(OBJECT_LAYER) =>
                    {
                        (x, y)
                    }
                    _ => bumped_object(atlas, condition).map(|(x, y, _)| (x, y))?,
                };
                let cell = crate::route::position(x, y)?;
                (cell.x < width && cell.y < height).then_some(cell.y * width + cell.x)
            })
            .collect();
        watched.sort_unstable();
        watched.dedup();
        let mut grid = Self {
            free_bits: Bits::NONE,
            open_bits: Bits::NONE,
            width,
            height,
            free: cells()
                .map(|at| {
                    state
                        .tile(at, OBJECT_LAYER)
                        .is_none_or(|tile| atlas.pushable(tile) || atlas.walks_away(state, at))
                })
                .collect(),
            open: cells()
                .map(|at| {
                    !leaves.contains(&at)
                        && state
                            .hotspot_at(at)
                            .is_none_or(|hotspot| !Atlas::takes_away(hotspot.kind))
                })
                .collect(),
            floor: cells()
                .map(|at| state.tile(at, FLOOR_LAYER).is_some())
                .collect(),
            follows: cells()
                .map(|at| {
                    state
                        .hotspot_at(at)
                        .is_none_or(|hotspot| hotspot.kind == KIND_TO_ENTER)
                })
                .collect(),
            plain: cells()
                .map(|at| {
                    state.hotspot_at(at).is_none_or(|hotspot| {
                        hotspot.kind == KIND_TO_ENTER
                            || hotspot_kind::GIVES_ITEM.contains(&hotspot.kind)
                    })
                })
                .collect(),
            watched,
        };
        grid.free_bits = Bits::all(width, &grid.free);
        grid.open_bits = Bits::all(width, &grid.open);
        grid
    }

    /// The cells where a script starts.
    fn triggers(&self, atlas: &Atlas, zone: u16, map: Option<usize>) -> Vec<usize> {
        trigger_cells(atlas, zone, map)
            .into_iter()
            .filter(|at| at.x < self.width && at.y < self.height)
            .map(|at| self.index(at))
            .collect()
    }

    /// For each watched cell, whether an object came or went.
    fn changed(&self, taken: &[bool], taken_first: &[bool]) -> Vec<bool> {
        self.watched
            .iter()
            .map(|&cell| taken[cell] != taken_first[cell])
            .collect()
    }

    /// For each cell, whether `base` has a way to it.
    fn reached_by(&self, base: &Routes, zone: u16) -> Vec<bool> {
        (0..self.free.len())
            .map(|cell| base.node(zone, self.at(cell)).is_some())
            .collect()
    }

    fn at(&self, cell: usize) -> Position {
        Position {
            x: cell % self.width,
            y: cell / self.width,
        }
    }

    fn index(&self, at: Position) -> usize {
        at.y * self.width + at.x
    }

    fn next(&self, cell: usize, heading: Heading) -> Option<usize> {
        let at = heading.from(self.at(cell))?;
        (at.x < self.width && at.y < self.height).then(|| self.index(at))
    }

    fn flood(&self, taken: &[bool], start: usize) -> Flood {
        let mut before = vec![None; self.free.len()];
        before[start] = Some(start);
        let mut queue = VecDeque::from([start]);
        while let Some(cell) = queue.pop_front() {
            if !self.open[cell] && cell != start {
                continue;
            }
            for heading in HEADINGS {
                if let Some(next) = self.next(cell, heading)
                    && before[next].is_none()
                    && self.free[next]
                    && !taken[next]
                {
                    before[next] = Some(cell);
                    queue.push_back(next);
                }
            }
        }
        Flood { before, start }
    }

    fn objects(&self, objects: &[u16]) -> Bits {
        Bits::of(self.width, objects.iter().map(|&cell| usize::from(cell)))
    }

    /// The cells of [`Grid::flood`].
    fn reach(&self, taken: &Bits, start: usize) -> Bits {
        let start = Bits::of(self.width, [start]);
        start.spread(&self.free_bits.without(taken), &self.open_bits.or(&start))
    }

    /// The closed cells that are worth a push: items, doors, locks and the ways out over
    /// the edge.
    fn targets(
        &self,
        state: &ZoneState,
        triggers: &[usize],
        taken: &[bool],
        in_base: &[bool],
    ) -> BTreeSet<usize> {
        (0..self.free.len())
            .filter(|&cell| !self.opened(cell, taken, |cell| in_base[cell]))
            .filter(|&cell| {
                let Position { x, y } = self.at(cell);
                let edge = x == 0 || y == 0 || x + 1 == self.width || y + 1 == self.height;
                (edge && self.free[cell])
                    || triggers.contains(&cell)
                    || state
                        .hotspots
                        .iter()
                        .any(|hotspot| (usize::from(hotspot.x), usize::from(hotspot.y)) == (x, y))
            })
            .collect()
    }

    /// The hero can stand on the cell, or next to it with no object on it.
    fn opened(&self, cell: usize, taken: &[bool], reached: impl Fn(usize) -> bool) -> bool {
        !taken[cell] && self.near(cell, reached)
    }

    /// The hero can stand on the cell or next to it.
    fn near(&self, cell: usize, reached: impl Fn(usize) -> bool) -> bool {
        reached(cell)
            || HEADINGS
                .into_iter()
                .filter_map(|heading| self.next(cell, heading))
                .any(reached)
    }

    /// The least number of objects between the hero and a cell of `ends`.
    fn objects_in_way(&self, ends: &Bits, layout: &Layout) -> usize {
        let objects = self.free_bits.and(&self.objects(&layout.objects));
        let ground = self.free_bits.without(&objects);
        let start = Bits::of(self.width, [layout.hero]);
        let open = self.open_bits.or(&start);
        let mut all = start;
        for count in 0..=layout.objects.len() {
            all = all.spread(&ground, &open);
            if !all.and(ends).is_empty() {
                return count;
            }
            let next = all.or(&all.and(&open).wider().and(&objects));
            if next == all {
                break;
            }
            all = next;
        }
        self.free.len()
    }

    fn taken(&self, objects: &[u16]) -> Vec<bool> {
        let mut taken = vec![false; self.free.len()];
        for &object in objects {
            taken[usize::from(object)] = true;
        }
        taken
    }

    /// The walk to `cell`, each step with the cell where it starts.
    fn walk(&self, flood: &Flood, cell: usize) -> Vec<(usize, Move)> {
        let mut way = Vec::new();
        let mut at = cell;
        while at != flood.start {
            let Some(before) = flood.before[at] else {
                break;
            };
            let heading = HEADINGS
                .into_iter()
                .find(|&heading| self.next(before, heading) == Some(at));
            way.extend(heading.map(|heading| (before, Move::Walk(heading))));
            at = before;
        }
        way.reverse();
        way
    }

    /// The layouts after one push or one pull.
    /// `movable`: for each object, whether the search moves it.
    fn next_layouts(
        &self,
        objects: &[u16],
        movable: &[bool],
        taken: &[bool],
        reach: &Bits,
        from: usize,
    ) -> Vec<Layout> {
        let empty = |cell: usize| self.floor[cell] && self.free[cell] && !taken[cell];
        let mut next = Vec::new();
        for (number, &object) in objects.iter().enumerate() {
            if !movable[number] {
                continue;
            }
            let object = usize::from(object);
            for &heading in &HEADINGS[..4] {
                let opposite = Heading::new(-heading.dx, -heading.dy);
                let (Some(ahead), behind) =
                    (self.next(object, heading), self.next(object, opposite))
                else {
                    continue;
                };
                let mut add = |stand: usize, to: usize, hero: usize, step: Move| {
                    if !reach.has(self.width, stand) {
                        return;
                    }
                    let mut after = objects.to_vec();
                    after[number] = u16::try_from(to).unwrap_or(u16::MAX);
                    next.push(Layout {
                        objects: after,
                        hero,
                        before: Some(from),
                        push: Some((stand, step)),
                        pushes: 0,
                    });
                };
                if let Some(behind) = behind
                    && empty(ahead)
                {
                    let hero = if self.follows[object] { object } else { behind };
                    add(behind, ahead, hero, Move::Push(heading));
                }
                if let Some(target) = self.next(ahead, heading)
                    && empty(target)
                    && self.plain[target]
                    && !taken[ahead]
                {
                    add(ahead, ahead, target, Move::Pull(heading));
                }
            }
        }
        next
    }
}

/// Whether the zone has an object that the hero can push.
pub fn has_objects(atlas: &Atlas, zone: u16) -> bool {
    atlas
        .zone(zone)
        .is_some_and(|state| !objects(atlas, state).is_empty())
}

pub fn objects(atlas: &Atlas, state: &ZoneState) -> Vec<Position> {
    let zone = &state.zone;
    (0..zone.height)
        .flat_map(|y| (0..zone.width).map(move |x| Position { x, y }))
        .filter(|&at| {
            state
                .tile(at, OBJECT_LAYER)
                .is_some_and(|tile| atlas.pushable(tile))
        })
        .collect()
}

/// Looks for pushes in `zone`. `base` are the routes of the world as it is, `known` the
/// goals that they reach, and `allow` tells whether a goal is worth a try.
pub fn find(
    atlas: &mut Atlas,
    base: &Routes,
    known: &HashSet<Key>,
    zone: u16,
    most: usize,
    best: &Filled,
    allow: impl Fn(Key) -> bool,
) -> Option<Shove> {
    let original = atlas.zone(zone)?.clone();
    let mut entries: Vec<(usize, Node)> = base
        .nodes()
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, node)| node.spot.zone == zone)
        .collect();
    entries.sort_by_key(|(_, node)| node.cost);
    let mut covered: HashSet<Position> = HashSet::new();
    let mut result = None;
    for (index, entry) in entries {
        if covered.contains(&entry.spot.at) {
            continue;
        }
        let local = atlas.routes_in_zone(base, entry, entry.spot.at);
        covered.extend(
            local
                .nodes()
                .iter()
                .filter(|node| node.spot.zone == zone)
                .map(|node| node.spot.at),
        );
        let search = Search {
            base,
            known,
            entry,
            original: &original,
            best,
        };
        let near = (most >= DEEP).then_some(Mode {
            near: Some(NEAR_TARGET),
            only_filled: false,
            only_wanted: false,
            only_one: None,
            most: NEAR_MOST,
        });
        // A long way for one rock, as at the frozen lake of zone 329.
        let wanted = atlas.world.yoda.is_some().then_some(Mode {
            near: None,
            only_filled: true,
            only_wanted: true,
            only_one: None,
            most,
        });
        // A long way for one of many rocks, as to the crack in the wall of zone 130.
        let one = (0..ONE_OF).map(|rank| Mode {
            near: None,
            only_filled: false,
            only_wanted: false,
            only_one: Some(rank),
            most,
        });
        let modes = [true, false].map(|only_filled| Mode {
            near: None,
            only_filled,
            only_wanted: false,
            only_one: None,
            most,
        });
        for mode in wanted.into_iter().chain(modes).chain(one).chain(near) {
            result = from_entry(atlas, &search, &allow, mode);
            atlas.replace(zone, original.clone());
            if result.is_some() {
                break;
            }
        }
        if let Some(shove) = &mut result {
            let mut way = base.way(index);
            way.append(&mut shove.way);
            shove.way = way;
            break;
        }
    }
    result
}

/// The price of an object in the way, in pushes.
const PER_OBJECT: usize = 4;

/// When the deep search finds nothing, a second one moves only the objects this near to
/// a target: in a maze of rocks, the far rocks only make the search slower. It has few
/// objects, so it needs fewer layouts.
const NEAR_TARGET: usize = 3;
const NEAR_MOST: usize = 200_000;

/// How many objects the search tries alone for the cell of a bump, the nearest first.
const ONE_OF: usize = 4;

/// The tiles that a script wants on cells of the object layer ("tile at is"), for each
/// enabled script that looks at a tile of an object that the hero can push, on two cells
/// or more. For one cell, the goal of the script shows when the tile is there; a part of
/// such a pattern is no progress, as a rock back on a teleporter.
struct Patterns {
    wanted: Vec<(usize, Vec<(usize, u16)>)>,
    /// The cells where a script waits for a bump on an object that is not there. They only
    /// show the way to the search: the script itself is the goal.
    bumped: Vec<(usize, u16)>,
}

/// The cell and the tile of a bump on an object that the hero of Yoda Stories can push: a
/// rock in the right place, as on the soft snow of zone 158.
fn bumped_object(atlas: &Atlas, condition: &Command) -> Option<(i16, i16, u16)> {
    let [x, y, tile, ..] = condition.arguments;
    let tile = u16::try_from(tile).ok()?;
    (atlas.world.yoda.is_some() && condition.opcode == c::BUMP_INTO && atlas.pushable(tile))
        .then_some((x, y, tile))
}

impl Patterns {
    fn new(
        atlas: &Atlas,
        (zone, map): (u16, Option<usize>),
        grid: &Grid,
        state: &ZoneState,
        tiles: &[Option<u16>],
    ) -> Self {
        let pushed = |tile: u16| tiles.contains(&Some(tile));
        // Pushes do not change the random value of the zone (the combination of a lock) or
        // the floor and the roof (zone 26 puts a tile that stops its rock scripts).
        let fixed = |condition: &&Command| {
            (c::RANDOM_ROLLED..=c::RANDOM_BELOW).contains(&condition.opcode)
                || [
                    c::SECTOR_COUNTER_IS,
                    c::SECTOR_COUNTER_BELOW,
                    c::SECTOR_COUNTER_ABOVE,
                ]
                .contains(&condition.opcode)
                || (condition.opcode == c::TILE_AT_IS
                    && usize::try_from(condition.arguments[3]).ok() != Some(OBJECT_LAYER))
        };
        let fixed_fits = |action: &Action| {
            let fixed = Action {
                conditions: action.conditions.iter().filter(fixed).cloned().collect(),
                instructions: Vec::new(),
            };
            atlas.can_run(&fixed, &Trigger::default(), zone, map)
        };
        // One object on one cell is a pattern when its script keeps the result in a counter,
        // as at the generator of zone 125.
        let is_yoda = atlas.world.yoda.is_some();
        let counts = |action: &Action| {
            is_yoda
                && action.instructions.iter().any(|instruction| {
                    [
                        i::SET_COUNTER,
                        i::SET_SECTOR_COUNTER,
                        i::ADD_TO_SECTOR_COUNTER,
                    ]
                    .contains(&instruction.opcode)
                })
        };
        let wanted = atlas
            .actions(zone)
            .iter()
            .enumerate()
            .zip(&state.actions_enabled)
            .filter(|((_, action), enabled)| **enabled && fixed_fits(action))
            .map(|((index, action), _)| {
                let pattern = action
                    .conditions
                    .iter()
                    .filter(|condition| condition.opcode == c::TILE_AT_IS)
                    .filter_map(|condition| {
                        let [tile, x, y, layer, _] = condition.arguments;
                        let at = crate::route::position(x, y)?;
                        let fits = usize::try_from(layer).ok() == Some(OBJECT_LAYER)
                            && at.x < grid.width
                            && at.y < grid.height;
                        fits.then_some((grid.index(at), u16::try_from(tile).ok()?))
                    })
                    .collect::<Vec<_>>();
                (index, pattern, counts(action))
            })
            .filter(|(_, pattern, counts)| {
                (pattern.len() > 1 || *counts) && pattern.iter().any(|&(_, tile)| pushed(tile))
            })
            .map(|(index, pattern, _)| (index, pattern))
            .collect();
        let bumped = atlas
            .actions(zone)
            .iter()
            .zip(&state.actions_enabled)
            .filter(|(action, enabled)| **enabled && fixed_fits(action))
            .flat_map(|(action, _)| &action.conditions)
            .filter_map(|condition| {
                let (x, y, tile) = bumped_object(atlas, condition)?;
                let at = crate::route::position(x, y)?;
                let fits = at.x < grid.width
                    && at.y < grid.height
                    && state.tile(at, OBJECT_LAYER) != Some(tile);
                fits.then_some((grid.index(at), tile))
            })
            .collect();
        Self { wanted, bumped }
    }

    /// Only an object that a pattern wants stays movable.
    /// Takes the objects out of `movable` that `mode` does not want. `None`: the object that
    /// it wants is not there.
    fn narrow(
        &self,
        movable: &mut [bool],
        grid: &Grid,
        objects: &[u16],
        tiles: &[Option<u16>],
        mode: Mode,
    ) -> Option<()> {
        if mode.only_wanted {
            self.keep_wanted(movable, tiles);
        }
        if let Some(rank) = mode.only_one {
            let only = self.for_bump(grid, objects, tiles, rank)?;
            for (object, moves) in movable.iter_mut().enumerate() {
                *moves &= object == only;
            }
        }
        Some(())
    }

    fn keep_wanted(&self, movable: &mut [bool], tiles: &[Option<u16>]) {
        let is_wanted = |object: Option<u16>| {
            self.wanted
                .iter()
                .flat_map(|(_, pattern)| pattern)
                .any(|&(_, tile)| Some(tile) == object)
        };
        for (moves, &tile) in movable.iter_mut().zip(tiles) {
            *moves &= is_wanted(tile);
        }
    }

    /// The object with this rank by its distance to a cell where a script waits for a bump
    /// on it.
    fn for_bump(
        &self,
        grid: &Grid,
        objects: &[u16],
        tiles: &[Option<u16>],
        rank: usize,
    ) -> Option<usize> {
        let mut distances: Vec<(usize, usize)> = objects
            .iter()
            .zip(tiles)
            .enumerate()
            .filter_map(|(index, (&object, &tile))| {
                let at = grid.at(usize::from(object));
                self.bumped
                    .iter()
                    .filter(|&&(_, wanted)| Some(wanted) == tile)
                    .map(|&(cell, _)| {
                        let to = grid.at(cell);
                        at.x.abs_diff(to.x) + at.y.abs_diff(to.y)
                    })
                    .min()
                    .map(|distance| (distance, index))
            })
            .collect();
        distances.sort_unstable();
        distances.get(rank).map(|&(_, index)| index)
    }

    /// A pattern step must fill more than the player ever did: other pushes can take the
    /// objects away again.
    fn to_beat(mut first: Filled, best: &Filled) -> Filled {
        for (index, count) in best {
            first
                .entry(*index)
                .and_modify(|first| *first = (*first).max(*count));
        }
        first
    }

    fn all_full(&self, counts: &Filled) -> bool {
        self.wanted.iter().all(|(index, pattern)| {
            counts
                .get(index)
                .is_some_and(|&count| count >= pattern.len())
        })
    }

    fn done(&self, has: impl Fn(usize, u16) -> bool) -> Filled {
        self.wanted
            .iter()
            .map(|(index, pattern)| {
                let count = pattern
                    .iter()
                    .filter(|&&(cell, tile)| has(cell, tile))
                    .count();
                (*index, count)
            })
            .collect()
    }

    /// The count of each pattern with the objects at `places`: a tile of the zone that is
    /// not an object counts too.
    fn count(
        &self,
        grid: &Grid,
        original: &ZoneState,
        taken_first: &[bool],
        places: &Places,
    ) -> Filled {
        self.done(|cell, tile| {
            let fixed =
                !taken_first[cell] && original.tile(grid.at(cell), OBJECT_LAYER) == Some(tile);
            fixed || u16::try_from(cell).is_ok_and(|cell| places.contains(&(cell, Some(tile))))
        })
    }

    /// The steps that the objects must go at least to fill the nearest pattern.
    fn distance(&self, grid: &Grid, objects: &[u16], tiles: &[Option<u16>]) -> Option<usize> {
        self.wanted
            .iter()
            .map(|(_, pattern)| pattern.as_slice())
            .chain(self.bumped.chunks(1))
            .filter_map(|pattern| {
                pattern.iter().try_fold(0, |sum, &(cell, tile)| {
                    let to = grid.at(cell);
                    let nearest = objects
                        .iter()
                        .zip(tiles)
                        .filter(|(_, object_tile)| **object_tile == Some(tile))
                        .map(|(&object, _)| {
                            let at = grid.at(usize::from(object));
                            at.x.abs_diff(to.x) + at.y.abs_diff(to.y)
                        })
                        .min();
                    // A tile that no object has is a part of the zone.
                    Some(sum + nearest.unwrap_or(0))
                })
            })
            .min()
    }
}

/// The objects of a layout, sorted: their cells and tiles.
type Places = Vec<(u16, Option<u16>)>;

/// Where the zone of a search starts: the hero comes in at `entry`.
struct Search<'a> {
    base: &'a Routes,
    known: &'a HashSet<Key>,
    entry: Node,
    original: &'a ZoneState,
    best: &'a Filled,
}

impl Search<'_> {
    /// Whether the zone with the objects at `places` and the hero at `hero` has a goal or
    /// a way out that it did not have.
    fn is_new(
        &self,
        atlas: &mut Atlas,
        grid: &Grid,
        (first, places): (&[u16], &Places),
        hero: usize,
        allow: &impl Fn(Key) -> bool,
    ) -> bool {
        let zone = self.entry.spot.zone;
        let mut state = self.original.clone();
        for &cell in first {
            state.set_tile(grid.at(usize::from(cell)), OBJECT_LAYER, None);
        }
        for &(cell, tile) in places {
            state.set_tile(grid.at(usize::from(cell)), OBJECT_LAYER, tile);
        }
        atlas.replace(zone, state);
        let local = atlas.routes_in_zone(self.base, self.entry, grid.at(hero));
        let new_way = || {
            local.nodes().iter().any(|node| {
                node.spot.zone != zone && self.base.node(node.spot.zone, node.spot.at).is_none()
            })
        };
        zone_goals(atlas, &local, zone)
            .iter()
            .any(|goal| !self.known.contains(&goal.key) && allow(goal.key))
            || new_way()
    }
}

/// How a search looks.
#[derive(Clone, Copy)]
struct Mode {
    /// When it is given, the search moves only the objects at most this far from a target
    /// that is not on the edge.
    near: Option<usize>,
    /// The search takes only a layout that fills more of a pattern: other new goals can
    /// take the objects from their places again and again.
    only_filled: bool,
    /// The search moves only the objects that a pattern wants.
    only_wanted: bool,
    /// The search moves only one object: the one with this rank by its distance to a cell
    /// where a script waits for a bump on it.
    only_one: Option<usize>,
    /// The most layouts that the search looks at.
    most: usize,
}

fn from_entry(
    atlas: &mut Atlas,
    search: &Search,
    allow: &impl Fn(Key) -> bool,
    mode: Mode,
) -> Option<Shove> {
    let &Search {
        base,
        entry,
        original,
        ..
    } = search;
    let Spot { zone, map, .. } = entry.spot;
    atlas.replace(zone, original.clone());
    let grid = Grid::new(atlas, zone, original);
    let (first, tiles) = first_objects(atlas, &grid, original);
    let in_base = grid.reached_by(base, zone);
    let taken_first = grid.taken(&first);
    let triggers = grid.triggers(atlas, zone, map);
    let mut layouts = vec![Layout {
        objects: first.clone(),
        hero: grid.index(entry.spot.at),
        before: None,
        push: None,
        pushes: 0,
    }];
    let targets = grid.targets(original, &triggers, &taken_first, &in_base);
    let patterns = Patterns::new(atlas, (zone, map), &grid, original, &tiles);
    if mode.only_filled && patterns.wanted.is_empty() {
        return None;
    }
    let done = |places: &Places| patterns.count(&grid, original, &taken_first, places);
    let mut movable = movable(&grid, &first, &targets, &patterns, mode.near);
    patterns.narrow(&mut movable, &grid, &first, &tiles, mode)?;
    let first_places = places_of(&first, &tiles);
    let done_first = Patterns::to_beat(done(&first_places), search.best);
    if mode.only_filled && patterns.all_full(&done_first) {
        return None;
    }
    let mut targets = Bits::of(grid.width, targets);
    let base_bits = Bits::all(grid.width, &in_base);
    let mut open = BinaryHeap::from([Reverse((0, 0))]);
    let mut seen: HashSet<(Places, usize)> = HashSet::new();
    let mut planned: HashSet<(Places, usize)> = HashSet::new();
    // What a layout opened and changed, when the goals were looked up.
    let mut looked_up: HashSet<(Bits, Vec<bool>)> = HashSet::new();
    while let Some(Reverse((_, index))) = open.pop() {
        let layout = &layouts[index];
        let taken = grid.taken(&layout.objects);
        let objects = grid.objects(&layout.objects);
        let reach = grid.reach(&objects, layout.hero);
        let region = reach.first(grid.width)?;
        let places = places_of(&layout.objects, &tiles);
        if !seen.insert((places.clone(), region)) {
            continue;
        }
        let end = Spot {
            at: grid.at(layout.hero),
            ..entry.spot
        };
        let opened = reach.without(&base_bits);
        let changed = grid.changed(&taken, &taken_first);
        let something = !opened.is_empty() || changed.contains(&true);
        let now = done(&places);
        let filled = now
            .iter()
            .any(|(index, count)| done_first.get(index).is_some_and(|first| count > first));
        let key = Key::Push {
            zone,
            places: hash(&places, region),
        };
        let opens_new = || {
            something
                && looked_up.insert((opened, changed))
                && search.is_new(atlas, &grid, (&first, &places), layout.hero, allow)
        };
        let new = index > 0 && (filled || !mode.only_filled && opens_new());
        if new && allow(key) {
            return Some(Shove {
                way: way_of(&grid, &layouts, index, entry.spot),
                end,
                key,
                filled: if filled { now } else { Filled::new() },
            });
        }
        targets = targets.without(&reach.wider().without(&objects));
        if targets.is_empty() && grid.watched.is_empty() {
            return None;
        }
        if layouts.len() > mode.most {
            continue;
        }
        let pushes = layouts[index].pushes + 1;
        let ends = targets.wider();
        for next in grid.next_layouts(&layouts[index].objects, &movable, &taken, &reach, index) {
            if !planned.insert((places_of(&next.objects, &tiles), next.hero)) {
                continue;
            }
            let in_way = PER_OBJECT * grid.objects_in_way(&ends, &next);
            let to_fill = patterns.distance(&grid, &next.objects, &tiles);
            let cost = pushes + to_fill.map_or(in_way, |steps| in_way.min(2 * steps));
            layouts.push(Layout { pushes, ..next });
            open.push(Reverse((cost, layouts.len() - 1)));
        }
    }
    None
}

fn places_of(objects: &[u16], tiles: &[Option<u16>]) -> Places {
    let mut places: Places = objects.iter().copied().zip(tiles.iter().copied()).collect();
    places.sort_unstable();
    places
}

/// The cells of the objects at the start, and their tiles.
fn first_objects(atlas: &Atlas, grid: &Grid, state: &ZoneState) -> (Vec<u16>, Vec<Option<u16>>) {
    let first: Vec<u16> = objects(atlas, state)
        .into_iter()
        .filter_map(|at| u16::try_from(grid.index(at)).ok())
        .collect();
    let tiles = first
        .iter()
        .map(|&cell| state.tile(grid.at(usize::from(cell)), OBJECT_LAYER))
        .collect();
    (first, tiles)
}

/// For each object, whether the search moves it: with `near`, only the objects near a
/// target that is not on the edge or a cell of a pattern.
fn movable(
    grid: &Grid,
    first: &[u16],
    targets: &BTreeSet<usize>,
    patterns: &Patterns,
    near: Option<usize>,
) -> Vec<bool> {
    let focus: Vec<Position> = targets
        .iter()
        .map(|&cell| grid.at(cell))
        .filter(|at| at.x > 0 && at.y > 0 && at.x + 1 < grid.width && at.y + 1 < grid.height)
        .chain(
            patterns
                .wanted
                .iter()
                .flat_map(|(_, pattern)| pattern)
                .chain(&patterns.bumped)
                .map(|&(cell, _)| grid.at(cell)),
        )
        .collect();
    first
        .iter()
        .map(|&object| {
            let at = grid.at(usize::from(object));
            near.is_none_or(|most| {
                focus
                    .iter()
                    .any(|to| at.x.abs_diff(to.x).max(at.y.abs_diff(to.y)) <= most)
            })
        })
        .collect()
}

/// The moves to the layout `last`, with the spots of the zone of `entry`.
fn way_of(grid: &Grid, layouts: &[Layout], last: usize, entry: Spot) -> Vec<(Spot, Move)> {
    moves_to(grid, layouts, last)
        .into_iter()
        .map(|(cell, step)| {
            let at = grid.at(cell);
            (Spot { at, ..entry }, step)
        })
        .collect()
}

fn hash(places: &[(u16, Option<u16>)], region: usize) -> u64 {
    let mut hasher = DefaultHasher::new();
    (places, region).hash(&mut hasher);
    hasher.finish()
}

fn moves_to(grid: &Grid, layouts: &[Layout], last: usize) -> Vec<(usize, Move)> {
    let mut parts = Vec::new();
    let mut index = last;
    while let Some((before, (stand, step))) = layouts[index].before.zip(layouts[index].push) {
        let from = &layouts[before];
        let flood = grid.flood(&grid.taken(&from.objects), from.hero);
        let mut part = grid.walk(&flood, stand);
        part.push((stand, step));
        parts.push(part);
        index = before;
    }
    parts.into_iter().rev().flatten().collect()
}

#[cfg(test)]
mod tests {
    use da_engine::World;
    use da_engine::test_game::{FLOOR, ITEM, ROCK, WALL};
    use da_formats::GameData;
    use da_formats::action::Action;
    use da_formats::zone::Zone;
    use da_formats::zone_extras::Hotspot;

    use super::*;
    use crate::route::Blocked;
    use crate::route::tests::command;

    /// Zone 0 is 6 × 3 with rocks at (1, 1) and (1, 2), and a script that wants them at
    /// (3, 1) and (3, 2).
    fn rocks_game() -> GameData {
        let mut game = da_engine::test_game::game();
        let mut zone = Zone {
            width: 6,
            height: 3,
            kind: 0,
            unknown: 0,
            cells: vec![[Some(FLOOR), None, None]; 18],
        };
        zone.cells[7][1] = Some(ROCK);
        zone.cells[13][1] = Some(ROCK);
        game.zones[0] = zone;
        game.hotspots.insert(0, Vec::new());
        let rock = i16::try_from(ROCK).unwrap();
        game.actions.insert(
            0,
            vec![Action {
                conditions: vec![
                    command(c::TILE_AT_IS, &[rock, 3, 1, 1]),
                    command(c::TILE_AT_IS, &[rock, 3, 2, 1]),
                ],
                instructions: vec![command(i::PLACE_TILE, &[0, 0, 1, 1])],
            }],
        );
        game
    }

    #[test]
    fn a_push_fills_more_of_a_pattern_than_the_player_did_before() {
        let game = rocks_game();
        let world = World::new(&game, 0).unwrap();
        let mut atlas = Atlas::new(&game, &world);
        let routes = atlas.routes(&Blocked::new());
        // The goals are known: only the pattern makes a push worth it.
        let known = HashSet::from([Key::Script { zone: 0, action: 0 }, Key::Visit { zone: 0 }]);
        let find_after = |atlas: &mut Atlas, best: &Filled| {
            find(atlas, &routes, &known, 0, QUICK, best, |_| true).map(|shove| shove.filled)
        };
        assert_eq!(
            find_after(&mut atlas, &Filled::new()),
            Some(Filled::from([(0, 1)]))
        );
        assert_eq!(
            find_after(&mut atlas, &Filled::from([(0, 1)])),
            Some(Filled::from([(0, 2)]))
        );
        assert_eq!(find_after(&mut atlas, &Filled::from([(0, 2)])), None);
    }

    /// Zone 0 is 6 × 3: walls on row 0 and at (0, 2), rocks at (0, 1) and (1, 1), and an
    /// item under the rock at (0, 1). No push moves a rock, as the stools of zone 305.
    #[test]
    fn pulls_free_an_item_under_a_row_of_rocks_that_walls_close_in() {
        let mut game = da_engine::test_game::game();
        let mut zone = Zone {
            width: 6,
            height: 3,
            kind: 0,
            unknown: 0,
            cells: vec![[Some(FLOOR), None, None]; 18],
        };
        for cell in [0, 1, 2, 3, 4, 5, 12] {
            zone.cells[cell][1] = Some(WALL);
        }
        zone.cells[6][1] = Some(ROCK);
        zone.cells[7][1] = Some(ROCK);
        game.zones[0] = zone;
        let item = Hotspot {
            kind: hotspot_kind::GIVES_ITEM[0],
            x: 0,
            y: 1,
            enabled: 1,
            argument: Some(ITEM),
        };
        game.hotspots.insert(0, vec![item]);
        let mut world = World::new(&game, 0).unwrap();
        world.hero.position = Position { x: 5, y: 2 };
        let mut atlas = Atlas::new(&game, &world);
        let routes = atlas.routes(&Blocked::new());
        let known = HashSet::from([Key::Visit { zone: 0 }]);
        let all = |_| true;
        let Some(shove) = find(&mut atlas, &routes, &known, 0, QUICK, &Filled::new(), all) else {
            panic!("no way to the item");
        };
        let pulls = shove
            .way
            .iter()
            .filter(|(_, step)| matches!(step, Move::Pull(_)));
        assert_ne!(pulls.count(), 0);
    }
}
