//! "Tap a tile to walk to it": in [`UiMode::Modern`], [`Play::walk_to`] walks the hero to
//! a cell of the play area. The game does not change: the walk is the walk of the left
//! mouse button held on that cell (see [`da_session::Session::walk_to`] for its steps and
//! its end).

use std::time::Duration;

use da_engine::{GameState, Point, Position};

use crate::Play;
use crate::selection::UiMode;

impl Play {
    /// In [`UiMode::Modern`]: walks the hero to the zone cell under (`x`, `y`), a pixel of
    /// the play area (0 to 287), at `time` of the front-end clock. The walk ends at the
    /// cell, at a bump, when the hero cannot go on, at a text, at a zone change, and at
    /// new input. Nothing happens in [`UiMode::Classic`], out of normal play, and for a
    /// pixel out of the zone.
    pub fn walk_to(&mut self, x: i32, y: i32, time: Duration) {
        if self.ui_mode() != UiMode::Modern || self.dialog.is_some() {
            return;
        }
        let Some(session) = &mut self.session else {
            return;
        };
        let outcomes = session.advance_to(&self.game, time);
        match walk_target(session.state(), Point { x, y }) {
            Some(target) => session.walk_to(target),
            None => session.cancel_walk(),
        }
        self.report(&outcomes);
    }

    /// Ends the walk of [`Play::walk_to`] before the next tick.
    pub fn cancel_walk(&mut self) {
        if let Some(session) = &mut self.session {
            session.cancel_walk();
        }
    }

    /// The zone cell that the walk of [`Play::walk_to`] goes to.
    #[must_use]
    pub fn walk_target(&self) -> Option<Position> {
        self.session.as_ref()?.walk_target()
    }
}

/// The cell of the zone under `at`, a pixel of the play area, in normal play.
fn walk_target(state: &GameState, at: Point) -> Option<Position> {
    let controls = &state.controls;
    let normal_play = state.message.is_none()
        && state.world.ended.is_none()
        && !controls.map_open
        && !controls.paused
        && controls.end_screen.is_none()
        && controls.carried.is_none();
    if !normal_play {
        return None;
    }
    let world = &state.world;
    let zone = world.current_zone();
    da_engine::cell_in_view(zone.width, world.hero.position, at)
        .filter(|cell| cell.x < zone.width && cell.y < zone.height)
}

#[cfg(test)]
mod tests {
    use da_engine::{Buttons, test_game};
    use da_formats::GameData;
    use da_input::{Change, Device, PointerAction, PointerEvent, Transition};

    use super::*;
    use crate::Action;

    const MS: fn(u64) -> Duration = Duration::from_millis;
    /// After the start of the game: the time of the first input of the tests.
    const START: u64 = 5000;
    /// Longer than a tick of the game.
    const TICK: u64 = 200;

    /// The test game with zone 0 as 12 × 12 cells of floor without hotspots.
    fn game() -> GameData {
        let mut game = test_game::game();
        let size = 12;
        let zone = &mut game.zones[0];
        zone.width = size;
        zone.height = size;
        zone.cells = vec![[Some(test_game::FLOOR), None, None]; size * size];
        game.hotspots.remove(&0);
        game
    }

    /// A game in normal play with the hero at (1, 1).
    fn playing(mode: UiMode) -> Play {
        let mut play = Play::new(game(), 0);
        play.set_ui_mode(mode);
        play.start(0).unwrap();
        for time in (0..START).step_by(20) {
            play.advance_to(MS(time));
        }
        let state = play.session.as_mut().unwrap().state_mut();
        state.world.hero.position = Position { x: 1, y: 1 };
        play
    }

    fn hero(play: &Play) -> Position {
        play.session.as_ref().unwrap().state().world.hero.position
    }

    /// The play-area pixel at the center of the cell (`x`, `y`), with the view at 0 0.
    fn pixel(x: i32, y: i32) -> (i32, i32) {
        (x * 32 + 16, y * 32 + 16)
    }

    fn run(play: &mut Play, from: u64, ticks: u64) {
        for tick in 1..=ticks {
            play.advance_to(MS(from + tick * TICK));
        }
    }

    #[test]
    fn a_tap_walks_the_hero_to_the_tile() {
        let mut play = playing(UiMode::Modern);
        let (x, y) = pixel(4, 1);
        play.walk_to(x, y, MS(START));
        assert_eq!(play.walk_target(), Some(Position { x: 4, y: 1 }));
        run(&mut play, START, 6);
        assert_eq!(hero(&play), Position { x: 4, y: 1 });
        assert_eq!(play.walk_target(), None);
    }

    #[test]
    fn a_key_ends_the_walk() {
        let mut play = playing(UiMode::Modern);
        let (x, y) = pixel(8, 1);
        play.walk_to(x, y, MS(START));
        run(&mut play, START, 1);
        let at = hero(&play);
        assert_ne!(at, Position { x: 1, y: 1 }, "the walk started");
        let time = MS(START + TICK + 10);
        for change in [Change::Down, Change::Up] {
            play.input(Transition {
                device: Device::program(0),
                action: Action::Button(Buttons::ATTACK),
                change,
                time,
            });
        }
        assert_eq!(play.walk_target(), None);
        run(&mut play, START + TICK, 4);
        assert_eq!(hero(&play), at, "the hero stands");
    }

    #[test]
    fn a_pointer_press_ends_the_walk() {
        let mut play = playing(UiMode::Modern);
        let (x, y) = pixel(8, 1);
        play.walk_to(x, y, MS(START));
        run(&mut play, START, 1);
        play.cancel_walk();
        assert_eq!(play.walk_target(), None);
        play.walk_to(x, y, MS(START + TICK + 10));
        assert!(play.walk_target().is_some());
        let window = da_engine::window::from_play_area(Point { x, y });
        play.pointer(PointerEvent {
            device: Device::MOUSE,
            action: PointerAction::Move,
            x: window.x,
            y: window.y,
            time: MS(START + TICK + 20),
        });
        assert_eq!(play.walk_target(), None);
    }

    #[test]
    fn classic_mode_does_not_walk_to_a_tile() {
        let mut play = playing(UiMode::Classic);
        let (x, y) = pixel(4, 1);
        play.walk_to(x, y, MS(START));
        assert_eq!(play.walk_target(), None);
        run(&mut play, START, 6);
        assert_eq!(hero(&play), Position { x: 1, y: 1 });
    }

    #[test]
    fn a_pixel_out_of_the_zone_gives_no_walk() {
        let mut play = playing(UiMode::Modern);
        play.walk_to(-1, 20, MS(START));
        assert_eq!(play.walk_target(), None);
        play.walk_to(288, 20, MS(START));
        assert_eq!(play.walk_target(), None);
    }
}
