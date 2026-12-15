//! The input model of the new UI (section 6 of `docs/ui-rework/rust-ui-plan.md`): one
//! event type for keyboard, mouse, touch, pen and gamepad, and the pieces that decide what
//! an event does.
//!
//! - [`detect`]: which input the player uses now (the last device wins).
//! - [`gamepad`]: the diff of the gamepad polls into button and stick transitions.
//! - [`gamepad_ids`]: the pad family from the gamepad id string.
//! - [`symbols`]: the symbol of a control for each pad family and key style.
//! - [`key_style`]: key style D (macOS symbols) or B.
//! - [`prompts`]: the rows of the controls legend for the current input.
//! - [`pad_math`]: the direction of a touch on the walk pad.
//! - [`tap`]: the tap classifier.
//! - [`fling`]: the glide of a scroll after a finger lifts.
//! - [`route`]: where a press on the play area goes.
//! - [`play_point`]: from a device pixel to a pixel of the play area of the core.
//! - [`swallow`]: rule R2, a control that a capture or a screen took does not reach the game.
//! - [`to_core`]: the calls of `Play` for each event, and the play-area pointer state.
//!
//! Units: positions are device pixels. The tap distance, the mouse move distance and the
//! dead center of the walk pad are rules in CSS pixels; the functions take the device
//! pixel ratio to convert them.
//!
//! Pen (answer 62): a pen counts as touch for prompts and taps, and as a mouse for hover.

pub mod detect;
pub mod fling;
pub mod gamepad;
pub mod gamepad_ids;
pub mod key_style;
pub mod pad_math;
pub mod play_point;
pub mod prompts;
pub mod remote;
pub mod route;
pub mod swallow;
pub mod symbols;
pub mod tap;
pub mod to_core;

/// The modifier keys that are down with a key event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag for each modifier key"
)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    /// The Command key on Apple keyboards, the Windows key on others.
    pub meta: bool,
}

/// The device of a pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointerKind {
    Mouse,
    Touch,
    Pen,
}

impl PointerKind {
    /// The input that the prompts show after a press of this pointer. A pen counts as
    /// touch (answer 62).
    #[must_use]
    pub const fn prompt_input(self) -> detect::InputKind {
        match self {
            Self::Mouse => detect::InputKind::Mouse,
            Self::Touch | Self::Pen => detect::InputKind::Touch,
        }
    }

    /// Whether the pointer gives moves with no button down (hover). A pen hovers as a
    /// mouse does (answer 62); a finger gives moves only while it touches.
    #[must_use]
    pub const fn hovers(self) -> bool {
        matches!(self, Self::Mouse | Self::Pen)
    }

    /// Whether a primary press can be a tap (tap to walk). A pen taps as a finger does
    /// (answer 62).
    #[must_use]
    pub const fn taps(self) -> bool {
        matches!(self, Self::Touch | Self::Pen)
    }
}

/// The step of a pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointerPhase {
    Down,
    Move,
    Up,
    /// The platform took the pointer (for example a system gesture). Not a release.
    Cancel,
    /// The pointer left the surface (a mouse or a hovering pen).
    Leave,
}

/// The button of a pointer event. A touch and the tip of a pen are [`Self::Primary`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
    /// Another button, with the W3C `PointerEvent.button` number.
    Other(u8),
}

/// The buttons that are down during a pointer event (W3C `PointerEvent.buttons`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PointerButtons {
    pub primary: bool,
    pub secondary: bool,
    pub middle: bool,
}

impl PointerButtons {
    /// No button is down.
    #[must_use]
    pub const fn none(self) -> bool {
        !(self.primary || self.secondary || self.middle)
    }
}

/// The unit of a wheel delta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WheelUnit {
    Lines,
    Pixels,
}

/// One input event, as each host gives it to the UI with its time.
#[derive(Clone, Debug, PartialEq)]
pub enum InputEvent {
    /// A key went down (also each repeat, with `repeat`) or up. `code` and `key` are the
    /// W3C `KeyboardEvent.code` and `KeyboardEvent.key` (`da_input::w3c_key` reads them).
    Key {
        code: String,
        key: String,
        down: bool,
        repeat: bool,
        mods: Mods,
    },
    /// A pointer event. Each finger has its own `id`. (`x`, `y`) is in device pixels of
    /// the surface. `button` is the button that changed on [`PointerPhase::Down`] and
    /// [`PointerPhase::Up`]; `buttons` are the buttons that are down now.
    Pointer {
        id: u64,
        kind: PointerKind,
        phase: PointerPhase,
        x: f32,
        y: f32,
        button: PointerButton,
        buttons: PointerButtons,
    },
    /// A wheel turn at (`x`, `y`) in device pixels.
    Wheel {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        unit: WheelUnit,
    },
    /// The state of one gamepad at one poll (the host polls once per frame). `id` is the
    /// gamepad name (W3C `Gamepad.id`, SDL name or `GCController` name). `buttons` and
    /// `axes` are in the order of the W3C standard mapping (`da_input::STANDARD_BUTTONS`,
    /// `da_input::STANDARD_AXES`); a button value is 0 to 1.
    Gamepad {
        index: u32,
        id: String,
        buttons: Vec<f32>,
        axes: Vec<f32>,
    },
    GamepadRemoved {
        index: u32,
    },
    /// The window got (`active`) or lost the focus.
    Focus {
        active: bool,
    },
    /// An action of the platform accessibility layer. The `a11y` module routes it.
    A11yAction(accesskit::ActionRequest),
}
