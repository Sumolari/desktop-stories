//! The buttons that the player holds during one tick. Their text form (`up+left`, `-`) is
//! the form of the input scripts of `da-script` and of the traces.

use std::fmt;

use crate::controls::Heading;

/// The buttons held during one tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Buttons(u16);

const BUTTON_NAMES: [(Buttons, &str); 13] = [
    (Buttons::UP, "up"),
    (Buttons::DOWN, "down"),
    (Buttons::LEFT, "left"),
    (Buttons::RIGHT, "right"),
    (Buttons::UP_LEFT, "up-left"),
    (Buttons::UP_RIGHT, "up-right"),
    (Buttons::DOWN_LEFT, "down-left"),
    (Buttons::DOWN_RIGHT, "down-right"),
    (Buttons::ACTION, "action"),
    (Buttons::PUSH, "push"),
    (Buttons::ATTACK, "attack"),
    (Buttons::MAP, "map"),
    (Buttons::CANCEL, "cancel"),
];

/// The walk keys of the original and their directions (`seg4:0x2536`). Two of them held
/// together do not make a diagonal: the last one pressed counts.
pub(crate) const WALK_KEYS: [(Buttons, Heading); 8] = [
    (Buttons::UP, Heading::UP),
    (Buttons::DOWN, Heading::DOWN),
    (Buttons::LEFT, Heading::LEFT),
    (Buttons::RIGHT, Heading::RIGHT),
    (Buttons::UP_LEFT, Heading::UP_LEFT),
    (Buttons::UP_RIGHT, Heading::UP_RIGHT),
    (Buttons::DOWN_LEFT, Heading::DOWN_LEFT),
    (Buttons::DOWN_RIGHT, Heading::DOWN_RIGHT),
];

impl Buttons {
    pub const NONE: Self = Self(0);
    pub const UP: Self = Self(1);
    pub const DOWN: Self = Self(2);
    pub const LEFT: Self = Self(4);
    pub const RIGHT: Self = Self(8);
    /// Closes messages. Later also for using items.
    pub const ACTION: Self = Self(16);
    /// Held with a direction to push the object ahead. The original game uses Shift.
    pub const PUSH: Self = Self(32);
    /// Attacks with the equipped weapon. The original game uses Space or Insert.
    pub const ATTACK: Self = Self(64);
    /// The diagonal walk keys. The original game uses Home, Page Up, End and Page Down,
    /// which are also 7, 9, 1 and 3 of the number pad when Num Lock is off.
    pub const UP_LEFT: Self = Self(128);
    pub const UP_RIGHT: Self = Self(256);
    pub const DOWN_LEFT: Self = Self(512);
    pub const DOWN_RIGHT: Self = Self(1024);
    /// Opens and closes the world map when the locator is the first item. The original
    /// game uses M.
    pub const MAP: Self = Self(2048);
    /// Closes a text with `IDCANCEL` instead of `IDOK`: the original game uses Esc. Out of
    /// a text it is a key without a button.
    pub const CANCEL: Self = Self(4096);

    #[must_use]
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// The buttons that are in both `self` and `other`.
    #[must_use]
    pub fn common(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Each button of `self` alone, in the order of their names.
    pub fn each(self) -> impl Iterator<Item = Self> {
        BUTTON_NAMES
            .iter()
            .map(|&(button, _)| button)
            .filter(move |&button| self.contains(button))
    }

    /// The direction of a walk key.
    pub(crate) fn walk_heading(self) -> Option<Heading> {
        WALK_KEYS
            .iter()
            .find(|&&(key, _)| key == self)
            .map(|&(_, heading)| heading)
    }
}

impl fmt::Display for Buttons {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = BUTTON_NAMES
            .iter()
            .filter(|(button, _)| self.contains(*button))
            .map(|(_, name)| *name)
            .collect();
        if names.is_empty() {
            f.write_str("-")
        } else {
            f.write_str(&names.join("+"))
        }
    }
}

impl std::str::FromStr for Buttons {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        if text == "-" {
            return Ok(Self::NONE);
        }
        text.split('+').try_fold(Self::NONE, |buttons, name| {
            BUTTON_NAMES
                .iter()
                .find(|(_, known)| *known == name)
                .map(|(button, _)| buttons.with(*button))
                .ok_or_else(|| format!("unknown button {name:?}"))
        })
    }
}
