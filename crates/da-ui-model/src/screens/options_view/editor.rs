//! The change of the controls of an action (Controls tab): the page of the action in place of
//! the tabs, the questions over Options, and the bar that takes back a move. The state is in
//! [`crate::options::OptionsScreen`].

use super::body::{Chip, ChipState, Ink, Mark, Tone, mark_letter};
use super::{
    A11yRole, BindingTable, Block, Body, ButtonSpec, CHOICE, Chord, ControlKind, Ctx,
    FOCUS_RING_ROOM, Focusable, FontRole, GamepadStyle, KeyCap, KeyStyle, OptionsInput,
    OptionsPage, OptionsView, PAD_SYMBOL, PadFamily, Piece, QUESTION_PART, RectF, Sheet, SheetCtx,
    Symbol, UiAction, WidgetId, action_label, draw_ctx, gamepad_glyph, ids, sheet, tab_id,
    text_color, window_bounds,
};
use crate::Rgba;
use crate::dialogs::DialogPlacement;
use crate::hit::{FocusDirection, HitRegion};
use crate::input::detect::InputKind;
use crate::options::{BindingCore, OptionsScreen, Question, changed_actions, without_controls};
use crate::theme::ink;

const QUESTION_SLOT: u32 = 1;
/// The width of a question (CSS px).
const QUESTION_WIDTH: f32 = 400.0;
/// The answers of a question go side by side from this width of its content (CSS px).
const ANSWERS_IN_A_ROW: f32 = 300.0;
/// The gap between the answers of a question, one below the other (CSS px).
const ANSWER_GAP: f32 = 10.0;

const fn words(css: f32, color: Rgba) -> Ink {
    Ink {
        role: FontRole::Ui,
        css,
        color,
    }
}

/// What Options shows for a change of a control: the focus follows each change of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shown {
    editing: Option<UiAction>,
    waiting: Option<ControlKind>,
    question: Option<Question>,
}

/// A question over Options.
pub(super) struct QuestionOut {
    pub part: crate::Part,
    pub hits: Vec<HitRegion>,
    pub node: crate::a11y::A11yNode,
    pub order: Vec<WidgetId>,
}

/// The words of a control of the family `kind`, in the order key, button.
const fn of_kind(kind: ControlKind, key: &'static str, button: &'static str) -> &'static str {
    match kind {
        ControlKind::Keyboard => key,
        ControlKind::Gamepad => button,
    }
}

const fn add_id(kind: ControlKind) -> WidgetId {
    match kind {
        ControlKind::Keyboard => ids::ADD_KEY,
        ControlKind::Gamepad => ids::ADD_PAD,
    }
}

const fn first_chip(kind: ControlKind) -> u64 {
    match kind {
        ControlKind::Keyboard => ids::KEY_CHIP_FIRST,
        ControlKind::Gamepad => ids::PAD_CHIP_FIRST,
    }
}

pub(super) fn row_id(action: UiAction) -> WidgetId {
    let index = UiAction::ALL.iter().position(|&other| other == action);
    WidgetId(ids::ROW_FIRST + index.unwrap_or(0) as u64)
}

pub(super) fn is_row(id: WidgetId) -> bool {
    id.0.checked_sub(ids::ROW_FIRST)
        .is_some_and(|at| at < UiAction::ALL.len() as u64)
}

/// The key caps or the gamepad symbol of `chord`.
pub(super) fn chord_mark(chord: Chord, key_style: KeyStyle, family: PadFamily) -> Mark {
    if chord.control.kind() == ControlKind::Keyboard {
        let caps = chord.key_caps(key_style, GamepadStyle::Generic);
        return Mark {
            pieces: caps
                .iter()
                .map(|cap| Piece::Symbol(Symbol::KeyCap(KeyCap::of(cap))))
                .collect(),
            name: caps.join(" "),
        };
    }
    let name = chord.label(GamepadStyle::Generic);
    let piece = gamepad_glyph(chord.control, family).map_or_else(
        || Piece::Word(name.clone(), text_color::LIGHT),
        |glyph| {
            Piece::Symbol(Symbol::Pad {
                glyph,
                size: PAD_SYMBOL,
            })
        },
    );
    Mark {
        pieces: vec![piece],
        name,
    }
}

/// "a, b and c".
fn listed(parts: &[String]) -> String {
    let Some((last, first)) = parts.split_last() else {
        return String::new();
    };
    if first.is_empty() {
        return last.clone();
    }
    da_i18n::text_with(
        "options-controls-and",
        &[
            ("first", first.join(", ").as_str().into()),
            ("second", last.as_str().into()),
        ],
    )
}

/// `action` had a control of the family `kind` at first and has none now.
pub(super) fn lost(table: &BindingTable, action: UiAction, kind: ControlKind) -> bool {
    let of_kind = |chord: &Chord| chord.control.kind() == kind;
    table.chords_of_kind(action, kind).next().is_none()
        && action.default_chords().iter().any(of_kind)
}

/// The text of a row whose action lost its controls.
pub(super) fn lost_note(table: &BindingTable, action: UiAction) -> Option<&'static str> {
    let id =
        match [ControlKind::Keyboard, ControlKind::Gamepad].map(|kind| lost(table, action, kind)) {
            [true, true] => "options-lost-both",
            [true, false] => "options-lost-key",
            [false, true] => "options-lost-button",
            [false, false] => return None,
        };
    Some(da_i18n::text(id))
}

impl OptionsPage {
    fn shown(&self) -> Shown {
        Shown {
            editing: self.logic.editing(),
            waiting: self.logic.capture.waiting().map(|(_, kind)| kind),
            question: self.logic.question(),
        }
    }

    /// Changes the logic state; the focus and the scroll follow.
    pub(super) fn change<R>(&mut self, change: impl FnOnce(&mut OptionsScreen) -> R) -> R {
        let before = self.shown();
        let result = change(&mut self.logic);
        let now = self.shown();
        if now != before {
            self.follow(before, now);
        }
        result
    }

    fn follow(&mut self, before: Shown, now: Shown) {
        if before.editing.is_some() != now.editing.is_some() {
            std::mem::swap(&mut self.scroll, &mut self.list_scroll);
            if now.editing.is_some() {
                self.scroll = super::ScrollBox::default();
                self.pad_first = self.with_pad;
            }
        }
        let result = |kind| {
            if self.logic.given() {
                ids::DONE
            } else {
                add_id(kind)
            }
        };
        self.focus = match (now.question, now.waiting, before.question, before.waiting) {
            (Some(_), ..) => Some(ids::QUESTION_CANCEL),
            (None, Some(_), ..) => None,
            (None, None, Some(Question::Move { chord, .. }), _) => {
                Some(result(chord.control.kind()))
            }
            (None, None, Some(Question::Reset(_)), _) => Some(ids::RESET_ONE),
            (None, None, Some(Question::ResetAll), _) => Some(ids::RESET_ALL),
            (None, None, Some(Question::NoControls), _) => Some(ids::CLOSE),
            (None, None, None, Some(kind)) if now.editing.is_some() => Some(result(kind)),
            (None, None, None, _) => match (before.editing, now.editing) {
                (_, Some(_)) => Some(add_id(self.kinds()[0])),
                (Some(action), None) => {
                    self.reveal = true;
                    Some(row_id(action))
                }
                (None, None) => self.focus,
            },
        };
    }

    /// The families of controls in the order of the page of an action: the one that the player
    /// uses is first.
    const fn kinds(&self) -> [ControlKind; 2] {
        if self.pad_first {
            [ControlKind::Gamepad, ControlKind::Keyboard]
        } else {
            [ControlKind::Keyboard, ControlKind::Gamepad]
        }
    }

    /// The page of an action, a wait or a question shows: the tabs do not.
    #[must_use]
    pub(super) fn covers_tabs(&self) -> bool {
        self.logic.editing().is_some() || self.logic.question().is_some()
    }

    /// The controls of `action`, and what the player can do with them.
    pub(super) fn editor(&self, body: &mut Body<'_>, view: &OptionsView<'_>, action: UiAction) {
        body.space(FOCUS_RING_ROOM);
        body.list(18.0);
        let family = self.shown_family(view);
        let mark = |chord| chord_mark(chord, view.key_style, family);
        let fixed = action.fixed_chords();
        let now = self.shown();
        for kind in self.kinds() {
            let mut chips: Vec<Chip<'_>> = view
                .table
                .chords_of_kind(action, kind)
                .enumerate()
                .map(|(index, chord)| Chip::Control {
                    id: WidgetId(first_chip(kind) + index as u64),
                    mark: mark(chord),
                    state: if fixed.contains(&chord) {
                        ChipState::Fixed
                    } else if now.waiting.is_some() || now.question.is_some() {
                        ChipState::Still
                    } else {
                        ChipState::Own
                    },
                })
                .collect();
            let empty = chips.is_empty();
            let waits = now.waiting == Some(kind);
            if empty && !waits && lost(view.table, action, kind) {
                let label = of_kind(kind, "options-no-key", "options-no-button");
                chips.push(Chip::Empty(da_i18n::text(label)));
            }
            match now.question {
                Some(Question::Move { chord, .. }) if chord.control.kind() == kind => {
                    chips.push(Chip::Control {
                        id: ids::QUESTION,
                        mark: mark(chord),
                        state: ChipState::Asked,
                    });
                }
                Some(Question::Move { .. }) => {}
                _ if waits => {
                    let label = of_kind(kind, "options-press-key", "options-press-button");
                    chips.push(Chip::Wait {
                        label: da_i18n::text(label),
                        left: self.logic.capture.left().as_secs_f32()
                            / crate::options::PAD_WAIT.as_secs_f32(),
                    });
                }
                _ if now.waiting.is_some() => {}
                _ => {
                    let label = of_kind(kind, "options-add-key", "options-add-button");
                    chips.push(Chip::Add {
                        id: add_id(kind),
                        label: da_i18n::text(label),
                    });
                }
            }
            if chips.is_empty() {
                continue;
            }
            body.group(da_i18n::text(of_kind(
                kind,
                "options-column-keyboard",
                "options-column-gamepad",
            )));
            body.chips(&chips);
            if waits {
                self.wait_texts(body, view, kind);
            } else if empty && !view.table.chords(action).is_empty() {
                let still = of_kind(kind, "options-still-gamepad", "options-still-keyboard");
                let purpose = action.purpose();
                let still = da_i18n::text_with(still, &[("purpose", purpose.as_str().into())]);
                body.rich(&still, &[], words(15.0, text_color::MUTED));
            }
        }
        if !fixed.is_empty() && now.waiting.is_none() {
            always_note(body, view.key_style, family);
        }
        body.space(FOCUS_RING_ROOM);
    }

    /// The texts of a wait: why it goes on after a key, and how to stop it.
    fn wait_texts(&self, body: &mut Body<'_>, view: &OptionsView<'_>, kind: ControlKind) {
        let muted = words(15.0, text_color::MUTED);
        if let Some(message) = self.logic.capture.message() {
            body.rich(message, &[], words(15.0, ink::NO_ENTRY));
        }
        let with_pad = view.input == InputKind::Gamepad;
        let other_device = match kind {
            ControlKind::Keyboard => with_pad || view.input == InputKind::Touch,
            ControlKind::Gamepad => view.input == InputKind::Touch,
        };
        if other_device {
            let id = of_kind(kind, "options-wait-keyboard", "options-wait-gamepad");
            body.rich(da_i18n::text(id), &[], muted);
        }
        let stop = match (view.input, kind) {
            (InputKind::Touch, _) => None,
            (InputKind::Gamepad, ControlKind::Keyboard) => Some(UiAction::CloseDialog),
            _ => Some(UiAction::Options),
        };
        let device = if with_pad {
            ControlKind::Gamepad
        } else {
            ControlKind::Keyboard
        };
        let mut marks = Vec::new();
        let mut text = Vec::new();
        if let Some(chord) = stop.and_then(|action| {
            let chords = action.default_chords();
            chords
                .into_iter()
                .find(|chord| chord.control.kind() == device)
        }) {
            marks.push(chord_mark(chord, view.key_style, self.shown_family(view)));
            let letter = mark_letter(0);
            text.push(da_i18n::text_with(
                "options-wait-stop",
                &[("key", letter.as_str().into())],
            ));
        }
        if kind == ControlKind::Gamepad {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a rest of a few seconds"
            )]
            let seconds = self.logic.capture.left().as_secs_f32().ceil() as u32;
            text.push(da_i18n::text_with(
                "options-wait-time",
                &[("seconds", seconds.into())],
            ));
        }
        if !text.is_empty() {
            body.rich(&text.join(" "), &marks, muted);
        }
    }

    /// The buttons under the page of `action`. None during a wait that the gamepad in the hands
    /// of the player stops.
    pub(super) fn editor_foot(
        &self,
        body: &mut Body<'_>,
        view: &OptionsView<'_>,
        action: UiAction,
    ) {
        body.list(0.0);
        match self.shown().waiting {
            Some(ControlKind::Gamepad) if view.input == InputKind::Gamepad => {}
            Some(_) => body.wide_button(&ButtonSpec::new(
                ids::CANCEL_WAIT,
                da_i18n::text("dialog-cancel"),
            )),
            None => {
                let reset = ButtonSpec {
                    disabled: view.table.is_default(action),
                    ..ButtonSpec::new(ids::RESET_ONE, da_i18n::text("options-reset"))
                };
                let done = ButtonSpec::new(ids::DONE, da_i18n::text("options-done"));
                body.buttons(&[reset, done.tone(Tone::Main)], CHOICE, Some(2));
            }
        }
    }

    /// The bar that tells the last move of a control and takes it back.
    pub(super) fn undo_bar(&self, body: &mut Body<'_>, view: &OptionsView<'_>) {
        let Some(moved) = self.logic.moved() else {
            return;
        };
        let kind = moved.chord.control.kind();
        let purpose = moved.action.purpose();
        let text = da_i18n::text_with(
            of_kind(kind, "options-moved-key", "options-moved-button"),
            &[
                ("control", mark_letter(0).as_str().into()),
                ("purpose", purpose.as_str().into()),
            ],
        );
        let mark = chord_mark(moved.chord, view.key_style, self.shown_family(view));
        body.list(0.0);
        body.result_bar(
            &text,
            &[mark],
            &ButtonSpec::new(ids::UNDO, da_i18n::text("options-undo")),
        );
    }

    /// The question over Options, in the middle of the window.
    pub(super) fn question(&self, view: &OptionsView<'_>, draw: &Ctx<'_>) -> Option<QuestionOut> {
        let question = self.logic.question()?;
        let layout = view.sheet.layout;
        let ctx = SheetCtx {
            layout,
            painter: view.sheet.painter,
            placement: DialogPlacement::Popup,
            focus: self.focus,
            hover: view.sheet.hover,
            continue_prompt: None,
            back_prompt: None,
            second_prompt: None,
            focus_look: view.sheet.focus_look,
            hologram: view.sheet.hologram,
        };
        let family = self.shown_family(view);
        let asked = asked(question, view.table, view.key_style, family);
        let frame = Sheet {
            width: QUESTION_WIDTH,
            padding: 24.0,
            middle: true,
            ..Sheet::new(ids::QUESTION, da_i18n::text("options-title"))
        };
        let slot = |height| {
            [Block::Slot {
                key: QUESTION_SLOT,
                height,
            }]
        };
        let first = sheet::build(&ctx, &frame, &slot(1.0));
        let place = first.slot(QUESTION_SLOT).unwrap_or_default();
        let mut measure = Body::new(draw_ctx(draw), place, 0.0, RectF::default());
        fill_question(&mut measure, &asked);
        let mut out = sheet::build(&ctx, &frame, &slot(measure.y / draw.s));
        let place = out.slot(QUESTION_SLOT).unwrap_or_default();
        let mut body = Body::new(draw_ctx(draw), place, place.y, out.panel);
        self.look(&mut body, view);
        body.z = 1003;
        fill_question(&mut body, &asked);
        out.items.append(&mut body.items);
        out.hits.append(&mut body.hits);
        let mut node = out
            .node
            .take()
            .unwrap_or_else(|| crate::a11y::A11yNode::new(ids::QUESTION, A11yRole::Dialog));
        node.children.append(&mut body.nodes);
        Some(QuestionOut {
            part: crate::Part {
                id: QUESTION_PART,
                bounds: window_bounds(layout),
                items: out.items,
            },
            hits: out.hits,
            node,
            order: body.order.iter().map(|place| place.id).collect(),
        })
    }

    /// The look of the controls of `body`.
    pub(super) fn look(&self, body: &mut Body<'_>, view: &OptionsView<'_>) {
        body.hologram = view.sheet.hologram;
        body.focus = self.focus;
        body.hover = view.sheet.hover;
        body.look = view.sheet.focus_look;
    }

    /// Does a press on a widget of the change of a control. `None`: `id` is not one.
    pub(super) fn press_control<C: BindingCore + ?Sized>(
        &mut self,
        core: &mut C,
        id: WidgetId,
    ) -> Option<OptionsInput> {
        let pads = self.pads.clone();
        let close = |close: bool| {
            if close {
                OptionsInput::Close
            } else {
                OptionsInput::Used
            }
        };
        match id {
            ids::BACK | ids::DONE => self.change(OptionsScreen::leave_editor),
            ids::ADD_KEY => self.change(|logic| logic.add(ControlKind::Keyboard, pads)),
            ids::ADD_PAD => self.change(|logic| logic.add(ControlKind::Gamepad, pads)),
            ids::RESET_ONE => {
                if let Some(action) = self.logic.editing() {
                    self.change(|logic| logic.ask(Question::Reset(action)));
                }
            }
            ids::RESET_ALL => self.change(|logic| logic.ask(Question::ResetAll)),
            ids::CANCEL_WAIT => self.change(|logic| logic.capture.stop()),
            ids::UNDO => {
                let action = self.logic.moved().map(|moved| moved.action);
                self.change(|logic| logic.undo(core));
                self.focus = action.map(row_id);
                self.reveal = true;
            }
            ids::QUESTION_CANCEL => {
                let keep = self.logic.question() == Some(Question::NoControls);
                self.change(OptionsScreen::dismiss);
                return Some(close(keep));
            }
            ids::QUESTION_OTHER => {
                if let Some(Question::Move { chord, .. }) = self.logic.question() {
                    self.change(|logic| {
                        logic.dismiss();
                        logic.add(chord.control.kind(), pads);
                    });
                }
            }
            ids::QUESTION_RED => {
                let question = self.logic.question();
                let closes = self.change(|logic| logic.agree(core));
                // The button that asked cannot be pressed now.
                match question {
                    Some(Question::Reset(_)) => self.focus = Some(ids::DONE),
                    Some(Question::ResetAll) => self.focus = Some(tab_id(self.logic.tab, true)),
                    _ => {}
                }
                return Some(close(closes));
            }
            id if is_row(id) => {
                let at = usize::try_from(id.0 - ids::ROW_FIRST).ok()?;
                let action = *UiAction::ALL.get(at)?;
                self.change(|logic| logic.edit(action));
            }
            _ => return self.press_chip(core, id),
        }
        Some(OptionsInput::Used)
    }

    /// Takes the control of the chip `id` from the action of the page.
    fn press_chip<C: BindingCore + ?Sized>(
        &mut self,
        core: &mut C,
        id: WidgetId,
    ) -> Option<OptionsInput> {
        let kind = match id.0 {
            ids::KEY_CHIP_FIRST..ids::PAD_CHIP_FIRST => ControlKind::Keyboard,
            ids::PAD_CHIP_FIRST..ids::QUESTION_FIRST => ControlKind::Gamepad,
            _ => return None,
        };
        let action = self.logic.editing()?;
        let at = usize::try_from(id.0 - first_chip(kind)).ok()?;
        let chord = core.binding_table().chords_of_kind(action, kind).nth(at)?;
        self.logic.remove(core, chord);
        self.focus = Some(add_id(kind));
        Some(OptionsInput::Used)
    }

    /// A direction while a wait or a question shows: the focus goes from answer to answer.
    /// False when none shows.
    pub(super) fn pad_answers(&mut self, direction: FocusDirection) -> bool {
        if self.logic.capture.is_capturing() {
            return true;
        }
        if self.logic.question().is_none() {
            return false;
        }
        let forward = matches!(direction, FocusDirection::Right | FocusDirection::Down);
        let at = self
            .order
            .iter()
            .position(|&id| Some(id) == self.focus)
            .unwrap_or(0);
        let next = if forward {
            (at + 1).min(self.order.len().saturating_sub(1))
        } else {
            at.saturating_sub(1)
        };
        self.focus = self.order.get(next).copied().or(self.focus);
        true
    }

    /// The bar that takes back a move is at the right of the rows: right goes to it, and left
    /// or up goes back to the row of the action.
    pub(super) fn focus_of_undo(&self, direction: FocusDirection) -> Option<WidgetId> {
        let moved = self.logic.moved().filter(|_| !self.covers_tabs())?;
        let focus = self.focus?;
        match direction {
            FocusDirection::Right => is_row(focus).then_some(ids::UNDO),
            FocusDirection::Left | FocusDirection::Up => {
                (focus == ids::UNDO).then(|| row_id(moved.action))
            }
            FocusDirection::Down => None,
        }
    }

    /// The focus of a build whose controls are `order`: a control that is gone gives the focus
    /// to the first useful one.
    pub(super) fn keep_focus(&mut self, order: &[WidgetId], tab: WidgetId) {
        if self.logic.capture.is_capturing() || self.focus.is_some_and(|id| order.contains(&id)) {
            return;
        }
        self.focus = Some(if self.logic.question().is_some() {
            ids::QUESTION_CANCEL
        } else if self.logic.editing().is_some() {
            ids::DONE
        } else {
            tab
        });
    }
}

/// The controls of `body`, which starts at `top` in the content of the scroll area.
pub(super) fn placed(body: &Body<'_>, top: f32) -> impl Iterator<Item = Focusable> {
    body.order.iter().map(move |place| Focusable {
        top: place.top + top,
        bottom: place.bottom + top,
        ..*place
    })
}

/// The controls that a change for the game never takes from the menus.
fn always_note(body: &mut Body<'_>, key_style: KeyStyle, family: PadFamily) {
    let original = |action: UiAction, kind| {
        let chords = action.default_chords();
        chords
            .into_iter()
            .find(|chord| chord.control.kind() == kind)
            .map(|chord| chord_mark(chord, key_style, family))
    };
    let enter = Chord::new(da_input::Control::Key(da_input::KeyCode::Enter));
    let marks: Vec<Mark> = [
        Some(chord_mark(enter, key_style, family)),
        original(UiAction::Options, ControlKind::Keyboard),
        original(UiAction::Interact, ControlKind::Gamepad),
        original(UiAction::CloseDialog, ControlKind::Gamepad),
    ]
    .into_iter()
    .flatten()
    .collect();
    let letters: Vec<String> = (0..4).map(mark_letter).collect();
    let text = da_i18n::text_with(
        "options-always-note",
        &[
            ("enter", letters[0].as_str().into()),
            ("escape", letters[1].as_str().into()),
            ("ok", letters[2].as_str().into()),
            ("back", letters[3].as_str().into()),
        ],
    );
    body.rich(&text, &marks, words(15.0, text_color::MUTED));
}

/// The words and the answers of a question.
struct Asked {
    title: String,
    text: String,
    marks: Vec<Mark>,
    red: &'static str,
    /// The answer between the red one and Cancel.
    other: Option<&'static str>,
    cancel: String,
}

fn asked(
    question: Question,
    table: &BindingTable,
    key_style: KeyStyle,
    family: PadFamily,
) -> Asked {
    let cancel = da_i18n::text("dialog-cancel").to_owned();
    match question {
        Question::Move { action, chord } => {
            let kind = chord.control.kind();
            let purposes: Vec<String> = table
                .rivals(action, chord)
                .into_iter()
                .map(UiAction::purpose)
                .collect();
            Asked {
                title: da_i18n::text_with(
                    "options-other-use",
                    &[("control", mark_letter(0).as_str().into())],
                ),
                text: da_i18n::text_with(
                    of_kind(kind, "options-other-use-key", "options-other-use-button"),
                    &[("purpose", listed(&purposes).as_str().into())],
                ),
                marks: vec![chord_mark(chord, key_style, family)],
                red: "options-move-here",
                other: Some(of_kind(
                    kind,
                    "options-another-key",
                    "options-another-button",
                )),
                cancel,
            }
        }
        Question::Reset(action) => {
            let mut marks: Vec<Mark> = Vec::new();
            for chord in action.default_chords() {
                let mark = chord_mark(chord, key_style, family);
                if marks.iter().all(|other| other.name != mark.name) {
                    marks.push(mark);
                }
            }
            let letters: Vec<String> = (0..marks.len()).map(mark_letter).collect();
            Asked {
                title: da_i18n::text("options-reset-question").to_owned(),
                text: da_i18n::text_with(
                    "options-reset-controls",
                    &[
                        ("count", marks.len().into()),
                        ("controls", listed(&letters).as_str().into()),
                    ],
                ),
                marks,
                red: "options-reset",
                other: None,
                cancel,
            }
        }
        Question::ResetAll => Asked {
            title: da_i18n::text("options-reset-all-question").to_owned(),
            text: da_i18n::text_with(
                "options-reset-all-note",
                &[("count", changed_actions(table).into())],
            ),
            marks: Vec::new(),
            red: "options-reset-all",
            other: None,
            cancel,
        },
        Question::NoControls => {
            let count = without_controls(table);
            let text = |id| da_i18n::text_with(id, &[("count", count.into())]);
            Asked {
                title: text("options-no-controls"),
                text: text("options-no-controls-note"),
                marks: Vec::new(),
                red: "options-reset-all",
                other: None,
                cancel: text("options-keep-controls"),
            }
        }
    }
}

fn fill_question(body: &mut Body<'_>, asked: &Asked) {
    body.list(14.0);
    let title = Ink {
        role: FontRole::UiStrong,
        ..words(20.0, text_color::LIGHT)
    };
    body.rich(&asked.title, &asked.marks, title);
    body.rich(&asked.text, &asked.marks, words(16.0, text_color::LIGHT));
    body.space(6.0);
    let red = ButtonSpec::new(ids::QUESTION_RED, da_i18n::text(asked.red)).tone(Tone::Danger);
    let cancel = ButtonSpec::new(ids::QUESTION_CANCEL, &asked.cancel);
    if asked.other.is_none() && body.width >= body.px(ANSWERS_IN_A_ROW) {
        body.buttons(&[cancel, red], CHOICE, Some(2));
        return;
    }
    let other = asked
        .other
        .map(|label| ButtonSpec::new(ids::QUESTION_OTHER, da_i18n::text(label)));
    for (index, answer) in [Some(red), other, Some(cancel)]
        .iter()
        .flatten()
        .enumerate()
    {
        if index == 1 {
            body.list(ANSWER_GAP);
            body.space(ANSWER_GAP);
        }
        body.wide_button(answer);
    }
}

/// The name of an action at the head of its page.
pub(super) fn head(body: &mut Body<'_>, action: UiAction) {
    body.page_head(ids::BACK, &action_label(&action.description()));
}
