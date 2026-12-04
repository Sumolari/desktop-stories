//! The held controls of all devices, and the actions that they give.

use std::time::Duration;

use crate::{Bindings, Control, Device, KeyCode};

/// A control or an action goes down (starts) or up (ends).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Change {
    Down,
    Up,
}

/// A control of a device went down or up at `time` of the front-end clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ControlEvent {
    pub device: Device,
    pub control: Control,
    pub change: Change,
    pub time: Duration,
}

/// An action started or ended at `time` of the front-end clock. A program gives these
/// to the [`Mixer`] directly; the mixer gives them for all devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Transition<A> {
    pub device: Device,
    pub action: A,
    pub change: Change,
    pub time: Duration,
}

/// The place of a keyboard key, or its character for a key that the platform does not
/// know the place of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyId {
    Code(KeyCode),
    Char(char),
}

/// Keeps what each device holds and gives each start and end of an action. An action
/// is active while a control of any device, or a program, holds it; so a second
/// control with the same action does not end it, and a device that goes away
/// ([`Self::release_device`]) ends only what it held.
#[derive(Debug, Clone)]
pub struct Mixer<A> {
    bindings: Bindings<A>,
    controls: Vec<(Device, Control)>,
    /// The control that each held keyboard key gave when it went down, so that it ends
    /// the same control when it goes up, also when its character changed (for example
    /// `+` with Shift and `=` without it).
    keys: Vec<(Device, KeyId, Control)>,
    programs: Vec<(Device, A)>,
}

impl<A: Copy + PartialEq> Mixer<A> {
    #[must_use]
    pub fn new(bindings: Bindings<A>) -> Self {
        Self {
            bindings,
            controls: Vec::new(),
            keys: Vec::new(),
            programs: Vec::new(),
        }
    }

    #[must_use]
    pub fn bindings(&self) -> &Bindings<A> {
        &self.bindings
    }

    /// Changes the bindings; the actions that start or end with this are given.
    pub fn set_bindings(
        &mut self,
        bindings: Bindings<A>,
        device: Device,
        time: Duration,
    ) -> Vec<Transition<A>> {
        let before = self.active();
        self.bindings = bindings;
        self.changes(&before, device, time)
    }

    /// The active actions, each one time, in the order that they started.
    #[must_use]
    pub fn active(&self) -> Vec<A> {
        let mut actions = Vec::new();
        let held = self
            .controls
            .iter()
            .flat_map(|&(_, control)| self.bindings.actions(control))
            .chain(self.programs.iter().map(|&(_, action)| action));
        for action in held {
            if !actions.contains(&action) {
                actions.push(action);
            }
        }
        actions
    }

    #[must_use]
    pub fn is_active(&self, action: A) -> bool {
        self.active().contains(&action)
    }

    /// A control went down or up. A control that is already in that state gives nothing.
    pub fn control(&mut self, event: ControlEvent) -> Vec<Transition<A>> {
        let before = self.active();
        let held = (event.device, event.control);
        match event.change {
            Change::Down if !self.controls.contains(&held) => self.controls.push(held),
            Change::Down => {}
            Change::Up => self.controls.retain(|&other| other != held),
        }
        self.changes(&before, event.device, event.time)
    }

    /// A keyboard key went down or up: `code` is its place, if the platform knows it,
    /// and `character` the character that it types now. The key gives the control of
    /// its place if that has an action, else the control of its character. Returns
    /// `None` when the key has no action, so that the front end can give the key to
    /// something else.
    pub fn key(
        &mut self,
        device: Device,
        code: Option<KeyCode>,
        character: Option<char>,
        change: Change,
        time: Duration,
    ) -> Option<Vec<Transition<A>>> {
        let id = code
            .map(KeyId::Code)
            .or_else(|| character.map(|character| KeyId::Char(character.to_ascii_lowercase())))?;
        let known = self
            .keys
            .iter()
            .position(|&(other, other_id, _)| other == device && other_id == id);
        let control = match (change, known) {
            (_, Some(index)) => {
                let control = self.keys[index].2;
                if change == Change::Up {
                    self.keys.remove(index);
                }
                control
            }
            (Change::Down, None) => {
                let by_place = code
                    .map(Control::Key)
                    .filter(|&control| self.bindings.is_bound(control));
                let by_character = character
                    .map(|character| Control::Char(character.to_ascii_lowercase()))
                    .filter(|&control| self.bindings.is_bound(control));
                let control = by_place.or(by_character)?;
                self.keys.push((device, id, control));
                control
            }
            (Change::Up, None) => return None,
        };
        Some(self.control(ControlEvent {
            device,
            control,
            change,
            time,
        }))
    }

    /// A program starts or ends an action, without a control.
    pub fn action(&mut self, transition: Transition<A>) -> Vec<Transition<A>> {
        let before = self.active();
        let held = (transition.device, transition.action);
        match transition.change {
            Change::Down if !self.programs.contains(&held) => self.programs.push(held),
            Change::Down => {}
            Change::Up => self.programs.retain(|&other| other != held),
        }
        self.changes(&before, transition.device, transition.time)
    }

    /// Ends all that `device` holds: for example when a gamepad goes away, or a window
    /// loses the keyboard focus.
    pub fn release_device(&mut self, device: Device, time: Duration) -> Vec<Transition<A>> {
        self.release_controls(device, |_| true, time)
    }

    /// Ends the controls of `device` for which `released` is true. For a front end that
    /// can read the device state, so that a lost event does not leave a control down.
    pub fn release_controls(
        &mut self,
        device: Device,
        released: impl Fn(Control) -> bool,
        time: Duration,
    ) -> Vec<Transition<A>> {
        let before = self.active();
        let gone = |&(other, control): &(Device, Control)| other == device && released(control);
        self.controls.retain(|held| !gone(held));
        self.keys
            .retain(|&(other, _, control)| !gone(&(other, control)));
        if device.kind == crate::DeviceKind::Program {
            self.programs.retain(|&(other, _)| other != device);
        }
        self.changes(&before, device, time)
    }

    /// The actions that ended and started since `before`, in this order.
    fn changes(&self, before: &[A], device: Device, time: Duration) -> Vec<Transition<A>> {
        let after = self.active();
        let transition = |action, change| Transition {
            device,
            action,
            change,
            time,
        };
        let ended = before
            .iter()
            .filter(|action| !after.contains(action))
            .map(|&action| transition(action, Change::Up));
        let started = after
            .iter()
            .filter(|action| !before.contains(action))
            .map(|&action| transition(action, Change::Down));
        ended.chain(started).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GamepadButton, KeyCode};

    const TIME: Duration = Duration::ZERO;
    const PAD: Device = Device::gamepad(0);
    const AGENT: Device = Device::program(7);

    fn mixer() -> Mixer<&'static str> {
        let mut bindings = Bindings::new();
        bindings
            .bind(Control::Key(KeyCode::Space), "attack")
            .bind(Control::Key(KeyCode::Space), "close")
            .bind(Control::Key(KeyCode::Insert), "attack")
            .bind(Control::Gamepad(GamepadButton::South), "attack")
            .bind(Control::Char('+'), "faster");
        Mixer::new(bindings)
    }

    fn changes(transitions: &[Transition<&'static str>]) -> Vec<(&'static str, Change)> {
        transitions
            .iter()
            .map(|transition| (transition.action, transition.change))
            .collect()
    }

    fn press(
        mixer: &mut Mixer<&'static str>,
        device: Device,
        control: Control,
        change: Change,
    ) -> Vec<(&'static str, Change)> {
        changes(&mixer.control(ControlEvent {
            device,
            control,
            change,
            time: TIME,
        }))
    }

    #[test]
    fn an_action_ends_when_the_last_control_ends() {
        let mut mixer = mixer();
        let space = Control::Key(KeyCode::Space);
        let south = Control::Gamepad(GamepadButton::South);
        assert_eq!(
            press(&mut mixer, Device::KEYBOARD, space, Change::Down),
            [("attack", Change::Down), ("close", Change::Down)]
        );
        assert_eq!(press(&mut mixer, PAD, south, Change::Down), []);
        assert_eq!(
            press(&mut mixer, Device::KEYBOARD, space, Change::Up),
            [("close", Change::Up)]
        );
        assert_eq!(
            press(&mut mixer, PAD, south, Change::Up),
            [("attack", Change::Up)]
        );
        assert_eq!(press(&mut mixer, PAD, south, Change::Up), []);
    }

    #[test]
    fn a_key_uses_its_place_then_its_character_and_ends_what_it_started() {
        let mut mixer = mixer();
        let down = mixer.key(
            Device::KEYBOARD,
            Some(KeyCode::Equal),
            Some('+'),
            Change::Down,
            TIME,
        );
        assert_eq!(changes(&down.unwrap()), [("faster", Change::Down)]);
        let up = mixer.key(
            Device::KEYBOARD,
            Some(KeyCode::Equal),
            Some('='),
            Change::Up,
            TIME,
        );
        assert_eq!(changes(&up.unwrap()), [("faster", Change::Up)]);
        assert_eq!(
            mixer.key(
                Device::KEYBOARD,
                Some(KeyCode::KeyQ),
                Some('q'),
                Change::Down,
                TIME
            ),
            None
        );
        assert_eq!(
            mixer.key(
                Device::KEYBOARD,
                Some(KeyCode::KeyQ),
                Some('q'),
                Change::Up,
                TIME
            ),
            None
        );
        let insert = mixer.key(
            Device::KEYBOARD,
            Some(KeyCode::Insert),
            None,
            Change::Down,
            TIME,
        );
        assert_eq!(changes(&insert.unwrap()), [("attack", Change::Down)]);
    }

    #[test]
    fn a_device_that_goes_away_ends_only_its_own_actions() {
        let mut mixer = mixer();
        press(
            &mut mixer,
            PAD,
            Control::Gamepad(GamepadButton::South),
            Change::Down,
        );
        mixer.action(Transition {
            device: AGENT,
            action: "attack",
            change: Change::Down,
            time: TIME,
        });
        mixer.key(
            Device::KEYBOARD,
            Some(KeyCode::Space),
            Some(' '),
            Change::Down,
            TIME,
        );
        assert_eq!(
            changes(&mixer.release_device(Device::KEYBOARD, TIME)),
            [("close", Change::Up)]
        );
        assert_eq!(changes(&mixer.release_device(PAD, TIME)), []);
        assert_eq!(
            changes(&mixer.release_device(AGENT, TIME)),
            [("attack", Change::Up)]
        );
        assert_eq!(mixer.active(), Vec::<&str>::new());
    }

    #[test]
    fn a_state_reader_ends_lost_keys() {
        let mut mixer = mixer();
        mixer.key(
            Device::KEYBOARD,
            Some(KeyCode::Insert),
            None,
            Change::Down,
            TIME,
        );
        let still_down = |control| control == Control::Key(KeyCode::Space);
        let ended = mixer.release_controls(Device::KEYBOARD, |control| !still_down(control), TIME);
        assert_eq!(changes(&ended), [("attack", Change::Up)]);
        assert_eq!(
            mixer.key(
                Device::KEYBOARD,
                Some(KeyCode::Insert),
                None,
                Change::Up,
                TIME
            ),
            None
        );
    }
}
