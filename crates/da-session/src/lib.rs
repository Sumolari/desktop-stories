//! A live game for front ends that run in real time: a desktop window, a browser canvas,
//! or a server. The front end tells the session which buttons the player presses and
//! releases, and how much time went by; the session runs the ticks that are due and
//! gives their outcomes. The session has no clock, so it runs the same everywhere and
//! tests can give it any times.

use std::collections::VecDeque;
use std::time::Duration;

use da_engine::{Buttons, Command, Event, GameState, MouseEvent, Outcome, Scene};
use da_formats::GameData;

/// When the front end falls this far behind the game (for example after the computer
/// slept), the session skips the missed ticks instead of running them all at once.
pub const MAX_LAG: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    state: GameState,
    held: Buttons,
    /// Commands to apply before the next tick, in order.
    queued: Vec<Command>,
    /// Time that went by and that no tick has used yet.
    behind: Duration,
    /// The time of the front-end clock that [`Session::advance_to`] got last.
    time: Option<Duration>,
    /// The script waits of the last tick that have not ended, in order: the time that is
    /// left of each, and the state that the screen shows.
    waits: VecDeque<(Duration, GameState)>,
}

impl Session {
    #[must_use]
    pub fn new(state: GameState) -> Self {
        Self {
            state,
            held: Buttons::NONE,
            queued: Vec::new(),
            behind: Duration::ZERO,
            time: None,
            waits: VecDeque::new(),
        }
    }

    #[must_use]
    pub fn state(&self) -> &GameState {
        &self.state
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
    /// [`Command::Tick`] is applied as one extra tick.
    pub fn queue(&mut self, command: Command) {
        self.queued.push(command);
    }

    /// Lets `elapsed` go by: applies the queued commands, then runs each tick that is
    /// due, with the held buttons. Returns the outcomes in order.
    ///
    /// The script waits of a tick ([`Event::Wait`]) stop the original program, and its timer
    /// gives no tick then. So no tick runs and no command applies until they end. Then the
    /// tick that the timer had ready runs at once if the waits lasted a tick length or
    /// more; the timer ticks that fell due during the waits are lost.
    pub fn advance(&mut self, game: &GameData, elapsed: Duration) -> Vec<Outcome> {
        let mut outcomes = Vec::new();
        let mut left = elapsed;
        loop {
            left = self.wait_out(left);
            if !self.waits.is_empty() {
                return outcomes;
            }
            for command in std::mem::take(&mut self.queued) {
                outcomes.push(self.apply(game, command));
            }
            self.behind += std::mem::take(&mut left);
            if self.behind > MAX_LAG {
                self.behind = self.state.tick_length();
            }
            if self.behind < self.state.tick_length() {
                return outcomes;
            }
            self.behind -= self.state.tick_length();
            let outcome = self.apply(game, Command::Tick(self.held));
            self.waits = waits(&outcome);
            outcomes.push(outcome);
            let waited: Duration = self.waits.iter().map(|(time, _)| *time).sum();
            if !self.waits.is_empty() {
                left = std::mem::replace(&mut self.behind, waited.min(self.state.tick_length()));
            }
        }
    }

    /// Lets up to `time` go by in the waits of the last tick. Returns the time that is left
    /// after the waits.
    fn wait_out(&mut self, mut time: Duration) -> Duration {
        while let Some((left, _)) = self.waits.front_mut() {
            if time < *left {
                *left -= time;
                return Duration::ZERO;
            }
            time -= *left;
            self.waits.pop_front();
        }
        time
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

    /// The time until the next tick is due, for a front end that sleeps between frames.
    #[must_use]
    pub fn until_next_tick(&self) -> Duration {
        if let Some((left, _)) = self.waits.front() {
            return *left;
        }
        self.state.tick_length().saturating_sub(self.behind)
    }

    /// The part of the tick length that went by since the last tick, from 0 up to (not
    /// including) 1: for a front end that draws movement between two ticks.
    #[must_use]
    pub fn tick_progress(&self) -> f64 {
        if !self.waits.is_empty() {
            return 0.0;
        }
        (self.behind.as_secs_f64() / self.state.tick_length().as_secs_f64()).clamp(0.0, 1.0)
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

    #[test]
    fn ticks_run_when_their_time_is_due() {
        let (game, mut session) = session();
        let tick = session.state().tick_length();
        assert_eq!(session.advance(&game, tick / 2), []);
        assert_eq!(
            session.until_next_tick(),
            tick.checked_sub(tick / 2).unwrap()
        );
        assert!((session.tick_progress() - 0.5).abs() < 1e-9);
        assert_eq!(session.advance(&game, tick / 2).len(), 1);
        assert!(session.tick_progress().abs() < 1e-9);
        assert_eq!(session.advance(&game, tick * 3).len(), 3);
        assert_eq!(session.state().tick, 4);
    }

    #[test]
    fn a_long_pause_skips_the_missed_ticks() {
        let (game, mut session) = session();
        assert_eq!(session.advance(&game, MAX_LAG * 10).len(), 1);
    }

    fn commands(outcomes: &[Outcome]) -> Vec<Command> {
        outcomes.iter().map(|outcome| outcome.command).collect()
    }

    #[test]
    fn a_short_press_reaches_the_next_tick() {
        let (game, mut session) = session();
        session.press(Buttons::ACTION);
        session.release(Buttons::ACTION);
        let tick = session.state().tick_length();
        assert_eq!(
            commands(&session.advance(&game, tick * 2)),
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
        let tick = session.state().tick_length();
        assert_eq!(
            commands(&session.advance(&game, tick * 2)),
            [
                Command::Press(Buttons::UP),
                Command::Tick(Buttons::UP),
                Command::Tick(Buttons::UP),
            ],
            "a second press of a held button is not a new press"
        );
        session.set_held(Buttons::LEFT);
        assert_eq!(
            commands(&session.advance(&game, tick)),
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
        let tick = session.state().tick_length();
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
        let tick = session.state().tick_length();
        let outcomes = session.advance(&game, tick);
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

    /// The set-up of the zone puts a wall at (1, 1), waits 300 ms and removes it.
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
                    instruction(i::WAIT, [3, 0, 0, 0, 0]),
                    instruction(i::REMOVE_TILE, [1, 1, 1, 0, 0]),
                ],
            }],
        );
        let mut session = Session::new(GameState::new(&game, 0, 0).unwrap());
        let tick = session.state().tick_length();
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
        assert_eq!(session.until_next_tick(), Duration::from_millis(300));
        assert_eq!(session.advance(&game, Duration::from_millis(299)), []);
        assert!(wall_shown(&session));
        let after = session.advance(&game, Duration::from_millis(1));
        assert_eq!(after.len(), 1, "the tick that fell due during the wait");
        assert!(!wall_shown(&session));
        assert_eq!(session.until_next_tick(), tick);
    }
}
