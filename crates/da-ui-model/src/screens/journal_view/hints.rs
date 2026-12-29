//! The Hints section of the journal (board `JournalSections` H2, "Requests"): the requests
//! of the gate puzzles, open and done. Each request shows the mini map of the talk zone with
//! the face of the person, the name, the lines of the request and, for a done request, the
//! "Done" stamp and the lines of the last later talk ("Then"). Book form: the open requests
//! on the left page, the done requests on the right page; each page scrolls. Page form: one
//! list, the open requests first. A port of `requestCard`, `renderHintsBook` and
//! `renderHintsPage` of the deleted `web/ui/screens/journal/journal.js` and of the
//! `.jr-request` and `.jr-stamp` rules of `journal.css` (commit `43f7f98`). The data comes
//! from [`crate::journal::hint_requests`]; the mini map, the face and the paper text are the
//! ones of People ([`super::people`]).
//!
//! This file also has the parts that the Map sheet uses: the page head, the rules and the
//! scroll of the pages.

use super::look::Look;
use super::people::{MiniMaps, RichLines, device_metrics, mini_map, rich_text};
use super::{Form, JournalInput, SectionBody, SectionOut, SectionView, ids, in_open_wrappers};
use crate::a11y::{A11yAction, A11yNode, A11yRole, ScrollDirection};
use crate::hud::draw::{Ctx, LINE_HEIGHT_EM, Text, focus_ring, hit, inset, round_rect};
use crate::input::WheelUnit;
use crate::journal::{HintRequest, PeopleMetrics, hint_requests};
use crate::map::Direction;
use crate::theme::{FontRole, rgba};
use crate::{
    DrawItem, Fade, Layer, LayerTransform, Paint, PathCmd, PointF, RectF, Rgba, Shape, Stroke,
    TextMeasure, TextStyle, WidgetId,
};

// Shared parts (Hints and the Map sheet).

/// The space between the parts of a page (`.jr-page-body` gap), in journal px.
pub(super) const PAGE_GAP: f32 = 14.0;
/// One wheel line in journal px (`SCROLL_STEP` of the deleted `pages.js`, as in Help).
const LINE_STEP: f32 = 48.0;

/// The text widths of the drawing context, for [`rich_text`].
pub(super) struct Measure<'a>(pub &'a Ctx<'a>);

impl TextMeasure for Measure<'_> {
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        self.0.width(text, style)
    }

    fn baseline(&self, style: &TextStyle) -> f32 {
        self.0.painter.baseline(style)
    }

    fn cap_height(&self, style: &TextStyle) -> f32 {
        self.0.painter.cap_height(style)
    }
}

/// The part of `rect` in `bounds`, if any.
pub(super) fn clip(rect: RectF, bounds: RectF) -> Option<RectF> {
    let x0 = rect.x.max(bounds.x);
    let y0 = rect.y.max(bounds.y);
    let x1 = (rect.x + rect.width).min(bounds.x + bounds.width);
    let y1 = (rect.y + rect.height).min(bounds.y + bounds.height);
    (x1 > x0 && y1 > y0).then(|| RectF::new(x0, y0, x1 - x0, y1 - y0))
}

/// True if `point` is in `rect`.
pub(super) fn contains(rect: RectF, point: PointF) -> bool {
    point.x >= rect.x
        && point.x < rect.x + rect.width
        && point.y >= rect.y
        && point.y < rect.y + rect.height
}

/// The vertical scroll of each page of a section, in device px.
/// The height of the fade at a scrolled edge of a page, in journal px.
const PAGE_FADE: f32 = 32.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct PageScroll {
    offsets: [f32; 2],
    max: [f32; 2],
    rects: [Option<RectF>; 2],
    /// Device px for each journal px at the last build.
    k: f32,
    /// Show this content range (device px from the top of the content) of a page at the
    /// next build.
    show: Option<(usize, f32, f32)>,
}

impl PageScroll {
    /// The offset of `page` for a content of `content` device px in `rect`; it keeps the
    /// offset in the new range.
    pub(super) fn fit(&mut self, page: usize, rect: RectF, content: f32, k: f32) -> f32 {
        let Some(slot) = self.offsets.get_mut(page) else {
            return 0.0;
        };
        let max = (content - rect.height).max(0.0);
        if let Some((_, top, bottom)) = self.show.filter(|(at, ..)| *at == page) {
            if top < *slot || bottom - top > rect.height {
                *slot = top;
            } else if bottom > *slot + rect.height {
                *slot = bottom - rect.height;
            }
            self.show = None;
        }
        *slot = slot.clamp(0.0, max);
        self.max[page] = max;
        self.rects[page] = Some(rect);
        self.k = k;
        *slot
    }

    /// Forgets the pages from `count` on (a build fitted fewer pages).
    pub(super) fn keep_pages(&mut self, count: usize) {
        for page in count..2 {
            self.rects[page] = None;
            self.max[page] = 0.0;
            self.offsets[page] = 0.0;
        }
    }

    /// The content of `page` is taller than the page.
    pub(super) fn scrolls(&self, page: usize) -> bool {
        self.max.get(page).is_some_and(|max| *max > 0.0)
    }

    /// The layer of the content of `page` in `rect`: it fades out at an edge that has more
    /// content past it, as the text of a dialog bubble (journal review 2). None when all
    /// the content shows.
    pub(super) fn fade_layer(&self, page: usize, rect: RectF) -> Option<Layer> {
        let offset = self.offset(page);
        let max = self.max.get(page).copied().unwrap_or(0.0);
        let band = PAGE_FADE * self.k;
        let top_band = if offset > 0.0 { band } else { 0.0 };
        let bottom_band = if offset < max { band } else { 0.0 };
        (top_band > 0.0 || bottom_band > 0.0).then_some(Layer {
            opacity: u8::MAX,
            filter: None,
            cache: None,
            transform: None,
            fade: Some(Fade {
                top: rect.y,
                bottom: rect.y + rect.height,
                top_band,
                bottom_band,
            }),
        })
    }

    /// The offset of `page` in device px.
    pub(super) fn offset(&self, page: usize) -> f32 {
        self.offsets.get(page).copied().unwrap_or(0.0)
    }

    /// Asks the next build to show the content range `top..bottom` of `page`.
    pub(super) const fn show(&mut self, page: usize, top: f32, bottom: f32) {
        self.show = Some((page, top, bottom));
    }

    /// Scrolls `page` by `delta` device px.
    pub(super) fn by(&mut self, page: usize, delta: f32) -> JournalInput {
        let Some(slot) = self.offsets.get_mut(page) else {
            return JournalInput::Unused;
        };
        let next = (*slot + delta).clamp(0.0, self.max[page]);
        if (next - *slot).abs() < f32::EPSILON {
            return JournalInput::Unused;
        }
        *slot = next;
        JournalInput::Used
    }

    /// A scroll action of `delta` journal px on the first page (the scroll box of the JS).
    pub(super) fn action(&mut self, delta: f32) -> JournalInput {
        self.by(0, delta * self.k)
    }

    /// A wheel turn of `dy` over `point`.
    pub(super) fn wheel(&mut self, point: PointF, dy: f32, unit: WheelUnit) -> JournalInput {
        let Some(page) = self
            .rects
            .iter()
            .position(|rect| rect.is_some_and(|rect| contains(rect, point)))
        else {
            return JournalInput::Unused;
        };
        let delta = match unit {
            WheelUnit::Pixels => dy,
            WheelUnit::Lines => dy * LINE_STEP * self.k,
        };
        self.by(page, delta)
    }

    /// A scroll action of the accessibility layer on `page`.
    pub(super) fn a11y(
        &mut self,
        page: usize,
        direction: ScrollDirection,
        big: bool,
    ) -> JournalInput {
        let height = self
            .rects
            .get(page)
            .copied()
            .flatten()
            .map_or(0.0, |rect| rect.height);
        let step = if big {
            height * 0.9
        } else {
            LINE_STEP * self.k
        };
        match direction {
            ScrollDirection::Up => self.by(page, -step),
            ScrollDirection::Down => self.by(page, step),
            ScrollDirection::Left | ScrollDirection::Right => JournalInput::Unused,
        }
    }
}

/// The height of a page head in device px: the title, and the subtitle under it.
pub(super) fn head_height(k: f32, subtitle: bool, look: &Look) -> f32 {
    let k = k * look.unit;
    let title = 15.0 * LINE_HEIGHT_EM * k;
    if subtitle && !look.inline_heads {
        title + 2.0 * k + 14.0 * LINE_HEIGHT_EM * k
    } else {
        title
    }
}

/// A page head (`pageHead`): the title in capitals and an optional subtitle.
pub(super) fn page_head(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    at: PointF,
    title: &str,
    subtitle: Option<&str>,
    look: &Look,
) {
    let ctx = &Ctx {
        s: ctx.s * look.unit,
        ..*ctx
    };
    let k = ctx.s;
    let title_line = 15.0 * LINE_HEIGHT_EM * k;
    let head = Text::new(ctx, title, FontRole::UiBold, 15.0, look.head);
    let end = at.x + ctx.text_width(&head);
    items.push(ctx.text(at.x, at.y + title_line / 2.0, head));
    if let Some(subtitle) = subtitle.filter(|_| look.inline_heads) {
        let note = Text::new(ctx, subtitle, FontRole::Ui, 14.0, look.note);
        items.push(ctx.text(end + 12.0 * k, at.y + title_line / 2.0, note));
    } else if let Some(subtitle) = subtitle {
        let sub_line = 14.0 * LINE_HEIGHT_EM * k;
        items.push(ctx.text(
            at.x,
            at.y + title_line + 2.0 * k + sub_line / 2.0,
            Text::new(ctx, subtitle, FontRole::Ui, 14.0, look.note),
        ));
    }
}

/// A rule of 1 px across `width` at `y` (`.jr-rule`).
pub(super) fn rule(items: &mut Vec<DrawItem>, k: f32, x: f32, y: f32, width: f32, look: &Look) {
    items.push(DrawItem::Fill {
        shape: Shape::Rect(RectF::new(x, y, width, k)),
        paint: Paint::Solid(look.rule),
    });
}

/// The text of an empty list (`.jr-empty`: 0.9 em of the paper text, ink text color).
pub(super) fn empty_text(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    metrics: &PeopleMetrics,
    at: PointF,
    width: f32,
    words: &str,
    look: &Look,
) {
    let style = TextStyle {
        size_px: metrics.line.size_px * 0.9,
        ..metrics.line
    };
    items.push(ctx.text(
        at.x,
        at.y + empty_height(metrics) / 2.0,
        Text {
            words,
            role: FontRole::Paper,
            style,
            color: look.note,
            max_width: Some(width),
        },
    ));
}

/// The height of [`empty_text`].
pub(super) fn empty_height(metrics: &PeopleMetrics) -> f32 {
    metrics.line_height * 0.9
}

/// The People metrics of a page `width` device px wide.
pub(super) fn page_metrics(look: &Look, width: f32, k: f32) -> PeopleMetrics {
    device_metrics(&look.sizes, width / k.max(f32::EPSILON), k)
}

// The Hints section.

/// The ids of the Hints section.
pub mod hint_ids {
    use super::ids::HINTS_FIRST;
    /// The page heads: `HEAD + page`.
    pub const HEAD: u64 = HINTS_FIRST;
    /// The texts of an empty list: `EMPTY + page`.
    pub const EMPTY: u64 = HINTS_FIRST + 2;
    /// The request lists: `LIST + page`.
    pub const LIST: u64 = HINTS_FIRST + 4;
    /// The requests: `CARD + index` (open first, then done), up to 9699.
    pub const CARD: u64 = HINTS_FIRST + 20;
    pub const LAST: u64 = HINTS_FIRST + 199;
}

/// The widget id of the request `index` (open requests first), if it has one.
#[must_use]
pub fn card_id(index: usize) -> Option<WidgetId> {
    let id = hint_ids::CARD.checked_add(u64::try_from(index).ok()?)?;
    (id <= hint_ids::LAST).then_some(WidgetId(id))
}

fn page_widget(base: u64, page: usize) -> WidgetId {
    WidgetId(base + u64::try_from(page).unwrap_or(0))
}

/// The page of a list id.
fn list_page(id: WidgetId) -> Option<usize> {
    let page = usize::try_from(id.0.checked_sub(hint_ids::LIST)?).ok()?;
    (page < 2).then_some(page)
}

/// The view state of the Hints section: the scroll of each page and the place of each
/// request of the last build.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HintsSection {
    scroll: PageScroll,
    /// The widget focus of the last build.
    focus: Option<WidgetId>,
    /// For each request id of the last build: its page and its content range (device px
    /// from the top of the content).
    cards: Vec<(WidgetId, usize, f32, f32)>,
}

/// One request card, measured.
struct Card<'a> {
    request: &'a HintRequest,
    done: bool,
    id: Option<WidgetId>,
    /// The height of the name row (with the stamp).
    head: f32,
    height: f32,
}

/// One part of a page, top to bottom.
enum Block<'a> {
    Head { title: &'static str, sub: String },
    Empty(&'static str),
    Card(Card<'a>),
    Rule,
}

/// The stamp "Done" (`.jr-stamp`): its text style, width and height in device px.
fn stamp(ctx: &Ctx<'_>) -> (TextStyle, f32, f32) {
    let k = ctx.s;
    let mut style = ctx.style(FontRole::UiBold, 14.0);
    style.letter_spacing_em = 0.14;
    let words = da_i18n::text("journal-done-stamp").to_uppercase();
    let width = ctx.width(&words, &style) + (10.0 + 11.0 + 5.0) * k;
    let height = (14.0 + 5.0 + 3.0 + 5.0) * k;
    (style, width, height)
}

/// The angle of the stamp "Done" (`.jr-stamp`), or its mirror, in degrees.
const STAMP_ANGLE: f32 = -8.0;
/// How far the stamp "Done" can turn (degrees) and move (journal px) from its place.
const STAMP_TURN: f32 = 4.0;
const STAMP_SHIFT_X: f32 = 4.0;
const STAMP_SHIFT_Y: f32 = 2.0;

/// Four values from −1 to 1 that stay the same for the request of the journal line
/// `entry` (a `SplitMix64` hash).
fn stamp_jitter(entry: usize) -> [f32; 4] {
    let mut state = (entry as u64).wrapping_add(0x5354_414D_5000);
    [0; 4].map(|_| {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        #[expect(clippy::cast_precision_loss, reason = "24 bits fit in f32")]
        let part = (z >> 40) as f32 / 16_777_216.0;
        part * 2.0 - 1.0
    })
}

/// Draws the stamp "Done" from `left`, centered on `mid`, turned −8° (`.jr-stamp`) or +8°,
/// then turned and moved by an amount that the request of the journal line `entry` picks.
fn draw_stamp(out: &mut Vec<DrawItem>, ctx: &Ctx<'_>, left: f32, mid: f32, entry: usize) {
    let k = ctx.s;
    let [turn, shift_x, shift_y, mirror] = stamp_jitter(entry);
    let angle = if mirror < 0.0 {
        -STAMP_ANGLE
    } else {
        STAMP_ANGLE
    };
    let (left, mid) = (
        left + shift_x * STAMP_SHIFT_X * k,
        mid + shift_y * STAMP_SHIFT_Y * k,
    );
    let (style, width, height) = stamp(ctx);
    let rect = RectF::new(left, mid - height / 2.0, width, height);
    out.push(DrawItem::PushLayer(Layer {
        opacity: 255,
        filter: None,
        cache: None,
        transform: Some(LayerTransform {
            center: PointF::new(left + width / 2.0, mid),
            degrees: angle + turn * STAMP_TURN,
            ..LayerTransform::NONE
        }),
        fade: None,
    }));
    out.push(DrawItem::Stroke {
        shape: round_rect(inset(rect, 1.25 * k), 4.75 * k),
        stroke: Stroke::new(2.5 * k, Paint::Solid(rgba(122, 62, 28, 0.75))),
    });
    out.push(ctx.text(
        rect.x + 13.5 * k,
        rect.y + (2.5 + 5.0 + 7.0) * k,
        Text {
            words: da_i18n::text("journal-done-stamp"),
            role: FontRole::UiBold,
            style,
            color: rgba(122, 62, 28, 0.85),
            max_width: None,
        },
    ));
    out.push(DrawItem::PopLayer);
}

/// The paragraphs of `texts` from `top`; gives their height (each paragraph with its
/// padding).
fn paragraphs(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    (metrics, look): (&PeopleMetrics, &Look),
    texts: &[String],
    left: f32,
    top: f32,
) -> f32 {
    let measure = Measure(ctx);
    let mut y = top;
    for text in texts {
        y += rich_text(
            items,
            text,
            left,
            y,
            metrics.body_width,
            &RichLines::of(metrics, look),
            &measure,
        );
        y += metrics.line_padding_bottom;
    }
    y - top
}

impl<'a> Card<'a> {
    fn new(
        ctx: &Ctx<'_>,
        (metrics, look): (&PeopleMetrics, &Look),
        request: &'a HintRequest,
        done: bool,
        id: Option<WidgetId>,
    ) -> Self {
        let head = if done && !look.hologram {
            metrics.name_line_height.max(stamp(ctx).2)
        } else {
            metrics.name_line_height
        };
        let mut scratch = Vec::new();
        let mut text = head
            + metrics.head_padding_bottom
            + paragraphs(&mut scratch, ctx, (metrics, look), &request.ask, 0.0, 0.0);
        if done && !request.then.is_empty() {
            text += metrics.talk_padding_top
                + metrics.talk_line_height
                + paragraphs(&mut scratch, ctx, (metrics, look), &request.then, 0.0, 0.0);
        }
        Self {
            request,
            done,
            id,
            head,
            height: text.max(metrics.mini_map_height),
        }
    }

    /// The head of the card: the name of the person, or "Note to self" for a thought of the
    /// hero (a request of Indy).
    fn who(&self) -> String {
        if self.request.key == da_frontend::Speaker::Hero {
            da_i18n::text("journal-note-to-self").to_owned()
        } else {
            self.request.label.name.clone()
        }
    }

    /// The accessible name: the person, the request and, for a done request, the answer.
    fn name(&self) -> String {
        let mut name = format!(
            "{}: {}",
            self.who(),
            crate::mention::plain(&self.request.ask.join(" "))
        );
        if self.done {
            name.push(' ');
            name.push_str(da_i18n::text("journal-done-sentence"));
            if !self.request.then.is_empty() {
                let then = crate::mention::plain(&self.request.then.join(" "));
                name.push(' ');
                name.push_str(&da_i18n::text_with(
                    "journal-then-inline",
                    &[("then", then.as_str().into())],
                ));
            }
        }
        name
    }

    /// Draws the card from `at` in `width`; gives the accessible name of the mini map.
    #[expect(
        clippy::too_many_arguments,
        reason = "the card needs the page data and its place"
    )]
    fn draw(
        &self,
        out: &mut Vec<DrawItem>,
        ctx: &Ctx<'_>,
        look: &Look,
        metrics: &PeopleMetrics,
        maps: &MiniMaps,
        face_tile: Option<u16>,
        at: PointF,
        width: f32,
    ) -> String {
        let k = ctx.s;
        let mini = look.sizes.mini_map * k;
        let map_name = mini_map(
            out,
            ctx,
            maps,
            self.request.map_cell,
            face_tile,
            RectF::new(at.x, at.y + 4.0 * k, mini, mini),
            &self.request.label.name,
        );
        let x = at.x + width - metrics.body_width;
        let who = self.who();
        let name = Text {
            words: &who,
            role: FontRole::Item,
            style: metrics.name,
            color: look.head,
            max_width: Some(metrics.body_width),
        };
        let name_width = ctx.text_width(&name).min(metrics.body_width);
        out.push(ctx.text(x, at.y + self.head / 2.0, name));
        let stamp_x = x + name_width + 10.0 * k;
        if self.done && look.hologram {
            super::holo_chart::done_label(out, ctx, stamp_x, at.y + self.head / 2.0, look.unit);
        } else if self.done {
            draw_stamp(
                out,
                ctx,
                stamp_x,
                at.y + self.head / 2.0,
                self.request.entry,
            );
        }
        let top = at.y + self.head + metrics.head_padding_bottom;
        let mut ask = Vec::new();
        let ask_height = paragraphs(&mut ask, ctx, (metrics, look), &self.request.ask, x, top);
        if self.done {
            // `.jr-ask.is-done`: 60 % opacity and a line through each line.
            out.push(DrawItem::PushLayer(Layer {
                opacity: 153,
                filter: None,
                cache: None,
                transform: None,
                fade: None,
            }));
            let strikes: Vec<DrawItem> = ask
                .iter()
                .filter_map(|item| match item {
                    DrawItem::Text(line) => {
                        let width: f32 = line
                            .spans
                            .iter()
                            .map(|span| ctx.width(&span.text, &span.style))
                            .sum();
                        let y = line.origin.y + metrics.line.size_px * LINE_HEIGHT_EM * 0.55;
                        Some(strike(k * look.unit, line.origin.x, y, width, look.strike))
                    }
                    _ => None,
                })
                .collect();
            out.extend(ask);
            out.extend(strikes);
            out.push(DrawItem::PopLayer);
        } else {
            out.extend(ask);
        }
        if self.done && !self.request.then.is_empty() {
            let mut y = top + ask_height + metrics.talk_padding_top;
            out.push(ctx.text(
                x,
                y + metrics.talk_line_height / 2.0,
                Text {
                    words: da_i18n::text("journal-then"),
                    role: FontRole::Label,
                    style: metrics.talk,
                    color: look.label,
                    max_width: None,
                },
            ));
            y += metrics.talk_line_height;
            paragraphs(out, ctx, (metrics, look), &self.request.then, x, y);
        }
        map_name
    }
}

/// A line through a text line (`text-decoration: line-through`).
fn strike(k: f32, x: f32, y: f32, width: f32, color: Rgba) -> DrawItem {
    DrawItem::Stroke {
        shape: Shape::Path(vec![
            PathCmd::MoveTo(PointF::new(x, y)),
            PathCmd::LineTo(PointF::new(x + width, y)),
        ]),
        stroke: Stroke::new(k, Paint::Solid(color)),
    }
}

impl HintsSection {
    /// The page of a request id and its content range at the last build.
    fn card(&self, id: WidgetId) -> Option<(usize, f32, f32)> {
        self.cards
            .iter()
            .find(|card| card.0 == id)
            .map(|&(_, page, top, bottom)| (page, top, bottom))
    }

    /// The scroll offset of `page` in device px.
    #[must_use]
    pub fn offset(&self, page: usize) -> f32 {
        self.scroll.offset(page)
    }
}

/// Adds the cards of `list` to `blocks`, with a rule between two cards.
fn push_cards<'a>(
    blocks: &mut Vec<Block<'a>>,
    ctx: &Ctx<'_>,
    metrics: (&PeopleMetrics, &Look),
    list: &'a [HintRequest],
    done: bool,
    first: usize,
) {
    for (index, request) in list.iter().enumerate() {
        if index > 0 {
            blocks.push(Block::Rule);
        }
        blocks.push(Block::Card(Card::new(
            ctx,
            metrics,
            request,
            done,
            card_id(first + index),
        )));
    }
}

/// The parts of each page of `form`.
fn page_blocks<'a>(
    ctx: &Ctx<'_>,
    metrics: &[PeopleMetrics],
    look: &Look,
    form: Form,
    open: &'a [HintRequest],
    done: &'a [HintRequest],
) -> Vec<Vec<Block<'a>>> {
    let first = (&metrics[0], look);
    match form {
        Form::Book => {
            let mut left = vec![Block::Head {
                title: da_i18n::text("journal-open-requests"),
                sub: da_i18n::text_with("journal-to-do", &[("count", open.len().into())]),
            }];
            if open.is_empty() {
                left.push(Block::Empty(da_i18n::text("journal-nobody-asks")));
            }
            push_cards(&mut left, ctx, first, open, false, 0);
            let mut right = vec![Block::Head {
                title: da_i18n::text("journal-done-head"),
                sub: da_i18n::text_with("journal-done-count", &[("count", done.len().into())]),
            }];
            if done.is_empty() {
                right.push(Block::Empty(da_i18n::text("journal-no-request-done")));
            }
            let second = (metrics.get(1).unwrap_or(first.0), look);
            push_cards(&mut right, ctx, second, done, true, open.len());
            vec![left, right]
        }
        Form::Page => {
            let mut one = vec![Block::Head {
                title: da_i18n::text("journal-requests"),
                sub: da_i18n::text_with(
                    "journal-requests-count",
                    &[("open", open.len().into()), ("done", done.len().into())],
                ),
            }];
            if open.is_empty() && done.is_empty() {
                one.push(Block::Empty(da_i18n::text("journal-requests-empty")));
            } else {
                if open.is_empty() {
                    one.push(Block::Empty(da_i18n::text("journal-nobody-asks")));
                }
                push_cards(&mut one, ctx, first, open, false, 0);
                if !done.is_empty() {
                    one.push(Block::Rule);
                    push_cards(&mut one, ctx, first, done, true, open.len());
                }
            }
            vec![one]
        }
    }
}

impl SectionBody for HintsSection {
    fn reset(&mut self) {
        *self = Self::default();
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one pass over the parts of each page keeps their order clear"
    )]
    fn build(&mut self, view: &SectionView<'_>) -> SectionOut {
        let ctx = view.ctx;
        let k = ctx.s;
        let look = view.look;
        let journal = view.journal;
        let mut out = SectionOut {
            pages: vec![Vec::new(); view.pages.len()],
            caption: da_i18n::text("journal-hints-caption").to_owned(),
            ..SectionOut::default()
        };
        if view.pages.is_empty() {
            return out;
        }
        let requests = hint_requests(journal.lines, journal.requests);
        let maps = MiniMaps::new(journal.map, journal.has_map, view.terrains, look);
        let metrics: Vec<PeopleMetrics> = view
            .pages
            .iter()
            .map(|page| page_metrics(look, page.width, k))
            .collect();
        let pages = page_blocks(
            ctx,
            &metrics,
            look,
            view.form,
            &requests.open,
            &requests.done,
        );
        let gap = PAGE_GAP * k;

        // A new focus on a request: show it.
        if view.focus != self.focus
            && let Some((page, top, bottom)) = view.focus.and_then(|id| self.card(id))
        {
            self.scroll.show(page, top, bottom);
        }
        self.focus = view.focus;
        self.cards.clear();

        let mut focus_order = 0_u32;
        for (page, ((blocks, &rect), page_metrics)) in
            pages.iter().zip(view.pages).zip(&metrics).enumerate()
        {
            let heights: Vec<f32> = blocks
                .iter()
                .map(|block| match block {
                    Block::Head { .. } => head_height(k, true, look),
                    Block::Empty(_) => empty_height(page_metrics),
                    Block::Card(card) => card.height,
                    Block::Rule => k,
                })
                .collect();
            #[expect(clippy::cast_precision_loss, reason = "a few blocks")]
            let gaps = heights.len().saturating_sub(1) as f32 * gap;
            let bottom = match view.form {
                Form::Book => 0.0,
                Form::Page => look.page_bottom * k,
            };
            let content = heights.iter().sum::<f32>() + gaps + bottom;
            let offset = self.scroll.fit(page, rect, content, k);

            let fade = self.scroll.fade_layer(page, rect);
            let mut items = vec![DrawItem::PushClip(Shape::Rect(rect))];
            items.extend(fade.map(DrawItem::PushLayer));
            let mut nodes = Vec::new();
            let mut cards = Vec::new();
            let mut y = 0.0;
            for (block, &height) in blocks.iter().zip(&heights) {
                let at = PointF::new(rect.x, rect.y + y - offset);
                let visible = at.y + height >= rect.y && at.y <= rect.y + rect.height;
                let bounds = RectF::new(at.x, at.y, rect.width, height);
                match block {
                    Block::Head { title, sub } => {
                        if visible {
                            page_head(&mut items, ctx, at, title, Some(sub), look);
                        }
                        nodes.push(
                            A11yNode::new(page_widget(hint_ids::HEAD, page), A11yRole::Heading)
                                .with_name(format!("{title}, {sub}"))
                                .with_bounds(bounds.round_out()),
                        );
                    }
                    Block::Empty(words) => {
                        if visible {
                            empty_text(&mut items, ctx, page_metrics, at, rect.width, words, look);
                        }
                        nodes.push(
                            A11yNode::new(page_widget(hint_ids::EMPTY, page), A11yRole::Label)
                                .with_name(*words)
                                .with_bounds(bounds.round_out()),
                        );
                    }
                    Block::Card(card) => {
                        let face_tile = (journal.face)(card.request.key);
                        out.tiles.extend(face_tile);
                        // The mini map also gives the accessible name; out of view it
                        // draws into a scratch list.
                        let mut scratch = Vec::new();
                        let target = if visible { &mut items } else { &mut scratch };
                        let map_name = card.draw(
                            target,
                            ctx,
                            look,
                            page_metrics,
                            &maps,
                            face_tile,
                            at,
                            rect.width,
                        );
                        if let Some(id) = card.id {
                            self.cards.push((id, page, y, y + height));
                            if let Some(shown) = clip(bounds, rect) {
                                out.hits.push(hit(id, shown, 2, Some(focus_order)));
                            }
                            focus_order += 1;
                            if view.focus == Some(id) {
                                out.focus = Some(id);
                                // Over the section picture, as the ring of the Map sheet.
                                out.focus_mark = in_open_wrappers(&items, |mark| {
                                    mark.push(focus_ring(ctx, inset(bounds, -4.0 * k), 6.0 * k));
                                });
                            }
                            let mut node = A11yNode::new(id, A11yRole::ListItem)
                                .with_name(card.name())
                                .with_bounds(bounds.round_out());
                            node.description = Some(map_name);
                            node.focusable = true;
                            cards.push(node);
                        }
                    }
                    Block::Rule => {
                        if visible {
                            rule(&mut items, k, at.x, at.y, rect.width, look);
                        }
                    }
                }
                y += height + gap;
            }
            if fade.is_some() {
                items.push(DrawItem::PopLayer);
            }
            items.push(DrawItem::PopClip);
            out.items.extend(items);
            let list_name = match (view.form, page) {
                (Form::Page, _) => da_i18n::text("journal-requests"),
                (Form::Book, 0) => da_i18n::text("journal-open-requests"),
                (Form::Book, _) => da_i18n::text("journal-done-requests"),
            };
            let mut list = A11yNode::new(page_widget(hint_ids::LIST, page), A11yRole::List)
                .with_name(list_name)
                .with_bounds(rect.round_out())
                .with_children(cards);
            list.scrollable = self.scroll.scrolls(page);
            if let Some(slot) = out.pages.get_mut(page) {
                slot.extend(nodes);
                slot.push(list);
            }
        }
        self.scroll.keep_pages(view.pages.len().min(2));
        out.scrolls = view.form == Form::Page && self.scroll.scrolls(0);
        out.tiles.sort_unstable();
        out.tiles.dedup();
        out
    }

    fn scroll(&mut self, delta: f32) -> JournalInput {
        self.scroll.action(delta)
    }

    fn leaves_at(&self, direction: Direction) -> bool {
        direction == Direction::Left || self.scroll.offset(0) <= 0.0
    }

    fn wheel(&mut self, point: PointF, dy: f32, unit: WheelUnit) -> JournalInput {
        self.scroll.wheel(point, dy, unit)
    }

    fn click(&mut self, id: WidgetId) -> JournalInput {
        if self.card(id).is_some() {
            JournalInput::Used
        } else {
            JournalInput::Unused
        }
    }

    fn a11y_action(&mut self, action: &A11yAction) -> JournalInput {
        match *action {
            A11yAction::Scroll {
                id,
                direction,
                page,
            } => list_page(id).map_or(JournalInput::Unused, |at| {
                self.scroll.a11y(at, direction, page)
            }),
            A11yAction::ScrollIntoView(id) | A11yAction::Focus(id) => match self.card(id) {
                Some((page, top, bottom)) => {
                    self.scroll.show(page, top, bottom);
                    JournalInput::Used
                }
                None => JournalInput::Unused,
            },
            A11yAction::Activate(_)
            | A11yAction::Increment(_)
            | A11yAction::Decrement(_)
            | A11yAction::SetValue { .. } => JournalInput::Unused,
        }
    }
}

#[cfg(test)]
#[path = "sections_tests.rs"]
mod tests;
