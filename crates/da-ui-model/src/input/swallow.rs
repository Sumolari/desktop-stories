//! Rule R2 of the plan (section 11): a capture eats its press. When the Controls tab of
//! Options takes a key or a gamepad control for a binding, or a screen uses a control,
//! that press must not also run an action in the game: not on the down, not on a repeat,
//! not on the up. [`Swallow`] holds the control until its release.
//!
//! A key is held until its own up. A gamepad is held as a whole until all its buttons are
//! up and its sticks are at rest: a pad gives one state for each poll, and a part of that
//! state must not reach the core while the captured button is still down.

use std::collections::HashSet;

use super::gamepad::GamepadPoll;

/// The keys and gamepads whose events the game must not get now.
#[derive(Clone, Debug, Default)]
pub struct Swallow {
    /// W3C `KeyboardEvent.code` names.
    keys: HashSet<String>,
    /// Gamepad indexes.
    pads: HashSet<u32>,
}

impl Swallow {
    /// The game does not get the key `code` until it goes up; also not its up.
    pub fn swallow_key(&mut self, code: &str) {
        self.keys.insert(code.to_owned());
    }

    /// The game does not get the gamepad `index` until it is at rest; also not the poll
    /// that brings it to rest.
    pub fn swallow_pad(&mut self, index: u32) {
        self.pads.insert(index);
    }

    /// Whether the game must not get a key event of `code`. An up ends the hold.
    pub fn eats_key(&mut self, code: &str, down: bool) -> bool {
        if down {
            self.keys.contains(code)
        } else {
            self.keys.remove(code)
        }
    }

    /// Whether the game must not get `poll`. A poll at rest ends the hold.
    pub fn eats_pad(&mut self, poll: &GamepadPoll) -> bool {
        if !self.pads.contains(&poll.index) {
            return false;
        }
        if poll.at_rest {
            self.pads.remove(&poll.index);
        }
        true
    }

    /// Whether the key `code` is held now.
    #[must_use]
    pub fn holds_key(&self, code: &str) -> bool {
        self.keys.contains(code)
    }

    /// Whether the gamepad `index` is held now.
    #[must_use]
    pub fn holds_pad(&self, index: u32) -> bool {
        self.pads.contains(&index)
    }

    /// Ends the hold of all keys, for example when the window loses the focus: the up
    /// events of the held keys do not come then.
    pub fn release_keys(&mut self) {
        self.keys.clear();
    }

    /// Ends the hold of a gamepad that went away.
    pub fn release_pad(&mut self, index: u32) {
        self.pads.remove(&index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::gamepad::Gamepads;
    use std::time::Duration;

    #[test]
    fn a_captured_key_eats_its_repeats_and_its_up() {
        let mut swallow = Swallow::default();
        swallow.swallow_key("KeyM");
        assert!(swallow.eats_key("KeyM", true), "a repeat");
        assert!(!swallow.eats_key("KeyW", true), "another key");
        assert!(swallow.eats_key("KeyM", false), "the up");
        assert!(!swallow.holds_key("KeyM"));
        assert!(!swallow.eats_key("KeyM", true), "the next press is new");
    }

    #[test]
    fn a_captured_gamepad_is_eaten_until_all_buttons_are_up() {
        let mut pads = Gamepads::default();
        let mut swallow = Swallow::default();
        let time = Duration::ZERO;
        let capture = pads.poll(0, &[0.0, 1.0], &[], time);
        swallow.swallow_pad(0);
        assert!(swallow.eats_pad(&capture), "the capture press");
        let second = pads.poll(0, &[1.0, 1.0], &[], time);
        assert!(
            swallow.eats_pad(&second),
            "another button while the first is down"
        );
        let one_up = pads.poll(0, &[1.0, 0.0], &[], time);
        assert!(swallow.eats_pad(&one_up));
        let rest = pads.poll(0, &[0.0, 0.0], &[], time);
        assert!(swallow.eats_pad(&rest), "the poll at rest has the ups");
        assert!(!swallow.holds_pad(0));
        let next = pads.poll(0, &[1.0, 0.0], &[], time);
        assert!(!swallow.eats_pad(&next), "the next press goes to the game");
    }

    #[test]
    fn a_held_stick_keeps_the_hold() {
        let mut pads = Gamepads::default();
        let mut swallow = Swallow::default();
        let time = Duration::ZERO;
        swallow.swallow_pad(0);
        assert!(swallow.eats_pad(&pads.poll(0, &[], &[0.0, -0.9], time)));
        assert!(swallow.eats_pad(&pads.poll(0, &[], &[0.0, -0.4], time)));
        assert!(swallow.holds_pad(0));
        assert!(swallow.eats_pad(&pads.poll(0, &[], &[0.0, -0.1], time)));
        assert!(!swallow.holds_pad(0));
    }
}
