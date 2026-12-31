use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use da_formats::GameKind;
use da_frontend::Play;
use da_player::{Intent, Player};
use da_ui_host::UiHost;
use da_ui_model::layout::Viewport;

use crate::checks::state_hash;
use crate::hands::{Hands, event_of, press, scroll_text_down};
use crate::mind::{Answer, Mind};
use crate::pilot::STATE_TICKS;
use crate::reading::{Reader, Reading, Shown};
use crate::record::{Input, Step};
use crate::recording::Recording;
use crate::{DemoOptions, Ending, PlayResult, start_world};

/// The end of a game shows for this time before the next game.
const AFTER_END: Duration = Duration::from_secs(12);
/// A slow frame does not make the game jump.
const LONGEST_FRAME: Duration = Duration::from_millis(100);
/// The game waits this long for a slow thought. Then it goes on, and the hero stands still.
const LONGEST_WAIT: Duration = Duration::from_millis(400);
/// A screen that the game opens (the map at a teleporter) shows for this time.
const SCREEN_TIME: Duration = Duration::from_secs(4);
/// The clock of the game stopped when there is no tick for this time.
const NO_TICK: Duration = Duration::from_secs(20);

/// Plays random worlds one after the other, for people who look: at the speed of a player,
/// with time to read each text.
pub struct Demo {
    games: Vec<GameKind>,
    options: DemoOptions,
    record_folder: Option<PathBuf>,
    recording: Option<Recording>,
    log: Vec<String>,
    mind: Mind,
    /// Each frame waits for the player, so the same seed gives the same play.
    waits_for_mind: bool,
    hands: Hands,
    /// The last intent in the log.
    intent: Option<Intent>,
    reader: Reader,
    viewport: Option<Viewport>,
    /// The time of the host, and the time of the game: it stops while the player thinks.
    now: Duration,
    time: Duration,
    frames: u64,
    thinks_for: Duration,
    /// What showed when the player got its question.
    asked: Option<Shown>,
    tick: Option<u64>,
    tick_time: Duration,
    /// Since when a screen of the game shows.
    screen: Option<Duration>,
    /// The player does not decide twice for one tick.
    decided: Option<u64>,
    last_state: u64,
    ending: Option<(Ending, Duration)>,
    next: Option<GameKind>,
}

/// One of `games`, by chance.
#[must_use]
pub fn random_game(games: &[GameKind]) -> Option<GameKind> {
    let count = u64::try_from(games.len()).ok().filter(|&count| count > 0)?;
    games
        .get(usize::try_from(random() % count).unwrap_or(0))
        .copied()
}

/// `RandomState` has random keys of the system.
fn random() -> u64 {
    RandomState::new().hash_one(0_u8)
}

fn random_seed() -> i32 {
    // Half of the seeds, so that the generator can try the seeds after it.
    i32::try_from(random() % (1 << 30)).unwrap_or(0)
}

impl Demo {
    /// Starts a world of the game of `play`. The next games come from `games`, and `options`
    /// has their parameters. With `record`, each game gets a folder there with its plan and its
    /// record.
    ///
    /// # Errors
    /// Tells why the files of the record cannot be written.
    pub fn start(
        play: &mut Play,
        games: Vec<GameKind>,
        record: Option<&Path>,
        options: DemoOptions,
        now: Duration,
    ) -> io::Result<Self> {
        Self::start_with(play, games, record, options, now, false)
    }

    /// As [`Self::start`], and each frame waits for the player: a seed always gives the same
    /// play.
    ///
    /// # Errors
    /// As [`Self::start`].
    pub fn start_exact(
        play: &mut Play,
        games: Vec<GameKind>,
        record: Option<&Path>,
        options: DemoOptions,
        now: Duration,
    ) -> io::Result<Self> {
        Self::start_with(play, games, record, options, now, true)
    }

    fn start_with(
        play: &mut Play,
        games: Vec<GameKind>,
        record: Option<&Path>,
        options: DemoOptions,
        now: Duration,
        waits_for_mind: bool,
    ) -> io::Result<Self> {
        let mut demo = Self {
            games: options.game.map_or(games, |game| vec![game]),
            options,
            record_folder: record.map(Path::to_owned),
            recording: None,
            log: Vec::new(),
            mind: Mind::new(play.game().clone()),
            waits_for_mind,
            hands: Hands::default(),
            intent: None,
            reader: Reader::default(),
            viewport: None,
            now,
            time: now,
            frames: 0,
            thinks_for: Duration::ZERO,
            asked: None,
            tick: None,
            tick_time: now,
            screen: None,
            decided: None,
            last_state: 0,
            ending: None,
            next: None,
        };
        demo.start_game(play)?;
        Ok(demo)
    }

    fn start_game(&mut self, play: &mut Play) -> io::Result<()> {
        let seed = self.options.seed.unwrap_or_else(random_seed);
        let plan = self.options.plan(play.game(), seed);
        self.recording = match &self.record_folder {
            Some(folder) => Some(Recording::start(folder, &plan)?),
            None => None,
        };
        self.write(&Step::Start(self.time));
        play.start_over();
        start_world(&plan, play, self.time);
        self.log.push(format!(
            "demo: {:?}, seed {}, size {}, difficulty {}",
            plan.game, plan.seed, plan.world_size, plan.difficulty
        ));
        Ok(())
    }

    /// The game to play next, when it is not the game of the host: the host then starts a
    /// new demo with that game.
    #[must_use]
    pub const fn next_game(&self) -> Option<GameKind> {
        self.next
    }

    /// The lines for the log of the host since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// One frame of the host at `now`: the inputs of the player, the game and the picture.
    /// Gives what [`UiHost::frame`] gives.
    pub fn frame(&mut self, host: &mut UiHost, play: &mut Play, now: Duration) -> bool {
        let real = now.saturating_sub(self.now).min(LONGEST_FRAME);
        self.now = now;
        if self.next.is_some() {
            return host.frame(play, self.time);
        }
        self.note_viewport(host);
        let by = self.game_time(play, real);
        self.time += by;
        self.write(&Step::Frame(by));
        self.frames += 1;
        let changed = host.frame(play, self.time);
        if let Some((ending, since)) = self.ending {
            // At the tick limit, there is no end to see.
            let shows_for = match ending {
                Ending::Limit => Duration::ZERO,
                _ => AFTER_END,
            };
            if self.time >= since + shows_for {
                self.finish(ending, play);
                self.start_next(play);
            }
        } else {
            self.turn(host, play);
        }
        changed
    }

    /// The time that the game gets of `real`: it waits a short time before the tick for which
    /// the player still thinks.
    fn game_time(&mut self, play: &Play, real: Duration) -> Duration {
        if !self.mind.thinks() {
            return real;
        }
        self.thinks_for += real;
        if self.thinks_for > LONGEST_WAIT {
            return real;
        }
        let before_tick = play
            .until_next_tick()
            .unwrap_or(Duration::ZERO)
            .saturating_sub(Duration::from_nanos(1));
        real.min(before_tick)
    }

    fn note_viewport(&mut self, host: &UiHost) {
        let viewport = host.ui().layout().map(|layout| layout.viewport);
        if viewport != self.viewport {
            self.viewport = viewport;
            if let Some(viewport) = viewport {
                self.write(&Step::Viewport(viewport));
            }
        }
    }

    /// Closes a screen that the game opened, after some time. Gives whether one shows.
    fn look_at_screen(&mut self, host: &mut UiHost, play: &mut Play) -> bool {
        if host.ui().screens().is_empty() {
            self.screen = None;
            return false;
        }
        let since = *self.screen.get_or_insert(self.time);
        let mut events = self.hands.release();
        if self.time >= since + SCREEN_TIME {
            self.screen = None;
            press("Escape", "Escape", &mut events);
        }
        self.give(events, host, play);
        true
    }

    fn turn(&mut self, host: &mut UiHost, play: &mut Play) {
        if self.look_at_screen(host, play) {
            self.tick_time = self.time;
            return;
        }
        let Some(state) = play.game_state() else {
            return;
        };
        let tick = state.tick;
        if self.tick != Some(tick) {
            self.tick = Some(tick);
            self.tick_time = self.time;
            if tick >= self.last_state + STATE_TICKS {
                self.last_state = tick;
                let hash = state_hash(state);
                self.write(&Step::State { tick, hash });
            }
        } else if self.time > self.tick_time + NO_TICK {
            self.end(Ending::Frozen, host, play);
            return;
        }
        if self.mind.thinks() {
            self.hear(host, play);
            return;
        }
        if self.decided == Some(tick) {
            return;
        }
        if tick >= self.options.tick_limit() {
            self.end(Ending::Limit, host, play);
            return;
        }
        let shown = Shown::of(state);
        self.asked.clone_from(&shown);
        match self.reader.read(shown, play.hud().text.as_ref(), self.time) {
            Reading::Reads => {
                let events = self.hands.release();
                self.give(events, host, play);
            }
            Reading::Scrolls => {
                let mut events = self.hands.release();
                scroll_text_down(&mut events);
                self.give(events, host, play);
            }
            Reading::Done => {
                self.decided = Some(tick);
                self.thinks_for = Duration::ZERO;
                self.mind.ask(state);
                self.hear(host, play);
            }
        }
    }

    /// Does what the player decided, if it did.
    fn hear(&mut self, host: &mut UiHost, play: &mut Play) {
        let answer = if self.waits_for_mind {
            self.mind.wait()
        } else {
            self.mind.answer()
        };
        match answer {
            Ok(Some(answer)) => self.act(answer, host, play),
            Ok(None) if self.thinks_for > LONGEST_WAIT => {
                let events = self.hands.release();
                self.give(events, host, play);
            }
            Ok(None) => {}
            Err(()) => {
                self.log.push("demo: the player crashed".to_owned());
                self.mind = Mind::new(play.game().clone());
                self.end(Ending::Stuck, host, play);
            }
        }
    }

    fn act(&mut self, answer: Answer, host: &mut UiHost, play: &mut Play) {
        for line in answer.trace {
            self.note(&format!("  {line}"));
        }
        let shown = play.game_state().and_then(Shown::of);
        if shown != self.asked {
            // The game went on during a slow thought, and something else shows now.
            return;
        }
        let intent = match shown {
            Some(Shown::Text(_)) => Intent::CloseText,
            _ => answer.intent,
        };
        if self.intent.replace(intent) != Some(intent) {
            self.note(&format!("{}: {intent:?}", self.tick.unwrap_or(0)));
        }
        if let Intent::Stop(end) = intent {
            match end {
                da_player::Ending::Won => self.end(Ending::Won, host, play),
                da_player::Ending::Lost => self.end(Ending::Lost, host, play),
                // It knows nothing more to do: it forgets what it tried, and goes on.
                da_player::Ending::Stuck => self.mind.forget(),
            }
            return;
        }
        let events = self.hands.events(intent, play);
        self.give(events, host, play);
        self.reader.closes();
    }

    fn end(&mut self, ending: Ending, host: &mut UiHost, play: &mut Play) {
        self.ending = Some((ending, self.time));
        let events = self.hands.release();
        self.give(events, host, play);
    }

    fn finish(&mut self, ending: Ending, play: &Play) {
        let place = play.game_state().map_or_else(String::new, |state| {
            format!(
                "zone {}; {}",
                state.world.zone,
                Player::explain(play.game(), state)
            )
        });
        let ticks = self.tick.unwrap_or(0);
        self.log
            .push(format!("demo: {} after {ticks} ticks", ending.name()));
        let result = PlayResult {
            ending,
            place,
            ticks,
            frames: self.frames,
            slowest_frame: 0.0,
            slow_frame: 0.0,
            issues: Vec::new(),
        };
        self.try_record(|recording| recording.finish(&result));
    }

    fn start_next(&mut self, play: &mut Play) {
        let kind = play.game().kind;
        let next = random_game(&self.games).unwrap_or(kind);
        if next != kind {
            self.next = Some(next);
            return;
        }
        self.mind = Mind::new(play.game().clone());
        self.reader.closes();
        self.viewport = None;
        self.frames = 0;
        self.tick = None;
        self.decided = None;
        self.tick_time = self.time;
        self.last_state = 0;
        self.ending = None;
        if let Err(error) = self.start_game(play) {
            self.stop_recording(&error);
            if let Err(error) = self.start_game(play) {
                self.log.push(format!("demo: {error}"));
            }
        }
    }

    fn give(&mut self, inputs: Vec<Input>, host: &mut UiHost, play: &mut Play) {
        for input in inputs {
            if let Some(event) = event_of(input.clone(), play, host.ui().view_rect()) {
                self.write(&Step::Input(input));
                host.event(play, event, self.time);
            }
        }
    }

    fn write(&mut self, step: &Step) {
        self.try_record(|recording| recording.step(step));
    }

    fn note(&mut self, line: &str) {
        self.try_record(|recording| recording.log(line));
    }

    /// The demo goes on without a record when a file cannot be written.
    fn try_record(&mut self, write: impl FnOnce(&mut Recording) -> io::Result<()>) {
        if let Some(Err(error)) = self.recording.as_mut().map(write) {
            self.stop_recording(&error);
        }
    }

    fn stop_recording(&mut self, error: &io::Error) {
        self.log.push(format!("demo: no more records: {error}"));
        self.recording = None;
        self.record_folder = None;
    }
}
