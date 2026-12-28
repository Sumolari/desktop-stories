//! A search in copies of the game: the order of the scripts of one zone that brings the game
//! forward. For locks where a wrong try costs the chance, as levers, lamps and codes.

use std::collections::{HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};

use da_engine::{
    Buttons, Command, Event, GameEnd, GameState, OBJECT_LAYER, Position, ScriptRun, Trigger,
    ZoneState,
};
use da_formats::GameData;
use da_formats::opcode::{conditions as c, instructions as i};

use crate::goals::{Deed, Goal, Key, zone_goals};
use crate::route::{Atlas, position, trigger_at};

/// A deed of the hero from a cell.
#[derive(Debug, Clone, Copy)]
pub struct Step {
    pub key: Key,
    pub deed: Deed,
    pub from: Position,
}

/// The search looks at not more copies of the game than this.
const MOST_COPIES: usize = 400;
const MOST_STEPS: usize = 9;
/// A locked zone has at least so many scripts to choose from.
const FEWEST_CHOICES: usize = 2;

/// The shortest list of deeds in the zone of the hero after which the game is nearer to its
/// end. `None`: the search did not find one.
pub fn find(game: &GameData, start: &GameState) -> Option<Vec<Step>> {
    // A lock of floor plates needs many steps, so it gets a search without other deeds.
    let plates = search(game, start, |step| matches!(step.deed, Deed::Stand));
    match plates {
        Some((steps, Gain::Forward)) => Some(steps),
        _ => search(game, start, |_| true).map(|(steps, _)| steps),
    }
}

/// What a list of deeds brings.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gain {
    /// The game or the lock goes forward.
    Forward,
    /// One more way is open.
    Way,
}

fn search(
    game: &GameData,
    start: &GameState,
    may: impl Fn(&Step) -> bool,
) -> Option<(Vec<Step>, Gain)> {
    let Choices {
        steps: mut first,
        cells: reach,
        rooms,
        new_rooms,
    } = choices(game, start);
    first.retain(&may);
    if first.len() < FEWEST_CHOICES {
        return None;
    }
    let before = Progress::of(start);
    let mut seen = HashSet::from([hash(start)]);
    let mut open = VecDeque::from([(start.clone(), Vec::new(), first)]);
    // A lock that counts is better than one more way.
    let mut counted: Option<Vec<Step>> = None;
    let mut opened: Option<Vec<Step>> = None;
    let best = |counted: Option<Vec<Step>>, opened: Option<Vec<Step>>| {
        counted
            .map(|steps| (steps, Gain::Forward))
            .or_else(|| opened.map(|steps| (steps, Gain::Way)))
    };
    while let Some((state, done, steps_now)) = open.pop_front() {
        for step in steps_now {
            if seen.len() >= MOST_COPIES {
                return best(counted, opened);
            }
            let Some(after) = act(game, &state, step) else {
                continue;
            };
            let mut all: Vec<Step> = done.clone();
            all.push(step);
            let now = Progress::of(&after);

            let is_better = if after.world.zone == start.world.zone {
                now.is_better_than(&before)
            } else {
                now.is_better_elsewhere(&before)
                    || !start
                        .world
                        .zone_now(game, after.world.zone)
                        .is_some_and(|zone| zone.set_up)
                    || opens_once(game, &state, step)
            };
            if is_better {
                return Some((all, Gain::Forward));
            }
            if after.world.zone != start.world.zone || !seen.insert(hash(&after)) {
                continue;
            }
            let mut next = choices(game, &after);
            next.steps.retain(&may);
            if !next.new_rooms.is_subset(&new_rooms) {
                return Some((all, Gain::Forward));
            }
            if counted.is_none() && now.sector_counter != before.sector_counter {
                counted = Some(all.clone());
            }
            if opened.is_none() && (next.cells > reach || next.rooms > rooms) {
                opened = Some(all.clone());
            }
            if all.len() < MOST_STEPS {
                open.push_back((after, all, next.steps));
            }
        }
    }
    best(counted, opened)
}

/// The script of `goal` closes a way of the hero and brings nothing, as a second push on
/// the switch of a door. The goal is in the zone of the hero.
pub fn closes_way(game: &GameData, state: &GameState, goal: &Goal, from: Position) -> bool {
    /// Less than this can be one object that moved.
    const FEWER_CELLS: usize = 2;
    let step = Step {
        key: goal.key,
        deed: goal.deed,
        from,
    };
    act(game, state, step).is_some_and(|after| {
        if after.world.zone != state.world.zone
            || Progress::of(&after).is_better_than(&Progress::of(state))
        {
            return false;
        }
        let (now, then) = (choices(game, state), choices(game, &after));
        then.cells + FEWER_CELLS <= now.cells || then.rooms < now.rooms
    })
}

struct Choices {
    /// The scripts that the hero can start in his zone.
    steps: Vec<Step>,
    /// The number of cells in his reach.
    cells: usize,
    /// The number of zones behind the doors in his reach.
    rooms: usize,
    /// Those of them that are new.
    new_rooms: HashSet<u16>,
}

fn choices(game: &GameData, state: &GameState) -> Choices {
    let mut atlas = Atlas::new(game, &state.world);
    let routes = atlas.routes_here();
    let mut goals: Vec<Goal> = zone_goals(&atlas, &routes, state.world.zone);
    goals.retain(|goal| {
        !goal.again
            && matches!(goal.key, Key::Script { zone, action }
            if zone == state.world.zone && trigger(&atlas, action, goal.deed).is_some())
    });
    goals.sort_by_key(|goal| goal.cost);
    let steps = goals
        .into_iter()
        .map(|goal| Step {
            key: goal.key,
            deed: goal.deed,
            from: routes.spot(goal.node).at,
        })
        .collect();
    // A room is as good as new when the hero has an item for it now.
    let map = atlas.map().map(|map| map.current.index());
    let is_new = |zone: &u16| {
        atlas.zone(*zone).is_some_and(|there| {
            let has_item_for = || {
                atlas
                    .actions(*zone)
                    .iter()
                    .zip(&there.actions_enabled)
                    .any(|(action, enabled)| *enabled && atlas.item_use(action, map).is_some())
            };
            !there.set_up
                || state.world.yoda.is_some()
                    && *zone != state.world.zone
                    && (has_item_for() || opens_on_entry(&atlas, there, *zone))
        })
    };
    Choices {
        steps,
        cells: routes.nodes().len(),
        rooms: routes.zones().count(),
        new_rooms: routes.zones().filter(is_new).collect(),
    }
}

/// A script of the entry into `zone` takes an object away now, as at the trap door of
/// zone 378 after the gift to Jabba.
fn opens_on_entry(atlas: &Atlas, there: &ZoneState, zone: u16) -> bool {
    let entry = Trigger {
        entered: true,
        after_zone_change: true,
        ..Trigger::default()
    };
    let map = atlas.map().map(|map| map.current.index());
    atlas
        .actions(zone)
        .iter()
        .zip(&there.actions_enabled)
        .filter(|(action, enabled)| {
            **enabled
                && action
                    .conditions
                    .iter()
                    .any(|condition| condition.opcode == c::ZONE_ENTERED)
        })
        .filter(|(action, _)| atlas.can_run(action, &entry, zone, map))
        .flat_map(|(action, _)| &action.instructions)
        .filter(|command| command.opcode == i::REMOVE_TILE)
        .any(|command| {
            let [x, y, layer, ..] = command.arguments;
            usize::try_from(layer).ok() == Some(OBJECT_LAYER)
                && position(x, y).is_some_and(|at| there.tile(at, OBJECT_LAYER).is_some())
        })
}

fn trigger(atlas: &Atlas, action: usize, deed: Deed) -> Option<Trigger> {
    let zone = atlas.world.zone;
    let action = &atlas.actions(zone)[action];
    match deed {
        Deed::Kill { .. } => None,
        Deed::Use { item, at } => Some(Trigger {
            used_item: Some((at, item)),
            ..Trigger::default()
        }),
        Deed::Swing { item, .. } => {
            let map = atlas.map().map(|map| map.current.index());
            let (_, at) = atlas.item_use(action, map)?;
            Some(Trigger {
                used_item: Some((at, item)),
                ..Trigger::default()
            })
        }
        Deed::Bump(_) | Deed::Stand => {
            let (trigger, _, _) = trigger_at(action)?;
            (trigger != Trigger::default()).then_some(trigger)
        }
    }
}

/// The game after a deed, when all its scripts and texts are at their end. `None`: they do
/// not come to an end.
fn act(game: &GameData, state: &GameState, step: Step) -> Option<GameState> {
    const LONGEST: usize = 600;
    /// Scripts that wait for a counter run in these ticks.
    const QUIET_TICKS: usize = 3;
    let Key::Script { zone, action } = step.key else {
        return None;
    };
    let atlas = Atlas::new(game, &state.world);
    let trigger = trigger(&atlas, action, step.deed)?;
    let health = state.world.health;
    let mut state = state.clone();
    state.world.hero.position = step.from;
    state.script = Some(ScriptRun::new(zone, trigger));
    let mut quiet = 0;
    for tick in 0..LONGEST {
        if state.controls.end_screen.is_some() || state.world.ended.is_some() {
            return Some(state);
        }
        let press = |button: Buttons| {
            if tick % 2 == 0 { button } else { Buttons::NONE }
        };
        let buttons = if state.message.is_some() {
            press(Buttons::ACTION)
        } else if state.found_item.is_some() {
            press(Buttons::ATTACK)
        } else {
            Buttons::NONE
        };
        let outcome = state.apply(game, Command::Tick(buttons));
        let runs = outcome
            .events
            .iter()
            .any(|event| matches!(event, Event::ActionStarted { .. }));
        state = outcome.state;
        state.world.health = health;
        let busy = runs
            || state.script.is_some()
            || state.wait > 0
            || state.message.is_some()
            || state.found_item.is_some()
            || state.leaving.is_some();
        quiet = if busy { 0 } else { quiet + 1 };
        if quiet > QUIET_TICKS {
            return Some(state);
        }
    }
    None
}

/// The way of `step` to another room does not come back.
fn opens_once(game: &GameData, state: &GameState, step: Step) -> bool {
    let Key::Script { zone, action } = step.key else {
        return false;
    };
    let atlas = Atlas::new(game, &state.world);
    atlas
        .actions(zone)
        .get(action)
        .is_some_and(|action| atlas.opens_once(action, zone))
}

/// What the hero reached.
struct Progress {
    won: bool,
    solved: usize,
    items: usize,
    hotspots: usize,
    sector_counter: i16,
}

impl Progress {
    fn of(state: &GameState) -> Self {
        let world = &state.world;
        let zone = world.zone_state();
        Self {
            won: world.ended == Some(GameEnd::Won),
            solved: world
                .map
                .iter()
                .flat_map(|map| &map.cells)
                .map(|cell| usize::from(cell.solved) + usize::from(cell.finished))
                .sum(),
            items: world.inventory.len(),
            hotspots: zone
                .hotspots
                .iter()
                .filter(|hotspot| hotspot.enabled != 0)
                .count(),
            sector_counter: zone.sector_counter,
        }
    }

    const fn is_better_than(&self, before: &Self) -> bool {
        self.is_better_elsewhere(before)
            || self.hotspots > before.hotspots && self.items >= before.items
    }

    /// As [`Self::is_better_than`], when the hero is in another zone now: the hotspots of
    /// two zones cannot be compared.
    const fn is_better_elsewhere(&self, before: &Self) -> bool {
        self.won || self.solved > before.solved || self.items > before.items
    }
}

/// All that the scripts of the zone look at.
pub fn hash(state: &GameState) -> u64 {
    let mut hasher = DefaultHasher::new();
    let world = &state.world;
    let zone = world.zone_state();
    world.zone.hash(&mut hasher);
    world.inventory.hash(&mut hasher);
    zone.zone.cells.hash(&mut hasher);
    zone.actions_enabled.hash(&mut hasher);
    (zone.counter, zone.sector_counter, zone.random).hash(&mut hasher);
    for hotspot in &zone.hotspots {
        (hotspot.enabled, hotspot.argument).hash(&mut hasher);
    }
    for placed in &zone.characters {
        (placed.enabled, placed.character).hash(&mut hasher);
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use da_formats::action::Action;

    use super::*;
    use crate::route::tests::{command, yoda_game};

    const FLOOR: i16 = 0;
    const PRESSED: i16 = 3;

    /// Floor plates at (0, 2) and (1, 2) must be down before the plate at (2, 2) gives an
    /// item.
    #[test]
    fn the_search_finds_the_floor_plates_that_open_a_lock() {
        let plate = |x: i16| Action {
            conditions: vec![command(c::STANDING_ON, &[x, 2, FLOOR])],
            instructions: vec![command(i::PLACE_TILE, &[x, 2, 0, PRESSED])],
        };
        let is_down = |x: i16| command(c::TILE_AT_IS, &[PRESSED, x, 2, 0]);
        let last = Action {
            conditions: vec![
                command(c::STANDING_ON, &[2, 2, FLOOR]),
                is_down(0),
                is_down(1),
            ],
            instructions: vec![command(i::ADD_ITEM, &[3]), command(i::DISABLE_ACTION, &[])],
        };
        let game = yoda_game(vec![plate(0), plate(1), last], Vec::new());
        let state = GameState::new(&game, 0, 1).unwrap();
        let steps = find(&game, &state).expect("a way through the lock");
        assert_eq!(steps.last().map(|step| step.from), position(2, 2));
        let mut plates: Vec<usize> = steps[..2].iter().map(|step| step.from.x).collect();
        plates.sort_unstable();
        assert_eq!(plates, [0, 1]);
    }

    #[test]
    fn the_hotspots_of_another_zone_are_not_a_progress() {
        let progress = |hotspots: usize, items: usize| Progress {
            won: false,
            solved: 0,
            items,
            hotspots,
            sector_counter: -1,
        };
        assert!(progress(3, 1).is_better_than(&progress(2, 1)));
        assert!(!progress(3, 1).is_better_elsewhere(&progress(2, 1)));
        assert!(progress(0, 2).is_better_elsewhere(&progress(2, 1)));
    }
}
