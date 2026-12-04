use std::fmt;

use crate::input::Buttons;

/// One input of the player. The game state changes only through commands, so a start
/// state and a list of commands always give the same run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Hold these buttons for one tick. Only this command moves the game time on.
    Tick(Buttons),
    /// Drop an inventory item on the hero, between two ticks.
    DropItemOnHero { item: u16 },
}

impl From<Buttons> for Command {
    fn from(buttons: Buttons) -> Self {
        Self::Tick(buttons)
    }
}

/// The form of the input script: the buttons (`up+left`, `-`) or `drop 696`.
impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tick(buttons) => buttons.fmt(f),
            Self::DropItemOnHero { item } => write!(f, "drop {item}"),
        }
    }
}
