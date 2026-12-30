use std::io;
use std::path::Path;
use std::time::Duration;

use da_frontend::Play;
use da_ui_host::UiHost;

use crate::checks::state_hash;
use crate::hands::event_of;
use crate::record::{Input, Reader, Step};
use crate::{Plan, files, start_world};

/// What a replay found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Replay {
    /// The last tick of the record with the same state.
    pub same_until: u64,
    /// The first tick with a different state, if there is one.
    pub different_at: Option<u64>,
}

impl Replay {
    fn compare(&mut self, play: &Play, tick: u64, hash: u64) {
        let now = play
            .game_state()
            .map(|state| (state.tick, state_hash(state)));
        if self.different_at.is_some() {
        } else if now == Some((tick, hash)) {
            self.same_until = tick;
        } else {
            self.different_at = Some(tick);
        }
    }
}

/// Plays a record again in `host`. It stops at the first different state. After a crash
/// in the play, the same crash comes here.
pub fn replay(plan: &Plan, record: &str, host: &mut UiHost, play: &mut Play) -> Replay {
    let mut time = Duration::ZERO;
    let mut reader = Reader::default();
    let mut found = Replay::default();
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
            Step::Input(input) => give(input, host, play, time),
            Step::State { tick, hash } => {
                found.compare(play, tick, hash);
                if found.different_at.is_some() {
                    return found;
                }
            }
        }
    }
    found
}

/// Gives the input to the UI. A window that shows no zone cannot take the mouse.
fn give(input: Input, host: &mut UiHost, play: &mut Play, time: Duration) {
    if let Some(event) = event_of(input, play, host.ui().view_rect()) {
        host.event(play, event, time);
    }
}

/// Shows the record of a play in the window of a host, at the speed of the play.
pub struct LiveReplay {
    /// The steps that did not run, the next one last.
    steps: Vec<Step>,
    /// The times of the host and of the record at the start.
    start: (Duration, Duration),
    time: Duration,
    found: Replay,
    log: Vec<String>,
}

impl LiveReplay {
    /// The plan of the play in `folder`.
    ///
    /// # Errors
    /// Tells why the plan cannot be read.
    pub fn plan(folder: &Path) -> io::Result<Plan> {
        let text = std::fs::read_to_string(folder.join(files::PLAN))?;
        Plan::from_text(&text).map_err(io::Error::other)
    }

    /// Starts the play in `folder` again. `play` is a new game with the default options.
    ///
    /// # Errors
    /// Tells why the files cannot be read, or that `play` has other game files.
    pub fn start(folder: &Path, play: &mut Play, now: Duration) -> io::Result<Self> {
        let plan = Self::plan(folder)?;
        let game = play.game();
        if game.kind != plan.game || (plan.language.is_some() && plan.language != game.language) {
            let needs = format!("the record needs {:?}, {:?}", plan.game, plan.language);
            return Err(io::Error::other(needs));
        }
        let record = std::fs::read_to_string(folder.join(files::RECORD))?;
        let mut reader = Reader::default();
        let mut steps: Vec<Step> = record
            .lines()
            .filter_map(|line| reader.step(line))
            .collect();
        steps.reverse();
        let Some(Step::Start(time)) = steps.pop() else {
            return Err(io::Error::other("the record has no start"));
        };
        start_world(&plan, play, time);
        Ok(Self {
            steps,
            start: (now, time),
            time,
            found: Replay::default(),
            log: Vec::new(),
        })
    }

    /// Whether the record is at its end.
    #[must_use]
    pub const fn done(&self) -> bool {
        self.steps.is_empty()
    }

    /// Whether the play was the same as the record until now.
    #[must_use]
    pub const fn found(&self) -> Replay {
        self.found
    }

    /// The lines for the log of the host since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// One frame of the host at `now`: all the steps of the record until then. The host gets
    /// the same frames as in the record, also on a screen with another rate, because the UI
    /// can change the game in each frame. Gives what [`UiHost::frame`] gives.
    pub fn frame(&mut self, host: &mut UiHost, play: &mut Play, now: Duration) -> bool {
        let (host_start, record_start) = self.start;
        let until = record_start + now.saturating_sub(host_start);
        let mut changed = false;
        while let Some(step) = self.steps.pop() {
            match step {
                Step::Frame(by) | Step::Advance(by) if self.time + by > until => {
                    self.steps.push(step);
                    break;
                }
                Step::Frame(by) => {
                    self.time += by;
                    if self.next_frame_is_due(until) {
                        host.frame_without_picture(play, self.time);
                    } else {
                        changed = host.frame(play, self.time);
                    }
                }
                Step::Advance(by) => {
                    self.time += by;
                    play.advance_to(self.time);
                }
                Step::Input(input) => give(input, host, play, self.time),
                Step::State { tick, hash } => self.compare(play, tick, hash),
                Step::Start(_) | Step::Viewport(_) => {}
            }
            if self.done() {
                let tick = self.found.same_until;
                self.log.push(format!("replay: the same until tick {tick}"));
            }
        }
        changed
    }

    /// Whether the picture of this frame would show for no time: the next frame of the
    /// record comes before `until` too.
    fn next_frame_is_due(&self, until: Duration) -> bool {
        self.steps
            .iter()
            .rev()
            .find_map(|step| match step {
                Step::Frame(by) => Some(self.time + *by <= until),
                _ => None,
            })
            .unwrap_or(false)
    }

    fn compare(&mut self, play: &Play, tick: u64, hash: u64) {
        let was_same = self.found.different_at.is_none();
        self.found.compare(play, tick, hash);
        if was_same && let Some(tick) = self.found.different_at {
            self.log.push(format!("replay: different at tick {tick}"));
        }
    }
}
