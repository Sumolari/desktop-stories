//! The logic of the Options screen: the tabs, the steps of the speed slider, the
//! difficulty range, the change of the controls of an action ([`OptionsScreen`]), the capture
//! of a key or a gamepad control, the conflicts, and the keys while Options is on top.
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

const fn is_shift(code: KeyCode) -> bool {
    matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight)
}

const fn is_ctrl(code: KeyCode) -> bool {
    matches!(code, KeyCode::ControlLeft | KeyCode::ControlRight)
}

const fn is_alt(code: KeyCode) -> bool {
    matches!(code, KeyCode::AltLeft | KeyCode::AltRight)
}

/// The chord of a key with the state of Ctrl, Alt and Shift. A key of these is the control of
/// the chord, not its modifier (Push is Shift).
#[must_use]
pub fn key_chord(code: KeyCode, modifiers: KeyModifiers) -> Chord {
    Chord {
        modifiers: KeyModifiers {
            ctrl: modifiers.ctrl && !is_ctrl(code),
            alt: modifiers.alt && !is_alt(code),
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

/// One step of the capture of a key. `held` is the Shift, Ctrl or Alt key that is down with
/// no other key after it. Gives the new `held` and the result. A key of these alone is a
/// chord when it goes up with no other key; with another key it is the modifier of that
/// key.
#[must_use]
pub fn capture_key(held: Option<KeyCode>, key: &ScreenKey) -> (Option<KeyCode>, KeyCaptureResult) {
    if key.down {
        return match key.code {
            Some(KeyCode::Escape) => (None, KeyCaptureResult::Cancel),
            Some(code) if is_shift(code) || is_ctrl(code) || is_alt(code) => {
                (Some(code), KeyCaptureResult::Wait)
            }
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

/// The message id of the wait after a key that the game does not know.
const UNKNOWN_KEY_MESSAGE: &str = "options-unknown-key";

/// A wait for a gamepad button stops alone after this time: with no keyboard and no pointer,
/// a player with a broken Menu button has no other way out.
pub const PAD_WAIT: Duration = Duration::from_secs(5);
/// The time between two pictures of the line that shows the rest of [`PAD_WAIT`].
const PAD_WAIT_STEP: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq)]
struct Target {
    action: UiAction,
    kind: ControlKind,
    held: Option<KeyCode>,
    /// The last poll of each gamepad, by its index: a control held at the start does not
    /// count.
    pads: Vec<(u32, PadState)>,
    /// The end of the wait, from its first [`BindingCapture::tick`]. None for a key.
    end: Option<Duration>,
    left: Duration,
}

/// The capture of a key or a gamepad control for one action (Controls tab). Rule R2: the
/// press that the capture takes sets the binding only; the capture keeps its key or its
/// gamepad control from the game until its release.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BindingCapture {
    target: Option<Target>,
    message: Option<&'static str>,
    taken: Option<(UiAction, Chord)>,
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
        self.taken = None;
        self.target = Some(Target {
            action,
            kind,
            held: None,
            pads: pads.into_iter().collect(),
            end: None,
            left: PAD_WAIT,
        });
    }

    /// Stops the wait. The keys and controls already taken stay out of the game until
    /// their release.
    pub fn stop(&mut self) {
        self.target = None;
        self.message = None;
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

    /// Why the wait goes on after a key, if any.
    #[must_use]
    pub fn message(&self) -> Option<&'static str> {
        self.message.map(da_i18n::text)
    }

    /// The rest of the wait for a gamepad button; all of [`PAD_WAIT`] for a key.
    #[must_use]
    pub fn left(&self) -> Duration {
        self.target.as_ref().map_or(PAD_WAIT, |target| target.left)
    }

    /// The control that the player chose, once.
    pub fn take(&mut self) -> Option<(UiAction, Chord)> {
        self.taken.take()
    }

    /// The time goes on. True when the wait shows a new rest of its time, or stopped.
    pub fn tick(&mut self, time: Duration) -> bool {
        let Some(target) = &mut self.target else {
            return false;
        };
        if target.kind != ControlKind::Gamepad {
            return false;
        }
        let end = *target.end.get_or_insert(time + PAD_WAIT);
        let left = end.saturating_sub(time);
        if left.is_zero() {
            self.stop();
            return true;
        }
        let shown = target.left.saturating_sub(left) >= PAD_WAIT_STEP;
        if shown {
            target.left = left;
        }
        shown
    }

    fn give(&mut self, chord: Chord) {
        if let Some(target) = self.target.take() {
            self.taken = Some((target.action, chord));
        }
        self.message = None;
    }

    /// Gives a key event to the capture. True when the capture eats it: the game and the
    /// screens must not get it.
    pub fn key(&mut self, key: &ScreenKey) -> bool {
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
            KeyCaptureResult::Chord(chord) => self.give(chord),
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
    /// until its release. The Menu button and each button of a Siri Remote (`fixed`) only
    /// stop the wait: they cannot get another use.
    pub fn gamepad(&mut self, index: u32, state: &PadState, fixed: bool) -> Vec<PadControl> {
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
            // The thumb on the touch surface of a Siri Remote is a stick.
            let control = new_gamepad_control(&before, state)
                .filter(|control| !fixed || matches!(control, PadControl::Button(_)));
            if let Some(control) = control
                && let Some(chord) = control.chord()
            {
                self.eaten_pad.push((index, control));
                if fixed || UiAction::Options.fixed_chords().contains(&chord) {
                    self.stop();
                } else {
                    self.give(chord);
                }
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

/// A question over Options. Its red answer is [`OptionsScreen::agree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    /// The new control of an action has another use: move it to the action?
    Move { action: UiAction, chord: Chord },
    /// Give the action its original controls again?
    Reset(UiAction),
    /// Give all actions their original controls again?
    ResetAll,
    /// Options closes and actions have no controls: give all actions their original ones?
    NoControls,
}

/// The last move of a control from an action to another one, which the player can take back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub action: UiAction,
    pub chord: Chord,
    /// The chords of the actions of the move before it.
    before: Vec<(UiAction, Vec<Chord>)>,
}

/// The state of the Options screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OptionsScreen {
    pub tab: OptionsTab,
    pub capture: BindingCapture,
    editing: Option<UiAction>,
    question: Option<Question>,
    moved: Option<Moved>,
    /// The player changed a control since Options opened.
    changed: bool,
    /// The last wait gave the action its control.
    given: bool,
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
        self.leave_editor();
        self.moved = None;
        self.tab = tab;
    }

    /// Options went away: nothing waits for an answer or a control.
    pub fn hidden(&mut self) {
        self.set_tab(self.tab);
        self.changed = false;
    }

    /// The action whose page shows in place of the tabs.
    #[must_use]
    pub const fn editing(&self) -> Option<UiAction> {
        self.editing
    }

    #[must_use]
    pub const fn question(&self) -> Option<Question> {
        self.question
    }

    /// The move that [`Self::undo`] takes back.
    #[must_use]
    pub const fn moved(&self) -> Option<&Moved> {
        self.moved.as_ref()
    }

    /// The last wait of the page gave the action its control.
    #[must_use]
    pub const fn given(&self) -> bool {
        self.given
    }

    /// Opens the page of `action`.
    pub fn edit(&mut self, action: UiAction) {
        self.leave_editor();
        self.moved = None;
        self.editing = Some(action);
    }

    pub fn leave_editor(&mut self) {
        self.capture.stop();
        self.question = None;
        self.editing = None;
    }

    /// Waits for a new control of the family `kind` for the action of the page.
    pub fn add(&mut self, kind: ControlKind, pads: impl IntoIterator<Item = (u32, PadState)>) {
        self.given = false;
        if let Some(action) = self.editing {
            self.capture.start(action, kind, pads);
        }
    }

    /// Gives the control of the capture to its action, or asks when it has another use.
    fn settle<C: BindingCore + ?Sized>(&mut self, core: &mut C) {
        let Some((action, chord)) = self.capture.take() else {
            return;
        };
        if core.binding_table().rivals(action, chord).is_empty() {
            self.give(core, action, chord);
        } else {
            self.question = Some(Question::Move { action, chord });
        }
    }

    fn set<C: BindingCore + ?Sized>(&mut self, core: &mut C, action: UiAction, chords: &[Chord]) {
        core.set_ui_binding(action, chords);
        self.changed = true;
        self.moved = None;
    }

    fn give<C: BindingCore + ?Sized>(&mut self, core: &mut C, action: UiAction, chord: Chord) {
        let mut chords = core.binding_table().chords(action).to_vec();
        if !chords.contains(&chord) {
            chords.push(chord);
            self.set(core, action, &chords);
        }
        self.given = true;
    }

    /// Takes `chord` from the action of the page.
    pub fn remove<C: BindingCore + ?Sized>(&mut self, core: &mut C, chord: Chord) {
        if let Some(action) = self.editing {
            self.take_from(core, action, chord);
        }
    }

    fn take_from<C: BindingCore + ?Sized>(&mut self, core: &mut C, action: UiAction, chord: Chord) {
        let mut chords = core.binding_table().chords(action).to_vec();
        chords.retain(|&other| other != chord);
        self.set(core, action, &chords);
    }

    /// Takes `chord` from the other actions in the places of `action`.
    fn free<C: BindingCore + ?Sized>(&mut self, core: &mut C, action: UiAction, chord: Chord) {
        for rival in core.binding_table().rivals(action, chord) {
            self.take_from(core, rival, chord);
        }
    }

    pub fn ask(&mut self, question: Question) {
        self.capture.stop();
        self.question = Some(question);
    }

    /// The red answer of the question. True when Options closes.
    pub fn agree<C: BindingCore + ?Sized>(&mut self, core: &mut C) -> bool {
        match self.question.take() {
            Some(Question::Move { action, chord }) => {
                let table = core.binding_table();
                let mut before = table.rivals(action, chord);
                before.push(action);
                let before = before
                    .into_iter()
                    .map(|action| (action, table.chords(action).to_vec()))
                    .collect();
                self.free(core, action, chord);
                self.give(core, action, chord);
                self.moved = Some(Moved {
                    action,
                    chord,
                    before,
                });
            }
            Some(Question::Reset(action)) => {
                for chord in action.default_chords() {
                    self.free(core, action, chord);
                }
                core.reset_ui_binding(action);
                self.changed = true;
                self.moved = None;
            }
            Some(Question::ResetAll) => self.reset_all(core),
            Some(Question::NoControls) => {
                self.reset_all(core);
                return true;
            }
            None => {}
        }
        false
    }

    fn reset_all<C: BindingCore + ?Sized>(&mut self, core: &mut C) {
        core.reset_ui_bindings();
        self.moved = None;
    }

    /// The question goes away with no change.
    pub fn dismiss(&mut self) {
        self.question = None;
    }

    /// Takes back the last move of a control.
    pub fn undo<C: BindingCore + ?Sized>(&mut self, core: &mut C) {
        if let Some(moved) = self.moved.take() {
            for (action, chords) in moved.before {
                core.set_ui_binding(action, &chords);
            }
        }
    }

    /// The player wants to close Options. False when Options asks about actions with no
    /// controls first, which only a change of the player can make.
    pub fn close<C: BindingCore + ?Sized>(&mut self, core: &C) -> bool {
        self.capture.stop();
        if self.changed && without_controls(core.binding_table()) > 0 {
            self.question = Some(Question::NoControls);
            return false;
        }
        true
    }

    /// One step back: stops the wait, takes the question away, leaves the page of the
    /// action, or closes Options.
    pub fn back<C: BindingCore + ?Sized>(&mut self, core: &C) -> OptionsKey {
        if self.capture.is_capturing() {
            self.capture.stop();
        } else if self.question.is_some() {
            self.dismiss();
        } else if self.editing.is_some() {
            self.leave_editor();
        } else if self.close(core) {
            return OptionsKey::Close;
        }
        OptionsKey::Used
    }

    /// A press of a control of [`UiAction::Options`]: closes Options also from the page of an
    /// action. A wait or a question only goes away.
    pub fn toggle<C: BindingCore + ?Sized>(&mut self, core: &C) -> OptionsKey {
        if !self.capture.is_capturing() && self.question.is_none() {
            self.leave_editor();
        }
        self.back(core)
    }

    /// Gives a key to the capture. True when the capture eats it.
    pub fn capture_key<C: BindingCore + ?Sized>(&mut self, core: &mut C, key: &ScreenKey) -> bool {
        let eaten = self.capture.key(key);
        self.settle(core);
        eaten
    }

    /// Gives a poll of a gamepad to the capture. See [`BindingCapture::gamepad`].
    pub fn capture_pad<C: BindingCore + ?Sized>(
        &mut self,
        core: &mut C,
        index: u32,
        state: &PadState,
        fixed: bool,
    ) -> Vec<PadControl> {
        let eaten = self.capture.gamepad(index, state, fixed);
        self.settle(core);
        eaten
    }

    /// A key while Options is on top, after [`Self::capture_key`]. Esc is
    /// [`Self::back`]; another chord of [`UiAction::Options`] is [`Self::toggle`].
    pub fn key<C: BindingCore + ?Sized>(&mut self, core: &C, key: &ScreenKey) -> OptionsKey {
        let Some(key_code) = key.code.filter(|_| key.down) else {
            return OptionsKey::Used;
        };
        let options_key = !key.repeat
            && core
                .binding_table()
                .chords(UiAction::Options)
                .contains(&key_chord(key_code, key.modifiers));
        match key_code {
            KeyCode::Escape if key.repeat => OptionsKey::Used,
            KeyCode::Escape => self.back(core),
            _ if options_key => self.toggle(core),
            KeyCode::Tab if key.modifiers.shift => OptionsKey::FocusPrevious,
            KeyCode::Tab => OptionsKey::FocusNext,
            _ => OptionsKey::Used,
        }
    }
}

/// The number of actions with no key and no button.
#[must_use]
pub fn without_controls(table: &BindingTable) -> usize {
    let empty = |(_, chords): &(UiAction, &[Chord])| chords.is_empty();
    table.entries().filter(empty).count()
}

/// The number of actions whose controls are not the original ones.
#[must_use]
pub fn changed_actions(table: &BindingTable) -> usize {
    let changed = |(action, _): &(UiAction, &[Chord])| !table.is_default(*action);
    table.entries().filter(changed).count()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use da_frontend::{BindingTable, Chord, Conflict, KeyModifiers, UiAction};
    use da_input::{Control, ControlKind, Direction8, GamepadButton, KeyCode, Stick};

    use super::{
        BindingCore, ConflictMap, KeyCaptureResult, OptionsKey, OptionsScreen, OptionsTab,
        PAD_WAIT, PadControl, PadState, Question, SPEED_STEPS, action_label, capture_key,
        changed_actions, key_chord, new_gamepad_control, speed_shown, speed_step, speed_tick, tabs,
        without_controls,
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
    fn the_capture_of_a_key_gives_its_chord_esc_stops_and_shift_alone_counts_at_its_release() {
        let down = |code, ctrl, shift| ScreenKey {
            modifiers: KeyModifiers {
                ctrl,
                shift,
                ..KeyModifiers::NONE
            },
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
    fn a_modifier_key_is_the_control_of_its_chord_not_its_modifier() {
        let all = KeyModifiers {
            ctrl: true,
            alt: true,
            shift: true,
        };
        let chord = key_chord(KeyCode::ShiftLeft, all);
        assert!(!chord.modifiers.shift);
        assert!(chord.modifiers.ctrl && chord.modifiers.alt);
        assert!(!key_chord(KeyCode::AltRight, all).modifiers.alt);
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

    /// The page of `action` waits for a control of the family `kind`.
    fn waits(action: UiAction, kind: ControlKind) -> (FakeCore, OptionsScreen) {
        let mut screen = OptionsScreen::default();
        screen.edit(action);
        screen.add(kind, []);
        assert_eq!(screen.capture.waiting(), Some((action, kind)));
        (FakeCore::default(), screen)
    }

    fn press(screen: &mut OptionsScreen, core: &mut FakeCore, key: KeyCode) {
        assert!(screen.capture_key(core, &ScreenKey::down(key)));
        assert!(screen.capture_key(core, &ScreenKey::up(key)));
    }

    /// The buttons of a gamepad with those of `pressed` down.
    fn buttons(pressed: &[usize]) -> PadState {
        PadState {
            buttons: (0..10).map(|index| pressed.contains(&index)).collect(),
            axes: Vec::new(),
        }
    }

    #[test]
    fn a_new_key_goes_after_the_others_and_the_game_gets_no_part_of_its_press() {
        let (mut core, mut screen) = waits(UiAction::Map, ControlKind::Keyboard);
        let down = ScreenKey::down(KeyCode::KeyK);
        assert!(screen.capture_key(&mut core, &down));
        assert!(!screen.capture.is_capturing());
        let expected = [
            key(KeyCode::KeyM),
            pad(GamepadButton::Back),
            key(KeyCode::KeyK),
        ];
        assert_eq!(core.table.chords(UiAction::Map), expected);
        let repeat = ScreenKey {
            repeat: true,
            ..down
        };
        assert!(screen.capture_key(&mut core, &repeat));
        assert!(screen.capture_key(&mut core, &ScreenKey::up(KeyCode::KeyK)));
        assert!(!screen.capture_key(&mut core, &down));

        screen.add(ControlKind::Keyboard, []);
        press(&mut screen, &mut core, KeyCode::KeyM);
        assert_eq!(core.table.chords(UiAction::Map), expected, "no key twice");
        assert_eq!(screen.question(), None);
    }

    #[test]
    fn shift_alone_becomes_a_chord_at_its_release_and_esc_stops_without_a_change() {
        let (mut core, mut screen) = waits(UiAction::NewGame, ControlKind::Keyboard);
        let control = ScreenKey::down(KeyCode::ControlLeft);
        assert!(screen.capture_key(&mut core, &control));
        assert!(screen.capture.is_capturing());
        assert!(screen.capture_key(&mut core, &ScreenKey::up(KeyCode::ControlLeft)));
        let chords = core.table.chords(UiAction::NewGame).to_vec();
        assert_eq!(chords.last(), Some(&key(KeyCode::ControlLeft)));

        screen.add(ControlKind::Keyboard, []);
        press(&mut screen, &mut core, KeyCode::Escape);
        assert!(!screen.capture.is_capturing());
        assert_eq!(core.table.chords(UiAction::NewGame), chords);

        screen.add(ControlKind::Keyboard, []);
        let unknown = ScreenKey {
            code: None,
            ..ScreenKey::down(KeyCode::KeyQ)
        };
        assert!(screen.capture_key(&mut core, &unknown));
        assert!(screen.capture.is_capturing());
        assert!(screen.capture.message().is_some());
        press(&mut screen, &mut core, KeyCode::Escape);
        assert_eq!(screen.capture.message(), None);
    }

    #[test]
    fn a_gamepad_capture_holds_its_control_from_the_game_until_its_release() {
        let (mut core, mut screen) = waits(UiAction::Help, ControlKind::Gamepad);
        screen.add(ControlKind::Gamepad, [(0, buttons(&[0]))]);
        let mut poll = |screen: &mut OptionsScreen, pressed: &[usize]| {
            screen.capture_pad(&mut core, 0, &buttons(pressed), false)
        };
        assert_eq!(poll(&mut screen, &[0]), [], "held at the start");
        let stick_press = [PadControl::Button(8)];
        assert_eq!(poll(&mut screen, &[0, 8]), stick_press);
        assert!(!screen.capture.is_capturing());
        assert_eq!(poll(&mut screen, &[0, 8]), stick_press, "still held");
        assert_eq!(poll(&mut screen, &[0]), []);
        assert_eq!(poll(&mut screen, &[0, 8]), []);
        assert_eq!(
            screen.question(),
            Some(Question::Move {
                action: UiAction::Help,
                chord: pad(GamepadButton::Back)
            })
        );
    }

    #[test]
    fn esc_the_menu_button_a_siri_remote_and_the_time_stop_the_wait_for_a_button() {
        let start = || waits(UiAction::Help, ControlKind::Gamepad);
        let (mut core, mut screen) = start();
        assert!(!screen.capture_key(&mut core, &ScreenKey::down(KeyCode::KeyW)));
        assert!(screen.capture.is_capturing());
        assert!(screen.capture_key(&mut core, &ScreenKey::down(KeyCode::Escape)));
        assert!(!screen.capture.is_capturing());

        for (pressed, fixed) in [(9, false), (0, true)] {
            let (mut core, mut screen) = start();
            let eaten = screen.capture_pad(&mut core, 0, &buttons(&[pressed]), fixed);
            assert_eq!(eaten, [PadControl::Button(pressed)]);
            assert!(!screen.capture.is_capturing());
            assert_eq!(changed_actions(&core.table), 0);
            assert_eq!(screen.question(), None);
        }

        let (_, mut screen) = start();
        assert!(!screen.capture.tick(ms(1000)));
        assert!(!screen.capture.tick(ms(1050)));
        assert!(screen.capture.tick(ms(3000)));
        assert_eq!(screen.capture.left(), ms(3000));
        assert!(screen.capture.tick(ms(1000) + PAD_WAIT));
        assert!(!screen.capture.is_capturing());
        let (_, mut screen) = waits(UiAction::Help, ControlKind::Keyboard);
        assert!(!screen.capture.tick(ms(0)) && !screen.capture.tick(ms(60_000)));
        assert!(screen.capture.is_capturing(), "a wait for a key has no end");
    }

    #[test]
    fn a_key_with_another_use_moves_only_after_the_answer_and_undo_brings_it_back() {
        let (mut core, mut screen) = waits(UiAction::Attack, ControlKind::Keyboard);
        let f = key(KeyCode::KeyF);
        let first = core.table.clone();
        press(&mut screen, &mut core, KeyCode::KeyF);
        let question = Question::Move {
            action: UiAction::Attack,
            chord: f,
        };
        assert_eq!(screen.question(), Some(question));
        assert_eq!(core.table, first);
        assert_eq!(screen.back(&core), OptionsKey::Used);
        assert_eq!((screen.question(), &core.table), (None, &first));

        screen.ask(question);
        assert!(!screen.agree(&mut core));
        assert!(core.table.chords(UiAction::Attack).contains(&f));
        assert!(!core.table.chords(UiAction::UseItem).contains(&f));
        assert_eq!(core.table.conflicts(), []);
        screen.leave_editor();
        assert_eq!(screen.moved().map(|moved| moved.chord), Some(f));
        screen.undo(&mut core);
        assert_eq!((&core.table, screen.moved()), (&first, None));
    }

    #[test]
    fn a_reset_takes_the_original_controls_back_from_the_other_actions() {
        let (mut core, mut screen) = waits(UiAction::Map, ControlKind::Keyboard);
        press(&mut screen, &mut core, KeyCode::Space);
        screen.agree(&mut core);
        assert_eq!(changed_actions(&core.table), 2);
        screen.edit(UiAction::Attack);
        screen.ask(Question::Reset(UiAction::Attack));
        assert!(!screen.agree(&mut core));
        assert_eq!(changed_actions(&core.table), 0);
        assert_eq!(core.table.conflicts(), []);

        core.table.set(UiAction::Pause, &[]);
        screen.ask(Question::ResetAll);
        screen.agree(&mut core);
        assert_eq!(changed_actions(&core.table), 0);
    }

    #[test]
    fn options_asks_before_it_closes_with_an_action_that_lost_all_its_controls() {
        let mut core = FakeCore::default();
        core.table.set(UiAction::Help, &[]);
        let mut screen = OptionsScreen::default();
        assert!(screen.close(&core), "the player did not change it now");
        screen.edit(UiAction::Pause);
        screen.remove(&mut core, key(KeyCode::KeyP));
        assert_eq!(without_controls(&core.table), 2);
        assert_eq!(screen.back(&core), OptionsKey::Used, "back to the list");
        assert_eq!(screen.back(&core), OptionsKey::Used);
        assert_eq!(screen.question(), Some(Question::NoControls));
        assert_eq!(screen.back(&core), OptionsKey::Used, "back to the list");
        assert_eq!(screen.question(), None);
        assert!(!screen.close(&core));
        assert!(screen.agree(&mut core), "Options closes");
        assert_eq!(without_controls(&core.table), 0);
        assert!(screen.close(&core));
    }

    #[test]
    fn options_takes_all_keys_and_closes_on_esc_or_on_its_own_chord() {
        let mut core = FakeCore::default();
        let mut screen = OptionsScreen::default();
        let escape = ScreenKey::down(KeyCode::Escape);
        assert_eq!(screen.key(&core, &escape), OptionsKey::Close);
        assert_eq!(
            screen.key(&core, &ScreenKey::down(KeyCode::KeyW)),
            OptionsKey::Used
        );
        let shift_tab = ScreenKey::down(KeyCode::Tab).with_shift();
        assert_eq!(screen.key(&core, &shift_tab), OptionsKey::FocusPrevious);
        core.table.set(UiAction::Options, &[key(KeyCode::KeyO)]);
        let own = ScreenKey::down(KeyCode::KeyO);
        assert_eq!(screen.key(&core, &own), OptionsKey::Close);
        screen.edit(UiAction::Map);
        assert_eq!(screen.key(&core, &escape), OptionsKey::Used);
        assert_eq!(screen.editing(), None, "Esc leaves the page of the action");
        screen.edit(UiAction::Map);
        assert_eq!(screen.key(&core, &own), OptionsKey::Close);
    }
}
