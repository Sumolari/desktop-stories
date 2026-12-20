//! Pushes and pulls of objects: the shortest list of them in one zone that gives the player
//! something new to do, or a new way out of the zone.
//!
//! The search uses a small grid of the zone, with a flood fill for each layout of the
//! objects. The goals and the ways of the whole game are looked up only for a layout that
//! opens new cells, or that changes a cell that a script looks at.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};

use da_engine::{Heading, OBJECT_LAYER, Position, ZoneState};
use da_formats::opcode::conditions as c;

use crate::goals::{Key, trigger_cells, zone_goals};
use crate::route::{Atlas, HEADINGS, Move, Node, Routes, Spot};

/// The search looks at this many layouts of one zone at most.
const MOST_LAYOUTS: usize = 30_000;
/// The floor layer must have a tile where an object goes.
const FLOOR_LAYER: usize = 0;
/// A hotspot of this kind does not stop the hero from following the object.
const KIND_TO_ENTER: u32 = 12;

/// The moves of the pushes.
pub struct Shove {
    pub way: Vec<(Spot, Move)>,
    pub key: Key,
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
    /// The hero follows an object from there, and can end a pull there.
    plain: Vec<bool>,
    /// A script looks at the object on the cell.
    watched: Vec<usize>,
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
            .filter(|condition| condition.opcode == c::TILE_AT_IS)
            .filter_map(|condition| {
                let [_, x, y, layer, _] = condition.arguments;
                let layer = usize::try_from(layer).ok()?;
                let cell = crate::route::position(x, y)?;
                (layer == OBJECT_LAYER && cell.x < width && cell.y < height)
                    .then_some(cell.y * width + cell.x)
            })
            .collect();
        watched.sort_unstable();
        watched.dedup();
        Self {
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
            plain: cells()
                .map(|at| {
                    state
                        .hotspot_at(at)
                        .is_none_or(|hotspot| hotspot.kind == KIND_TO_ENTER)
                })
                .collect(),
            watched,
        }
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

    /// The least number of objects between the hero and a target.
    fn objects_in_way(&self, targets: &BTreeSet<usize>, layout: &Layout) -> usize {
        let taken = self.taken(&layout.objects);
        let mut count = vec![usize::MAX; self.free.len()];
        count[layout.hero] = 0;
        let mut queue = VecDeque::from([layout.hero]);
        while let Some(cell) = queue.pop_front() {
            if self.near(cell, |near| targets.contains(&near)) {
                return count[cell];
            }
            if !self.open[cell] && cell != layout.hero {
                continue;
            }
            for heading in HEADINGS {
                let Some(next) = self.next(cell, heading).filter(|&next| self.free[next]) else {
                    continue;
                };
                let through = count[cell] + usize::from(taken[next]);
                if through < count[next] {
                    count[next] = through;
                    if taken[next] {
                        queue.push_back(next);
                    } else {
                        queue.push_front(next);
                    }
                }
            }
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
    fn next_layouts(
        &self,
        objects: &[u16],
        taken: &[bool],
        flood: &Flood,
        from: usize,
    ) -> Vec<Layout> {
        let empty = |cell: usize| self.floor[cell] && self.free[cell] && !taken[cell];
        let mut next = Vec::new();
        for (number, &object) in objects.iter().enumerate() {
            let object = usize::from(object);
            for &heading in &HEADINGS[..4] {
                let opposite = Heading::new(-heading.dx, -heading.dy);
                let (Some(ahead), behind) =
                    (self.next(object, heading), self.next(object, opposite))
                else {
                    continue;
                };
                let mut add = |stand: usize, to: usize, hero: usize, step: Move| {
                    if flood.before[stand].is_none() {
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
                    && self.plain[object]
                {
                    add(behind, ahead, object, Move::Push(heading));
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

fn objects(atlas: &Atlas, state: &ZoneState) -> Vec<Position> {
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
        };
        result = from_entry(atlas, &search, &allow);
        atlas.replace(zone, original.clone());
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

/// The objects of a layout, sorted: their cells and tiles.
type Places = Vec<(u16, Option<u16>)>;

/// Where the zone of a search starts: the hero comes in at `entry`.
struct Search<'a> {
    base: &'a Routes,
    known: &'a HashSet<Key>,
    entry: Node,
    original: &'a ZoneState,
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

fn from_entry(atlas: &mut Atlas, search: &Search, allow: &impl Fn(Key) -> bool) -> Option<Shove> {
    let &Search {
        base,
        entry,
        original,
        ..
    } = search;
    let Spot { zone, map, .. } = entry.spot;
    atlas.replace(zone, original.clone());
    let grid = Grid::new(atlas, zone, original);
    let first: Vec<u16> = objects(atlas, original)
        .into_iter()
        .filter_map(|at| u16::try_from(grid.index(at)).ok())
        .collect();
    let tiles: Vec<Option<u16>> = first
        .iter()
        .map(|&cell| original.tile(grid.at(usize::from(cell)), OBJECT_LAYER))
        .collect();
    let in_base: Vec<bool> = (0..grid.free.len())
        .map(|cell| base.node(zone, grid.at(cell)).is_some())
        .collect();
    let taken_first = grid.taken(&first);
    let triggers: Vec<usize> = trigger_cells(atlas, zone, map)
        .into_iter()
        .filter(|at| at.x < grid.width && at.y < grid.height)
        .map(|at| grid.index(at))
        .collect();
    let mut layouts = vec![Layout {
        objects: first.clone(),
        hero: grid.index(entry.spot.at),
        before: None,
        push: None,
        pushes: 0,
    }];
    let mut targets = grid.targets(original, &triggers, &taken_first, &in_base);
    let mut open = BinaryHeap::from([Reverse((0, 0))]);
    let mut seen: HashSet<(Places, usize)> = HashSet::new();
    // What a layout opened and changed, when the goals were looked up.
    let mut looked_up: HashSet<(Vec<bool>, Vec<bool>)> = HashSet::new();
    while let Some(Reverse((_, index))) = open.pop() {
        let layout = &layouts[index];
        let taken = grid.taken(&layout.objects);
        let flood = grid.flood(&taken, layout.hero);
        let region = flood.before.iter().position(Option::is_some)?;
        let mut places: Places = layout
            .objects
            .iter()
            .copied()
            .zip(tiles.iter().copied())
            .collect();
        places.sort_unstable();
        if !seen.insert((places.clone(), region)) {
            continue;
        }
        let opened: Vec<bool> = flood
            .before
            .iter()
            .zip(&in_base)
            .map(|(reached, &before)| reached.is_some() && !before)
            .collect();
        let changed: Vec<bool> = grid
            .watched
            .iter()
            .map(|&cell| taken[cell] != taken_first[cell])
            .collect();
        let something = opened.contains(&true) || changed.contains(&true);
        if index > 0 && something && looked_up.insert((opened, changed)) {
            let key = Key::Push {
                zone,
                places: hash(&places, region),
            };
            if search.is_new(atlas, &grid, (&first, &places), layout.hero, allow) && allow(key) {
                let way = moves_to(&grid, &layouts, index)
                    .into_iter()
                    .map(|(cell, step)| {
                        let at = grid.at(cell);
                        (Spot { zone, at, map }, step)
                    })
                    .collect();
                return Some(Shove { way, key });
            }
        }
        targets.retain(|&cell| !grid.opened(cell, &taken, |near| flood.before[near].is_some()));
        if targets.is_empty() && grid.watched.is_empty() {
            return None;
        }
        if layouts.len() > MOST_LAYOUTS {
            continue;
        }
        let pushes = layouts[index].pushes + 1;
        for next in grid.next_layouts(&layouts[index].objects, &taken, &flood, index) {
            let in_way = grid.objects_in_way(&targets, &next);
            let cost = pushes + PER_OBJECT * in_way;
            layouts.push(Layout { pushes, ..next });
            open.push(Reverse((cost, layouts.len() - 1)));
        }
    }
    None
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
