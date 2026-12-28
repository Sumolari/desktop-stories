use std::fmt;

use crate::controls::{MouseAction, MouseEvent};
use crate::input::Buttons;

/// The name of a key without a button in the text form of [`Command::OtherKey`].
pub const OTHER_KEY: &str = "other";

/// A cheat of the original Yoda Stories (0x40ED40). Each one has a word that the player types
/// while the map shows. They do nothing in Indiana Jones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cheat {
    /// Damage and healing do not change the health of the hero. The original cannot turn it
    /// off again.
    Invincible(bool),
    /// The items [`crate::yoda::weapon::JEDI_ITEMS`] go to the inventory.
    JediItems,
}

impl Cheat {
    /// The cheats as the original turns them on, with their words.
    pub const WORDS: [(Self, &'static str); 2] = [
        (Self::Invincible(true), "goyoda"),
        (Self::JediItems, "gojedi"),
    ];
}

/// The form in the input script: `goyoda`, `goyoda-off` or `gojedi`.
impl fmt::Display for Cheat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Invincible(true) => "goyoda",
            Self::Invincible(false) => "goyoda-off",
            Self::JediItems => "gojedi",
        })
    }
}

impl std::str::FromStr for Cheat {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        [
            Self::Invincible(true),
            Self::Invincible(false),
            Self::JediItems,
        ]
        .into_iter()
        .find(|cheat| cheat.to_string() == text)
        .ok_or_else(|| format!("unknown cheat {text:?}"))
    }
}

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
    /// A key that gives no button goes down or up, between two ticks. In the original,
    /// the release of any key ends the walk (`seg4:0x8D78`).
    OtherKey { down: bool },
    /// A message of the mouse, between two ticks.
    Mouse(MouseEvent),
    /// The window of the game becomes active (true) or inactive (false), between two
    /// ticks. An inactive window pauses the game (see [`crate::controls::Controls::inactive`]).
    Active(bool),
    /// "Pausa" (P): the game pauses, or goes on when it is paused, between two ticks
    /// (see [`crate::controls::Controls::paused`]).
    Pause,
    /// A cheat of Yoda Stories, between two ticks.
    Cheat(Cheat),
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
/// `release up`, `press other`, `release other` (a key without a button), or
/// `mouse move 140 96` (the action and a pixel of the play area), `activate`,
/// `deactivate`, `pause`, or `cheat goyoda`.
impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tick(buttons) => buttons.fmt(f),
            Self::DropItemOnHero { item } => write!(f, "drop {item}"),
            Self::Press(buttons) => write!(f, "press {buttons}"),
            Self::Release(buttons) => write!(f, "release {buttons}"),
            Self::OtherKey { down: true } => write!(f, "press {OTHER_KEY}"),
            Self::OtherKey { down: false } => write!(f, "release {OTHER_KEY}"),
            Self::Mouse(MouseEvent { action, at }) => {
                write!(f, "mouse {} {} {}", action.name(), at.x, at.y)
            }
            Self::Active(true) => write!(f, "activate"),
            Self::Active(false) => write!(f, "deactivate"),
            Self::Pause => write!(f, "pause"),
            Self::Cheat(cheat) => write!(f, "cheat {cheat}"),
        }
    }
}
