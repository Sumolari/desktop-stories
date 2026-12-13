//! A D-pad gives each arrow as a button of its own. Two neighbor arrows held together are
//! one diagonal control here (for example [`GamepadButton::DPadUpLeft`]), so that a
//! binding can walk diagonally: the game keeps only the last walk key that went down.

use std::collections::HashMap;

use crate::{Change, Control, ControlEvent, Device, GamepadButton};

/// The arrows of the D-pad of each device, and the control they give.
#[derive(Debug, Clone, Default)]
pub struct DPadDiagonals {
    held: HashMap<Device, Arrows>,
}

/// The held arrows, in the order up, down, left, right.
#[derive(Debug, Clone, Copy, Default)]
struct Arrows([bool; 4]);

impl Arrows {
    /// Sets `button` if it is an arrow; gives whether it is one.
    fn set(&mut self, button: GamepadButton, down: bool) -> bool {
        let index = match button {
            GamepadButton::DPadUp => 0,
            GamepadButton::DPadDown => 1,
            GamepadButton::DPadLeft => 2,
            GamepadButton::DPadRight => 3,
            _ => return false,
        };
        self.0[index] = down;
        true
    }

    /// The control of the held arrows; two opposite arrows cancel each other.
    fn control(self) -> Option<GamepadButton> {
        let [up, down, left, right] = self.0;
        let axis = |minus: bool, plus: bool| i8::from(plus) - i8::from(minus);
        match (axis(up, down), axis(left, right)) {
            (-1, 0) => Some(GamepadButton::DPadUp),
            (1, 0) => Some(GamepadButton::DPadDown),
            (0, -1) => Some(GamepadButton::DPadLeft),
            (0, 1) => Some(GamepadButton::DPadRight),
            (-1, -1) => Some(GamepadButton::DPadUpLeft),
            (-1, 1) => Some(GamepadButton::DPadUpRight),
            (1, -1) => Some(GamepadButton::DPadDownLeft),
            (1, 1) => Some(GamepadButton::DPadDownRight),
            _ => None,
        }
    }
}

impl DPadDiagonals {
    /// The controls that `event` gives: the event itself if it is not a D-pad arrow, else
    /// the release of the old D-pad control and the press of the new one.
    pub fn control(&mut self, event: ControlEvent) -> Vec<ControlEvent> {
        let Control::Gamepad(button) = event.control else {
            return vec![event];
        };
        let arrows = self.held.entry(event.device).or_default();
        let before = arrows.control();
        if !arrows.set(button, event.change == Change::Down) {
            return vec![event];
        }
        let after = arrows.control();
        if before == after {
            return Vec::new();
        }
        let with = |button, change| ControlEvent {
            control: Control::Gamepad(button),
            change,
            ..event
        };
        before
            .map(|button| with(button, Change::Up))
            .into_iter()
            .chain(after.map(|button| with(button, Change::Down)))
            .collect()
    }

    /// Forgets the arrows of `device` (it went away, or all its controls were released).
    pub fn release(&mut self, device: Device) {
        self.held.remove(&device);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const PAD: Device = Device::gamepad(0);

    fn press(
        diagonals: &mut DPadDiagonals,
        button: GamepadButton,
        down: bool,
    ) -> Vec<(GamepadButton, Change)> {
        let change = if down { Change::Down } else { Change::Up };
        diagonals
            .control(ControlEvent {
                device: PAD,
                control: Control::Gamepad(button),
                change,
                time: Duration::ZERO,
            })
            .into_iter()
            .map(|event| match event.control {
                Control::Gamepad(button) => (button, event.change),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn two_neighbor_arrows_are_one_diagonal() {
        use GamepadButton::{DPadLeft, DPadUp, DPadUpLeft};
        let mut diagonals = DPadDiagonals::default();
        assert_eq!(
            press(&mut diagonals, DPadUp, true),
            [(DPadUp, Change::Down)]
        );
        assert_eq!(
            press(&mut diagonals, DPadLeft, true),
            [(DPadUp, Change::Up), (DPadUpLeft, Change::Down)]
        );
        assert_eq!(
            press(&mut diagonals, DPadUp, false),
            [(DPadUpLeft, Change::Up), (DPadLeft, Change::Down)]
        );
        assert_eq!(
            press(&mut diagonals, DPadLeft, false),
            [(DPadLeft, Change::Up)]
        );
    }

    #[test]
    fn opposite_arrows_cancel_and_other_buttons_pass() {
        use GamepadButton::{DPadDown, DPadUp, South};
        let mut diagonals = DPadDiagonals::default();
        press(&mut diagonals, DPadUp, true);
        assert_eq!(
            press(&mut diagonals, DPadDown, true),
            [(DPadUp, Change::Up)]
        );
        assert_eq!(press(&mut diagonals, South, true), [(South, Change::Down)]);
        assert_eq!(
            press(&mut diagonals, DPadUp, false),
            [(DPadDown, Change::Down)]
        );
    }
}
