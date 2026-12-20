//! Which input the prompts show (answer F1, 2026-12-13). The keyboard and the gamepad (the
//! Siri Remote too) are high inputs: the last used of them wins. The mouse and touch are
//! fallbacks: they show only while no high input is known. Apart from the prompts, the
//! tracker keeps whether the last pointer was a finger, for the touch controls of the
//! layout.

use std::collections::{HashMap, HashSet};

use super::gamepad::BUTTON_DOWN;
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

/// Whether a gamepad state shows a use: a button down or a stick past `threshold`. A
/// trigger at rest can give small values, which are no use.
#[must_use]
pub fn gamepad_active(buttons: &[f32], axes: &[f32], threshold: f32) -> bool {
    buttons.iter().any(|&value| value >= BUTTON_DOWN)
        || axes.iter().any(|axis| axis.abs() > threshold)
}

/// Whether `kind` is a high input, which mouse and touch inputs do not replace.
const fn is_high(kind: InputKind) -> bool {
    matches!(kind, InputKind::Keyboard | InputKind::Gamepad)
}

/// The state of the input choice.
#[derive(Clone, Debug)]
pub struct InputTracker {
    kind: InputKind,
    /// The input of the device with no gamepad (the start input): the prompts go back to it
    /// when the last gamepad goes away (answer G1).
    fallback: InputKind,
    /// The last pointer was a finger or a pen, and no key or gamepad came after it: the
    /// layout shows the touch controls.
    touch: bool,
    /// An input came: [`Self::start_with`] does nothing more.
    used: bool,
    /// The id of the gamepad that the player used last; empty before the first one.
    gamepad_id: String,
    /// The mouse move since the last use of another device, in CSS px.
    mouse_distance: f32,
    /// The last mouse position in device px.
    mouse_at: Option<(f32, f32)>,
    /// Whether each gamepad (by index) showed a use at its last poll.
    gamepad_was_active: HashMap<u32, bool>,
    /// The ids of the gamepads that were there before.
    known_gamepads: HashSet<String>,
    /// The last gamepad went away while its prompts showed, and no input came after it.
    gamepad_left: bool,
}

impl InputTracker {
    #[must_use]
    pub fn new(initial: InputKind) -> Self {
        Self {
            kind: initial,
            fallback: initial,
            touch: initial == InputKind::Touch,
            used: false,
            gamepad_id: String::new(),
            mouse_distance: 0.0,
            mouse_at: None,
            gamepad_was_active: HashMap::new(),
            known_gamepads: HashSet::new(),
            gamepad_left: false,
        }
    }

    #[must_use]
    pub const fn kind(&self) -> InputKind {
        self.kind
    }

    /// Whether the layout shows the touch controls: the last pointer was a finger or a pen.
    #[must_use]
    pub const fn touch(&self) -> bool {
        self.touch
    }

    /// Sets the input before the first event (from what the device has). Returns whether
    /// it changed something.
    /// The device starts with touch (a phone or a tablet): a key or a gamepad hides its
    /// touch controls, but its layout stays a touch layout when the desktop layout does not
    /// fit.
    #[must_use]
    pub fn touch_screen(&self) -> bool {
        self.fallback == InputKind::Touch
    }

    pub fn start_with(&mut self, initial: InputKind) -> bool {
        if self.used || (self.kind == initial && self.touch == (initial == InputKind::Touch)) {
            return false;
        }
        *self = Self::new(initial);
        true
    }

    /// Sets a touch screen with a keyboard before the first event (an iPad with a keyboard
    /// case): the keyboard prompts with no touch controls, but the device stays a touch
    /// screen (see [`Self::touch_screen`]). Returns whether it changed something.
    pub fn start_with_keyboard_on_touch_screen(&mut self) -> bool {
        if self.used || (self.kind == InputKind::Keyboard && self.fallback == InputKind::Touch) {
            return false;
        }
        *self = Self::new(InputKind::Touch);
        self.kind = InputKind::Keyboard;
        self.touch = false;
        true
    }

    #[must_use]
    pub fn gamepad_id(&self) -> &str {
        &self.gamepad_id
    }

    /// With no gamepad left, the gamepad prompts give way to the start input. Returns
    /// whether the kind changed.
    fn gamepad_gone(&mut self) -> bool {
        if self.kind != InputKind::Gamepad
            || self.fallback == InputKind::Gamepad
            || !self.gamepad_was_active.is_empty()
        {
            return false;
        }
        self.kind = self.fallback;
        self.gamepad_left = true;
        self.touch = self.fallback == InputKind::Touch;
        true
    }

    /// Tells of a use of `next`; `gamepad_id` names the gamepad for
    /// [`InputKind::Gamepad`]. Returns whether the kind or the gamepad changed.
    pub fn use_input(&mut self, next: InputKind, gamepad_id: Option<&str>) -> bool {
        self.used = true;
        self.gamepad_left = false;
        if next != InputKind::Mouse {
            self.mouse_distance = 0.0;
        }
        if !is_high(next) {
            let touch = next == InputKind::Touch;
            let touch_changed = touch != self.touch;
            self.touch = touch;
            if is_high(self.kind) || next == self.kind {
                return touch_changed;
            }
            self.kind = next;
            return true;
        }
        // A gamepad or a key hides the touch controls; the next touch shows them again.
        let touch_changed = std::mem::take(&mut self.touch);
        let pad_changed =
            next == InputKind::Gamepad && gamepad_id.is_some_and(|id| id != self.gamepad_id);
        if pad_changed && let Some(id) = gamepad_id {
            id.clone_into(&mut self.gamepad_id);
        }
        if next == self.kind && !pad_changed {
            return touch_changed;
        }
        self.kind = next;
        true
    }

    /// A mouse move of (`dx`, `dy`) device px, with `dpr` device px for each CSS px. The
    /// moves add up until [`MOUSE_MOVE_DISTANCE`]. Returns whether the kind changed.
    pub fn mouse_move(&mut self, dx: f32, dy: f32, dpr: f32) -> bool {
        if !self.touch && self.kind != InputKind::Touch {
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
                let before = self.gamepad_was_active.insert(*index, now);
                let used = match before {
                    // A new gamepad counts as a use: its prompts show until another input.
                    // One that comes back (a wireless gamepad that slept) does not take
                    // the prompts from the input that the player used after it.
                    None => {
                        let new = self.known_gamepads.insert(id.clone());
                        new || now || self.gamepad_left
                    }
                    Some(before) => now && !before,
                };
                used && self.use_input(InputKind::Gamepad, Some(id))
            }
            InputEvent::GamepadRemoved { index } => {
                self.gamepad_was_active.remove(index);
                self.gamepad_gone()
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
    fn the_last_high_input_wins_and_the_tracker_tells_only_of_changes() {
        let mut tracker = InputTracker::new(InputKind::Keyboard);
        assert!(!tracker.use_input(InputKind::Keyboard, None));
        assert!(tracker.use_input(InputKind::Gamepad, Some("pad 1")));
        assert!(!tracker.use_input(InputKind::Gamepad, Some("pad 1")));
        assert!(
            tracker.use_input(InputKind::Gamepad, Some("pad 2")),
            "another pad changes the symbols"
        );
        assert!(tracker.use_input(InputKind::Keyboard, None));
        assert_eq!(
            (tracker.kind(), tracker.gamepad_id()),
            (InputKind::Keyboard, "pad 2")
        );
    }

    #[test]
    fn mouse_and_touch_do_not_replace_a_high_input() {
        let mut tracker = InputTracker::new(InputKind::Keyboard);
        assert!(!tracker.use_input(InputKind::Mouse, None));
        assert!(
            tracker.use_input(InputKind::Touch, None),
            "the touch controls show"
        );
        assert_eq!(
            (tracker.kind(), tracker.touch()),
            (InputKind::Keyboard, true)
        );
        assert!(tracker.use_input(InputKind::Mouse, None));
        assert_eq!(
            (tracker.kind(), tracker.touch()),
            (InputKind::Keyboard, false)
        );
    }

    #[test]
    fn with_no_high_input_mouse_and_touch_show() {
        let mut tracker = InputTracker::new(InputKind::Touch);
        assert!(tracker.use_input(InputKind::Mouse, None));
        assert_eq!((tracker.kind(), tracker.touch()), (InputKind::Mouse, false));
        assert!(tracker.use_input(InputKind::Touch, None));
        assert!(tracker.use_input(InputKind::Keyboard, None));
        assert!(!tracker.touch(), "a key hides the touch controls");
        assert!(
            tracker.use_input(InputKind::Touch, None),
            "the touch controls show again"
        );
        assert!(
            !tracker.use_input(InputKind::Touch, None),
            "the touch controls show already"
        );
        assert!(
            tracker.use_input(InputKind::Mouse, None),
            "the touch controls hide"
        );
        assert!(tracker.use_input(InputKind::Touch, None));
        assert_eq!(
            (tracker.kind(), tracker.touch()),
            (InputKind::Keyboard, true)
        );
    }

    fn pad(index: u32, pressed: bool) -> InputEvent {
        InputEvent::Gamepad {
            index,
            id: format!("pad {index}"),
            buttons: vec![if pressed { 1.0 } else { 0.0 }],
            axes: Vec::new(),
        }
    }

    /// The user saw the touch controls with the gamepad prompts (2026-12-13).
    #[test]
    fn a_gamepad_or_a_key_hides_the_touch_controls_until_the_next_touch() {
        let mut tracker = InputTracker::new(InputKind::Touch);
        assert!(tracker.touch());
        assert!(tracker.observe(&pad(0, true), 1.0));
        assert_eq!(
            (tracker.kind(), tracker.touch()),
            (InputKind::Gamepad, false)
        );
        assert!(
            tracker.use_input(InputKind::Touch, None),
            "the touch controls show"
        );
        assert_eq!(
            (tracker.kind(), tracker.touch()),
            (InputKind::Gamepad, true)
        );
        tracker.observe(&pad(0, false), 1.0);
        assert!(
            tracker.observe(&pad(0, true), 1.0),
            "the next press hides them"
        );
        assert!(!tracker.touch());
    }

    /// Answer G1.
    #[test]
    fn with_no_gamepad_left_the_prompts_go_back_to_the_start_input() {
        for start in [InputKind::Keyboard, InputKind::Touch] {
            let mut tracker = InputTracker::new(start);
            assert!(tracker.observe(&pad(0, true), 1.0));
            tracker.observe(&pad(1, false), 1.0);
            assert!(!tracker.observe(&InputEvent::GamepadRemoved { index: 0 }, 1.0));
            assert_eq!(tracker.kind(), InputKind::Gamepad, "a gamepad is left");
            assert!(tracker.observe(&InputEvent::GamepadRemoved { index: 1 }, 1.0));
            assert_eq!(
                (tracker.kind(), tracker.touch()),
                (start, start == InputKind::Touch)
            );
        }
        let mut deck = InputTracker::new(InputKind::Gamepad);
        deck.observe(&pad(0, true), 1.0);
        assert!(!deck.observe(&InputEvent::GamepadRemoved { index: 0 }, 1.0));
        assert_eq!(
            deck.kind(),
            InputKind::Gamepad,
            "the start input is the gamepad"
        );
    }

    #[test]
    fn the_noise_of_a_trigger_does_not_take_the_prompts_from_the_keyboard() {
        let poll = |trigger| InputEvent::Gamepad {
            index: 0,
            id: "Steam Controller".to_owned(),
            buttons: vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, trigger],
            axes: vec![0.0; 4],
        };
        let mut tracker = InputTracker::new(InputKind::Keyboard);
        tracker.observe(&poll(0.0), 1.0);
        tracker.use_input(InputKind::Keyboard, None);
        for trigger in [0.02, 0.0, 0.1, 0.0] {
            assert!(!tracker.observe(&poll(trigger), 1.0), "{trigger}");
        }
        assert_eq!(tracker.kind(), InputKind::Keyboard);
        assert!(tracker.observe(&poll(0.9), 1.0), "a press of the trigger");
        assert_eq!(tracker.kind(), InputKind::Gamepad);
    }

    #[test]
    fn a_gamepad_that_comes_back_takes_the_prompts_only_when_no_input_came_after_it() {
        // The same gamepad, with a new index each time.
        let pad = |index, pressed| match pad(index, pressed) {
            InputEvent::Gamepad { buttons, axes, .. } => InputEvent::Gamepad {
                index,
                id: "pad".to_owned(),
                buttons,
                axes,
            },
            other => other,
        };
        let mut tracker = InputTracker::new(InputKind::Keyboard);
        tracker.observe(&pad(0, false), 1.0);
        tracker.observe(&InputEvent::GamepadRemoved { index: 0 }, 1.0);
        assert_eq!(tracker.kind(), InputKind::Keyboard);
        tracker.observe(&pad(1, false), 1.0);
        assert_eq!(tracker.kind(), InputKind::Gamepad, "it only lost its link");

        tracker.use_input(InputKind::Keyboard, None);
        tracker.observe(&InputEvent::GamepadRemoved { index: 1 }, 1.0);
        tracker.observe(&pad(2, false), 1.0);
        assert_eq!(tracker.kind(), InputKind::Keyboard, "a key came after it");
        tracker.observe(&pad(2, true), 1.0);
        assert_eq!(tracker.kind(), InputKind::Gamepad, "a press");
    }

    #[test]
    fn the_start_input_changes_only_before_the_first_input() {
        let mut tracker = InputTracker::new(InputKind::Keyboard);
        assert!(tracker.start_with(InputKind::Touch));
        assert_eq!((tracker.kind(), tracker.touch()), (InputKind::Touch, true));
        assert!(!tracker.start_with(InputKind::Touch));
        tracker.use_input(InputKind::Touch, None);
        assert!(!tracker.start_with(InputKind::Keyboard));
    }

    #[test]
    fn small_mouse_moves_add_up_before_the_mouse_wins() {
        let mut tracker = InputTracker::new(InputKind::Touch);
        assert!(!tracker.mouse_move(MOUSE_MOVE_DISTANCE / 2.0 - 1.0, 0.0, 1.0));
        assert_eq!(tracker.kind(), InputKind::Touch);
        assert!(tracker.mouse_move(0.0, MOUSE_MOVE_DISTANCE / 2.0 + 1.0, 1.0));
        assert_eq!(tracker.kind(), InputKind::Mouse);
        tracker.use_input(InputKind::Touch, None);
        assert!(
            !tracker.mouse_move(1.0, 0.0, 1.0),
            "the distance starts again after another device"
        );
    }

    #[test]
    fn the_mouse_move_distance_is_in_css_px() {
        let mut tracker = InputTracker::new(InputKind::Touch);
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
        assert!(
            !tracker.observe(
                &pointer(PointerKind::Mouse, PointerPhase::Move, 90.0, 0.0),
                1.0
            ),
            "the mouse does not replace the keyboard"
        );
        assert!(tracker.observe(
            &pointer(PointerKind::Pen, PointerPhase::Down, 0.0, 0.0),
            1.0
        ));
        assert_eq!(
            (tracker.kind(), tracker.touch()),
            (InputKind::Keyboard, true)
        );
        assert!(
            !tracker.observe(
                &pointer(PointerKind::Pen, PointerPhase::Move, 90.0, 0.0),
                1.0
            ),
            "a pen that hovers changes nothing"
        );
        let pad = |buttons: Vec<f32>| InputEvent::Gamepad {
            index: 0,
            id: "Xbox".to_owned(),
            buttons,
            axes: vec![0.0; 4],
        };
        assert!(
            tracker.observe(&pad(vec![0.0]), 1.0),
            "a new gamepad shows its prompts"
        );
        assert_eq!(
            (tracker.kind(), tracker.gamepad_id()),
            (InputKind::Gamepad, "Xbox")
        );
        assert!(tracker.observe(&key(true, false), 1.0));
        assert!(
            !tracker.observe(&pad(vec![0.0]), 1.0),
            "an idle pad is no use"
        );
        assert!(tracker.observe(&pad(vec![1.0]), 1.0));
        assert!(tracker.observe(&key(true, false), 1.0));
        assert!(
            !tracker.observe(&pad(vec![1.0]), 1.0),
            "a held button is no new use"
        );
        assert!(!tracker.observe(&key(true, true), 1.0));
    }
}
