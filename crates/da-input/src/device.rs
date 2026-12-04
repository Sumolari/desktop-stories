//! The devices that give input.

/// The family of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DeviceKind {
    Keyboard,
    Gamepad,
    /// A mouse, a pen or a touch screen.
    Pointer,
    /// A program that holds actions directly: an agent, a script, a recorded stream, a
    /// test.
    Program,
}

/// One device. Two devices of the same kind (two gamepads, two agents) have different
/// numbers; the platform adapter chooses them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Device {
    pub kind: DeviceKind,
    pub number: u32,
}

impl Device {
    pub const KEYBOARD: Self = Self::new(DeviceKind::Keyboard, 0);
    pub const MOUSE: Self = Self::new(DeviceKind::Pointer, 0);

    #[must_use]
    pub const fn new(kind: DeviceKind, number: u32) -> Self {
        Self { kind, number }
    }

    #[must_use]
    pub const fn gamepad(number: u32) -> Self {
        Self::new(DeviceKind::Gamepad, number)
    }

    #[must_use]
    pub const fn program(number: u32) -> Self {
        Self::new(DeviceKind::Program, number)
    }
}
