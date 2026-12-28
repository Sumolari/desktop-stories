//! The world generator of the original game (`DESKADV.EXE`, `seg3:0x853E`).
//!
//! A world is 10 × 10 cells. The generator first makes a plan: the center, three square
//! rings of cells, lines, border cells, border strips and gates. Then it chooses a zone
//! for each cell of the plan. The gates make a chain of puzzles from the first gate to
//! the goal: the item that a gate zone gives opens the next gate.
//!
//! The generator copies the original, also its mistakes, so that the same seed and the
//! same inputs give the same world as the original. It uses the C library `rand()` of the
//! original, seeded from the world seed. When an attempt fails, the original takes a new
//! seed from the clock and tries again; [`generate`] takes the seeds from its caller.
//!
//! The original changes the hotspots and the object layer of the zones, and it keeps
//! these changes from one attempt to the next. Each world start reads the zones from the
//! data file again ([`ZoneMemory::reload`]). [`ZoneMemory`] holds the changes.
//!
//! Mistakes of the original that this generator copies:
//!
//! 1. A kind 15 gate zone that fails its lock check releases the needed item two times
//!    and keeps the given item used (`seg3:0x643C`). When a hotspot step fails, both
//!    items stay used.
//! 2. When a kind 1 zone must be without hotspots (game `+0xC40`), the original looks
//!    for a kind 13 hotspot, but both ends of that loop reject the zone (`seg3:0x80B2`).
//!    So only a zone without any hotspot passes.
//! 3. The third pass chooses kind 1 zones with the `+0xC40` value of the last world,
//!    because only the find zones set it later.
//! 4. When the find zones replace a kind 1 zone with an arrival point, the old zone
//!    stays used.
//! 5. The reader of the recent goals and the start of the generator each remove only
//!    the oldest goal when there are more than 10.
//! 6. `seg3:0x6124` and `seg3:0x627A` follow a door without checking its argument.
//!    Here such a door leads to no zone; the original data has no such door.
//! 7. A gate without a cell would put its zone outside the world (`seg3:0x9243`). The
//!    gates always have cells, so this generator skips that case.

mod debug;
mod history;
mod plan;
mod yoda;
mod zones;

use std::collections::BTreeMap;

use da_formats::zone_extras::Hotspot;
use da_formats::{GameData, GameKind};

use crate::random::{CRand, Random};
use crate::rules::Rules;
use crate::world::ZoneChanges;
use crate::yoda::{Chain, FIRST_ZONE, YodaMap};
pub use debug::debug_world;
pub use plan::{CELLS, Point, SIDE};
use plan::{
    CENTER, KEEP_FREE, LINE, LINE_EAST, LINE_NORTH, LINE_SOUTH, LINE_WEST, NORMAL, PUZZLE, Plan,
    RingCounters, STRIP, STRIP_END, TUNNEL,
};
use zones::{FIRST_GOAL, GOAL};

/// The ring level of an item that a tunnel zone needs.
const TUNNEL_RING: usize = 5;
/// The most recent goals that the history keeps.
const RECENT_GOALS: usize = 10;
/// The map, the first find of each world ("Mapa").
const MAP: u16 = 443;

const OBJECT_LAYER: usize = 1;
/// Hotspot kinds whose argument the end of the generator draws on the object layer.
const DRAWN_KINDS: [u32; 7] = [0, 1, 2, 5, 6, 7, 8];
const KIND_11: u32 = 11;

/// The tile that `seg5:0x7AE` puts on an empty object layer at `hotspot`, if any. A kind
/// 11 hotspot gets [`Rules::special_item`] as its argument.
pub(crate) fn hotspot_item(hotspot: &mut Hotspot, special_item: u16) -> Option<u16> {
    if hotspot.enabled != 1 {
        return None;
    }
    if hotspot.kind == KIND_11 {
        hotspot.argument = Some(special_item);
        return Some(special_item);
    }
    hotspot
        .argument
        .filter(|&item| DRAWN_KINDS.contains(&hotspot.kind) && i16::try_from(item).is_ok())
}

/// The `rand()` calls of the generator.
pub(crate) struct Dice {
    random: Random,
}

impl Dice {
    fn new(random: impl Into<Random>) -> Self {
        Self {
            random: random.into(),
        }
    }

    #[cfg(test)]
    fn sequence(values: Vec<u16>) -> Self {
        Self::new(crate::random::Sequence::new(values))
    }

    fn roll(&mut self) -> u16 {
        self.random.rand()
    }

    /// `rand() & 1`.
    fn bit(&mut self) -> bool {
        self.roll() & 1 == 1
    }

    /// `rand() % limit`. `limit` must not be 0.
    fn below(&mut self, limit: usize) -> usize {
        usize::from(self.roll()) % limit
    }

    /// `rand() % (high − low + 1) + low`.
    fn between(&mut self, (low, high): (usize, usize)) -> usize {
        self.below(high - low + 1) + low
    }
}

/// The history in `DESKADV.INI`, section `GameData`, as lists of numbers. Yoda Stories has
/// one in its registry for each planet, with goals only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    /// The zones of the last world (keys `Hawaii0`, `Hawaii1`, …), without its kind 1 zones.
    pub used_zones: Vec<u16>,
    /// The goal puzzles of the last worlds, the oldest first (keys `Wyoming0`, …).
    pub recent_goals: Vec<u16>,
}

/// The inputs of the generator, other than the seed and the game data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// `DESKADV.INI`, `OPTIONS`, `WorldSize`: 1 is the smallest world, 3 the largest.
    pub world_size: u16,
    /// `DESKADV.INI`, `OPTIONS`, `Count`: the games that the player won.
    pub games_won: u16,
    /// The goal puzzle of a replay ("Repetir Historia"). With a fixed goal, the generator
    /// does not read the history.
    pub fixed_goal: Option<u16>,
    pub history: History,
    /// Yoda Stories only: the planet of the world, one of [`crate::yoda::PLANETS`].
    pub planet: u16,
}

/// The zone data that the generator changes. The changes stay from one attempt to the next
/// in one world start; each world start reads the zones again (see [`ZoneMemory::reload`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneMemory {
    /// The hotspots of each zone, with the items that the generator put on them.
    pub hotspots: BTreeMap<u16, Vec<Hotspot>>,
    /// Item tiles that the generator put on the object layer: (zone, x, y) to tile.
    pub object_tiles: BTreeMap<(u16, u16, u16), u16>,
    /// Game field `+0xC40`: when it is set, only a kind 1 zone without hotspots can be
    /// chosen. The original keeps it from the last world (mistake 3 in the module
    /// documentation).
    pub bare_walkthru: bool,
}

impl ZoneMemory {
    #[must_use]
    pub fn new(data: &GameData) -> Self {
        Self {
            hotspots: data.hotspots.clone(),
            object_tiles: BTreeMap::new(),
            bare_walkthru: false,
        }
    }

    /// The zones as the data file gives them, as each world start reads them again
    /// (`seg5:0x10FB` calls `seg3:0xA524` before the generator; a new world, a replay and a
    /// load). Only [`ZoneMemory::bare_walkthru`] stays: it is a game field, not zone data.
    pub fn reload(&mut self, data: &GameData) {
        *self = Self {
            bare_walkthru: self.bare_walkthru,
            ..Self::new(data)
        };
    }

    /// The changes against the game data, to start a game in the world (see
    /// [`crate::GameState::start_world`]).
    #[must_use]
    pub fn changes(&self, data: &GameData) -> ZoneChanges {
        ZoneChanges {
            hotspots: self
                .hotspots
                .iter()
                .filter(|&(zone, hotspots)| data.hotspots.get(zone) != Some(hotspots))
                .map(|(&zone, hotspots)| (zone, hotspots.clone()))
                .collect(),
            object_tiles: self.object_tiles.clone(),
        }
    }
}

/// One cell of the world (game `+0x394`, 0x16 bytes each).
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field for each flag word of the cell in the original"
)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cell {
    pub zone: Option<u16>,
    /// The cell has an entry in the zone pointer table (game `+0x1B0`). A tunnel cell
    /// without a tunnel door keeps its zone without an entry.
    pub has_zone_pointer: bool,
    /// The zone kind that the generator asked for.
    pub kind: Option<u16>,
    /// The gate number of a gate cell.
    pub gate: Option<usize>,
    /// For a gate cell, the item that its puzzle needs; for a tunnel cell, the item that
    /// its zone needs.
    pub needed_item: Option<u16>,
    /// The item that the cell gives. For a gate cell it opens the next gate.
    pub given_item: Option<u16>,
    /// For a gate cell, the character item on its kind 1 hotspot.
    pub hotspot_item: Option<u16>,
    /// `+0x0C`: the hero came into the zone of the cell, through an edge (`seg4:0x4C0B`)
    /// or a door (`seg4:0x04EF`).
    pub visited: bool,
    /// `+0x0E`: set by script instruction 33 (`MARK_PUZZLE_SOLVED`).
    pub solved: bool,
    /// `+0x10`: set by instruction 33, and when the hero takes a found item that is the
    /// given item.
    pub finished: bool,
    /// Yoda Stories only: the second item that the goal cell needs, and the second item that
    /// the cell gives.
    pub second_needed_item: Option<u16>,
    pub second_given_item: Option<u16>,
    /// Yoda Stories only: the number of the goal in the second puzzle chain.
    pub second_gate: Option<usize>,
    /// Yoda Stories only: the puzzle chain of a gate cell.
    pub chain: Option<Chain>,
    /// Yoda Stories only: set by instruction 33 together with the flags above (`+0x4D0`,
    /// `+0x4DC`). The map icon of the goal cell needs the second one.
    pub second_solved: bool,
    pub second_finished: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedWorld {
    pub seed: i32,
    /// Row by row from the top left.
    pub cells: [Cell; CELLS],
    /// The marks of the plan, row by row.
    pub plan: [u16; CELLS],
    pub center: Point,
    /// The puzzle of each gate, in gate order, then the goal.
    pub gate_puzzles: Vec<Option<u16>>,
    pub goal: u16,
    pub goal_item: Option<u16>,
    /// Game `+0x48`: 2 × (the lines and the tunnels of the ring placement) + the length of
    /// [`GeneratedWorld::gate_puzzles`]. The score of a won game uses it.
    pub score_weight: u16,
    /// [`Options::games_won`]: the scripts of Yoda Stories test it.
    pub games_won: u16,
    /// The history to write back.
    pub history: History,
    /// The two `rand() % 255 + 1` values of the history writer (zones, then goals).
    pub history_keys: [u16; 2],
    /// The C library generator after the world, as the game continues with it.
    pub random: CRand,
    /// `None` in Indiana Jones.
    pub yoda: Option<YodaMap>,
}

impl GeneratedWorld {
    /// The zone where the game starts: the zone of the center cell, but in Yoda Stories the
    /// zone with the title pictures.
    #[must_use]
    pub fn start_zone(&self) -> Option<u16> {
        match self.yoda {
            Some(_) => Some(FIRST_ZONE),
            None => self.cells[self.center.index()].zone,
        }
    }
}

/// Generates a world with the first seed that works, as the callers of the original
/// generator do. Returns `None` when no seed works.
pub fn generate(
    data: &GameData,
    zones: &mut ZoneMemory,
    options: &Options,
    seeds: impl IntoIterator<Item = i32>,
) -> Option<GeneratedWorld> {
    seeds
        .into_iter()
        .find_map(|seed| attempt(data, zones, options, seed))
}

/// One call of the generator of the original. `None` when it fails; the changes to
/// `zones` stay, as in the original.
pub fn attempt(
    data: &GameData,
    zones: &mut ZoneMemory,
    options: &Options,
    seed: i32,
) -> Option<GeneratedWorld> {
    if data.kind == GameKind::Yoda {
        return yoda::attempt(data, zones, options, seed);
    }
    let mut dice = Dice::new(CRand::from_world_seed(seed));
    let max_tunnels = dice.below(3);
    let max_lines = dice.below(4);
    dice.roll();
    let center = Point {
        x: dice.below(2) + 4,
        y: dice.below(2) + 4,
    };
    let mut run = Run::new(data, zones, options, dice);
    if options.fixed_goal.is_none() {
        run.used_zones.clone_from(&options.history.used_zones);
        run.recent_goals = read_recent_goals(&options.history.recent_goals);
    }
    let history_zones = run.used_zones.len();
    if run.recent_goals.is_empty() {
        run.recent_goals.push(FIRST_GOAL);
    } else if run.recent_goals.len() > RECENT_GOALS {
        run.recent_goals.remove(0);
    }

    let mut plan = Plan::default();
    let counters = run.make_plan(&mut plan, center, max_tunnels, max_lines);
    let mut order = [None; CELLS];
    let gates = plan::place_gates(&mut plan, &mut run.dice, &mut order);

    run.gate_puzzles = vec![None; gates + 1];
    let goal = match options.fixed_goal {
        Some(goal) => goal,
        None => run.pick_puzzle(GOAL, None)?,
    };
    run.gate_puzzles[gates] = Some(goal);
    let goal_item = run.puzzle_item(Some(goal));
    run.used_puzzles.push(goal);
    run.recent_goals.push(goal);

    run.tunnels(&mut plan);
    if !run.gate_zones(&order, gates) {
        return None;
    }
    run.third_pass(&plan);
    if !run.find_zones(&mut plan) {
        return None;
    }

    for cell in run.cells {
        if let Some(zone) = cell.zone {
            run.draw_items(zone);
        }
    }
    let kept = history_zones.min(run.used_zones.len());
    run.used_zones.drain(..kept);
    run.used_zones.retain(|&zone| {
        data.zones
            .get(usize::from(zone))
            .is_none_or(|zone| zone.kind != 1)
    });
    let zone_key = run.history_key();
    if run.recent_goals.len() > RECENT_GOALS {
        run.recent_goals.remove(0);
    }
    if run.recent_goals.is_empty() {
        run.recent_goals.push(FIRST_GOAL);
    }
    let goal_key = run.history_key();

    Some(GeneratedWorld {
        seed,
        cells: run.cells,
        plan: *plan.marks(),
        center,
        gate_puzzles: run.gate_puzzles,
        goal,
        goal_item,
        score_weight: u16::try_from(2 * (counters.lines + counters.tunnels) + gates + 1)
            .unwrap_or(u16::MAX),
        history: History {
            used_zones: run.used_zones,
            recent_goals: run.recent_goals,
        },
        history_keys: [zone_key, goal_key],
        games_won: options.games_won,
        yoda: None,
        random: match run.dice.random {
            Random::CLibrary(random) => random,
            _ => unreachable!("the generator always uses the C library generator"),
        },
    })
}

/// The reader of the recent goals (`seg4:0xE79E`) removes the oldest goal when there are
/// more than 10, one goal only.
fn read_recent_goals(goals: &[u16]) -> Vec<u16> {
    let mut goals = goals.to_vec();
    if goals.len() > RECENT_GOALS {
        goals.remove(0);
    }
    goals
}

/// The four ranges of the plan for a world size: kind 2 cells (before the additions),
/// kind 3 cells, kind 4 cells, border cells.
fn size_ranges(game: GameKind, world_size: u16) -> [(usize, usize); 4] {
    match (game, world_size) {
        (_, 1) => [(5, 8), (4, 6), (1, 1), (1, 1)],
        (GameKind::Indy, 3) => [(7, 12), (7, 14), (8, 17), (5, 12)],
        (GameKind::Indy, _) | (GameKind::Yoda, 3) => [(6, 12), (6, 12), (6, 11), (4, 11)],
        (GameKind::Yoda, _) => [(5, 9), (5, 9), (4, 8), (3, 8)],
    }
}

const MOST_KIND_2_CELLS: usize = 12;
/// The plan starts with the middle 2 × 2 cells (`seg3:0x882E`); the center is one of them.
const MIDDLE: std::ops::RangeInclusive<usize> = 4..=5;

#[derive(Debug, Clone, Copy)]
struct Find {
    ring: usize,
    item: u16,
}

/// Game fields `+0x10C8` to `+0x10CE`: what the last zone check chose.
#[derive(Debug, Clone, Copy, Default)]
struct Last {
    given: Option<u16>,
    needed: Option<u16>,
    hotspot_item: Option<u16>,
    gate: Option<usize>,
    /// Yoda Stories only, for the goal zone.
    second_given: Option<u16>,
    second_needed: Option<u16>,
    second_gate: Option<usize>,
}

/// The state of one call of the generator: the lists of the game object that it uses.
struct Run<'a> {
    data: &'a GameData,
    zones: &'a mut ZoneMemory,
    options: &'a Options,
    dice: Dice,
    /// `+0x140`.
    used_puzzles: Vec<u16>,
    /// `+0x14E`. A zone can be in it more than one time.
    used_zones: Vec<u16>,
    /// `+0x15C`: the single IZX2 entries of the tunnel zones.
    used_entries: Vec<u16>,
    /// `+0x178`: the items to find, the newest first.
    finds: Vec<Find>,
    /// `+0x186`.
    used_items: Vec<u16>,
    /// `+0x194`.
    recent_goals: Vec<u16>,
    /// `+0x132`.
    gate_puzzles: Vec<Option<u16>>,
    /// Yoda Stories only: the second chain. While its zones are chosen, the two chains
    /// change places.
    second_puzzles: Vec<Option<u16>>,
    last: Last,
    cells: [Cell; CELLS],
}

impl<'a> Run<'a> {
    fn new(
        data: &'a GameData,
        zones: &'a mut ZoneMemory,
        options: &'a Options,
        dice: Dice,
    ) -> Self {
        Self {
            data,
            zones,
            options,
            dice,
            used_puzzles: Vec::new(),
            used_zones: Vec::new(),
            used_entries: Vec::new(),
            finds: Vec::new(),
            used_items: Vec::new(),
            recent_goals: Vec::new(),
            gate_puzzles: Vec::new(),
            second_puzzles: Vec::new(),
            last: Last::default(),
            cells: [Cell::default(); CELLS],
        }
    }

    /// The plan before the gates. Returns the counters of the ring placement.
    fn make_plan(
        &mut self,
        plan: &mut Plan,
        center: Point,
        max_tunnels: usize,
        max_lines: usize,
    ) -> RingCounters {
        let ranges = size_ranges(self.data.kind, self.options.world_size);
        for y in MIDDLE {
            for x in MIDDLE {
                plan.set(Point { x, y }, NORMAL);
            }
        }
        plan.set(center, CENTER);
        let mut counters = RingCounters {
            max_tunnels,
            max_lines,
            ..RingCounters::default()
        };
        let kind_2 =
            (self.dice.between(ranges[0]) + max_lines + max_tunnels).min(MOST_KIND_2_CELLS);
        plan::place_ring(plan, &mut self.dice, 2, kind_2, &mut counters);
        let kind_3 = self.dice.between(ranges[1]);
        plan::place_ring(plan, &mut self.dice, 3, kind_3, &mut counters);
        let kind_4 = self.dice.between(ranges[2]);
        plan::place_ring(plan, &mut self.dice, 4, kind_4, &mut counters);
        let border = self.dice.between(ranges[3]);
        plan::place_border(plan, &mut self.dice, border);
        plan::place_strips(plan, &mut self.dice, counters.tunnels);
        counters
    }

    /// The second pass (`seg3:0x8F1A`): a tunnel zone for each 101 cell, and the zone
    /// at the other end of the tunnel on a strip end.
    fn tunnels(&mut self, plan: &mut Plan) {
        for point in plan::cells() {
            let index = point.index();
            if plan.get(point) != TUNNEL || self.cells[index].has_zone_pointer {
                continue;
            }
            let Some(zone) = self.choose_zone(point.ring(), None, None, 6) else {
                continue;
            };
            let cell = &mut self.cells[index];
            cell.zone = Some(zone);
            cell.kind = Some(6);
            cell.needed_item = self.last.needed;
            let Some(door) = self.first_tunnel_door(zone) else {
                continue;
            };
            if let Some(end) = self.free_strip_end(plan) {
                if self.zone_taken(door) {
                    continue;
                }
                self.cells[end.index()] = Cell {
                    zone: Some(door),
                    has_zone_pointer: true,
                    kind: Some(7),
                    needed_item: self.last.needed,
                    ..self.cells[end.index()]
                };
                self.cells[index].has_zone_pointer = true;
                self.used_zones.push(zone);
                self.used_zones.push(door);
            } else {
                if let Some(position) = self
                    .finds
                    .iter()
                    .position(|find| Some(find.item) == self.last.needed)
                {
                    self.finds.remove(position);
                }
                let cell = &mut self.cells[index];
                cell.has_zone_pointer = false;
                cell.zone = None;
                cell.kind = None;
                cell.needed_item = None;
                plan.set(point, NORMAL);
            }
        }
    }

    /// The first strip end without a zone: column 0, row 0, column 9, then row 9.
    fn free_strip_end(&self, plan: &Plan) -> Option<Point> {
        let last = SIDE - 1;
        let column = |x| (0..SIDE).map(move |y| Point { x, y });
        let row = |y| (0..SIDE).map(move |x| Point { x, y });
        column(0)
            .chain(row(0))
            .chain(column(last))
            .chain(row(last))
            .find(|&point| {
                plan.get(point) == STRIP_END && !self.cells[point.index()].has_zone_pointer
            })
    }

    /// The gate zones (`seg3:0x9243`), from the last gate back to the first.
    fn gate_zones(&mut self, order: &[Option<usize>; CELLS], gates: usize) -> bool {
        for number in (1..=gates).rev() {
            let gate = number - 1;
            self.last = Last::default();
            let item = self.puzzle_item(self.gate_puzzles[number]);
            let Some(point) = plan::cells().find(|point| order[point.index()] == Some(gate)) else {
                continue;
            };
            let ring = point.ring();
            let (zone, kind) = if number == gates {
                (self.choose_zone(ring, item, Some(gate), 10), 10)
            } else {
                let first = if self.dice.bit() { 16 } else { 15 };
                if let Some(zone) = self.choose_zone(ring, item, Some(gate), first) {
                    (Some(zone), first)
                } else {
                    let other = if first == 16 { 15 } else { 16 };
                    (self.choose_zone(ring, item, Some(gate), other), other)
                }
            };
            let Some(zone) = zone else {
                return false;
            };
            self.used_zones.push(zone);
            self.cells[point.index()] = Cell {
                zone: Some(zone),
                has_zone_pointer: true,
                kind: Some(kind),
                gate: self.last.gate,
                needed_item: self.last.needed,
                given_item: self.last.given,
                hotspot_item: self.last.hotspot_item,
                ..Cell::default()
            };
        }
        true
    }

    /// The third pass (`seg3:0x9565`): the center zone and the zones at the line starts.
    fn third_pass(&mut self, plan: &Plan) {
        for point in plan::cells() {
            let mark = plan.get(point);
            let index = point.index();
            if matches!(mark, plan::FREE | KEEP_FREE) || self.cells[index].has_zone_pointer {
                continue;
            }
            self.last = Last::default();
            let kind = match mark {
                CENTER => 11,
                LINE_WEST => 5,
                LINE_EAST => 4,
                LINE_NORTH => 2,
                LINE_SOUTH => 3,
                _ => continue,
            };
            let ring = point.ring();
            if let Some(zone) = self.choose_zone(ring, None, None, kind) {
                let cell = &mut self.cells[index];
                cell.has_zone_pointer = true;
                cell.zone = Some(zone);
                cell.kind = Some(kind);
                cell.given_item = None;
                if (2..=5).contains(&kind) {
                    cell.needed_item = self.last.needed;
                }
                if kind != 11 {
                    self.used_zones.push(zone);
                }
            } else if let Some(zone) = self.choose_zone(ring, None, None, 1) {
                self.put_walkthru(index, zone);
            }
        }
    }

    fn put_walkthru(&mut self, index: usize, zone: u16) {
        self.cells[index] = Cell {
            zone: Some(zone),
            has_zone_pointer: true,
            kind: Some(1),
            ..Cell::default()
        };
        self.used_zones.push(zone);
    }

    /// `seg3:0x9ED6`: a zone for each item to find, then a kind 1 zone for each other
    /// cell of the plan.
    fn find_zones(&mut self, plan: &mut Plan) -> bool {
        let weapon = match self.dice.below(5) {
            2 => 515,
            3 => 454,
            4 => 438,
            _ => 450,
        };
        self.finds.insert(
            0,
            Find {
                ring: 2,
                item: weapon,
            },
        );
        self.finds.insert(0, Find { ring: 1, item: MAP });
        if !self.place_finds(plan) {
            return false;
        }

        let mut arrivals = 0;
        let mut kept = None;
        let mut last_ring = 0;
        for point in plan::cells() {
            let mark = plan.get(point);
            if !matches!(mark, NORMAL | LINE | STRIP) {
                continue;
            }
            let ring = point.ring();
            last_ring = ring;
            self.zones.bare_walkthru = mark == STRIP || ring < 2;
            let Some(zone) = self.choose_zone(ring, None, None, 1) else {
                continue;
            };
            if !self.zones.bare_walkthru && self.has_arrival_point(zone) {
                arrivals += 1;
                kept = Some(point.index());
            }
            self.put_walkthru(point.index(), zone);
        }
        if arrivals == 1 {
            self.zones.bare_walkthru = true;
            if let (Some(index), Some(zone)) = (kept, self.choose_zone(last_ring, None, None, 1)) {
                self.put_walkthru(index, zone);
            }
        }
        true
    }

    /// A zone of kind 17 for each item of [`Run::finds`].
    fn place_finds(&mut self, plan: &mut Plan) -> bool {
        for find in self.finds.clone() {
            let Some(point) = self.find_cell(plan, find.ring) else {
                return false;
            };
            let Some(zone) = self.choose_zone(find.ring, Some(find.item), None, 17) else {
                return false;
            };
            let index = point.index();
            let cell = &mut self.cells[index];
            cell.kind = Some(17);
            cell.given_item = self.last.given;
            cell.has_zone_pointer = true;
            cell.zone = Some(zone);
            plan.set(point, PUZZLE);
            self.used_zones.push(zone);
        }
        self.finds.clear();
        self.used_entries.clear();
        true
    }

    /// `seg3:0x9BB2`: a random cell for a find of ring level `ring`.
    fn find_cell(&mut self, plan: &Plan, ring: usize) -> Option<Point> {
        let mut alone = Vec::new();
        let mut near_puzzle = Vec::new();
        let mut outer = Vec::new();
        for point in plan::cells() {
            let mark = plan.get(point);
            if point.ring() <= ring && matches!(mark, NORMAL | LINE) {
                if plan.touches(point, PUZZLE) {
                    near_puzzle.push(point);
                } else {
                    alone.push(point);
                }
            } else if point.ring() > ring && mark == NORMAL {
                outer.push(point);
            }
        }
        let list = [alone, near_puzzle, outer]
            .into_iter()
            .find(|list| !list.is_empty())?;
        Some(list[self.dice.below(list.len())])
    }

    /// `seg5:0x7AE`: puts the item of each enabled item hotspot on the object layer, when
    /// that cell is empty.
    fn draw_items(&mut self, zone: u16) {
        let special_item = Rules::of(self.data.kind).special_item;
        let Some(hotspots) = self.zones.hotspots.get_mut(&zone) else {
            return;
        };
        let drawn: Vec<(u16, u16, u16)> = hotspots
            .iter_mut()
            .filter_map(|hotspot| {
                Some((hotspot.x, hotspot.y, hotspot_item(hotspot, special_item)?))
            })
            .collect();
        for (x, y, tile) in drawn {
            if self.object_layer_empty(zone, x, y) {
                self.zones.object_tiles.insert((zone, x, y), tile);
            }
        }
    }

    fn object_layer_empty(&self, zone: u16, x: u16, y: u16) -> bool {
        if self.zones.object_tiles.contains_key(&(zone, x, y)) {
            return false;
        }
        self.data
            .zones
            .get(usize::from(zone))
            .and_then(|found| found.cell(usize::from(x), usize::from(y)))
            .is_none_or(|cell| cell[OBJECT_LAYER].is_none())
    }

    /// The `rand() % 255 + 1` of a history writer.
    fn history_key(&mut self) -> u16 {
        self.dice.roll() % 255 + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reload_gives_the_zones_of_the_data_file_and_keeps_the_bare_walkthru_field() {
        let data = crate::test_game::game();
        let mut zones = ZoneMemory::new(&data);
        zones.hotspots.insert(u16::MAX, Vec::new());
        zones.object_tiles.insert((0, 1, 1), 1);
        zones.bare_walkthru = true;
        zones.reload(&data);
        assert_eq!(
            zones,
            ZoneMemory {
                bare_walkthru: true,
                ..ZoneMemory::new(&data)
            }
        );
    }
}
