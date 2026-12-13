//! The book of the journal: the two forms and their geometry (`chooseForm` of
//! `journal.js`), the top bar, the leather, the page blocks, the pages, the tabs with their
//! fasteners, the brass corners and the decorations that a seed picks once for each game
//! (`pickDecorations`). Sizes are journal px (the CSS px of `journal.css`); the scale of the
//! journal turns them into device px.

use std::f32::consts::PI;

use crate::a11y::{A11yNode, A11yRole};
use crate::hit::HitRegion;
use crate::hud::Symbol;
use crate::hud::draw::{Ctx, LINE_HEIGHT_EM, Text, boxed, focus_ring, hit, hit_circle};
use crate::input::detect::InputKind;
use crate::input::prompts::PromptSymbol;
use crate::input::symbols::KeyCap;
use crate::layout::Layout;
use crate::theme::{FontRole, gold, ink, panel, paper, rgba, text};
use crate::{
    CacheKey, Dash, DrawItem, GradientStop, IntRect, Layer, LineCap, LinePattern, NoiseKind, Paint,
    PathCmd, PointF, Radii, RectF, Rgba, Rotation, Shadow, Shape, Stroke, WidgetId,
};

use super::map_sheet::PAGE_SHEET_ROOM;
use super::{
    Form, JournalPrompts, JournalView, Section, SectionOut, caption_node, ids, page_id, tab_id,
};

/// The smallest side padding of a page in the page form, in journal px.
const PAGE_MIN_SIDE: f32 = 8.0;

/// The book form in journal px (`BOOK` of `journal.js`).
const BOOK_WIDTH: f32 = 1408.0;
const BOOK_HEIGHT: f32 = 836.0;
const BOOK_MIN_SCALE: f32 = 0.62;
const BOOK_MAX_SCALE: f32 = 1.2;
/// The page form (`PAGE`).
const PAGE_MAX_WIDTH: f32 = 640.0;
const PAGE_WIDE_FROM: f32 = 700.0;
const PAGE_MAX_SCALE: f32 = 1.5;
/// The heights of the top bar (`BAR_HEIGHT`).
const BAR_BOOK: f32 = 72.0;
const BAR_PAGE: f32 = 60.0;

/// The colors of the tabs (`TAB_COLORS`).
const fn tab_color(section: Section) -> Rgba {
    match section {
        Section::People => Rgba::rgb(0xEF, 0xE0, 0xBC),
        Section::Hints => Rgba::rgb(0xE9, 0xD2, 0xA0),
        Section::Map => Rgba::rgb(0xD6, 0xD3, 0xA6),
    }
}

/// The background of the journal screen (`.journal`).
const BACKGROUND: Rgba = Rgba::rgb(0x0F, 0x0C, 0x09);

/// The base of the cache keys of the journal shadows.
const KEY_BASE: u64 = 0x4A52_0000_0000;

// Decorations.

/// The tone of a paper clip (`CLIP_TONES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Steel,
    Brass,
}

/// The clips of one page: on the outer edge and on the top edge, each at a place from 0
/// to 1 along its edge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PageDecorations {
    pub outer: Option<f32>,
    pub top: Option<(f32, Tone)>,
}

/// The coffee ring across the gutter: the space under it in journal px and its rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coffee {
    pub bottom: f32,
    pub rotation: f32,
}

/// The decorations of one game (`pickDecorations` of `journal.js`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Decorations {
    pub left: PageDecorations,
    pub right: PageDecorations,
    pub coffee: Option<Coffee>,
    pub ticket: bool,
    pub note: bool,
    pub thread: bool,
}

/// The random source of `journal.js` (`random`, the "mulberry32" generator), so that a
/// seed gives the same decorations as in the JS UI.
struct Random(u32);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 0x3D));
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a value from 0 to 1 fits in f32"
        )]
        let value = (f64::from(t ^ (t >> 14)) / 4_294_967_296.0) as f32;
        value
    }

    fn maybe(&mut self, chance: f32) -> bool {
        self.next() < chance
    }
}

/// The decorations of the seed `seed`.
#[must_use]
pub fn pick_decorations(seed: u32) -> Decorations {
    let mut random = Random(seed);
    let page = |random: &mut Random| {
        let outer = random.maybe(0.6).then(|| 0.2 + random.next() * 0.6);
        let top = random.maybe(0.6).then(|| {
            let at = 0.15 + random.next() * 0.6;
            let tone = if random.maybe(0.5) {
                Tone::Brass
            } else {
                Tone::Steel
            };
            (at, tone)
        });
        PageDecorations { outer, top }
    };
    let left = page(&mut random);
    let right = page(&mut random);
    let coffee = random.maybe(0.5).then(|| Coffee {
        bottom: 70.0 + random.next() * 200.0,
        rotation: -30.0 + random.next() * 60.0,
    });
    Decorations {
        left,
        right,
        coffee,
        ticket: random.maybe(0.7),
        note: random.maybe(0.7),
        thread: random.maybe(0.7),
    }
}

/// A new seed after `seed` (the JS UI took a new random seed when the journal got shorter).
#[must_use]
pub fn next_seed(seed: u32) -> u32 {
    let mut random = Random(seed);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a value from 0 to 1 times 2^32 fits in u32"
    )]
    let next = (f64::from(random.next()) * 4_294_967_296.0) as u32;
    next
}

// Geometry.

/// The geometry of the journal for one window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub form: Form,
    /// The scale of the journal (CSS px for each journal px).
    pub scale: f32,
    /// The device pixel ratio.
    pub dpr: f32,
    /// Device px for each journal px.
    pub k: f32,
    /// The top left corner of the journal (`.jr-scaler`), in device px.
    pub origin: PointF,
    /// The size of the journal, in journal px.
    pub width: f32,
    pub height: f32,
    /// The window and its safe area, in CSS px.
    pub window: RectF,
    pub safe: RectF,
    /// The height of the top bar, in CSS px.
    pub bar: f32,
    /// The gamepad lifts the top tabs (`.is-lifted`).
    pub lifted: bool,
}

impl Frame {
    /// The form and the scale for the window of `layout` (`chooseForm`).
    #[must_use]
    pub fn new(layout: &Layout, input: InputKind) -> Self {
        let viewport = &layout.viewport;
        #[expect(clippy::cast_possible_truncation, reason = "window sizes fit in f32")]
        let (w, h, dpr) = (
            viewport.width as f32,
            viewport.height as f32,
            viewport.dpr as f32,
        );
        #[expect(clippy::cast_possible_truncation, reason = "insets fit in f32")]
        let inset = |value: f64| (value as f32).max(0.0);
        let area = viewport.safe_area;
        let safe = RectF::new(
            inset(area.left),
            inset(area.top),
            (w - inset(area.left) - inset(area.right)).max(0.0),
            (h - inset(area.top) - inset(area.bottom)).max(0.0),
        );
        let book_scale = (safe.width / BOOK_WIDTH)
            .min((safe.height - BAR_BOOK) / BOOK_HEIGHT)
            .min(BOOK_MAX_SCALE);
        let (form, scale, width, height, bar) =
            if book_scale >= BOOK_MIN_SCALE && safe.width >= safe.height - BAR_BOOK {
                (Form::Book, book_scale, BOOK_WIDTH, BOOK_HEIGHT, BAR_BOOK)
            } else {
                let page_height = safe.height - BAR_PAGE;
                let scale = if safe.width >= PAGE_WIDE_FROM {
                    (safe.width / 560.0)
                        .min(page_height / 800.0)
                        .clamp(1.0, PAGE_MAX_SCALE)
                } else {
                    1.0
                };
                (
                    Form::Page,
                    scale,
                    (safe.width / scale).min(PAGE_MAX_WIDTH),
                    page_height / scale,
                    BAR_PAGE,
                )
            };
        let free = safe.height - bar - height * scale;
        let origin = PointF::new(
            (safe.x + safe.width / 2.0 - width * scale / 2.0) * dpr,
            (safe.y + bar + (free / 2.0).max(0.0)) * dpr,
        );
        Self {
            form,
            scale,
            dpr,
            k: scale * dpr,
            origin,
            width,
            height,
            window: RectF::new(0.0, 0.0, w, h),
            safe,
            bar,
            lifted: form == Form::Page && input == InputKind::Gamepad,
        }
    }

    /// A point in journal px, in device px.
    #[must_use]
    pub fn pt(&self, x: f32, y: f32) -> PointF {
        PointF::new(self.origin.x + x * self.k, self.origin.y + y * self.k)
    }

    /// A rect in journal px, in device px.
    #[must_use]
    pub fn rect(&self, rect: RectF) -> RectF {
        RectF::new(
            self.origin.x + rect.x * self.k,
            self.origin.y + rect.y * self.k,
            rect.width * self.k,
            rect.height * self.k,
        )
    }

    /// The drawing context of the book: `s` is [`Self::k`].
    #[must_use]
    pub fn ctx<'a>(&self, view: &'a JournalView<'a>) -> Ctx<'a> {
        Ctx {
            layout: view.layout,
            dpr: f64::from(self.dpr),
            s: self.k,
            painter: view.painter,
        }
    }

    /// The leather cover (`.jr-book`), in journal px.
    #[must_use]
    pub fn book(&self) -> RectF {
        match self.form {
            Form::Book => RectF::new(64.0, 8.0, 1280.0, 788.0),
            Form::Page => {
                let top = if self.lifted { 48.0 } else { 34.0 };
                RectF::new(10.0, top, self.width - 20.0, self.height - top)
            }
        }
    }

    /// The paper pages (`.jr-page`), in journal px.
    #[must_use]
    pub fn pages(&self) -> Vec<RectF> {
        let book = self.book();
        match self.form {
            Form::Book => {
                let width = (book.width - 48.0 - 28.0) / 2.0;
                let (x, y, h) = (book.x + 24.0 + 14.0, book.y + 22.0, book.height - 44.0);
                vec![
                    RectF::new(x, y, width, h),
                    RectF::new(x + width, y, width, h),
                ]
            }
            Form::Page => vec![RectF::new(
                book.x + 8.0,
                book.y + 10.0,
                (book.width - 26.0).max(0.0),
                (book.height - 10.0).max(0.0),
            )],
        }
    }

    /// The height of a page footer with its gap (`.jr-foot`, gap 12).
    #[must_use]
    pub const fn footer_height(&self) -> f32 {
        match self.form {
            Form::Book => 36.0,
            Form::Page => 44.0,
        }
    }

    /// The content of each page (`.jr-page-body`), in journal px. With `footer`, the page
    /// keeps the room of the footer at the bottom.
    #[must_use]
    pub fn content(&self, footer: bool) -> Vec<RectF> {
        let (top, right, bottom, left) = match self.form {
            Form::Book => (34.0, 40.0, 22.0, 40.0),
            Form::Page => (40.0, 18.0, 12.0, 22.0),
        };
        // A narrow page gives the map sheet room from its side padding, down to
        // `PAGE_MIN_SIDE` at each side (answer A56).
        let narrow = |page: RectF| {
            if self.form != Form::Page {
                return (left, right);
            }
            let sides = left + right;
            let short = (PAGE_SHEET_ROOM - (page.width - sides)).max(0.0);
            let cut = short.min(sides - 2.0 * PAGE_MIN_SIDE);
            (left - cut * left / sides, right - cut * right / sides)
        };
        let foot = if footer {
            self.footer_height() + 12.0
        } else {
            0.0
        };
        self.pages()
            .into_iter()
            .map(|page| {
                let (left, right) = narrow(page);
                RectF::new(
                    page.x + left,
                    page.y + top,
                    (page.width - left - right).max(0.0),
                    (page.height - top - bottom - foot).max(0.0),
                )
            })
            .collect()
    }

    /// The footer row of each page, in journal px.
    #[must_use]
    pub fn footers(&self) -> Vec<RectF> {
        let height = self.footer_height();
        self.content(true)
            .into_iter()
            .map(|content| {
                RectF::new(
                    content.x,
                    content.y + content.height + 12.0,
                    content.width,
                    height,
                )
            })
            .collect()
    }

    /// [`Self::content`] in device px.
    #[must_use]
    pub fn content_rects(&self, footer: bool) -> Vec<RectF> {
        self.content(footer)
            .into_iter()
            .map(|rect| self.rect(rect))
            .collect()
    }
}

// Building.

/// What the frame needs of the screen state.
pub struct FrameState<'a> {
    pub section: Section,
    pub input: InputKind,
    pub prompts: &'a JournalPrompts,
    pub focus: Option<WidgetId>,
    pub decorations: &'a Decorations,
}

/// The parts of the screen before the section content.
pub struct Begun {
    items: Vec<DrawItem>,
    hits: Vec<HitRegion>,
    bar: Vec<A11yNode>,
    /// Where the closed tabs go in [`Self::items`]: on the cover, under the pages.
    tabs_at: usize,
}

/// The whole screen.
pub struct Finished {
    pub items: Vec<DrawItem>,
    pub hits: Vec<HitRegion>,
    pub node: A11yNode,
    pub focus: Option<WidgetId>,
    pub tiles: Vec<u16>,
    pub miniatures: Vec<u16>,
    pub bounds: IntRect,
    pub focus_order: Vec<WidgetId>,
}

/// The background, the top bar, the cover, the page blocks, the pages and their
/// decorations: all that goes under the section content.
#[must_use]
pub fn begin(frame: &Frame, state: &FrameState<'_>, view: &JournalView<'_>) -> Begun {
    let d = frame.dpr;
    let window = frame.window;
    let mut items = vec![DrawItem::Fill {
        shape: Shape::Rect(RectF::new(0.0, 0.0, window.width * d, window.height * d)),
        paint: Paint::Solid(BACKGROUND),
    }];
    let mut hits = vec![hit(
        ids::SCREEN,
        RectF::new(0.0, 0.0, window.width * d, window.height * d),
        0,
        None,
    )];
    let bar = top_bar(&mut items, &mut hits, frame, state, view);
    cover(&mut items, frame);
    // The brass corners hold the cover: under the pages and the tabs.
    brass_corners(&mut items, frame);
    let tabs_at = items.len();
    for (rect, left) in stack_rects(frame) {
        stack(&mut items, frame, rect, left);
    }
    for (index, page) in frame.pages().iter().enumerate() {
        let left = frame.form == Form::Book && index == 0;
        paper_page(&mut items, frame, *page, left);
    }
    if frame.form == Form::Book {
        let decorations = state.decorations;
        if let Some(coffee) = decorations.coffee {
            coffee_ring(&mut items, frame, coffee);
        }
        edge_items(&mut items, frame, decorations);
        let pages = frame.pages();
        for (page, (deco, left)) in pages
            .iter()
            .zip([(decorations.left, true), (decorations.right, false)])
        {
            page_clips(&mut items, frame, *page, deco, left);
        }
    }
    Begun {
        items,
        hits,
        bar,
        tabs_at,
    }
}

/// The section content, the tabs, the caption, the fade and the
/// accessibility tree.
pub fn finish(
    frame: &Frame,
    state: &FrameState<'_>,
    view: &JournalView<'_>,
    begun: &mut Begun,
    body: SectionOut,
) -> Finished {
    let mut items = std::mem::take(&mut begun.items);
    let mut hits = std::mem::take(&mut begun.hits);
    items.extend(body.items);
    hits.extend(body.hits);
    let ctx = frame.ctx(view);
    let mut closed_tabs = Vec::new();
    let tabs = draw_tabs(&mut closed_tabs, &mut items, &mut hits, frame, state, &ctx);
    items.splice(begun.tabs_at..begun.tabs_at, closed_tabs);
    if frame.form == Form::Book && !body.caption.is_empty() {
        let caption = Text::new(&ctx, &body.caption, FontRole::Ui, 15.0, text::MUTED);
        let width = ctx.text_width(&caption);
        let mid = frame.pt(frame.width / 2.0, frame.height - 8.0 - 9.0);
        items.push(ctx.text(mid.x - width / 2.0, mid.y, caption));
    }
    if frame.form == Form::Page && body.scrolls {
        fade(&mut items, frame, state, &ctx);
    }

    let mut panel = A11yNode::new(ids::PANEL, A11yRole::TabPanel).with_name(state.section.title());
    let names: &[&str] = match frame.form {
        Form::Book => &["Left page", "Right page"],
        Form::Page => &["Page"],
    };
    let mut pages = body.pages;
    pages.resize(names.len(), Vec::new());
    for (index, ((name, nodes), rect)) in names.iter().zip(pages).zip(frame.pages()).enumerate() {
        let mut group = A11yNode::new(page_id(index), A11yRole::Group)
            .with_name(*name)
            .with_children(nodes);
        group.bounds = Some(frame.rect(rect).round_out());
        panel.children.push(group);
    }
    let mut tab_list = A11yNode::new(ids::TABS, A11yRole::TabList)
        .with_name("Journal sections")
        .with_children(tabs);
    tab_list.description = None;
    let mut node = A11yNode::new(ids::SCREEN, A11yRole::Dialog).with_name("Journal");
    node.modal = true;
    node.bounds = Some(
        RectF::new(
            0.0,
            0.0,
            frame.window.width * frame.dpr,
            frame.window.height * frame.dpr,
        )
        .round_out(),
    );
    node.children = std::mem::take(&mut begun.bar);
    node.children.push(tab_list);
    node.children.push(panel);
    if !body.caption.is_empty() {
        node.children.push(caption_node(&body.caption));
    }

    let mut ordered: Vec<(u32, WidgetId)> = hits
        .iter()
        .filter_map(|region| region.focus.map(|order| (order, region.id)))
        .collect();
    // The frame (close, tabs, page buttons) first, then the section body in its order.
    ordered.sort_by_key(|&(order, id)| (!super::is_frame_id(id), order));
    let mut focus_order: Vec<WidgetId> = Vec::new();
    for (_, id) in ordered {
        if !focus_order.contains(&id) {
            focus_order.push(id);
        }
    }
    let mut tiles = body.tiles;
    tiles.sort_unstable();
    tiles.dedup();
    let mut miniatures = body.miniatures;
    miniatures.sort_unstable();
    miniatures.dedup();
    Finished {
        items,
        hits,
        node,
        focus: body.focus,
        tiles,
        miniatures,
        bounds: RectF::new(
            0.0,
            0.0,
            frame.window.width * frame.dpr,
            frame.window.height * frame.dpr,
        )
        .round_out(),
        focus_order,
    }
}

/// The top bar: the title, "Paused" and the close button (Back with keys) (`topBar`).
fn top_bar(
    items: &mut Vec<DrawItem>,
    hits: &mut Vec<HitRegion>,
    frame: &Frame,
    state: &FrameState<'_>,
    view: &JournalView<'_>,
) -> Vec<A11yNode> {
    let d = frame.dpr;
    let ctx = Ctx {
        layout: view.layout,
        dpr: f64::from(d),
        s: d,
        painter: view.painter,
    };
    let pad = if frame.form == Form::Book { 32.0 } else { 16.0 };
    let bar = RectF::new(
        frame.safe.x + pad,
        frame.safe.y,
        (frame.safe.width - 2.0 * pad).max(0.0),
        frame.bar,
    );
    let mid = bar.y + bar.height / 2.0;
    let dev = |rect: RectF| RectF::new(rect.x * d, rect.y * d, rect.width * d, rect.height * d);
    let keyed = matches!(state.input, InputKind::Keyboard | InputKind::Gamepad);
    let close_label = "Close the journal and resume";
    let close = if keyed {
        let symbols: Vec<Symbol> = state
            .prompts
            .close
            .as_ref()
            .map_or_else(Vec::new, Ctx::prompt_symbols);
        let mut style = ctx.style(FontRole::Ui, 15.0);
        style.weight = 600;
        let back = Text {
            words: "Back",
            role: FontRole::Ui,
            style,
            color: text::LIGHT,
            max_width: None,
        };
        let symbols_w = ctx.symbols_width(&symbols, 4.0) / d;
        let gap = if symbols.is_empty() { 0.0 } else { 8.0 };
        let width = 8.0 + symbols_w + gap + ctx.text_width(&back) / d + 12.0;
        let rect = RectF::new(bar.x + bar.width - width, mid - 22.0, width, 44.0);
        let focused = state.focus == Some(ids::CLOSE);
        let border = if focused {
            gold::GOLD
        } else {
            panel::LINE_STRONG
        };
        items.extend(boxed(
            dev(rect),
            8.0 * d,
            Paint::Solid(panel::P3),
            Some((d, border)),
        ));
        let x = ctx.symbols(items, &symbols, (rect.x + 8.0) * d, mid * d, 4.0);
        items.push(ctx.text(x + gap * d, mid * d, back));
        hits.push(hit(ids::CLOSE, dev(rect), 3, Some(0)));
        rect
    } else {
        let rect = RectF::new(bar.x + bar.width - 44.0, mid - 22.0, 44.0, 44.0);
        let border = if state.focus == Some(ids::CLOSE) {
            gold::GOLD
        } else {
            panel::LINE_STRONG
        };
        items.extend(boxed(
            dev(rect),
            22.0 * d,
            Paint::Solid(panel::P3),
            Some((d, border)),
        ));
        cross(items, dev(rect).center(), 6.5 * d, 2.4 * d, text::LIGHT);
        hits.push(hit_circle(ids::CLOSE, dev(rect), 3, Some(0)));
        rect
    };
    let paused = Text::new(&ctx, "Paused", FontRole::UiBold, 12.0, panel::P0);
    let pill_w = ctx.text_width(&paused) / d + 20.0;
    let pill_h = 12.0 * LINE_HEIGHT_EM + 8.0;
    let pill = RectF::new(close.x - 12.0 - pill_w, mid - pill_h / 2.0, pill_w, pill_h);
    items.extend(boxed(
        dev(pill),
        pill_h / 2.0 * d,
        Paint::Solid(gold::PALE),
        None,
    ));
    items.push(ctx.text((pill.x + 10.0) * d, mid * d, paused));
    let size = if frame.form == Form::Book { 22.0 } else { 20.0 };
    let title = Text::new(&ctx, "Journal", FontRole::Title, size, text::LIGHT)
        .max((pill.x - 12.0 - bar.x) * d);
    items.push(ctx.text(bar.x * d, mid * d, title));

    let mut close_node = A11yNode::new(ids::CLOSE, A11yRole::Button).with_name(close_label);
    close_node.bounds = Some(dev(close).round_out());
    close_node.focusable = true;
    close_node.clickable = true;
    vec![
        A11yNode::new(ids::TITLE, A11yRole::Heading).with_name("Journal"),
        A11yNode::new(ids::PAUSED, A11yRole::Label).with_name("Paused"),
        close_node,
    ]
}

/// The â of the round close button.
fn cross(items: &mut Vec<DrawItem>, center: PointF, half: f32, width: f32, color: Rgba) {
    let path = vec![
        PathCmd::MoveTo(PointF::new(center.x - half, center.y - half)),
        PathCmd::LineTo(PointF::new(center.x + half, center.y + half)),
        PathCmd::MoveTo(PointF::new(center.x + half, center.y - half)),
        PathCmd::LineTo(PointF::new(center.x - half, center.y + half)),
    ];
    let mut stroke = Stroke::new(width, Paint::Solid(color));
    stroke.cap = LineCap::Round;
    items.push(DrawItem::Stroke {
        shape: Shape::Path(path),
        stroke,
    });
}

/// A blurred shadow with a spread, in device px.
fn shadow(
    key: u64,
    shape: Shape,
    offset: PointF,
    blur: f32,
    spread: f32,
    color: Rgba,
    inset: bool,
) -> DrawItem {
    DrawItem::Shadow(Shadow {
        cache: CacheKey(KEY_BASE + key),
        shape,
        offset,
        blur_px: blur,
        spread_px: spread,
        color,
        inset,
    })
}

/// A linear gradient from `start` to `end` with `stops`.
fn linear(start: PointF, end: PointF, stops: &[(f32, Rgba)]) -> Paint {
    Paint::Linear {
        start,
        end,
        stops: stops
            .iter()
            .map(|&(offset, color)| GradientStop { offset, color })
            .collect(),
    }
}

/// A radial gradient at `center` with `stops`.
fn radial(center: PointF, radius: f32, stops: &[(f32, Rgba)]) -> Paint {
    Paint::Radial {
        center,
        radius,
        stops: stops
            .iter()
            .map(|&(offset, color)| GradientStop { offset, color })
            .collect(),
    }
}

/// The leather cover with its shadow, noise, light, stitches and page blocks
/// (`.leather-oiled`, `.jr-book`, `.jr-stitches`, `.jr-stack`).
#[expect(
    clippy::too_many_lines,
    reason = "the layers of the cover in their order"
)]
fn cover(items: &mut Vec<DrawItem>, frame: &Frame) {
    let k = frame.k;
    let book = frame.book();
    let rect = frame.rect(book);
    let radii = match frame.form {
        Form::Book => Radii::all(18.0 * k),
        Form::Page => Radii {
            top_left: 14.0 * k,
            top_right: 14.0 * k,
            bottom_right: 0.0,
            bottom_left: 0.0,
        },
    };
    let shape = Shape::RoundRect { rect, radii };
    items.push(shadow(
        1,
        shape.clone(),
        PointF::new(0.0, 24.0 * k),
        60.0 * k,
        0.0,
        rgba(0, 0, 0, 0.6),
        false,
    ));
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: Paint::Solid(Rgba::rgb(0x6B, 0x41, 0x25)),
    });
    items.push(DrawItem::PushClip(shape.clone()));
    items.push(DrawItem::Fill {
        shape: Shape::Rect(rect),
        paint: Paint::Noise {
            kind: NoiseKind::Leather,
            opacity: 255,
        },
    });
    let at = |fx: f32, fy: f32| PointF::new(rect.x + rect.width * fx, rect.y + rect.height * fy);
    let mean = |fx: f32, fy: f32| (rect.width * fx * rect.height * fy).sqrt();
    for (center, radius, color, end) in [
        (
            at(0.3, 0.25),
            mean(0.6, 0.45),
            rgba(196, 128, 70, 0.28),
            0.7,
        ),
        (
            at(0.75, 0.35),
            mean(0.35, 0.25),
            rgba(176, 110, 58, 0.2),
            1.0,
        ),
        (at(0.85, 0.9), mean(0.5, 0.5), rgba(20, 8, 2, 0.45), 0.55),
    ] {
        items.push(DrawItem::Fill {
            shape: Shape::Rect(rect),
            paint: radial(
                center,
                radius,
                &[(0.0, color), (end, Rgba { a: 0, ..color })],
            ),
        });
    }
    items.push(DrawItem::PopClip);
    items.push(shadow(
        2,
        shape.clone(),
        PointF::new(0.0, 0.0),
        34.0 * k,
        0.0,
        rgba(20, 8, 2, 0.7),
        true,
    ));
    items.push(DrawItem::Stroke {
        shape: Shape::RoundRect {
            rect: inset_rect(rect, k),
            radii,
        },
        stroke: Stroke::new(2.0 * k, Paint::Solid(Rgba::rgb(0x2E, 0x17, 0x09))),
    });
    let (stitch_inset, stitch_radius) = match frame.form {
        Form::Book => (8.0, 13.0),
        Form::Page => (4.0, 10.0),
    };
    let mut stitches = Stroke::new(1.5 * k, Paint::Solid(rgba(58, 30, 12, 0.75)));
    stitches.dash = Some(Dash {
        on: 4.5 * k,
        off: 3.0 * k,
        offset: 0.0,
    });
    let stitch_rect = frame.rect(RectF::new(
        book.x + stitch_inset,
        book.y + stitch_inset,
        book.width - 2.0 * stitch_inset,
        if frame.form == Form::Book {
            book.height - 2.0 * stitch_inset
        } else {
            book.height
        },
    ));
    items.push(DrawItem::Stroke {
        shape: Shape::RoundRect {
            rect: stitch_rect,
            radii: Radii::all(stitch_radius * k),
        },
        stroke: stitches,
    });
}

/// The page blocks (`.jr-stack`) beside the pages, in journal px, and whether each one is
/// on the left.
fn stack_rects(frame: &Frame) -> Vec<(RectF, bool)> {
    let pages = frame.pages();
    match frame.form {
        Form::Book => {
            let first = pages[0];
            let last = pages[pages.len() - 1];
            vec![
                (
                    RectF::new(first.x - 14.0, first.y, 14.0, first.height),
                    true,
                ),
                (
                    RectF::new(last.x + last.width, last.y, 14.0, last.height),
                    false,
                ),
            ]
        }
        Form::Page => {
            let page = pages[0];
            vec![(
                RectF::new(page.x + page.width, page.y, 8.0, page.height),
                false,
            )]
        }
    }
}

fn inset_rect(rect: RectF, by: f32) -> RectF {
    RectF::new(
        rect.x + by,
        rect.y + by,
        (rect.width - 2.0 * by).max(0.0),
        (rect.height - 2.0 * by).max(0.0),
    )
}

/// The worn sides of the page blocks (`clip-path` of `.jr-stack-left`), in parts of the
/// width and the height. The right block is the mirror.
const STACK_LEFT: [(f32, f32); 17] = [
    (0.18, 0.0),
    (1.0, 0.0),
    (1.0, 1.0),
    (0.22, 1.0),
    (0.0, 0.97),
    (0.30, 0.91),
    (0.08, 0.84),
    (0.26, 0.76),
    (0.0, 0.69),
    (0.20, 0.61),
    (0.06, 0.52),
    (0.28, 0.44),
    (0.02, 0.36),
    (0.24, 0.27),
    (0.0, 0.19),
    (0.16, 0.10),
    (0.04, 0.04),
];

/// One page block (`.jr-stack`).
fn stack(items: &mut Vec<DrawItem>, frame: &Frame, rect: RectF, left: bool) {
    let k = frame.k;
    let rect = frame.rect(rect);
    let polygon: Vec<PointF> = STACK_LEFT
        .iter()
        .map(|&(fx, fy)| {
            let fx = if left { fx } else { 1.0 - fx };
            PointF::new(rect.x + rect.width * fx, rect.y + rect.height * fy)
        })
        .collect();
    let shape = Shape::Polygon(polygon);
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: Paint::Solid(Rgba::rgb(0xE4, 0xCF, 0xA2)),
    });
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: Paint::Lines(LinePattern {
            angle_deg: 90.0,
            period_px: 2.5 * k,
            line_px: k,
            color: rgba(122, 92, 52, 0.55),
            background: None,
        }),
    });
    let (outer, inner) = if left {
        (rect.x, rect.x + rect.width)
    } else {
        (rect.x + rect.width, rect.x)
    };
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: linear(
            PointF::new(outer, 0.0),
            PointF::new(inner, 0.0),
            &[
                (0.0, rgba(110, 76, 36, 0.5)),
                (0.75, rgba(110, 76, 36, 0.0)),
            ],
        ),
    });
    items.push(DrawItem::Fill {
        shape,
        paint: linear(
            PointF::new(0.0, rect.y),
            PointF::new(0.0, rect.y + rect.height),
            &[
                (0.0, rgba(96, 64, 28, 0.5)),
                (0.12, rgba(96, 64, 28, 0.0)),
                (0.85, rgba(96, 64, 28, 0.0)),
                (1.0, rgba(96, 64, 28, 0.55)),
            ],
        ),
    });
}

/// One paper page (`.jr-page`, `.jr-page-left`, `.jr-page-right`).
fn paper_page(items: &mut Vec<DrawItem>, frame: &Frame, page: RectF, left: bool) {
    let k = frame.k;
    let rect = frame.rect(page);
    let shape = Shape::Rect(rect);
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: Paint::Solid(paper::JOURNAL),
    });
    let (edge, inner) = if left {
        (rect.x + rect.width, rect.x + rect.width * 0.91)
    } else {
        (rect.x, rect.x + rect.width * 0.09)
    };
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: linear(
            PointF::new(edge, 0.0),
            PointF::new(inner, 0.0),
            &[(0.0, rgba(92, 60, 26, 0.34)), (1.0, rgba(92, 60, 26, 0.0))],
        ),
    });
    let diagonal = (rect.width * rect.width + rect.height * rect.height).sqrt();
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: radial(
            PointF::new(rect.x + rect.width * 0.2, rect.y + rect.height * 0.15),
            diagonal * 0.85 * 0.45,
            &[
                (0.0, rgba(255, 250, 230, 0.55)),
                (1.0, rgba(255, 250, 230, 0.0)),
            ],
        ),
    });
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: Paint::Lines(LinePattern {
            angle_deg: 0.0,
            period_px: 4.0 * k,
            line_px: k,
            color: rgba(90, 60, 30, 0.05),
            background: None,
        }),
    });
    items.push(shadow(
        3,
        shape,
        PointF::new(0.0, 0.0),
        26.0 * k,
        -4.0 * k,
        rgba(110, 72, 30, 0.45),
        true,
    ));
}

/// The corners of a rect of `width` × `height` at `center`, turned by `degrees`.
fn turned_rect(center: PointF, width: f32, height: f32, degrees: f32) -> Vec<PointF> {
    [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
        .iter()
        .map(|&(fx, fy)| {
            turn(
                center,
                PointF::new(center.x + fx * width, center.y + fy * height),
                degrees,
            )
        })
        .collect()
}

/// `point` turned by `degrees` (clockwise on the screen) around `center`.
fn turn(center: PointF, point: PointF, degrees: f32) -> PointF {
    let (sin, cos) = (degrees * PI / 180.0).sin_cos();
    let (dx, dy) = (point.x - center.x, point.y - center.y);
    PointF::new(
        center.x + dx * cos - dy * sin,
        center.y + dx * sin + dy * cos,
    )
}

/// The coffee ring across the gutter (`.jr-coffee`): four quarter borders with the colors
/// of `border-color`, turned.
fn coffee_ring(items: &mut Vec<DrawItem>, frame: &Frame, coffee: Coffee) {
    let k = frame.k;
    let book = frame.book();
    let center = frame.pt(
        book.x + book.width / 2.0,
        book.y + book.height - coffee.bottom - 36.0,
    );
    for (start, alpha) in [(-135.0, 0.22), (-45.0, 0.12), (45.0, 0.2), (135.0, 0.26)] {
        items.push(DrawItem::Fill {
            shape: Shape::RingArc {
                center,
                inner_radius: 32.0 * k,
                outer_radius: 36.0 * k,
                start_deg: start + coffee.rotation.round(),
                sweep_deg: 90.0,
            },
            paint: Paint::Solid(rgba(120, 72, 28, alpha)),
        });
    }
}

/// The ticket, the note and the thread on the right edge (`.jr-edge`).
fn edge_items(items: &mut Vec<DrawItem>, frame: &Frame, decorations: &Decorations) {
    let k = frame.k;
    let book = frame.book();
    let right = book.x + book.width - 4.0;
    let piece = |items: &mut Vec<DrawItem>,
                 top: f32,
                 width: f32,
                 height: f32,
                 degrees: f32,
                 paint: Paint,
                 key: u64| {
        let center = frame.pt(right - width / 2.0, book.y + top + height / 2.0);
        let polygon = Shape::Polygon(turned_rect(center, width * k, height * k, degrees));
        items.push(shadow(
            key,
            polygon.clone(),
            PointF::new(0.0, 2.0 * k),
            3.0 * k,
            0.0,
            rgba(0, 0, 0, 0.45),
            false,
        ));
        items.push(DrawItem::Fill {
            shape: polygon,
            paint,
        });
        (center, width * k, height * k)
    };
    if decorations.ticket {
        let (center, width, height) = piece(
            items,
            150.0,
            46.0,
            24.0,
            -7.0,
            Paint::Solid(Rgba::rgb(0xC9, 0x9A, 0x5B)),
            10,
        );
        let left = turned_rect(center, width, height, -7.0);
        let mut dots = Stroke::new(2.0 * k, Paint::Solid(rgba(60, 36, 14, 0.6)));
        dots.dash = Some(Dash {
            on: 2.0 * k,
            off: 2.0 * k,
            offset: 0.0,
        });
        let inner =
            |a: PointF, b: PointF| PointF::new(a.x + (b.x - a.x) * 0.02, a.y + (b.y - a.y) * 0.02);
        items.push(DrawItem::Stroke {
            shape: Shape::Path(vec![
                PathCmd::MoveTo(inner(left[0], left[1])),
                PathCmd::LineTo(inner(left[3], left[2])),
            ]),
            stroke: dots,
        });
    }
    if decorations.note {
        let (center, width, height) = piece(
            items,
            520.0,
            40.0,
            34.0,
            9.0,
            Paint::Solid(Rgba::rgb(0xDC, 0xD8, 0xC0)),
            11,
        );
        items.push(DrawItem::Fill {
            shape: Shape::Polygon(turned_rect(center, width, height, 9.0)),
            paint: Paint::Lines(LinePattern {
                angle_deg: 9.0,
                period_px: 7.0 * k,
                line_px: k,
                color: rgba(70, 90, 120, 0.25),
                background: None,
            }),
        });
    }
    if decorations.thread {
        piece(
            items,
            610.0,
            44.0,
            3.0,
            -3.0,
            Paint::Solid(Rgba::rgb(0x8A, 0x2A, 0x1E)),
            12,
        );
    }
}

/// The clips of one page (`decoratePage`).
fn page_clips(
    items: &mut Vec<DrawItem>,
    frame: &Frame,
    page: RectF,
    deco: PageDecorations,
    left: bool,
) {
    if let Some((at, tone)) = deco.top {
        clip(
            items,
            frame,
            Clip {
                x: page.x + (60.0 + at * 420.0).round(),
                y: page.y - 12.0 * 0.75,
                rotation: 4.0,
                size: 0.75,
                tone,
            },
        );
    }
    if let Some(at) = deco.outer {
        let size = 0.8;
        let y = page.y + (80.0 + at * 480.0).round();
        // The clip lies across the page edge, about 20 px high: not over a side tab.
        let middle = y + 30.0 * size;
        let book = frame.book();
        let on_tab = left
            && (0..Section::ALL.len()).any(|index| {
                let tab = side_tab(book, index);
                middle + 10.0 > tab.y && middle - 10.0 < tab.y + tab.height
            });
        if on_tab {
            return;
        }
        let x = if left {
            page.x - 10.0
        } else {
            page.x + page.width + 10.0 - 24.0 * size
        };
        clip(
            items,
            frame,
            Clip {
                x,
                y,
                rotation: if left { -88.0 } else { 92.0 },
                size,
                tone: Tone::Steel,
            },
        );
    }
}

/// A paper clip: the top left corner of its 24 × 60 box (scaled by `size`) in journal px,
/// turned around the middle of the box (`clipSvg`).
#[derive(Clone, Copy)]
struct Clip {
    x: f32,
    y: f32,
    rotation: f32,
    size: f32,
    tone: Tone,
}

/// A half circle from the angle `from` through 180°, as points (SVG `a` of the clip).
fn half_circle(center: (f32, f32), radius: f32, from: f32, clockwise: bool) -> Vec<(f32, f32)> {
    (0..=12)
        .map(|step| {
            #[expect(clippy::cast_precision_loss, reason = "a small step count")]
            let part = step as f32 / 12.0;
            let angle = from + if clockwise { PI * part } else { -PI * part };
            (
                center.0 + radius * angle.cos(),
                center.1 + radius * angle.sin(),
            )
        })
        .collect()
}

fn clip(items: &mut Vec<DrawItem>, frame: &Frame, clip: Clip) {
    let k = frame.k;
    let size = clip.size;
    let center = (clip.x + 12.0 * size, clip.y + 30.0 * size);
    let at = |(x, y): (f32, f32)| {
        let local = PointF::new(clip.x + x * size, clip.y + y * size);
        let turned = turn(PointF::new(center.0, center.1), local, clip.rotation);
        frame.pt(turned.x, turned.y)
    };
    let path = |points: &[(f32, f32)]| {
        let mut commands = Vec::new();
        for (index, &point) in points.iter().enumerate() {
            commands.push(if index == 0 {
                PathCmd::MoveTo(at(point))
            } else {
                PathCmd::LineTo(at(point))
            });
        }
        Shape::Path(commands)
    };
    let stroke = |width: f32, paint: Paint| {
        let mut stroke = Stroke::new(width * size * k, paint);
        stroke.cap = LineCap::Round;
        stroke
    };
    let (dark, light, mid) = match clip.tone {
        Tone::Steel => (
            Rgba::rgb(0x5F, 0x65, 0x6C),
            Rgba::rgb(0xEE, 0xF0, 0xF2),
            Rgba::rgb(0x7A, 0x80, 0x87),
        ),
        Tone::Brass => (
            Rgba::rgb(0x7A, 0x5A, 0x22),
            Rgba::rgb(0xF0, 0xD6, 0x8A),
            Rgba::rgb(0x9C, 0x74, 0x30),
        ),
    };
    let metal = |alpha: f32| {
        let fade = |color: Rgba| rgba(color.r, color.g, color.b, alpha);
        linear(
            at((2.5, 30.0)),
            at((16.5, 30.0)),
            &[(0.0, fade(dark)), (0.45, fade(light)), (1.0, fade(mid))],
        )
    };
    let ellipse: Vec<PointF> = (0..24)
        .map(|step| {
            #[expect(clippy::cast_precision_loss, reason = "a small step count")]
            let angle = step as f32 / 24.0 * 2.0 * PI;
            at((9.5 + 10.0 * angle.cos(), 31.0 + 21.0 * angle.sin()))
        })
        .collect();
    items.push(DrawItem::Fill {
        shape: Shape::Polygon(ellipse),
        paint: Paint::Solid(rgba(42, 29, 16, 0.07)),
    });
    items.push(DrawItem::Stroke {
        shape: path(&[(12.9, 13.0), (12.9, 44.0)]),
        stroke: stroke(2.8, Paint::Solid(rgba(42, 29, 16, 0.16))),
    });
    let mut wire = vec![(16.5, 14.0)];
    wire.extend(half_circle((9.5, 48.0), 7.0, 0.0, true));
    wire.push((2.5, 9.0));
    let shifted: Vec<(f32, f32)> = wire.iter().map(|&(x, y)| (x + 0.9, y + 1.3)).collect();
    items.push(DrawItem::Stroke {
        shape: path(&shifted),
        stroke: stroke(2.4, Paint::Solid(rgba(42, 29, 16, 0.4))),
    });
    let mut top = vec![(12.9, 12.5)];
    top.extend(half_circle((7.7, 9.0), 5.2, 0.0, false));
    items.push(DrawItem::Stroke {
        shape: path(&top),
        stroke: stroke(2.4, metal(0.85)),
    });
    items.push(DrawItem::Stroke {
        shape: path(&wire),
        stroke: stroke(2.4, metal(1.0)),
    });
    items.push(DrawItem::Stroke {
        shape: path(&[(3.2, 44.0), (3.2, 12.0)]),
        stroke: stroke(0.6, Paint::Solid(rgba(255, 255, 255, 0.5))),
    });
}

/// A strip of cellophane tape (`tapeHtml`): its box in journal px, turned around its middle.
fn tape(items: &mut Vec<DrawItem>, frame: &Frame, rect: RectF, rotation: f32) {
    let (w, h) = (rect.width, rect.height);
    let local: Vec<(f32, f32)> = if w > h {
        vec![
            (0.0, 0.0),
            (w, 0.0),
            (w, h),
            (0.0, h),
            (2.0, 0.85 * h),
            (0.0, 0.7 * h),
            (2.0, 0.55 * h),
            (0.0, 0.4 * h),
            (2.0, 0.25 * h),
            (0.0, 0.1 * h),
        ]
    } else {
        vec![(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
    };
    let center = PointF::new(rect.x + w / 2.0, rect.y + h / 2.0);
    let at = |(x, y): (f32, f32)| {
        let turned = turn(center, PointF::new(rect.x + x, rect.y + y), rotation);
        frame.pt(turned.x, turned.y)
    };
    let polygon = Shape::Polygon(local.iter().copied().map(at).collect());
    items.push(DrawItem::Fill {
        shape: polygon.clone(),
        paint: Paint::Solid(rgba(246, 236, 196, 0.3)),
    });
    items.push(DrawItem::Fill {
        shape: polygon.clone(),
        paint: linear(
            at((0.0, 0.0)),
            at((w * 0.35, h)),
            &[
                (0.0, rgba(255, 255, 255, 0.32)),
                (0.45, rgba(255, 250, 220, 0.12)),
                (1.0, rgba(255, 255, 255, 0.24)),
            ],
        ),
    });
    items.push(DrawItem::Stroke {
        shape: polygon,
        stroke: Stroke::new(0.5 * frame.k, Paint::Solid(rgba(110, 90, 50, 0.3))),
    });
}

/// Red thread sewn as one or two lines of running stitches (`sewnSvg`): one line when the
/// band is under 18 px. `across`: the stitches go from left to right.
fn sewn(
    items: &mut Vec<DrawItem>,
    frame: &Frame,
    left: f32,
    top: f32,
    length: f32,
    band: f32,
    across: bool,
) {
    let k = frame.k;
    let at = |u: f32, v: f32| {
        let (x, y) = if across { (u, v) } else { (v, u) };
        frame.pt(left + x, top + y)
    };
    let count = (length / 12.0).round().max(2.0);
    let step = length / count;
    let mut segments = Vec::new();
    let mut line = |v: f32, tilt: f32, shift: f32| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small stitch count"
        )]
        for index in 0..count as u32 {
            #[expect(clippy::cast_precision_loss, reason = "a small stitch count")]
            let u = index as f32 * step + shift;
            let u2 = (u + step * 0.62).min(length);
            segments.push((u, v + tilt * (u / length), u2, v + tilt * (u2 / length)));
        }
    };
    if band >= 18.0 {
        line(band * 0.3, -0.8, 0.0);
        line(band * 0.7, 0.9, step * 0.12);
    } else {
        line(band / 2.0, 0.6, 0.0);
    }
    for (width, color, shift) in [
        (2.4, rgba(60, 10, 6, 0.35), (0.6, 0.8)),
        (1.8, Rgba::rgb(0xB3, 0x26, 0x1C), (0.0, 0.0)),
        (0.5, rgba(255, 190, 170, 0.45), (0.0, 0.0)),
    ] {
        let mut path = Vec::new();
        for &(u1, v1, u2, v2) in &segments {
            let (a, b) = (at(u1, v1), at(u2, v2));
            path.push(PathCmd::MoveTo(PointF::new(
                a.x + shift.0 * k,
                a.y + shift.1 * k,
            )));
            path.push(PathCmd::LineTo(PointF::new(
                b.x + shift.0 * k,
                b.y + shift.1 * k,
            )));
        }
        let mut stroke = Stroke::new(width * k, Paint::Solid(color));
        stroke.cap = LineCap::Round;
        items.push(DrawItem::Stroke {
            shape: Shape::Path(path),
            stroke,
        });
    }
}

/// The brass corners (`brassCornerSvg`): four on the book, two on the page form.
fn brass_corners(items: &mut Vec<DrawItem>, frame: &Frame) {
    let book = frame.book();
    let (size, corners): (f32, &[(bool, bool)]) = match frame.form {
        Form::Book => (
            40.0,
            &[(false, false), (false, true), (true, false), (true, true)],
        ),
        Form::Page => (30.0, &[(false, false), (false, true)]),
    };
    let unit = size / 34.0;
    for &(bottom, right) in corners {
        let x0 = if right {
            book.x + book.width + 3.0 - size
        } else {
            book.x - 3.0
        };
        let y0 = if bottom {
            book.y + book.height + 3.0 - size
        } else {
            book.y - 3.0
        };
        let at = |x: f32, y: f32| {
            let x = if right { 34.0 - x } else { x };
            let y = if bottom { 34.0 - y } else { y };
            frame.pt(x0 + x * unit, y0 + y * unit)
        };
        let shape = Shape::Path(vec![
            PathCmd::MoveTo(at(0.0, 34.0)),
            PathCmd::LineTo(at(0.0, 18.0)),
            PathCmd::QuadTo {
                control: at(0.0, 0.0),
                to: at(18.0, 0.0),
            },
            PathCmd::LineTo(at(34.0, 0.0)),
            PathCmd::Close,
        ]);
        items.push(shadow(
            20,
            shape.clone(),
            PointF::new(0.0, 2.0 * frame.k),
            4.0 * frame.k,
            0.0,
            rgba(0, 0, 0, 0.5),
            false,
        ));
        items.push(DrawItem::Fill {
            shape: shape.clone(),
            paint: linear(
                at(0.0, 0.0),
                at(34.0, 34.0),
                &[
                    (0.0, Rgba::rgb(0xF0, 0xD6, 0x8A)),
                    (0.4, Rgba::rgb(0xB8, 0x89, 0x3A)),
                    (1.0, Rgba::rgb(0x6E, 0x4E, 0x1C)),
                ],
            ),
        });
        items.push(DrawItem::Stroke {
            shape,
            stroke: Stroke::new(unit * frame.k, Paint::Solid(Rgba::rgb(0x5A, 0x3E, 0x14))),
        });
        let center = at(10.0, 10.0);
        let radius = 2.6 * unit * frame.k;
        let dot = Shape::Ellipse(RectF::new(
            center.x - radius,
            center.y - radius,
            2.0 * radius,
            2.0 * radius,
        ));
        items.push(DrawItem::Fill {
            shape: dot.clone(),
            paint: Paint::Solid(Rgba::rgb(0x7A, 0x5A, 0x22)),
        });
        items.push(DrawItem::Stroke {
            shape: dot,
            stroke: Stroke::new(
                0.8 * unit * frame.k,
                Paint::Solid(Rgba::rgb(0xF0, 0xD6, 0x8A)),
            ),
        });
    }
}

/// The symbols on a tab (`tabKey`): the digit with a keyboard; with a gamepad, LT or RT on
/// the tabs next to the open one.
fn tab_symbols(state: &FrameState<'_>, section: Section, index: usize) -> Vec<Symbol> {
    let prompts = state.prompts;
    if prompts.tab_digits {
        return vec![Symbol::KeyCap(KeyCap::Text((index + 1).to_string()))];
    }
    if state.input != InputKind::Gamepad || section == state.section {
        return Vec::new();
    }
    let prompt: Option<&PromptSymbol> = if section == state.section.step(-1) {
        prompts.previous_section.as_ref()
    } else {
        prompts.next_section.as_ref()
    };
    prompt.map_or_else(Vec::new, Ctx::prompt_symbols)
}

/// The tabs with their fasteners (`tabs`, `tabFastener`). Gives the accessibility nodes of
/// the tabs.
#[expect(
    clippy::too_many_lines,
    reason = "one pass over the parts of each tab keeps their order clear"
)]
fn draw_tabs(
    under: &mut Vec<DrawItem>,
    items: &mut Vec<DrawItem>,
    hits: &mut Vec<HitRegion>,
    frame: &Frame,
    state: &FrameState<'_>,
    ctx: &Ctx<'_>,
) -> Vec<A11yNode> {
    let k = frame.k;
    let book = frame.book();
    let side = frame.form == Form::Book;
    let label_size = if side { 14.0 } else { 13.0 };
    let mut nodes = Vec::new();
    let mut fasteners = Vec::new();
    let mut closed_fasteners = Vec::new();
    let mut closed = Vec::new();
    let mut x = book.x + 24.0;
    for (index, &section) in Section::ALL.iter().enumerate() {
        let on = section == state.section;
        let symbols = tab_symbols(state, section, index);
        let zoom = if state.input == InputKind::Gamepad {
            0.7
        } else {
            0.85
        };
        let small = Ctx {
            s: k * zoom,
            ..*ctx
        };
        let symbols_w = small.symbols_width(&symbols, 4.0) / k;
        let symbols_h = symbols
            .iter()
            .map(|symbol| small.symbol_size(symbol).1 / k)
            .fold(0.0, f32::max);
        let mut label_style = ctx.style(FontRole::UiBold, label_size);
        label_style.letter_spacing_em = 0.08;
        let label = Text {
            words: section.title(),
            role: FontRole::UiBold,
            style: label_style,
            color: ink::INK,
            max_width: None,
        };
        let label_w = ctx.text_width(&label) / k;
        let rect = if side {
            side_tab(book, index)
        } else {
            let keyboard_row = state.input == InputKind::Keyboard;
            let content_w = if keyboard_row {
                label_w
                    + if symbols.is_empty() {
                        0.0
                    } else {
                        4.0 + symbols_w
                    }
            } else {
                label_w.max(symbols_w)
            };
            // The open tab keeps the size and the place of the others (W8).
            let width = 14.0 + content_w + 14.0;
            let (top, height) = if frame.lifted {
                (-14.0, 54.0)
            } else {
                (0.0, 40.0)
            };
            let rect = RectF::new(x, book.y - 30.0 + top, width, height);
            x += width + 12.0;
            rect
        };
        let device = frame.rect(rect);
        // The open tab reaches onto its page, where its fastener holds it.
        let reach = if on { tab_reach(section, side) } else { 0.0 };
        let body = if side {
            RectF::new(rect.x, rect.y, rect.width + reach, rect.height)
        } else {
            RectF::new(rect.x, rect.y, rect.width, rect.height + reach)
        };
        let radii = if side {
            Radii {
                top_left: 10.0 * k,
                top_right: 0.0,
                bottom_right: 0.0,
                bottom_left: 10.0 * k,
            }
        } else {
            Radii {
                top_left: 10.0 * k,
                top_right: 10.0 * k,
                bottom_right: 0.0,
                bottom_left: 0.0,
            }
        };
        let shape = Shape::RoundRect {
            rect: frame.rect(body),
            radii,
        };
        let layer: &mut Vec<DrawItem> = if on { &mut *items } else { &mut *under };
        if on {
            layer.push(shadow(
                30,
                shape.clone(),
                PointF::new(0.0, k),
                3.0 * k,
                0.0,
                rgba(0, 0, 0, 0.14),
                false,
            ));
        } else {
            layer.push(shadow(
                31,
                shape.clone(),
                PointF::new(0.0, 2.0 * k),
                4.0 * k,
                0.0,
                rgba(0, 0, 0, 0.3),
                false,
            ));
        }
        layer.push(DrawItem::Fill {
            shape: shape.clone(),
            paint: Paint::Solid(tab_color(section)),
        });
        if !on {
            closed.push(shape.clone());
        }
        let held = if on {
            &mut fasteners
        } else {
            &mut closed_fasteners
        };
        fastener(held, frame, section, side, rect);
        if side {
            // `writing-mode: vertical-rl; transform: rotate(180deg)`: the label reads from the
            // bottom up, a line turned −90° (answer A48).
            let area_w = rect.width - 26.0;
            let upper = section.title().to_uppercase();
            let word = Text {
                words: &upper,
                ..label
            };
            let word_w = ctx.text_width(&word) / k;
            let gap = if symbols.is_empty() { 0.0 } else { 6.0 };
            let total = word_w + gap + symbols_h;
            let top = rect.y + (rect.height - total) / 2.0;
            let cx = rect.x + area_w / 2.0;
            let center = frame.pt(cx, top + word_w / 2.0);
            layer.push(DrawItem::PushLayer(Layer {
                opacity: 255,
                filter: None,
                cache: None,
                rotation: Some(Rotation {
                    center,
                    degrees: -90.0,
                }),
            }));
            layer.push(ctx.text(center.x - word_w * k / 2.0, center.y, word));
            layer.push(DrawItem::PopLayer);
            if !symbols.is_empty() {
                let at = frame.pt(cx - symbols_w / 2.0, top + word_w + gap + symbols_h / 2.0);
                small.symbols(layer, &symbols, at.x, at.y, 4.0);
            }
        } else {
            let pad_top = if frame.lifted { 6.0 } else { 0.0 };
            let keyboard_row = state.input == InputKind::Keyboard;
            let content_h = if keyboard_row || symbols.is_empty() {
                (label_size * 1.2).max(symbols_h)
            } else {
                label_size * 1.2 + 4.0 + symbols_h
            };
            let top = if frame.lifted {
                rect.y + pad_top
            } else {
                rect.y + (rect.height - content_h) / 2.0
            };
            if keyboard_row {
                let mid = top + content_h / 2.0;
                let at = frame.pt(rect.x + 14.0, mid);
                layer.push(ctx.text(at.x, at.y, label));
                if !symbols.is_empty() {
                    small.symbols(layer, &symbols, at.x + (label_w + 4.0) * k, at.y, 4.0);
                }
            } else {
                let content_w = label_w.max(symbols_w);
                let cx = rect.x + 14.0 + content_w / 2.0;
                let at = frame.pt(cx - label_w / 2.0, top + label_size * 0.6);
                layer.push(ctx.text(at.x, at.y, label));
                if !symbols.is_empty() {
                    let at = frame.pt(
                        cx - symbols_w / 2.0,
                        top + label_size * 1.2 + 4.0 + symbols_h / 2.0,
                    );
                    small.symbols(layer, &symbols, at.x, at.y, 4.0);
                }
            }
        }
        let id = tab_id(section);
        // A click or a tap selects the tab: no ring for the pointer (W6).
        let keyed = matches!(state.input, InputKind::Keyboard | InputKind::Gamepad);
        if keyed && state.focus == Some(id) {
            items.push(focus_ring(ctx, device, 10.0 * k));
        }
        #[expect(clippy::cast_possible_truncation, reason = "three tabs")]
        hits.push(hit(id, device, 3, Some(1 + index as u32)));
        let mut node = A11yNode::new(id, A11yRole::Tab).with_name(section.title());
        node.selected = Some(on);
        node.focusable = true;
        node.clickable = true;
        node.bounds = Some(device.round_out());
        nodes.push(node);
    }
    // The pages lie on the closed tabs: their shadow falls on them, only there.
    for tab in closed {
        under.push(DrawItem::PushClip(tab));
        let paper = frame
            .pages()
            .into_iter()
            .chain(stack_rects(frame).into_iter().map(|(rect, _)| rect));
        for page in paper {
            under.push(shadow(
                32,
                Shape::Rect(frame.rect(page)),
                PointF::new(0.0, 0.0),
                12.0 * k,
                2.0 * k,
                rgba(40, 24, 8, 0.6),
                false,
            ));
        }
        under.push(DrawItem::PopClip);
    }
    // The fasteners of the closed tabs hold them on pages under the open page.
    under.extend(closed_fasteners);
    // The fastener of the open tab holds it on the open page: over the tab and the page.
    items.extend(fasteners);
    nodes
}

/// The side tab `index` of the book form, in journal px, without the part that reaches
/// onto the page.
fn side_tab(book: RectF, index: usize) -> RectF {
    #[expect(clippy::cast_precision_loss, reason = "three tabs")]
    let y = book.y + 70.0 + index as f32 * (118.0 + 14.0);
    RectF::new(book.x - 44.0, y, 70.0, 118.0)
}

/// How far the open tab reaches onto its page, in journal px: under the clip or the
/// thread, or a little under the tape.
const fn tab_reach(section: Section, side: bool) -> f32 {
    match section {
        Section::Hints if side => 25.0,
        Section::Hints => 15.0,
        Section::People | Section::Map => 30.0,
    }
}

/// The fastener of a tab (`tabFastener`): a clip on People, tape on Hints, red thread on
/// Map. It holds the part of the open tab that reaches onto the page ([`tab_reach`]); a
/// closed tab has no such part, so the open page covers its fastener. `tab` is the tab box
/// in journal px, without that part.
fn fastener(items: &mut Vec<DrawItem>, frame: &Frame, section: Section, side: bool, tab: RectF) {
    let reach = tab_reach(section, side);
    // The clip box is 24 × 60 at size 1, turned around its middle.
    let clip_at = |center: (f32, f32), rotation: f32, size: f32| Clip {
        x: center.0 - 12.0 * size,
        y: center.1 - 30.0 * size,
        rotation,
        size,
        tone: Tone::Steel,
    };
    if side {
        let edge = tab.x + tab.width;
        match section {
            Section::People => clip(
                items,
                frame,
                clip_at((edge + reach / 2.0, tab.y + 6.0), -45.0, 0.9),
            ),
            Section::Hints => tape(
                items,
                frame,
                RectF::new(edge + reach - 14.0, tab.y + 46.0, 36.0, 24.0),
                -4.0,
            ),
            Section::Map => sewn(
                items,
                frame,
                edge + (reach - 16.0) / 2.0,
                tab.y + 12.0,
                94.0,
                16.0,
                false,
            ),
        }
        return;
    }
    let edge = tab.y + tab.height;
    match section {
        Section::People => clip(
            items,
            frame,
            clip_at((tab.x + tab.width - 5.0, edge + reach / 2.0), 45.0, 0.8),
        ),
        Section::Hints => tape(
            items,
            frame,
            RectF::new(
                tab.x + tab.width / 2.0 - 20.0,
                edge + reach - 10.0,
                40.0,
                22.0,
            ),
            3.0,
        ),
        Section::Map => sewn(
            items,
            frame,
            tab.x + 10.0,
            edge + (reach - 12.0) / 2.0,
            (tab.width - 20.0).min(56.0),
            12.0,
            true,
        ),
    }
}

/// The dark fade at the bottom of a page that scrolls, with the Scroll prompt
/// (`.jr-fade`, `scrollPill`).
fn fade(items: &mut Vec<DrawItem>, frame: &Frame, state: &FrameState<'_>, ctx: &Ctx<'_>) {
    let k = frame.k;
    let rect = frame.rect(RectF::new(
        10.0,
        frame.height - 110.0,
        frame.width - 20.0,
        110.0,
    ));
    items.push(DrawItem::Fill {
        shape: Shape::Rect(rect),
        paint: linear(
            PointF::new(0.0, rect.y),
            PointF::new(0.0, rect.y + rect.height),
            &[
                (0.0, rgba(52, 32, 14, 0.0)),
                (0.45, rgba(52, 32, 14, 0.28)),
                (1.0, rgba(30, 18, 8, 0.72)),
            ],
        ),
    });
    let keyed = matches!(state.input, InputKind::Keyboard | InputKind::Gamepad);
    let Some(prompt) = state.prompts.scroll.as_ref().filter(|_| keyed) else {
        return;
    };
    let symbols = Ctx::prompt_symbols(prompt);
    let words = Text::new(ctx, "Scroll", FontRole::Ui, 13.0, text::LIGHT);
    let symbols_w = ctx.symbols_width(&symbols, 4.0) / k;
    let height = symbols
        .iter()
        .map(|symbol| ctx.symbol_size(symbol).1 / k)
        .fold(13.0 * 1.2, f32::max)
        + 12.0;
    let width = 12.0 + symbols_w + 6.0 + ctx.text_width(&words) / k + 12.0;
    let pill = RectF::new(
        frame.width / 2.0 - width / 2.0,
        frame.height - 14.0 - height,
        width,
        height,
    );
    let device = frame.rect(pill);
    items.extend(boxed(
        device,
        device.height / 2.0,
        Paint::Solid(rgba(23, 19, 15, 0.9)),
        Some((k, panel::LINE)),
    ));
    let mid = device.y + device.height / 2.0;
    let x = ctx.symbols(items, &symbols, device.x + 12.0 * k, mid, 4.0);
    items.push(ctx.text(x + 6.0 * k, mid, words));
}
