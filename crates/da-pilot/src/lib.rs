//! The pilot of the end-to-end test: it plays a whole world in a host of the Rust UI with
//! the events of a keyboard and a mouse, records the play ([`record`]) and looks for
//! problems ([`checks`]). [`replay`] plays a record again and compares the states.
//!
//! A host makes a [`Pilot`] after the start of the UI and calls [`Pilot::frame`] in place
//! of [`UiHost::frame`] until it gives an end. The folder of a play has these files:
//! `plan.txt` (the input, [`Plan`]), `record.txt`, `log.txt` and `result.txt`.

#![expect(clippy::similar_names, reason = "a plan, a play and its place")]

pub mod checks;
mod hands;
mod look;
mod pilot;
mod plan;
pub mod record;
mod replay;
mod result;

pub use checks::Issue;
pub use pilot::{Pilot, start_world};
pub use plan::{Plan, Speed, Style, game_of_name};
pub use replay::{Replay, replay};
pub use result::{Ending, PlayResult};

/// The files in the folder of a play.
pub mod files {
    pub const PLAN: &str = "plan.txt";
    pub const RECORD: &str = "record.txt";
    pub const LOG: &str = "log.txt";
    pub const RESULT: &str = "result.txt";
}
