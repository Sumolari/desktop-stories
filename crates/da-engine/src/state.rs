use std::time::Duration;

use da_formats::GameData;

use crate::input::Buttons;
use crate::rng::Rng;
use crate::world::{Direction, Position, Step, World};

/// Time of one tick. The original timing is not known; this is the engine's choice.
pub const TICK: Duration = Duration::from_millis(50);
/// Ticks between two steps of the hero while a direction is held.
pub const WALK_TICKS: u8 = 4;

/// Everything that decides what happens next. Two equal states that get the same
/// buttons always give equal next states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameState {
    /// Number of ticks since the start.
    pub tick: u64,
    /// For the random parts of the game. Kept in the state so that a replay gives the same
    /// results.
    pub rng: Rng,
    pub world: World,
    /// Ticks until the hero can take the next step.
    pub walk_cooldown: u8,
}

/// What happened during one tick, for tests and traces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Moved {
        to: Position,
    },
    /// The hero turned to `facing`, but could not move.
    Blocked {
        facing: Direction,
    },
    ChangedZone {
        from: u16,
        to: u16,
    },
}

/// The result of one tick: the buttons that were held, what happened, and the new state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tick {
    pub input: Buttons,
    pub events: Vec<Event>,
    pub state: GameState,
}

/// When more than one direction is held, the first one in this list wins.
const DIRECTION_PRIORITY: [(Buttons, Direction); 4] = [
    (Buttons::UP, Direction::Up),
    (Buttons::DOWN, Direction::Down),
    (Buttons::LEFT, Direction::Left),
    (Buttons::RIGHT, Direction::Right),
];

impl GameState {
    /// The state at tick 0, with the hero in `zone`. Returns `None` if the zone does not exist
    /// or has no free cell.
    #[must_use]
    pub fn new(game: &GameData, zone: u16, seed: u64) -> Option<Self> {
        Some(Self {
            tick: 0,
            rng: Rng::new(seed),
            world: World::new(game, zone)?,
            walk_cooldown: 0,
        })
    }

    /// The state one tick later, when `input` is held during this tick.
    #[must_use]
    pub fn step(&self, game: &GameData, input: Buttons) -> Tick {
        let mut state = self.clone();
        let mut events = Vec::new();
        state.tick += 1;
        state.walk_cooldown = state.walk_cooldown.saturating_sub(1);

        let direction = DIRECTION_PRIORITY
            .iter()
            .find(|(button, _)| input.contains(*button))
            .map(|(_, direction)| *direction);
        if let Some(direction) = direction
            && state.walk_cooldown == 0
        {
            state.walk_cooldown = WALK_TICKS;
            let from = state.world.zone;
            events.push(match state.world.walk(game, direction) {
                Step::Moved => Event::Moved {
                    to: state.world.hero.position,
                },
                Step::Blocked => Event::Blocked { facing: direction },
                Step::ChangedZone => Event::ChangedZone {
                    from,
                    to: state.world.zone,
                },
            });
        }
        Tick {
            input,
            events,
            state,
        }
    }

    /// Steps once for each input, and returns every tick in order.
    #[must_use]
    pub fn run(&self, game: &GameData, inputs: impl IntoIterator<Item = Buttons>) -> Vec<Tick> {
        let mut state = self.clone();
        inputs
            .into_iter()
            .map(|input| {
                let tick = state.step(game, input);
                state = tick.state.clone();
                tick
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::InputScript;
    use crate::test_game::game;

    #[test]
    fn step_does_not_change_the_current_state() {
        let game = game();
        let start = GameState::new(&game, 0, 1).unwrap();
        let before = start.clone();
        let tick = start.step(&game, Buttons::LEFT);
        assert_eq!(start, before);
        assert_eq!(tick.state.tick, 1);
        assert_eq!(
            tick.events,
            [Event::Moved {
                to: Position { x: 0, y: 1 }
            }]
        );
    }

    #[test]
    fn holding_a_direction_steps_every_walk_ticks() {
        let game = game();
        let start = GameState::new(&game, 1, 0).unwrap();
        let ticks = start.run(&game, std::iter::repeat_n(Buttons::RIGHT, 9));
        let moving: Vec<u64> = ticks
            .iter()
            .filter(|tick| !tick.events.is_empty())
            .map(|tick| tick.state.tick)
            .collect();
        let walk = u64::from(WALK_TICKS);
        assert_eq!(moving, [1, 1 + walk, 1 + 2 * walk]);
    }

    #[test]
    fn up_wins_over_left() {
        let game = game();
        let start = GameState::new(&game, 0, 0).unwrap();
        let tick = start.step(&game, Buttons::UP.with(Buttons::LEFT));
        assert_eq!(tick.events, [Event::ChangedZone { from: 0, to: 1 }]);
    }

    #[test]
    fn same_start_and_inputs_give_the_same_run() {
        let game = game();
        let script = InputScript::random(5, 0, 300);
        let start = GameState::new(&game, script.zone, script.seed).unwrap();
        assert_eq!(
            start.run(&game, script.per_tick()),
            start.run(&game, script.per_tick())
        );
    }
}
