//! The game for a page, without JavaScript types, so that native tests can check it.

use std::time::Duration;

use da_engine::{Buttons, Command, Event, GameEnd, GameState, Outcome};
use da_formats::GameData;
use da_render::{MissingTile, RgbImage};
use da_session::Session;

const SEED: u64 = 0;
/// Each press of `+` or `-` changes the tick length by this time.
const SPEED_STEP: Duration = Duration::from_millis(10);
/// The items of the "test items" button: three healing items and one harmful item.
const TEST_ITEMS: [u16; 4] = [696, 1085, 1133, 1038];

/// The keys of the buttons, by `KeyboardEvent.code`. The original game uses Shift to
/// push and Space or Insert to attack.
const KEYS: [(&str, Buttons); 10] = [
    ("ArrowUp", Buttons::UP),
    ("ArrowDown", Buttons::DOWN),
    ("ArrowLeft", Buttons::LEFT),
    ("ArrowRight", Buttons::RIGHT),
    ("Space", Buttons::ACTION),
    ("Enter", Buttons::ACTION),
    ("ShiftLeft", Buttons::PUSH),
    ("ShiftRight", Buttons::PUSH),
    ("Insert", Buttons::ATTACK),
    ("KeyA", Buttons::ATTACK),
];

#[derive(Debug)]
pub struct Play {
    game: GameData,
    /// No session shows the start-up image.
    session: Option<Session>,
    /// Lines for the player: texts of the game and results of drops.
    log: Vec<String>,
    redraw: bool,
}

impl Play {
    #[must_use]
    pub fn new(game: GameData) -> Self {
        Self {
            game,
            session: None,
            log: Vec::new(),
            redraw: true,
        }
    }

    #[must_use]
    pub fn last_zone(&self) -> u16 {
        u16::try_from(self.game.zones.len().saturating_sub(1)).unwrap_or(u16::MAX)
    }

    /// Starts a new game in `zone`, with the tick length of the current game.
    ///
    /// # Errors
    /// Returns an error when the zone does not exist or has no free cell.
    pub fn start(&mut self, zone: u16) -> Result<(), String> {
        let mut state = GameState::new(&self.game, zone, SEED)
            .ok_or_else(|| format!("zone {zone} does not exist or has no free cell"))?;
        if let Some(session) = &self.session {
            state.set_tick_length(session.state().tick_length());
        }
        self.session = Some(Session::new(state));
        self.redraw = true;
        Ok(())
    }

    /// Gives a key event at `time` of the page clock. Returns whether the key is a
    /// button of the game, so that the page does not also use it (for example to scroll).
    pub fn key(&mut self, code: &str, down: bool, time: Duration) -> bool {
        let Some(button) = button(code) else {
            return false;
        };
        let Some(session) = &mut self.session else {
            return true;
        };
        // The ticks that were due before the event run first, so that the event reaches
        // the first tick after it.
        let outcomes = session.advance_to(&self.game, time);
        if down {
            session.press(button);
        } else {
            session.release(button);
        }
        self.report(&outcomes);
        true
    }

    /// Runs the ticks that are due at `time` of the page clock. Returns whether the
    /// picture changed since the last call.
    pub fn advance_to(&mut self, time: Duration) -> bool {
        if let Some(session) = &mut self.session {
            let outcomes = session.advance_to(&self.game, time);
            self.report(&outcomes);
        }
        std::mem::take(&mut self.redraw)
    }

    /// Drops `item` on the hero before the next tick.
    pub fn drop_item(&mut self, item: u16) {
        if let Some(session) = &mut self.session {
            session.queue(Command::DropItemOnHero { item });
        }
    }

    pub fn give_test_items(&mut self) {
        if let Some(session) = &mut self.session {
            session.state_mut().world.inventory.extend(TEST_ITEMS);
            self.redraw = true;
        }
    }

    pub fn change_speed(&mut self, faster: bool) {
        if let Some(session) = &mut self.session {
            let state = session.state_mut();
            let length = if faster {
                state.tick_length().saturating_sub(SPEED_STEP)
            } else {
                state.tick_length() + SPEED_STEP
            };
            state.set_tick_length(length);
            self.redraw = true;
        }
    }

    #[must_use]
    pub fn inventory(&self) -> Vec<u16> {
        self.session
            .as_ref()
            .map_or_default(|session| session.state().world.inventory.clone())
    }

    #[must_use]
    pub fn item_name(&self, item: u16) -> String {
        self.game.tile_names.get(&item).cloned().unwrap_or_default()
    }

    /// One line about the game: zone, health, weapon and tick length.
    #[must_use]
    pub fn status(&self) -> String {
        let Some(session) = &self.session else {
            return "start-up image".to_owned();
        };
        let state = session.state();
        let world = &state.world;
        let weapon = world
            .weapon
            .and_then(|number| self.game.characters.get(&number))
            .map_or("none", |character| character.name.as_str());
        let end = match world.ended {
            None => "",
            Some(GameEnd::Won) => " · game won",
            Some(GameEnd::Lost) => " · game lost",
        };
        format!(
            "zone {} of {} · health {} · weapon {weapon} · tick {} ms{end}",
            world.zone,
            self.last_zone(),
            world.health.value(),
            state.tick_length().as_millis(),
        )
    }

    /// The lines for the player since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// The picture of the current page.
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of the zone.
    pub fn picture(&self) -> Result<RgbImage, MissingTile> {
        let image = match &self.session {
            None => self.game.startup_image.clone(),
            Some(session) => da_render::frame(&self.game, &session.scene(&self.game))?,
        };
        Ok(RgbImage::from_indexed(&image, &self.game.palette))
    }

    fn report(&mut self, outcomes: &[Outcome]) {
        for outcome in outcomes {
            self.redraw = true;
            if let Command::DropItemOnHero { item } = outcome.command {
                let name = self.item_name(item);
                if outcome.events.is_empty() {
                    self.log.push(format!("cannot drop {item} {name} now"));
                } else {
                    self.log.push(format!("dropped {item} {name}"));
                }
            }
            let said = outcome
                .events
                .iter()
                .any(|event| matches!(event, Event::Said { .. }));
            if let (true, Some(message)) = (said, &outcome.state.message) {
                self.log
                    .push(format!("{} (press Space or Enter)", message.text));
            }
        }
    }
}

fn button(code: &str) -> Option<Buttons> {
    KEYS.iter()
        .find(|(key, _)| *key == code)
        .map(|(_, button)| *button)
}

/// RGBA pixels for a canvas `ImageData`: the pixels of `image`, all opaque.
#[must_use]
pub fn rgba(image: &RgbImage) -> Vec<u8> {
    image
        .pixels
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|&[r, g, b]| [r, g, b, u8::MAX])
        .collect()
}

#[cfg(test)]
mod tests {
    use da_engine::test_game;

    use super::*;

    fn playing() -> Play {
        let mut play = Play::new(test_game::game());
        play.start(0).unwrap();
        play
    }

    #[test]
    fn a_tap_between_two_ticks_reaches_the_next_tick() {
        let mut play = playing();
        let start = Duration::from_secs(3);
        let tick = DEFAULT_TICK;
        assert!(play.advance_to(start), "a new game must be drawn");
        assert!(play.key("ArrowUp", true, start + tick / 4));
        assert!(play.key("ArrowUp", false, start + tick / 2));
        assert!(play.advance_to(start + tick));
        assert!(!play.advance_to(start + tick + tick / 2));
        assert!(!play.key("KeyQ", true, start + tick * 2), "Q is no button");
    }

    #[test]
    fn a_drop_is_reported_at_the_next_tick() {
        let mut play = playing();
        play.drop_item(9999);
        play.advance_to(Duration::ZERO);
        play.advance_to(DEFAULT_TICK);
        assert_eq!(play.take_log(), ["cannot drop 9999  now"]);
        assert_eq!(play.take_log(), Vec::<String>::new());
    }

    #[test]
    fn the_speed_stays_in_the_limits_of_the_original() {
        let mut play = playing();
        for _ in 0..20 {
            play.change_speed(true);
        }
        assert!(
            play.status().ends_with(&format!(
                "tick {} ms",
                da_engine::MIN_TICK_LENGTH.as_millis()
            )),
            "{}",
            play.status()
        );
    }

    #[test]
    fn rgba_adds_an_opaque_alpha() {
        let image = RgbImage {
            width: 2,
            height: 1,
            pixels: vec![1, 2, 3, 4, 5, 6],
        };
        assert_eq!(rgba(&image), [1, 2, 3, 255, 4, 5, 6, 255]);
    }

    const DEFAULT_TICK: Duration = da_engine::DEFAULT_TICK_LENGTH;
}
