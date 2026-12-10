//! Which input the player uses now. The last device that the player used wins: a key, a
//! mouse click or a clear mouse move, a touch or a pen, or a gamepad button or stick.

use std::collections::HashMap;

use super::{InputEvent, PointerPhase};

/// The input that the prompts show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputKind {
    Keyboard,
    Mouse,
    Gamepad,
    /// A finger, or a pen (answer 62).
    Touch,
}

/// A mouse move counts as a use of the mouse only after this distance in CSS px, so a
/// small push of the desk does not change the prompts.
pub const MOUSE_MOVE_DISTANCE: f32 = 8.0;

/// A stick counts as used past this part of its full travel.
pub const STICK_THRESHOLD: f32 = 0.5;

/// Whether a gamepad state shows a use: a button down or a stick past `threshold`.
#[must_use]
pub fn gamepad_active(buttons: &[f32], axes: &[f32], threshold: f32) -> bool {
    buttons.iter().any(|&value| value > 0.0) || axes.iter().any(|axis| axis.abs() > threshold)
}

/// The state of the input choice.
#[derive(Clone, Debug)]
pub struct InputTracker {
    kind: InputKind,
    /// The id of the gamepad that the player used last; empty before the first one.
    gamepad_id: String,
    /// The mouse move since the last use of another device, in CSS px.
    mouse_distance: f32,
    /// The last mouse position in device px.
    mouse_at: Option<(f32, f32)>,
    /// Whether each gamepad (by index) showed a use at its last poll.
    gamepad_was_active: HashMap<u32, bool>,
}

impl InputTracker {
    #[must_use]
    pub fn new(initial: InputKind) -> Self {
        Self {
            kind: initial,
            gamepad_id: String::new(),
            mouse_distance: 0.0,
            mouse_at: None,
            gamepad_was_active: HashMap::new(),
        }
    }

    #[must_use]
    pub const fn kind(&self) -> InputKind {
        self.kind
    }

    #[must_use]
    pub fn gamepad_id(&self) -> &str {
        &self.gamepad_id
    }

    /// Tells of a use of `next`; `gamepad_id` names the gamepad for
    /// [`InputKind::Gamepad`]. Returns whether the kind or the gamepad changed.
    pub fn use_input(&mut self, next: InputKind, gamepad_id: Option<&str>) -> bool {
        let pad_changed =
            next == InputKind::Gamepad && gamepad_id.is_some_and(|id| id != self.gamepad_id);
        if pad_changed && let Some(id) = gamepad_id {
            id.clone_into(&mut self.gamepad_id);
        }
        if next != InputKind::Mouse {
            self.mouse_distance = 0.0;
        }
        if next == self.kind && !pad_changed {
            return false;
        }
        self.kind = next;
        true
    }

    /// A mouse move of (`dx`, `dy`) device px, with `dpr` device px for each CSS px. The
    /// moves add up until [`MOUSE_MOVE_DISTANCE`]. Returns whether the kind changed.
    pub fn mouse_move(&mut self, dx: f32, dy: f32, dpr: f32) -> bool {
        if self.kind == InputKind::Mouse {
            return false;
        }
        self.mouse_distance += dx.hypot(dy) / dpr.max(f32::MIN_POSITIVE);
        if self.mouse_distance < MOUSE_MOVE_DISTANCE {
            return false;
        }
        self.use_input(InputKind::Mouse, None)
    }

    /// Reads the use of a device in `event`, with `dpr` device px for each CSS px.
    /// Returns whether the kind or the gamepad changed.
    pub fn observe(&mut self, event: &InputEvent, dpr: f32) -> bool {
        match event {
            InputEvent::Key {
                down: true,
                repeat: false,
                ..
            } => self.use_input(InputKind::Keyboard, None),
            InputEvent::Pointer {
                kind, phase, x, y, ..
            } => {
                let mouse = *kind == super::PointerKind::Mouse;
                let last = if mouse {
                    self.mouse_at.replace((*x, *y))
                } else {
                    None
                };
                match phase {
                    PointerPhase::Down => self.use_input(kind.prompt_input(), None),
                    PointerPhase::Move => {
                        last.is_some_and(|(lx, ly)| self.mouse_move(x - lx, y - ly, dpr))
                    }
                    PointerPhase::Leave if mouse => {
                        self.mouse_at = None;
                        false
                    }
                    _ => false,
                }
            }
            InputEvent::Wheel { .. } => self.use_input(InputKind::Mouse, None),
            InputEvent::Gamepad {
                index,
                id,
                buttons,
                axes,
            } => {
                let now = gamepad_active(buttons, axes, STICK_THRESHOLD);
                let before = self.gamepad_was_active.insert(*index, now).unwrap_or(false);
                now && !before && self.use_input(InputKind::Gamepad, Some(id))
            }
            InputEvent::GamepadRemoved { index } => {
                self.gamepad_was_active.remove(index);
                false
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{Mods, PointerButton, PointerButtons, PointerKind};

    fn pointer(kind: PointerKind, phase: PointerPhase, x: f32, y: f32) -> InputEvent {
        InputEvent::Pointer {
            id: 1,
            kind,
            phase,
            x,
            y,
            button: PointerButton::Primary,
            buttons: PointerButtons::default(),
        }
    }

    #[test]
    fn a_pointer_press_gives_touch_for_a_finger_or_a_pen_else_mouse() {
        assert_eq!(PointerKind::Touch.prompt_input(), InputKind::Touch);
        assert_eq!(PointerKind::Mouse.prompt_input(), InputKind::Mouse);
        // Answer 62. The JS UI gave mouse for a pen.
        assert_eq!(PointerKind::Pen.prompt_input(), InputKind::Touch);
        assert!(PointerKind::Pen.hovers() && PointerKind::Mouse.hovers());
        assert!(!PointerKind::Touch.hovers());
    }

    #[test]
    fn a_gamepad_is_active_with_a_button_down_or_a_stick_past_the_threshold() {
        assert!(!gamepad_active(
            &[0.0, 0.0, 0.0],
            &[0.1, -0.2],
            STICK_THRESHOLD
        ));
        assert!(gamepad_active(&[0.0, 1.0], &[], STICK_THRESHOLD));
        assert!(gamepad_active(&[], &[0.0, -0.8], STICK_THRESHOLD));
        assert!(!gamepad_active(&[], &[0.5], STICK_THRESHOLD));
    }

    #[test]
    fn the_last_used_device_wins_and_the_tracker_tells_only_of_changes() {
        let mut tracker = InputTracker::new(InputKind::Keyboard);
        let mut changes = Vec::new();
        let mut step = |tracker: &mut InputTracker, kind, id: Option<&str>| {
            let is_new = tracker.use_input(kind, id);
            if is_new {
                changes.push((tracker.kind(), tracker.gamepad_id().to_owned()));
            }
            is_new
        };
        assert!(!step(&mut tracker, InputKind::Keyboard, None));
        assert!(step(&mut tracker, InputKind::Touch, None));
        assert!(step(&mut tracker, InputKind::Gamepad, Some("pad 1")));
        assert!(!step(&mut tracker, InputKind::Gamepad, Some("pad 1")));
        assert!(
            step(&mut tracker, InputKind::Gamepad, Some("pad 2")),
            "another pad changes the symbols"
        );
        assert!(step(&mut tracker, InputKind::Keyboard, None));
        let expected = [
            (InputKind::Touch, ""),
            (InputKind::Gamepad, "pad 1"),
            (InputKind::Gamepad, "pad 2"),
            (InputKind::Keyboard, "pad 2"),
        ];
        let expected: Vec<_> = expected
            .iter()
            .map(|(kind, id)| (*kind, (*id).to_owned()))
            .collect();
        assert_eq!(changes, expected);
    }

    #[test]
    fn small_mouse_moves_add_up_before_the_mouse_wins() {
        let mut tracker = InputTracker::new(InputKind::Keyboard);
        assert!(!tracker.mouse_move(MOUSE_MOVE_DISTANCE / 2.0 - 1.0, 0.0, 1.0));
        assert_eq!(tracker.kind(), InputKind::Keyboard);
        assert!(tracker.mouse_move(0.0, MOUSE_MOVE_DISTANCE / 2.0 + 1.0, 1.0));
        assert_eq!(tracker.kind(), InputKind::Mouse);
        tracker.use_input(InputKind::Keyboard, None);
        assert!(
            !tracker.mouse_move(1.0, 0.0, 1.0),
            "the distance starts again after another device"
        );
    }

    #[test]
    fn the_mouse_move_distance_is_in_css_px() {
        let mut tracker = InputTracker::new(InputKind::Keyboard);
        assert!(!tracker.mouse_move(MOUSE_MOVE_DISTANCE * 2.0 - 1.0, 0.0, 2.0));
        assert!(tracker.mouse_move(1.0, 0.0, 2.0));
    }

    #[test]
    fn events_tell_of_the_device_that_the_player_uses() {
        let mut tracker = InputTracker::new(InputKind::Mouse);
        let key = |down, repeat| InputEvent::Key {
            code: "KeyW".to_owned(),
            key: "w".to_owned(),
            down,
            repeat,
            mods: Mods::default(),
        };
        assert!(tracker.observe(&key(true, false), 1.0));
        assert_eq!(tracker.kind(), InputKind::Keyboard);
        // A mouse move needs a first position.
        assert!(!tracker.observe(
            &pointer(PointerKind::Mouse, PointerPhase::Move, 0.0, 0.0),
            1.0
        ));
        assert!(!tracker.observe(
            &pointer(PointerKind::Mouse, PointerPhase::Move, 5.0, 0.0),
            1.0
        ));
        assert!(tracker.observe(
            &pointer(PointerKind::Mouse, PointerPhase::Move, 10.0, 0.0),
            1.0
        ));
        assert!(tracker.observe(
            &pointer(PointerKind::Pen, PointerPhase::Down, 0.0, 0.0),
            1.0
        ));
        assert_eq!(tracker.kind(), InputKind::Touch);
        assert!(
            !tracker.observe(
                &pointer(PointerKind::Pen, PointerPhase::Move, 90.0, 0.0),
                1.0
            ),
            "a pen that hovers does not change the prompts"
        );
        let pad = |buttons: Vec<f32>| InputEvent::Gamepad {
            index: 0,
            id: "Xbox".to_owned(),
            buttons,
            axes: vec![0.0; 4],
        };
        assert!(!tracker.observe(&pad(vec![0.0]), 1.0));
        assert!(tracker.observe(&pad(vec![1.0]), 1.0));
        assert_eq!(
            (tracker.kind(), tracker.gamepad_id()),
            (InputKind::Gamepad, "Xbox")
        );
        assert!(tracker.observe(&key(true, false), 1.0));
        assert!(
            !tracker.observe(&pad(vec![1.0]), 1.0),
            "a held button is no new use"
        );
        assert!(!tracker.observe(&key(true, true), 1.0));
    }
}
