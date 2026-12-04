//! Desktop Adventures in a web browser. The page (`web/`) gives the bytes of the game
//! files that the player chose, the key events with their `event.timeStamp`, and the
//! `requestAnimationFrame` times; [`WebGame`] runs the ticks that are due and gives the
//! RGBA pixels for a canvas. All times are milliseconds of the page clock
//! (`performance.now()`).

pub mod play;

use std::time::Duration;

use da_formats::GameData;
use wasm_bindgen::prelude::*;

use crate::play::Play;

#[wasm_bindgen]
pub struct WebGame {
    play: Play,
}

#[wasm_bindgen]
impl WebGame {
    /// Reads the game from the bytes of `desktop.daw` (or `.da_`) and `deskadv.exe` (or
    /// `.ex_`).
    ///
    /// # Errors
    /// Returns an error when a file cannot be unpacked or decoded.
    #[wasm_bindgen(constructor)]
    pub fn new(daw: &[u8], exe: &[u8]) -> Result<WebGame, JsError> {
        let game = GameData::from_bytes(daw, exe)?;
        Ok(Self {
            play: Play::new(game),
        })
    }

    #[must_use]
    pub fn last_zone(&self) -> u16 {
        self.play.last_zone()
    }

    /// # Errors
    /// Returns an error when the zone does not exist or has no free cell.
    pub fn start(&mut self, zone: u16) -> Result<(), JsError> {
        self.play.start(zone).map_err(|error| JsError::new(&error))
    }

    /// Returns whether the key is a button of the game.
    pub fn key(&mut self, code: &str, down: bool, time_ms: f64) -> bool {
        self.play.key(code, down, duration(time_ms))
    }

    /// Returns whether the picture changed.
    pub fn advance_to(&mut self, time_ms: f64) -> bool {
        self.play.advance_to(duration(time_ms))
    }

    pub fn drop_item(&mut self, item: u16) {
        self.play.drop_item(item);
    }

    pub fn give_test_items(&mut self) {
        self.play.give_test_items();
    }

    pub fn change_speed(&mut self, faster: bool) {
        self.play.change_speed(faster);
    }

    #[must_use]
    pub fn inventory(&self) -> Vec<u16> {
        self.play.inventory()
    }

    #[must_use]
    pub fn item_name(&self, item: u16) -> String {
        self.play.item_name(item)
    }

    #[must_use]
    pub fn status(&self) -> String {
        self.play.status()
    }

    pub fn take_log(&mut self) -> Vec<String> {
        self.play.take_log()
    }

    /// The picture as a canvas `ImageData`.
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of the zone.
    pub fn picture(&self) -> Result<web_image::Picture, JsError> {
        let image = self.play.picture()?;
        Ok(web_image::Picture {
            width: u32::try_from(image.width)?,
            height: u32::try_from(image.height)?,
            rgba: play::rgba(&image),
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

/// A time of the page clock. A time that is not a number or is before zero is zero.
fn duration(time_ms: f64) -> Duration {
    Duration::try_from_secs_f64(time_ms / 1000.0).unwrap_or_default()
}
