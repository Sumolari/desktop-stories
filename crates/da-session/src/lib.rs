//! A live game for front ends that run in real time: a desktop window, a browser canvas,
//! or a server. The front end tells the session which buttons the player presses and
//! releases, and how much time went by; the session runs the ticks that are due and
//! gives their outcomes. The session has no clock, so it runs the same everywhere and
//! tests can give it any times.

use std::time::Duration;

use da_engine::{Buttons, Command, GameState, Outcome, Scene};
use da_formats::GameData;

/// When the front end falls this far behind the game (for example after the computer
/// slept), the session skips the missed ticks instead of running them all at once.
pub const MAX_LAG: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    state: GameState,
    held: Buttons,
    /// Buttons pressed since the last tick. The next tick gets them even when the player
    /// released them before it, so that a short press is not lost.
    pressed: Buttons,
    /// Commands to apply before the next tick, in order.
    queued: Vec<Command>,
    /// Time that went by and that no tick has used yet.
    behind: Duration,
    /// The time of the front-end clock that [`Session::advance_to`] got last.
    time: Option<Duration>,
}

impl Session {
    #[must_use]
    pub fn new(state: GameState) -> Self {
        Self {
            state,
            held: Buttons::NONE,
            pressed: Buttons::NONE,
            queued: Vec::new(),
            behind: Duration::ZERO,
            time: None,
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

    #[must_use]
    pub fn scene(&self, game: &GameData) -> Scene {
        Scene::new(game, &self.state)
    }

    /// The buttons that the player holds now.
    #[must_use]
    pub fn held(&self) -> Buttons {
        self.held
    }

    pub fn press(&mut self, buttons: Buttons) {
        self.held = self.held.with(buttons);
        self.pressed = self.pressed.with(buttons);
    }

    pub fn release(&mut self, buttons: Buttons) {
        self.held = self.held.without(buttons);
    }

    /// Sets all held buttons at once, for front ends that read the whole keyboard. The
    /// buttons that were not held before count as pressed.
    pub fn set_held(&mut self, buttons: Buttons) {
        self.pressed = self.pressed.with(buttons.without(self.held));
        self.held = buttons;
    }

    /// Applies `command` before the next tick, for example a drop of an item. A
    /// [`Command::Tick`] is applied as one extra tick.
    pub fn queue(&mut self, command: Command) {
        self.queued.push(command);
    }

    /// Lets `elapsed` go by: applies the queued commands, then runs each tick that is
    /// due, with the held and pressed buttons. Returns the outcomes in order.
    pub fn advance(&mut self, game: &GameData, elapsed: Duration) -> Vec<Outcome> {
        let mut outcomes: Vec<Outcome> = std::mem::take(&mut self.queued)
            .into_iter()
            .map(|command| self.apply(game, command))
            .collect();
        self.behind += elapsed;
        if self.behind > MAX_LAG {
            self.behind = self.state.tick_length();
        }
        while self.behind >= self.state.tick_length() {
            self.behind -= self.state.tick_length();
            let buttons = self.held.with(self.pressed);
            self.pressed = Buttons::NONE;
            outcomes.push(self.apply(game, Command::Tick(buttons)));
        }
        outcomes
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
        self.state.tick_length().saturating_sub(self.behind)
    }

    /// The part of the tick length that went by since the last tick, from 0 up to (not
    /// including) 1: for a front end that draws movement between two ticks.
    #[must_use]
    pub fn tick_progress(&self) -> f64 {
        (self.behind.as_secs_f64() / self.state.tick_length().as_secs_f64()).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use da_engine::test_game;

    use super::*;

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

    #[test]
    fn a_short_press_reaches_the_next_tick() {
        let (game, mut session) = session();
        session.press(Buttons::ACTION);
        session.release(Buttons::ACTION);
        let tick = session.state().tick_length();
        let outcomes = session.advance(&game, tick * 2);
        assert_eq!(outcomes[0].command, Command::Tick(Buttons::ACTION));
        assert_eq!(outcomes[1].command, Command::Tick(Buttons::NONE));
    }

    #[test]
    fn held_buttons_stay_until_released() {
        let (game, mut session) = session();
        session.set_held(Buttons::UP);
        let tick = session.state().tick_length();
        let outcomes = session.advance(&game, tick * 2);
        assert!(
            outcomes
                .iter()
                .all(|outcome| outcome.command == Command::Tick(Buttons::UP))
        );
        session.set_held(Buttons::NONE);
        assert_eq!(
            session.advance(&game, tick)[0].command,
            Command::Tick(Buttons::NONE)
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
        outcomes.extend(session.advance_to(&game, start + tick * 2));
        assert_eq!(
            outcomes.iter().map(|o| o.command).collect::<Vec<_>>(),
            [Command::Tick(Buttons::NONE), Command::Tick(Buttons::UP)]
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
}
