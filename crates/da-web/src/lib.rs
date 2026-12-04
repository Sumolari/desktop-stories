//! Desktop Adventures in a web browser. The page (`web/`) gives the bytes of the game
//! files that the player chose, the key events with their `event.timeStamp`, and the
//! `requestAnimationFrame` times; [`WebGame`] runs the ticks that are due and gives the
//! RGBA pixels for a canvas. All times are milliseconds of the page clock
//! (`performance.now()`).

use std::time::Duration;

use da_engine::{Buttons, MouseAction};
use da_formats::GameData;
use da_frontend::{Key, KeyChange, Play, TOGGLES, Toggle};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct WebGame {
    play: Play,
}

#[wasm_bindgen]
impl WebGame {
    /// Reads the game from the bytes of `desktop.daw` (or `.da_`) and `deskadv.exe` (or
    /// `.ex_`), and shows the start-up image. The arrows then start a game in
    /// `first_zone`.
    ///
    /// # Errors
    /// Returns an error when a file cannot be unpacked or decoded.
    #[wasm_bindgen(constructor)]
    pub fn new(daw: &[u8], exe: &[u8], first_zone: u16) -> Result<WebGame, JsError> {
        let game = GameData::from_bytes(daw, exe)?;
        Ok(Self {
            play: Play::new(game, first_zone),
        })
    }

    #[must_use]
    pub fn last_zone(&self) -> u16 {
        self.play.last_zone()
    }

    #[must_use]
    pub fn zone(&self) -> u16 {
        self.play.zone()
    }

    /// # Errors
    /// Returns an error when the zone does not exist or has no free cell.
    pub fn start(&mut self, zone: u16) -> Result<(), JsError> {
        self.play.start(zone).map_err(|error| JsError::new(&error))
    }

    /// Gives a key event: its `code` and `key`, whether it went down, and whether it is
    /// a repeat. Returns whether the key means something to the game.
    pub fn key(&mut self, code: &str, key: &str, down: bool, repeat: bool, time_ms: f64) -> bool {
        let Some(key) = key_of(code, key) else {
            return false;
        };
        let change = match (down, repeat) {
            (false, _) => KeyChange::Up,
            (true, false) => KeyChange::Down,
            (true, true) => KeyChange::Repeat,
        };
        self.play.key(key, change, duration(time_ms))
    }

    /// Gives a mouse event: `action` is `move`, `left-down`, `left-up` or `right-down`,
    /// and (`x`, `y`) is a pixel of the picture. Returns whether the game knows the
    /// action.
    pub fn mouse(&mut self, action: &str, x: i32, y: i32, time_ms: f64) -> bool {
        let Some((action, _)) = MouseAction::NAMES.iter().find(|(_, name)| *name == action) else {
            return false;
        };
        self.play.mouse(*action, x, y, duration(time_ms));
        true
    }

    /// Counts a frame at `time_ms` (the `requestAnimationFrame` time), runs the ticks
    /// that are due, and returns whether the picture changed.
    pub fn frame(&mut self, time_ms: f64) -> bool {
        self.play.count_frame(duration(time_ms));
        self.play.advance_to(duration(time_ms))
    }

    pub fn drop_item(&mut self, item: u16) {
        self.play.drop_item(item);
    }

    pub fn give_test_items(&mut self) {
        self.play
            .key(Key::TestItems, KeyChange::Down, Duration::ZERO);
    }

    #[must_use]
    pub fn inventory(&self) -> Vec<u16> {
        self.play.inventory()
    }

    #[must_use]
    pub fn item_name(&self, item: u16) -> String {
        self.play.item_name(item).to_owned()
    }

    #[must_use]
    pub fn status(&self) -> String {
        self.play.status()
    }

    pub fn take_log(&mut self) -> Vec<String> {
        self.play.take_log()
    }

    /// The names of all toggles, in the order of the central list.
    #[must_use]
    pub fn toggle_names() -> Vec<String> {
        TOGGLES.iter().map(|info| info.name.to_owned()).collect()
    }

    /// # Errors
    /// Returns an error when no toggle has the name.
    pub fn toggle_description(name: &str) -> Result<String, JsError> {
        let toggle: Toggle = name.parse()?;
        let info = toggle.info();
        Ok(format!(
            "{} (key {})",
            info.description,
            info.key.to_ascii_uppercase()
        ))
    }

    /// # Errors
    /// Returns an error when no toggle has the name.
    pub fn toggle_on(&self, name: &str) -> Result<bool, JsError> {
        Ok(self.play.toggles().is_on(name.parse()?))
    }

    /// # Errors
    /// Returns an error when no toggle has the name.
    pub fn set_toggle(&mut self, name: &str, on: bool) -> Result<(), JsError> {
        self.play.set_toggle(name.parse()?, on);
        Ok(())
    }

    /// The picture as a canvas `ImageData`.
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of the zone.
    pub fn picture(&self) -> Result<web_image::Picture, JsError> {
        let picture = self.play.picture()?;
        Ok(web_image::Picture {
            width: u32::try_from(picture.width)?,
            height: u32::try_from(picture.height)?,
            rgba: picture.rgba,
        })
    }
}

mod web_image {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(getter_with_clone)]
    pub struct Picture {
        pub width: u32,
        pub height: u32,
        pub rgba: Vec<u8>,
    }
}

/// The game buttons use the place of the key on the keyboard (`code`), as the original
/// game; the other keys use the character on the key (`key`), so that `+` works on every
/// keyboard layout. With Num Lock off, the number pad keys give the arrows, Home, Page
/// Up, End, Page Down and Insert as `key`, and act as these keys, as for the original
/// game. Space attacks, as in the original game, and also closes a text.
fn key_of(code: &str, key: &str) -> Option<Key> {
    let place = if code.starts_with("Numpad") && code != "NumpadEnter" {
        key
    } else {
        code
    };
    let button = match place {
        "ArrowUp" => Some(Buttons::UP),
        "ArrowDown" => Some(Buttons::DOWN),
        "ArrowLeft" => Some(Buttons::LEFT),
        "ArrowRight" => Some(Buttons::RIGHT),
        "Home" => Some(Buttons::UP_LEFT),
        "PageUp" => Some(Buttons::UP_RIGHT),
        "End" => Some(Buttons::DOWN_LEFT),
        "PageDown" => Some(Buttons::DOWN_RIGHT),
        "Space" => Some(Buttons::ACTION.with(Buttons::ATTACK)),
        "Enter" | "NumpadEnter" => Some(Buttons::ACTION),
        "ShiftLeft" | "ShiftRight" => Some(Buttons::PUSH),
        "Insert" | "KeyA" => Some(Buttons::ATTACK),
        _ => None,
    };
    if let Some(button) = button {
        return Some(Key::Button(button));
    }
    Some(match key {
        "w" | "W" => Key::NextWeapon,
        "g" | "G" => Key::TestItems,
        "i" | "I" => Key::Inventory,
        "+" => Key::Faster,
        "-" => Key::Slower,
        "n" | "N" => Key::NextZone,
        "p" | "P" => Key::PreviousZone,
        "h" | "H" => Key::StartupImage,
        _ => {
            let mut characters = key.chars();
            let (Some(character), None) = (characters.next(), characters.next()) else {
                return None;
            };
            match character.to_digit(10) {
                Some(digit @ 1..=9) => Key::DropItem(digit as usize - 1),
                Some(_) => return None,
                None => Key::FlipToggle(Toggle::of_key(character)?),
            }
        }
    })
}

/// A time of the page clock. A time that is not a number or is before zero is zero.
fn duration(time_ms: f64) -> Duration {
    Duration::try_from_secs_f64(time_ms / 1000.0).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_use_the_key_place_and_the_other_keys_use_the_character() {
        assert_eq!(key_of("KeyA", "q"), Some(Key::Button(Buttons::ATTACK)));
        assert_eq!(key_of("BracketRight", "+"), Some(Key::Faster));
        assert_eq!(key_of("Digit3", "3"), Some(Key::DropItem(2)));
        assert_eq!(key_of("Digit0", "0"), None);
        assert_eq!(key_of("KeyQ", "q"), None);
        assert_eq!(key_of("End", "End"), Some(Key::Button(Buttons::DOWN_LEFT)));
        assert_eq!(key_of("KeyN", "n"), Some(Key::NextZone));
        let space = Buttons::ACTION.with(Buttons::ATTACK);
        assert_eq!(key_of("Space", " "), Some(Key::Button(space)));
        assert_eq!(
            key_of("Numpad7", "Home"),
            Some(Key::Button(Buttons::UP_LEFT))
        );
        assert_eq!(
            key_of("Numpad0", "Insert"),
            Some(Key::Button(Buttons::ATTACK))
        );
        assert_eq!(
            key_of("Numpad8", "8"),
            Some(Key::DropItem(7)),
            "Num Lock on"
        );
        assert_eq!(
            key_of("Semicolon", "M"),
            Some(Key::FlipToggle(Toggle::SmoothMovement))
        );
    }
}
