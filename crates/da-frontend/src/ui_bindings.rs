//! The controls of the user interface: a table that gives each [`UiAction`] its
//! [`Chord`]s, with the defaults that the user decided, and a section of the profile for
//! the changes of the player.
//!
//! The debug keys ([`crate::debug_bindings`], and Ctrl+F8) work only in debug mode ([`Play::set_debug_mode`]) and with [`DEBUG_KEY_MODIFIERS`] held, so that
//! they do not clash with the new keys (W walks, F uses an item, M opens the map). P is
//! not a debug key: it is [`UiAction::Pause`]. A front end without these keys gives the
//! debug tools by name ([`DebugTool`], [`Play::debug_action`]).

use std::time::Duration;

use da_engine::{Buttons, Command, GameEnd, MouseAction, MouseEvent};
use da_formats::profile::Profile;
use da_input::{
    Bindings, Change, Control, ControlKind, Device, Direction8, GamepadButton, GamepadStyle,
    KeyCode, Stick, Transition,
};

use crate::input::{Action, WALK};
use crate::{Play, TOGGLES, debug_bindings};

/// A section of `DESKADV.INI` that the original does not have: the chords of each
/// [`UiAction`] that the player changed (key: [`UiAction::name`], value: the
/// [`Chord::symbol`]s with a space between them). An action without a key has its
/// default chords; an empty value means no chords.
const BINDINGS_SECTION: &str = "Bindings";

/// The modifier keys that a chord needs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct KeyModifiers {
    /// Ctrl (left or right) is down.
    pub ctrl: bool,
    /// Alt or Option (left or right) is down.
    pub alt: bool,
    /// Shift (left or right) is down.
    pub shift: bool,
}

impl KeyModifiers {
    pub const NONE: Self = Self {
        ctrl: false,
        alt: false,
        shift: false,
    };
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
}

/// The modifiers that a debug key needs, with debug mode on.
pub const DEBUG_KEY_MODIFIERS: KeyModifiers = KeyModifiers {
    ctrl: true,
    alt: false,
    shift: true,
};

/// A control, with the modifier keys that must be down with it. Modifiers apply only to
/// keyboard controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord {
    pub modifiers: KeyModifiers,
    pub control: Control,
}

impl Chord {
    /// The control without modifiers.
    #[must_use]
    pub const fn new(control: Control) -> Self {
        Self {
            modifiers: KeyModifiers::NONE,
            control,
        }
    }

    /// The text for the player, for example `Shift+W` or `RB`.
    #[must_use]
    pub fn label(self, style: GamepadStyle) -> String {
        let mut text = String::new();
        if self.modifiers.ctrl {
            text.push_str("Ctrl+");
        }
        if self.modifiers.alt {
            text.push_str("Alt+");
        }
        if self.modifiers.shift {
            text.push_str("Shift+");
        }
        text + &self.control.label(style)
    }

    /// A stable name, for example `shift+key/KeyW` or `gamepad/south` (see
    /// [`Control::symbol`]).
    #[must_use]
    pub fn symbol(self) -> String {
        let mut text = String::new();
        if self.modifiers.ctrl {
            text.push_str("ctrl+");
        }
        if self.modifiers.alt {
            text.push_str("alt+");
        }
        if self.modifiers.shift {
            text.push_str("shift+");
        }
        text + &self.control.symbol()
    }

    /// The chord with the stable name `symbol` (see [`Self::symbol`]).
    #[must_use]
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        let mut modifiers = KeyModifiers::NONE;
        let mut rest = symbol;
        if let Some(after) = rest.strip_prefix("ctrl+") {
            modifiers.ctrl = true;
            rest = after;
        }
        if let Some(after) = rest.strip_prefix("alt+") {
            modifiers.alt = true;
            rest = after;
        }
        if let Some(after) = rest.strip_prefix("shift+") {
            modifiers.shift = true;
            rest = after;
        }
        Control::from_symbol(rest).map(|control| Self { modifiers, control })
    }

    /// The text of each key cap of the chord, modifiers first, for example `["Shift",
    /// "W"]` in [`KeyStyle::Names`] or `["⇧", "W"]` in [`KeyStyle::MacSymbols`]. A
    /// gamepad control is one cap with its name for `style`.
    #[must_use]
    pub fn key_caps(self, key_style: KeyStyle, style: GamepadStyle) -> Vec<String> {
        let mut caps = Vec::new();
        if self.modifiers.ctrl {
            caps.push(key_style.cap("Ctrl"));
        }
        if self.modifiers.alt {
            caps.push(key_style.cap("Alt"));
        }
        if self.modifiers.shift {
            caps.push(key_style.cap("Shift"));
        }
        let label = self.control.label(style);
        caps.push(match self.control {
            Control::Key(_) => key_style.cap(&label),
            _ => label,
        });
        caps
    }
}

/// How the key caps of the new UI name the special keys (user decision, 2026-12-10).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum KeyStyle {
    /// Style B, on all platforms other than Apple platforms: Esc, Enter, Shift, Ctrl,
    /// Alt, Tab, Backspace, Space.
    #[default]
    Names,
    /// Style D, on macOS, iOS and tvOS (also the web on macOS): the symbols of the macOS
    /// menus, ⎋ ↩ ⇧ ⌃ ⌥ ⌘ ⇥ ⌫. Space keeps its name.
    MacSymbols,
}

impl KeyStyle {
    /// The cap text of the key label `label` (a [`KeyCode`] label, as `Page Up`): with
    /// [`Self::MacSymbols`] the symbols of its words, else its name in the current language.
    fn cap(self, label: &str) -> String {
        if self == Self::MacSymbols {
            let words: Vec<String> = label.split(' ').map(mac_symbol).collect();
            if words.join(" ") != label {
                return words.join(" ");
            }
        }
        key_name(label).to_owned()
    }
}

/// The name of the key label `label` in the current language: the words on the keys of a
/// keyboard of that language. The labels without a text stay as they are.
fn key_name(label: &str) -> &str {
    let id = match label {
        "Home" => "key-home",
        "End" => "key-end",
        "Page Up" => "key-page-up",
        "Page Down" => "key-page-down",
        "Insert" => "key-insert",
        "Delete" => "key-delete",
        "Space" => "key-space",
        "Enter" => "key-enter",
        "Backspace" => "key-backspace",
        "Shift" => "key-shift",
        "Right Shift" => "key-right-shift",
        "Right Ctrl" => "key-right-ctrl",
        "Right Alt" => "key-right-alt",
        "Right Meta" => "key-right-meta",
        "Num Enter" => "key-num-enter",
        _ => return label,
    };
    da_i18n::text(id)
}

/// The symbol of the macOS menus for the word `word` of a key label, else the word.
fn mac_symbol(word: &str) -> String {
    match word {
        "Esc" => "⎋",
        "Enter" => "↩",
        "Shift" => "⇧",
        "Ctrl" => "⌃",
        "Alt" => "⌥",
        "Meta" => "⌘",
        "Tab" => "⇥",
        "Backspace" => "⌫",
        other => other,
    }
    .to_owned()
}

/// Where an action of the new user interface has an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiContext {
    /// The game, with no open text.
    Game,
    /// A text of the game or a dialog is open.
    Text,
    /// The journal shows ([`Play::set_journal_open`]).
    Journal,
}

/// What a control does in the new user interface. Two actions can have the same chord
/// when they have no [`UiContext`] in common.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiAction {
    Walk(Direction8),
    /// Talk, use, or show the next text ("Next" in a text).
    Interact,
    Attack,
    /// Hold to push and pull.
    Push,
    /// Closes a text with cancel, as Esc in the original (`IDCANCEL`), or the journal.
    CloseDialog,
    Journal,
    Map,
    Options,
    /// Opens the help pages.
    Help,
    /// "Pausa" (P in the original): the game pauses, or goes on.
    Pause,
    /// Selects the inventory item at this index (0 is the first item).
    SelectItem(usize),
    PreviousItem,
    NextItem,
    /// Uses the selected item on the hero.
    UseItem,
    ScrollUp,
    ScrollDown,
    JournalPreviousSection,
    JournalNextSection,
    JournalPreviousPage,
    JournalNextPage,
    /// Opens New game ("Nueva Partida", Ctrl+N in the original).
    NewGame,
    /// Asks, then replays the story: a new world with the same goal (Ctrl+R).
    ReplayStory,
    /// Saves the game, as the Save link of Options (Ctrl+G).
    SaveGame,
    /// Opens a saved game, as the Open link of Options (Ctrl+A).
    OpenGame,
    /// Turns all sound off or on, as the sound button (Ctrl+S).
    Sound,
    /// Turns the music off or on: the Music volume goes to 0 and back (Ctrl+M).
    Music,
    /// Opens the Game tab of Options at the difficulty (Ctrl+D).
    Difficulty,
    /// Opens the Game tab of Options at the game speed (Ctrl+V).
    Speed,
    /// Opens New game, which has the world size (Ctrl+O).
    WorldSize,
    /// Opens About (Ctrl+C).
    About,
    /// Minimizes the window, on a desktop system only (Ctrl+E).
    Minimize,
    /// Asks, then ends the program, on a desktop system only (Ctrl+L).
    Quit,
}

impl UiAction {
    /// All actions, in the order of a list for the player.
    pub const ALL: [Self; 47] = [
        Self::Walk(Direction8::Up),
        Self::Walk(Direction8::Down),
        Self::Walk(Direction8::Left),
        Self::Walk(Direction8::Right),
        Self::Walk(Direction8::UpLeft),
        Self::Walk(Direction8::UpRight),
        Self::Walk(Direction8::DownLeft),
        Self::Walk(Direction8::DownRight),
        Self::Interact,
        Self::Attack,
        Self::Push,
        Self::CloseDialog,
        Self::Journal,
        Self::Map,
        Self::Options,
        Self::Help,
        Self::Pause,
        Self::SelectItem(0),
        Self::SelectItem(1),
        Self::SelectItem(2),
        Self::SelectItem(3),
        Self::SelectItem(4),
        Self::SelectItem(5),
        Self::SelectItem(6),
        Self::SelectItem(7),
        Self::SelectItem(8),
        Self::PreviousItem,
        Self::NextItem,
        Self::UseItem,
        Self::ScrollUp,
        Self::ScrollDown,
        Self::JournalPreviousSection,
        Self::JournalNextSection,
        Self::JournalPreviousPage,
        Self::JournalNextPage,
        Self::NewGame,
        Self::ReplayStory,
        Self::SaveGame,
        Self::OpenGame,
        Self::Sound,
        Self::Music,
        Self::Difficulty,
        Self::Speed,
        Self::WorldSize,
        Self::About,
        Self::Minimize,
        Self::Quit,
    ];

    /// The actions of the menus of the original: they have an effect only while no screen
    /// shows (see `Ui` of `da-ui-model`).
    pub const MENU: [Self; 12] = [
        Self::NewGame,
        Self::ReplayStory,
        Self::SaveGame,
        Self::OpenGame,
        Self::Sound,
        Self::Music,
        Self::Difficulty,
        Self::Speed,
        Self::WorldSize,
        Self::About,
        Self::Minimize,
        Self::Quit,
    ];

    /// A stable name, for settings, in kebab case.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Walk(direction) => format!("walk-{}", direction.name()),
            Self::SelectItem(index) => format!("select-item-{}", index + 1),
            Self::Interact => "action".to_owned(),
            Self::Attack => "attack".to_owned(),
            Self::Push => "push".to_owned(),
            Self::CloseDialog => "close".to_owned(),
            Self::Journal => "journal".to_owned(),
            Self::Map => "map".to_owned(),
            Self::Options => "options".to_owned(),
            Self::Help => "help".to_owned(),
            Self::Pause => "pause".to_owned(),
            Self::PreviousItem => "previous-item".to_owned(),
            Self::NextItem => "next-item".to_owned(),
            Self::UseItem => "use-item".to_owned(),
            Self::ScrollUp => "scroll-up".to_owned(),
            Self::ScrollDown => "scroll-down".to_owned(),
            Self::JournalPreviousSection => "journal-previous-section".to_owned(),
            Self::JournalNextSection => "journal-next-section".to_owned(),
            Self::JournalPreviousPage => "journal-previous-page".to_owned(),
            Self::JournalNextPage => "journal-next-page".to_owned(),
            Self::NewGame => "new-game".to_owned(),
            Self::ReplayStory => "replay-story".to_owned(),
            Self::SaveGame => "save-game".to_owned(),
            Self::OpenGame => "open-game".to_owned(),
            Self::Sound => "sound".to_owned(),
            Self::Music => "music".to_owned(),
            Self::Difficulty => "difficulty".to_owned(),
            Self::Speed => "speed".to_owned(),
            Self::WorldSize => "world-size".to_owned(),
            Self::About => "about".to_owned(),
            Self::Minimize => "minimize".to_owned(),
            Self::Quit => "quit".to_owned(),
        }
    }

    /// The action with the stable name `name` (see [`Self::name`]).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.name() == name)
    }

    /// The text for the player.
    #[must_use]
    pub fn description(self) -> String {
        match self {
            Self::Walk(direction) => {
                da_i18n::text_with("action-walk", &[("direction", direction.name().into())])
            }
            Self::SelectItem(index) => {
                da_i18n::text_with("action-select-item", &[("number", (index + 1).into())])
            }
            Self::Interact => da_i18n::text("action-interact").to_owned(),
            Self::Attack => da_i18n::text("action-attack").to_owned(),
            Self::Push => da_i18n::text("action-push").to_owned(),
            Self::CloseDialog => da_i18n::text("action-close-dialog").to_owned(),
            Self::Journal => da_i18n::text("action-journal").to_owned(),
            Self::Map => da_i18n::text("action-map").to_owned(),
            Self::Options => da_i18n::text("action-options").to_owned(),
            Self::Help => da_i18n::text("action-help").to_owned(),
            Self::Pause => da_i18n::text("action-pause").to_owned(),
            Self::PreviousItem => da_i18n::text("action-previous-item").to_owned(),
            Self::NextItem => da_i18n::text("action-next-item").to_owned(),
            Self::UseItem => da_i18n::text("action-use-item").to_owned(),
            Self::ScrollUp => da_i18n::text("action-scroll-up").to_owned(),
            Self::ScrollDown => da_i18n::text("action-scroll-down").to_owned(),
            Self::JournalPreviousSection => {
                da_i18n::text("action-journal-previous-section").to_owned()
            }
            Self::JournalNextSection => da_i18n::text("action-journal-next-section").to_owned(),
            Self::JournalPreviousPage => da_i18n::text("action-journal-previous-page").to_owned(),
            Self::JournalNextPage => da_i18n::text("action-journal-next-page").to_owned(),
            Self::NewGame => da_i18n::text("action-new-game").to_owned(),
            Self::ReplayStory => da_i18n::text("action-replay-story").to_owned(),
            Self::SaveGame => da_i18n::text("action-save-game").to_owned(),
            Self::OpenGame => da_i18n::text("action-open-game").to_owned(),
            Self::Sound => da_i18n::text("action-sound").to_owned(),
            Self::Music => da_i18n::text("action-music").to_owned(),
            Self::Difficulty => da_i18n::text("action-difficulty").to_owned(),
            Self::Speed => da_i18n::text("action-speed").to_owned(),
            Self::WorldSize => da_i18n::text("action-world-size").to_owned(),
            Self::About => da_i18n::text("action-about").to_owned(),
            Self::Minimize => da_i18n::text("action-minimize").to_owned(),
            Self::Quit => da_i18n::text("action-quit").to_owned(),
        }
    }

    /// What a control of the action does, for the middle of a sentence: "the key to attack".
    #[must_use]
    pub fn purpose(self) -> String {
        let id = match self {
            Self::Interact => "purpose-interact",
            Self::Attack => "purpose-attack",
            Self::Push => "purpose-push",
            Self::Pause => "purpose-pause",
            Self::JournalPreviousSection => "purpose-previous-section",
            Self::JournalNextSection => "purpose-next-section",
            Self::JournalPreviousPage => "purpose-previous-page",
            Self::JournalNextPage => "purpose-next-page",
            _ => return self.description(),
        };
        da_i18n::text(id).to_owned()
    }

    /// The controls that the player cannot take from the action, so that the settings and the
    /// way out of a text are always there.
    #[must_use]
    pub const fn fixed_chords(self) -> &'static [Chord] {
        const ESCAPE: Chord = Chord::new(Control::Key(KeyCode::Escape));
        const MENU: Chord = Chord::new(Control::Gamepad(GamepadButton::Start));
        match self {
            Self::Options => &[ESCAPE, MENU],
            Self::CloseDialog => &[ESCAPE],
            _ => &[],
        }
    }

    /// The two actions have an effect in the same place, so they cannot share a control.
    #[must_use]
    pub fn meets(self, other: Self) -> bool {
        self.contexts()
            .iter()
            .any(|context| other.contexts().contains(context))
    }

    /// Where the action has an effect.
    #[must_use]
    pub fn contexts(self) -> &'static [UiContext] {
        use UiContext::{Game, Journal, Text};
        match self {
            Self::Walk(_)
            | Self::Attack
            | Self::Push
            | Self::Journal
            | Self::Map
            | Self::Options
            | Self::Help
            | Self::Pause
            | Self::SelectItem(_)
            | Self::PreviousItem
            | Self::NextItem
            | Self::UseItem
            | Self::NewGame
            | Self::ReplayStory
            | Self::SaveGame
            | Self::OpenGame
            | Self::Sound
            | Self::Music
            | Self::Difficulty
            | Self::Speed
            | Self::WorldSize
            | Self::About
            | Self::Minimize
            | Self::Quit => &[Game],
            Self::Interact => &[Game, Text],
            Self::CloseDialog | Self::ScrollUp | Self::ScrollDown => &[Text, Journal],
            Self::JournalPreviousSection
            | Self::JournalNextSection
            | Self::JournalPreviousPage
            | Self::JournalNextPage => &[Journal],
        }
    }

    /// The action of [`Play`] that the controls of this action give: the game button or
    /// the item key ([`Action::DropItem`]), else [`Action::Ui`].
    #[must_use]
    pub fn play_action(self) -> Action {
        let button = |button| Action::Button(button);
        match self {
            Self::Walk(direction) => {
                let index = Direction8::ALL.iter().position(|&other| other == direction);
                index.map_or(Action::Ui(self), |index| button(WALK[index]))
            }
            Self::Interact => button(da_engine::Buttons::ACTION),
            Self::Attack => button(da_engine::Buttons::ATTACK),
            Self::Push => button(da_engine::Buttons::PUSH),
            Self::SelectItem(index) => Action::DropItem(index),
            Self::UseItem => Action::UseSelectedItem,
            Self::Pause => Action::Pause,
            _ => Action::Ui(self),
        }
    }

    /// The key of a menu action ([`Self::MENU`]) in the original, which needs Ctrl.
    const fn menu_key(self) -> Option<KeyCode> {
        match self {
            Self::NewGame => Some(KeyCode::KeyN),
            Self::ReplayStory => Some(KeyCode::KeyR),
            Self::SaveGame => Some(KeyCode::KeyG),
            Self::OpenGame => Some(KeyCode::KeyA),
            Self::Sound => Some(KeyCode::KeyS),
            Self::Music => Some(KeyCode::KeyM),
            Self::Difficulty => Some(KeyCode::KeyD),
            Self::Speed => Some(KeyCode::KeyV),
            Self::WorldSize => Some(KeyCode::KeyO),
            Self::About => Some(KeyCode::KeyC),
            Self::Minimize => Some(KeyCode::KeyE),
            Self::Quit => Some(KeyCode::KeyL),
            _ => None,
        }
    }

    /// The chords that the user decided for the new user interface (2026-12-10). The
    /// first chord of each device is the one that the prompts show (see
    /// [`BindingTable::prompt_chord`]). The diagonal walks also have the keys of the
    /// original: Home, Page Up, End and Page Down. These are extra chords, next to the two
    /// keys of the straight walks held together, and no prompt shows them.
    #[must_use]
    pub fn default_chords(self) -> Vec<Chord> {
        let keys = |codes: &[KeyCode]| {
            codes
                .iter()
                .map(|&code| Chord::new(Control::Key(code)))
                .collect::<Vec<_>>()
        };
        let pad = |button| Chord::new(Control::Gamepad(button));
        let shifted = |code| Chord {
            modifiers: KeyModifiers::SHIFT,
            control: Control::Key(code),
        };
        let ctrl = |code| Chord {
            modifiers: KeyModifiers::CTRL,
            control: Control::Key(code),
        };
        let stick = |side, direction| Chord::new(Control::Stick(side, direction));
        let mut chords = match self {
            Self::Walk(direction) => {
                let (codes, d_pad): (&[KeyCode], _) = match direction {
                    Direction8::Up => (
                        &[KeyCode::KeyW, KeyCode::ArrowUp],
                        Some(GamepadButton::DPadUp),
                    ),
                    Direction8::Down => (
                        &[KeyCode::KeyS, KeyCode::ArrowDown],
                        Some(GamepadButton::DPadDown),
                    ),
                    Direction8::Left => (
                        &[KeyCode::KeyA, KeyCode::ArrowLeft],
                        Some(GamepadButton::DPadLeft),
                    ),
                    Direction8::Right => (
                        &[KeyCode::KeyD, KeyCode::ArrowRight],
                        Some(GamepadButton::DPadRight),
                    ),
                    Direction8::UpLeft => (&[KeyCode::Home], Some(GamepadButton::DPadUpLeft)),
                    Direction8::UpRight => (&[KeyCode::PageUp], Some(GamepadButton::DPadUpRight)),
                    Direction8::DownLeft => (&[KeyCode::End], Some(GamepadButton::DPadDownLeft)),
                    Direction8::DownRight => {
                        (&[KeyCode::PageDown], Some(GamepadButton::DPadDownRight))
                    }
                };
                let mut chords = keys(codes);
                chords.push(stick(Stick::Left, direction));
                chords.extend(d_pad.map(pad));
                return chords;
            }
            Self::Interact => keys(&[KeyCode::KeyE, KeyCode::Enter, KeyCode::NumpadEnter]),
            Self::Attack => keys(&[KeyCode::Space]),
            Self::Push => keys(&[KeyCode::ShiftLeft, KeyCode::ShiftRight]),
            Self::CloseDialog => keys(&[KeyCode::KeyQ, KeyCode::Escape]),
            Self::Journal => keys(&[KeyCode::Tab, KeyCode::KeyJ]),
            Self::Map => keys(&[KeyCode::KeyM]),
            Self::Options => keys(&[KeyCode::Escape]),
            Self::Help => vec![Chord::new(Control::Key(KeyCode::F1)), ctrl(KeyCode::KeyU)],
            Self::Pause => keys(&[KeyCode::KeyP]),
            Self::SelectItem(index) => {
                let digit = KeyCode::from_code(&format!("Digit{}", index + 1));
                digit.map_or_else(Vec::new, |code| keys(&[code]))
            }
            Self::PreviousItem => keys(&[KeyCode::KeyZ]),
            Self::NextItem => keys(&[KeyCode::KeyX]),
            Self::UseItem => keys(&[KeyCode::KeyF]),
            Self::ScrollUp => vec![shifted(KeyCode::KeyW)],
            Self::ScrollDown => vec![shifted(KeyCode::KeyS)],
            Self::JournalPreviousPage => keys(&[KeyCode::KeyA]),
            Self::JournalNextPage => keys(&[KeyCode::KeyD]),
            Self::JournalPreviousSection | Self::JournalNextSection => Vec::new(),
            // The menu actions: their key of the original, with Ctrl.
            menu => menu.menu_key().map(ctrl).into_iter().collect(),
        };
        let gamepad = match self {
            Self::Interact => vec![pad(GamepadButton::South)],
            Self::Attack => vec![pad(GamepadButton::West)],
            Self::Push | Self::CloseDialog => vec![pad(GamepadButton::East)],
            Self::Journal => vec![pad(GamepadButton::North)],
            Self::Map => vec![pad(GamepadButton::Back)],
            Self::Options => vec![pad(GamepadButton::Start)],
            Self::PreviousItem | Self::JournalPreviousPage => {
                vec![pad(GamepadButton::LeftShoulder)]
            }
            Self::NextItem | Self::JournalNextPage => vec![pad(GamepadButton::RightShoulder)],
            Self::UseItem | Self::JournalNextSection => vec![pad(GamepadButton::RightTrigger)],
            Self::JournalPreviousSection => vec![pad(GamepadButton::LeftTrigger)],
            Self::ScrollUp => vec![stick(Stick::Right, Direction8::Up)],
            Self::ScrollDown => vec![stick(Stick::Right, Direction8::Down)],
            _ => Vec::new(),
        };
        chords.extend(gamepad);
        chords
    }
}

/// Two actions with a context in common have the same chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conflict {
    pub chord: Chord,
    pub first: UiAction,
    pub second: UiAction,
}

/// The chords of each [`UiAction`]: the remappable bindings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingTable {
    /// The chords of each action, in the order of [`UiAction::ALL`].
    chords: Vec<Vec<Chord>>,
}

impl Default for BindingTable {
    fn default() -> Self {
        Self {
            chords: UiAction::ALL.map(UiAction::default_chords).to_vec(),
        }
    }
}

fn index(action: UiAction) -> usize {
    UiAction::ALL
        .iter()
        .position(|&other| other == action)
        .unwrap_or_default()
}

impl BindingTable {
    /// Each action with its chords, in the order of [`UiAction::ALL`].
    pub fn entries(&self) -> impl Iterator<Item = (UiAction, &[Chord])> + '_ {
        UiAction::ALL
            .into_iter()
            .zip(self.chords.iter().map(Vec::as_slice))
    }

    #[must_use]
    pub fn chords(&self, action: UiAction) -> &[Chord] {
        &self.chords[index(action)]
    }

    /// The chords of `action` for one device family, for example for a settings row (a
    /// prompt uses [`Self::prompt_chord`]).
    pub fn chords_of_kind(
        &self,
        action: UiAction,
        kind: ControlKind,
    ) -> impl Iterator<Item = Chord> + '_ {
        self.chords(action)
            .iter()
            .copied()
            .filter(move |chord| chord.control.kind() == kind)
    }

    /// The chord that a prompt shows for `action` on one device family: the first chord
    /// of [`Self::chords_of_kind`]. `None` when the action has no chord of this family,
    /// and for a diagonal walk: its prompt shows the chords of the two straight walks.
    #[must_use]
    pub fn prompt_chord(&self, action: UiAction, kind: ControlKind) -> Option<Chord> {
        let diagonal = matches!(
            action,
            UiAction::Walk(
                Direction8::UpLeft
                    | Direction8::UpRight
                    | Direction8::DownLeft
                    | Direction8::DownRight
            )
        );
        if diagonal {
            return None;
        }
        self.chords_of_kind(action, kind).next()
    }

    /// Gives `action` the chords `chords`, in this order, each one time, and the fixed chords
    /// that are not in `chords`. A fixed chord of another action of the same place does not
    /// count.
    pub fn set(&mut self, action: UiAction, chords: &[Chord]) {
        let taken = |chord: &Chord| {
            UiAction::ALL.into_iter().any(|other| {
                other != action && other.meets(action) && other.fixed_chords().contains(chord)
            })
        };
        let own = chords.iter().filter(|chord| !taken(chord));
        let mut list = Vec::new();
        for &chord in own.chain(action.fixed_chords()) {
            if !list.contains(&chord) {
                list.push(chord);
            }
        }
        self.chords[index(action)] = list;
    }

    /// The other actions that `chord` does in the places of `action`.
    #[must_use]
    pub fn rivals(&self, action: UiAction, chord: Chord) -> Vec<UiAction> {
        self.actions(chord)
            .filter(|&other| other != action && other.meets(action))
            .collect()
    }

    /// Gives `action` its default chords again.
    pub fn reset(&mut self, action: UiAction) {
        self.chords[index(action)] = action.default_chords();
    }

    /// Gives all actions their default chords again.
    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    #[must_use]
    pub fn is_default(&self, action: UiAction) -> bool {
        self.chords(action) == action.default_chords()
    }

    /// The actions with the chord `chord`.
    pub fn actions(&self, chord: Chord) -> impl Iterator<Item = UiAction> + '_ {
        self.entries()
            .filter(move |(_, chords)| chords.contains(&chord))
            .map(|(action, _)| action)
    }

    /// Each pair of actions that have a chord and a context in common.
    #[must_use]
    pub fn conflicts(&self) -> Vec<Conflict> {
        let mut conflicts = Vec::new();
        let entries: Vec<_> = self.entries().collect();
        for (place, &(first, chords)) in entries.iter().enumerate() {
            for &(second, others) in &entries[place + 1..] {
                if !first.meets(second) {
                    continue;
                }
                for &chord in chords.iter().filter(|chord| others.contains(chord)) {
                    conflicts.push(Conflict {
                        chord,
                        first,
                        second,
                    });
                }
            }
        }
        conflicts
    }

    /// The table with the changes of the section [`BINDINGS_SECTION`] of `profile`.
    /// Unknown action names and unknown chord names have no effect.
    #[must_use]
    pub fn read(profile: &Profile) -> Self {
        let mut table = Self::default();
        for action in UiAction::ALL {
            if let Some(value) = profile.string(BINDINGS_SECTION, &action.name()) {
                let chords: Vec<Chord> = value
                    .split_whitespace()
                    .filter_map(Chord::from_symbol)
                    .collect();
                table.set(action, &chords);
            }
        }
        table
    }

    /// Writes the actions that do not have their default chords to `profile`, and
    /// removes the others from it.
    pub fn write(&self, profile: &mut Profile) {
        for (action, chords) in self.entries() {
            let name = action.name();
            if self.is_default(action) {
                profile.remove(BINDINGS_SECTION, &name);
            } else {
                let symbols: Vec<String> = chords.iter().map(|chord| chord.symbol()).collect();
                profile.set(BINDINGS_SECTION, &name, &symbols.join(" "));
            }
        }
    }

    /// The bindings of the mixer of [`Play`]: the chords without modifiers. [`Play::key`]
    /// gives the chords with modifiers.
    #[must_use]
    pub fn mixer_bindings(&self) -> Bindings<Action> {
        let mut bindings = Bindings::new();
        for (action, chords) in self.entries() {
            for chord in chords
                .iter()
                .filter(|chord| chord.modifiers == KeyModifiers::NONE)
            {
                bindings.bind(chord.control, action.play_action());
            }
        }
        bindings
    }
}

/// The state of [`Play`] for the controls.
#[derive(Debug, Clone, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches of the front end, which can be set together"
)]
pub(crate) struct UiInput {
    table: BindingTable,
    /// Goes up with each change of the table.
    generation: u64,
    /// The generation of the table that the mixer has, or `None` before the first one.
    in_mixer: Option<u64>,
    debug_mode: bool,
    journal_open: bool,
    /// [`Play::set_overlay_open`].
    overlay_open: bool,
    /// [`Play::map_revealed`].
    map_revealed: bool,
    /// The actions for the front end since the last [`Play::take_ui_actions`].
    actions: Vec<UiAction>,
    /// The keys of chords with modifiers that are down (see [`Play::modern_key`]).
    chord_keys: Vec<ChordKey>,
    /// The journal map was asked for the teleport choice now open (see
    /// [`Play::offer_teleport`]).
    teleport_offered: bool,
}

/// A key of a chord with modifiers that is down, and the actions that it started. The
/// actions end when the key goes up, also when its modifiers went up first.
#[derive(Debug, Clone)]
struct ChordKey {
    device: Device,
    /// The place of the key, else its character, as [`da_input::Mixer::key`] keeps it.
    key: Control,
    actions: Vec<Action>,
}

fn key_id(code: Option<KeyCode>, character: Option<char>) -> Option<Control> {
    code.map(Control::Key)
        .or_else(|| character.map(|character| Control::Char(character.to_ascii_lowercase())))
}

/// The contexts of the [`UiAction`] whose controls give the game action `action`. `None`
/// for an [`Action::Ui`], which [`Play::ui_action`] checks, and for an action that no
/// [`UiAction`] gives.
fn game_action_contexts(action: Action) -> Option<&'static [UiContext]> {
    if matches!(action, Action::Ui(_)) {
        return None;
    }
    UiAction::ALL
        .into_iter()
        .find(|ui_action| ui_action.play_action() == action)
        .map(UiAction::contexts)
}

/// A debug tool, not a control of the game. On a desktop, the debug keys give them (see
/// the module documentation); a front end without these keys, for example a debug panel on
/// the web, gives them with [`Play::debug_action`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugTool {
    /// An action of a debug key of [`crate::debug_bindings`].
    Action(Action),
    /// Ctrl+F8: the state information ("Información de Estado").
    StateInformation,
    /// The maps of the new UI show each zone as visited, or not (see
    /// [`Play::map_revealed`]). It changes only the maps, not the game.
    RevealMap,
    /// Each teleporter of the world becomes a teleport target (see
    /// [`da_engine::World::unblock_teleporters`]). It changes the game.
    UnblockTeleporters,
    /// The game ends at the next tick, won or lost, as after the script instructions "win
    /// game" and "lose game" (see [`da_engine::World::ending`]): the end screen and the
    /// end dialog show. It changes the game.
    EndGame(GameEnd),
}

impl DebugTool {
    /// The actions of the debug keys of [`crate::debug_bindings`].
    const ACTIONS: [Action; 12] = [
        Action::NextWeapon,
        Action::TestItems,
        Action::GiveMap,
        Action::Inventory,
        Action::Faster,
        Action::Slower,
        Action::NextZone,
        Action::PreviousZone,
        Action::NewWorld,
        Action::DebugWorld,
        Action::StartupImage,
        Action::NextSynthesizer,
    ];

    /// All debug tools, in the order of a list for the player.
    #[must_use]
    pub fn all() -> Vec<Self> {
        let toggles = TOGGLES.iter().map(|info| Action::FlipToggle(info.toggle));
        Self::ACTIONS
            .into_iter()
            .chain(toggles)
            .map(Self::Action)
            .chain([
                Self::StateInformation,
                Self::RevealMap,
                Self::UnblockTeleporters,
                Self::EndGame(GameEnd::Won),
                Self::EndGame(GameEnd::Lost),
            ])
            .collect()
    }

    /// A stable name, in kebab case, for example `next-zone` or `toggle-frame-stats`.
    #[must_use]
    pub fn name(self) -> String {
        let name = match self {
            Self::Action(Action::FlipToggle(toggle)) => {
                return format!("toggle-{}", toggle.info().name);
            }
            Self::Action(Action::NextWeapon) => "next-weapon",
            Self::Action(Action::TestItems) => "test-items",
            Self::Action(Action::GiveMap) => "give-map",
            Self::Action(Action::Inventory) => "inventory",
            Self::Action(Action::Faster) => "faster",
            Self::Action(Action::Slower) => "slower",
            Self::Action(Action::NextZone) => "next-zone",
            Self::Action(Action::PreviousZone) => "previous-zone",
            Self::Action(Action::NewWorld) => "new-world",
            Self::Action(Action::DebugWorld) => "debug-world",
            Self::Action(Action::StartupImage) => "startup-image",
            Self::Action(Action::NextSynthesizer) => "next-synthesizer",
            Self::StateInformation => "state-information",
            Self::RevealMap => "reveal-map",
            Self::UnblockTeleporters => "unblock-teleporters",
            Self::EndGame(GameEnd::Won) => "win-game",
            Self::EndGame(GameEnd::Lost) => "lose-game",
            Self::Action(_) => "",
        };
        name.to_owned()
    }

    /// The debug tool with the stable name `name` (see [`Self::name`]).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::all().into_iter().find(|tool| tool.name() == name)
    }

    /// The text for the player.
    #[must_use]
    pub fn description(self) -> String {
        match self {
            Self::Action(action) => action.description(),
            Self::StateInformation => "state information (zone, hero cell, goal)".to_owned(),
            Self::RevealMap => "show the whole world map, or not (only the map)".to_owned(),
            Self::UnblockTeleporters => {
                "make each teleporter a teleport target (marks its cell as visited)".to_owned()
            }
            Self::EndGame(GameEnd::Won) => {
                "win the game now (the end screen and the score)".to_owned()
            }
            Self::EndGame(GameEnd::Lost) => "lose the game now (the end screen)".to_owned(),
        }
    }
}

/// Whether `action` is a debug tool, not a control of the game.
fn is_debug(action: Action) -> bool {
    matches!(action, Action::FlipToggle(_)) || DebugTool::ACTIONS.contains(&action)
}

/// The character of the key at `code` on a US keyboard, for a platform that gives no
/// character while Ctrl is down.
fn us_character(code: KeyCode) -> Option<char> {
    match code {
        KeyCode::Minus => Some('-'),
        KeyCode::Equal => Some('='),
        _ => {
            let mut letters = code.code().strip_prefix("Key")?.chars();
            match (letters.next(), letters.next()) {
                (Some(letter), None) => Some(letter.to_ascii_lowercase()),
                _ => None,
            }
        }
    }
}

/// The debug action of a key: by its character first, then by its place.
fn debug_key_action(code: Option<KeyCode>, character: Option<char>) -> Option<Action> {
    let debug = debug_bindings();
    let controls = [
        character.map(|character| Control::Char(character.to_ascii_lowercase())),
        code.and_then(us_character).map(Control::Char),
        code.map(Control::Key),
    ];
    controls
        .into_iter()
        .flatten()
        .find_map(|control| debug.actions(control).find(|&action| is_debug(action)))
}

impl Play {
    /// The remappable controls.
    #[must_use]
    pub fn binding_table(&self) -> &BindingTable {
        &self.ui_input.table
    }

    /// Gives `action` the chords `chords`; the profile keeps them.
    pub fn set_ui_binding(&mut self, action: UiAction, chords: &[Chord]) {
        self.ui_input.table.set(action, chords);
        self.ui_bindings_changed();
    }

    /// Gives `action` its default chords again; the profile forgets the change.
    pub fn reset_ui_binding(&mut self, action: UiAction) {
        self.ui_input.table.reset(action);
        self.ui_bindings_changed();
    }

    /// Gives all actions their default chords again.
    pub fn reset_ui_bindings(&mut self) {
        self.ui_input.table.reset_all();
        self.ui_bindings_changed();
    }

    fn ui_bindings_changed(&mut self) {
        self.ui_input.table.write(&mut self.profile);
        self.ui_input.generation += 1;
        self.profile_changes += 1;
    }

    /// Reads the changes of the controls from `profile`.
    pub(crate) fn read_ui_bindings(&mut self, profile: &Profile) {
        self.ui_input.table = BindingTable::read(profile);
        self.ui_input.generation += 1;
    }

    /// Debug mode, a development tool that players cannot turn on: the front end turns it
    /// on in a debug build, and the web page only from the development server (`?debug`).
    /// In the debug keys work only in debug mode; the synthesizer can be
    /// chosen only in debug mode, and [`Toggle::FrameStats`] is on when the player has not
    /// set it. It is off at the start, and the profile does not keep it.
    #[must_use]
    pub fn debug_mode(&self) -> bool {
        self.ui_input.debug_mode
    }

    pub fn set_debug_mode(&mut self, on: bool) {
        self.ui_input.debug_mode = on;
        self.select_saved_synthesizer();
        self.apply_debug_toggle_defaults();
    }

    /// Does the debug tool with the name `name` (see [`DebugTool::name`]) at `time` of the
    /// front-end clock, as its debug key does. It works in each mode and also out of debug
    /// mode: the front end decides when it shows its debug tools. Returns false, and does
    /// nothing, for a name that is not in [`DebugTool::all`].
    pub fn debug_action(&mut self, name: &str, time: Duration) -> bool {
        let Some(tool) = DebugTool::from_name(name) else {
            return false;
        };
        match tool {
            DebugTool::Action(action) => self.action(action, time),
            DebugTool::StateInformation => self.state_information(time),
            DebugTool::RevealMap => {
                let revealed = !self.ui_input.map_revealed;
                self.ui_input.map_revealed = revealed;
                self.log.push(format!(
                    "reveal map: {}",
                    if revealed { "on" } else { "off" }
                ));
            }
            DebugTool::UnblockTeleporters => self.unblock_teleporters(time),
            DebugTool::EndGame(end) => self.end_game(end, time),
        }
        true
    }

    /// The debug tool `reveal-map` is on: [`Play::world_map`] shows each cell with a zone
    /// as visited. The game state does not change. Off at the start; the profile does not
    /// keep it.
    #[must_use]
    pub fn map_revealed(&self) -> bool {
        self.ui_input.map_revealed
    }

    fn unblock_teleporters(&mut self, time: Duration) {
        let Some(session) = &mut self.session else {
            return;
        };
        let outcomes = session.advance_to(&self.game, time);
        self.report(&outcomes);
        let Some(session) = &mut self.session else {
            return;
        };
        let (enabled, visited) = session.state_mut().world.unblock_teleporters(&self.game);
        self.redraw = true;
        self.log.push(format!(
            "unblock teleporters: {enabled} enabled, {visited} cells marked as visited"
        ));
    }

    fn end_game(&mut self, end: GameEnd, time: Duration) {
        let Some(session) = &mut self.session else {
            return;
        };
        let outcomes = session.advance_to(&self.game, time);
        self.report(&outcomes);
        let Some(session) = &mut self.session else {
            return;
        };
        session.state_mut().world.ending = Some(end);
        self.log.push(format!("end game: {end:?}"));
    }

    /// The front end shows the journal, or not: the actions of [`UiContext::Journal`]
    /// then have an effect. The game pauses while the journal shows, as for
    /// [`Play::set_overlay_open`].
    pub fn set_journal_open(&mut self, open: bool) {
        self.ui_input.journal_open = open;
        self.sync_held_buttons();
        self.sync_active();
    }

    /// The front end shows a screen over the game at `time` of the front-end clock, or not:
    /// the options or the map of the new UI (user decision 10). The game pauses while the
    /// screen or the journal shows. This pause is the pause of an inactive window (see
    /// [`Play::set_window_active`]), not "Pausa": [`Play::paused`] does not change, and a
    /// "Pausa" stays after the screen closes.
    pub fn set_overlay_open(&mut self, open: bool, time: Duration) {
        self.ui_input.overlay_open = open;
        if let Some(session) = &mut self.session {
            let outcomes = session.advance_to(&self.game, time);
            self.report(&outcomes);
        }
        self.sync_held_buttons();
        self.sync_active();
    }

    /// Gives the game the held buttons again after a screen of the new UI opened or
    /// closed (see [`Play::ui_stops_hold`]): a button that a screen takes goes up.
    fn sync_held_buttons(&mut self) {
        let held = self.held_buttons();
        if let Some(session) = &mut self.session {
            session.set_held(held);
        }
    }

    /// A screen of the new UI is over the game: [`Play::set_overlay_open`] or
    /// [`Play::set_journal_open`].
    pub(crate) fn ui_overlay_open(&self) -> bool {
        self.ui_input.overlay_open || self.ui_input.journal_open
    }

    /// Whether the hero faces a pushable object in a game that goes on: the Attack button
    /// and the right mouse button then hold the push button (answers E1 and E2).
    #[must_use]
    pub fn hero_faces_pushable(&self) -> bool {
        self.ui_context() == UiContext::Game
            && self
                .session
                .as_ref()
                .is_some_and(|session| session.state().world.faces_pushable(&self.game))
    }

    /// Where the actions have an effect now.
    #[must_use]
    pub fn ui_context(&self) -> UiContext {
        if self.open_text().is_some() || self.dialog.is_some() {
            UiContext::Text
        } else if self.ui_input.journal_open {
            UiContext::Journal
        } else {
            UiContext::Game
        }
    }

    /// In the start of the game action `action` of a control has no
    /// effect: a screen of the new UI is open, or the [`UiAction`] of the control has no
    /// effect in [`Play::ui_context`]. [`Play::ui_context`] stays [`UiContext::Game`] while
    /// the options or the map show, because the map key closes the map.
    pub(crate) fn ui_stops_start(&self, action: Action) -> bool {
        game_action_contexts(action).is_some_and(|contexts| {
            self.ui_overlay_open() || !contexts.contains(&self.ui_context())
        })
    }

    /// In the game does not get the held button of the game action
    /// `action` of a control while a screen of the new UI is open. During a text, the game
    /// gets the held buttons, as in the original.
    pub(crate) fn ui_stops_hold(&self, action: Action) -> bool {
        self.ui_overlay_open() && game_action_contexts(action).is_some()
    }

    /// The actions that started since the last call, in order, for
    /// the front end to do: open the journal, the map or the options, scroll or turn the
    /// journal. Only the actions with an effect in the [`Play::ui_context`] of their start
    /// are in the list.
    pub fn take_ui_actions(&mut self) -> Vec<UiAction> {
        std::mem::take(&mut self.ui_input.actions)
    }

    /// In a step onto a teleporter opens the Map section of the journal
    /// in place of the map of the original: the map of the engine stays open, and the player
    /// picks the target there ([`Play::teleport_to`]) or closes the journal
    /// ([`Play::cancel_teleport`]).
    pub(crate) fn offer_teleport(&mut self) {
        let choice = self.teleport_choice();
        if choice && !self.ui_input.teleport_offered {
            self.ui_input.actions.push(UiAction::Map);
        }
        self.ui_input.teleport_offered = choice;
    }

    /// In a teleporter opened the map of the engine and the player has
    /// not picked a target yet.
    #[must_use]
    pub fn teleport_choice(&self) -> bool {
        self.session.as_ref().is_some_and(|session| {
            let controls = &session.state().controls;
            controls.map_open && controls.map_teleport
        })
    }

    /// A teleport to the world cell `cell` is possible now.
    #[must_use]
    pub fn can_teleport_to(&self, cell: usize) -> bool {
        self.teleport_choice()
            && self.session.as_ref().is_some_and(|session| {
                da_engine::map_view::can_teleport_to(&self.game, &session.state().world, cell)
            })
    }

    /// Teleports the hero to the world cell `cell`, as a click on that cell of the map of
    /// the original. Returns false when [`Play::can_teleport_to`] is false.
    pub fn teleport_to(&mut self, cell: usize, time: Duration) -> bool {
        if !self.can_teleport_to(cell) {
            return false;
        }
        let cell = da_engine::generator::Point {
            x: cell % da_engine::generator::SIDE,
            y: cell / da_engine::generator::SIDE,
        };
        let at = da_engine::map_view::cell_point(self.game.kind, cell);
        if let Some(session) = &mut self.session {
            let outcomes = session.advance_to(&self.game, time);
            for action in [MouseAction::LeftDown, MouseAction::LeftUp] {
                session.mouse(MouseEvent { action, at });
            }
            self.report(&outcomes);
        }
        true
    }

    /// Closes the map of the engine of [`Play::teleport_choice`], as the map key does.
    pub fn cancel_teleport(&mut self, time: Duration) {
        if !self.teleport_choice() {
            return;
        }
        if let Some(session) = &mut self.session {
            let outcomes = session.advance_to(&self.game, time);
            session.queue(Command::Press(Buttons::MAP));
            session.queue(Command::Release(Buttons::MAP));
            self.report(&outcomes);
        }
    }

    /// Gives the mixer the bindings of the table, when they changed.
    pub(crate) fn sync_bindings(&mut self, time: Duration) {
        if self.ui_input.in_mixer == Some(self.ui_input.generation) {
            return;
        }
        self.ui_input.in_mixer = Some(self.ui_input.generation);
        let bindings = self.ui_input.table.mixer_bindings();
        let transitions = self.mixer.set_bindings(bindings, Device::KEYBOARD, time);
        self.run(&transitions);
    }

    /// The keys that the mixer does not give: the debug keys, and the chords with
    /// modifiers. Returns `None` for other keys. The actions of a chord start when its key goes down and end
    /// when the key goes up ([`Play::chord_key_change`]). A repeat of the held key starts
    /// nothing, as for a key of the mixer.
    pub(crate) fn modern_key(
        &mut self,
        device: Device,
        code: Option<KeyCode>,
        character: Option<char>,
        change: Change,
        time: Duration,
    ) -> Option<bool> {
        if change != Change::Down {
            return None;
        }
        let modifiers = KeyModifiers {
            ctrl: self.modifiers.ctrl,
            alt: self.modifiers.alt,
            shift: self.modifiers.shift,
        };
        if modifiers == DEBUG_KEY_MODIFIERS && self.ui_input.debug_mode {
            if code == Some(KeyCode::F8) {
                self.state_information(time);
                return Some(true);
            }
            if let Some(action) = debug_key_action(code, character) {
                self.action(action, time);
                return Some(true);
            }
        }
        let key = key_id(code, character)?;
        let held = |chord_key: &ChordKey| chord_key.device == device && chord_key.key == key;
        if self.ui_input.chord_keys.iter().any(held) {
            return Some(true);
        }
        if modifiers == KeyModifiers::NONE {
            return None;
        }
        let context = self.ui_context();
        let controls = [
            code.map(Control::Key),
            character.map(|character| Control::Char(character.to_ascii_lowercase())),
        ];
        let mut actions: Vec<Action> = Vec::new();
        for action in controls
            .into_iter()
            .flatten()
            .flat_map(|control| self.ui_input.table.actions(Chord { modifiers, control }))
            .filter(|action| action.contexts().contains(&context))
            .map(UiAction::play_action)
        {
            if !actions.contains(&action) {
                actions.push(action);
            }
        }
        if actions.is_empty() {
            return None;
        }
        self.ui_input.chord_keys.push(ChordKey {
            device,
            key,
            actions: actions.clone(),
        });
        for action in actions {
            let transitions = self.mixer.action(Transition {
                device,
                action,
                change: Change::Down,
                time,
            });
            self.run(&transitions);
        }
        Some(true)
    }

    /// A keyboard key went down or up. When it went up, the actions that it started as the
    /// key of a chord with modifiers end (see [`Play::modern_key`]). In each mode, so that
    /// a change of the mode does not keep them.
    pub(crate) fn chord_key_change(
        &mut self,
        device: Device,
        code: Option<KeyCode>,
        character: Option<char>,
        change: Change,
        time: Duration,
    ) {
        if change == Change::Up
            && let Some(key) = key_id(code, character)
        {
            self.end_chord_keys(device, |control| control == key, time);
        }
    }

    /// Ends the actions of the chord keys of `device` that are down, for which `released`
    /// is true. An action that a chord key of `device` still holds goes on.
    pub(crate) fn end_chord_keys(
        &mut self,
        device: Device,
        released: impl Fn(Control) -> bool,
        time: Duration,
    ) {
        let (ended, kept): (Vec<ChordKey>, Vec<ChordKey>) =
            std::mem::take(&mut self.ui_input.chord_keys)
                .into_iter()
                .partition(|chord_key| chord_key.device == device && released(chord_key.key));
        self.ui_input.chord_keys = kept;
        for action in ended.into_iter().flat_map(|chord_key| chord_key.actions) {
            let still_held =
                self.ui_input.chord_keys.iter().any(|chord_key| {
                    chord_key.device == device && chord_key.actions.contains(&action)
                });
            if !still_held {
                let transitions = self.mixer.action(Transition {
                    device,
                    action,
                    change: Change::Up,
                    time,
                });
                self.run(&transitions);
            }
        }
    }

    /// The game button that the held `action` holds: "Close" in a text holds the cancel
    /// button, as Esc in the original (`IDCANCEL`).
    pub(crate) fn ui_held_button(&self, action: UiAction) -> Option<Buttons> {
        (action == UiAction::CloseDialog && self.ui_context() == UiContext::Text)
            .then_some(Buttons::CANCEL)
    }

    /// The start of an action without a game button. While the
    /// options or the map show, the actions on the inventory have no effect, and the
    /// options key goes to the front end, also with a selected item.
    pub(crate) fn ui_action(&mut self, action: UiAction) {
        let context = self.ui_context();
        if !action.contexts().contains(&context) {
            return;
        }
        let overlay_open = self.ui_input.overlay_open;
        match action {
            UiAction::CloseDialog if context == UiContext::Text => {}
            UiAction::ScrollUp | UiAction::ScrollDown if context == UiContext::Text => {
                self.scroll_text(action == UiAction::ScrollDown);
            }
            UiAction::Options if !overlay_open && self.selected_item().is_some() => {
                self.deselect_item();
            }
            UiAction::Map if !self.has_map() => {}
            UiAction::PreviousItem | UiAction::NextItem if overlay_open => {}
            UiAction::PreviousItem => self.select_next_item(false),
            UiAction::NextItem => self.select_next_item(true),
            _ => self.ui_input.actions.push(action),
        }
    }

    /// Selects the item after (or before) the selected item, around the end of the
    /// inventory. Without a selected item, it selects the first (or last) item.
    fn select_next_item(&mut self, forward: bool) {
        let count = self.inventory().len();
        if count == 0 {
            return;
        }
        let selected = self.selected_item().map(|selected| selected.index);
        let index = match (selected, forward) {
            (Some(index), true) => (index + 1) % count,
            (Some(index), false) => (index + count - 1) % count,
            (None, true) => 0,
            (None, false) => count - 1,
        };
        if selected != Some(index) {
            self.select_item(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use da_engine::{Message, Point, Position, test_game};
    use da_input::ControlEvent;

    use super::*;
    use crate::Toggle;

    fn modern() -> Play {
        let mut play = Play::new(test_game::game(), 0);
        play.start(0).unwrap();
        play.advance_to(Duration::ZERO);
        play
    }

    fn press(play: &mut Play, code: KeyCode, character: Option<char>, change: Change) -> bool {
        play.key(
            Device::KEYBOARD,
            Some(code),
            character,
            change,
            Duration::ZERO,
        )
    }

    fn key(code: KeyCode) -> Chord {
        Chord::new(Control::Key(code))
    }

    fn pad(button: GamepadButton) -> Chord {
        Chord::new(Control::Gamepad(button))
    }

    #[test]
    fn the_defaults_are_the_decisions_of_the_user() {
        let table = BindingTable::default();
        let up = table.chords(UiAction::Walk(Direction8::Up));
        assert_eq!(
            up,
            [
                key(KeyCode::KeyW),
                key(KeyCode::ArrowUp),
                Chord::new(Control::Stick(Stick::Left, Direction8::Up)),
                pad(GamepadButton::DPadUp),
            ]
        );
        assert_eq!(
            table.chords(UiAction::Attack),
            [key(KeyCode::Space), pad(GamepadButton::West)]
        );
        assert_eq!(
            table.chords(UiAction::CloseDialog),
            [
                key(KeyCode::KeyQ),
                key(KeyCode::Escape),
                pad(GamepadButton::East)
            ]
        );
        assert_eq!(
            table.chords(UiAction::ScrollUp)[0].label(GamepadStyle::Generic),
            "Shift+W"
        );
        assert_eq!(
            table.chords(UiAction::SelectItem(8)),
            [key(KeyCode::Digit9)]
        );
        let first_key = |action| {
            table
                .prompt_chord(action, ControlKind::Keyboard)
                .map(|chord| chord.label(GamepadStyle::Xbox))
        };
        let first_button = |action| {
            table
                .prompt_chord(action, ControlKind::Gamepad)
                .map(|chord| chord.label(GamepadStyle::Xbox))
        };
        let prompts = [
            (UiAction::Interact, "E", "A"),
            (UiAction::Push, "Shift", "B"),
            (UiAction::Journal, "Tab", "Y"),
            (UiAction::Map, "M", "View"),
            (UiAction::Options, "Esc", "Menu"),
            (UiAction::PreviousItem, "Z", "LB"),
            (UiAction::NextItem, "X", "RB"),
            (UiAction::UseItem, "F", "RT"),
        ];
        for (action, keyboard, gamepad) in prompts {
            assert_eq!(first_key(action).as_deref(), Some(keyboard), "{action:?}");
            assert_eq!(first_button(action).as_deref(), Some(gamepad), "{action:?}");
        }
        assert_eq!(table.actions(key(KeyCode::Insert)).next(), None);
        assert_eq!(
            table.actions(key(KeyCode::KeyA)).collect::<Vec<_>>(),
            [
                UiAction::Walk(Direction8::Left),
                UiAction::JournalPreviousPage
            ]
        );
    }

    #[test]
    fn home_page_up_end_and_page_down_walk_diagonally_with_no_prompt() {
        let diagonals = [
            (Direction8::UpLeft, KeyCode::Home, Buttons::UP_LEFT),
            (Direction8::UpRight, KeyCode::PageUp, Buttons::UP_RIGHT),
            (Direction8::DownLeft, KeyCode::End, Buttons::DOWN_LEFT),
            (
                Direction8::DownRight,
                KeyCode::PageDown,
                Buttons::DOWN_RIGHT,
            ),
        ];
        let mut play = modern();
        let table = play.binding_table().clone();
        for (direction, code, button) in diagonals {
            let walk = UiAction::Walk(direction);
            let d_pad = match direction {
                Direction8::UpLeft => GamepadButton::DPadUpLeft,
                Direction8::UpRight => GamepadButton::DPadUpRight,
                Direction8::DownLeft => GamepadButton::DPadDownLeft,
                _ => GamepadButton::DPadDownRight,
            };
            assert_eq!(
                table.chords(walk),
                [
                    key(code),
                    Chord::new(Control::Stick(Stick::Left, direction)),
                    Chord::new(Control::Gamepad(d_pad)),
                ]
            );
            for kind in [ControlKind::Keyboard, ControlKind::Gamepad] {
                assert_eq!(table.prompt_chord(walk, kind), None, "{direction:?}");
            }
            assert_eq!(
                play.bindings()
                    .actions(Control::Key(code))
                    .collect::<Vec<_>>(),
                [Action::Button(button)]
            );
        }
        assert_eq!(
            table.prompt_chord(UiAction::Walk(Direction8::Up), ControlKind::Keyboard),
            Some(key(KeyCode::KeyW))
        );
        play.set_ui_binding(UiAction::Walk(Direction8::UpLeft), &[key(KeyCode::KeyK)]);
        play.advance_to(Duration::ZERO);
        assert_eq!(
            play.bindings().actions(Control::Key(KeyCode::Home)).next(),
            None
        );
        assert_eq!(
            play.bindings()
                .actions(Control::Key(KeyCode::KeyK))
                .collect::<Vec<_>>(),
            [Action::Button(Buttons::UP_LEFT)]
        );
    }

    #[test]
    fn the_defaults_have_no_conflicts_and_names_read_back() {
        assert_eq!(BindingTable::default().conflicts(), []);
        for action in UiAction::ALL {
            assert_eq!(UiAction::from_name(&action.name()), Some(action));
            for chord in action.default_chords() {
                assert_eq!(Chord::from_symbol(&chord.symbol()), Some(chord));
            }
        }
        let mut table = BindingTable::default();
        table.set(UiAction::Map, &[key(KeyCode::Space)]);
        assert_eq!(
            table.conflicts(),
            [Conflict {
                chord: key(KeyCode::Space),
                first: UiAction::Attack,
                second: UiAction::Map
            }]
        );
    }

    #[test]
    fn esc_and_the_menu_button_always_open_the_options() {
        let escape = key(KeyCode::Escape);
        let menu = Chord::new(Control::Gamepad(GamepadButton::Start));
        let mut table = BindingTable::default();
        table.set(UiAction::Options, &[key(KeyCode::KeyO)]);
        assert_eq!(
            table.chords(UiAction::Options),
            [key(KeyCode::KeyO), escape, menu]
        );
        table.set(UiAction::Attack, &[menu, key(KeyCode::KeyK)]);
        assert_eq!(table.chords(UiAction::Attack), [key(KeyCode::KeyK)]);
        table.set(UiAction::CloseDialog, &[]);
        assert_eq!(table.chords(UiAction::CloseDialog), [escape]);
        assert_eq!(table.conflicts(), []);
    }

    #[test]
    fn a_chord_has_rivals_only_in_the_places_of_the_action() {
        let table = BindingTable::default();
        let a = key(KeyCode::KeyA);
        assert_eq!(
            table.rivals(UiAction::Attack, a),
            [UiAction::Walk(Direction8::Left)],
            "in the journal, A is the previous page"
        );
        assert_eq!(table.rivals(UiAction::Walk(Direction8::Left), a), []);
    }

    #[test]
    fn alt_is_a_modifier_of_a_chord() {
        let chord = Chord {
            modifiers: KeyModifiers {
                alt: true,
                ..KeyModifiers::SHIFT
            },
            control: Control::Key(KeyCode::KeyK),
        };
        assert_eq!(chord.symbol(), "alt+shift+key/KeyK");
        assert_eq!(Chord::from_symbol(&chord.symbol()), Some(chord));
        assert_eq!(chord.label(GamepadStyle::Generic), "Alt+Shift+K");
        let caps = chord.key_caps(KeyStyle::MacSymbols, GamepadStyle::Generic);
        assert_eq!(caps, ["⌥", "⇧", "K"]);
    }

    #[test]
    fn a_change_goes_to_the_profile_and_back() {
        let mut table = BindingTable::default();
        let shift_k = Chord {
            modifiers: KeyModifiers::SHIFT,
            control: Control::Key(KeyCode::KeyK),
        };
        table.set(
            UiAction::Attack,
            &[shift_k, pad(GamepadButton::RightTrigger)],
        );
        table.set(UiAction::Map, &[]);
        let mut profile = Profile::parse("[OPTIONS]\r\nPlaySound=1\r\n");
        table.write(&mut profile);
        let text = profile.text();
        assert!(
            text.ends_with("[Bindings]\r\nattack=shift+key/KeyK gamepad/right-trigger\r\nmap=\r\n"),
            "{text}"
        );
        assert_eq!(BindingTable::read(&Profile::parse(&text)), table);

        table.reset(UiAction::Map);
        assert!(table.is_default(UiAction::Map));
        table.write(&mut profile);
        assert_eq!(profile.string(BINDINGS_SECTION, "map"), None);
        table.reset_all();
        assert_eq!(table, BindingTable::default());
    }

    #[test]
    fn a_change_of_play_goes_to_the_profile_text_and_back() {
        let mut play = modern();
        play.set_ui_binding(UiAction::Journal, &[key(KeyCode::KeyK)]);
        let text = play.profile_text();
        assert!(text.contains("journal=key/KeyK\r\n"), "{text}");
        let mut next = Play::new(test_game::game(), 0);
        next.load_profile(&text);
        assert_eq!(next.binding_table(), play.binding_table());
        next.reset_ui_bindings();
        assert!(!next.profile_text().contains("journal="));
    }

    #[test]
    fn the_mixer_uses_the_table() {
        let mut play = modern();
        let actions = |play: &Play, code| {
            play.bindings()
                .actions(Control::Key(code))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            actions(&play, KeyCode::KeyA),
            [
                Action::Button(Buttons::LEFT),
                Action::Ui(UiAction::JournalPreviousPage)
            ]
        );
        assert_eq!(
            actions(&play, KeyCode::Space),
            [Action::Button(Buttons::ATTACK)]
        );
        assert_eq!(actions(&play, KeyCode::Insert), []);
        assert!(!play.bindings().is_bound(Control::Char('w')));
        play.set_ui_binding(UiAction::Attack, &[key(KeyCode::Insert)]);
        play.advance_to(Duration::ZERO);
        assert_eq!(
            actions(&play, KeyCode::Insert),
            [Action::Button(Buttons::ATTACK)]
        );
    }

    #[test]
    fn frame_stats_are_on_by_default_only_in_debug_mode_and_a_saved_value_wins() {
        let frame_stats = |play: &Play| play.toggles().is_on(Toggle::FrameStats);
        let mut play = modern();
        assert!(!frame_stats(&play));
        play.set_debug_mode(true);
        assert!(frame_stats(&play), "debug mode");
        play.set_debug_mode(false);
        assert!(!frame_stats(&play), "out of debug mode again");

        play.set_debug_mode(true);
        play.set_toggle(Toggle::FrameStats, false);
        let saved = play.profile_text();
        let mut again = modern();
        again.set_debug_mode(true);
        again.load_profile(&saved);
        assert!(
            !frame_stats(&again),
            "the saved value, loaded after debug mode"
        );
        let mut later = modern();
        later.load_profile(&saved);
        later.set_debug_mode(true);
        assert!(
            !frame_stats(&later),
            "the saved value, loaded before debug mode"
        );
    }

    #[test]
    fn debug_keys_need_debug_mode_and_ctrl_shift_in_the_modern_mode() {
        let mut play = modern();
        let frame_stats = |play: &Play| play.toggles().is_on(Toggle::FrameStats);
        press(&mut play, KeyCode::KeyF, Some('f'), Change::Down);
        press(&mut play, KeyCode::KeyF, Some('f'), Change::Up);
        assert!(!frame_stats(&play), "F uses an item");
        press(&mut play, KeyCode::ControlLeft, None, Change::Down);
        press(&mut play, KeyCode::ShiftLeft, None, Change::Down);
        press(&mut play, KeyCode::KeyF, Some('F'), Change::Down);
        press(&mut play, KeyCode::KeyF, Some('F'), Change::Up);
        assert!(!frame_stats(&play), "no debug mode");
        play.set_debug_mode(true);
        assert!(frame_stats(&play), "on by default in debug mode");
        press(&mut play, KeyCode::KeyF, None, Change::Down);
        press(&mut play, KeyCode::KeyF, None, Change::Up);
        assert!(
            !frame_stats(&play),
            "debug mode, Ctrl+Shift, a key without a character"
        );
        press(&mut play, KeyCode::ShiftLeft, None, Change::Up);
        press(&mut play, KeyCode::KeyF, Some('f'), Change::Down);
        assert!(!frame_stats(&play), "Ctrl without Shift");
    }

    #[test]
    fn the_new_keys_close_and_scroll_a_text_and_go_to_the_front_end() {
        let mut play = modern();
        let open = |play: &mut Play| {
            play.session.as_mut().unwrap().state_mut().message = Some(Message {
                anchor: Point { x: 100, y: 120 },
                text: "1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 \
                       27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50"
                    .into(),
                game_dialog: false,
                gives: None,
            });
        };
        open(&mut play);
        assert_eq!(play.ui_context(), UiContext::Text);
        press(&mut play, KeyCode::ShiftLeft, None, Change::Down);
        assert!(press(&mut play, KeyCode::KeyS, Some('S'), Change::Down));
        assert_eq!(play.text_scroll(), 1);
        press(&mut play, KeyCode::KeyS, Some('S'), Change::Up);
        press(&mut play, KeyCode::ShiftLeft, None, Change::Up);
        press(&mut play, KeyCode::KeyQ, Some('q'), Change::Down);
        let mut time = Duration::ZERO;
        while play.open_text().is_some() && time < Duration::from_secs(2) {
            time += Duration::from_millis(50);
            play.advance_to(time);
        }
        assert_eq!(play.open_text(), None, "Q closes the text");
        press(&mut play, KeyCode::KeyQ, Some('q'), Change::Up);

        assert_eq!(play.ui_context(), UiContext::Game);
        for code in [KeyCode::Tab, KeyCode::KeyQ, KeyCode::Escape] {
            press(&mut play, code, None, Change::Down);
            press(&mut play, code, None, Change::Up);
        }
        assert_eq!(
            play.take_ui_actions(),
            [UiAction::Journal, UiAction::Options]
        );
        play.set_journal_open(true);
        press(&mut play, KeyCode::KeyD, Some('d'), Change::Down);
        press(&mut play, KeyCode::KeyD, Some('d'), Change::Up);
        assert_eq!(play.take_ui_actions(), [UiAction::JournalNextPage]);
        play.set_journal_open(false);

        open(&mut play);
        press(&mut play, KeyCode::Escape, None, Change::Down);
        press(&mut play, KeyCode::Escape, None, Change::Up);
        assert_eq!(
            play.take_ui_actions(),
            [],
            "no options while a text is open"
        );
    }

    /// [`modern`], after the start of the game: input then has its effect on the game.
    fn modern_playing() -> (Play, Duration) {
        let mut play = modern();
        let start = Duration::from_secs(5);
        let mut time = Duration::ZERO;
        while time < start {
            time += Duration::from_millis(20);
            play.advance_to(time);
        }
        (play, start)
    }

    /// A teleporter opens the Map section of the journal in the new UI; closing the journal
    /// closes the map of the engine.
    #[test]
    fn a_teleporter_asks_for_the_journal_map_and_its_close_closes_the_engine_map() {
        let (mut play, start) = modern_playing();
        play.take_ui_actions();
        let controls = &mut play.session.as_mut().unwrap().state_mut().controls;
        controls.map_open = true;
        controls.map_teleport = true;
        let mut time = start + Duration::from_millis(20);
        play.advance_to(time);
        assert!(play.teleport_choice());
        assert_eq!(play.take_ui_actions(), [UiAction::Map]);
        time += Duration::from_millis(20);
        play.advance_to(time);
        assert_eq!(play.take_ui_actions(), [], "one request for each choice");
        assert!(!play.teleport_to(0, time), "no visited teleporter cell");
        play.cancel_teleport(time);
        time += Duration::from_millis(60);
        play.advance_to(time);
        assert!(!play.teleport_choice());
        assert!(!play.session.as_ref().unwrap().state().controls.map_open);
    }

    /// The mission text of Marcus gives the first item only when it closes with OK (see
    /// `da_engine::talk`): "Close" closes it with cancel, as Esc in the original, and
    /// "Continue" with OK.
    #[test]
    fn close_cancels_a_text_and_continue_closes_it_with_ok() {
        let gives = (1, Position { x: 1, y: 1 });
        let found_item_after = |close: &dyn Fn(&mut Play, Change, Duration)| {
            let (mut play, start) = modern_playing();
            play.session.as_mut().unwrap().state_mut().message = Some(Message {
                anchor: Point { x: 100, y: 120 },
                text: "the mission".into(),
                game_dialog: true,
                gives: Some(gives),
            });
            close(&mut play, Change::Down, start);
            let end = start + Duration::from_millis(500);
            play.advance_to(end);
            close(&mut play, Change::Up, end);
            assert_eq!(play.open_text(), None);
            play.session.as_ref().unwrap().state().found_item
        };
        let with_key = |code, character| {
            move |play: &mut Play, change, time| {
                play.key(Device::KEYBOARD, Some(code), character, change, time);
            }
        };
        let with_button = |button| {
            move |play: &mut Play, change, time| {
                play.control(ControlEvent {
                    device: Device::gamepad(0),
                    control: Control::Gamepad(button),
                    change,
                    time,
                });
            }
        };
        assert_eq!(found_item_after(&with_key(KeyCode::KeyQ, Some('q'))), None);
        assert_eq!(found_item_after(&with_key(KeyCode::Escape, None)), None);
        assert_eq!(found_item_after(&with_button(GamepadButton::East)), None);
        for (code, character) in [
            (KeyCode::KeyE, Some('e')),
            (KeyCode::Enter, None),
            (KeyCode::NumpadEnter, None),
        ] {
            assert_eq!(
                found_item_after(&with_key(code, character)),
                Some(gives),
                "{code:?}"
            );
        }
        assert_eq!(
            found_item_after(&with_button(GamepadButton::South)),
            Some(gives)
        );
    }

    /// A found item (as the item of Marcus) waits until the player takes it. In the new UI
    /// Talk/use (E) takes it too, as Attack and a click; the original takes it only with
    /// Attack.
    #[test]
    fn talk_takes_a_found_item() {
        let found = (1, Position { x: 1, y: 1 });
        let after_e = || {
            let (mut play, start) = modern_playing();
            play.session.as_mut().unwrap().state_mut().found_item = Some(found);
            play.key(
                Device::KEYBOARD,
                Some(KeyCode::KeyE),
                Some('e'),
                Change::Down,
                start,
            );
            let end = start + Duration::from_millis(200);
            play.advance_to(end);
            play.key(
                Device::KEYBOARD,
                Some(KeyCode::KeyE),
                Some('e'),
                Change::Up,
                end,
            );
            play.advance_to(end + Duration::from_millis(200));
            play.session.as_ref().unwrap().state().found_item
        };
        assert_eq!(after_e(), None, "taken");
    }

    #[test]
    fn key_caps_have_names_or_mac_symbols() {
        let caps = |chord: Chord, key_style| chord.key_caps(key_style, GamepadStyle::Xbox);
        let shift_w = Chord {
            modifiers: KeyModifiers::SHIFT,
            control: Control::Key(KeyCode::KeyW),
        };
        assert_eq!(caps(shift_w, KeyStyle::Names), ["Shift", "W"]);
        assert_eq!(caps(shift_w, KeyStyle::MacSymbols), ["⇧", "W"]);
        let debug_f8 = Chord {
            modifiers: DEBUG_KEY_MODIFIERS,
            control: Control::Key(KeyCode::F8),
        };
        assert_eq!(caps(debug_f8, KeyStyle::MacSymbols), ["⌃", "⇧", "F8"]);
        assert_eq!(caps(key(KeyCode::Escape), KeyStyle::Names), ["Esc"]);
        assert_eq!(caps(key(KeyCode::Escape), KeyStyle::MacSymbols), ["⎋"]);
        assert_eq!(caps(key(KeyCode::Space), KeyStyle::MacSymbols), ["Space"]);
        assert_eq!(
            caps(key(KeyCode::PageUp), KeyStyle::MacSymbols),
            ["Page Up"]
        );
        assert_eq!(
            caps(key(KeyCode::NumpadEnter), KeyStyle::MacSymbols),
            ["Num ↩"]
        );
        assert_eq!(
            caps(pad(GamepadButton::South), KeyStyle::MacSymbols),
            [GamepadButton::South.label(GamepadStyle::Xbox)]
        );
    }

    #[test]
    fn p_pauses_out_of_debug_mode_and_can_change() {
        let (mut play, start) = modern_playing();
        let paused = Play::paused;
        let tap = |play: &mut Play, code, character, time| {
            for change in [Change::Down, Change::Up] {
                play.key(Device::KEYBOARD, Some(code), character, change, time);
            }
            play.advance_to(time + Duration::from_millis(200));
        };
        assert_eq!(
            BindingTable::default().chords(UiAction::Pause),
            [key(KeyCode::KeyP)]
        );
        assert!(!play.debug_mode());
        tap(&mut play, KeyCode::KeyP, Some('p'), start);
        assert!(paused(&play));
        assert!(play.audio.paused(), "the sounds and the music wait");
        tap(
            &mut play,
            KeyCode::KeyP,
            Some('p'),
            start + Duration::from_secs(1),
        );
        assert!(!paused(&play));
        assert!(!play.audio.paused());

        play.set_ui_binding(UiAction::Pause, &[key(KeyCode::Insert)]);
        tap(
            &mut play,
            KeyCode::KeyP,
            Some('p'),
            start + Duration::from_secs(2),
        );
        assert!(!paused(&play), "P has no action now");
        tap(
            &mut play,
            KeyCode::Insert,
            None,
            start + Duration::from_secs(3),
        );
        assert!(paused(&play));
    }

    #[test]
    fn each_debug_tool_has_a_name_and_works_by_name() {
        let tools = DebugTool::all();
        assert_eq!(tools.len(), DebugTool::ACTIONS.len() + TOGGLES.len() + 5);
        for tool in &tools {
            assert!(!tool.name().is_empty(), "{tool:?}");
            assert_eq!(DebugTool::from_name(&tool.name()), Some(*tool));
        }
        assert!(!tools.contains(&DebugTool::Action(Action::Pause)));
        let debug_keys = debug_bindings();
        for character in ('a'..='z').chain(['+', '=', '-']) {
            for action in debug_keys.actions(Control::Char(character)) {
                let game_control = matches!(
                    action,
                    Action::Button(_) | Action::DropItem(_) | Action::Pause
                );
                let debug = tools.contains(&DebugTool::Action(action));
                assert_eq!(debug, !game_control, "{character}: {action:?}");
                assert_eq!(debug, is_debug(action), "{character}: {action:?}");
            }
        }

        let mut play = modern();
        assert!(!play.debug_mode());
        assert!(play.debug_action("toggle-frame-stats", Duration::ZERO));
        assert!(play.toggles().is_on(Toggle::FrameStats));
        assert!(play.debug_action("state-information", Duration::ZERO));
        assert_eq!(play.ui_context(), UiContext::Text);
        assert!(!play.debug_action("pause", Duration::ZERO));
        assert!(!play.debug_action("", Duration::ZERO));
    }

    #[test]
    fn reveal_map_changes_only_the_map_and_unblock_teleporters_changes_the_game() {
        let mut play = modern();
        assert!(!play.map_revealed());
        assert!(play.debug_action("reveal-map", Duration::ZERO));
        assert!(play.map_revealed());
        assert!(play.debug_action("reveal-map", Duration::ZERO));
        assert!(!play.map_revealed());

        let mut game = test_game::game();
        game.hotspots.insert(
            0,
            vec![da_formats::zone_extras::Hotspot {
                kind: da_formats::zone_extras::hotspot_kind::TELEPORTER,
                x: 0,
                y: 0,
                enabled: 0,
                argument: None,
            }],
        );
        let mut play = Play::new(game, 0);
        play.start(0).unwrap();
        assert!(play.debug_action("unblock-teleporters", Duration::ZERO));
        let state = play.session.as_ref().unwrap().state();
        assert_eq!(state.world.zone_state().hotspots[0].enabled, 1);
        assert_eq!(
            play.log.last().map(String::as_str),
            Some("unblock teleporters: 1 enabled, 0 cells marked as visited")
        );
    }

    /// M and the View button of a gamepad: the new UI opens its own map, and only when the
    /// player has the map. The game does not open the map of the original.
    #[test]
    fn the_map_action_goes_to_the_front_end_only_with_the_map() {
        let press_map = |play: &mut Play, from: Duration| {
            let mut time = from;
            for change in [Change::Down, Change::Up] {
                play.key(
                    Device::KEYBOARD,
                    Some(KeyCode::KeyM),
                    Some('m'),
                    change,
                    time,
                );
                for _ in 0..15 {
                    time += Duration::from_millis(20);
                    play.advance_to(time);
                }
            }
            time
        };
        let map_open = |play: &Play| play.session.as_ref().unwrap().state().controls.map_open;
        let (mut play, start) = modern_playing();
        let time = press_map(&mut play, start);
        assert_eq!(play.take_ui_actions(), []);
        assert!(play.debug_action("give-map", time));
        assert!(play.has_map());
        press_map(&mut play, time);
        assert_eq!(play.take_ui_actions(), [UiAction::Map]);
        assert!(!map_open(&play));
    }

    fn held(play: &Play) -> Buttons {
        play.session.as_ref().unwrap().held()
    }

    fn pad_button(play: &mut Play, button: GamepadButton, change: Change, time: Duration) {
        play.control(ControlEvent {
            device: Device::gamepad(0),
            control: Control::Gamepad(button),
            change,
            time,
        });
    }

    /// Two neighbor D-pad arrows walk diagonally (the user, 2026-12-13): the game gets the
    /// diagonal button, not the last arrow.
    #[test]
    fn two_neighbor_d_pad_arrows_hold_the_diagonal_walk() {
        let (mut play, start) = modern_playing();
        pad_button(&mut play, GamepadButton::DPadUp, Change::Down, start);
        assert_eq!(held(&play), Buttons::UP);
        pad_button(&mut play, GamepadButton::DPadLeft, Change::Down, start);
        assert_eq!(held(&play), Buttons::UP_LEFT);
        pad_button(&mut play, GamepadButton::DPadUp, Change::Up, start);
        assert_eq!(held(&play), Buttons::LEFT);
        pad_button(&mut play, GamepadButton::DPadLeft, Change::Up, start);
        assert_eq!(held(&play), Buttons::NONE);
    }

    /// The journal, the options, the map and a text stop the game actions of the controls
    /// whose [`UiAction::contexts`] do not have them, also when another action has the same
    /// control.
    #[test]
    fn a_screen_or_a_text_stops_the_game_actions_of_the_controls() {
        let (mut play, start) = modern_playing();
        assert!(play.debug_action("test-items", start));
        let tap = |play: &mut Play, code, character| {
            for change in [Change::Down, Change::Up] {
                play.key(Device::KEYBOARD, Some(code), character, change, start);
            }
        };
        tap(&mut play, KeyCode::Digit1, Some('1'));
        assert!(play.selected_item().is_some());

        play.set_journal_open(true);
        assert_eq!(play.ui_context(), UiContext::Journal);
        for change in [Change::Down, Change::Up] {
            pad_button(&mut play, GamepadButton::RightTrigger, change, start);
        }
        assert_eq!(play.take_ui_actions(), [UiAction::JournalNextSection]);
        assert!(play.selected_item().is_some(), "no use of the item");
        tap(&mut play, KeyCode::Digit2, Some('2'));
        assert_eq!(play.selected_item().map(|selected| selected.index), Some(0));
        press(&mut play, KeyCode::KeyD, Some('d'), Change::Down);
        assert_eq!(play.take_ui_actions(), [UiAction::JournalNextPage]);
        assert_eq!(
            held(&play),
            Buttons::NONE,
            "D turns the page and does not walk"
        );
        play.set_journal_open(false);
        assert_eq!(held(&play), Buttons::RIGHT, "the held key walks again");
        play.set_journal_open(true);
        assert_eq!(
            held(&play),
            Buttons::NONE,
            "the journal takes the held button"
        );
        press(&mut play, KeyCode::KeyD, Some('d'), Change::Up);
        play.set_journal_open(false);
        assert_eq!(held(&play), Buttons::NONE, "no stuck button");

        play.set_overlay_open(true, start);
        assert_eq!(
            play.ui_context(),
            UiContext::Game,
            "the map key closes the map"
        );
        tap(&mut play, KeyCode::KeyF, Some('f'));
        assert!(play.selected_item().is_some(), "no use of the item");
        let selected = play.selected_item().map(|selected| selected.index);
        play.take_ui_actions();
        tap(&mut play, KeyCode::KeyZ, Some('z'));
        tap(&mut play, KeyCode::KeyX, Some('x'));
        assert_eq!(
            play.selected_item().map(|selected| selected.index),
            selected,
            "no change of the item behind the screen"
        );
        tap(&mut play, KeyCode::Escape, None);
        assert_eq!(play.take_ui_actions(), [UiAction::Options], "Esc closes");
        assert_eq!(
            play.selected_item().map(|selected| selected.index),
            selected,
            "Esc does not deselect behind the screen"
        );
        press(&mut play, KeyCode::KeyW, Some('w'), Change::Down);
        assert_eq!(held(&play), Buttons::NONE);
        play.set_overlay_open(false, start);
        tap(&mut play, KeyCode::KeyX, Some('x'));
        assert_ne!(
            play.selected_item().map(|selected| selected.index),
            selected,
            "X changes the item again"
        );
        assert_eq!(held(&play), Buttons::UP);
        press(&mut play, KeyCode::KeyW, Some('w'), Change::Up);
        assert_eq!(held(&play), Buttons::NONE);

        play.session.as_mut().unwrap().state_mut().message = Some(Message {
            anchor: Point { x: 100, y: 120 },
            text: "a text".into(),
            game_dialog: false,
            gives: None,
        });
        assert_eq!(play.ui_context(), UiContext::Text);
        tap(&mut play, KeyCode::KeyF, Some('f'));
        assert!(play.selected_item().is_some(), "no use of the item");
        press(&mut play, KeyCode::KeyE, Some('e'), Change::Down);
        assert_eq!(held(&play), Buttons::ACTION, "Continue works in a text");
    }

    /// A chord with a modifier holds its action until its key goes up, also when the
    /// modifier goes up first. A repeat of the key starts nothing.
    #[test]
    fn a_chord_with_a_modifier_holds_its_action_until_its_key_goes_up() {
        let (mut play, start) = modern_playing();
        let shift_l = Chord {
            modifiers: KeyModifiers::SHIFT,
            control: Control::Key(KeyCode::KeyL),
        };
        play.set_ui_binding(UiAction::Walk(Direction8::Right), &[shift_l]);
        let key = |play: &mut Play, code, change| {
            play.key(Device::KEYBOARD, Some(code), None, change, start);
        };
        key(&mut play, KeyCode::ShiftLeft, Change::Down);
        key(&mut play, KeyCode::KeyL, Change::Down);
        assert_eq!(held(&play), Buttons::RIGHT.with(Buttons::PUSH));
        key(&mut play, KeyCode::KeyL, Change::Down);
        assert_eq!(held(&play), Buttons::RIGHT.with(Buttons::PUSH), "a repeat");
        key(&mut play, KeyCode::ShiftLeft, Change::Up);
        assert_eq!(held(&play), Buttons::RIGHT, "Shift went up first");
        key(&mut play, KeyCode::KeyL, Change::Down);
        assert_eq!(held(&play), Buttons::RIGHT, "a repeat without Shift");
        key(&mut play, KeyCode::KeyL, Change::Up);
        assert_eq!(held(&play), Buttons::NONE);

        key(&mut play, KeyCode::ShiftLeft, Change::Down);
        key(&mut play, KeyCode::KeyL, Change::Down);
        play.release_device(Device::KEYBOARD, start);
        assert_eq!(held(&play), Buttons::NONE, "the window lost the focus");
        key(&mut play, KeyCode::ShiftLeft, Change::Down);
        key(&mut play, KeyCode::KeyL, Change::Down);
        assert_eq!(
            held(&play),
            Buttons::RIGHT.with(Buttons::PUSH),
            "a new press"
        );
    }

    /// Options, the journal and the map pause the game (user decision 10), and a pause
    /// with P stays after they close.
    #[test]
    fn an_open_screen_pauses_the_game_and_keeps_the_pause_of_p() {
        let (mut play, start) = modern_playing();
        let inactive = |play: &Play| play.session.as_ref().unwrap().state().controls.inactive;
        let mut time = start;
        let mut wait = |play: &mut Play| {
            time += Duration::from_secs(1);
            play.advance_to(time);
            time
        };
        let at = wait(&mut play);
        play.set_overlay_open(true, at);
        let at = wait(&mut play);
        assert!(inactive(&play) && !play.paused());
        play.set_overlay_open(false, at);
        wait(&mut play);
        assert!(!inactive(&play));

        play.set_journal_open(true);
        wait(&mut play);
        assert!(inactive(&play), "the journal pauses the game");
        play.set_journal_open(false);
        let at = wait(&mut play);
        assert!(!inactive(&play));

        play.action(Action::Pause, at);
        let at = wait(&mut play);
        assert!(play.paused());
        play.set_overlay_open(true, at);
        let at = wait(&mut play);
        play.set_overlay_open(false, at);
        let at = wait(&mut play);
        assert!(play.paused() && !inactive(&play), "the pause of P stays");

        play.action(Action::Pause, at);
        let at = wait(&mut play);
        assert!(!play.paused());
        play.set_overlay_open(true, at);
        let at = wait(&mut play);
        play.action(Action::Pause, at);
        let at = wait(&mut play);
        assert!(play.paused(), "P works while a screen is open");
        play.set_overlay_open(false, at);
        wait(&mut play);
        assert!(play.paused() && !inactive(&play), "the pause of P stays");
    }
}
