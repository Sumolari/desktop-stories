//! The logic of the Options screen: the tabs, the steps of the speed slider, the
//! difficulty range, the change of one chord of a binding, the capture of a key or a
//! gamepad control, the conflicts, and the keys while Options is on top.
//!
//! Port of `web/ui/screens/options/logic.js` and of the state parts of
//! `web/ui/screens/options/options.js` (commit `43f7f98`). The capture follows rule R2 of
//! `docs/ui-rework/rust-ui-plan.md`: a capture eats its press (down, repeats and up).

use std::ops::RangeInclusive;
use std::time::Duration;

use da_engine::{MAX_DIFFICULTY, MAX_TICK_LENGTH, MIN_DIFFICULTY, MIN_TICK_LENGTH};
use da_frontend::{BindingTable, Chord, Conflict, KeyModifiers, Play, UiAction};
use da_input::{Control, ControlKind, Direction8, KeyCode, STANDARD_BUTTONS, Stick};

use crate::screens::ScreenKey;

/// The tabs of Options. Debug shows only in debug mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum OptionsTab {
    #[default]
    Sound,
    Game,
    Controls,
    Debug,
}

impl OptionsTab {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Sound => da_i18n::text("options-tab-sound"),
            Self::Game => da_i18n::text("options-tab-game"),
            Self::Controls => da_i18n::text("options-tab-controls"),
            // Debug texts stay in English.
            Self::Debug => "Debug",
        }
    }
}

/// The tabs that show, in order.
#[must_use]
pub const fn tabs(debug: bool) -> &'static [OptionsTab] {
    if debug {
        &[
            OptionsTab::Sound,
            OptionsTab::Game,
            OptionsTab::Controls,
            OptionsTab::Debug,
        ]
    } else {
        &[OptionsTab::Sound, OptionsTab::Game, OptionsTab::Controls]
    }
}

/// The marked steps of the speed slider (answer 17). The game speed of the core is the
/// interval of the game timer, [`MIN_TICK_LENGTH`] to [`MAX_TICK_LENGTH`], default 140 ms;
/// the + and − keys change it by 10 ms. From the default, the keys reach 11 intervals:
/// 185, 180, 170 … 100 and 96 ms. The slider has one marked step for each, shown as 0 to
/// 100.
pub const SPEED_STEPS: usize = 11;
/// The interval of step 0 before the clamp to [`MAX_TICK_LENGTH`]: 140 ms + 5 × 10 ms.
const SPEED_BASE_MS: i64 = 190;
const SPEED_STEP_MS: i64 = 10;

/// The range of the difficulty slider, as the core takes it.
pub const DIFFICULTY: RangeInclusive<u16> = MIN_DIFFICULTY..=MAX_DIFFICULTY;

/// The timer interval of the speed step `step` (0 slowest to 10 fastest). Steps out of
/// the range count as the nearest step.
#[must_use]
pub fn speed_tick(step: i64) -> Duration {
    let last = i64::try_from(SPEED_STEPS - 1).unwrap_or(i64::MAX);
    let millis = SPEED_BASE_MS - SPEED_STEP_MS * step.clamp(0, last);
    let millis = u64::try_from(millis).unwrap_or_default();
    Duration::from_millis(millis).clamp(MIN_TICK_LENGTH, MAX_TICK_LENGTH)
}

/// The speed step (0 to 10) nearest to the timer interval `tick`. The first step wins a
/// tie.
#[must_use]
pub fn speed_step(tick: Duration) -> usize {
    let distance = |step: usize| {
        let step_tick = speed_tick(i64::try_from(step).unwrap_or_default());
        step_tick.abs_diff(tick)
    };
    (0..SPEED_STEPS)
        .reduce(|best, step| {
            if distance(step) < distance(best) {
                step
            } else {
                best
            }
        })
        .unwrap_or_default()
}

/// The number that the speed slider shows for a step: 0 to 100.
#[must_use]
pub fn speed_shown(step: usize) -> usize {
    step * 100 / (SPEED_STEPS - 1)
}

/// The speed step of the game now.
#[must_use]
pub fn current_speed_step(play: &Play) -> usize {
    speed_step(play.tick_length())
}

/// The chords of an action after the player gives it `chord` for the device family
/// `kind`. The new chord replaces the first chord of that family (the chord that the
/// prompts show); the other chords stay, in their order, and no chord is there twice.
#[must_use]
pub fn replace_chord(chords: &[Chord], kind: ControlKind, chord: Chord) -> Vec<Chord> {
    let mut list = chords.to_vec();
    match list.iter().position(|other| other.control.kind() == kind) {
        Some(index) => list[index] = chord,
        None => list.push(chord),
    }
    let first = list.iter().position(|&other| other == chord);
    list.into_iter()
        .enumerate()
        .filter(|&(index, other)| other != chord || Some(index) == first)
        .map(|(_, other)| other)
        .collect()
}

const fn is_shift(code: KeyCode) -> bool {
    matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight)
}

const fn is_ctrl(code: KeyCode) -> bool {
    matches!(code, KeyCode::ControlLeft | KeyCode::ControlRight)
}

/// The chord of a key with the state of Ctrl and Shift. A Shift or Ctrl key is the control
/// of the chord, not its modifier (Push is Shift).
#[must_use]
pub fn key_chord(code: KeyCode, modifiers: KeyModifiers) -> Chord {
    Chord {
        modifiers: KeyModifiers {
            ctrl: modifiers.ctrl && !is_ctrl(code),
            shift: modifiers.shift && !is_shift(code),
        },
        control: Control::Key(code),
    }
}

/// What one key event gives to the capture of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCaptureResult {
    /// Wait for more keys.
    Wait,
    /// Esc: stop the capture.
    Cancel,
    Chord(Chord),
    /// The game does not know the key.
    Unknown,
}

/// One step of the capture of a key. `held` is the Shift or Ctrl key that is down with no
/// other key after it. Gives the new `held` and the result. A Shift or Ctrl key alone is a
/// chord when it goes up with no other key; with another key it is the modifier of that
/// key.
#[must_use]
pub fn capture_key(held: Option<KeyCode>, key: &ScreenKey) -> (Option<KeyCode>, KeyCaptureResult) {
    if key.down {
        return match key.code {
            Some(KeyCode::Escape) => (None, KeyCaptureResult::Cancel),
            Some(code) if is_shift(code) || is_ctrl(code) => (Some(code), KeyCaptureResult::Wait),
            Some(code) => (
                None,
                KeyCaptureResult::Chord(key_chord(code, key.modifiers)),
            ),
            None => (None, KeyCaptureResult::Unknown),
        };
    }
    match key.code {
        Some(code) if held == Some(code) => (
            None,
            KeyCaptureResult::Chord(Chord::new(Control::Key(code))),
        ),
        _ => (held, KeyCaptureResult::Wait),
    }
}

/// A stick counts as pushed past this part of its range.
pub const STICK_PUSH: f32 = 0.5;

/// One poll of a gamepad with the W3C standard mapping: the buttons in the order of
/// [`STANDARD_BUTTONS`] and the axes in the order of [`da_input::STANDARD_AXES`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PadState {
    pub buttons: Vec<bool>,
    pub axes: Vec<f32>,
}

/// A gamepad control that a capture can take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadControl {
    /// The index of a button in the standard mapping.
    Button(usize),
    /// A stick pushed up, down, left or right.
    Stick(Stick, Direction8),
}

impl PadControl {
    /// The chord of the control. `None` for a button index out of the standard mapping.
    #[must_use]
    pub fn chord(self) -> Option<Chord> {
        let control = match self {
            Self::Button(index) => Control::Gamepad(*STANDARD_BUTTONS.get(index)?),
            Self::Stick(stick, direction) => Control::Stick(stick, direction),
        };
        Some(Chord::new(control))
    }

    /// The control is down in `state`.
    fn is_down(self, state: &PadState) -> bool {
        match self {
            Self::Button(index) => state.buttons.get(index).copied().unwrap_or(false),
            Self::Stick(stick, direction) => stick_direction(state, stick) == Some(direction),
        }
    }
}

const STICKS: [(Stick, usize, usize); 2] = [(Stick::Left, 0, 1), (Stick::Right, 2, 3)];

fn stick_direction(state: &PadState, stick: Stick) -> Option<Direction8> {
    let (_, x_axis, y_axis) = STICKS.into_iter().find(|&(side, ..)| side == stick)?;
    let axis = |index: usize| state.axes.get(index).copied().unwrap_or(0.0);
    let (x, y) = (axis(x_axis), axis(y_axis));
    if x.abs().max(y.abs()) < STICK_PUSH {
        None
    } else if x.abs() > y.abs() {
        Some(if x < 0.0 {
            Direction8::Left
        } else {
            Direction8::Right
        })
    } else {
        Some(if y < 0.0 {
            Direction8::Up
        } else {
            Direction8::Down
        })
    }
}

/// The gamepad control that went from rest to a press between two polls of one gamepad: a
/// button first, then a stick push.
#[must_use]
pub fn new_gamepad_control(before: &PadState, now: &PadState) -> Option<PadControl> {
    let was_down = |index: usize| before.buttons.get(index).copied().unwrap_or(false);
    if let Some(index) =
        (0..now.buttons.len()).find(|&index| now.buttons[index] && !was_down(index))
    {
        return Some(PadControl::Button(index));
    }
    STICKS.into_iter().find_map(|(stick, ..)| {
        let direction = stick_direction(now, stick)?;
        stick_direction(before, stick)
            .is_none()
            .then_some(PadControl::Stick(stick, direction))
    })
}

/// The actions that share a chord with each action, from [`BindingTable::conflicts`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConflictMap {
    others: Vec<(UiAction, Vec<UiAction>)>,
    chords: Vec<Chord>,
}

impl ConflictMap {
    #[must_use]
    pub fn new(conflicts: &[Conflict]) -> Self {
        let mut map = Self::default();
        for conflict in conflicts {
            map.add(conflict.first, conflict.second);
            map.add(conflict.second, conflict.first);
            if !map.chords.contains(&conflict.chord) {
                map.chords.push(conflict.chord);
            }
        }
        map
    }

    fn add(&mut self, action: UiAction, other: UiAction) {
        let place = self
            .others
            .iter()
            .position(|(each, _)| *each == action)
            .unwrap_or_else(|| {
                self.others.push((action, Vec::new()));
                self.others.len() - 1
            });
        let list = &mut self.others[place].1;
        if !list.contains(&other) {
            list.push(other);
        }
    }

    /// The actions that share a chord with `action`, in the order of the conflicts.
    #[must_use]
    pub fn others(&self, action: UiAction) -> &[UiAction] {
        self.others
            .iter()
            .find(|(each, _)| *each == action)
            .map_or(&[], |(_, others)| others.as_slice())
    }

    /// The chord is in a conflict.
    #[must_use]
    pub fn has_chord(&self, chord: Chord) -> bool {
        self.chords.contains(&chord)
    }
}

/// The text of an action for the player: its description with a capital first letter.
#[must_use]
pub fn action_label(description: &str) -> String {
    let mut letters = description.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// The calls of the Controls tab to the binding table of the core.
pub trait BindingCore {
    fn binding_table(&self) -> &BindingTable;
    fn set_ui_binding(&mut self, action: UiAction, chords: &[Chord]);
    fn reset_ui_binding(&mut self, action: UiAction);
    fn reset_ui_bindings(&mut self);
}

impl BindingCore for Play {
    fn binding_table(&self) -> &BindingTable {
        Self::binding_table(self)
    }

    fn set_ui_binding(&mut self, action: UiAction, chords: &[Chord]) {
        Self::set_ui_binding(self, action, chords);
    }

    fn reset_ui_binding(&mut self, action: UiAction) {
        Self::reset_ui_binding(self, action);
    }

    fn reset_ui_bindings(&mut self) {
        Self::reset_ui_bindings(self);
    }
}

/// The message id of the Controls tab after a key that the game does not know.
const UNKNOWN_KEY_MESSAGE: &str = "options-unknown-key";

#[derive(Debug, Clone, PartialEq)]
struct Target {
    action: UiAction,
    kind: ControlKind,
    held: Option<KeyCode>,
    /// The last poll of each gamepad, by its index: a control held at the start does not
    /// count.
    pads: Vec<(u32, PadState)>,
}

/// The capture of a key or a gamepad control for one action (Controls tab). Rule R2: the
/// press that the capture takes sets the binding only; the capture keeps its key or its
/// gamepad control from the game until its release.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BindingCapture {
    target: Option<Target>,
    message: Option<&'static str>,
    /// Keys whose down the capture took.
    eaten_keys: Vec<KeyCode>,
    /// Gamepad controls that the capture took, by gamepad index, until their release.
    eaten_pad: Vec<(u32, PadControl)>,
}

impl BindingCapture {
    /// Waits for a control of the family `kind` for `action`. `pads` is the last poll of
    /// each connected gamepad.
    pub fn start(
        &mut self,
        action: UiAction,
        kind: ControlKind,
        pads: impl IntoIterator<Item = (u32, PadState)>,
    ) {
        self.message = None;
        self.target = Some(Target {
            action,
            kind,
            held: None,
            pads: pads.into_iter().collect(),
        });
    }

    /// Stops the wait. The keys and controls already taken stay out of the game until
    /// their release.
    pub fn stop(&mut self) {
        self.target = None;
    }

    /// The action and the family that the capture waits for.
    #[must_use]
    pub fn waiting(&self) -> Option<(UiAction, ControlKind)> {
        self.target
            .as_ref()
            .map(|target| (target.action, target.kind))
    }

    #[must_use]
    pub fn is_capturing(&self) -> bool {
        self.target.is_some()
    }

    /// The message for the player after the last capture, if any.
    #[must_use]
    pub fn message(&self) -> Option<&'static str> {
        self.message.map(da_i18n::text)
    }

    pub fn clear_message(&mut self) {
        self.message = None;
    }

    fn give<C: BindingCore + ?Sized>(&mut self, core: &mut C, chord: Chord) {
        let Some(target) = self.target.take() else {
            return;
        };
        let chords = replace_chord(
            core.binding_table().chords(target.action),
            target.kind,
            chord,
        );
        core.set_ui_binding(target.action, &chords);
        self.message = None;
    }

    /// Gives a key event to the capture. True when the capture eats it: the game and the
    /// screens must not get it.
    pub fn key<C: BindingCore + ?Sized>(&mut self, core: &mut C, key: &ScreenKey) -> bool {
        let eaten = key.code.is_some_and(|code| self.eaten_keys.contains(&code));
        if !key.down
            && let Some(code) = key.code
        {
            self.eaten_keys.retain(|&other| other != code);
        }
        let Some(target) = &mut self.target else {
            return eaten;
        };
        if target.kind != ControlKind::Keyboard {
            if key.is_down(KeyCode::Escape) {
                self.eat(key.code);
                self.stop();
                return true;
            }
            return eaten;
        }
        if key.down && key.repeat {
            return true;
        }
        if key.down && !eaten {
            self.eat(key.code);
        }
        let Some(target) = &mut self.target else {
            return true;
        };
        let (held, result) = capture_key(target.held, key);
        target.held = held;
        match result {
            KeyCaptureResult::Wait => {}
            KeyCaptureResult::Cancel => self.stop(),
            KeyCaptureResult::Chord(chord) => self.give(core, chord),
            KeyCaptureResult::Unknown => self.message = Some(UNKNOWN_KEY_MESSAGE),
        }
        true
    }

    fn eat(&mut self, code: Option<KeyCode>) {
        if let Some(code) = code
            && !self.eaten_keys.contains(&code)
        {
            self.eaten_keys.push(code);
        }
    }

    /// Gives one poll of the gamepad `index` to the capture. Gives the controls of this
    /// gamepad that the game must not get in this poll: the control that the capture took,
    /// until its release.
    pub fn gamepad<C: BindingCore + ?Sized>(
        &mut self,
        core: &mut C,
        index: u32,
        state: &PadState,
    ) -> Vec<PadControl> {
        self.eaten_pad
            .retain(|&(pad, control)| pad != index || control.is_down(state));
        if let Some(target) = &mut self.target
            && target.kind == ControlKind::Gamepad
        {
            let last = target.pads.iter_mut().find(|(pad, _)| *pad == index);
            let before = if let Some((_, last)) = last {
                std::mem::replace(last, state.clone())
            } else {
                target.pads.push((index, state.clone()));
                PadState::default()
            };
            if let Some(control) = new_gamepad_control(&before, state)
                && let Some(chord) = control.chord()
            {
                self.eaten_pad.push((index, control));
                self.give(core, chord);
            }
        }
        self.eaten_pad
            .iter()
            .filter(|&&(pad, _)| pad == index)
            .map(|&(_, control)| control)
            .collect()
    }
}

/// What a key does while Options is on top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionsKey {
    /// Options used the key (it takes all keys, so that the game gets none).
    Used,
    /// Close Options.
    Close,
    /// Tab and Shift+Tab: the focus goes around inside Options.
    FocusNext,
    FocusPrevious,
}

/// The state of the Options screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OptionsScreen {
    pub tab: OptionsTab,
    pub capture: BindingCapture,
}

impl OptionsScreen {
    /// The tab to show: Sound when the tab is not there (Debug out of debug mode).
    #[must_use]
    pub fn shown_tab(&self, debug: bool) -> OptionsTab {
        if tabs(debug).contains(&self.tab) {
            self.tab
        } else {
            OptionsTab::Sound
        }
    }

    pub fn set_tab(&mut self, tab: OptionsTab) {
        self.capture.stop();
        self.tab = tab;
    }

    /// Options went away: the capture stops and the message goes.
    pub fn hidden(&mut self) {
        self.capture.stop();
        self.capture.clear_message();
    }

    /// Starts the capture for one cell of the Controls tab, or stops it when the cell
    /// waits already.
    pub fn press_cell(
        &mut self,
        action: UiAction,
        kind: ControlKind,
        pads: impl IntoIterator<Item = (u32, PadState)>,
    ) {
        if self.capture.waiting() == Some((action, kind)) {
            self.capture.stop();
        } else {
            self.capture.start(action, kind, pads);
        }
    }

    pub fn reset_binding<C: BindingCore + ?Sized>(&mut self, core: &mut C, action: UiAction) {
        self.capture.stop();
        core.reset_ui_binding(action);
    }

    pub fn reset_all_bindings<C: BindingCore + ?Sized>(&mut self, core: &mut C) {
        self.capture.stop();
        core.reset_ui_bindings();
    }

    /// A key while Options is on top. Esc stops a capture, else it closes Options; a chord
    /// of the action [`UiAction::Options`] closes it too.
    pub fn key<C: BindingCore + ?Sized>(&mut self, core: &mut C, key: &ScreenKey) -> OptionsKey {
        if self.capture.key(core, key) || !key.down {
            return OptionsKey::Used;
        }
        let Some(key_code) = key.code else {
            return OptionsKey::Used;
        };
        let options_key = !key.repeat
            && core
                .binding_table()
                .chords(UiAction::Options)
                .contains(&key_chord(key_code, key.modifiers));
        if key_code == KeyCode::Escape || options_key {
            OptionsKey::Close
        } else if key_code == KeyCode::Tab {
            if key.modifiers.shift {
                OptionsKey::FocusPrevious
            } else {
                OptionsKey::FocusNext
            }
        } else {
            OptionsKey::Used
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use da_frontend::{BindingTable, Chord, Conflict, KeyModifiers, UiAction};
    use da_input::{Control, ControlKind, Direction8, GamepadButton, KeyCode, Stick};

    use super::{
        BindingCapture, BindingCore, ConflictMap, KeyCaptureResult, OptionsKey, OptionsScreen,
        OptionsTab, PadControl, PadState, SPEED_STEPS, action_label, capture_key, key_chord,
        new_gamepad_control, replace_chord, speed_shown, speed_step, speed_tick, tabs,
    };
    use crate::screens::ScreenKey;

    #[derive(Default)]
    struct FakeCore {
        table: BindingTable,
    }

    impl BindingCore for FakeCore {
        fn binding_table(&self) -> &BindingTable {
            &self.table
        }

        fn set_ui_binding(&mut self, action: UiAction, chords: &[Chord]) {
            self.table.set(action, chords);
        }

        fn reset_ui_binding(&mut self, action: UiAction) {
            self.table.reset(action);
        }

        fn reset_ui_bindings(&mut self) {
            self.table.reset_all();
        }
    }

    fn key(code: KeyCode) -> Chord {
        Chord::new(Control::Key(code))
    }

    fn pad(button: GamepadButton) -> Chord {
        Chord::new(Control::Gamepad(button))
    }

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn the_speed_slider_has_11_marked_steps_the_10_ms_steps_of_the_keys_from_140_ms() {
        let ticks: Vec<Duration> = (0..11).map(speed_tick).collect();
        let expected = [185, 180, 170, 160, 150, 140, 130, 120, 110, 100, 96].map(ms);
        assert_eq!(ticks, expected);
        let steps: Vec<usize> = ticks.iter().map(|&tick| speed_step(tick)).collect();
        assert_eq!(steps, (0..SPEED_STEPS).collect::<Vec<_>>());
        assert_eq!([0, 5, 10].map(speed_shown), [0, 50, 100]);
        assert_eq!(
            speed_step(ms(139)),
            5,
            "the dialog of the original can give other values"
        );
        assert_eq!(speed_step(ms(95)), 10, "the profile allows 95 ms");
        assert_eq!(speed_tick(-3), ms(185));
        assert_eq!(speed_tick(42), ms(96));
    }

    #[test]
    fn a_new_chord_replaces_the_first_chord_of_its_device_and_keeps_the_others() {
        let up = key(KeyCode::ArrowUp);
        let w = key(KeyCode::KeyW);
        let stick = Chord::new(Control::Stick(Stick::Left, Direction8::Up));
        let chords = [up, w, stick];
        let i = key(KeyCode::KeyI);
        let d_pad = pad(GamepadButton::DPadUp);
        let north = pad(GamepadButton::North);
        assert_eq!(
            replace_chord(&chords, ControlKind::Keyboard, i),
            [i, w, stick]
        );
        assert_eq!(
            replace_chord(&chords, ControlKind::Gamepad, d_pad),
            [up, w, d_pad]
        );
        assert_eq!(
            replace_chord(&chords[..2], ControlKind::Gamepad, north),
            [up, w, north]
        );
        assert_eq!(
            replace_chord(&chords, ControlKind::Keyboard, w),
            [w, stick],
            "no chord twice"
        );
    }

    #[test]
    fn the_capture_of_a_key_gives_its_chord_esc_stops_and_shift_alone_counts_at_its_release() {
        let down = |code, ctrl, shift| ScreenKey {
            modifiers: KeyModifiers { ctrl, shift },
            ..ScreenKey::down(code)
        };
        assert_eq!(
            capture_key(None, &ScreenKey::down(KeyCode::KeyM)),
            (None, KeyCaptureResult::Chord(key(KeyCode::KeyM)))
        );
        assert_eq!(
            capture_key(None, &ScreenKey::down(KeyCode::Escape)),
            (None, KeyCaptureResult::Cancel)
        );

        let step = capture_key(None, &down(KeyCode::ShiftLeft, false, true));
        assert_eq!(step, (Some(KeyCode::ShiftLeft), KeyCaptureResult::Wait));
        let step = capture_key(step.0, &down(KeyCode::KeyW, false, true));
        assert_eq!(
            step.1,
            KeyCaptureResult::Chord(key_chord(KeyCode::KeyW, KeyModifiers::SHIFT))
        );
        assert!(
            key_chord(KeyCode::KeyW, KeyModifiers::SHIFT)
                .modifiers
                .shift
        );

        let step = capture_key(None, &down(KeyCode::ControlLeft, true, false));
        let step = capture_key(step.0, &ScreenKey::up(KeyCode::ControlLeft));
        assert_eq!(step.1, KeyCaptureResult::Chord(key(KeyCode::ControlLeft)));

        assert_eq!(
            capture_key(None, &ScreenKey::up(KeyCode::KeyQ)),
            (None, KeyCaptureResult::Wait),
            "a key up alone does nothing"
        );
        let unknown = ScreenKey {
            code: None,
            ..ScreenKey::down(KeyCode::KeyQ)
        };
        assert_eq!(capture_key(None, &unknown).1, KeyCaptureResult::Unknown);
    }

    #[test]
    fn a_shift_or_ctrl_key_is_the_control_of_its_chord_not_its_modifier() {
        let both = KeyModifiers {
            ctrl: true,
            shift: true,
        };
        let chord = key_chord(KeyCode::ShiftLeft, both);
        assert!(!chord.modifiers.shift);
        assert!(chord.modifiers.ctrl);
    }

    #[test]
    fn the_capture_of_a_gamepad_control_takes_only_a_new_press_or_a_new_stick_push() {
        let rest = PadState {
            buttons: vec![false; 3],
            axes: vec![0.0; 4],
        };
        let with_buttons = |buttons: [bool; 3]| PadState {
            buttons: buttons.to_vec(),
            ..rest.clone()
        };
        let with_axes = |axes: [f32; 4]| PadState {
            axes: axes.to_vec(),
            ..rest.clone()
        };
        assert_eq!(
            new_gamepad_control(&rest, &with_buttons([false, true, false])),
            Some(PadControl::Button(1))
        );
        let held = with_buttons([true, false, false]);
        assert_eq!(
            new_gamepad_control(&held, &held),
            None,
            "a button held at the start does not count"
        );
        let pushed = new_gamepad_control(&rest, &with_axes([0.1, -0.9, 0.0, 0.0]));
        assert_eq!(pushed, Some(PadControl::Stick(Stick::Left, Direction8::Up)));
        assert_eq!(
            pushed.and_then(PadControl::chord),
            Some(Chord::new(Control::Stick(Stick::Left, Direction8::Up)))
        );
        assert_eq!(
            new_gamepad_control(&rest, &with_axes([0.0, 0.0, 0.8, 0.2])),
            Some(PadControl::Stick(Stick::Right, Direction8::Right))
        );
        assert_eq!(
            new_gamepad_control(&rest, &with_axes([0.3, 0.3, 0.0, 0.0])),
            None
        );
        assert_eq!(
            PadControl::Button(0).chord(),
            Some(pad(GamepadButton::South))
        );
        assert_eq!(PadControl::Button(99).chord(), None);
    }

    #[test]
    fn conflicts_mark_both_actions_and_labels_start_with_a_capital() {
        let m = key(KeyCode::KeyM);
        let conflict = |first, second| Conflict {
            chord: m,
            first,
            second,
        };
        let map = ConflictMap::new(&[
            conflict(UiAction::Map, UiAction::Journal),
            conflict(UiAction::Map, UiAction::Pause),
        ]);
        assert_eq!(
            map.others(UiAction::Map),
            [UiAction::Journal, UiAction::Pause]
        );
        assert_eq!(map.others(UiAction::Pause), [UiAction::Map]);
        assert_eq!(map.others(UiAction::Attack), []);
        assert!(map.has_chord(m));
        assert_eq!(action_label("open the options"), "Open the options");
        assert_eq!(action_label(""), "");
    }

    #[test]
    fn the_tabs_show_debug_only_in_debug_mode() {
        assert_eq!(
            tabs(false),
            [OptionsTab::Sound, OptionsTab::Game, OptionsTab::Controls]
        );
        assert_eq!(tabs(true).last(), Some(&OptionsTab::Debug));
        let screen = OptionsScreen {
            tab: OptionsTab::Debug,
            ..OptionsScreen::default()
        };
        assert_eq!(screen.shown_tab(false), OptionsTab::Sound);
        assert_eq!(screen.shown_tab(true), OptionsTab::Debug);
    }

    #[test]
    fn a_key_capture_sets_the_binding_and_eats_the_down_the_repeat_and_the_up() {
        let mut core = FakeCore::default();
        let mut capture = BindingCapture::default();
        capture.start(UiAction::Map, ControlKind::Keyboard, []);
        assert!(capture.key(&mut core, &ScreenKey::down(KeyCode::KeyK)));
        assert!(!capture.is_capturing());
        assert_eq!(
            core.table.chords(UiAction::Map),
            [key(KeyCode::KeyK), pad(GamepadButton::Back)]
        );
        let repeat = ScreenKey {
            repeat: true,
            ..ScreenKey::down(KeyCode::KeyK)
        };
        assert!(
            capture.key(&mut core, &repeat),
            "the repeat stays out of the game"
        );
        assert!(capture.key(&mut core, &ScreenKey::up(KeyCode::KeyK)));
        assert!(!capture.key(&mut core, &ScreenKey::down(KeyCode::KeyK)));
    }

    #[test]
    fn shift_alone_becomes_a_chord_at_its_release_and_esc_stops_without_a_change() {
        let mut core = FakeCore::default();
        let mut capture = BindingCapture::default();
        capture.start(UiAction::Attack, ControlKind::Keyboard, []);
        let shift = ScreenKey::down(KeyCode::ShiftLeft).with_shift();
        assert!(capture.key(&mut core, &shift));
        assert!(capture.is_capturing());
        assert!(capture.key(&mut core, &ScreenKey::up(KeyCode::ShiftLeft)));
        assert_eq!(
            core.table.chords(UiAction::Attack),
            [key(KeyCode::ShiftLeft), pad(GamepadButton::West)]
        );

        capture.start(UiAction::Attack, ControlKind::Keyboard, []);
        assert!(capture.key(&mut core, &ScreenKey::down(KeyCode::Escape)));
        assert!(!capture.is_capturing());
        assert!(capture.key(&mut core, &ScreenKey::up(KeyCode::Escape)));
        assert_eq!(
            core.table.chords(UiAction::Attack)[0],
            key(KeyCode::ShiftLeft)
        );

        capture.start(UiAction::Attack, ControlKind::Keyboard, []);
        let unknown = ScreenKey {
            code: None,
            ..ScreenKey::down(KeyCode::KeyQ)
        };
        assert!(capture.key(&mut core, &unknown));
        assert!(capture.is_capturing());
        assert!(capture.message().is_some());
    }

    #[test]
    fn a_gamepad_capture_holds_its_control_from_the_game_until_its_release() {
        let mut core = FakeCore::default();
        let mut capture = BindingCapture::default();
        let held_a = PadState {
            buttons: vec![true, false],
            axes: Vec::new(),
        };
        capture.start(
            UiAction::Journal,
            ControlKind::Gamepad,
            [(0, held_a.clone())],
        );
        assert_eq!(
            capture.gamepad(&mut core, 0, &held_a),
            [],
            "a button held at the start does not count"
        );
        let a_and_b = PadState {
            buttons: vec![true, true],
            axes: Vec::new(),
        };
        assert_eq!(
            capture.gamepad(&mut core, 0, &a_and_b),
            [PadControl::Button(1)]
        );
        assert!(!capture.is_capturing());
        assert_eq!(
            core.table.chords(UiAction::Journal),
            [
                key(KeyCode::Tab),
                key(KeyCode::KeyJ),
                pad(GamepadButton::East)
            ]
        );
        assert_eq!(
            capture.gamepad(&mut core, 0, &a_and_b),
            [PadControl::Button(1)],
            "the press stays out of the game while it is held"
        );
        assert_eq!(capture.gamepad(&mut core, 0, &held_a), []);
        assert_eq!(capture.gamepad(&mut core, 0, &a_and_b), []);
    }

    #[test]
    fn esc_stops_a_gamepad_capture() {
        let mut core = FakeCore::default();
        let mut capture = BindingCapture::default();
        capture.start(UiAction::Journal, ControlKind::Gamepad, []);
        assert!(!capture.key(&mut core, &ScreenKey::down(KeyCode::KeyW)));
        assert!(capture.is_capturing());
        assert!(capture.key(&mut core, &ScreenKey::down(KeyCode::Escape)));
        assert!(!capture.is_capturing());
    }

    #[test]
    fn options_takes_all_keys_and_closes_on_esc_or_on_its_own_chord() {
        let mut core = FakeCore::default();
        let mut screen = OptionsScreen::default();
        let escape = ScreenKey::down(KeyCode::Escape);
        assert_eq!(screen.key(&mut core, &escape), OptionsKey::Close);
        assert_eq!(
            screen.key(&mut core, &ScreenKey::down(KeyCode::KeyW)),
            OptionsKey::Used
        );
        let shift_tab = ScreenKey::down(KeyCode::Tab).with_shift();
        assert_eq!(screen.key(&mut core, &shift_tab), OptionsKey::FocusPrevious);
        core.table.set(UiAction::Options, &[key(KeyCode::KeyO)]);
        assert_eq!(
            screen.key(&mut core, &ScreenKey::down(KeyCode::KeyO)),
            OptionsKey::Close
        );
        screen.press_cell(UiAction::Map, ControlKind::Keyboard, []);
        assert_eq!(
            screen.key(&mut core, &escape),
            OptionsKey::Used,
            "Esc stops the capture first"
        );
        assert!(!screen.capture.is_capturing());
        screen.press_cell(UiAction::Map, ControlKind::Keyboard, []);
        screen.press_cell(UiAction::Map, ControlKind::Keyboard, []);
        assert!(
            !screen.capture.is_capturing(),
            "a second press on the cell stops the wait"
        );
    }

    #[test]
    fn reset_stops_the_capture_and_gives_the_defaults_again() {
        let mut core = FakeCore::default();
        let mut screen = OptionsScreen::default();
        core.table.set(UiAction::Map, &[key(KeyCode::KeyK)]);
        core.table.set(UiAction::Pause, &[]);
        screen.press_cell(UiAction::Map, ControlKind::Keyboard, []);
        screen.reset_binding(&mut core, UiAction::Map);
        assert!(!screen.capture.is_capturing());
        assert!(core.table.is_default(UiAction::Map));
        assert!(!core.table.is_default(UiAction::Pause));
        screen.reset_all_bindings(&mut core);
        assert!(core.table.is_default(UiAction::Pause));
    }
}
