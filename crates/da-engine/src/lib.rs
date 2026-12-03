//! The game state and its rules. This crate does not draw, play sound or read input:
//! the front end calls it and shows the result.
//!
//! [`GameState::step`] gives the next state from the current state and the buttons held
//! during one tick. It uses nothing else (no clock, no global random source), so a start
//! state and a list of inputs always give the same run.

pub mod input;
mod rng;
mod state;
#[cfg(test)]
mod test_game;
mod world;

pub use input::{Buttons, InputScript};
pub use rng::Rng;
pub use state::{Event, GameState, TICK, Tick, WALK_TICKS};
pub use world::{Direction, Hero, Position, Step, World};
