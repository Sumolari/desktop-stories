//! The About page (answer 23): what the program is, its license with a link, and the notices
//! of the projects whose data, fonts and code it uses ([`crate::dialogs::Dialogs::notices`], with
//! the line ends of the license files removed inside paragraphs), in a box that scrolls. A
//! port of `createAbout` of the deleted `web/ui/screens/dialogs/pages.js`.
//!
//! # API (for the dialogs host)
//!
//! The same steps as [`super::help`]: [`AboutScreen::build`] each frame with an
//! [`AboutView`]; [`AboutScreen::key`] first for a key down (on [`PageInput::Unused`], give
//! it to [`crate::dialogs::Dialogs::key`]: Esc and Q close); [`AboutScreen::pad`] for a
//! gamepad direction; [`AboutScreen::click`], [`AboutScreen::wheel`] and
//! [`AboutScreen::a11y_action`]. The license link gives
//! [`PageInput::Request`] with [`HostRequest::OpenUrl`]: give it to the host (a new
//! browser tab on the web).
//!
//! # Ids
//!
//! About uses the widget ids 6000 to 6099 ([`ids`]) and the part id [`PART`] (261).

#[cfg(test)]
mod tests;

use da_i18n::{Language, Words};
use da_input::KeyCode;

use super::help::{
    BAR_GRIP, PageInput, PageOut, RichBuilder, RichStyle, ScrollBox, dark_bar_colors,
};
use crate::a11y::{A11yAction, A11yNode, A11yRole, A11yValue, ScrollDirection};
use crate::dialogs::{DialogButton, DialogPlacement, PageScroll};
use crate::focus_look::FocusLook;
use crate::hit::{FocusDirection, HitRegion};
use crate::hud::draw::{boxed, hit, inset, round_rect};
use crate::input::WheelUnit;
use crate::input::prompts::PromptSymbol;
use crate::layout::Layout;
use crate::screens::ScreenKey;
use crate::screens::sheet::{self, Block, Close, Sheet, SheetCtx};
use crate::theme::{FontRole, gold, panel, text as text_color};
use crate::ui::HostRequest;
use crate::{
    DrawItem, FontFamily, Paint, PartId, PointF, RectF, Shape, Stroke, TextLine, TextMeasure,
    TextSpan, TextStyle, WidgetId,
};

/// The scene part of About.
pub const PART: PartId = PartId(261);

/// The widget ids of About.
pub mod ids {
    use crate::WidgetId;
    pub const DIALOG: WidgetId = WidgetId(6000);
    pub const CLOSE: WidgetId = WidgetId(6001);
    pub const LICENSE: WidgetId = WidgetId(6002);
    /// The box of the notices (it scrolls).
    pub const NOTICES: WidgetId = WidgetId(6003);
    pub const LEGEND: WidgetId = WidgetId(6004);
    pub const NOTE: WidgetId = WidgetId(6005);
    pub const LICENSE_LINE: WidgetId = WidgetId(6006);
}

/// The text over the license.
#[must_use]
pub fn summary() -> &'static str {
    da_i18n::text("about-summary")
}

/// The official name of the license, in English in all languages.
pub const LICENSE_NAME: &str = "GNU General Public License, version 3 or later";
pub const LICENSE_URL: &str = "https://www.gnu.org/licenses/gpl-3.0.html";
/// The note over the notices.
#[must_use]
pub fn note() -> &'static str {
    da_i18n::text("about-note")
}

const LICENSE_SLOT: u32 = 1;
const NOTES_SLOT: u32 = 2;
const NOTICES_SLOT: u32 = 3;

/// The size of the notices in CSS px (`.dlg-notices`: the monospace font at 11.5 px).
const NOTICE_FONT: f32 = 11.5;
const NOTICE_LINE: f32 = NOTICE_FONT * 1.45;

/// What [`AboutScreen::build`] needs.
pub struct AboutView<'a> {
    /// The frame context. Its `focus` is not used: the screen has its own focus.
    pub sheet: &'a SheetCtx<'a>,
    /// The notices ([`crate::dialogs::Dialogs::notices`]).
    pub notices: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Lines {
    width: f32,
    k: f32,
    length: usize,
    text: Vec<String>,
}

/// What the items of [`Still`] come from, but the sizes of its painter, which the id of the
/// painter names ([`TextMeasure::cache_id`]).
#[derive(Clone, Debug, PartialEq)]
struct StillKey {
    painter: u64,
    layout: Layout,
    placement: DialogPlacement,
    focus: Option<WidgetId>,
    hover: Option<WidgetId>,
    prompts: [Option<PromptSymbol>; 3],
    focus_look: Option<FocusLook>,
    hologram: bool,
    texts: (Language, Words),
}

impl StillKey {
    /// `None` for a painter whose sizes can change.
    fn new(ctx: &SheetCtx<'_>) -> Option<Self> {
        Some(Self {
            painter: ctx
                .painter
                .cache_id()
                .filter(|_| ctx.painter.real_widths())?,
            layout: ctx.layout.clone(),
            placement: ctx.placement,
            focus: ctx.focus,
            hover: ctx.hover,
            prompts: [
                ctx.continue_prompt.clone(),
                ctx.back_prompt.clone(),
                ctx.second_prompt.clone(),
            ],
            focus_look: ctx.focus_look,
            hologram: ctx.hologram,
            texts: (da_i18n::current(), da_i18n::words()),
        })
    }
}

/// All of the dialog but the notices box: it stays while the notices scroll. Its build was
/// most of the 3.5 ms of UI work of each step of a scroll on the Apple TV HD.
#[derive(Clone, Debug, PartialEq)]
struct Still {
    items: Vec<DrawItem>,
    hits: Vec<HitRegion>,
    node: A11yNode,
    focus_order: Vec<WidgetId>,
    notices_rect: RectF,
    /// The z of the hit regions.
    z: i32,
}

/// The view state of About.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AboutScreen {
    focus: Option<WidgetId>,
    scroll: ScrollBox,
    lines: Lines,
    still: Option<(StillKey, Still)>,
    k: f32,
    notices_rect: RectF,
    focus_order: Vec<WidgetId>,
}

impl AboutScreen {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub const fn focus(&self) -> Option<WidgetId> {
        self.focus
    }

    #[must_use]
    pub const fn scroll(&self) -> &ScrollBox {
        &self.scroll
    }

    /// The scroll area of the notices at the last build, in device px.
    #[must_use]
    pub const fn notices_rect(&self) -> RectF {
        self.notices_rect
    }

    /// The lines of the notices at the last build.
    #[must_use]
    pub fn lines(&self) -> &[String] {
        &self.lines.text
    }

    #[must_use]
    pub fn focus_order(&self) -> &[WidgetId] {
        &self.focus_order
    }

    /// Forgets the view state; call it when About opens. The lines of the notices stay (their
    /// wrap is most of the work of the first build), and so does the last [`Still`].
    pub fn reset(&mut self) {
        *self = Self {
            lines: std::mem::take(&mut self.lines),
            still: self.still.take(),
            ..Self::default()
        };
    }

    /// The kept [`Still`] when it is that of `ctx`, else a new one.
    fn still(&mut self, ctx: &SheetCtx<'_>) -> Still {
        let key = StillKey::new(ctx);
        if let Some((kept, still)) = &self.still
            && key.as_ref() == Some(kept)
        {
            return still.clone();
        }
        let still = Self::build_still(ctx);
        if let Some(key) = key {
            self.still = Some((key, still.clone()));
        }
        still
    }

    /// The panel, the license link, the note and their accessibility nodes.
    #[expect(
        clippy::too_many_lines,
        reason = "one pass over the blocks keeps the order of the items clear"
    )]
    fn build_still(ctx: &SheetCtx<'_>) -> Still {
        let (layout, painter) = (ctx.layout, ctx.painter);
        let k = ctx.draw().s;
        let frame = Sheet {
            width: 560.0,
            gap: 16.0,
            close: Some(Close {
                id: ids::CLOSE,
                label: da_i18n::text("about-close"),
            }),
            ..Sheet::new(ids::DIALOG, da_i18n::text("dialog-about"))
        };
        let note_style = RichStyle {
            text: josefin(14.0, k),
            link: josefin(14.0, k),
            color: text_color::MUTED,
            link_color: text_color::MUTED,
            line: 14.0 * 1.4 * k,
            k,
            picture_scale: 1,
        };
        let body = josefin(16.0, k);
        let label = format!("{} ", da_i18n::text("about-license"));
        let license_line = format!("{label}{LICENSE_NAME}.");
        let license_lines = |width: f32| sheet::wrap_words(painter, &license_line, body, width);
        let line_height = 16.0 * 1.5;
        let mut license_height = line_height;
        let blocks = |license_height: f32, notes_height: f32, notices_height: f32| {
            [
                Block::Title {
                    text: da_i18n::text("dialog-about"),
                    size: 23.0,
                    color: text_color::LIGHT,
                },
                sheet::text(summary()),
                Block::Slot {
                    key: LICENSE_SLOT,
                    height: license_height,
                },
                Block::Slot {
                    key: NOTES_SLOT,
                    height: notes_height,
                },
                Block::Slot {
                    key: NOTICES_SLOT,
                    height: notices_height,
                },
            ]
        };
        // `.dlg-legend` (13 px, 8 px under it) and the note (its margin of -12 px under the
        // gap of 16 px leaves 4 px).
        let notes_height = |width: f32| {
            let mut builder = RichBuilder::new(painter, width, None);
            builder.plain(note(), &note_style);
            13.0 + 8.0 + 4.0 + builder.finish().height / k
        };
        let first = sheet::build(
            ctx,
            &frame,
            &blocks(license_height, 13.0 + 12.0 + 14.0 * 1.4, 120.0),
        );
        if let Some(slot) = first.slot(LICENSE_SLOT) {
            #[expect(clippy::cast_precision_loss, reason = "a few lines")]
            let lines = license_lines(slot.width).len() as f32;
            license_height = lines * line_height;
        }
        let notes_width = first.slot(NOTES_SLOT).map_or(400.0 * k, |rect| rect.width);
        let notes = notes_height(notes_width);
        // The notices take up to 42 % of the window (360 sheet units at most), less when the
        // dialog does not fit in the window then.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a window height fits in f32"
        )]
        let window = layout.viewport.height as f32 * layout.viewport.dpr as f32 / k;
        let mut notices = (0.42 * window).min(360.0);
        while notices > 120.0 && !sheet::fits(ctx, &frame, &blocks(license_height, notes, notices))
        {
            notices = (notices - 20.0).max(120.0);
        }
        let mut out = sheet::build(ctx, &frame, &blocks(license_height, notes, notices));
        let mut node = out
            .node
            .take()
            .unwrap_or_else(|| A11yNode::new(ids::DIALOG, A11yRole::Dialog));
        let mut items = std::mem::take(&mut out.items);
        let mut hits = std::mem::take(&mut out.hits);
        let mut focus_order = std::mem::take(&mut out.focus_order);
        let z = frame.z + 1;

        // License: <link>.
        let license = out.slot(LICENSE_SLOT).unwrap_or_default();
        let line_h = line_height * k;
        let mut link = RectF::default();
        for (index, line) in license_lines(license.width).iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "a few lines")]
            let line_top = license.y + index as f32 * line_h;
            let text_top = line_top + (line_h - body.size_px * 1.3) / 2.0;
            let (before, name) = line
                .strip_prefix(label.as_str())
                .map_or(("", line.as_str()), |name| (label.as_str(), name));
            let (name, end) = name
                .strip_suffix('.')
                .map_or((name, ""), |name| (name, "."));
            let x = license.x + painter.width(before, &body);
            let width = painter.width(name, &body);
            items.push(DrawItem::Text(TextLine {
                origin: PointF::new(license.x, text_top),
                spans: vec![
                    span(before, body, sheet::BODY),
                    span(name, body, gold::GOLD),
                    span(end, body, sheet::BODY),
                ],
                max_width: None,
            }));
            let underline_y = (text_top + 0.95 * body.size_px + 2.0 * k).round();
            items.push(DrawItem::Fill {
                shape: Shape::Rect(RectF::new(x, underline_y, width, k.round().max(1.0))),
                paint: Paint::Solid(gold::GOLD),
            });
            link = if index == 0 {
                RectF::new(x, line_top, width, line_h)
            } else {
                let right = (link.x + link.width).max(x + width);
                let left = link.x.min(x);
                RectF::new(left, link.y, right - left, link.height + line_h)
            };
        }
        let focus_index = u32::try_from(focus_order.len()).ok();
        hits.push(hit(ids::LICENSE, link, z, focus_index));
        focus_order.push(ids::LICENSE);
        if ctx.focus == Some(ids::LICENSE) {
            items.push(focus_ring(link, k));
        }
        node.children.push(
            A11yNode::new(ids::LICENSE_LINE, A11yRole::Label)
                .with_name(da_i18n::text_with(
                    "about-license-line",
                    &[("license", LICENSE_NAME.into())],
                ))
                .with_bounds(license.round_out())
                .with_child(
                    A11yNode::new(ids::LICENSE, A11yRole::Link)
                        .with_name(LICENSE_NAME)
                        .with_bounds(link.round_out()),
                ),
        );

        // NOTICES and the note.
        let notes = out.slot(NOTES_SLOT).unwrap_or_default();
        let legend_style = FontRole::Label.style(13.0, f64::from(k));
        items.push(DrawItem::Text(TextLine {
            origin: PointF::new(
                notes.x,
                notes.y + (13.0 * k - legend_style.size_px * 1.3) / 2.0,
            ),
            spans: vec![span(
                &da_i18n::text("about-notices").to_uppercase(),
                legend_style,
                text_color::MUTED,
            )],
            max_width: None,
        }));
        let mut builder = RichBuilder::new(painter, notes.width, None);
        builder.plain(note(), &note_style);
        let note_text = builder.finish();
        let note_top = notes.y + 25.0 * k;
        note_text.draw(
            &mut items,
            PointF::new(notes.x, note_top),
            notes.y,
            notes.y + notes.height,
        );
        node.children.push(
            A11yNode::new(ids::LEGEND, A11yRole::Heading).with_name(da_i18n::text("about-notices")),
        );
        node.children
            .push(A11yNode::new(ids::NOTE, A11yRole::Label).with_name(note()));
        Still {
            items,
            hits,
            node,
            focus_order,
            notices_rect: out.slot(NOTICES_SLOT).unwrap_or_default(),
            z,
        }
    }

    /// The panel, the license link, the notices box and the accessibility nodes.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one pass over the notices box keeps the order of the items clear"
    )]
    pub fn build(&mut self, view: &AboutView<'_>) -> PageOut {
        let layout = view.sheet.layout;
        let painter = view.sheet.painter;
        let ctx = SheetCtx {
            layout,
            painter,
            placement: view.sheet.placement,
            focus: self.focus,
            hover: view.sheet.hover,
            continue_prompt: view.sheet.continue_prompt.clone(),
            back_prompt: view.sheet.back_prompt.clone(),
            second_prompt: view.sheet.second_prompt.clone(),
            // The thumb moves only a focused control.
            focus_look: view
                .sheet
                .focus_look
                .map(|look| self.focus.map_or_else(FocusLook::default, |_| look)),
            hologram: view.sheet.hologram,
        };
        // The device px of one sheet unit: the texts of the notices grow with the sheet on
        // tvOS.
        let k = ctx.draw().s;
        self.k = k;
        let Still {
            mut items,
            mut hits,
            mut node,
            mut focus_order,
            notices_rect: rect,
            z,
        } = self.still(&ctx);

        // The notices box: `.dlg-notices`, padding 12 px 14 px, radius 10 px.
        self.notices_rect = rect;
        items.extend(boxed(
            rect,
            10.0 * k,
            Paint::Solid(panel::P0),
            Some((k, panel::LINE)),
        ));
        let style = TextStyle {
            family: FontFamily::Mono,
            ..josefin(NOTICE_FONT, k)
        };
        let inner_w = (rect.width - 28.0 * k).max(1.0);
        let lines_fit = self.lines.width.to_bits() == inner_w.to_bits()
            && self.lines.k.to_bits() == k.to_bits()
            && self.lines.length == view.notices.len();
        if !lines_fit {
            let text = wrap_pre(view.notices, inner_w, &style, painter);
            if painter.real_widths() {
                self.lines = Lines {
                    width: inner_w,
                    k,
                    length: view.notices.len(),
                    text,
                };
            }
        }
        let line_h = NOTICE_LINE * k;
        #[expect(clippy::cast_precision_loss, reason = "line counts are small")]
        let content = self.lines.text.len() as f32 * line_h + 24.0 * k;
        self.scroll.set_sizes(rect.height, content);
        let clip = inset(rect, k);
        items.push(DrawItem::PushClip(round_rect(clip, 9.0 * k)));
        let faded = self.scroll.begin_fade(&mut items, clip, k);
        let top = rect.y + 12.0 * k - self.scroll.offset();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the first visible line is a small positive number"
        )]
        let first_line = ((rect.y - top) / line_h).floor().max(0.0) as usize;
        for (index, line) in self.lines.text.iter().enumerate().skip(first_line) {
            #[expect(clippy::cast_precision_loss, reason = "line counts are small")]
            let y = top + index as f32 * line_h;
            if y > rect.y + rect.height {
                break;
            }
            if line.is_empty() {
                continue;
            }
            items.push(DrawItem::Text(TextLine {
                origin: PointF::new(rect.x + 14.0 * k, y + (line_h - style.size_px * 1.3) / 2.0),
                spans: vec![span(line, style, sheet::BODY)],
                max_width: None,
            }));
        }
        ScrollBox::end_fade(&mut items, faded);
        items.push(DrawItem::PopClip);
        self.scroll.bar(
            &mut items,
            RectF::new(
                rect.x + rect.width - 8.0 * k,
                rect.y + 8.0 * k,
                4.0 * k,
                rect.height - 16.0 * k,
            ),
            dark_bar_colors(),
        );
        let focus_index = u32::try_from(focus_order.len()).ok();
        hits.push(hit(ids::NOTICES, rect, z, focus_index));
        focus_order.push(ids::NOTICES);
        if self.focus == Some(ids::NOTICES) {
            items.push(focus_ring(rect, k));
        }
        let mut notices = A11yNode::new(ids::NOTICES, A11yRole::Group)
            .with_name(da_i18n::text("about-notices"))
            .with_value(A11yValue::Text(view.notices.to_owned()))
            .with_bounds(rect.round_out());
        notices.scrollable = true;
        notices.focusable = true;
        node.children.push(notices);
        if self.focus.is_some_and(|id| !focus_order.contains(&id)) {
            self.focus = None;
        }
        self.focus_order = focus_order;
        PageOut {
            part: crate::Part {
                id: PART,
                bounds: super::help::window_bounds(layout),
                items,
            },
            hits,
            node,
            focus: self.focus,
            pictures: Vec::new(),
            focus_mark: None,
            question: None,
        }
    }

    /// A key down: Tab moves the focus, Enter, Space and E press the focused control, the
    /// arrows and the page keys scroll the notices.
    pub fn key(&mut self, key: &ScreenKey) -> PageInput {
        let Some(code) = key.code.filter(|_| key.down) else {
            return PageInput::Unused;
        };
        let pressable = self.focus.is_some_and(|id| id != ids::NOTICES);
        match code {
            KeyCode::Tab => {
                self.move_focus(key.modifiers.shift);
                PageInput::Used
            }
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::KeyE | KeyCode::Space if pressable => {
                self.focus.map_or(PageInput::Unused, Self::activate)
            }
            KeyCode::ArrowUp => self.step(PageScroll::LineUp),
            KeyCode::ArrowDown => self.step(PageScroll::LineDown),
            KeyCode::PageUp => self.step(PageScroll::PageUp),
            KeyCode::PageDown | KeyCode::Space => self.step(PageScroll::PageDown),
            KeyCode::Home => {
                self.scroll.scroll_to(0.0);
                PageInput::Used
            }
            KeyCode::End => {
                self.scroll.scroll_to(f32::MAX);
                PageInput::Used
            }
            _ => PageInput::Unused,
        }
    }

    /// Scrolls the notices.
    pub fn step(&mut self, scroll: PageScroll) -> PageInput {
        let k = if self.k > 0.0 { self.k } else { 1.0 };
        self.scroll.step(scroll, k);
        PageInput::Used
    }

    /// A gamepad direction: up and down scroll the notices.
    pub fn pad(&mut self, direction: FocusDirection) -> PageInput {
        match direction {
            FocusDirection::Up => self.step(PageScroll::LineUp),
            FocusDirection::Down => self.step(PageScroll::LineDown),
            FocusDirection::Left | FocusDirection::Right => PageInput::Unused,
        }
    }

    /// A click on the hit region `id`.
    #[must_use]
    pub fn click(&self, id: WidgetId) -> PageInput {
        Self::activate(id)
    }

    /// A press at `point` (device px) on the scroll bar of the notices: the grab for
    /// [`AboutScreen::bar_drag`].
    pub fn bar_press(&mut self, point: PointF) -> Option<f32> {
        let k = if self.k > 0.0 { self.k } else { 1.0 };
        self.scroll.bar_press(point, BAR_GRIP * k)
    }

    /// A drag of the thumb that [`AboutScreen::bar_press`] grabbed; true if it moved.
    pub fn bar_drag(&mut self, y: f32, grab: f32) -> bool {
        self.scroll.bar_drag(y, grab)
    }

    /// A wheel turn at `point`: it scrolls the notices when the pointer is over them.
    pub fn wheel(&mut self, point: PointF, dy: f32, unit: WheelUnit) -> PageInput {
        let rect = self.notices_rect;
        let over = point.x >= rect.x
            && point.y >= rect.y
            && point.x < rect.x + rect.width
            && point.y < rect.y + rect.height;
        let k = if self.k > 0.0 { self.k } else { 1.0 };
        if over && self.scroll.wheel(dy, unit, k) {
            PageInput::Used
        } else {
            PageInput::Unused
        }
    }

    /// An action of the accessibility layer.
    pub fn a11y_action(&mut self, action: &A11yAction) -> PageInput {
        match *action {
            A11yAction::Activate(id) => Self::activate(id),
            A11yAction::Focus(id) if self.focus_order.contains(&id) => {
                self.focus = Some(id);
                PageInput::Used
            }
            A11yAction::Scroll {
                id: ids::NOTICES,
                direction,
                page,
            } => match (direction, page) {
                (ScrollDirection::Up, false) => self.step(PageScroll::LineUp),
                (ScrollDirection::Down, false) => self.step(PageScroll::LineDown),
                (ScrollDirection::Up, true) => self.step(PageScroll::PageUp),
                (ScrollDirection::Down, true) => self.step(PageScroll::PageDown),
                (ScrollDirection::Left | ScrollDirection::Right, _) => PageInput::Unused,
            },
            _ => PageInput::Unused,
        }
    }

    fn activate(id: WidgetId) -> PageInput {
        match id {
            ids::CLOSE => PageInput::Press(DialogButton::Close),
            ids::LICENSE => PageInput::Request(HostRequest::OpenUrl(LICENSE_URL.to_owned())),
            ids::NOTICES => PageInput::Used,
            _ => PageInput::Unused,
        }
    }

    fn move_focus(&mut self, backward: bool) {
        let order = &self.focus_order;
        if order.is_empty() {
            return;
        }
        let position = self
            .focus
            .and_then(|id| order.iter().position(|&o| o == id));
        let index = match (position, backward) {
            (None, false) => 0,
            (None, true) => order.len() - 1,
            (Some(at), false) => (at + 1) % order.len(),
            (Some(at), true) => (at + order.len() - 1) % order.len(),
        };
        self.focus = Some(order[index]);
    }
}

const fn josefin(css: f32, k: f32) -> TextStyle {
    TextStyle {
        family: FontFamily::JosefinSans,
        weight: 400,
        size_px: css * k,
        letter_spacing_em: 0.0,
    }
}

fn span(text: &str, style: TextStyle, color: crate::Rgba) -> TextSpan {
    TextSpan {
        text: text.to_owned(),
        style,
        color,
        band: None,
    }
}

fn focus_ring(rect: RectF, k: f32) -> DrawItem {
    DrawItem::Stroke {
        shape: round_rect(inset(rect, -3.0 * k), 6.0 * k),
        stroke: Stroke::new(2.0 * k, Paint::Solid(gold::GOLD)),
    }
}

/// The lines of `text` in `width` as CSS `white-space: pre-wrap` shows them: the line ends
/// stay, the spaces at the start of a line stay, and a long line breaks at spaces. All ASCII
/// characters of the monospace font have the width of its space.
#[must_use]
pub fn wrap_pre<M: TextMeasure + ?Sized>(
    text: &str,
    width: f32,
    style: &TextStyle,
    measure: &M,
) -> Vec<String> {
    let space = measure.width(" ", style);
    let width_of = |text: &str| {
        if style.family == FontFamily::Mono && text.is_ascii() {
            #[expect(clippy::cast_precision_loss, reason = "a word is short")]
            let count = text.len() as f32;
            count * space
        } else {
            measure.width(text, style)
        }
    };
    let mut lines = Vec::new();
    for raw in text.split('\n') {
        let words = raw.trim_start();
        if words.is_empty() {
            lines.push(String::new());
            continue;
        }
        let indent = &raw[..raw.len() - words.len()];
        let mut line = indent.to_owned();
        let mut used = if indent.is_empty() {
            0.0
        } else {
            width_of(indent)
        };
        let mut has_word = false;
        for word in words.split(' ').filter(|word| !word.is_empty()) {
            let word_w = width_of(word);
            if has_word && used + space + word_w > width {
                lines.push(std::mem::take(&mut line));
                used = 0.0;
                has_word = false;
            }
            if has_word {
                line.push(' ');
                used += space;
            }
            line.push_str(word);
            used += word_w;
            has_word = true;
        }
        lines.push(line);
    }
    lines
}
