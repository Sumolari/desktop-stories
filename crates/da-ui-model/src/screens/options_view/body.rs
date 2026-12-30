//! The drawing of the scroll area of Options: group labels, sliders, switches, rows of
//! buttons, the dashed note, the rows of the binding grid and the foot of the Controls tab.
//! Sizes come from the deleted `web/ui/screens/options/options.css` (commit `43f7f98`).
//!
//! The builder works in device px. `y` is the place in the content (0 is the top of the
//! content); `origin` is the device y of the content top on the screen (the top of the
//! scroll area less the scroll offset). The measure pass uses an empty `view`: it gives
//! the content height and no hit regions.

use crate::a11y::{A11yLive, A11yNode, A11yRole, A11yValue};
use crate::hit::HitRegion;
use crate::hud::Symbol;
use crate::hud::draw::{
    Ctx, LINE_HEIGHT_EM, Text, boxed, focus_ring, hit, inset, round_rect, shadow,
};
use crate::input::gamepad_ids::PadFamily;
use crate::pad_icon;
use crate::screens::sheet::BODY;
use crate::theme::{FontRole, danger, done, faded, gold, ink, panel, rgba, text as text_color};
use crate::{
    Dash, DrawItem, FontFamily, LineCap, LineJoin, Paint, PathCmd, PointF, RectF, Rgba, Shape,
    Stroke, TextStyle, WidgetId,
};

/// The space at the left and right sides of the content of a binding row (CSS px).
const ROW_SIDE: f32 = 10.0;
/// The width of the arrow at the end of a binding row (CSS px).
const CHEVRON: f32 = 9.0;
/// The space between two chips of a control (CSS px).
const CHIP_GAP: f32 = 10.0;
/// The width of the cross of a chip (CSS px).
const CROSS_WIDTH: f32 = 38.0;
/// The first of the characters that stand for the controls in a text of [`Body::rich`].
const FIRST_MARK: u32 = 0xE000;

/// The least width for the world seed and its Copy button in one row (CSS px).
const SEED_ROW: f32 = 400.0;

/// The opacity of a disabled control (`opacity: 0.45`).
const DISABLED: f32 = 0.45;

/// A widget that takes the focus, in content coordinates (device px).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focusable {
    pub id: WidgetId,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

/// The look of a row of buttons.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub font: f32,
    pub height: f32,
    pub pad_x: f32,
    pub radius: f32,
    pub role: FontRole,
    pub border: Rgba,
    pub gap: f32,
    /// The buttons of a row share the free width (`flex: 1 1 auto`).
    pub grow: bool,
}

/// `.options-choice`.
pub const CHOICE: Look = Look {
    font: 15.0,
    height: 44.0,
    pad_x: 12.0,
    radius: 10.0,
    role: FontRole::Button,
    border: panel::LINE,
    gap: 6.0,
    grow: false,
};

/// `.options-families .options-choice`.
pub const FAMILY: Look = Look {
    font: 13.0,
    height: 36.0,
    ..CHOICE
};

/// `.button.options-tool`: 12 px, padding 6 8, not in capitals.
pub const TOOL: Look = Look {
    font: 12.0,
    height: 28.0,
    pad_x: 8.0,
    radius: 8.0,
    role: FontRole::Ui,
    border: panel::LINE_STRONG,
    gap: 4.0,
    grow: false,
};

/// `.button.options-link`: 13 px, padding 8 10, the buttons grow.
/// A secondary button of a dialog (`sheet::Builder::button`): 16 px, 48 px high.
const DIALOG_BUTTON: Look = Look {
    font: 16.0,
    height: 48.0,
    pad_x: 18.0,
    radius: 12.0,
    gap: 10.0,
    ..LINK
};

pub const LINK: Look = Look {
    font: 13.0,
    height: 33.0,
    pad_x: 10.0,
    radius: 8.0,
    role: FontRole::Button,
    border: panel::LINE_STRONG,
    gap: 6.0,
    grow: true,
};

/// What a button does for the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    /// The usual next step: gold.
    Main,
    /// A change that the player can regret: red.
    Danger,
}

/// One button of a row.
#[derive(Clone, Copy, Debug)]
pub struct ButtonSpec<'a> {
    pub id: WidgetId,
    pub label: &'a str,
    /// The icon of this gamepad shows in place of the label.
    pub icon: Option<PadFamily>,
    /// `aria-pressed`: `None` for a plain button.
    pub pressed: Option<bool>,
    pub disabled: bool,
    pub description: Option<&'a str>,
    pub tone: Tone,
}

impl<'a> ButtonSpec<'a> {
    pub const fn new(id: WidgetId, label: &'a str) -> Self {
        Self {
            id,
            label,
            icon: None,
            pressed: None,
            disabled: false,
            description: None,
            tone: Tone::Plain,
        }
    }

    pub const fn tone(self, tone: Tone) -> Self {
        Self { tone, ..self }
    }
}

/// One slider row.
pub struct SliderSpec<'a> {
    pub id: WidgetId,
    pub label: &'a str,
    /// The place of the knob, 0 to 1.
    pub fraction: f32,
    pub shown: String,
    pub ends: Option<(&'a str, &'a str)>,
    /// The number of marks under the track (0: none).
    pub marks: usize,
    pub value: A11yValue,
}

/// A piece of a binding cell.
#[derive(Clone, Debug)]
pub enum Piece {
    Symbol(Symbol),
    Word(String, Rgba),
}

/// A control in a text: its symbols, and its name for the accessibility tree.
#[derive(Clone, Debug)]
pub struct Mark {
    pub pieces: Vec<Piece>,
    pub name: String,
}

/// The character that stands for the control `index` of the list of marks in a text of
/// [`Body::rich`]. No font of the app uses it.
pub fn mark_letter(index: usize) -> String {
    u32::try_from(index)
        .ok()
        .and_then(|index| char::from_u32(FIRST_MARK + index))
        .map_or_else(String::new, String::from)
}

/// The mark of the character `letter` ([`mark_letter`]).
fn mark_of(marks: &[Mark], letter: char) -> Option<&Mark> {
    let index = u32::from(letter).checked_sub(FIRST_MARK)?;
    marks.get(usize::try_from(index).ok()?)
}

/// The look of a text of [`Body::rich`].
#[derive(Clone, Copy, Debug)]
pub struct Ink {
    pub role: FontRole,
    pub css: f32,
    pub color: Rgba,
}

/// One control of an action on its page, or what comes after its controls.
#[derive(Clone, Debug)]
pub enum Chip<'a> {
    Control {
        id: WidgetId,
        mark: Mark,
        state: ChipState,
    },
    /// The dashed button that waits for a new control.
    Add { id: WidgetId, label: &'a str },
    /// The game waits for a control: the part of its time that is left, 0 to 1.
    Wait { label: &'a str, left: f32 },
    /// The action has no control.
    Empty(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipState {
    /// With a cross that takes the control from the action.
    Own,
    /// With no cross now: the game waits for a control.
    Still,
    /// The control always stays.
    Fixed,
    /// The new control, which has another use.
    Asked,
}

/// The two boxes of controls of a binding row.
#[derive(Clone, Debug)]
pub struct CellSpec {
    pub pieces: Vec<Piece>,
    pub conflict: bool,
}

/// One row of the binding grid: a button that opens the page of the action.
#[derive(Clone, Debug)]
pub struct RowSpec {
    pub id: WidgetId,
    pub name: String,
    /// What is wrong with the controls of the action.
    pub warning: Option<String>,
    pub cells: [CellSpec; 2],
}

/// The lines of the pieces of a cell.
struct CellLines {
    lines: Vec<Vec<usize>>,
    heights: Vec<f32>,
    height: f32,
}

/// The widths of the binding grid columns after the name, and the gap (CSS px).
#[derive(Clone, Copy, Debug)]
pub struct Columns {
    pub keyboard: f32,
    pub gamepad: f32,
    pub gap: f32,
}

pub struct Body<'c> {
    pub ctx: Ctx<'c>,
    pub left: f32,
    pub width: f32,
    pub origin: f32,
    pub view: RectF,
    pub y: f32,
    pub z: i32,
    pub focus: Option<WidgetId>,
    /// The control under the mouse: the hover look, unless it has the focus.
    pub hover: Option<WidgetId>,
    /// The rows are on a hologram ([`crate::hologram`]).
    pub hologram: bool,
    /// The focus look of tvOS in place of the focus ring.
    pub look: Option<crate::focus_look::FocusLook>,
    /// The color of the focus ring round the next control, when it has a fill of its own: the
    /// ring then has a gap.
    ring: Option<Rgba>,
    pub focus_base: u32,
    pub items: Vec<DrawItem>,
    pub hits: Vec<HitRegion>,
    pub nodes: Vec<A11yNode>,
    pub order: Vec<Focusable>,
    /// The track of each slider (device px, on the screen).
    pub tracks: Vec<(WidgetId, RectF)>,
    /// The gap before the next item of the list (CSS px).
    pending: Option<f32>,
    /// The gap between the items of the list now (CSS px).
    list_gap: f32,
    next_label: u64,
}

impl<'c> Body<'c> {
    pub fn new(ctx: Ctx<'c>, area: RectF, origin: f32, view: RectF) -> Self {
        Self {
            ctx,
            left: area.x,
            width: area.width,
            origin,
            view,
            y: 0.0,
            z: 1002,
            focus: None,
            hover: None,
            hologram: false,
            look: None,
            ring: None,
            focus_base: 0,
            items: Vec::new(),
            hits: Vec::new(),
            nodes: Vec::new(),
            order: Vec::new(),
            tracks: Vec::new(),
            pending: None,
            list_gap: 18.0,
            next_label: 0,
        }
    }

    /// `look` with the standard size of a button, the size of a dialog button
    /// ([`DIALOG_BUTTON`]): all buttons of Options read the same (the user, 2026-12-22).
    const fn sized(look: Look) -> Look {
        Look {
            font: DIALOG_BUTTON.font,
            height: DIALOG_BUTTON.height,
            pad_x: DIALOG_BUTTON.pad_x,
            radius: DIALOG_BUTTON.radius,
            gap: DIALOG_BUTTON.gap,
            ..look
        }
    }

    pub fn px(&self, css: f32) -> f32 {
        css * self.ctx.s
    }

    fn abs(&self, y: f32) -> f32 {
        self.origin + y
    }

    fn line(&self, css: f32) -> f32 {
        self.px(css) * LINE_HEIGHT_EM
    }

    fn right(&self) -> f32 {
        self.left + self.width
    }

    /// The start of a list item: the gap of the list after the first item.
    pub fn item(&mut self) {
        if let Some(gap) = self.pending {
            self.y += self.px(gap);
        }
        self.pending = Some(self.list_gap);
    }

    /// Adds `css` px to the content.
    pub fn space(&mut self, css: f32) {
        self.y += self.px(css);
    }

    /// A new list with `gap` CSS px between its items (`.options-list`: 18,
    /// `.options-controls`: 12): no gap before its first item.
    pub fn list(&mut self, gap: f32) {
        self.pending = None;
        self.list_gap = gap;
    }

    pub fn text(&mut self, x: f32, mid_y: f32, words: &str, role: FontRole, css: f32, color: Rgba) {
        let text = Text::new(&self.ctx, words, role, css, color);
        self.items.push(self.ctx.text(x, mid_y, text));
    }

    pub fn text_width(&self, words: &str, role: FontRole, css: f32) -> f32 {
        let text = Text::new(&self.ctx, words, role, css, Rgba::rgb(0, 0, 0));
        self.ctx.text_width(&text)
    }

    /// The words in lines of at most `width` device px.
    pub fn wrap(&self, words: &str, role: FontRole, css: f32, width: f32) -> Vec<String> {
        let style = self.ctx.style(role, css);
        wrap(&self.ctx, &role.case(words), &style, width)
    }

    fn label_id(&mut self) -> WidgetId {
        self.next_label += 1;
        WidgetId(super::ids::TEXT_FIRST + self.next_label)
    }

    /// A static text node.
    fn label_node(&mut self, words: &str, rect: RectF) {
        let id = self.label_id();
        self.nodes.push(
            A11yNode::new(id, A11yRole::Label)
                .with_name(words)
                .with_bounds(rect.round_out()),
        );
    }

    /// The hit region, the focus and the node of a control whose items start at `start`.
    pub fn control(
        &mut self,
        start: usize,
        id: WidgetId,
        rect: RectF,
        radius: f32,
        node: A11yNode,
    ) {
        if let Some(visible) = intersect(rect, self.view) {
            let index = self.focus_base + u32::try_from(self.order.len()).unwrap_or(0);
            self.hits.push(hit(id, visible, self.z, Some(index)));
        }
        self.order.push(Focusable {
            id,
            top: rect.y - self.origin,
            bottom: rect.y + rect.height - self.origin,
            left: rect.x,
            right: rect.x + rect.width,
        });
        if self.focus == Some(id) {
            if self.look.is_some() {
                let (scale, px) = (crate::focus_look::LIFT_SCALE, self.px(1.0));
                crate::focus_look::wrap(&mut self.items, start, rect, radius, scale, px);
            } else if let Some(ring) = self.ring {
                let px = self.px(1.0);
                crate::focus_look::mark_in(ring, &mut self.items, start, (rect, radius), None, px);
            } else {
                self.items.push(focus_ring(&self.ctx, rect, radius));
            }
        } else if self.hover == Some(id)
            && !matches!(node.role, A11yRole::Slider | A11yRole::Switch)
        {
            // A slider and a switch row show no hover look (the user, 2026-12-27): the knob
            // is the control.
            let px = self.px(1.0);
            self.items
                .extend(crate::focus_look::hover(rect, radius, px));
        }
        self.nodes.push(node.with_bounds(rect.round_out()));
    }

    /// `.options-group`: a small label in capitals; the next item is 10 px under it.
    pub fn group(&mut self, words: &str) {
        self.item();
        let h = self.line(13.0);
        let mid = self.abs(self.y) + h / 2.0;
        self.text(
            self.left,
            mid,
            words,
            FontRole::Label,
            13.0,
            text_color::MUTED,
        );
        let rect = RectF::new(self.left, self.abs(self.y), self.width, h);
        self.label_node(words, rect);
        self.y += h;
        self.pending = Some(10.0);
    }

    /// A label in capitals on the left and a muted note on the right
    /// (`.options-row-head` of Button symbols).
    pub fn group_with_note(&mut self, words: &str, note: &str) {
        self.group(words);
        let h = self.line(13.0);
        let mid = self.abs(self.y - h) + h / 2.0;
        let width = self.text_width(note, FontRole::Ui, 13.0);
        self.text(
            self.right() - width,
            mid,
            note,
            FontRole::Ui,
            13.0,
            text_color::MUTED,
        );
        let rect = RectF::new(self.right() - width, mid - h / 2.0, width, h);
        self.label_node(note, rect);
        self.pending = Some(8.0);
    }

    /// A slider row (`.options-slider`).
    pub fn slider(&mut self, spec: &SliderSpec<'_>) {
        self.item();
        let start = self.items.len();
        let head = self.line(15.0);
        let mid = self.abs(self.y) + head / 2.0;
        self.text(
            self.left,
            mid,
            spec.label,
            FontRole::Ui,
            15.0,
            text_color::LIGHT,
        );
        let width = self.text_width(&spec.shown, FontRole::UiBold, 15.0);
        self.text(
            self.right() - width,
            mid,
            &spec.shown,
            FontRole::UiBold,
            15.0,
            gold::LIGHT,
        );
        self.y += head + self.px(6.0);
        let track = RectF::new(self.left, self.abs(self.y), self.width, self.px(16.0));
        // The marks go under the slider, so that the knob covers them.
        if spec.marks > 0 {
            let from = self.left + self.px(7.0);
            let span = (self.width - self.px(14.0) - self.px(2.0)).max(0.0);
            let top = track.y + track.height - self.px(2.0);
            for mark in 0..spec.marks {
                let x = from + span * count(mark) / count(spec.marks.saturating_sub(1).max(1));
                self.items.push(DrawItem::Fill {
                    shape: round_rect(RectF::new(x, top, self.px(2.0), self.px(8.0)), self.px(1.0)),
                    paint: Paint::Solid(panel::LINE_DASHED),
                });
            }
        }
        slider(&mut self.items, &self.ctx, track, spec.fraction);
        let node = A11yNode::new(spec.id, A11yRole::Slider)
            .with_name(spec.label)
            .with_value(spec.value.clone());
        let mut node = node;
        node.focusable = true;
        self.control(start, spec.id, track, self.px(8.0), node);
        self.tracks.push((spec.id, track));
        self.y += self.px(16.0);
        if spec.marks > 0 {
            self.y += self.px(6.0);
        }
        if let Some((low, high)) = spec.ends {
            self.y += self.px(6.0);
            let h = self.line(13.0);
            let mid = self.abs(self.y) + h / 2.0;
            self.text(self.left, mid, low, FontRole::Ui, 13.0, text_color::MUTED);
            let width = self.text_width(high, FontRole::Ui, 13.0);
            self.text(
                self.right() - width,
                mid,
                high,
                FontRole::Ui,
                13.0,
                text_color::MUTED,
            );
            self.y += h;
        }
    }

    /// A switch row (`.options-switch`): the label in capitals, the track on the right.
    pub fn switch(&mut self, id: WidgetId, label: &str, on: bool, description: Option<&str>) {
        self.item();
        let start = self.items.len();
        let track_w = self.px(51.0);
        let track_h = self.px(31.0);
        let room = (self.width - track_w - self.px(12.0)).max(1.0);
        let lines = self.wrap(label, FontRole::Button, 15.0, room);
        let line_h = self.px(16.0);
        let text_h = line_h * count(lines.len());
        let row_h = self.px(44.0).max(text_h);
        let top = self.abs(self.y);
        let mut mid = top + (row_h - text_h) / 2.0 + line_h / 2.0;
        for words in &lines {
            self.text(
                self.left,
                mid,
                words,
                FontRole::Button,
                15.0,
                text_color::LIGHT,
            );
            mid += line_h;
        }
        let track = RectF::new(
            self.right() - track_w,
            top + (row_h - track_h) / 2.0,
            track_w,
            track_h,
        );
        let white = Rgba::rgb(0xFF, 0xFF, 0xFF);
        let (fill, border, knob_color) = match (self.hologram, on) {
            (false, true) => (gold::GOLD, None, white),
            (false, false) => (panel::LINE_STRONG, None, white),
            (true, true) => (gold::GOLD, None, crate::hologram::DARK),
            (true, false) => {
                let border = Some((self.px(1.0), panel::LINE_STRONG));
                (panel::P0, border, text_color::MUTED)
            }
        };
        let shape = boxed(track, self.px(16.0), Paint::Solid(fill), border);
        self.items.extend(shape);
        let knob = self.px(27.0);
        let x = track.x + self.px(if on { 22.0 } else { 2.0 });
        let knob_rect = RectF::new(x, track.y + self.px(2.0), knob, knob);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a knob size is small and not negative"
        )]
        let key = 0x0057_1C00_0000_u64 ^ knob as u64;
        self.items.push(shadow(
            key,
            Shape::Ellipse(knob_rect),
            self.px(2.0),
            self.px(4.0),
            rgba(0, 0, 0, 0.4),
        ));
        self.items.push(DrawItem::Fill {
            shape: Shape::Ellipse(knob_rect),
            paint: Paint::Solid(knob_color),
        });
        let mut node = A11yNode::new(id, A11yRole::Switch).with_name(label);
        node.toggled = Some(on);
        node.focusable = true;
        node.clickable = true;
        node.description = description.map(str::to_owned);
        let row = RectF::new(self.left, top, self.width, row_h);
        if self.focus == Some(id) && self.look.is_some() {
            // The row has no background of its own: a lifted row shows its shadow through
            // the gaps, and the light falls on the track.
            self.items.insert(
                start,
                DrawItem::Fill {
                    shape: round_rect(
                        RectF::new(
                            row.x - self.px(12.0),
                            row.y,
                            row.width + self.px(24.0),
                            row.height,
                        ),
                        self.px(8.0),
                    ),
                    paint: Paint::Solid(panel::P3),
                },
            );
        }
        self.control(start, id, row, self.px(8.0), node);
        self.y += row_h;
    }

    /// A set of choices `name` (A27): [`Self::buttons`] with a pressed state, in a radio group.
    pub fn choices(
        &mut self,
        name: &str,
        list: &[ButtonSpec<'_>],
        look: Look,
        columns: Option<usize>,
    ) {
        let first = self.nodes.len();
        let top = self.abs(self.y);
        self.buttons(list, look, columns);
        let bottom = self.abs(self.y);
        let children: Vec<A11yNode> = self.nodes.drain(first..).collect();
        let id = self.label_id();
        self.nodes.push(
            A11yNode::new(id, A11yRole::RadioGroup)
                .with_name(name)
                .with_bounds(RectF::new(self.left, top, self.width, bottom - top).round_out())
                .with_children(children),
        );
    }

    /// A row of buttons: in `columns` equal columns, or in rows that wrap.
    pub fn buttons(&mut self, list: &[ButtonSpec<'_>], look: Look, columns: Option<usize>) {
        let look = Self::sized(look);
        self.item();
        let gap = self.px(look.gap);
        let height = self.px(look.height);
        let widths: Vec<f32> = match columns {
            Some(columns) => {
                let columns = columns.max(1);
                let cell = (self.width - gap * count(columns - 1)) / count(columns);
                vec![cell; list.len()]
            }
            None => list
                .iter()
                .map(|button| {
                    let text = self.text_width(button.label, look.role, look.font);
                    (text + self.px(2.0 * look.pad_x + 2.0)).min(self.width)
                })
                .collect(),
        };
        let rows = flow(&widths, self.width, gap, columns);
        let mut top = self.abs(self.y);
        for (index, row) in rows.iter().enumerate() {
            if index > 0 {
                top += gap;
            }
            let used: f32 = row.iter().map(|&at| widths[at]).sum::<f32>()
                + gap * count(row.len().saturating_sub(1));
            let extra = if look.grow && columns.is_none() {
                (self.width - used).max(0.0) / count(row.len())
            } else {
                0.0
            };
            let mut x = self.left;
            for &at in row {
                let rect = RectF::new(x, top, widths[at] + extra, height);
                self.button(&list[at], rect, look);
                x += rect.width + gap;
            }
            top += height;
        }
        self.y = top - self.origin;
    }

    /// The number of equal columns for `list`: one row, or rows of four when the buttons get too
    /// narrow for a gamepad icon.
    pub fn icon_columns(&self, list: &[ButtonSpec<'_>], look: Look) -> usize {
        const LEAST_WIDTH: f32 = 56.0;
        let gaps = Self::sized(look).gap * count(list.len().saturating_sub(1));
        let one_row = LEAST_WIDTH * count(list.len()) + gaps;
        if self.width >= self.px(one_row) {
            list.len()
        } else {
            4
        }
    }

    /// One button at `rect`.
    pub fn button(&mut self, button: &ButtonSpec<'_>, rect: RectF, look: Look) {
        let look = Self::sized(look);
        let start = self.items.len();
        let alpha = if button.disabled { DISABLED } else { 1.0 };
        let pressed = button.pressed == Some(true);
        let (fill, border, ink) = match button.tone {
            Tone::Main => (gold::GOLD, gold::GOLD, panel::P0),
            Tone::Danger => (danger::FILL, danger::LINE, text_color::LIGHT),
            Tone::Plain if pressed => (panel::LINE, gold::GOLD, text_color::LIGHT),
            Tone::Plain => (panel::P1, look.border, text_color::LIGHT),
        };
        self.items.extend(boxed(
            rect,
            self.px(look.radius),
            Paint::Solid(faded(fill, alpha)),
            Some((self.px(1.0), faded(border, alpha))),
        ));
        let color = faded(ink, alpha);
        if let Some(family) = button.icon {
            let (width, height) = (self.px(pad_icon::WIDTH), self.px(pad_icon::HEIGHT));
            let center = rect.center();
            let place = RectF::new(
                center.x - width / 2.0,
                center.y - height / 2.0,
                width,
                height,
            );
            self.items.extend(pad_icon::items(family, place, color));
        } else {
            let width = self.text_width(button.label, look.role, look.font);
            let x = rect.x + (rect.width - width).max(0.0) / 2.0;
            let text =
                Text::new(&self.ctx, button.label, look.role, look.font, color).max(rect.width);
            self.items.push(self.ctx.text(x, rect.center().y, text));
        }
        // A button with a pressed state is one choice of a set (A27).
        let role = if button.pressed.is_some() {
            A11yRole::Radio
        } else {
            A11yRole::Button
        };
        let mut node = A11yNode::new(button.id, role).with_name(button.label);
        node.toggled = button.pressed;
        node.disabled = button.disabled;
        node.focusable = !button.disabled;
        node.clickable = !button.disabled;
        node.description = button.description.map(str::to_owned);
        if button.disabled {
            self.nodes.push(node.with_bounds(rect.round_out()));
        } else {
            self.ring = match button.tone {
                Tone::Plain => None,
                Tone::Main => Some(gold::LIGHT),
                Tone::Danger => Some(danger::RING),
            };
            self.control(start, button.id, rect, self.px(look.radius), node);
            self.ring = None;
        }
    }

    /// `.options-debug-note`: a dashed box with a text of 14 px.
    pub fn note(&mut self, words: &str) {
        self.item();
        let pad_x = self.px(12.0);
        let pad_y = self.px(10.0);
        let lines = self.wrap(words, FontRole::Ui, 14.0, self.width - 2.0 * pad_x);
        let line_h = self.px(14.0 * 1.45);
        let height = 2.0 * pad_y + line_h * count(lines.len());
        let rect = RectF::new(self.left, self.abs(self.y), self.width, height);
        let half = self.px(0.5);
        self.items.push(DrawItem::Stroke {
            shape: round_rect(inset(rect, half), self.px(10.0) - half),
            stroke: Stroke {
                dash: Some(Dash {
                    on: self.px(3.0),
                    off: self.px(3.0),
                    offset: 0.0,
                }),
                ..Stroke::new(self.px(1.0), Paint::Solid(panel::LINE_DASHED))
            },
        });
        let mut mid = rect.y + pad_y + line_h / 2.0;
        for line in &lines {
            self.text(rect.x + pad_x, mid, line, FontRole::Ui, 14.0, BODY);
            mid += line_h;
        }
        self.label_node(words, rect);
        self.y += height;
    }

    /// The world seed in a read-only field: the seed field of New game in monospaced digits,
    /// with a dashed line and no fill. The `copy` button (if any) is beside it, as tall.
    /// After a copy (`copied`), the button shows a check and "Seed copied" in green.
    pub fn seed_field(&mut self, seed: &str, copy: Option<&ButtonSpec<'_>>, copied: bool) {
        self.item();
        let height = self.px(DIALOG_BUTTON.height);
        let gap = self.px(CHOICE.gap * 2.0);
        // In a narrow window the button has its own row below the field.
        let stacked = copy.is_some() && self.width < self.px(SEED_ROW);
        // The button keeps the width of "✓ Seed copied" (a 20 px check and the words), its
        // label after a copy, so the row does not move.
        let button_w = copy.map_or(0.0, |button| {
            let label = self.text_width(button.label, CHOICE.role, CHOICE.font);
            let copied = self.text_width(
                da_i18n::text("options-seed-copied"),
                CHOICE.role,
                CHOICE.font,
            ) + self.px(20.0);
            (label.max(copied) + self.px(2.0 * 20.0 + 2.0)).min(self.width / 2.0)
        });
        let field_w = if copy.is_none() || stacked {
            self.width
        } else {
            self.width - button_w - gap
        };
        let rect = RectF::new(self.left, self.abs(self.y), field_w, height);
        let half = self.px(0.5);
        self.items.push(DrawItem::Stroke {
            shape: round_rect(inset(rect, half), self.px(12.0) - half),
            stroke: Stroke {
                dash: Some(Dash {
                    on: self.px(4.0),
                    off: self.px(3.0),
                    offset: 0.0,
                }),
                ..Stroke::new(self.px(1.0), Paint::Solid(panel::LINE_DASHED))
            },
        });
        // Each digit in the middle of its own slot; the slots share the width of the field.
        let pad = self.px(16.0);
        let slot = (field_w - 2.0 * pad) / count(seed.len().max(1));
        for (index, digit) in seed.char_indices() {
            let base = Text::new(
                &self.ctx,
                &seed[index..index + digit.len_utf8()],
                FontRole::Ui,
                20.0,
                text_color::LIGHT,
            );
            let digit = Text {
                style: TextStyle {
                    family: FontFamily::Mono,
                    weight: 600,
                    ..base.style
                },
                ..base
            };
            let width = self.ctx.text_width(&digit);
            let x = rect.x + pad + slot * count(index) + (slot - width) / 2.0;
            self.items.push(self.ctx.text(x, rect.center().y, digit));
        }
        self.label_node(
            &da_i18n::text_with("options-seed-of-world", &[("seed", seed.into())]),
            rect,
        );
        if let Some(button) = copy {
            let at = if stacked {
                RectF::new(rect.x, rect.y + height + gap, self.width, height)
            } else {
                RectF::new(rect.x + field_w + gap, rect.y, button_w, height)
            };
            if copied {
                self.copied_button(button.id, at);
            } else {
                self.button(button, at, CHOICE);
            }
        }
        self.y += if stacked { 2.0 * height + gap } else { height };
    }

    /// The Copy seed button after a copy: a check and "Seed copied" in green. Screen readers
    /// read the new name.
    fn copied_button(&mut self, id: WidgetId, rect: RectF) {
        let start = self.items.len();
        let words = da_i18n::text("options-seed-copied");
        self.items.extend(boxed(
            rect,
            self.px(CHOICE.radius),
            Paint::Solid(done::FILL),
            Some((self.px(1.0), done::LINE)),
        ));
        let check_w = self.px(14.0);
        let space = self.px(6.0);
        let width = check_w + space + self.text_width(words, CHOICE.role, CHOICE.font);
        let x = rect.x + (rect.width - width).max(0.0) / 2.0;
        let y = rect.center().y;
        let p = |dx: f32, dy: f32| PointF::new(x + self.px(dx), y + self.px(dy));
        self.items.push(DrawItem::Stroke {
            shape: Shape::Path(vec![
                PathCmd::MoveTo(p(1.0, 0.5)),
                PathCmd::LineTo(p(5.0, 4.5)),
                PathCmd::LineTo(p(13.0, -4.5)),
            ]),
            stroke: Stroke {
                cap: LineCap::Round,
                join: LineJoin::Round,
                ..Stroke::new(self.px(2.0), Paint::Solid(done::TEXT))
            },
        });
        let text = Text::new(&self.ctx, words, CHOICE.role, CHOICE.font, done::TEXT);
        self.items.push(self.ctx.text(x + check_w + space, y, text));
        let mut node = A11yNode::new(id, A11yRole::Button).with_name(words);
        node.live = Some(A11yLive::Polite);
        node.focusable = true;
        node.clickable = true;
        self.control(start, id, rect, self.px(CHOICE.radius), node);
    }

    /// A muted text (`.muted-text`), wrapped.
    pub fn muted(&mut self, words: &str) {
        self.item();
        let lines = self.wrap(words, FontRole::Ui, 13.0, self.width);
        let line_h = self.line(13.0);
        let top = self.abs(self.y);
        let mut mid = top + line_h / 2.0;
        for line in &lines {
            self.text(self.left, mid, line, FontRole::Ui, 13.0, text_color::MUTED);
            mid += line_h;
        }
        let rect = RectF::new(self.left, top, self.width, line_h * count(lines.len()));
        self.label_node(words, rect);
        self.y += rect.height;
    }

    /// A muted text that explains the row above it.
    pub fn explain(&mut self, words: &str) {
        self.pending = Some(2.0);
        self.muted(words);
    }

    /// A label on the left and a button on the right.
    pub fn action_row(&mut self, label: &str, button: &ButtonSpec<'_>) {
        self.item();
        let look = Self::sized(CHOICE);
        let height = self.px(look.height);
        let width = self.text_width(button.label, look.role, look.font) + self.px(2.0 * 20.0);
        let rect = RectF::new(self.right() - width, self.abs(self.y), width, height);
        self.text(
            self.left,
            rect.center().y,
            label,
            FontRole::Button,
            15.0,
            text_color::LIGHT,
        );
        self.button(button, rect, CHOICE);
        self.y += height + self.px(6.0);
    }

    /// The columns for the width of the content, and the width of the names. In a narrow window
    /// the names have no column (`None`): each name is over its controls, and the two columns
    /// of controls grow equally to fill the row.
    fn grid(&self, columns: Columns) -> (Columns, Option<f32>) {
        const LEAST_NAME: f32 = 150.0;
        let free = self.width / self.ctx.s
            - 2.0 * ROW_SIDE
            - CHEVRON
            - columns.keyboard
            - columns.gamepad
            - 2.0 * columns.gap;
        let names = free - columns.gap;
        if names >= LEAST_NAME {
            return (columns, Some(self.px(names)));
        }
        let wide = Columns {
            keyboard: columns.keyboard + free / 2.0,
            gamepad: columns.gamepad + free / 2.0,
            ..columns
        };
        (wide, None)
    }

    /// The names of the actions are over their controls.
    pub fn is_narrow(&self, columns: Columns) -> bool {
        self.grid(columns).1.is_none()
    }

    /// The head of the binding grid (`.options-grid-head`).
    pub fn grid_head(&mut self, columns: Columns) {
        self.item();
        let h = self.line(13.0);
        let mid = self.abs(self.y) + h / 2.0;
        let (columns, names) = self.grid(columns);
        let mut x = self.left + self.px(ROW_SIDE);
        if let Some(names) = names {
            self.text(
                x,
                mid,
                da_i18n::text("options-column-action"),
                FontRole::Label,
                13.0,
                text_color::MUTED,
            );
            x += names + self.px(columns.gap);
        }
        for (words, column) in [
            (da_i18n::text("options-column-keyboard"), columns.keyboard),
            (da_i18n::text("options-column-gamepad"), columns.gamepad),
        ] {
            let width = self.text_width(words, FontRole::Label, 13.0);
            let column = self.px(column);
            self.text(
                x + (column - width) / 2.0,
                mid,
                words,
                FontRole::Label,
                13.0,
                text_color::MUTED,
            );
            x += column + self.px(columns.gap);
        }
        self.y += h + self.px(4.0);
        self.pending = Some(0.0);
    }

    /// One row of the binding grid: the name of the action, its keys, its buttons and an arrow.
    pub fn binding_row(&mut self, row: &RowSpec, columns: Columns) {
        self.item();
        self.pending = Some(0.0);
        let start = self.items.len();
        let (columns, names) = self.grid(columns);
        let widths = [self.px(columns.keyboard), self.px(columns.gamepad)];
        let gap = self.px(columns.gap);
        let left = self.left + self.px(ROW_SIDE);
        let name_w = names.unwrap_or(widths[0] + gap + widths[1]);
        let name_lines = self.wrap(&row.name, FontRole::Ui, 15.0, name_w);
        let warning_lines = row.warning.as_deref().map_or_else(Vec::new, |words| {
            self.wrap(words, FontRole::Ui, 13.0, name_w)
        });
        let (name_line, warning_line) = (self.px(15.0 * 1.25), self.px(13.0 * 1.25));
        let mut name_h = name_line * count(name_lines.len());
        if !warning_lines.is_empty() {
            name_h += self.px(2.0) + warning_line * count(warning_lines.len());
        }
        let layouts: Vec<CellLines> = row
            .cells
            .iter()
            .zip(widths)
            .map(|(cell, width)| self.cell_layout(&cell.pieces, width - self.px(14.0)))
            .collect();
        let cell_h: Vec<f32> = layouts
            .iter()
            .map(|lines| (lines.height + self.px(8.0)).max(self.px(38.0)))
            .collect();
        let tallest_cell = cell_h.iter().copied().fold(0.0, f32::max);
        let top = self.abs(self.y);
        let pad = self.px(8.0);
        let (inner, name_top, mid) = if names.is_some() {
            let inner = name_h.max(tallest_cell);
            let mid = top + pad + inner / 2.0;
            (inner, mid - name_h / 2.0, mid)
        } else {
            let under_name = name_h + self.px(6.0);
            let mid = top + pad + under_name + tallest_cell / 2.0;
            (under_name + tallest_cell, top + pad, mid)
        };
        let height = inner + 2.0 * pad;
        let rect = RectF::new(self.left, top, self.width, height);
        if self.focus == Some(row.id) {
            self.items.push(DrawItem::Fill {
                shape: round_rect(rect, self.px(CHOICE.radius)),
                paint: Paint::Solid(panel::LINE),
            });
        }
        let mut y = name_top + name_line / 2.0;
        for line in &name_lines {
            self.text(left, y, line, FontRole::Ui, 15.0, text_color::LIGHT);
            y += name_line;
        }
        y += self.px(2.0) - name_line / 2.0 + warning_line / 2.0;
        for line in &warning_lines {
            self.text(left, y, line, FontRole::Ui, 13.0, ink::NO_ENTRY);
            y += warning_line;
        }
        let mut x = left + names.map_or(0.0, |names| names + gap);
        for (index, cell) in row.cells.iter().enumerate() {
            let rect = RectF::new(x, mid - cell_h[index] / 2.0, widths[index], cell_h[index]);
            self.cell(cell, rect, &layouts[index]);
            x += widths[index] + gap;
        }
        let half = self.px(CHEVRON / 2.0);
        let arrow = PointF::new(
            rect.x + rect.width - self.px(ROW_SIDE) - half,
            rect.center().y,
        );
        self.chevron(arrow, half, text_color::MUTED);
        let line = RectF::new(
            self.left,
            top + height - self.px(1.0),
            self.width,
            self.px(1.0),
        );
        let mut node = A11yNode::new(row.id, A11yRole::Button).with_name(row.name.clone());
        node.focusable = true;
        node.clickable = true;
        node.description.clone_from(&row.warning);
        self.control(start, row.id, rect, self.px(CHOICE.radius), node);
        if self.focus != Some(row.id) {
            self.items.push(DrawItem::Fill {
                shape: Shape::Rect(line),
                paint: Paint::Solid(panel::LINE),
            });
        }
        self.y += height;
    }

    /// An arrow to the right, or to the left with a negative `half` width, around `center`.
    fn chevron(&mut self, center: PointF, half: f32, color: Rgba) {
        let (x, y) = (half * 0.6, half.abs() * 1.3);
        let points = [
            PathCmd::MoveTo(PointF::new(center.x - x, center.y - y)),
            PathCmd::LineTo(PointF::new(center.x + x, center.y)),
            PathCmd::LineTo(PointF::new(center.x - x, center.y + y)),
        ];
        self.line_drawing(points.into(), color);
    }

    fn line_drawing(&mut self, path: Vec<PathCmd>, color: Rgba) {
        self.items.push(DrawItem::Stroke {
            shape: Shape::Path(path),
            stroke: Stroke {
                cap: LineCap::Round,
                join: LineJoin::Round,
                ..Stroke::new(self.px(1.8), Paint::Solid(color))
            },
        });
    }

    /// The head of the page of an action: the button that goes back to the list, and the name.
    pub fn page_head(&mut self, back: WidgetId, name: &str) {
        let start = self.items.len();
        let side = self.px(42.0);
        let top = self.abs(self.y);
        let rect = RectF::new(self.left, top, side, side);
        let radius = if self.hologram {
            self.px(crate::hologram::RADIUS)
        } else {
            side / 2.0
        };
        let border = Some((self.px(1.0), panel::LINE_STRONG));
        self.items
            .extend(boxed(rect, radius, Paint::Solid(panel::P3), border));
        let half = -self.px(6.0);
        self.chevron(rect.center(), half, text_color::LIGHT);
        let mut node =
            A11yNode::new(back, A11yRole::Button).with_name(da_i18n::text("common-back"));
        node.focusable = true;
        node.clickable = true;
        self.control(start, back, rect, radius, node);
        let x = rect.x + side + self.px(14.0);
        let ink = Ink {
            role: FontRole::UiStrong,
            css: 20.0,
            color: text_color::LIGHT,
        };
        let width = self.right() - x;
        let height = self.rich_height(name, &[], ink, width);
        self.y += (side - height).max(0.0) / 2.0;
        self.rich_at(name, &[], ink, x, width);
        self.y = self.y.max(top - self.origin + side);
    }

    /// The controls of an action, in rows that wrap.
    pub fn chips(&mut self, list: &[Chip<'_>]) {
        self.item();
        let gap = self.px(CHIP_GAP);
        let height = self.px(DIALOG_BUTTON.height);
        let widths: Vec<f32> = list
            .iter()
            .map(|chip| self.chip_width(chip).min(self.width))
            .collect();
        let mut top = self.abs(self.y);
        for (index, row) in flow(&widths, self.width, gap, None).iter().enumerate() {
            if index > 0 {
                top += height + gap;
            }
            let mut x = self.left;
            for &at in row {
                self.chip(&list[at], RectF::new(x, top, widths[at], height));
                x += widths[at] + gap;
            }
        }
        self.y = top + height - self.origin;
    }

    fn pieces_width(&self, pieces: &[Piece]) -> f32 {
        let widths = pieces.iter().map(|piece| self.piece_size(piece).0);
        widths.sum::<f32>() + self.px(3.0) * count(pieces.len().saturating_sub(1))
    }

    fn chip_width(&self, chip: &Chip<'_>) -> f32 {
        let words = |label: &str, side: f32| {
            self.text_width(label, FontRole::Ui, 16.0) + self.px(2.0 * side)
        };
        match chip {
            Chip::Control { mark, state, .. } => {
                let pieces = self.pieces_width(&mark.pieces);
                let end = match state {
                    ChipState::Own | ChipState::Still | ChipState::Asked => {
                        self.px(4.0 + CROSS_WIDTH)
                    }
                    ChipState::Fixed => {
                        let always = da_i18n::text("options-always");
                        self.text_width(always, FontRole::Ui, 14.0) + self.px(10.0 + 14.0)
                    }
                };
                self.px(14.0) + pieces + end
            }
            Chip::Add { label, .. } => words(label, 16.0) + self.px(20.0),
            Chip::Wait { label, .. } => words(label, 18.0),
            Chip::Empty(label) => words(label, 4.0),
        }
    }

    fn chip(&mut self, chip: &Chip<'_>, rect: RectF) {
        let start = self.items.len();
        let radius = self.px(CHOICE.radius);
        let mid = rect.center().y;
        match chip {
            Chip::Control { id, mark, state } => self.control_chip(*id, mark, *state, rect),
            Chip::Add { id, label } => {
                let half = self.px(0.5);
                self.items.push(DrawItem::Fill {
                    shape: round_rect(rect, radius),
                    paint: Paint::Solid(Rgba { a: 0, ..panel::P2 }),
                });
                self.items.push(DrawItem::Stroke {
                    shape: round_rect(inset(rect, half), radius - half),
                    stroke: Stroke {
                        dash: Some(Dash {
                            on: self.px(4.0),
                            off: self.px(3.0),
                            offset: 0.0,
                        }),
                        ..Stroke::new(self.px(1.0), Paint::Solid(panel::LINE_DASHED))
                    },
                });
                let (x, arm) = (rect.x + self.px(16.0 + 6.0), self.px(5.0));
                let plus = vec![
                    PathCmd::MoveTo(PointF::new(x - arm, mid)),
                    PathCmd::LineTo(PointF::new(x + arm, mid)),
                    PathCmd::MoveTo(PointF::new(x, mid - arm)),
                    PathCmd::LineTo(PointF::new(x, mid + arm)),
                ];
                self.line_drawing(plus, text_color::LIGHT);
                let x = x + self.px(14.0);
                self.label(x, mid, label, 16.0, text_color::LIGHT);
                let mut node = A11yNode::new(*id, A11yRole::Button).with_name(*label);
                node.focusable = true;
                node.clickable = true;
                self.control(start, *id, rect, radius, node);
            }
            Chip::Wait { label, left } => {
                let border = Some((self.px(2.0), gold::GOLD));
                let fill = Paint::Solid(panel::LINE);
                self.items.extend(boxed(rect, radius, fill, border));
                self.items
                    .push(DrawItem::PushClip(round_rect(rect, radius)));
                let high = self.px(4.0);
                let line = RectF::new(rect.x, rect.y + rect.height - high, rect.width * left, high);
                self.items.push(DrawItem::Fill {
                    shape: Shape::Rect(line),
                    paint: Paint::Solid(gold::GOLD),
                });
                self.items.push(DrawItem::PopClip);
                self.label(rect.x + self.px(18.0), mid, label, 16.0, gold::LIGHT);
                self.label_node(label, rect);
            }
            Chip::Empty(label) => {
                self.label(rect.x + self.px(4.0), mid, label, 16.0, ink::NO_ENTRY);
                self.label_node(label, rect);
            }
        }
    }

    /// The box of one control: a press on its cross takes it from the action.
    fn control_chip(&mut self, id: WidgetId, mark: &Mark, state: ChipState, rect: RectF) {
        let start = self.items.len();
        let radius = self.px(CHOICE.radius);
        let mid = rect.center().y;
        let color = match state {
            ChipState::Asked => ink::NO_ENTRY,
            ChipState::Fixed => panel::LINE,
            ChipState::Own | ChipState::Still => panel::LINE_STRONG,
        };
        let border = Some((self.px(1.0), color));
        let fill = Paint::Solid(panel::P1);
        self.items.extend(boxed(rect, radius, fill, border));
        let end = self.pieces(&mark.pieces, rect.x + self.px(14.0), mid);
        if state == ChipState::Fixed {
            let always = da_i18n::text("options-always");
            self.label(end + self.px(10.0), mid, always, 14.0, text_color::MUTED);
            self.label_node(&format!("{}: {always}", mark.name), rect);
            return;
        }
        let cross_w = self.px(CROSS_WIDTH);
        let x = rect.x + rect.width - cross_w / 2.0;
        let arm = self.px(4.5);
        let cross = vec![
            PathCmd::MoveTo(PointF::new(x - arm, mid - arm)),
            PathCmd::LineTo(PointF::new(x + arm, mid + arm)),
            PathCmd::MoveTo(PointF::new(x + arm, mid - arm)),
            PathCmd::LineTo(PointF::new(x - arm, mid + arm)),
        ];
        self.line_drawing(cross, text_color::MUTED);
        if state != ChipState::Own {
            self.label_node(&mark.name, rect);
            return;
        }
        let name = da_i18n::text_with(
            "options-remove-control",
            &[("control", mark.name.as_str().into())],
        );
        let mut node = A11yNode::new(id, A11yRole::Button).with_name(name);
        node.focusable = true;
        node.clickable = true;
        let hits = self.hits.len();
        self.control(start, id, rect, radius, node);
        // Only the cross takes a click: a click on the key itself changes nothing.
        let cross = RectF::new(rect.x + rect.width - cross_w, rect.y, cross_w, rect.height);
        if let Some(region) = self.hits.get_mut(hits)
            && let Some(visible) = intersect(cross, self.view)
        {
            *region = hit(id, visible, self.z, None);
        }
    }

    /// Words with the middle of their capitals at `mid`.
    fn label(&mut self, x: f32, mid: f32, words: &str, css: f32, color: Rgba) {
        let text = Text::new(&self.ctx, words, FontRole::Ui, css, color);
        self.items.push(self.ctx.caps_text(x, mid, text));
    }

    /// Draws `pieces` from `x` in one line; gives their end.
    fn pieces(&mut self, pieces: &[Piece], x: f32, mid: f32) -> f32 {
        let gap = self.px(3.0);
        let mut x = x;
        for piece in pieces {
            let (w, h) = self.piece_size(piece);
            match piece {
                Piece::Symbol(symbol) => {
                    let items = self.ctx.symbol(symbol, RectF::new(x, mid - h / 2.0, w, h));
                    self.items.extend(items);
                }
                Piece::Word(words, color) => {
                    self.text(x + self.px(2.0), mid, words, FontRole::Ui, 13.0, *color);
                }
            }
            x += w + gap;
        }
        x - gap
    }

    /// A text with the symbols of `marks` in the places of their characters
    /// ([`mark_letter`]), wrapped.
    pub fn rich(&mut self, words: &str, marks: &[Mark], ink: Ink) {
        self.item();
        self.rich_at(words, marks, ink, self.left, self.width);
    }

    /// The words of `words` in lines, each word with its width and the marks in it.
    fn rich_lines<'w>(
        &self,
        words: &'w str,
        marks: &[Mark],
        ink: Ink,
        width: f32,
    ) -> Vec<Vec<(&'w str, f32)>> {
        let words: Vec<(&str, f32)> = words
            .split_whitespace()
            .map(|word| (word, self.rich_width(word, marks, ink)))
            .collect();
        let widths: Vec<f32> = words.iter().map(|&(_, width)| width).collect();
        flow(&widths, width, self.space_width(ink), None)
            .into_iter()
            .map(|line| line.into_iter().map(|at| words[at]).collect())
            .collect()
    }

    fn space_width(&self, ink: Ink) -> f32 {
        self.text_width("n n", ink.role, ink.css) - self.text_width("nn", ink.role, ink.css)
    }

    fn rich_width(&self, word: &str, marks: &[Mark], ink: Ink) -> f32 {
        rich_parts(word, marks)
            .map(|part| match part {
                Ok(mark) => self.pieces_width(&mark.pieces),
                Err(text) => self.text_width(text, ink.role, ink.css),
            })
            .sum()
    }

    fn rich_line_height(&self, line: &[(&str, f32)], marks: &[Mark], ink: Ink) -> f32 {
        let symbols = line
            .iter()
            .flat_map(|(word, _)| rich_parts(word, marks))
            .filter_map(Result::ok)
            .flat_map(|mark| &mark.pieces)
            .map(|piece| self.piece_size(piece).1 + self.px(6.0));
        symbols.fold(self.px(ink.css * 1.4), f32::max)
    }

    pub fn rich_height(&self, words: &str, marks: &[Mark], ink: Ink, width: f32) -> f32 {
        self.rich_lines(words, marks, ink, width)
            .iter()
            .map(|line| self.rich_line_height(line, marks, ink))
            .sum()
    }

    fn rich_at(&mut self, words: &str, marks: &[Mark], ink: Ink, left: f32, width: f32) {
        let space = self.space_width(ink);
        let first = self.y;
        for line in self.rich_lines(words, marks, ink, width) {
            let height = self.rich_line_height(&line, marks, ink);
            let mid = self.abs(self.y) + height / 2.0;
            let mut x = left;
            // The words between two symbols are one text, as in a line with no symbol.
            let mut run = String::new();
            let mut run_x = x;
            for (index, (word, word_w)) in line.iter().enumerate() {
                if index > 0 {
                    x += space;
                    run.push(' ');
                }
                let mut at = x;
                for part in rich_parts(word, marks) {
                    match part {
                        Ok(mark) => {
                            self.run(&mut run, run_x, mid, ink);
                            at = self.pieces(&mark.pieces, at, mid);
                            run_x = at;
                        }
                        Err(text) => {
                            run.push_str(text);
                            at += self.text_width(text, ink.role, ink.css);
                        }
                    }
                }
                x += word_w;
            }
            self.run(&mut run, run_x, mid, ink);
            self.y += height;
        }
        let spoken: String = words
            .chars()
            .map(|letter| {
                mark_of(marks, letter).map_or_else(|| letter.to_string(), |mark| mark.name.clone())
            })
            .collect();
        let rect = RectF::new(left, self.abs(first), width, self.y - first);
        self.label_node(&spoken, rect);
    }

    /// Draws the words of `run` from `x` and makes it empty. Its first space only moves it.
    fn run(&mut self, run: &mut String, x: f32, mid: f32, ink: Ink) {
        let words = run.trim_start();
        if !words.is_empty() {
            let moved = if words.len() < run.len() {
                self.space_width(ink)
            } else {
                0.0
            };
            let text = Text::new(&self.ctx, words, ink.role, ink.css, ink.color);
            self.items.push(self.ctx.caps_text(x + moved, mid, text));
        }
        run.clear();
    }

    /// A text in a box with a line all round it: it tells why something here cannot be done.
    pub fn boxed_text(&mut self, words: &str) {
        self.item();
        let (pad_x, pad_y) = (self.px(16.0), self.px(12.0));
        let ink = Ink {
            role: FontRole::Ui,
            css: 15.0,
            color: text_color::LIGHT,
        };
        let width = self.width - 2.0 * pad_x;
        let height = self.rich_height(words, &[], ink, width) + 2.0 * pad_y;
        let rect = RectF::new(self.left, self.abs(self.y), self.width, height);
        self.items.extend(boxed(
            rect,
            self.px(CHOICE.radius),
            Paint::Solid(panel::P1),
            Some((self.px(1.0), panel::LINE_STRONG)),
        ));
        self.y += pad_y;
        self.rich_at(words, &[], ink, rect.x + pad_x, width);
        self.y += pad_y;
    }

    /// A bar that tells what changed, with a button at its end.
    pub fn result_bar(&mut self, words: &str, marks: &[Mark], button: &ButtonSpec<'_>) {
        let pad = self.px(8.0);
        let look = Self::sized(CHOICE);
        let button_h = self.px(look.height);
        let button_w = self.text_width(button.label, look.role, look.font) + self.px(2.0 * 18.0);
        let ink = Ink {
            role: FontRole::Ui,
            css: 15.0,
            color: text_color::LIGHT,
        };
        let left = self.left + self.px(16.0);
        let width = self.right() - pad - button_w - self.px(12.0) - left;
        let text_h = self.rich_height(words, marks, ink, width);
        let height = text_h.max(button_h) + 2.0 * pad;
        let rect = RectF::new(self.left, self.abs(self.y), self.width, height);
        self.items.extend(boxed(
            rect,
            self.px(CHOICE.radius),
            Paint::Solid(panel::P1),
            Some((self.px(1.0), panel::LINE_STRONG)),
        ));
        let mid = rect.center().y;
        self.y += (height - text_h) / 2.0;
        self.rich_at(words, marks, ink, left, width);
        let place = RectF::new(
            self.right() - pad - button_w,
            mid - button_h / 2.0,
            button_w,
            button_h,
        );
        self.button(button, place, CHOICE);
        self.y = rect.y - self.origin + height;
    }

    /// The pieces of a cell in lines of at most `width`: the pieces of each line, the
    /// height of each line, and the whole height (gap 3 px).
    fn cell_layout(&self, pieces: &[Piece], width: f32) -> CellLines {
        let sizes: Vec<(f32, f32)> = pieces.iter().map(|piece| self.piece_size(piece)).collect();
        let widths: Vec<f32> = sizes.iter().map(|&(w, _)| w).collect();
        let lines = flow(&widths, width, self.px(3.0), None);
        let heights: Vec<f32> = lines
            .iter()
            .map(|line| line.iter().map(|&at| sizes[at].1).fold(0.0, f32::max))
            .collect();
        let height =
            heights.iter().sum::<f32>() + self.px(3.0) * count(lines.len().saturating_sub(1));
        CellLines {
            lines,
            heights,
            height,
        }
    }

    fn piece_size(&self, piece: &Piece) -> (f32, f32) {
        match piece {
            Piece::Symbol(symbol) => self.ctx.symbol_size(symbol),
            Piece::Word(words, _) => (
                self.text_width(words, FontRole::Ui, 13.0) + self.px(4.0),
                self.line(13.0),
            ),
        }
    }

    fn cell(&mut self, cell: &CellSpec, rect: RectF, layout: &CellLines) {
        let border = if cell.conflict {
            ink::NO_ENTRY
        } else {
            panel::LINE_STRONG
        };
        self.items.extend(boxed(
            rect,
            self.px(8.0),
            Paint::Solid(panel::P1),
            Some((self.px(1.0), border)),
        ));
        let mut top = rect.center().y - layout.height / 2.0;
        for (line, &line_h) in layout.lines.iter().zip(&layout.heights) {
            let pieces: Vec<Piece> = line.iter().map(|&at| cell.pieces[at].clone()).collect();
            let x = rect.center().x - self.pieces_width(&pieces) / 2.0;
            self.pieces(&pieces, x, top + line_h / 2.0);
            top += line_h + self.px(3.0);
        }
    }

    /// A button as wide as the content.
    pub fn wide_button(&mut self, button: &ButtonSpec<'_>) {
        self.buttons(&[*button], CHOICE, Some(1));
    }

    /// `.options-links`: 22 px under the tab, a line, then the buttons to the dialogs.
    pub fn links(&mut self, list: &[ButtonSpec<'_>]) {
        self.pending = Some(22.0);
        self.item();
        let line = RectF::new(self.left, self.abs(self.y), self.width, self.px(1.0));
        self.items.push(DrawItem::Fill {
            shape: Shape::Rect(line),
            paint: Paint::Solid(panel::LINE),
        });
        self.space(12.0);
        self.pending = None;
        self.buttons(list, LINK, None);
    }
}

/// A range slider with a gold fill (`accent-color: var(--gold)`).
fn slider(items: &mut Vec<DrawItem>, ctx: &Ctx<'_>, rect: RectF, fraction: f32) {
    let fraction = fraction.clamp(0.0, 1.0);
    let track_h = ctx.px(6.0);
    let mid = rect.center().y;
    let track = RectF::new(rect.x, mid - track_h / 2.0, rect.width, track_h);
    items.extend(boxed(
        track,
        track_h / 2.0,
        Paint::Solid(panel::LINE_STRONG),
        Some((ctx.px(1.0), panel::LINE_DASHED)),
    ));
    let knob = ctx.px(16.0);
    let knob_x = rect.x + (rect.width - knob) * fraction;
    let done = RectF::new(rect.x, track.y, knob_x + knob / 2.0 - rect.x, track_h);
    items.push(DrawItem::Fill {
        shape: round_rect(done, track_h / 2.0),
        paint: Paint::Solid(gold::GOLD),
    });
    // An edge in the color of the popover round the knob, under the track only: it covers
    // the marks under the knob and leaves the track whole.
    // The marks start 2 px over the bottom of the knob and are 8 px long (`Body::slider`):
    // with a 2 px edge, the lower half of the mark under the knob shows.
    let edge = ctx.px(2.0);
    let below = track.y + track.height;
    items.push(DrawItem::PushClip(Shape::Rect(RectF::new(
        knob_x - edge,
        below,
        knob + 2.0 * edge,
        mid + knob / 2.0 + edge - below,
    ))));
    items.push(DrawItem::Fill {
        shape: Shape::Ellipse(RectF::new(
            knob_x - edge,
            mid - knob / 2.0 - edge,
            knob + 2.0 * edge,
            knob + 2.0 * edge,
        )),
        paint: Paint::Solid(panel::P2),
    });
    items.push(DrawItem::PopClip);
    items.push(DrawItem::Fill {
        shape: Shape::Ellipse(RectF::new(knob_x, mid - knob / 2.0, knob, knob)),
        paint: Paint::Solid(gold::GOLD),
    });
}

/// The fraction of a slider track at the x of `point` (the knob center follows it).
pub fn track_fraction(track: RectF, point: PointF, knob: f32) -> f32 {
    let room = (track.width - knob).max(1.0);
    ((point.x - track.x - knob / 2.0) / room).clamp(0.0, 1.0)
}

/// Items of `widths` in rows of at most `width` with `gap` between them; with `columns`,
/// that many items in each row.
fn flow(widths: &[f32], width: f32, gap: f32, columns: Option<usize>) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut used = 0.0;
    for (index, &item) in widths.iter().enumerate() {
        let new_row = match (rows.last(), columns) {
            (None, _) => true,
            (Some(row), Some(columns)) => row.len() >= columns.max(1),
            (Some(_), None) => used + gap + item > width + 0.5,
        };
        if new_row {
            rows.push(vec![index]);
            used = item;
        } else if let Some(row) = rows.last_mut() {
            row.push(index);
            used += gap + item;
        }
    }
    rows
}

/// The parts of a word of [`Body::rich`]: a mark, or the letters up to the next one.
fn rich_parts<'w, 'm>(
    word: &'w str,
    marks: &'m [Mark],
) -> impl Iterator<Item = Result<&'m Mark, &'w str>> {
    let mut rest = word;
    std::iter::from_fn(move || {
        let first = rest.chars().next()?;
        if let Some(mark) = mark_of(marks, first) {
            rest = &rest[first.len_utf8()..];
            return Some(Ok(mark));
        }
        let end = rest
            .find(|letter| mark_of(marks, letter).is_some())
            .unwrap_or(rest.len());
        let (text, after) = rest.split_at(end);
        rest = after;
        Some(Err(text))
    })
}

/// Greedy word wrap of `words` in lines of at most `width`.
fn wrap(ctx: &Ctx<'_>, words: &str, style: &TextStyle, width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in words.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || ctx.width(&candidate, style) <= width {
            line = candidate;
        } else {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

/// The part of `a` inside `b`.
pub fn intersect(a: RectF, b: RectF) -> Option<RectF> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    (right > x && bottom > y).then(|| RectF::new(x, y, right - x, bottom - y))
}

#[expect(clippy::cast_precision_loss, reason = "small counts")]
pub fn count(n: usize) -> f32 {
    n as f32
}
