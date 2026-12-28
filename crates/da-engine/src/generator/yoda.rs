//! The world generator of Yoda Stories (`YODESK.EXE`, 0x41A9D0). It makes the plan of the
//! world and most zones as the generator of Indiana Jones does. The differences:
//!
//! - The zones and the goals belong to one of three planets, and a world uses one planet.
//! - Two chains of puzzles end in the goal zone, which needs two items and gives two items.
//!   The first chain ([`GeneratedWorld::gate_puzzles`]) starts with an item that lies in a
//!   zone of the planet, and the second one ([`YodaMap::second_puzzles`]) with the item of
//!   Yoda.
//! - A cell without a zone makes the attempt fail.
//! - After the planet, the generator puts Yoda in one of the four cells of Dagobah, where
//!   the game starts.
//!
//! Mistakes of the original that this generator copies, in addition to those of the
//! Indiana Jones generator:
//!
//! 1. The second pass of the shuffle also uses random numbers for the entries that have
//!    their place already (0x41A0C5).
//! 2. The two items of the goal zone can go to the same hotspot, and then the first one is
//!    in no hotspot (0x4179C0).
//! 3. The program puts goals 189 and 197 in the history of the second planet to exclude
//!    them, and writes them there too (0x41B2B8).

use da_formats::GameData;

use super::plan::{self, LINE, NORMAL, Plan, STRIP};
use super::zones::{GOAL, kind};
use super::{
    CELLS, Cell, Dice, Find, GeneratedWorld, History, Last, Options, Point, Run, ZoneMemory,
};
use crate::random::{CRand, Random};
use crate::rules::Rules;
use crate::yoda::{Chain, DAGOBAH, YodaMap, dagobah_cells, weapon};

/// The most recent goals of a planet that the history keeps.
const RECENT_GOALS: usize = 3;
/// The second planet has two goals that come only after this many won games.
const LATE_GOALS: [(u16, u16); 2] = [(189, 1), (197, 10)];
const PLANET_OF_LATE_GOALS: u16 = 2;
/// The goals that decide where Yoda is.
const GOAL_NEAR_THE_START: u16 = 132;
const GOAL_WITHOUT_YODA: u16 = 189;

/// The ring level of the weapon and of the map, which each world has.
const WEAPON_RING: usize = 2;
const MAP_RING: usize = 1;

/// A choice of a kind 1 zone with a teleporter near the last one is made again. The program
/// has no limit, and does not end when all the zones left have teleporters.
const MOST_NEW_CHOICES: usize = 10_000;

/// The goal puzzles of a planet (0x419B20).
pub(super) const fn goals(planet: u16) -> [u16; 5] {
    match planet {
        1 => [85, 115, 185, 199, 201],
        2 => [103, 108, 135, 189, 197],
        _ => [131, 132, 133, 134, 198],
    }
}

/// Where Yoda is: a place in [`DAGOBAH`], the zone, and the hotspot of a room that has more
/// than one (0x420F60).
fn place_of_yoda(goal: u16, roll: u16) -> (usize, u16, Option<(u16, u16)>) {
    const ROOM: u16 = 535;
    match (goal, roll % 4) {
        (GOAL_WITHOUT_YODA, _) => (1, ROOM, Some((3, 2))),
        (GOAL_NEAR_THE_START, _) | (_, 3) => (2, DAGOBAH[2].1, None),
        (_, 0) => (0, DAGOBAH[0].1, None),
        (_, 1) => (1, ROOM, Some((3, 3))),
        _ => (3, DAGOBAH[3].1, None),
    }
}

/// One call of the generator. `None` when it fails; the changes to `zones` stay.
pub(super) fn attempt(
    data: &GameData,
    zones: &mut ZoneMemory,
    options: &Options,
    seed: i32,
) -> Option<GeneratedWorld> {
    let mut dice = Dice::new(CRand::from_state(seed.unsigned_abs()));
    let max_tunnels = dice.below(3);
    let max_lines = dice.below(4);
    dice.roll();
    let center = Point {
        x: dice.below(2) + 4,
        y: dice.below(2) + 4,
    };
    let mut run = Run::new(data, zones, options, dice);
    if options.fixed_goal.is_none() {
        run.recent_goals.clone_from(&options.history.recent_goals);
        // The reader of the registry and the generator remove one goal each.
        run.forget_a_goal();
        run.forget_a_goal();
    }

    let mut plan = Plan::default();
    let counters = run.make_plan(&mut plan, center, max_tunnels, max_lines);
    let mut order = [None; CELLS];
    let gates = plan::place_gates(&mut plan, &mut run.dice, &mut order);

    let second_length = gates.div_ceil(2);
    let first_length = gates + 1 - second_length;
    run.gate_puzzles = vec![None; first_length + 1];
    run.second_puzzles = vec![None; second_length + 1];
    if options.planet == PLANET_OF_LATE_GOALS {
        for (goal, games) in LATE_GOALS {
            if options.games_won < games {
                run.recent_goals.push(goal);
            }
        }
    }
    let goal = match options.fixed_goal {
        Some(goal) => goal,
        None => run.pick_puzzle(GOAL, None)?,
    };
    run.gate_puzzles[first_length] = Some(goal);
    run.second_puzzles[second_length] = Some(goal);
    run.used_puzzles.push(goal);
    run.recent_goals.push(goal);

    run.tunnels(&mut plan);
    if !run.both_chains(&order, gates) {
        return None;
    }
    run.third_pass(&plan);
    if !run.find_zones_of_planet(&mut plan) || !run.walkthru_zones(&plan) {
        return None;
    }
    for cell in run.cells {
        if let Some(zone) = cell.zone {
            run.draw_items(zone);
        }
    }
    let goal_key = run.history_key();
    run.forget_a_goal();

    let dagobah = run.dagobah(goal);
    Some(GeneratedWorld {
        seed,
        cells: dagobah_cells(&run.cells, &dagobah),
        plan: *plan.marks(),
        center,
        score_weight: u16::try_from(
            2 * (counters.lines + counters.tunnels)
                + run.gate_puzzles.len()
                + run.second_puzzles.len(),
        )
        .unwrap_or(u16::MAX),
        gate_puzzles: run.gate_puzzles,
        goal,
        goal_item: data.puzzles.get(&goal).map(|puzzle| puzzle.item),
        history: History {
            used_zones: Vec::new(),
            recent_goals: run.recent_goals,
        },
        history_keys: [0, goal_key],
        games_won: options.games_won,
        yoda: Some(YodaMap {
            planet: options.planet,
            second_puzzles: run.second_puzzles,
            on_dagobah: true,
            dagobah,
            planet_cells: run.cells.to_vec(),
        }),
        random: match run.dice.random {
            Random::CLibrary(random) => random,
            _ => unreachable!("the generator always uses the C library generator"),
        },
    })
}

/// The gate zone that a chain asks for.
struct Gate {
    zone: u16,
    kind: u16,
}

impl Run<'_> {
    fn forget_a_goal(&mut self) {
        if self.recent_goals.len() > RECENT_GOALS {
            self.recent_goals.remove(0);
        }
    }

    /// The gate zones, from the goal zone back to the first gate of the first chain
    /// (0x41B6CF), and then those of the second chain (0x41BA6C).
    fn both_chains(&mut self, order: &[Option<usize>; CELLS], gates: usize) -> bool {
        let mut cells = (0..gates)
            .rev()
            .filter_map(|gate| plan::cells().find(|cell| order[cell.index()] == Some(gate)));
        for entry in (1..self.gate_puzzles.len()).rev() {
            let Some(point) = cells.next() else {
                return false;
            };
            self.last = Last::default();
            let gate = if entry + 1 == self.gate_puzzles.len() {
                self.goal_zone().map(|zone| Gate { zone, kind: 10 })
            } else {
                self.gate_zone(point, entry, [16, 15])
            };
            let Some(gate) = gate else {
                return false;
            };
            self.put_gate(point, &gate, Chain::First);
            if entry == 1
                && let Some(item) = self.last.needed
            {
                let ring = point.ring();
                self.finds.insert(0, Find { ring, item });
            }
        }
        std::mem::swap(&mut self.gate_puzzles, &mut self.second_puzzles);
        let found = (1..self.gate_puzzles.len() - 1).rev().all(|entry| {
            self.last = Last::default();
            let gate = cells.next().and_then(|point| {
                self.gate_zone(point, entry, [15, 16])
                    .map(|gate| (point, gate))
            });
            gate.is_some_and(|(point, gate)| {
                self.put_gate(point, &gate, Chain::Second);
                true
            })
        });
        std::mem::swap(&mut self.gate_puzzles, &mut self.second_puzzles);
        found
    }

    fn put_gate(&mut self, point: Point, gate: &Gate, chain: Chain) {
        self.used_zones.push(gate.zone);
        self.cells[point.index()] = Cell {
            zone: Some(gate.zone),
            has_zone_pointer: true,
            kind: Some(gate.kind),
            gate: self.last.gate,
            needed_item: self.last.needed,
            given_item: self.last.given,
            hotspot_item: self.last.hotspot_item,
            second_needed_item: self.last.second_needed,
            second_given_item: self.last.second_given,
            second_gate: self.last.second_gate,
            chain: Some(chain),
            ..Cell::default()
        };
    }

    /// The zone before entry `entry` of the chain: it gives the item of that entry. `kinds`
    /// has the kind for an even random number, and then the one for an odd number.
    fn gate_zone(&mut self, point: Point, entry: usize, kinds: [u16; 2]) -> Option<Gate> {
        let item = self.puzzle_item(self.gate_puzzles[entry]);
        let first = usize::from(self.dice.bit());
        [kinds[first], kinds[1 - first]]
            .into_iter()
            .find_map(|kind| {
                self.choose_zone(point.ring(), item, Some(entry - 1), kind)
                    .map(|zone| Gate { zone, kind })
            })
    }

    /// The zone that gives the two items of the goal (0x41A190, kind 10).
    fn goal_zone(&mut self) -> Option<u16> {
        self.choose_zone_that(10, Self::goal_zone_fits)
    }

    /// The items of the goal puzzle.
    fn goal_items(&self) -> [Option<u16>; 2] {
        let goal = self
            .gate_puzzles
            .last()
            .copied()
            .flatten()
            .and_then(|goal| self.data.puzzles.get(&goal));
        [
            goal.map(|goal| goal.item),
            goal.and_then(|goal| goal.second_item),
        ]
    }

    fn goal_zone_fits(&mut self, zone: u16) -> bool {
        let [first, second] = self.goal_items();
        if !self.gives_item(first, zone) || !self.gives_item(second, zone) {
            return false;
        }
        let needed = self.pick_needed(0, zone);
        let second_needed = self.pick_second_needed(zone);
        let (Some(needed), Some(second_needed)) = (needed, second_needed) else {
            return false;
        };
        // Both puzzles become used, also when the other one fails.
        let [puzzle, second_puzzle] = [needed, second_needed].map(|item| {
            let puzzle = self.pick_puzzle(10, Some(item));
            self.used_puzzles.extend(puzzle);
            puzzle
        });
        if puzzle.is_none() || second_puzzle.is_none() {
            return false;
        }
        let gate = self.gate_puzzles.len() - 2;
        let second_gate = self.second_puzzles.len() - 2;
        self.gate_puzzles[gate] = puzzle;
        self.second_puzzles[second_gate] = second_puzzle;
        if !self.put_goal_items(zone, gate, second_gate) {
            self.gate_puzzles[gate] = None;
            self.second_puzzles[second_gate] = None;
            return false;
        }
        self.use_item(Some(needed));
        self.use_item(Some(second_needed));
        true
    }

    /// 0x4179C0.
    fn put_goal_items(&mut self, zone: u16, gate: usize, second_gate: usize) -> bool {
        let need = self.puzzle_item(self.gate_puzzles[gate]);
        let second_need = self.puzzle_item(self.second_puzzles[second_gate]);
        let [give, second_give] = self.goal_items();
        if !self.locks_free(zone) {
            return false;
        }
        let character = self.pick_character(zone);
        if !self.needs_item(need, zone) || !self.gives_item(give, zone) {
            return false;
        }
        if character.is_some() {
            if self
                .place_on_random_hotspot(character, zone, kind::CHARACTER)
                .is_none()
            {
                return false;
            }
        } else {
            let placed = self
                .place_on_random_hotspot(give, zone, kind::ITEM)
                .is_some();
            if placed {
                self.use_item(need);
                self.use_item(give);
            }
            let second_needed = self.needs_second_item(second_need, zone);
            let second_placed = self
                .place_on_random_hotspot(second_give, zone, kind::ITEM)
                .is_some();
            if second_needed && second_placed {
                self.use_item(second_need);
                self.use_item(second_give);
            }
            if !(placed && second_needed && second_placed) {
                for item in [need, give, second_need, second_give] {
                    self.release_item(item);
                }
                return false;
            }
        }
        self.last = Last {
            given: give,
            needed: need,
            hotspot_item: character,
            gate: Some(gate),
            second_given: second_give,
            second_needed: second_need,
            second_gate: Some(second_gate),
        };
        self.use_locks(zone);
        true
    }

    /// The first part of 0x41C9E0: a zone for each item to find.
    fn find_zones_of_planet(&mut self, plan: &mut Plan) -> bool {
        self.finds.insert(
            0,
            Find {
                ring: WEAPON_RING,
                item: weapon::FORCE,
            },
        );
        self.finds.insert(
            0,
            Find {
                ring: MAP_RING,
                item: Rules::of(self.data.kind).locator,
            },
        );
        self.place_finds(plan)
    }

    /// The second part of 0x41C9E0: a kind 1 zone for each other cell of the plan, with some
    /// distance between the teleporters.
    fn walkthru_zones(&mut self, plan: &Plan) -> bool {
        let nearest = match self.options.world_size {
            1 | 2 => Some(1),
            3 => Some(2),
            _ => None,
        };
        let mut teleporters = 0;
        let mut last: Option<Point> = None;
        let mut saved = None;
        for point in plan::cells() {
            let mark = plan.get(point);
            if !matches!(mark, NORMAL | LINE | STRIP) {
                continue;
            }
            let ring = point.ring();
            self.zones.bare_walkthru = mark == STRIP || ring < 2;
            let bare = self.zones.bare_walkthru;
            let mut zone = saved
                .filter(|_| !bare)
                .or_else(|| self.choose_zone(ring, None, None, 1));
            for choice in 0.. {
                let Some(chosen) = zone.filter(|_| choice < MOST_NEW_CHOICES) else {
                    return false;
                };
                if bare || !self.has_arrival_point(chosen) {
                    break;
                }
                let Some(nearest) = nearest.or(last.is_none().then_some(0)) else {
                    break;
                };
                let too_near = last.is_some_and(|last| {
                    last.x.abs_diff(point.x) <= nearest && last.y.abs_diff(point.y) <= nearest
                });
                if !too_near {
                    teleporters += 1;
                    last = Some(point);
                    saved = None;
                    break;
                }
                saved = Some(chosen);
                zone = self.choose_zone(ring, None, None, 1);
            }
            if let Some(zone) = zone {
                self.put_walkthru(point.index(), zone);
                saved = saved.filter(|&saved| saved != zone);
            }
        }
        if let (1, Some(last)) = (teleporters, last) {
            self.zones.bare_walkthru = true;
            if let Some(zone) = self.choose_zone(last.ring(), None, None, 1) {
                self.put_walkthru(last.index(), zone);
            }
        }
        true
    }

    /// The four cells of Dagobah, with Yoda in one of them (0x420F60).
    fn dagobah(&mut self, goal: u16) -> [Cell; 4] {
        let roll = self.dice.roll();
        let (place, zone, hotspot) = place_of_yoda(goal, roll);
        let yoda = Rules::of(self.data.kind).goal_giver_face;
        let places = self.hotspots_of_kind(zone, kind::CHARACTER);
        let chosen = match hotspot {
            Some(at) => places.into_iter().find(|&index| {
                let hotspot = &self.hotspots(zone)[index];
                (hotspot.x, hotspot.y) == at
            }),
            None if places.is_empty() => None,
            None => Some(places[self.dice.below(places.len())]),
        };
        if let Some(index) = chosen {
            self.put_on_hotspot(zone, index, yoda);
        }
        self.draw_items(zone);
        let first_item = self.puzzle_item(self.second_puzzles[0]);
        std::array::from_fn(|index| {
            let (point, zone) = DAGOBAH[index];
            let cell = Cell {
                zone: Some(zone),
                has_zone_pointer: true,
                kind: self.cells[point.index()].kind,
                ..Cell::default()
            };
            if index == place {
                Cell {
                    kind: Some(Rules::of(self.data.kind).goal_giver_kind),
                    hotspot_item: Some(yoda),
                    given_item: first_item,
                    ..cell
                }
            } else {
                cell
            }
        })
    }
}
