//! Analog sticks and triggers as controls that go down and up.

use std::f32::consts::FRAC_PI_4;
use std::time::Duration;

use crate::{Change, Control, ControlEvent, Device, Direction8, GamepadButton, Stick};

/// A stick that is nearer to its center than this part of its full travel is in no
/// direction.
pub const DEFAULT_DEAD_ZONE: f32 = 0.35;
/// A trigger that is pressed further than this part of its travel is down.
const TRIGGER_DOWN: f32 = 0.5;

/// An analog axis. Stick values go from -1 (left, up) to 1 (right, down); trigger values
/// go from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

#[derive(Debug, Clone, Copy, Default)]
struct StickState {
    x: f32,
    y: f32,
    direction: Option<Direction8>,
}

/// Changes the analog axes of one gamepad into [`Control::Stick`] directions and the
/// trigger buttons.
#[derive(Debug, Clone, Copy)]
pub struct StickReader {
    pub dead_zone: f32,
    left: StickState,
    right: StickState,
    left_trigger: bool,
    right_trigger: bool,
}

impl Default for StickReader {
    fn default() -> Self {
        Self {
            dead_zone: DEFAULT_DEAD_ZONE,
            left: StickState::default(),
            right: StickState::default(),
            left_trigger: false,
            right_trigger: false,
        }
    }
}

impl StickReader {
    /// Sets an axis of `device` to `value` and gives the controls that went down or up.
    pub fn axis(
        &mut self,
        device: Device,
        axis: Axis,
        value: f32,
        time: Duration,
    ) -> Vec<ControlEvent> {
        let event = |control, change| ControlEvent {
            device,
            control,
            change,
            time,
        };
        let (stick, state) = match axis {
            Axis::LeftX | Axis::LeftY => (Stick::Left, &mut self.left),
            Axis::RightX | Axis::RightY => (Stick::Right, &mut self.right),
            Axis::LeftTrigger | Axis::RightTrigger => {
                let (button, down) = if axis == Axis::LeftTrigger {
                    (GamepadButton::LeftTrigger, &mut self.left_trigger)
                } else {
                    (GamepadButton::RightTrigger, &mut self.right_trigger)
                };
                let now = value > TRIGGER_DOWN;
                if now == *down {
                    return Vec::new();
                }
                *down = now;
                let change = if now { Change::Down } else { Change::Up };
                return vec![event(Control::Gamepad(button), change)];
            }
        };
        if matches!(axis, Axis::LeftX | Axis::RightX) {
            state.x = value;
        } else {
            state.y = value;
        }
        let direction = direction(state.x, state.y, self.dead_zone);
        if direction == state.direction {
            return Vec::new();
        }
        let old = std::mem::replace(&mut state.direction, direction);
        old.map(|old| event(Control::Stick(stick, old), Change::Up))
            .into_iter()
            .chain(direction.map(|new| event(Control::Stick(stick, new), Change::Down)))
            .collect()
    }
}

/// The nearest of 8 directions, or `None` in the dead zone.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the rounded value is from 0 to 8"
)]
fn direction(x: f32, y: f32, dead_zone: f32) -> Option<Direction8> {
    if x.hypot(y) < dead_zone {
        return None;
    }
    let sector = (x.atan2(-y) / FRAC_PI_4).round().rem_euclid(8.0) as usize;
    Direction8::ALL.get(sector % 8).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAD: Device = Device::gamepad(0);

    fn controls(events: &[ControlEvent]) -> Vec<(Control, Change)> {
        events
            .iter()
            .map(|event| (event.control, event.change))
            .collect()
    }

    #[test]
    fn directions_follow_the_angle() {
        assert_eq!(direction(0.0, -1.0, 0.3), Some(Direction8::Up));
        assert_eq!(direction(1.0, 0.0, 0.3), Some(Direction8::Right));
        assert_eq!(direction(0.0, 1.0, 0.3), Some(Direction8::Down));
        assert_eq!(direction(-1.0, 0.0, 0.3), Some(Direction8::Left));
        assert_eq!(direction(-0.7, -0.7, 0.3), Some(Direction8::UpLeft));
        assert_eq!(direction(0.7, 0.7, 0.3), Some(Direction8::DownRight));
        assert_eq!(direction(0.1, 0.1, 0.3), None);
    }

    #[test]
    fn a_stick_releases_the_old_direction_before_the_new_one() {
        let mut reader = StickReader::default();
        let time = Duration::ZERO;
        let left = |direction| Control::Stick(Stick::Left, direction);
        assert_eq!(
            controls(&reader.axis(PAD, Axis::LeftY, -1.0, time)),
            [(left(Direction8::Up), Change::Down)]
        );
        assert_eq!(reader.axis(PAD, Axis::LeftY, -0.9, time), []);
        assert_eq!(
            controls(&reader.axis(PAD, Axis::LeftX, -0.9, time)),
            [
                (left(Direction8::Up), Change::Up),
                (left(Direction8::UpLeft), Change::Down)
            ]
        );
        reader.axis(PAD, Axis::LeftX, 0.0, time);
        assert_eq!(
            controls(&reader.axis(PAD, Axis::LeftY, 0.0, time)),
            [(left(Direction8::Up), Change::Up)]
        );
    }

    #[test]
    fn a_trigger_is_a_button() {
        let mut reader = StickReader::default();
        let time = Duration::ZERO;
        let trigger = Control::Gamepad(GamepadButton::RightTrigger);
        assert_eq!(reader.axis(PAD, Axis::RightTrigger, 0.2, time), []);
        assert_eq!(
            controls(&reader.axis(PAD, Axis::RightTrigger, 0.8, time)),
            [(trigger, Change::Down)]
        );
        assert_eq!(
            controls(&reader.axis(PAD, Axis::RightTrigger, 0.1, time)),
            [(trigger, Change::Up)]
        );
    }
}
