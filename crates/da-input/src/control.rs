//! The controls of the devices, their labels and their symbol names.

use std::fmt;

/// Defines [`KeyCode`] with the W3C `KeyboardEvent.code` name and the label of each key.
macro_rules! key_codes {
    ($($variant:ident $code:literal $label:literal,)*) => {
        /// A keyboard key by its place on the keyboard, not by its character. The names
        /// are the values of the W3C `KeyboardEvent.code`, which do not depend on the
        /// keyboard layout.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum KeyCode {
            $($variant,)*
        }

        impl KeyCode {
            pub const ALL: &[Self] = &[$(Self::$variant,)*];

            /// The W3C `KeyboardEvent.code` name.
            #[must_use]
            pub fn code(self) -> &'static str {
                match self {
                    $(Self::$variant => $code,)*
                }
            }

            /// The name of the key for the player.
            #[must_use]
            pub fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => $label,)*
                }
            }
        }
    };
}

key_codes! {
    KeyA "KeyA" "A", KeyB "KeyB" "B", KeyC "KeyC" "C", KeyD "KeyD" "D", KeyE "KeyE" "E",
    KeyF "KeyF" "F", KeyG "KeyG" "G", KeyH "KeyH" "H", KeyI "KeyI" "I", KeyJ "KeyJ" "J",
    KeyK "KeyK" "K", KeyL "KeyL" "L", KeyM "KeyM" "M", KeyN "KeyN" "N", KeyO "KeyO" "O",
    KeyP "KeyP" "P", KeyQ "KeyQ" "Q", KeyR "KeyR" "R", KeyS "KeyS" "S", KeyT "KeyT" "T",
    KeyU "KeyU" "U", KeyV "KeyV" "V", KeyW "KeyW" "W", KeyX "KeyX" "X", KeyY "KeyY" "Y",
    KeyZ "KeyZ" "Z",
    Digit0 "Digit0" "0", Digit1 "Digit1" "1", Digit2 "Digit2" "2", Digit3 "Digit3" "3",
    Digit4 "Digit4" "4", Digit5 "Digit5" "5", Digit6 "Digit6" "6", Digit7 "Digit7" "7",
    Digit8 "Digit8" "8", Digit9 "Digit9" "9",
    ArrowUp "ArrowUp" "↑", ArrowDown "ArrowDown" "↓", ArrowLeft "ArrowLeft" "←",
    ArrowRight "ArrowRight" "→",
    Home "Home" "Home", End "End" "End", PageUp "PageUp" "Page Up",
    PageDown "PageDown" "Page Down", Insert "Insert" "Insert", Delete "Delete" "Delete",
    Space "Space" "Space", Enter "Enter" "Enter", Escape "Escape" "Esc", Tab "Tab" "Tab",
    Backspace "Backspace" "Backspace",
    ShiftLeft "ShiftLeft" "Shift", ShiftRight "ShiftRight" "Right Shift",
    ControlLeft "ControlLeft" "Ctrl", ControlRight "ControlRight" "Right Ctrl",
    AltLeft "AltLeft" "Alt", AltRight "AltRight" "Right Alt",
    MetaLeft "MetaLeft" "Meta", MetaRight "MetaRight" "Right Meta",
    Numpad0 "Numpad0" "Num 0", Numpad1 "Numpad1" "Num 1", Numpad2 "Numpad2" "Num 2",
    Numpad3 "Numpad3" "Num 3", Numpad4 "Numpad4" "Num 4", Numpad5 "Numpad5" "Num 5",
    Numpad6 "Numpad6" "Num 6", Numpad7 "Numpad7" "Num 7", Numpad8 "Numpad8" "Num 8",
    Numpad9 "Numpad9" "Num 9", NumpadEnter "NumpadEnter" "Num Enter",
    NumpadAdd "NumpadAdd" "Num +", NumpadSubtract "NumpadSubtract" "Num -",
    NumpadDecimal "NumpadDecimal" "Num .",
    Minus "Minus" "-", Equal "Equal" "=", BracketLeft "BracketLeft" "[",
    BracketRight "BracketRight" "]", Semicolon "Semicolon" ";", Quote "Quote" "'",
    Comma "Comma" ",", Period "Period" ".", Slash "Slash" "/", Backslash "Backslash" "\\",
    Backquote "Backquote" "`",
    F1 "F1" "F1", F2 "F2" "F2", F3 "F3" "F3", F4 "F4" "F4", F5 "F5" "F5", F6 "F6" "F6",
    F7 "F7" "F7", F8 "F8" "F8", F9 "F9" "F9", F10 "F10" "F10", F11 "F11" "F11",
    F12 "F12" "F12",
}

impl KeyCode {
    /// The key with the W3C `KeyboardEvent.code` name `code`, if this list has it.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|key| key.code() == code)
    }

    /// The key that the system reports for this number pad key: with Num Lock off,
    /// Windows gives the number pad keys the codes of the arrows, Home, Page Up, End,
    /// Page Down, Insert and Delete. Other keys do not change.
    #[must_use]
    pub fn with_num_lock(self, num_lock: bool) -> Self {
        if num_lock {
            return self;
        }
        match self {
            Self::Numpad8 => Self::ArrowUp,
            Self::Numpad2 => Self::ArrowDown,
            Self::Numpad4 => Self::ArrowLeft,
            Self::Numpad6 => Self::ArrowRight,
            Self::Numpad7 => Self::Home,
            Self::Numpad9 => Self::PageUp,
            Self::Numpad1 => Self::End,
            Self::Numpad3 => Self::PageDown,
            Self::Numpad0 => Self::Insert,
            Self::NumpadDecimal => Self::Delete,
            other => other,
        }
    }
}

/// A button of a gamepad, by its place, as in the SDL and W3C standard layouts. The
/// four face buttons are named by their place, because their letters differ between
/// gamepads (see [`GamepadStyle`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GamepadButton {
    South,
    East,
    West,
    North,
    LeftShoulder,
    RightShoulder,
    LeftTrigger,
    RightTrigger,
    Back,
    Start,
    Guide,
    LeftStick,
    RightStick,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
    /// Two neighbor arrows held together (see [`crate::DPadDiagonals`]).
    DPadUpLeft,
    DPadUpRight,
    DPadDownLeft,
    DPadDownRight,
}

impl GamepadButton {
    const NAMES: [(Self, &'static str); 21] = [
        (Self::South, "south"),
        (Self::East, "east"),
        (Self::West, "west"),
        (Self::North, "north"),
        (Self::LeftShoulder, "left-shoulder"),
        (Self::RightShoulder, "right-shoulder"),
        (Self::LeftTrigger, "left-trigger"),
        (Self::RightTrigger, "right-trigger"),
        (Self::Back, "back"),
        (Self::Start, "start"),
        (Self::Guide, "guide"),
        (Self::LeftStick, "left-stick"),
        (Self::RightStick, "right-stick"),
        (Self::DPadUp, "dpad-up"),
        (Self::DPadDown, "dpad-down"),
        (Self::DPadLeft, "dpad-left"),
        (Self::DPadRight, "dpad-right"),
        (Self::DPadUpLeft, "dpad-up-left"),
        (Self::DPadUpRight, "dpad-up-right"),
        (Self::DPadDownLeft, "dpad-down-left"),
        (Self::DPadDownRight, "dpad-down-right"),
    ];

    /// A stable name, for symbol names and settings.
    #[must_use]
    pub fn name(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(button, _)| *button == self)
            .map_or("", |(_, name)| name)
    }

    /// The button with the stable name `name` (see [`Self::name`]).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .find(|(_, other)| *other == name)
            .map(|(button, _)| *button)
    }

    /// The text on or near the button, for a gamepad of `style`.
    #[must_use]
    pub fn label(self, style: GamepadStyle) -> &'static str {
        let face = |generic, xbox, playstation, nintendo| match style {
            GamepadStyle::Generic => generic,
            GamepadStyle::Xbox => xbox,
            GamepadStyle::PlayStation => playstation,
            GamepadStyle::Nintendo => nintendo,
        };
        match self {
            Self::South => face("South button", "A", "✕", "B"),
            Self::East => face("East button", "B", "○", "A"),
            Self::West => face("West button", "X", "□", "Y"),
            Self::North => face("North button", "Y", "△", "X"),
            Self::LeftShoulder => face("Left shoulder", "LB", "L1", "L"),
            Self::RightShoulder => face("Right shoulder", "RB", "R1", "R"),
            Self::LeftTrigger => face("Left trigger", "LT", "L2", "ZL"),
            Self::RightTrigger => face("Right trigger", "RT", "R2", "ZR"),
            Self::Back => face("Back", "View", "Share", "−"),
            Self::Start => face("Start", "Menu", "Options", "+"),
            Self::Guide => face("Guide", "Xbox", "PS", "Home"),
            Self::LeftStick => face("Left stick press", "LS", "L3", "Left stick press"),
            Self::RightStick => face("Right stick press", "RS", "R3", "Right stick press"),
            Self::DPadUp => "D-pad ↑",
            Self::DPadDown => "D-pad ↓",
            Self::DPadLeft => "D-pad ←",
            Self::DPadRight => "D-pad →",
            Self::DPadUpLeft => "D-pad ↖",
            Self::DPadUpRight => "D-pad ↗",
            Self::DPadDownLeft => "D-pad ↙",
            Self::DPadDownRight => "D-pad ↘",
        }
    }
}

/// The labels of the face buttons and the other buttons differ between gamepads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GamepadStyle {
    /// Names by place ("South button"), for an unknown gamepad.
    #[default]
    Generic,
    Xbox,
    PlayStation,
    Nintendo,
}

impl GamepadStyle {
    /// The style of a gamepad from the name or identifier that the platform gives, for
    /// example the SDL gamepad name or the W3C `Gamepad.id`, which can hold the USB
    /// vendor number (Sony `054c`, Nintendo `057e`, Microsoft `045e`).
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        let name = name.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
        if has(&[
            "playstation",
            "dualshock",
            "dualsense",
            "ps3",
            "ps4",
            "ps5",
            "054c",
        ]) {
            Self::PlayStation
        } else if has(&["nintendo", "switch", "joy-con", "057e"]) {
            Self::Nintendo
        } else if has(&["xbox", "xinput", "045e"]) {
            Self::Xbox
        } else {
            Self::Generic
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Stick {
    Left,
    Right,
}

/// One of 8 directions, as an analog stick gives them after a [`crate::StickReader`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Direction8 {
    Up,
    UpRight,
    Right,
    DownRight,
    Down,
    DownLeft,
    Left,
    UpLeft,
}

impl Direction8 {
    /// Clockwise from up.
    pub const ALL: [Self; 8] = [
        Self::Up,
        Self::UpRight,
        Self::Right,
        Self::DownRight,
        Self::Down,
        Self::DownLeft,
        Self::Left,
        Self::UpLeft,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::UpRight => "up-right",
            Self::Right => "right",
            Self::DownRight => "down-right",
            Self::Down => "down",
            Self::DownLeft => "down-left",
            Self::Left => "left",
            Self::UpLeft => "up-left",
        }
    }

    #[must_use]
    pub fn arrow(self) -> &'static str {
        match self {
            Self::Up => "↑",
            Self::UpRight => "↗",
            Self::Right => "→",
            Self::DownRight => "↘",
            Self::Down => "↓",
            Self::DownLeft => "↙",
            Self::Left => "←",
            Self::UpLeft => "↖",
        }
    }
}

/// A control of a device: something that goes down and up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Control {
    /// A keyboard key by its place.
    Key(KeyCode),
    /// A keyboard key by the character that it types, for keys whose place differs
    /// between keyboard layouts (for example `+`). Letters are lower case.
    Char(char),
    Gamepad(GamepadButton),
    /// An analog stick held in a direction.
    Stick(Stick, Direction8),
}

/// The device family of a control, to show only the controls of some devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ControlKind {
    Keyboard,
    Gamepad,
}

impl Control {
    #[must_use]
    pub fn kind(self) -> ControlKind {
        match self {
            Self::Key(_) | Self::Char(_) => ControlKind::Keyboard,
            Self::Gamepad(_) | Self::Stick(..) => ControlKind::Gamepad,
        }
    }

    /// The text for the player, with gamepad buttons named for `style`.
    #[must_use]
    pub fn label(self, style: GamepadStyle) -> String {
        match self {
            Self::Key(key) => key.label().to_owned(),
            Self::Char(character) => character.to_uppercase().to_string(),
            Self::Gamepad(button) => button.label(style).to_owned(),
            Self::Stick(stick, direction) => {
                let side = match stick {
                    Stick::Left => "Left",
                    Stick::Right => "Right",
                };
                format!("{side} stick {}", direction.arrow())
            }
        }
    }

    /// A stable name, for example `key/ArrowUp`, `char/+`, `gamepad/south` or
    /// `stick/left/up-left`: a user interface can choose an icon for each.
    #[must_use]
    pub fn symbol(self) -> String {
        match self {
            Self::Key(key) => format!("key/{}", key.code()),
            Self::Char(character) => format!("char/{character}"),
            Self::Gamepad(button) => format!("gamepad/{}", button.name()),
            Self::Stick(stick, direction) => {
                let side = match stick {
                    Stick::Left => "left",
                    Stick::Right => "right",
                };
                format!("stick/{side}/{}", direction.name())
            }
        }
    }

    /// The control with the symbol name `symbol` (see [`Self::symbol`]), for example
    /// from a settings file.
    #[must_use]
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        let (family, rest) = symbol.split_once('/')?;
        match family {
            "key" => KeyCode::from_code(rest).map(Self::Key),
            "char" => {
                let mut characters = rest.chars();
                match (characters.next(), characters.next()) {
                    (Some(character), None) => Some(Self::Char(character)),
                    _ => None,
                }
            }
            "gamepad" => GamepadButton::from_name(rest).map(Self::Gamepad),
            "stick" => {
                let (side, direction) = rest.split_once('/')?;
                let stick = match side {
                    "left" => Stick::Left,
                    "right" => Stick::Right,
                    _ => return None,
                };
                Direction8::ALL
                    .into_iter()
                    .find(|other| other.name() == direction)
                    .map(|direction| Self::Stick(stick, direction))
            }
            _ => None,
        }
    }
}

impl fmt::Display for Control {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label(GamepadStyle::Generic))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_codes_have_unique_names_and_read_back() {
        for key in KeyCode::ALL {
            assert_eq!(KeyCode::from_code(key.code()), Some(*key));
        }
        assert_eq!(KeyCode::from_code("Fn"), None);
    }

    #[test]
    fn symbols_read_back() {
        let mut controls: Vec<Control> = KeyCode::ALL.iter().copied().map(Control::Key).collect();
        controls.extend(
            GamepadButton::NAMES
                .iter()
                .map(|(button, _)| Control::Gamepad(*button)),
        );
        for direction in Direction8::ALL {
            controls.push(Control::Stick(Stick::Left, direction));
            controls.push(Control::Stick(Stick::Right, direction));
        }
        controls.extend([Control::Char('+'), Control::Char('/'), Control::Char('w')]);
        for control in controls {
            assert_eq!(Control::from_symbol(&control.symbol()), Some(control));
        }
        for wrong in [
            "",
            "key/Fn",
            "char/ab",
            "gamepad/z",
            "stick/middle/up",
            "mouse/left",
        ] {
            assert_eq!(Control::from_symbol(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_number_pad_gives_navigation_keys_without_num_lock() {
        assert_eq!(KeyCode::Numpad7.with_num_lock(false), KeyCode::Home);
        assert_eq!(KeyCode::Numpad0.with_num_lock(false), KeyCode::Insert);
        assert_eq!(KeyCode::Numpad7.with_num_lock(true), KeyCode::Numpad7);
        assert_eq!(KeyCode::Space.with_num_lock(false), KeyCode::Space);
    }

    #[test]
    fn labels_follow_the_gamepad_style() {
        let south = Control::Gamepad(GamepadButton::South);
        assert_eq!(south.label(GamepadStyle::Xbox), "A");
        assert_eq!(south.label(GamepadStyle::PlayStation), "✕");
        assert_eq!(south.label(GamepadStyle::Nintendo), "B");
        assert_eq!(south.symbol(), "gamepad/south");
        let stick = Control::Stick(Stick::Left, Direction8::UpLeft);
        assert_eq!(stick.symbol(), "stick/left/up-left");
        assert_eq!(Control::Char('+').label(GamepadStyle::Generic), "+");
        assert_eq!(Control::Key(KeyCode::PageUp).to_string(), "Page Up");
        assert_eq!(
            GamepadStyle::from_name("DualSense Wireless Controller"),
            GamepadStyle::PlayStation
        );
        assert_eq!(
            GamepadStyle::from_name("Xbox 360 Controller (XInput STANDARD GAMEPAD)"),
            GamepadStyle::Xbox
        );
        assert_eq!(
            GamepadStyle::from_name("Unknown pad"),
            GamepadStyle::Generic
        );
    }
}
