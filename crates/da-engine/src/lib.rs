//! The game state and its rules. This crate does not draw, play sound or read input:
//! the front end calls it and shows the result.
//!
//! [`GameState::step`] gives the next state from the current state and the buttons held
//! during one tick. It uses nothing else (no clock, no global random source), so a start
//! state and a list of inputs always give the same run.

mod attack;
mod characters;
pub mod input;
mod items;
pub mod random;
mod rng;
mod script;
mod state;
#[cfg(test)]
mod test_game;
mod world;

pub use attack::{DEATH_SOUND, Swing};
pub use input::{Buttons, InputScript, Segment};
pub use items::{BANANA_TEXT, BANANA_WAVE};
pub use random::{CRand, RAND_MAX, Random, RandomGenerator, RandomKind, Sequence};
pub use rng::Rng;
pub use script::{
    EntryCheck, Message, ScriptRun, Trigger, WAIT_UNIT, ZONE_CHANGE_TICKS_BETWEEN_CHECKS,
};
pub use state::{DEFAULT_TICK_LENGTH, Event, GameState, MAX_TICK_LENGTH, MIN_TICK_LENGTH, Tick};
pub use world::{
    CharacterBump, DEFAULT_DIFFICULTY, Direction, GameEnd, Health, Hero, MAX_DIFFICULTY,
    MIN_DIFFICULTY, PlacedCharacter, Position, Push, Shot, Step, World, ZoneState,
};
