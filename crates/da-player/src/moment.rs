//! Scripts that work only at the right moment: a character that moves must be on a cell when
//! the hero starts them, as the animal of Yoda Stories that flies past a tower.

use da_engine::{Buttons, Command, Event, GameState, OBJECT_LAYER};
use da_formats::GameData;
use da_formats::action::Action;
use da_formats::opcode::{conditions as c, instructions as i};

use crate::route::position;

/// The values that a script gives to the numbers of its zone, and the conditions that look
/// at them.
const NUMBERS: [(u16, u16); 3] = [
    (i::SET_COUNTER, c::COUNTER_IS),
    (i::SET_SECTOR_COUNTER, c::SECTOR_COUNTER_IS),
    (i::SET_RANDOM, c::RANDOM_IS),
];

/// Whether the script `action` of the zone starts other scripts that want a character on a
/// cell, and none of them runs when the hero holds `buttons` now.
pub fn is_wrong(game: &GameData, state: &GameState, action: usize, buttons: Buttons) -> bool {
    /// The starts of the scripts show in this many ticks.
    const AHEAD: usize = 2;
    let zone = state.world.zone;
    let waiting = waiting_scripts(game, state, action);
    if waiting.is_empty() {
        return false;
    }
    let mut state = state.clone();
    for _ in 0..AHEAD {
        let tick = state.apply(game, Command::Tick(buttons));
        let runs = tick.events.iter().any(|event| {
            matches!(event, Event::ActionStarted { zone: in_zone, action }
                if *in_zone == zone && waiting.contains(action))
        });
        if runs {
            return false;
        }
        state = tick.state;
    }
    true
}

fn waiting_scripts(game: &GameData, state: &GameState, action: usize) -> Vec<usize> {
    let world = &state.world;
    let actions = game.actions.get(&world.zone).map_or(&[][..], Vec::as_slice);
    let Some(first) = actions.get(action) else {
        return Vec::new();
    };
    let enabled = &world.zone_state().actions_enabled;
    actions
        .iter()
        .enumerate()
        .filter(|&(index, other)| {
            index != action
                && enabled.get(index) == Some(&true)
                && starts(first, other)
                && other_layers_fit(state, other)
                && waits_for_character(game, state, other)
        })
        .map(|(index, _)| index)
        .collect()
}

fn starts(first: &Action, other: &Action) -> bool {
    first.instructions.iter().any(|set| {
        NUMBERS.iter().any(|&(instruction, condition)| {
            set.opcode == instruction
                && other.conditions.iter().any(|wanted| {
                    wanted.opcode == condition && wanted.arguments[0] == set.arguments[0]
                })
        })
    })
}

/// The marks that `action` wants on the floor and the roof of the zone are there: they show
/// what the hero did before.
fn other_layers_fit(state: &GameState, action: &Action) -> bool {
    let zone = state.world.zone_state();
    action.conditions.iter().all(|condition| {
        let [tile, x, y, layer, _] = condition.arguments;
        let layer = usize::try_from(layer).unwrap_or(OBJECT_LAYER);
        condition.opcode != c::TILE_AT_IS
            || layer == OBJECT_LAYER
            || position(x, y).is_some_and(|at| zone.tile(at, layer) == u16::try_from(tile).ok())
    })
}

/// A condition of `action` wants the picture of a living character on a cell.
fn waits_for_character(game: &GameData, state: &GameState, action: &Action) -> bool {
    let characters = &state.world.zone_state().characters;
    action
        .conditions
        .iter()
        .filter(|condition| {
            condition.opcode == c::TILE_AT_IS
                && usize::try_from(condition.arguments[3]).ok() == Some(OBJECT_LAYER)
        })
        .filter_map(|condition| u16::try_from(condition.arguments[0]).ok())
        .any(|tile| {
            characters
                .iter()
                .filter(|placed| placed.enabled)
                .filter_map(|placed| game.characters.get(&placed.character?))
                .any(|character| character.frames.contains(&Some(tile)))
        })
}
