//! The full screens of the new UI over the game (journal, map, Options, dialogs, Help,
//! About), their contexts (answer 66: the contexts stay here, the core `UiContext` does not
//! change), and the route of a key while a screen is open.
//!
//! Port of `web/ui/screens/stack.js` and of `keyRoute` of `web/ui/screens/options/logic.js`
//! (commit `43f7f98`). Rules R1 to R4: section 11 of `docs/ui-rework/rust-ui-plan.md`.

pub mod about;
pub mod dialog_view;
pub mod help;
pub mod journal_view;
pub mod map_view;
pub mod options_view;
pub mod sheet;
mod stack;

use std::time::Duration;

use da_frontend::{KeyModifiers, Play};
use da_input::KeyCode;

pub use crate::dialogs::DialogId;
pub use stack::{ActionOutcome, ScreenChange, ScreenStack};

/// A screen of the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScreenId {
    Journal,
    Map,
    Options,
    Dialog(DialogId),
}

impl ScreenId {
    /// The context of the UI while this screen is on top, when no capture waits.
    #[must_use]
    pub const fn context(self) -> ScreenContext {
        match self {
            Self::Journal => ScreenContext::Journal,
            Self::Map => ScreenContext::Map,
            Self::Options => ScreenContext::Options,
            Self::Dialog(_) => ScreenContext::Dialog,
        }
    }
}

/// Where the input of the player has an effect now. The core gives only `Game`, `Text`
/// and `Journal` ([`Play::ui_context`]); the screens of the stack add the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScreenContext {
    /// No screen is open and no text of the game shows.
    Game,
    /// No screen is open, and a text or a dialog of the game shows.
    Text,
    Journal,
    Map,
    Options,
    /// A dialog, Help or About is on top.
    Dialog,
    /// The Controls tab of Options waits for a key or a gamepad control.
    Capture,
}

/// The calls that tell the core about the open screens (rule R4). The game pauses while
/// a screen is open.
pub trait ScreenCore {
    /// See [`Play::set_journal_open`].
    fn set_journal_open(&mut self, open: bool);
    /// See [`Play::set_overlay_open`].
    fn set_overlay_open(&mut self, open: bool, time: Duration);
}

impl ScreenCore for Play {
    fn set_journal_open(&mut self, open: bool) {
        Self::set_journal_open(self, open);
    }

    fn set_overlay_open(&mut self, open: bool, time: Duration) {
        Self::set_overlay_open(self, open, time);
    }
}

/// A key event for a screen. `code` is `None` for a key that the game does not know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenKey {
    pub code: Option<KeyCode>,
    pub down: bool,
    pub repeat: bool,
    pub modifiers: KeyModifiers,
}

impl ScreenKey {
    /// A key down with no modifier and no repeat.
    #[must_use]
    pub const fn down(code: KeyCode) -> Self {
        Self {
            code: Some(code),
            down: true,
            repeat: false,
            modifiers: KeyModifiers::NONE,
        }
    }

    /// The same key with Shift held.
    #[must_use]
    pub const fn with_shift(self) -> Self {
        Self {
            modifiers: KeyModifiers {
                shift: true,
                ..self.modifiers
            },
            ..self
        }
    }

    /// A key up with no modifier.
    #[must_use]
    pub const fn up(code: KeyCode) -> Self {
        Self {
            down: false,
            ..Self::down(code)
        }
    }

    /// The key is down and its code is `code`.
    #[must_use]
    pub fn is_down(&self, code: KeyCode) -> bool {
        self.down && self.code == Some(code)
    }
}

/// Where a key down goes in the new UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyRoute {
    /// The top screen used the key: the game does not get it.
    Screen,
    /// Esc that the top screen did not use: it closes the top screen.
    CloseTop,
    /// No screen is open, or the screen does not use the key: the game gets it.
    Game,
}

/// Where a key down goes. With no screen open, the game gets each key; the core then does
/// the Esc order of answer 37 (a selected item goes back first, else the action
/// `UiAction::Options` opens Options). While a screen is open, the top screen gets the key
/// first (`screen_used`); Esc that it did not use closes it.
#[must_use]
pub fn key_route(screen_open: bool, screen_used: bool, code: Option<KeyCode>) -> KeyRoute {
    if !screen_open {
        KeyRoute::Game
    } else if screen_used {
        KeyRoute::Screen
    } else if code == Some(KeyCode::Escape) {
        KeyRoute::CloseTop
    } else {
        KeyRoute::Game
    }
}

#[cfg(test)]
mod tests {
    use super::{KeyRoute, key_route};
    use da_input::KeyCode;

    #[test]
    fn key_routing_gives_the_game_its_keys_and_esc_closes_a_screen_that_does_not_use_it() {
        // No screen: the core does the Esc order (a selected item goes back first, then
        // Options opens).
        let escape = Some(KeyCode::Escape);
        let m = Some(KeyCode::KeyM);
        assert_eq!(key_route(false, false, escape), KeyRoute::Game);
        assert_eq!(key_route(true, true, escape), KeyRoute::Screen);
        assert_eq!(key_route(true, false, escape), KeyRoute::CloseTop);
        assert_eq!(key_route(true, false, m), KeyRoute::Game);
        assert_eq!(key_route(true, true, m), KeyRoute::Screen);
    }
}
