//! The pilot of the end-to-end test: it plays a whole world in a host of the Rust UI with
//! the events of a keyboard and a mouse, records the play ([`record`]) and looks for
//! problems ([`checks`]). [`replay`] plays a record again and compares the states.
//!
//! A host makes a [`Pilot`] after the start of the UI and calls [`Pilot::frame`] in place
//! of [`UiHost::frame`] until it gives an end. The folder of a play has these files:
//! `plan.txt` (the input, [`Plan`]), `record.txt`, `log.txt` and `result.txt`.
//!
//! A [`Demo`] uses the same player for people who look: random worlds, one after the other,
//! with time to read. [`LiveReplay`] shows a record at its own speed.

#![expect(clippy::similar_names, reason = "a plan, a play and its place")]

pub mod checks;
mod demo;
mod demo_options;
mod hands;
mod look;
mod mind;
mod pilot;
mod plan;
mod reading;
pub mod record;
mod recording;
mod replay;
mod result;
mod show;

pub use checks::Issue;
pub use demo::{Demo, random_game};
pub use demo_options::{DemoOptions, WorldSize};
pub use pilot::{Pilot, start_world};
pub use plan::{Plan, Speed, Style, game_of_name};
pub use replay::{LiveReplay, Replay, replay};
pub use result::{Ending, PlayResult};
pub use show::{After, Program, Show};

/// The files in the folder of a play.
pub mod files {
    pub const PLAN: &str = "plan.txt";
    pub const RECORD: &str = "record.txt";
    pub const LOG: &str = "log.txt";
    pub const RESULT: &str = "result.txt";
}
