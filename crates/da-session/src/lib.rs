//! A live game for front ends that run in real time: a desktop window, a browser canvas,
//! or a server. The front end tells the session which buttons the player presses and
//! releases, and how much time went by; the session runs the ticks that are due and
//! gives their outcomes. The session has no clock, so it runs the same everywhere and
//! tests can give it any times.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::time::Duration;

use da_engine::timer;
use da_engine::{
    Buttons, Command, Event, GameState, MouseAction, MouseEvent, Outcome, Point, Position, Scene,
};
use da_formats::GameData;

/// A walk of [`Session::walk_to`] ends after this many ticks in a row without a step of the
/// hero. Two ticks, so that one tick without a step does not end the walk.
pub const WALK_TO_BLOCKED_TICKS: u8 = 2;

/// The times of the session are on the time line of the BIOS ticks of the game timer
/// ([`GameState::timer`]): BIOS tick `n` is at [`timer::time_of`]`(n)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    state: GameState,
    held: Buttons,
    /// Commands to apply before the next tick, in order.
    queued: Vec<Command>,
    /// The time now.
    now: Duration,
    /// The time of the last tick.
    last_tick: Duration,
    /// The time of the front-end clock that [`Session::advance_to`] got last.
    time: Option<Duration>,
    /// The script waits of the last tick that have not ended, in order: the time at
    /// which each ends, and the state that the screen shows.
    waits: VecDeque<(Duration, GameState)>,
    /// The time at which the first wait of [`Self::waits`] started.
    wait_start: Duration,
    /// The walk of [`Session::walk_to`] that goes on.
    walk: Option<Walk>,
    /// The left button went up during a text, which keeps the walk of the button: the
    /// button goes up again after the text.
    release_after_text: bool,
}

/// A walk of [`Session::walk_to`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Walk {
    target: Position,
    zone: u16,
    /// The hero cell after the last tick.
    hero: Position,
    /// The ticks in a row without a step of the hero.
    still_ticks: u8,
}

fn next_to(cell: Position, other: Position) -> bool {
    cell.x.abs_diff(other.x) <= 1 && cell.y.abs_diff(other.y) <= 1
}

impl Session {
    #[must_use]
    pub fn new(state: GameState) -> Self {
        let now = timer::time_of(state.timer.free);
        Self {
            state,
            held: Buttons::NONE,
            queued: Vec::new(),
            now,
            last_tick: now,
            time: None,
            waits: VecDeque::new(),
            wait_start: now,
            walk: None,
            release_after_text: false,
        }
    }

    #[must_use]
    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// The state after the commands that wait for the next tick, or for the end of a script
    /// wait. A front end compares with it before it queues a command that depends on the
    /// pause.
    #[must_use]
    pub fn state_after_queue(&self, game: &GameData) -> Cow<'_, GameState> {
        let changes_pause =
            |command: &&Command| matches!(command, Command::Pause | Command::Active(_));
        self.queued
            .iter()
            .filter(changes_pause)
            .fold(Cow::Borrowed(&self.state), |state, &command| {
                Cow::Owned(state.apply(game, command).state)
            })
    }

    /// To change the state outside the rules, for debug tools and options such as the
    /// game speed.
    pub fn state_mut(&mut self) -> &mut GameState {
        &mut self.state
    }

    /// What the screen shows: during a script wait, the state of the wait.
    #[must_use]
    pub fn scene(&self, game: &GameData) -> Scene {
        let state = self.waits.front().map_or(&self.state, |(_, state)| state);
        Scene::new(game, state)
    }

    /// The script waits of the last tick that did not end yet. Each wait shows its own
    /// picture (see [`Session::scene`]), so the picture changes when this number changes.
    #[must_use]
    pub fn waits_left(&self) -> usize {
        self.waits.len()
    }

    /// The buttons that the player holds now.
    #[must_use]
    pub fn held(&self) -> Buttons {
        self.held
    }

    /// Presses the buttons of `buttons` that are not held, before the next tick.
    pub fn press(&mut self, buttons: Buttons) {
        let new = buttons.without(self.held);
        if !new.is_empty() {
            self.held = self.held.with(new);
            self.queue(Command::Press(new));
        }
    }

    /// Releases the buttons of `buttons` that are held, before the next tick.
    pub fn release(&mut self, buttons: Buttons) {
        let gone = self.held.common(buttons);
        if !gone.is_empty() {
            self.held = self.held.without(gone);
            self.queue(Command::Release(gone));
        }
    }

    /// Sets all held buttons at once, for front ends that read the whole keyboard: the
    /// buttons that are gone count as released, then the new ones as pressed.
    pub fn set_held(&mut self, buttons: Buttons) {
        self.release(self.held.without(buttons));
        self.press(buttons);
    }

    /// Gives a mouse message to the game before the next tick.
    pub fn mouse(&mut self, event: MouseEvent) {
        self.queue(Command::Mouse(event));
    }

    /// Applies `command` before the next tick, for example a drop of an item. A
    /// [`Command::Tick`] is applied as one extra tick. Each command is new input, so it
    /// ends the walk of [`Session::walk_to`].
    pub fn queue(&mut self, command: Command) {
        self.cancel_walk();
        if let Command::Mouse(MouseEvent {
            action: MouseAction::LeftDown | MouseAction::LeftUp,
            ..
        }) = command
        {
            self.release_after_text = false;
        }
        self.queued.push(command);
    }

    /// Walks the hero to `target`, a cell of the current zone, as the left mouse button
    /// held on that cell does: before each tick the cursor goes to the center of the
    /// cell in the view of that tick, so the walk keeps the same steps when the view
    /// moves. The walk ends, and the button goes up, after the tick in which:
    /// - the hero is on `target`;
    /// - the hero started the tick next to `target` and is not on it: the hero bumped into
    ///   what is on `target` (and talked, pushed or used it as the held button does);
    /// - the hero made no step for [`WALK_TO_BLOCKED_TICKS`] ticks in a row;
    /// - a text shows, the zone changed or the walking mode ended.
    ///
    /// New input ends the walk too: each command of [`Session::queue`] (so also of
    /// [`Session::press`], [`Session::release`] and [`Session::mouse`]),
    /// [`Session::cancel_walk`] and the next [`Session::walk_to`].
    pub fn walk_to(&mut self, target: Position) {
        self.cancel_walk();
        let hero = self.state.world.hero.position;
        if hero == target {
            return;
        }
        self.walk = Some(Walk {
            target,
            zone: self.state.world.zone,
            hero,
            still_ticks: 0,
        });
        // The new LeftDown replaces a release that waits for the end of a text, as a
        // LeftDown of `queue` does. When this walk ends during a text, `cancel_walk` sets
        // the release again.
        self.release_after_text = false;
        // The move comes first: a move without the button ends the button walk.
        let at = self.walk_pixel(target);
        for action in [MouseAction::Move, MouseAction::LeftDown] {
            self.queued.push(Command::Mouse(MouseEvent { action, at }));
        }
    }

    /// Ends the walk of [`Session::walk_to`]: the left button goes up before the next
    /// tick.
    pub fn cancel_walk(&mut self) {
        let Some(walk) = self.walk.take() else {
            return;
        };
        let at = self.walk_pixel(walk.target);
        self.release_after_text = self.state.message.is_some();
        self.queued.push(Command::Mouse(MouseEvent {
            action: MouseAction::LeftUp,
            at,
        }));
    }

    /// The target cell of the walk of [`Session::walk_to`] that goes on.
    #[must_use]
    pub fn walk_target(&self) -> Option<Position> {
        self.walk.map(|walk| walk.target)
    }

    fn walk_pixel(&self, target: Position) -> Point {
        let world = &self.state.world;
        da_engine::cell_center_in_view(world.current_zone().width, world.hero.position, target)
    }

    /// Before a tick of a walk of [`Session::walk_to`]: the cursor goes to the target cell
    /// in the view of now.
    fn aim_walk(&mut self, game: &GameData, outcomes: &mut Vec<Outcome>) {
        let Some(walk) = self.walk else {
            return;
        };
        let at = self.walk_pixel(walk.target);
        if self.state.controls.cursor != Some(at) {
            let action = MouseAction::Move;
            outcomes.push(self.apply(game, Command::Mouse(MouseEvent { action, at })));
        }
    }

    /// After a tick: ends the walk of [`Session::walk_to`] when it is at its end (see
    /// there), and after a text releases the button that went up during the text.
    fn check_walk(&mut self) {
        let state = &self.state;
        if self.release_after_text && state.message.is_none() {
            self.release_after_text = false;
            let at = state.controls.cursor.unwrap_or_default();
            let action = MouseAction::LeftUp;
            self.queued.push(Command::Mouse(MouseEvent { action, at }));
        }
        let Some(walk) = &mut self.walk else {
            return;
        };
        let hero = state.world.hero.position;
        let started_next_to_target = next_to(walk.hero, walk.target);
        if hero == walk.hero {
            walk.still_ticks = walk.still_ticks.saturating_add(1);
        } else {
            walk.hero = hero;
            walk.still_ticks = 0;
        }
        let ended = hero == walk.target
            || started_next_to_target
            || walk.still_ticks >= WALK_TO_BLOCKED_TICKS
            || state.message.is_some()
            || state.world.zone != walk.zone
            || !state.controls.walking
            || !state.controls.mouse_walk;
        if ended {
            self.cancel_walk();
        }
    }

    /// Lets `elapsed` go by: applies the queued commands, then runs the tick that is due,
    /// with the held buttons. Returns the outcomes in order.
    ///
    /// The ticks come at the times of the Windows timer of the original (see
    /// [`da_engine::timer`]). The script waits of a tick ([`Event::Wait`]) stop the original
    /// program, so no tick runs and no command applies until they end. Windows keeps one
    /// timer message at most, so a front end that is late (or waits that are long) gets
    /// one tick at once, and the next tick comes at the next time of the timer.
    pub fn advance(&mut self, game: &GameData, elapsed: Duration) -> Vec<Outcome> {
        let mut outcomes = Vec::new();
        self.now += elapsed;
        loop {
            while let Some((end, _)) = self.waits.front() {
                if *end > self.now {
                    return outcomes;
                }
                self.wait_start = *end;
                self.waits.pop_front();
            }
            for command in std::mem::take(&mut self.queued) {
                outcomes.push(self.apply(game, command));
            }
            let next = self.state.timer.next_tick(self.state.tick_length());
            if self.now < timer::time_of(next) {
                return outcomes;
            }
            let now = timer::tick_at(self.now);
            if now > next {
                self.state.timer.busy_until(now);
            }
            self.aim_walk(game, &mut outcomes);
            let outcome = self.apply(game, Command::Tick(self.held));
            self.waits = waits(&outcome);
            let waited: Duration = self.waits.iter().map(|(time, _)| *time).sum();
            self.last_tick = timer::time_of(outcome.state.timer.free).saturating_sub(waited);
            self.wait_start = self.last_tick;
            let mut end = self.last_tick;
            for (time, _) in &mut self.waits {
                end += *time;
                *time = end;
            }
            outcomes.push(outcome);
            self.check_walk();
        }
    }

    /// As [`Session::advance`], up to the time `now` of the front-end clock. A front end
    /// that gets input events with times calls this with the time of each event before
    /// it gives the event to the session: then each press and release reaches the ticks
    /// in the order in which they happened, also when many events and ticks fall into one
    /// frame. The first call only sets the time; a time before the last one does nothing.
    pub fn advance_to(&mut self, game: &GameData, now: Duration) -> Vec<Outcome> {
        let elapsed = self
            .time
            .map_or(Duration::ZERO, |time| now.saturating_sub(time));
        self.time = Some(self.time.map_or(now, |time| time.max(now)));
        self.advance(game, elapsed)
    }

    /// Applies `command` at once, without the clock. For front ends that step the game
    /// themselves, for example a command-line or MCP server.
    pub fn apply(&mut self, game: &GameData, command: Command) -> Outcome {
        let outcome = self.state.apply(game, command);
        self.state = outcome.state.clone();
        outcome
    }

    fn next_tick(&self) -> Duration {
        timer::time_of(self.state.timer.next_tick(self.state.tick_length()))
    }

    /// The time until the next tick is due, for a front end that sleeps between frames.
    #[must_use]
    pub fn until_next_tick(&self) -> Duration {
        if let Some((end, _)) = self.waits.front() {
            return end.saturating_sub(self.now);
        }
        self.next_tick().saturating_sub(self.now)
    }

    /// The part of the first script wait that went by, from 0 up to (not including) 1; `None`
    /// when no wait goes on. For a front end that draws the edge slide between its steps.
    #[must_use]
    pub fn wait_progress(&self) -> Option<f64> {
        let (end, _) = self.waits.front()?;
        let length = end.saturating_sub(self.wait_start).as_secs_f64();
        let gone = self.now.saturating_sub(self.wait_start).as_secs_f64();
        Some(if length == 0.0 {
            0.0
        } else {
            (gone / length).min(1.0)
        })
    }

    /// The part of the time between the last tick and the next one that went by, from 0
    /// up to (not including) 1: for a front end that draws movement between two ticks.
    #[must_use]
    pub fn tick_progress(&self) -> f64 {
        if !self.waits.is_empty() {
            return 0.0;
        }
        let gone = self.now.saturating_sub(self.last_tick).as_secs_f64();
        let between = self
            .next_tick()
            .saturating_sub(self.last_tick)
            .as_secs_f64();
        if between == 0.0 {
            return 0.0;
        }
        (gone / between).clamp(0.0, 1.0)
    }
}

/// The script waits of `outcome`, in order.
fn waits(outcome: &Outcome) -> VecDeque<(Duration, GameState)> {
    outcome
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Wait { time, state } => Some((*time, state.as_ref().clone())),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use da_engine::test_game;

    use super::*;
    use da_formats::action::{Action, Command as Instruction};
    use da_formats::opcode::{conditions as c, instructions as i};

    fn session() -> (GameData, Session) {
        let game = test_game::game();
        let state = GameState::new(&game, 0, 0).unwrap();
        (game, Session::new(state))
    }

    /// The usual time between two ticks: 3 BIOS ticks for the 140 ms of the game speed.
    fn usual_tick(session: &Session) -> Duration {
        timer::usual_tick_time(session.state().tick_length())
    }

    /// Lets `ticks` usual tick times go by, one at a time.
    fn advance_ticks(game: &GameData, session: &mut Session, ticks: u32) -> Vec<Outcome> {
        let tick = usual_tick(session);
        (0..ticks)
            .flat_map(|_| session.advance(game, tick))
            .collect()
    }

    #[test]
    fn ticks_run_at_the_times_of_the_timer() {
        let (game, mut session) = session();
        let tick = usual_tick(&session);
        assert_eq!(tick, timer::BIOS_TICK * 3);
        let half = tick / 2;
        assert_eq!(session.advance(&game, half), []);
        assert_eq!(session.until_next_tick(), tick.saturating_sub(half));
        assert!((session.tick_progress() - 0.5).abs() < 1e-6);
        assert_eq!(session.advance(&game, tick.saturating_sub(half)).len(), 1);
        assert!(session.tick_progress().abs() < 1e-9);
        assert_eq!(advance_ticks(&game, &mut session, 3).len(), 3);
        assert_eq!(session.state().tick, 4);
    }

    /// Windows keeps one timer message at most.
    #[test]
    fn a_late_front_end_gets_one_tick_and_the_timer_keeps_its_times() {
        let (game, mut session) = session();
        let tick = usual_tick(&session);
        assert_eq!(session.advance(&game, tick * 3 + tick / 3).len(), 1);
        assert_eq!(session.until_next_tick(), tick.saturating_sub(tick / 3));
        assert_eq!(session.advance(&game, Duration::from_secs(3600)).len(), 1);
    }

    fn commands(outcomes: &[Outcome]) -> Vec<Command> {
        outcomes.iter().map(|outcome| outcome.command).collect()
    }

    #[test]
    fn a_short_press_reaches_the_next_tick() {
        let (game, mut session) = session();
        session.press(Buttons::ACTION);
        session.release(Buttons::ACTION);
        assert_eq!(
            commands(&advance_ticks(&game, &mut session, 2)),
            [
                Command::Press(Buttons::ACTION),
                Command::Release(Buttons::ACTION),
                Command::Tick(Buttons::NONE),
                Command::Tick(Buttons::NONE),
            ]
        );
    }

    #[test]
    fn held_buttons_stay_until_released() {
        let (game, mut session) = session();
        session.set_held(Buttons::UP);
        session.press(Buttons::UP);
        assert_eq!(
            commands(&advance_ticks(&game, &mut session, 2)),
            [
                Command::Press(Buttons::UP),
                Command::Tick(Buttons::UP),
                Command::Tick(Buttons::UP),
            ],
            "a second press of a held button is not a new press"
        );
        session.set_held(Buttons::LEFT);
        assert_eq!(
            commands(&advance_ticks(&game, &mut session, 1)),
            [
                Command::Release(Buttons::UP),
                Command::Press(Buttons::LEFT),
                Command::Tick(Buttons::LEFT),
            ]
        );
    }

    #[test]
    fn events_with_times_reach_the_ticks_in_their_order() {
        let (game, mut session) = session();
        let tick = usual_tick(&session);
        let start = Duration::from_secs(5);
        assert_eq!(session.advance_to(&game, start), []);
        // Up is pressed after the first tick time, in the same frame.
        let mut outcomes = session.advance_to(&game, start + tick + tick / 4);
        session.press(Buttons::UP);
        let at = da_engine::Point { x: 1, y: 2 };
        let mouse = da_engine::MouseEvent {
            action: da_engine::MouseAction::Move,
            at,
        };
        session.mouse(mouse);
        outcomes.extend(session.advance_to(&game, start + tick * 2));
        assert_eq!(
            commands(&outcomes),
            [
                Command::Tick(Buttons::NONE),
                Command::Press(Buttons::UP),
                Command::Mouse(mouse),
                Command::Tick(Buttons::UP)
            ]
        );
        assert_eq!(
            session.advance_to(&game, start),
            [],
            "time does not go back"
        );
    }

    #[test]
    fn queued_commands_come_before_the_ticks() {
        let (game, mut session) = session();
        session.queue(Command::DropItemOnHero { item: 3 });
        let outcomes = advance_ticks(&game, &mut session, 1);
        assert_eq!(
            outcomes.iter().map(|o| o.command).collect::<Vec<_>>(),
            [
                Command::DropItemOnHero { item: 3 },
                Command::Tick(Buttons::NONE)
            ]
        );
    }

    fn instruction(opcode: u16, arguments: [i16; 5]) -> Instruction {
        Instruction {
            opcode,
            arguments,
            text: String::new(),
        }
    }

    /// The set-up of the zone puts a wall at (1, 1), waits 200 ms and removes it.
    #[test]
    fn a_wait_shows_its_state_and_stops_the_ticks_until_it_ends() {
        let mut game = test_game::game();
        let wall = i16::try_from(test_game::WALL).unwrap();
        game.actions.insert(
            0,
            vec![Action {
                conditions: vec![instruction(c::ZONE_SET_UP, [0; 5])],
                instructions: vec![
                    instruction(i::PLACE_TILE, [1, 1, 1, wall, 0]),
                    instruction(i::WAIT, [2, 0, 0, 0, 0]),
                    instruction(i::REMOVE_TILE, [1, 1, 1, 0, 0]),
                ],
            }],
        );
        let mut session = Session::new(GameState::new(&game, 0, 0).unwrap());
        let tick = usual_tick(&session);
        let wall_shown = |session: &Session| {
            let scene = session.scene(&game);
            scene.cells[scene.width + 1][1] == Some(test_game::WALL)
        };
        let mut ticks = 0;
        while !session.advance(&game, tick).iter().any(|outcome| {
            outcome
                .events
                .iter()
                .any(|event| matches!(event, Event::Wait { .. }))
        }) {
            ticks += 1;
            assert!(ticks < 20, "the set-up waits");
        }
        assert!(wall_shown(&session));
        let wait = timer::BIOS_TICK * 4;
        assert_eq!(session.until_next_tick(), wait, "200 ms in BIOS ticks");
        assert_eq!(session.wait_progress(), Some(0.0));
        assert_eq!(
            session.advance(&game, wait.saturating_sub(Duration::from_nanos(1))),
            []
        );
        assert!(
            session.wait_progress().is_some_and(|part| part > 0.99),
            "the wait ends"
        );
        assert!(wall_shown(&session));
        let after = session.advance(&game, Duration::from_nanos(1));
        assert_eq!(after.len(), 1, "the tick that fell due during the wait");
        assert!(!wall_shown(&session));
        assert_eq!(session.wait_progress(), None);
        assert_eq!(
            session.until_next_tick(),
            timer::BIOS_TICK * 2,
            "the next tick comes at the next time of the timer"
        );
    }

    const fn cell(x: usize, y: usize) -> Position {
        Position { x, y }
    }

    /// Zone 0 of the test game, 12 × 12 cells of floor without hotspots, with `objects`
    /// on the object layer. The hero stands at (1, 1) in normal play.
    fn walk_session(objects: &[(Position, u16)]) -> (GameData, Session) {
        let mut game = test_game::game();
        let size = 12;
        let zone = &mut game.zones[0];
        zone.width = size;
        zone.height = size;
        zone.cells = vec![[Some(test_game::FLOOR), None, None]; size * size];
        for &(at, tile) in objects {
            zone.cells[at.y * size + at.x][1] = Some(tile);
        }
        game.hotspots.remove(&0);
        let mut state = GameState::new(&game, 0, 0).unwrap();
        state.world.hero.position = cell(1, 1);
        let mut session = Session::new(state);
        advance_ticks(&game, &mut session, 20);
        assert_eq!(session.state().world.hero.position, cell(1, 1));
        (game, session)
    }

    fn hero(session: &Session) -> Position {
        session.state().world.hero.position
    }

    /// Runs ticks until the walk ends, at most `ticks`; returns the ticks that ran.
    fn walk_ticks(game: &GameData, session: &mut Session, ticks: u32) -> u32 {
        for tick in 1..=ticks {
            advance_ticks(game, session, 1);
            if session.walk_target().is_none() {
                return tick;
            }
        }
        panic!("the walk did not end in {ticks} ticks");
    }

    fn assert_released(game: &GameData, session: &mut Session) {
        let at = hero(session);
        advance_ticks(game, session, 3);
        let controls = &session.state().controls;
        assert!(!controls.walking && !controls.mouse_walk && !controls.left_button);
        assert_eq!(hero(session), at, "the hero stands");
    }

    #[test]
    fn walk_to_reaches_the_cell_with_the_steps_of_the_held_button() {
        let (game, mut session) = walk_session(&[]);
        session.walk_to(cell(4, 1));
        assert_eq!(
            walk_ticks(&game, &mut session, 10),
            3,
            "one cell in each tick"
        );
        assert_eq!(hero(&session), cell(4, 1));
        assert_released(&game, &mut session);

        // The view shows the cells 0 to 8 now; it moves down from the hero at row 5 on.
        session.walk_to(cell(8, 8));
        let ticks = walk_ticks(&game, &mut session, 20);
        assert_eq!(hero(&session), cell(8, 8), "also when the view moves");
        assert_eq!(ticks, 7, "diagonal steps first, then straight steps");
        assert_released(&game, &mut session);
    }

    #[test]
    fn walk_to_stops_when_the_hero_cannot_go_on() {
        let wall: Vec<_> = (0..12).map(|y| (cell(4, y), test_game::WALL)).collect();
        let (game, mut session) = walk_session(&wall);
        session.walk_to(cell(8, 1));
        walk_ticks(&game, &mut session, 10);
        assert_eq!(hero(&session), cell(3, 1));
        assert_released(&game, &mut session);
    }

    #[test]
    fn walk_to_an_object_bumps_into_it_once() {
        let (game, mut session) = walk_session(&[(cell(4, 1), test_game::ROCK)]);
        session.walk_to(cell(4, 1));
        assert_eq!(
            walk_ticks(&game, &mut session, 10),
            3,
            "two steps and a bump"
        );
        // After the bump the held button steps around the rock, as the original does.
        assert_eq!(hero(&session), cell(4, 0));
        let rock = session.state().world.zone_state().tile(cell(4, 1), 1);
        assert_eq!(rock, Some(test_game::ROCK), "no push without Shift");
        assert_released(&game, &mut session);
    }

    #[test]
    fn new_input_ends_walk_to() {
        let (game, mut session) = walk_session(&[]);
        session.walk_to(cell(8, 1));
        advance_ticks(&game, &mut session, 1);
        assert_eq!(hero(&session), cell(2, 1));
        session.queue(Command::OtherKey { down: true });
        assert_eq!(session.walk_target(), None);
        assert_released(&game, &mut session);
        assert_eq!(hero(&session), cell(2, 1));

        session.walk_to(cell(8, 1));
        advance_ticks(&game, &mut session, 1);
        session.cancel_walk();
        assert_released(&game, &mut session);
        assert_eq!(hero(&session), cell(3, 1));

        session.walk_to(cell(8, 1));
        advance_ticks(&game, &mut session, 1);
        session.walk_to(cell(4, 3));
        walk_ticks(&game, &mut session, 10);
        assert_eq!(hero(&session), cell(4, 3), "the last walk wins");
    }

    /// A walk that ended during a text keeps a release for after the text. A new walk
    /// before the tick in which a key closes the text replaces that release: after that
    /// tick only the end of the new walk releases the button.
    #[test]
    fn a_new_walk_replaces_the_release_after_a_text() {
        let (game, mut session) = walk_session(&[]);
        session.walk_to(cell(8, 1));
        advance_ticks(&game, &mut session, 1);
        session.state_mut().message = Some(da_engine::Message {
            anchor: Point { x: 100, y: 120 },
            text: "a text".into(),
            game_dialog: false,
            gives: None,
        });
        advance_ticks(&game, &mut session, 1);
        assert_eq!(session.walk_target(), None, "the text ends the walk");
        session.press(Buttons::ACTION);
        session.walk_to(cell(8, 1));
        let outcomes = advance_ticks(&game, &mut session, 1);
        assert_eq!(session.state().message, None, "the key closes the text");
        let releases = commands(&outcomes)
            .into_iter()
            .filter(|command| {
                matches!(
                    command,
                    Command::Mouse(MouseEvent {
                        action: MouseAction::LeftUp,
                        ..
                    })
                )
            })
            .count();
        assert_eq!(releases, 1, "{:?}", commands(&outcomes));
        assert_released(&game, &mut session);
    }
}
