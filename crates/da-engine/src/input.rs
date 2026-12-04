//! The buttons that the player holds during one tick. Their text form (`up+left`, `-`) is
//! the form of the input scripts of `da-script` and of the traces.

use std::fmt;

/// The buttons held during one tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Buttons(u8);

const BUTTON_NAMES: [(Buttons, &str); 7] = [
    (Buttons::UP, "up"),
    (Buttons::DOWN, "down"),
    (Buttons::LEFT, "left"),
    (Buttons::RIGHT, "right"),
    (Buttons::ACTION, "action"),
    (Buttons::PUSH, "push"),
    (Buttons::ATTACK, "attack"),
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

    #[must_use]
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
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
