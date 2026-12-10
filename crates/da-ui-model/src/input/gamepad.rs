//! The gamepad polls (plan section 6.2). The host gives the full state of each gamepad
//! once per frame ([`super::InputEvent::Gamepad`]); this module keeps the last state of
//! each pad and gives the transitions: buttons and stick directions that went down or up.

use std::collections::HashMap;
use std::time::Duration;

use da_input::{
    Change, Control, ControlEvent, DEFAULT_DEAD_ZONE, Device, GamepadPoller, STANDARD_BUTTONS,
};

/// A button with this value or more is down. The web host gives 1 for a W3C
/// `GamepadButton.pressed` button and 0 for others, so the browser threshold applies
/// there. Other hosts give the analog value.
pub const BUTTON_DOWN: f32 = 0.5;

/// The transitions of one poll of one gamepad.
#[derive(Clone, Debug, PartialEq)]
pub struct GamepadPoll {
    pub index: u32,
    /// The buttons and stick directions that went down or up, in the order of
    /// `da_input::GamepadPoller`. The core takes them as they are (`Play::control`).
    pub events: Vec<ControlEvent>,
    /// No button is down and each stick is in its dead zone.
    pub at_rest: bool,
}

impl GamepadPoll {
    /// The controls that went down in this poll.
    pub fn downs(&self) -> impl Iterator<Item = Control> + '_ {
        self.changes(Change::Down)
    }

    /// The controls that went up in this poll.
    pub fn ups(&self) -> impl Iterator<Item = Control> + '_ {
        self.changes(Change::Up)
    }

    fn changes(&self, change: Change) -> impl Iterator<Item = Control> + '_ {
        self.events
            .iter()
            .filter(move |event| event.change == change)
            .map(|event| event.control)
    }
}

/// The last state of each gamepad, by its index.
#[derive(Clone, Debug, Default)]
pub struct Gamepads {
    pads: HashMap<u32, GamepadPoller>,
}

impl Gamepads {
    /// Reads a poll of the gamepad `index`: `buttons` and `axes` in the order of the W3C
    /// standard mapping. A new index starts at rest.
    pub fn poll(
        &mut self,
        index: u32,
        buttons: &[f32],
        axes: &[f32],
        time: Duration,
    ) -> GamepadPoll {
        let pressed: Vec<bool> = buttons
            .iter()
            .take(STANDARD_BUTTONS.len())
            .map(|&value| value >= BUTTON_DOWN)
            .collect();
        let events =
            self.pads
                .entry(index)
                .or_default()
                .poll(Device::gamepad(index), &pressed, axes, time);
        let at_rest =
            !pressed.contains(&true) && axes.iter().all(|axis| axis.abs() < DEFAULT_DEAD_ZONE);
        GamepadPoll {
            index,
            events,
            at_rest,
        }
    }

    /// Forgets the gamepad `index`. Returns whether it was known.
    pub fn remove(&mut self, index: u32) -> bool {
        self.pads.remove(&index).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_input::{Direction8, GamepadButton, Stick};

    #[test]
    fn a_poll_gives_the_transitions_only() {
        let mut pads = Gamepads::default();
        let time = Duration::ZERO;
        let rest = [0.0; 4];
        let mut buttons = [0.0; 17];
        let first = pads.poll(0, &buttons, &rest, time);
        assert!(first.events.is_empty() && first.at_rest);
        buttons[0] = 1.0;
        let down = pads.poll(0, &buttons, &[0.0, -1.0, 0.0, 0.0], time);
        assert_eq!(
            down.downs().collect::<Vec<_>>(),
            [
                Control::Gamepad(GamepadButton::South),
                Control::Stick(Stick::Left, Direction8::Up)
            ]
        );
        assert!(!down.at_rest);
        let held = pads.poll(0, &buttons, &[0.0, -1.0, 0.0, 0.0], time);
        assert_eq!(held.events, []);
        buttons[0] = 0.2;
        let up = pads.poll(0, &buttons, &rest, time);
        assert_eq!(up.ups().count(), 2);
        assert!(up.at_rest, "an analog value under the threshold is up");
        assert!(pads.remove(0));
        assert!(!pads.remove(0));
    }

    #[test]
    fn each_gamepad_has_its_own_state() {
        let mut pads = Gamepads::default();
        let pressed = [1.0];
        assert_eq!(pads.poll(0, &pressed, &[], Duration::ZERO).events.len(), 1);
        let other = pads.poll(1, &pressed, &[], Duration::ZERO);
        assert_eq!(other.events[0].device, Device::gamepad(1));
    }
}
