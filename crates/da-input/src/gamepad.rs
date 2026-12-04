//! Gamepads that the platform only lets you poll, as the W3C Gamepad API.

use std::time::Duration;

use crate::{Axis, Change, Control, ControlEvent, Device, GamepadButton, StickReader};

/// The buttons of the W3C "standard" gamepad mapping, by index.
pub const STANDARD_BUTTONS: [GamepadButton; 17] = [
    GamepadButton::South,
    GamepadButton::East,
    GamepadButton::West,
    GamepadButton::North,
    GamepadButton::LeftShoulder,
    GamepadButton::RightShoulder,
    GamepadButton::LeftTrigger,
    GamepadButton::RightTrigger,
    GamepadButton::Back,
    GamepadButton::Start,
    GamepadButton::LeftStick,
    GamepadButton::RightStick,
    GamepadButton::DPadUp,
    GamepadButton::DPadDown,
    GamepadButton::DPadLeft,
    GamepadButton::DPadRight,
    GamepadButton::Guide,
];

/// The axes of the W3C "standard" gamepad mapping, by index.
pub const STANDARD_AXES: [Axis; 4] = [Axis::LeftX, Axis::LeftY, Axis::RightX, Axis::RightY];

/// Compares each poll of one gamepad with the poll before it and gives the controls
/// that went down or up.
#[derive(Debug, Clone, Default)]
pub struct GamepadPoller {
    buttons: [bool; STANDARD_BUTTONS.len()],
    sticks: StickReader,
}

impl GamepadPoller {
    /// Reads a poll of a gamepad with the standard mapping: `buttons` and `axes` in the
    /// order of [`STANDARD_BUTTONS`] and [`STANDARD_AXES`]. Values past these lists are
    /// not used.
    pub fn poll(
        &mut self,
        device: Device,
        buttons: &[bool],
        axes: &[f32],
        time: Duration,
    ) -> Vec<ControlEvent> {
        let mut events = Vec::new();
        for ((held, &now), &button) in self.buttons.iter_mut().zip(buttons).zip(&STANDARD_BUTTONS) {
            if *held != now {
                *held = now;
                events.push(ControlEvent {
                    device,
                    control: Control::Gamepad(button),
                    change: if now { Change::Down } else { Change::Up },
                    time,
                });
            }
        }
        for (&axis, &value) in STANDARD_AXES.iter().zip(axes) {
            events.extend(self.sticks.axis(device, axis, value, time));
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction8, Stick};

    #[test]
    fn a_poll_gives_the_changes_only() {
        let pad = Device::gamepad(1);
        let time = Duration::ZERO;
        let mut poller = GamepadPoller::default();
        let mut buttons = [false; 17];
        buttons[0] = true;
        let events = poller.poll(pad, &buttons, &[0.0, -1.0, 0.0, 0.0], time);
        let controls: Vec<_> = events
            .iter()
            .map(|event| (event.control, event.change))
            .collect();
        assert_eq!(
            controls,
            [
                (Control::Gamepad(GamepadButton::South), Change::Down),
                (Control::Stick(Stick::Left, Direction8::Up), Change::Down)
            ]
        );
        assert_eq!(poller.poll(pad, &buttons, &[0.0, -1.0, 0.0, 0.0], time), []);
        buttons[0] = false;
        let events = poller.poll(pad, &buttons, &[0.0, -1.0], time);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].change, Change::Up);
        assert_eq!(events[0].device, pad);
    }
}
