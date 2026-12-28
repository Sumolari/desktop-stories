use std::fs::File;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use da_engine::Buttons;
use da_frontend::Play;
use da_player::{Intent, Player};
use da_ui_host::UiHost;
use da_ui_model::input::InputEvent;
use da_ui_model::layout::Viewport;

use crate::checks::{Checks, state_hash};
use crate::hands::Hands;
use crate::look::{Look, Next};
use crate::record::{Step, Writer};
use crate::{Ending, Plan, PlayResult, Speed, Style, files};

/// The steps of the clock of a fast play.
const FAST_STEP: Duration = Duration::from_millis(27);

/// The steps before each frame of a fast play. A fixed number, so that a seed gives the same
/// play on each computer.
const FAST_STEPS: u32 = 10;

/// The ticks between two states in the record.
const STATE_TICKS: u64 = 20;

/// The clock of the game stopped when there is no tick for this time.
const NO_TICK: Duration = Duration::from_secs(20);

/// The mean number of ticks between two looks around.
const LOOK_TICKS: u64 = 250;

/// The time of the play goes on after the end of the game, so that the end screens show.
const AFTER_END: Duration = Duration::from_secs(3);

/// Starts the world of the plan with its options.
pub fn start_world(plan: &Plan, play: &mut Play, time: Duration) {
    play.set_games_won(plan.games_won);
    play.set_world_size(plan.world_size);
    play.set_difficulty(plan.difficulty);
    play.set_tick_length(plan.tick_length);
    play.new_world_from_seed_command(plan.seed, time);
}

/// Plays one world.
pub struct Pilot {
    plan: Plan,
    folder: PathBuf,
    record: File,
    log: File,
    writer: Writer,
    player: Player,
    hands: Hands,
    /// The last intent in the log.
    intent: Option<Intent>,
    look: Option<Look>,
    /// Random numbers for the looks around, not those of the game.
    random: u64,
    checks: Checks,
    viewport: Option<Viewport>,
    time: Duration,
    /// The last tick that the player saw, and its time.
    tick: Option<u64>,
    tick_time: Duration,
    last_state: u64,
    ending: Option<(Ending, Duration)>,
    /// The time in ms of each frame, without the thoughts of the player.
    frames: Vec<f32>,
    done: bool,
}

impl Pilot {
    /// Starts the play of `folder`, which has the plan. `time` is the time of the clock of
    /// the host.
    ///
    /// # Errors
    /// Tells why the plan cannot be read or a file cannot be written.
    pub fn start(folder: &Path, play: &mut Play, time: Duration) -> io::Result<Self> {
        let plan = Plan::from_text(&std::fs::read_to_string(folder.join(files::PLAN))?)
            .map_err(io::Error::other)?;
        if play.game().kind != plan.game {
            return Err(io::Error::other("the plan is for the other game"));
        }
        start_world(&plan, play, time);
        let player = match plan.style {
            Style::Solve => Player::new(),
            Style::Roam => Player::roaming(u64::from(plan.seed.unsigned_abs())),
        };
        let mut pilot = Self {
            random: u64::from(plan.seed.unsigned_abs()) + 1,
            plan,
            folder: folder.to_owned(),
            record: File::create(folder.join(files::RECORD))?,
            log: File::create(folder.join(files::LOG))?,
            writer: Writer::default(),
            player,
            hands: Hands::default(),
            intent: None,
            look: None,
            checks: Checks::default(),
            viewport: None,
            time,
            tick: None,
            tick_time: time,
            last_state: 0,
            ending: None,
            frames: Vec::new(),
            done: false,
        };
        pilot.write(&Step::Start(time))?;
        Ok(pilot)
    }

    /// Whether the play is over and its result is in the folder.
    #[must_use]
    pub const fn done(&self) -> bool {
        self.done
    }

    /// One frame of the host at `now`: the inputs of the pilot, the game and the picture.
    /// Gives what [`UiHost::frame`] gives.
    ///
    /// # Errors
    /// Tells why a file of the play cannot be written.
    pub fn frame(&mut self, host: &mut UiHost, play: &mut Play, now: Duration) -> io::Result<bool> {
        if self.done {
            return Ok(host.frame(play, self.time));
        }
        let viewport = host.ui().layout().map(|layout| layout.viewport);
        if viewport != self.viewport {
            self.viewport = viewport;
            if let Some(viewport) = viewport {
                self.write(&Step::Viewport(viewport))?;
            }
        }
        let by = match self.plan.speed {
            Speed::Real => now.saturating_sub(self.time),
            Speed::Fast => {
                for _ in 0..FAST_STEPS {
                    if self.look.is_some() || self.ending.is_some() {
                        break;
                    }
                    self.time += FAST_STEP;
                    self.write(&Step::Advance(FAST_STEP))?;
                    play.advance_to(self.time);
                    self.turn(host, play)?;
                }
                FAST_STEP
            }
        };
        self.time += by;
        self.write(&Step::Frame(by))?;
        let start = Instant::now();
        let changed = host.frame(play, self.time);
        self.frames.push(start.elapsed().as_secs_f32() * 1000.0);
        self.look_around(host, play)?;
        self.turn(host, play)?;
        self.lines(host, play)?;
        if let Some((ending, since)) = self.ending
            && self.time >= since + AFTER_END
        {
            self.finish(ending, play)?;
        }
        Ok(changed)
    }

    /// After a tick, the player decides, and the checks look at the game.
    fn turn(&mut self, host: &mut UiHost, play: &mut Play) -> io::Result<()> {
        let Some(state) = play.game_state() else {
            return Ok(());
        };
        if self.ending.is_some() {
            return Ok(());
        }
        if self.tick == Some(state.tick) {
            if self.look.is_none() && self.time > self.tick_time + NO_TICK {
                let place = format!("zone {}", state.world.zone);
                self.checks
                    .add(state.tick, "the game clock stopped", &place, "no new tick");
                self.ending = Some((Ending::Frozen, self.time));
            }
            return Ok(());
        }
        self.tick = Some(state.tick);
        self.tick_time = self.time;
        self.checks.state(play.game(), state);
        if state.tick >= self.last_state + STATE_TICKS {
            self.last_state = state.tick;
            let step = Step::State {
                tick: state.tick,
                hash: state_hash(state),
            };
            self.write(&step)?;
        }
        if self.look.is_some() {
            return Ok(());
        }
        if !host.ui().screens().is_empty() {
            self.look = Some(Look::closing());
            let events = self.hands.release();
            return self.give(events, host, play);
        }
        if state.tick >= self.plan.tick_limit {
            self.ending = Some((Ending::Limit, self.time));
            return Ok(());
        }
        let intent = self.player.decide(play.game(), state);
        if self.intent != Some(intent) {
            self.intent = Some(intent);
            let (zone, at) = (state.world.zone, state.world.hero.position);
            writeln!(
                self.log,
                "{}: zone {zone} at {},{}: {intent:?}",
                state.tick, at.x, at.y
            )?;
        }
        let other = Buttons::ACTION.with(Buttons::ATTACK).with(Buttons::PUSH);
        let walks = matches!(intent, Intent::Hold(held) if !held.without(other).is_empty());
        self.checks.play(state, walks);
        if let Intent::Stop(end) = intent {
            let ending = match end {
                da_player::Ending::Won => Ending::Won,
                da_player::Ending::Lost => Ending::Lost,
                da_player::Ending::Stuck => Ending::Stuck,
            };
            self.ending = Some((ending, self.time));
        }
        let quiet = matches!(intent, Intent::Hold(_));
        if self.plan.looks_around && quiet && self.random(LOOK_TICKS) == 0 {
            self.look = Some(Look::new(self.random(u64::MAX)));
            let events = self.hands.release();
            return self.give(events, host, play);
        }
        let view = host.ui().play_canvas().map(|canvas| canvas.view_rect());
        let events = self.hands.events(intent, play, view);
        self.give(events, host, play)
    }

    fn look_around(&mut self, host: &mut UiHost, play: &mut Play) -> io::Result<()> {
        let Some(look) = &mut self.look else {
            return Ok(());
        };
        match look.next(!host.ui().screens().is_empty(), play.paused()) {
            Next::Wait => Ok(()),
            Next::Events(events) => self.give(events, host, play),
            Next::Done => {
                self.look = None;
                self.tick_time = self.time;
                Ok(())
            }
            Next::Trapped => {
                let tick = self.tick.unwrap_or(0);
                let detail = format!("{:?}", host.ui().screens());
                self.checks
                    .add(tick, "a screen does not close", look.place, &detail);
                self.look = None;
                self.ending = Some((Ending::Frozen, self.time));
                Ok(())
            }
        }
    }

    fn give(
        &mut self,
        events: Vec<InputEvent>,
        host: &mut UiHost,
        play: &mut Play,
    ) -> io::Result<()> {
        for event in events {
            let step = Step::Input(event.clone());
            self.write(&step)?;
            host.event(play, event, self.time);
        }
        Ok(())
    }

    /// The log lines of the game and the UI go to the log file and to the checks.
    fn lines(&mut self, host: &mut UiHost, play: &mut Play) -> io::Result<()> {
        let tick = self.tick.unwrap_or(0);
        for line in play.take_log().into_iter().chain(host.take_log()) {
            self.checks.log_line(tick, &line);
            writeln!(self.log, "{tick}: {line}")?;
        }
        for line in self.player.take_trace() {
            writeln!(self.log, "  {line}")?;
        }
        Ok(())
    }

    fn finish(&mut self, ending: Ending, play: &Play) -> io::Result<()> {
        self.done = true;
        let place = play.game_state().map_or_else(String::new, |state| {
            let place = Player::explain(play.game(), state);
            format!("zone {}; {place}", state.world.zone)
        });
        self.frames.sort_unstable_by(f32::total_cmp);
        let frame = |index: usize| self.frames.get(index).copied().map_or(0.0, f64::from);
        let result = PlayResult {
            ending,
            place,
            ticks: self.tick.unwrap_or(0),
            frames: u64::try_from(self.frames.len()).unwrap_or(u64::MAX),
            slowest_frame: frame(self.frames.len().saturating_sub(1)),
            slow_frame: frame(self.frames.len() * 99 / 100),
            issues: self.checks.issues().to_vec(),
        };
        std::fs::write(self.folder.join(files::RESULT), result.to_text())
    }

    /// The step goes to the file before it runs, so that the record has it after a crash.
    fn write(&mut self, step: &Step) -> io::Result<()> {
        match self.writer.line(step) {
            Some(line) => self.record.write_all(line.as_bytes()),
            None => Ok(()),
        }
    }

    /// A random number below `limit` (xorshift).
    const fn random(&mut self, limit: u64) -> u64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        self.random % limit
    }
}
