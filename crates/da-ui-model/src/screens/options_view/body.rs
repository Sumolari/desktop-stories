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
use crate::theme::{FontRole, done, faded, gold, ink, panel, rgba, text as text_color};
use crate::{
    Dash, DrawItem, FontFamily, LineCap, LineJoin, Paint, PathCmd, PointF, RectF, Rgba, Shape,
    Stroke, TextStyle, WidgetId,
};

/// The opacity of a disabled control (`opacity: 0.45`).
/// The side of the reset button of an action (CSS px).
const RESET_SIDE: f32 = 28.0;

/// The least width for the world seed and its Copy button in one row (CSS px).
const SEED_ROW: f32 = 400.0;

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

/// `.button.options-reset-all`: 14 px, padding 8 12.
pub const RESET_ALL: Look = Look {
    font: 14.0,
    height: 34.0,
    pad_x: 12.0,
    ..LINK
};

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
        }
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

/// One binding cell (`.options-bind`).
#[derive(Clone, Debug)]
pub struct CellSpec {
    pub id: WidgetId,
    pub pieces: Vec<Piece>,
    pub waiting: bool,
    pub conflict: bool,
    pub label: String,
}

/// One row of the binding grid.
#[derive(Clone, Debug)]
pub struct RowSpec {
    pub id: WidgetId,
    pub name: String,
    pub conflict: Option<String>,
    pub cells: [CellSpec; 2],
    /// The reset button; `None` when the binding is the default (`hidden`).
    pub reset: Option<WidgetId>,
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

    /// The hit region, the focus place, the focus ring and the node of a control.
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
        let (fill, border) = if pressed {
            (panel::LINE, gold::GOLD)
        } else {
            (panel::P1, look.border)
        };
        self.items.extend(boxed(
            rect,
            self.px(look.radius),
            Paint::Solid(faded(fill, alpha)),
            Some((self.px(1.0), faded(border, alpha))),
        ));
        let color = faded(text_color::LIGHT, alpha);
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
            self.control(start, button.id, rect, self.px(look.radius), node);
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
    /// of controls grow equally to fill the row. The reset button is at the end of the name.
    fn grid(&self, columns: Columns) -> (Columns, Option<f32>) {
        const LEAST_NAME: f32 = 160.0;
        let free = self.width / self.ctx.s - columns.keyboard - columns.gamepad - columns.gap;
        let reset = RESET_SIDE + columns.gap;
        let names = free - columns.gap - reset;
        let (growth, names) = if names >= LEAST_NAME {
            (reset / 3.0, Some(self.px(names + reset / 3.0)))
        } else {
            (free / 2.0, None)
        };
        (
            Columns {
                keyboard: columns.keyboard + growth,
                gamepad: columns.gamepad + growth,
                ..columns
            },
            names,
        )
    }

    /// The head of the binding grid (`.options-grid-head`).
    pub fn grid_head(&mut self, columns: Columns) {
        self.item();
        let h = self.line(13.0);
        let mid = self.abs(self.y) + h / 2.0;
        let (columns, names) = self.grid(columns);
        let mut x = self.left;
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

    /// One row of the binding grid (`.options-grid-row`).
    pub fn binding_row(&mut self, row: &RowSpec, columns: Columns) {
        self.item();
        self.pending = Some(0.0);
        let (columns, names) = self.grid(columns);
        let reset_w = row.reset.map_or(0.0, |_| self.px(RESET_SIDE + columns.gap));
        let name_w = names.unwrap_or(self.width) - reset_w;
        let name_lines = self.wrap(&row.name, FontRole::Ui, 14.0, name_w);
        let conflict_lines = row.conflict.as_deref().map_or_else(Vec::new, |words| {
            self.wrap(words, FontRole::Ui, 12.0, name_w)
        });
        let name_line = self.px(14.0 * 1.25);
        let conflict_line = self.px(12.0 * 1.25);
        let mut name_h = name_line * count(name_lines.len());
        if !conflict_lines.is_empty() {
            name_h += self.px(2.0) + conflict_line * count(conflict_lines.len());
        }
        let widths = [self.px(columns.keyboard), self.px(columns.gamepad)];
        let cells: Vec<(Vec<Vec<usize>>, Vec<f32>, f32)> = row
            .cells
            .iter()
            .zip(widths)
            .map(|(cell, width)| self.cell_layout(&cell.pieces, width - self.px(14.0)))
            .collect();
        let cell_h: Vec<f32> = cells
            .iter()
            .map(|(_, _, content)| (content + self.px(8.0)).max(self.px(36.0)))
            .collect();
        let tallest_cell = cell_h.iter().copied().fold(0.0, f32::max);
        let top = self.abs(self.y);
        let (inner, pad, name_top, mid) = if names.is_some() {
            let inner = self.px(40.0).max(name_h).max(tallest_cell);
            let pad = self.px(2.0);
            let mid = top + pad + inner / 2.0;
            (inner, pad, mid - name_h / 2.0, mid)
        } else {
            let name_room = name_h.max(row.reset.map_or(0.0, |_| self.px(RESET_SIDE)));
            let under_name = name_room + self.px(6.0);
            let pad = self.px(9.0);
            let mid = top + pad + under_name + tallest_cell / 2.0;
            let name_top = top + pad + (name_room - name_h) / 2.0;
            (under_name + tallest_cell, pad, name_top, mid)
        };
        let mut y = name_top + name_line / 2.0;
        for line in &name_lines {
            self.text(self.left, y, line, FontRole::Ui, 14.0, text_color::LIGHT);
            y += name_line;
        }
        y += self.px(2.0) - name_line / 2.0 + conflict_line / 2.0;
        for line in &conflict_lines {
            self.text(self.left, y, line, FontRole::Ui, 12.0, ink::NO_ENTRY);
            y += conflict_line;
        }
        let mut group = A11yNode::new(row.id, A11yRole::Group).with_name(row.name.clone());
        group.description.clone_from(&row.conflict);
        let outer_nodes = std::mem::take(&mut self.nodes);
        let mut x = self.left + names.map_or(0.0, |names| names + self.px(columns.gap));
        for (index, cell) in row.cells.iter().enumerate() {
            let rect = RectF::new(x, mid - cell_h[index] / 2.0, widths[index], cell_h[index]);
            let (lines, line_heights, content) = &cells[index];
            self.cell(cell, rect, lines, line_heights, *content);
            x += widths[index] + self.px(columns.gap);
        }
        if let Some(reset) = row.reset {
            let right = self.left + names.unwrap_or(self.width);
            let mid = if names.is_some() {
                mid
            } else {
                name_top + name_h / 2.0
            };
            self.reset_button(reset, &row.name, PointF::new(right, mid));
        }
        group.children = std::mem::replace(&mut self.nodes, outer_nodes);
        let height = inner + 2.0 * pad;
        self.nodes
            .push(group.with_bounds(RectF::new(self.left, top, self.width, height).round_out()));
        let line = RectF::new(
            self.left,
            top + height - self.px(1.0),
            self.width,
            self.px(1.0),
        );
        self.items.push(DrawItem::Fill {
            shape: Shape::Rect(line),
            paint: Paint::Solid(panel::LINE),
        });
        self.y += height;
    }

    /// The button that gives the action `name` its first controls, with the middle of its right
    /// side at `right`.
    fn reset_button(&mut self, id: WidgetId, name: &str, right: PointF) {
        let start = self.items.len();
        let size = self.px(RESET_SIDE);
        let rect = RectF::new(right.x - size, right.y - size / 2.0, size, size);
        self.items.extend(boxed(
            rect,
            size / 2.0,
            Paint::Solid(rgba(0, 0, 0, 0.0)),
            Some((self.px(1.0), panel::LINE_STRONG)),
        ));
        self.items
            .extend(reset_arrow(rect.center(), self.px(1.0), text_color::MUTED));
        let mut node = A11yNode::new(id, A11yRole::Button).with_name(format!("{name}: reset"));
        node.focusable = true;
        node.clickable = true;
        node.description = Some(da_i18n::text("options-reset-action").to_owned());
        self.control(start, id, rect, size / 2.0, node);
    }

    /// The pieces of a cell in lines of at most `width`: the pieces of each line, the
    /// height of each line, and the whole height (gap 3 px).
    fn cell_layout(&self, pieces: &[Piece], width: f32) -> (Vec<Vec<usize>>, Vec<f32>, f32) {
        let sizes: Vec<(f32, f32)> = pieces.iter().map(|piece| self.piece_size(piece)).collect();
        let widths: Vec<f32> = sizes.iter().map(|&(w, _)| w).collect();
        let lines = flow(&widths, width, self.px(3.0), None);
        let heights: Vec<f32> = lines
            .iter()
            .map(|line| line.iter().map(|&at| sizes[at].1).fold(0.0, f32::max))
            .collect();
        let total =
            heights.iter().sum::<f32>() + self.px(3.0) * count(lines.len().saturating_sub(1));
        (lines, heights, total)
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

    fn cell(
        &mut self,
        cell: &CellSpec,
        rect: RectF,
        lines: &[Vec<usize>],
        heights: &[f32],
        content: f32,
    ) {
        let start = self.items.len();
        let border = if cell.waiting {
            gold::GOLD
        } else if cell.conflict {
            ink::NO_ENTRY
        } else {
            panel::LINE_STRONG
        };
        let fill = if cell.waiting { panel::LINE } else { panel::P1 };
        self.items.extend(boxed(
            rect,
            self.px(8.0),
            Paint::Solid(fill),
            Some((self.px(1.0), border)),
        ));
        let gap = self.px(3.0);
        let mut top = rect.center().y - content / 2.0;
        for (line, &line_h) in lines.iter().zip(heights) {
            let sizes: Vec<(f32, f32)> = line
                .iter()
                .map(|&at| self.piece_size(&cell.pieces[at]))
                .collect();
            let width = sizes.iter().map(|&(w, _)| w).sum::<f32>()
                + gap * count(line.len().saturating_sub(1));
            let mut x = rect.center().x - width / 2.0;
            let mid = top + line_h / 2.0;
            for (&at, &(w, h)) in line.iter().zip(&sizes) {
                match &cell.pieces[at] {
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
            top += line_h + gap;
        }
        let mut node = A11yNode::new(cell.id, A11yRole::Button).with_name(cell.label.clone());
        node.focusable = true;
        node.clickable = true;
        node.toggled = Some(cell.waiting);
        self.control(start, cell.id, rect, self.px(8.0), node);
    }

    /// The foot of the Controls tab: a muted hint and the Reset all button.
    pub fn foot(&mut self, hint: &str, reset: &ButtonSpec<'_>) {
        self.item();
        self.space(4.0);
        let look = Self::sized(RESET_ALL);
        let button_w =
            self.text_width(reset.label, look.role, look.font) + self.px(2.0 * look.pad_x + 2.0);
        let room = (self.width - button_w - self.px(12.0)).max(1.0);
        let lines = self.wrap(hint, FontRole::Ui, 13.0, room);
        let line_h = self.line(13.0);
        let button_h = self.px(look.height);
        let height = button_h.max(line_h * count(lines.len()));
        let top = self.abs(self.y);
        let mut mid = top + (height - line_h * count(lines.len())) / 2.0 + line_h / 2.0;
        for line in &lines {
            self.text(self.left, mid, line, FontRole::Ui, 13.0, text_color::MUTED);
            mid += line_h;
        }
        self.label_node(hint, RectF::new(self.left, top, room, height));
        let rect = RectF::new(
            self.right() - button_w,
            top + (height - button_h) / 2.0,
            button_w,
            button_h,
        );
        self.button(reset, rect, RESET_ALL);
        self.y += height;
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

/// An arrow that turns to the left, around `center`: no font of the app has this character.
/// `px` is one CSS px.
fn reset_arrow(center: PointF, px: f32, color: Rgba) -> Vec<DrawItem> {
    const RADIUS: f32 = 5.0;
    const HEAD: f32 = 3.6;
    let point = |x: f32, y: f32| PointF::new(center.x + x * px, center.y + y * px);
    let turn = (0_u8..=21).map(|step| {
        let angle = (180.0 - 15.0 * f32::from(step)).to_radians();
        point(RADIUS * angle.cos(), RADIUS * angle.sin())
    });
    let tip = point(-4.6, -2.2);
    let head = [
        PointF::new(tip.x, tip.y - HEAD * px),
        tip,
        PointF::new(tip.x + HEAD * px, tip.y),
    ];
    let line = |points: Vec<PointF>| DrawItem::Stroke {
        shape: Shape::Path(
            points
                .into_iter()
                .enumerate()
                .map(|(at, to)| match at {
                    0 => PathCmd::MoveTo(to),
                    _ => PathCmd::LineTo(to),
                })
                .collect(),
        ),
        stroke: Stroke {
            cap: LineCap::Round,
            join: LineJoin::Round,
            ..Stroke::new(1.5 * px, Paint::Solid(color))
        },
    };
    vec![line(turn.chain([tip]).collect()), line(head.into())]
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
