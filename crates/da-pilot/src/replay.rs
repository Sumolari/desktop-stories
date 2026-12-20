use std::time::Duration;

use da_frontend::Play;
use da_ui_host::UiHost;

use crate::checks::state_hash;
use crate::record::{Reader, Step};
use crate::{Plan, start_world};

/// What a replay found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    /// The last tick of the record with the same state.
    pub same_until: u64,
    /// The first tick with a different state, if there is one.
    pub different_at: Option<u64>,
}

/// Plays a record again in `host`. It stops at the first different state. After a crash
/// in the play, the same crash comes here.
pub fn replay(plan: &Plan, record: &str, host: &mut UiHost, play: &mut Play) -> Replay {
    let mut time = Duration::ZERO;
    let mut reader = Reader::default();
    let mut found = Replay {
        same_until: 0,
        different_at: None,
    };
    for step in record.lines().filter_map(|line| reader.step(line)) {
        match step {
            Step::Start(start) => {
                time = start;
                start_world(plan, play, time);
            }
            Step::Advance(by) => {
                time += by;
                play.advance_to(time);
            }
            Step::Frame(by) => {
                time += by;
                host.frame(play, time);
            }
            Step::Viewport(viewport) => host.set_viewport(viewport),
            Step::Input(event) => host.event(play, event, time),
            Step::State { tick, hash } => {
                if play
                    .game_state()
                    .map(|state| (state.tick, state_hash(state)))
                    != Some((tick, hash))
                {
                    found.different_at = Some(tick);
                    return found;
                }
                found.same_until = tick;
            }
        }
    }
    found
}
