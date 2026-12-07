//! Pointers: a mouse, a pen or a touch screen.

use std::time::Duration;

use crate::Device;

/// What a pointer did. The primary button is the left mouse button or a touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerAction {
    Move,
    PrimaryDown,
    PrimaryUp,
    SecondaryDown,
    SecondaryUp,
    /// The pointer left the picture.
    Leave,
}

impl PointerAction {
    pub const NAMES: [(Self, &'static str); 6] = [
        (Self::Move, "move"),
        (Self::PrimaryDown, "primary-down"),
        (Self::PrimaryUp, "primary-up"),
        (Self::SecondaryDown, "secondary-down"),
        (Self::SecondaryUp, "secondary-up"),
        (Self::Leave, "leave"),
    ];

    /// The action with this name in [`Self::NAMES`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .find(|(_, known)| *known == name)
            .map(|(action, _)| *action)
    }
}

/// A pointer action at the pixel (`x`, `y`) of the picture that the front end shows,
/// at `time` of the front-end clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PointerEvent {
    pub device: Device,
    pub action: PointerAction,
    pub x: i32,
    pub y: i32,
    pub time: Duration,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_read_back() {
        for (action, name) in PointerAction::NAMES {
            assert_eq!(PointerAction::from_name(name), Some(action));
        }
        assert_eq!(PointerAction::from_name("left-down"), None);
    }
}
