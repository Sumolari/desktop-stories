//! The calls of the core (`da_frontend::Play`) for the input that reaches the game: keys,
//! gamepad polls, focus, and presses on the play area (plan section 6.3, steps 5 and 6).
//! The parts above the play area (capture, top screen, overlays, HUD) decide first; this
//! module gets what they did not take.
//!
//! Play-area pointers, after [`PressRoute`]:
//! - [`PressRoute::UseItem`] and [`PressRoute::Deselect`] take the press; its moves and
//!   its release go no further.
//! - [`PressRoute::Tap`] starts the walk to the tile at once (`walk_to`). When the press is
//!   no tap (longer than `TAP_MAX`, or a move out of `TAP_MAX_DISTANCE`), the core gets a
//!   primary press at the pointer and the rest of the events, as the mouse gives them. A
//!   cancelled touch ends the walk (`cancel_walk`).
//! - [`PressRoute::Core`]: the core gets the event (`Play::pointer`): the left button held
//!   walks toward the pointer, the right button attacks, a click continues a text.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use da_frontend::{Play, UiContext};
use da_input::{Change, ControlEvent, Device, KeyCode, PointerAction, PointerEvent, w3c_key};

use super::gamepad::{GamepadPoll, Gamepads};
use super::play_point::play_area_pixel;
use super::route::{Press, PressRoute, press_route};
use super::swallow::Swallow;
use super::tap::{TAP_MAX, TouchPoint, in_tap_distance, is_tap};
use super::{InputEvent, PointerButton, PointerButtons, PointerKind, PointerPhase};
use crate::IntRect;

/// The top left of the play area in the picture of `Play::pointer`.
const PLAY_AREA_ORIGIN: (i32, i32) = (
    da_engine::window::PLAY_AREA.left,
    da_engine::window::PLAY_AREA.top,
);

/// The functions of the core that input uses. [`Play`] has them; tests use a recorder.
pub trait GameCore {
    /// `Play::key` for the keyboard. Returns whether the key has an action.
    fn key(
        &mut self,
        code: Option<KeyCode>,
        character: Option<char>,
        change: Change,
        time: Duration,
    ) -> bool;
    fn control(&mut self, event: ControlEvent);
    fn release_device(&mut self, device: Device, time: Duration);
    fn set_window_active(&mut self, active: bool, time: Duration);
    fn use_selected_at(&mut self, x: i32, y: i32, time: Duration);
    fn deselect_item(&mut self);
    fn walk_to(&mut self, x: i32, y: i32, time: Duration);
    fn cancel_walk(&mut self);
    /// A mouse event at the pixel (`x`, `y`) of the play area (0 to 287).
    fn play_area_pointer(&mut self, action: PointerAction, x: i32, y: i32, time: Duration);
    /// Whether an item is selected.
    fn selected(&self) -> bool;
    fn ui_context(&self) -> UiContext;
    /// `Play::hero_faces_pushable`.
    fn faces_pushable(&self) -> bool;
    /// Holds (`down`) or lets go of the push button for the right mouse button.
    fn hold_push(&mut self, down: bool, time: Duration);
}

impl GameCore for Play {
    fn key(
        &mut self,
        code: Option<KeyCode>,
        character: Option<char>,
        change: Change,
        time: Duration,
    ) -> bool {
        Play::key(self, Device::KEYBOARD, code, character, change, time)
    }

    fn control(&mut self, event: ControlEvent) {
        Play::control(self, event);
    }

    fn release_device(&mut self, device: Device, time: Duration) {
        Play::release_device(self, device, time);
    }

    fn set_window_active(&mut self, active: bool, time: Duration) {
        Play::set_window_active(self, active, time);
    }

    fn use_selected_at(&mut self, x: i32, y: i32, time: Duration) {
        Play::use_selected_at(self, x, y, time);
    }

    fn deselect_item(&mut self) {
        Play::deselect_item(self);
    }

    fn walk_to(&mut self, x: i32, y: i32, time: Duration) {
        Play::walk_to(self, x, y, time);
    }

    fn cancel_walk(&mut self) {
        Play::cancel_walk(self);
    }

    fn play_area_pointer(&mut self, action: PointerAction, x: i32, y: i32, time: Duration) {
        Play::pointer(
            self,
            PointerEvent {
                device: Device::MOUSE,
                action,
                x: x + PLAY_AREA_ORIGIN.0,
                y: y + PLAY_AREA_ORIGIN.1,
                time,
            },
        );
    }

    fn selected(&self) -> bool {
        self.selected_item().is_some()
    }

    fn ui_context(&self) -> UiContext {
        Play::ui_context(self)
    }

    fn faces_pushable(&self) -> bool {
        self.hero_faces_pushable()
    }

    fn hold_push(&mut self, down: bool, time: Duration) {
        self.input(da_input::Transition {
            device: MOUSE_PUSH_DEVICE,
            action: da_frontend::UiAction::Push.play_action(),
            change: if down { Change::Down } else { Change::Up },
            time,
        });
    }
}

/// The device of the push button that the right mouse button holds (answer E1).
const MOUSE_PUSH_DEVICE: Device = Device::program(4);

/// The geometry of the play area on the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayAreaGeometry {
    /// The clear view (without the fog ring), in device px.
    pub view: IntRect,
    /// Device px for each CSS px.
    pub dpr: f32,
}

/// One pointer event with its time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerSample {
    pub id: u64,
    pub kind: PointerKind,
    pub phase: PointerPhase,
    pub x: f32,
    pub y: f32,
    pub button: PointerButton,
    pub buttons: PointerButtons,
    pub time: Duration,
}

impl PointerSample {
    /// The pointer event in `event`, if it is one.
    #[must_use]
    pub fn of(event: &InputEvent, time: Duration) -> Option<Self> {
        match *event {
            InputEvent::Pointer {
                id,
                kind,
                phase,
                x,
                y,
                button,
                buttons,
            } => Some(Self {
                id,
                kind,
                phase,
                x,
                y,
                button,
                buttons,
                time,
            }),
            _ => None,
        }
    }

    fn point(self) -> TouchPoint {
        TouchPoint {
            x: self.x,
            y: self.y,
            time: self.time,
        }
    }
}

/// A finger press that can still be a tap.
#[derive(Clone, Copy, Debug)]
struct PendingTap {
    down: TouchPoint,
    /// The last play-area pixel of the pointer.
    pixel: (i32, i32),
}

/// The state of the pointers on the play area.
#[derive(Clone, Debug, Default)]
pub struct PlayAreaPointers {
    /// Pointers whose press the selected item or a part of the UI took.
    taken: HashSet<u64>,
    /// Presses that can still be taps, by pointer id.
    taps: HashMap<u64, PendingTap>,
    /// Right-button presses that hold the push button (answer E1), by pointer id.
    pushes: HashSet<u64>,
    /// The gamepads with a button down or a stick out of its dead zone.
    gamepads_in_use: HashSet<u32>,
    /// A gamepad controls the hero: no pointer press came after its last use.
    gamepad_leads: bool,
}

impl PlayAreaPointers {
    /// A part of the UI took the press of the pointer `id`: its moves and its release go
    /// no further.
    pub fn take(&mut self, id: u64) {
        self.taken.insert(id);
    }

    /// Reads the use of a gamepad. While a gamepad controls the hero, the pointer turns or
    /// stops the hero only with a button down: a gamepad with a touchpad (the Steam
    /// Controller) also moves the mouse.
    fn gamepad(&mut self, poll: &GamepadPoll) {
        if poll.at_rest {
            self.gamepads_in_use.remove(&poll.index);
        } else {
            self.gamepads_in_use.insert(poll.index);
        }
        self.gamepad_leads |= !poll.at_rest || poll.downs().next().is_some();
    }

    /// Gives the core a pointer event on the play area that no part of the UI took.
    pub fn pointer(
        &mut self,
        core: &mut impl GameCore,
        sample: PointerSample,
        area: PlayAreaGeometry,
    ) {
        match sample.phase {
            PointerPhase::Down => self.press(core, sample, area),
            PointerPhase::Move => self.moved(core, sample, area),
            PointerPhase::Up => self.release(core, sample, area, false),
            PointerPhase::Cancel => self.release(core, sample, area, true),
            PointerPhase::Leave => {
                if sample.kind.hovers() && !self.taps.contains_key(&sample.id) {
                    let (x, y) = play_area_pixel(sample.x, sample.y, area.view);
                    core.play_area_pointer(PointerAction::Leave, x, y, sample.time);
                }
            }
        }
    }

    /// Presses that are no taps after [`TAP_MAX`] become the hold walk of the core. Call
    /// it each frame with the time of the frame.
    pub fn tick(&mut self, core: &mut impl GameCore, now: Duration) {
        let mut late: Vec<u64> = self
            .taps
            .iter()
            .filter(|(_, tap)| now.saturating_sub(tap.down.time) >= TAP_MAX)
            .map(|(&id, _)| id)
            .collect();
        late.sort_unstable();
        for id in late {
            self.start_hold(core, id, now);
        }
    }

    /// Forgets all pointers, for example when the window loses the focus.
    pub fn forget(&mut self) {
        self.taken.clear();
        self.taps.clear();
        self.pushes.clear();
    }

    fn start_hold(&mut self, core: &mut impl GameCore, id: u64, time: Duration) {
        if let Some(tap) = self.taps.remove(&id) {
            let (x, y) = tap.pixel;
            core.play_area_pointer(PointerAction::PrimaryDown, x, y, time);
        }
    }

    fn press(&mut self, core: &mut impl GameCore, sample: PointerSample, area: PlayAreaGeometry) {
        self.gamepad_leads = false;
        let action = match sample.button {
            PointerButton::Primary => PointerAction::PrimaryDown,
            PointerButton::Secondary => PointerAction::SecondaryDown,
            PointerButton::Middle | PointerButton::Other(_) => return,
        };
        let (x, y) = play_area_pixel(sample.x, sample.y, area.view);
        let context = core.ui_context();
        let route = press_route(Press {
            button: sample.button,
            kind: sample.kind,
            selected: core.selected(),
            text: context == UiContext::Text,
            context,
        });
        match route {
            PressRoute::UseItem => {
                self.taken.insert(sample.id);
                core.use_selected_at(x, y, sample.time);
            }
            PressRoute::Deselect => {
                self.taken.insert(sample.id);
                core.deselect_item();
            }
            PressRoute::Tap => {
                let tap = PendingTap {
                    down: sample.point(),
                    pixel: (x, y),
                };
                self.taps.insert(sample.id, tap);
                core.walk_to(x, y, sample.time);
            }
            PressRoute::Core
                if sample.button == PointerButton::Secondary
                    && context == UiContext::Game
                    && core.faces_pushable() =>
            {
                // Answer E1: next to a pushable object the right button holds the push
                // button until its release, with no attack.
                self.pushes.insert(sample.id);
                core.hold_push(true, sample.time);
            }
            PressRoute::Core => core.play_area_pointer(action, x, y, sample.time),
        }
    }

    fn moved(&mut self, core: &mut impl GameCore, sample: PointerSample, area: PlayAreaGeometry) {
        if self.taken.contains(&sample.id) {
            return;
        }
        // A finger gives moves only while it touches; a mouse and a pen also hover.
        let gamepad_leads = self.gamepad_leads || !self.gamepads_in_use.is_empty();
        if sample.buttons.none() && (!sample.kind.hovers() || gamepad_leads) {
            return;
        }
        let (x, y) = play_area_pixel(sample.x, sample.y, area.view);
        if let Some(tap) = self.taps.get_mut(&sample.id) {
            tap.pixel = (x, y);
            // A move to the core is new input, which ends the walk of the tap.
            if in_tap_distance(tap.down, sample.point(), area.dpr) {
                return;
            }
            self.start_hold(core, sample.id, sample.time);
        }
        core.play_area_pointer(PointerAction::Move, x, y, sample.time);
    }

    fn release(
        &mut self,
        core: &mut impl GameCore,
        sample: PointerSample,
        area: PlayAreaGeometry,
        cancel: bool,
    ) {
        if self.taken.remove(&sample.id) {
            return;
        }
        if self.pushes.remove(&sample.id) {
            core.hold_push(false, sample.time);
            return;
        }
        if let Some(tap) = self.taps.get(&sample.id).copied() {
            if cancel {
                self.taps.remove(&sample.id);
                core.cancel_walk();
                return;
            }
            if is_tap(tap.down, sample.point(), area.dpr) {
                // A tap: the walk to the tile goes on.
                self.taps.remove(&sample.id);
                return;
            }
            self.start_hold(core, sample.id, sample.time);
        }
        let action = if sample.button == PointerButton::Secondary {
            PointerAction::SecondaryUp
        } else {
            PointerAction::PrimaryUp
        };
        let (x, y) = play_area_pixel(sample.x, sample.y, area.view);
        core.play_area_pointer(action, x, y, sample.time);
    }
}

/// The input state between the UI and the core: gamepad polls, rule R2, and the play-area
/// pointers.
#[derive(Clone, Debug, Default)]
pub struct CoreInput {
    pub gamepads: Gamepads,
    pub swallow: Swallow,
    pub play_area: PlayAreaPointers,
}

impl CoreInput {
    /// Gives the core a key that no part of the UI took. A repeat is a down again, as
    /// `Play::key` wants it. Returns whether the key has an action (so the host does not
    /// also use it); a key that [`Swallow`] holds counts as used.
    pub fn key(
        &mut self,
        core: &mut impl GameCore,
        w3c_code: &str,
        key: &str,
        down: bool,
        time: Duration,
    ) -> bool {
        if self.swallow.eats_key(w3c_code, down) {
            return true;
        }
        let (key_code, character) = w3c_key(w3c_code, key);
        let change = if down { Change::Down } else { Change::Up };
        core.key(key_code, character, change, time)
    }

    /// Reads a gamepad poll. Give the result to the parts of the UI, then to
    /// [`CoreInput::gamepad_to_core`].
    pub fn poll_gamepad(
        &mut self,
        index: u32,
        buttons: &[f32],
        axes: &[f32],
        time: Duration,
    ) -> GamepadPoll {
        let poll = self.gamepads.poll(index, buttons, axes, time);
        self.play_area.gamepad(&poll);
        poll
    }

    /// Gives the core the transitions of `poll`, unless [`Swallow`] holds the gamepad.
    pub fn gamepad_to_core(&mut self, core: &mut impl GameCore, poll: &GamepadPoll) {
        if self.swallow.eats_pad(poll) {
            return;
        }
        for &event in &poll.events {
            core.control(event);
        }
    }

    /// A gamepad went away: the core ends all that it holds.
    pub fn gamepad_removed(&mut self, core: &mut impl GameCore, index: u32, time: Duration) {
        self.gamepads.remove(index);
        self.play_area.gamepads_in_use.remove(&index);
        self.swallow.release_pad(index);
        core.release_device(Device::gamepad(index), time);
    }

    /// The window got (`active`) or lost the focus. On a loss the core ends all keys (their
    /// up events do not come) and pauses, as the original does with an inactive window.
    pub fn focus(&mut self, core: &mut impl GameCore, active: bool, time: Duration) {
        if !active {
            core.release_device(Device::KEYBOARD, time);
            self.swallow.release_keys();
            self.play_area.forget();
        }
        core.set_window_active(active, time);
    }

    /// Gives the core the events of `event` that need no part of the UI: keys, gamepad
    /// polls, the loss of a gamepad, and focus. Pointers need the hit test of the UI
    /// first ([`PlayAreaPointers::pointer`]); wheel and accessibility events are for the
    /// UI only.
    pub fn to_core(&mut self, core: &mut impl GameCore, event: &InputEvent, time: Duration) {
        match event {
            InputEvent::Key {
                code, key, down, ..
            } => {
                self.key(core, code, key, *down, time);
            }
            InputEvent::Gamepad {
                index,
                buttons,
                axes,
                ..
            } => {
                let poll = self.poll_gamepad(*index, buttons, axes, time);
                self.gamepad_to_core(core, &poll);
            }
            InputEvent::GamepadRemoved { index } => self.gamepad_removed(core, *index, time),
            InputEvent::Focus { active } => self.focus(core, *active, time),
            InputEvent::Pointer { .. } | InputEvent::Wheel { .. } | InputEvent::A11yAction(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_input::{Control, GamepadButton};

    #[derive(Debug, Clone, PartialEq)]
    enum Call {
        Key(Option<KeyCode>, Change),
        Control(Control, Change),
        Release(Device),
        Active(bool),
        UseAt(i32, i32),
        Deselect,
        WalkTo(i32, i32),
        CancelWalk,
        Pointer(PointerAction, i32, i32),
        Push(bool),
    }

    struct Recorder {
        calls: Vec<Call>,
        selected: bool,
        context: UiContext,
        faces_pushable: bool,
    }

    impl Recorder {
        fn new() -> Self {
            Self {
                calls: Vec::new(),
                selected: false,
                context: UiContext::Game,
                faces_pushable: false,
            }
        }

        fn take(&mut self) -> Vec<Call> {
            std::mem::take(&mut self.calls)
        }
    }

    impl GameCore for Recorder {
        fn key(
            &mut self,
            code: Option<KeyCode>,
            _: Option<char>,
            change: Change,
            _: Duration,
        ) -> bool {
            self.calls.push(Call::Key(code, change));
            true
        }
        fn control(&mut self, event: ControlEvent) {
            self.calls.push(Call::Control(event.control, event.change));
        }
        fn release_device(&mut self, device: Device, _: Duration) {
            self.calls.push(Call::Release(device));
        }
        fn set_window_active(&mut self, active: bool, _: Duration) {
            self.calls.push(Call::Active(active));
        }
        fn use_selected_at(&mut self, x: i32, y: i32, _: Duration) {
            self.calls.push(Call::UseAt(x, y));
        }
        fn deselect_item(&mut self) {
            self.calls.push(Call::Deselect);
        }
        fn walk_to(&mut self, x: i32, y: i32, _: Duration) {
            self.calls.push(Call::WalkTo(x, y));
        }
        fn cancel_walk(&mut self) {
            self.calls.push(Call::CancelWalk);
        }
        fn play_area_pointer(&mut self, action: PointerAction, x: i32, y: i32, _: Duration) {
            self.calls.push(Call::Pointer(action, x, y));
        }
        fn faces_pushable(&self) -> bool {
            self.faces_pushable
        }
        fn hold_push(&mut self, down: bool, _: Duration) {
            self.calls.push(Call::Push(down));
        }
        fn selected(&self) -> bool {
            self.selected
        }
        fn ui_context(&self) -> UiContext {
            self.context
        }
    }

    /// A clear view of 288 device px at (0, 0): a device px is a play-area pixel.
    const AREA: PlayAreaGeometry = PlayAreaGeometry {
        view: IntRect {
            x: 0,
            y: 0,
            width: 288,
            height: 288,
        },
        dpr: 1.0,
    };

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    fn sample(
        kind: PointerKind,
        phase: PointerPhase,
        x: f32,
        y: f32,
        time: Duration,
    ) -> PointerSample {
        let held = matches!(phase, PointerPhase::Down | PointerPhase::Move);
        PointerSample {
            id: 7,
            kind,
            phase,
            x,
            y,
            button: PointerButton::Primary,
            buttons: PointerButtons {
                primary: held,
                ..PointerButtons::default()
            },
            time,
        }
    }

    #[test]
    fn a_finger_tap_walks_to_the_tile_and_nothing_more() {
        let mut core = Recorder::new();
        let mut pointers = PlayAreaPointers::default();
        let touch = PointerKind::Touch;
        pointers.pointer(
            &mut core,
            sample(touch, PointerPhase::Down, 100.0, 50.0, ms(0)),
            AREA,
        );
        pointers.pointer(
            &mut core,
            sample(touch, PointerPhase::Move, 104.0, 53.0, ms(50)),
            AREA,
        );
        pointers.tick(&mut core, ms(100));
        pointers.pointer(
            &mut core,
            sample(touch, PointerPhase::Up, 104.0, 53.0, ms(120)),
            AREA,
        );
        assert_eq!(core.take(), [Call::WalkTo(100, 50)]);
        pointers.tick(&mut core, ms(1000));
        assert_eq!(core.take(), []);
    }

    #[test]
    fn a_long_touch_becomes_the_hold_walk_of_the_core() {
        let mut core = Recorder::new();
        let mut pointers = PlayAreaPointers::default();
        let pen = PointerKind::Pen;
        pointers.pointer(
            &mut core,
            sample(pen, PointerPhase::Down, 10.0, 20.0, ms(0)),
            AREA,
        );
        pointers.tick(&mut core, ms(249));
        assert_eq!(core.take(), [Call::WalkTo(10, 20)]);
        pointers.tick(&mut core, ms(250));
        assert_eq!(
            core.take(),
            [Call::Pointer(PointerAction::PrimaryDown, 10, 20)]
        );
        pointers.pointer(
            &mut core,
            sample(pen, PointerPhase::Up, 30.0, 20.0, ms(400)),
            AREA,
        );
        assert_eq!(
            core.take(),
            [Call::Pointer(PointerAction::PrimaryUp, 30, 20)]
        );
    }

    #[test]
    fn a_drag_becomes_the_hold_walk_at_once() {
        let mut core = Recorder::new();
        let mut pointers = PlayAreaPointers::default();
        let touch = PointerKind::Touch;
        pointers.pointer(
            &mut core,
            sample(touch, PointerPhase::Down, 10.0, 10.0, ms(0)),
            AREA,
        );
        pointers.pointer(
            &mut core,
            sample(touch, PointerPhase::Move, 30.0, 10.0, ms(40)),
            AREA,
        );
        assert_eq!(
            core.take(),
            [
                Call::WalkTo(10, 10),
                Call::Pointer(PointerAction::PrimaryDown, 30, 10),
                Call::Pointer(PointerAction::Move, 30, 10),
            ]
        );
    }

    #[test]
    fn a_cancelled_touch_ends_the_walk() {
        let mut core = Recorder::new();
        let mut pointers = PlayAreaPointers::default();
        let touch = PointerKind::Touch;
        pointers.pointer(
            &mut core,
            sample(touch, PointerPhase::Down, 10.0, 10.0, ms(0)),
            AREA,
        );
        pointers.pointer(
            &mut core,
            sample(touch, PointerPhase::Cancel, 10.0, 10.0, ms(40)),
            AREA,
        );
        assert_eq!(core.take(), [Call::WalkTo(10, 10), Call::CancelWalk]);
    }

    #[test]
    fn a_mouse_press_goes_to_the_core_and_a_selected_item_takes_the_press() {
        let mut core = Recorder::new();
        let mut pointers = PlayAreaPointers::default();
        let mouse = PointerKind::Mouse;
        pointers.pointer(
            &mut core,
            sample(mouse, PointerPhase::Down, 5.0, 6.0, ms(0)),
            AREA,
        );
        pointers.pointer(
            &mut core,
            sample(mouse, PointerPhase::Up, 5.0, 6.0, ms(10)),
            AREA,
        );
        assert_eq!(
            core.take(),
            [
                Call::Pointer(PointerAction::PrimaryDown, 5, 6),
                Call::Pointer(PointerAction::PrimaryUp, 5, 6),
            ]
        );
        core.selected = true;
        pointers.pointer(
            &mut core,
            sample(mouse, PointerPhase::Down, 5.0, 6.0, ms(20)),
            AREA,
        );
        pointers.pointer(
            &mut core,
            sample(mouse, PointerPhase::Move, 9.0, 6.0, ms(30)),
            AREA,
        );
        pointers.pointer(
            &mut core,
            sample(mouse, PointerPhase::Up, 9.0, 6.0, ms(40)),
            AREA,
        );
        let right = PointerSample {
            button: PointerButton::Secondary,
            ..sample(mouse, PointerPhase::Down, 1.0, 1.0, ms(50))
        };
        pointers.pointer(&mut core, right, AREA);
        assert_eq!(core.take(), [Call::UseAt(5, 6), Call::Deselect]);
    }

    #[test]
    fn next_to_a_pushable_object_the_right_button_holds_the_push_button() {
        let mut core = Recorder::new();
        let mut pointers = PlayAreaPointers::default();
        let right = |phase, time| PointerSample {
            button: PointerButton::Secondary,
            ..sample(PointerKind::Mouse, phase, 5.0, 6.0, time)
        };
        pointers.pointer(&mut core, right(PointerPhase::Down, ms(0)), AREA);
        pointers.pointer(&mut core, right(PointerPhase::Up, ms(10)), AREA);
        assert_eq!(
            core.take(),
            [
                Call::Pointer(PointerAction::SecondaryDown, 5, 6),
                Call::Pointer(PointerAction::SecondaryUp, 5, 6),
            ],
            "else it attacks"
        );
        core.faces_pushable = true;
        pointers.pointer(&mut core, right(PointerPhase::Down, ms(20)), AREA);
        core.faces_pushable = false;
        pointers.pointer(&mut core, right(PointerPhase::Up, ms(30)), AREA);
        assert_eq!(
            core.take(),
            [Call::Push(true), Call::Push(false)],
            "the hold ends at the release, also when the hero turns away (a pull)"
        );
    }

    #[test]
    fn hover_moves_reach_the_core_for_a_mouse_and_a_pen_not_for_a_finger() {
        let mut core = Recorder::new();
        let mut pointers = PlayAreaPointers::default();
        let hover = |kind| PointerSample {
            buttons: PointerButtons::default(),
            ..sample(kind, PointerPhase::Move, 3.0, 4.0, ms(0))
        };
        pointers.pointer(&mut core, hover(PointerKind::Mouse), AREA);
        pointers.pointer(&mut core, hover(PointerKind::Pen), AREA);
        pointers.pointer(&mut core, hover(PointerKind::Touch), AREA);
        let leave = sample(PointerKind::Pen, PointerPhase::Leave, 3.0, 4.0, ms(0));
        pointers.pointer(&mut core, leave, AREA);
        let moved = Call::Pointer(PointerAction::Move, 3, 4);
        assert_eq!(
            core.take(),
            [
                moved.clone(),
                moved,
                Call::Pointer(PointerAction::Leave, 3, 4)
            ]
        );
    }

    /// A gamepad with a touchpad (the Steam Controller) also moves the mouse: the user saw
    /// the hero stop and turn while the stick was held (2026-12-20).
    #[test]
    fn mouse_moves_do_not_turn_the_hero_while_a_gamepad_controls_it() {
        let mut core = Recorder::new();
        let mut input = CoreInput::default();
        let mouse = |phase| sample(PointerKind::Mouse, phase, 3.0, 4.0, ms(0));
        let hover = PointerSample {
            buttons: PointerButtons::default(),
            ..mouse(PointerPhase::Move)
        };
        let at = |action| Call::Pointer(action, 3, 4);
        input.poll_gamepad(0, &[], &[0.0; 4], ms(0));
        input.play_area.pointer(&mut core, hover, AREA);
        assert_eq!(core.take(), [at(PointerAction::Move)], "a gamepad at rest");

        input.poll_gamepad(0, &[], &[1.0, 0.0, 0.0, 0.0], ms(10));
        input.play_area.pointer(&mut core, hover, AREA);
        assert_eq!(core.take(), [], "the stick is held");
        input.poll_gamepad(0, &[], &[0.0; 4], ms(20));
        input.play_area.pointer(&mut core, hover, AREA);
        assert_eq!(core.take(), [], "the stick is back");

        for phase in [PointerPhase::Down, PointerPhase::Move, PointerPhase::Up] {
            input.play_area.pointer(&mut core, mouse(phase), AREA);
        }
        input.play_area.pointer(&mut core, hover, AREA);
        assert_eq!(
            core.take(),
            [
                at(PointerAction::PrimaryDown),
                at(PointerAction::Move),
                at(PointerAction::PrimaryUp),
                at(PointerAction::Move)
            ],
            "a press gives the control to the mouse"
        );
    }

    #[test]
    fn a_gamepad_that_goes_away_with_its_stick_held_lets_the_mouse_press_lead() {
        let mut core = Recorder::new();
        let mut input = CoreInput::default();
        input.poll_gamepad(0, &[], &[1.0, 0.0, 0.0, 0.0], ms(0));
        input.gamepad_removed(&mut core, 0, ms(10));
        core.take();
        let press = sample(PointerKind::Mouse, PointerPhase::Down, 3.0, 4.0, ms(20));
        let hover = PointerSample {
            phase: PointerPhase::Move,
            buttons: PointerButtons::default(),
            ..press
        };
        input.play_area.pointer(&mut core, press, AREA);
        input.play_area.pointer(&mut core, hover, AREA);
        assert_eq!(core.take().len(), 2, "the press and the move");
    }

    #[test]
    fn a_capture_eats_its_key_press_its_repeat_and_its_up() {
        let mut core = Recorder::new();
        let mut input = CoreInput::default();
        input.swallow.swallow_key("KeyM");
        assert!(input.key(&mut core, "KeyM", "m", true, ms(0)), "a repeat");
        assert!(input.key(&mut core, "KeyM", "m", false, ms(10)), "the up");
        assert_eq!(core.take(), []);
        input.key(&mut core, "KeyM", "m", true, ms(20));
        assert_eq!(core.take(), [Call::Key(Some(KeyCode::KeyM), Change::Down)]);
    }

    #[test]
    fn a_capture_eats_its_gamepad_press_until_all_buttons_are_up() {
        let mut core = Recorder::new();
        let mut input = CoreInput::default();
        let pad = |buttons: Vec<f32>| InputEvent::Gamepad {
            index: 0,
            id: "Xbox".to_owned(),
            buttons,
            axes: vec![0.0; 4],
        };
        // The Controls tab takes the press of the first poll.
        let poll = input.poll_gamepad(0, &[0.0, 1.0], &[0.0; 4], ms(0));
        assert_eq!(
            poll.downs().collect::<Vec<_>>(),
            [Control::Gamepad(GamepadButton::East)]
        );
        input.swallow.swallow_pad(0);
        input.gamepad_to_core(&mut core, &poll);
        input.to_core(&mut core, &pad(vec![0.0, 1.0]), ms(10));
        input.to_core(&mut core, &pad(vec![0.0, 0.0]), ms(20));
        assert_eq!(core.take(), [], "not on the down, the hold or the up");
        input.to_core(&mut core, &pad(vec![1.0, 0.0]), ms(30));
        assert_eq!(
            core.take(),
            [Call::Control(
                Control::Gamepad(GamepadButton::South),
                Change::Down
            )]
        );
    }

    #[test]
    fn focus_loss_releases_the_keyboard_and_pauses() {
        let mut core = Recorder::new();
        let mut input = CoreInput::default();
        input.swallow.swallow_key("KeyM");
        input.to_core(&mut core, &InputEvent::Focus { active: false }, ms(0));
        input.to_core(&mut core, &InputEvent::Focus { active: true }, ms(5));
        input.to_core(&mut core, &InputEvent::GamepadRemoved { index: 2 }, ms(9));
        assert_eq!(
            core.take(),
            [
                Call::Release(Device::KEYBOARD),
                Call::Active(false),
                Call::Active(true),
                Call::Release(Device::gamepad(2)),
            ]
        );
        assert!(!input.swallow.holds_key("KeyM"));
    }
}
