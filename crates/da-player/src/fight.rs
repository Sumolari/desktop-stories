//! What to do near an enemy: the player tries some short plans on copies of the game and
//! takes the one with the least damage and the most hits.

use std::collections::{HashMap, HashSet, VecDeque};

use da_engine::{
    Buttons, Command, GameEnd, GameState, OBJECT_LAYER, PlacedCharacter, Position, ZoneState,
};
use da_formats::GameData;
use da_formats::tile::flags;

use crate::route::{HEADINGS, Move, Spot};
use crate::{buttons, step_buttons};

/// Enemies nearer than this, in cells, start a look ahead.
const NEAR: usize = 5;
/// The ticks of one look ahead.
const AHEAD: usize = 10;
/// The ticks of a swing and of its start.
const SWING: usize = 5;
/// The price of a step through a door that is not on the way: the enemies are still there
/// when the hero comes back. It is as much as 25 points of health.
const FLIGHT: i32 = 300;

/// The living enemies near the hero.
fn enemies<'a>(
    game: &'a GameData,
    state: &'a GameState,
) -> impl Iterator<Item = &'a PlacedCharacter> {
    state
        .world
        .zone_state()
        .characters
        .iter()
        .filter(|placed| is_enemy(game, placed))
}

/// The zone has an enemy that can hurt the hero.
pub fn has_enemies(game: &GameData, zone: &ZoneState) -> bool {
    zone.characters.iter().any(|placed| is_enemy(game, placed))
}

pub fn is_enemy(game: &GameData, placed: &PlacedCharacter) -> bool {
    placed.enabled
        && placed
            .character
            .and_then(|number| game.characters.get(&number))
            .is_some_and(|character| {
                character.damage > 0
                    && character.frames.iter().flatten().any(|&tile| {
                        game.tiles
                            .get(usize::from(tile))
                            .is_some_and(|tile| tile.has(flags::ENEMY))
                    })
            })
}

pub fn enemy_is_near(game: &GameData, state: &GameState) -> bool {
    let hero = state.world.hero.position;
    enemies(game, state).any(|placed| {
        placed.position.x.abs_diff(hero.x) <= NEAR && placed.position.y.abs_diff(hero.y) <= NEAR
    })
}

/// One short plan: the buttons of the first ticks; then the player goes on with the way.
type Try = Vec<Buttons>;

/// One swing in the heading of the hero.
pub fn swing() -> Try {
    let mut swing = vec![Buttons::NONE, Buttons::ATTACK];
    swing.extend([Buttons::NONE; SWING - 1]);
    swing
}

fn tries(armed: bool) -> Vec<Try> {
    let mut tries = vec![Vec::new(), vec![Buttons::NONE; 2]];
    let swing = swing();
    if armed {
        tries.push(swing.clone());
    }
    for heading in HEADINGS {
        let walk = buttons(heading);
        for length in [1, 2, 4] {
            let mut plan = vec![walk; length];
            if length == 4 {
                tries.push(plan.clone());
            } else if armed && !heading.is_diagonal() {
                plan.extend(&swing);
                tries.push(plan);
            }
        }
    }
    tries
}

/// The buttons for the next ticks, for the best of the short plans. Empty: go on with the
/// way.
pub fn plan(game: &GameData, state: &GameState, way: &VecDeque<(Spot, Move)>) -> Vec<Buttons> {
    best(state, |plan| score(game, state, way, plan))
}

/// The value of one point of damage to the character of a hunt. It is more than the price
/// of the hits that the hero takes for it (`fate`), else the hero keeps away from an
/// armed enemy that does not move.
const HUNT_HIT: i32 = 40;

/// The price of the exit from the zone during a hunt.
const OUTSIDE: i32 = 400;

/// The buttons for the next ticks to kill one character that is near.
pub fn hunt(game: &GameData, state: &GameState, character: usize) -> Vec<Buttons> {
    let none = VecDeque::new();
    let steps = steps_to(game, state, character);
    best(state, |plan| {
        let after = run(game, state, &none, plan).0;
        if after.world.zone != state.world.zone {
            return fate(state, &after) - OUTSIDE;
        }
        let distance = distance(&steps, &after, character).unwrap_or(0);
        fate(state, &after)
            + HUNT_HIT * (damage_of(game, &after, character) - damage_of(game, state, character))
            - 4 * i32::try_from(distance).unwrap_or(i32::MAX / 8)
    })
}

/// The steps from the hero to a living character of his zone, or the straight distance
/// when no way goes there: a shot can go where the hero cannot.
pub fn distance_to(game: &GameData, state: &GameState, character: usize) -> Option<usize> {
    distance(&steps_to(game, state, character), state, character)
}

fn distance(
    steps: &HashMap<Position, usize>,
    state: &GameState,
    character: usize,
) -> Option<usize> {
    let hero = state.world.hero.position;
    let placed = state.world.zone_state().characters.get(character)?;
    placed.character?;
    Some(steps.get(&hero).copied().unwrap_or_else(|| {
        let at = placed.position;
        at.x.abs_diff(hero.x).max(at.y.abs_diff(hero.y))
    }))
}

/// The steps from each cell of the zone to a character. The other characters do not close
/// the way: they move, or the hero kills them.
fn steps_to(game: &GameData, state: &GameState, character: usize) -> HashMap<Position, usize> {
    let zone = state.world.zone_state();
    let Some(placed) = zone.characters.get(character) else {
        return HashMap::new();
    };
    let taken: HashSet<Position> = zone
        .characters
        .iter()
        .filter(|placed| is_enemy(game, placed))
        .map(|placed| placed.position)
        .collect();
    let mut steps = HashMap::from([(placed.position, 0)]);
    let mut open = VecDeque::from([placed.position]);
    while let Some(at) = open.pop_front() {
        let next = steps[&at] + 1;
        for cell in HEADINGS.into_iter().filter_map(|heading| heading.from(at)) {
            let free = cell.x < zone.zone.width
                && cell.y < zone.zone.height
                && (zone.tile(cell, OBJECT_LAYER).is_none() || taken.contains(&cell));
            if free && !steps.contains_key(&cell) {
                steps.insert(cell, next);
                open.push_back(cell);
            }
        }
    }
    steps
}

pub const HUNT: usize = NEAR;

/// The steps of the way to a character that are left when the hunt starts. The hunt
/// looks only some steps ahead, so it can miss a sitting character behind a wall: the
/// hero goes to the end of the way first.
pub fn hunt_from(game: &GameData, state: &GameState, character: usize) -> usize {
    let sits = state
        .world
        .zone_state()
        .characters
        .get(character)
        .is_some_and(|placed| crate::route::sits(game, state.world.zone_state(), placed));
    if sits { 0 } else { HUNT }
}

/// Whether the plan hits an enemy.
pub fn hits(game: &GameData, state: &GameState, plan: &[Buttons]) -> bool {
    let after = run(game, state, &VecDeque::new(), plan).0;
    after.world.zone == state.world.zone && damage(game, &after) > damage(game, state)
}

fn best(state: &GameState, score: impl Fn(&[Buttons]) -> i32) -> Vec<Buttons> {
    tries(state.world.weapon.is_some())
        .into_iter()
        .map(|plan| (score(&plan), plan))
        // The first one wins a tie, so the order of `tries` counts.
        .rev()
        .max_by_key(|&(score, _)| score)
        .map_or_default(|(_, plan)| plan)
}

fn score(
    game: &GameData,
    start: &GameState,
    way: &VecDeque<(Spot, Move)>,
    plan: &[Buttons],
) -> i32 {
    let (state, mut left) = run(game, start, way, plan);
    pass(&mut left, &state);
    let hits = if state.world.zone == start.world.zone {
        damage(game, &state) - damage(game, start)
    } else {
        0
    };
    let flees = state.world.zone != start.world.zone
        && way.iter().all(|(spot, _)| spot.zone != state.world.zone);
    let flight = if start.world.yoda.is_some() && flees {
        FLIGHT
    } else {
        0
    };
    let to_go = left.front().map_or(0, |(spot, _)| {
        let hero = state.world.hero.position;
        spot.at.x.abs_diff(hero.x).max(spot.at.y.abs_diff(hero.y))
    }) + left.len();
    fate(start, &state) + hits - flight - 3 * i32::try_from(to_go).unwrap_or(i32::MAX / 8)
}

/// The price of the damage and of the death of the hero.
fn fate(start: &GameState, state: &GameState) -> i32 {
    let lost = i32::from(start.world.health.value()) - i32::from(state.world.health.value());
    let dead = state.world.health.is_dead() || state.world.ended == Some(GameEnd::Lost);
    -10_000 * i32::from(dead) - 12 * lost
}

/// The game after a look ahead, and the rest of the way.
fn run(
    game: &GameData,
    start: &GameState,
    way: &VecDeque<(Spot, Move)>,
    plan: &[Buttons],
) -> (GameState, VecDeque<(Spot, Move)>) {
    let mut state = start.clone();
    let mut left = way.clone();
    for tick in 0..AHEAD.max(plan.len()) {
        let held = if let Some(&held) = plan.get(tick) {
            held
        } else {
            pass(&mut left, &state);
            left.front()
                .map_or(Buttons::NONE, |&(_, step)| step_buttons(step))
        };
        state = state.apply(game, Command::Tick(held)).state;
        if state.world.zone != start.world.zone
            || state.message.is_some()
            || state.found_item.is_some()
            || state.controls.end_screen.is_some()
        {
            break;
        }
    }
    (state, left)
}

/// Removes the steps that the hero did. A way can come back to a cell after a push or a
/// pull, so the hero is never past the first of them that is not done.
pub fn pass(way: &mut VecDeque<(Spot, Move)>, state: &GameState) -> bool {
    let here = (state.world.zone, state.world.hero.position);
    let moves_object = |step: &Move| matches!(step, Move::Push(_) | Move::Pull(_));
    let most = match way.iter().position(|(_, step)| moves_object(step)) {
        // The hero stands on the next cell when the object moved.
        Some(0) => 2,
        Some(first) => first + 1,
        None => way.len(),
    };
    let Some(at) = way
        .iter()
        .take(most.min(AHEAD + 1))
        .position(|(spot, _)| (spot.zone, spot.at) == here)
    else {
        return false;
    };
    way.drain(..at);
    if let Some(&(spot, Move::Push(heading))) = way.front()
        && heading
            .from(spot.at)
            .is_some_and(|ahead| state.world.zone_state().tile(ahead, OBJECT_LAYER).is_none())
        && at == 0
    {
        way.pop_front();
    }
    true
}

/// The value of the hits on the enemies of the zone: 30 for each kill.
fn damage(game: &GameData, state: &GameState) -> i32 {
    (0..state.world.zone_state().characters.len())
        .map(|index| damage_of(game, state, index))
        .sum()
}

pub fn damage_of(game: &GameData, state: &GameState, index: usize) -> i32 {
    let Some(placed) = state.world.zone_state().characters.get(index) else {
        return 0;
    };
    placed.character.map_or(30, |number| {
        let health = game
            .characters
            .get(&number)
            .map_or(1, |character| character.health.max(1));
        i32::from(placed.damage) * 20 / i32::from(health)
    })
}

#[cfg(test)]
mod tests {
    use da_engine::Heading;

    use super::*;

    #[test]
    fn a_way_that_comes_back_does_not_jump_over_a_pull() {
        let game = da_engine::test_game::game();
        let mut state = GameState::new(&game, 0, 0).unwrap();
        let spot = |x| Spot {
            zone: state.world.zone,
            at: Position { x, y: 1 },
            map: None,
        };
        let (right, left) = (Heading::RIGHT, Heading::LEFT);
        let way = VecDeque::from([
            (spot(3), Move::Walk(right)),
            (spot(4), Move::Pull(left)),
            (spot(3), Move::Walk(left)),
            (spot(2), Move::Walk(left)),
        ]);
        let mut after = way.clone();
        state.world.hero.position = Position { x: 2, y: 1 };
        assert!(!pass(&mut after, &state));
        assert_eq!(after.len(), way.len());
        state.world.hero.position = Position { x: 4, y: 1 };
        assert!(pass(&mut after, &state));
        state.world.hero.position = Position { x: 3, y: 1 };
        assert!(pass(&mut after, &state));
        assert_eq!(after.len(), 2);
    }
}
