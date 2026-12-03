//! The game state and its rules. This crate does not draw, play sound or read input:
//! the front end calls it and shows the result.

mod world;

pub use world::{Direction, Hero, Position, Step, World};
