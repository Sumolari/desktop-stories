use std::fmt;

use crate::controls::{MouseAction, MouseEvent};
use crate::input::Buttons;

/// One input of the player. The game state changes only through commands, so a start
/// state and a list of commands always give the same run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Hold these buttons for one tick. Only this command moves the game time on. The
    /// buttons that are new or gone since the last command count as pressed or released
    /// at the start of the tick (see [`crate::controls`]).
    Tick(Buttons),
    /// Drop an inventory item on the hero, between two ticks.
    DropItemOnHero { item: u16 },
    /// Press these buttons, between two ticks: as the key messages of the original, in
    /// the order of their names.
    Press(Buttons),
    /// Release these buttons, between two ticks.
    Release(Buttons),
    /// A message of the mouse, between two ticks.
    Mouse(MouseEvent),
}

impl From<Buttons> for Command {
    fn from(buttons: Buttons) -> Self {
        Self::Tick(buttons)
    }
}

impl MouseAction {
    /// The names in the text form of [`Command::Mouse`].
    pub const NAMES: [(Self, &'static str); 4] = [
        (Self::Move, "move"),
        (Self::LeftDown, "left-down"),
        (Self::LeftUp, "left-up"),
        (Self::RightDown, "right-down"),
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(action, _)| *action == self)
            .map_or("", |(_, name)| name)
    }
}

/// The form of the input script: the buttons (`up+left`, `-`), `drop 696`, `press up`,
/// `release up`, or `mouse move 140 96` (the action and a point of the zone, in pixels).
impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tick(buttons) => buttons.fmt(f),
            Self::DropItemOnHero { item } => write!(f, "drop {item}"),
            Self::Press(buttons) => write!(f, "press {buttons}"),
            Self::Release(buttons) => write!(f, "release {buttons}"),
            Self::Mouse(MouseEvent { action, at }) => {
                write!(f, "mouse {} {} {}", action.name(), at.x, at.y)
            }
        }
    }
}
