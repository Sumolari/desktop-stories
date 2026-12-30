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
use crate::skin::Skin;
use crate::theme::{FontRole, gold, ink, panel, paper, rgba, text};
use crate::{
    CacheKey, Dash, DrawItem, GradientStop, IntRect, Layer, LayerTransform, LineCap, LinePattern,
    NoiseKind, Paint, PathCmd, PointF, Radii, RectF, Rgba, Shadow, Shape, Stroke, WidgetId,
};

use super::holo::{self, Kind, Under};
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
/// A window this many times as wide as high, too short for the book at
/// [`BOOK_MIN_SCALE`], gets the short book: the book form at scale 1, as large as the window
/// (journal review 2).
const SHORT_BOOK_RATIO: f32 = 1.3;
const SHORT_BOOK_MIN_WIDTH: f32 = 560.0;
/// How far the cover of the short book goes past the bottom of the journal: the window
/// shows no bottom edge of the book (journal review 2).
const SHORT_BOOK_BELOW: f32 = 40.0;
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

/// The base of the cache keys of the journal shadows.
const KEY_BASE: u64 = 0x4A52_0000_0000;

// Decorations.

/// The tone of a paper clip (`CLIP_TONES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Steel,
    Brass,
}

pub use super::decor::{Decorations, MAX_DECORATIONS};

/// The random source of `journal.js` (`random`, the "mulberry32" generator), so that a
/// seed gives the same decorations as in the JS UI.
pub(super) struct Random(pub(super) u32);

impl Random {
    pub(super) fn next(&mut self) -> f32 {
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

    /// A value from `from` to `to`.
    pub(super) fn between(&mut self, from: f32, to: f32) -> f32 {
        from + self.next() * (to - from)
    }

    /// A whole number from 0 to `count` − 1 (0 when `count` is 0).
    pub(super) fn below(&mut self, count: usize) -> usize {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a value from 0 to 1 times a small count"
        )]
        let index = (self.next() * count as f32) as usize;
        index.min(count.saturating_sub(1))
    }
}

/// The decorations of the seed `seed` ([`super::decor::pick`]).
#[must_use]
pub fn pick_decorations(seed: u32) -> Decorations {
    super::decor::pick(seed)
}

/// The seed of the decorations of one page: the first page that shows (`page`) of
/// `section`, in a game of `seed`. Only these three values decide the decorations, so a
/// saved game needs to keep none of them. Each page gets its own decorations (journal review 2);
/// the first People page keeps the seed of the game.
#[must_use]
pub fn page_seed(seed: u32, section: Section, page: usize) -> u32 {
    let index = Section::ALL
        .iter()
        .position(|&each| each == section)
        .unwrap_or_default();
    if index == 0 && page == 0 {
        return seed;
    }
    // SplitMix64 of the seed, the section and the page.
    let mut z = (u64::from(seed) << 32 | (index as u64) << 24 | (page as u64 & 0xFF_FFFF))
        .wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 32) as u32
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
    /// The short book: the book form at scale 1 in a short, wide window. The cover takes
    /// the size of the journal and has narrower margins.
    pub short: bool,
    /// The data holocron of *Yoda Stories* ([`super::holo`]) in place of the book.
    pub hologram: Option<Kind>,
}

impl Frame {
    /// The form and the scale for the window of `layout` (`chooseForm`).
    #[must_use]
    pub fn new(layout: &Layout) -> Self {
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
        // A TV gets the short book at the largest book scale times the layout scale: the
        // text reads from a sofa (the user, 2026-12-22), and the content takes the sizes of
        // the page form, made for small windows, so it fits the smaller book.
        let tv = (layout.kind == crate::layout::LayoutKind::TvRails).then(|| {
            #[expect(clippy::cast_possible_truncation, reason = "a scale fits in f32")]
            let scale = BOOK_MAX_SCALE * layout.scale as f32;
            scale
        });
        let short = tv.is_some()
            || (book_scale < BOOK_MIN_SCALE
                && safe.width >= SHORT_BOOK_MIN_WIDTH
                && safe.width >= safe.height * SHORT_BOOK_RATIO);
        let (form, scale, width, height, bar) = if let Some(scale) = tv {
            (
                Form::Book,
                scale,
                safe.width / scale,
                (safe.height - BAR_BOOK) / scale,
                BAR_BOOK,
            )
        } else if book_scale >= BOOK_MIN_SCALE && safe.width >= safe.height - BAR_BOOK {
            (Form::Book, book_scale, BOOK_WIDTH, BOOK_HEIGHT, BAR_BOOK)
        } else if short {
            (
                Form::Book,
                1.0,
                safe.width,
                safe.height - BAR_PAGE,
                BAR_PAGE,
            )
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
        let hologram = (viewport.skin == Skin::DeepSpace).then_some(match form {
            Form::Page => Kind::Tall,
            Form::Book if tv.is_some() => Kind::Tv,
            Form::Book if short => Kind::Short,
            Form::Book => Kind::Wide,
        });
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
            short,
            hologram,
        }
    }

    /// The form of the sizes of the content (text, mini maps, map sheet): the short book has
    /// the two pages of the book form with the sizes of the page form.
    #[must_use]
    pub const fn content_form(&self) -> Form {
        if self.short { Form::Page } else { self.form }
    }

    /// A point in journal px, in device px.
    #[must_use]
    pub fn pt(&self, x: f32, y: f32) -> PointF {
        PointF::new(self.origin.x + x * self.k, self.origin.y + y * self.k)
    }

    /// A rect in device px, in journal px.
    #[must_use]
    pub fn journal_rect(&self, rect: RectF) -> RectF {
        RectF::new(
            (rect.x - self.origin.x) / self.k,
            (rect.y - self.origin.y) / self.k,
            rect.width / self.k,
            rect.height / self.k,
        )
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
        if let Some(kind) = self.hologram {
            return holo::panel_rect(self, kind);
        }
        match self.form {
            Form::Book if self.short => RectF::new(
                52.0,
                6.0,
                self.width - 52.0 - 12.0,
                self.height - 6.0 + SHORT_BOOK_BELOW,
            ),
            Form::Book => RectF::new(64.0, 8.0, 1280.0, 788.0),
            Form::Page => RectF::new(10.0, 34.0, self.width - 20.0, self.height - 34.0),
        }
    }

    /// The part of the cover that the window shows, in journal px: the side tabs and the
    /// decorations stay in it.
    #[must_use]
    pub fn shown_book(&self) -> RectF {
        let book = self.book();
        if self.short && self.hologram.is_none() {
            RectF::new(book.x, book.y, book.width, book.height - SHORT_BOOK_BELOW)
        } else {
            book
        }
    }

    /// The paper pages (`.jr-page`), in journal px.
    #[must_use]
    pub fn pages(&self) -> Vec<RectF> {
        if let Some(kind) = self.hologram {
            return holo::columns(self, kind);
        }
        let book = self.book();
        match self.form {
            Form::Book => {
                let width = (book.width - 48.0 - 28.0) / 2.0;
                let (x, y, h) = (
                    book.x + 24.0 + 14.0,
                    book.y + PAGE_TOP,
                    book.height - 2.0 * PAGE_TOP,
                );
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
    pub fn footer_height(&self) -> f32 {
        if let Some(kind) = self.hologram {
            return holo::row(self, kind, Under::Buttons).height;
        }
        match self.form {
            Form::Book => 36.0,
            Form::Page => 44.0,
        }
    }

    /// The content of each page (`.jr-page-body`), in journal px. With `footer`, the page
    /// keeps the room of the footer at the bottom.
    #[must_use]
    pub fn content(&self, footer: bool) -> Vec<RectF> {
        if let Some(kind) = self.hologram {
            let under = if footer { Under::Buttons } else { Under::Words };
            return holo::content(self, kind, under);
        }
        let (top, right, bottom, left) = match self.form {
            Form::Book if self.short => (24.0, 24.0, 30.0, 24.0),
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
        if let Some(kind) = self.hologram {
            let row = holo::row(self, kind, Under::Buttons);
            return holo::columns(self, kind)
                .into_iter()
                .map(|column| RectF::new(column.x, row.y, column.width, row.height))
                .collect();
        }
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

    /// The row for the prompts of `section` under the two columns of the data holocron, in
    /// device px.
    #[must_use]
    pub fn prompt_row(&self, section: Section) -> Option<RectF> {
        let kind = self.hologram.filter(|_| self.form == Form::Book)?;
        let under = Under::of(kind, section);
        (under == Under::Words).then(|| self.rect(holo::row(self, kind, under)))
    }

    /// The content of each page of `section`, in device px.
    #[must_use]
    pub fn content_rects(&self, section: Section) -> Vec<RectF> {
        let content = match self.hologram {
            Some(kind) => holo::content(self, kind, Under::of(kind, section)),
            None => self.content(section == Section::People),
        };
        content.into_iter().map(|rect| self.rect(rect)).collect()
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
    /// The decorations of the last spreads ([`super::decor::Kept`]).
    pub kept_decor: &'a std::cell::RefCell<super::decor::Kept>,
    /// The focus look of tvOS: the focused tab lifts in place of the focus ring.
    pub focus_look: Option<crate::focus_look::FocusLook>,
}

/// The parts of the screen before the section content.
pub struct Begun {
    items: Vec<DrawItem>,
    hits: Vec<HitRegion>,
    bar: Vec<A11yNode>,
    /// Where the closed tabs go in [`Self::items`]: on the cover, under the pages.
    tabs_at: usize,
    /// Where the liquid marks of each page go in [`Self::items`]: on the paper, under its
    /// shading.
    marks_at: Vec<usize>,
}

/// The whole screen.
pub struct Finished {
    pub items: Vec<DrawItem>,
    /// The count of first `items` that are the same in each section: see
    /// [`super::JournalOut::chrome`].
    pub chrome: usize,
    pub hits: Vec<HitRegion>,
    pub node: A11yNode,
    pub focus: Option<WidgetId>,
    pub tiles: Vec<u16>,
    pub bounds: IntRect,
    pub focus_order: Vec<WidgetId>,
}

/// The background, the top bar, the cover, the page blocks, the pages and their
/// decorations: all that goes under the section content.
#[must_use]
pub fn begin(frame: &Frame, state: &FrameState<'_>, view: &JournalView<'_>) -> Begun {
    let d = frame.dpr;
    let window = frame.window;
    let screen = RectF::new(0.0, 0.0, window.width * d, window.height * d);
    // Answer G3: the game behind the journal blurs, as behind the dialogs.
    let mut items = vec![crate::screens::sheet::backdrop(screen, d)];
    let mut hits = vec![hit(
        ids::SCREEN,
        RectF::new(0.0, 0.0, window.width * d, window.height * d),
        0,
        None,
    )];
    let bar = top_bar(&mut items, &mut hits, frame, state, view);
    if let Some(kind) = frame.hologram {
        holo::chrome(&mut items, frame, kind);
        return Begun {
            tabs_at: items.len(),
            items,
            hits,
            bar,
            marks_at: Vec::new(),
        };
    }
    cover(&mut items, frame);
    // The brass corners hold the cover: under the pages and the tabs.
    brass_corners(&mut items, frame);
    let tabs_at = items.len();
    for (rect, left) in stack_rects(frame) {
        stack(&mut items, frame, rect, left);
    }
    let mut marks_at = Vec::new();
    for (index, page) in frame.pages().iter().enumerate() {
        let left = frame.form == Form::Book && index == 0;
        // The liquid marks go on the paper, under its shading.
        marks_at.push(items.len() + 1);
        paper_page(&mut items, frame, *page, left);
    }
    Begun {
        items,
        hits,
        bar,
        tabs_at,
        marks_at,
    }
}

/// The section content, the tabs, the caption, the fade and the
/// accessibility tree.
#[expect(
    clippy::too_many_lines,
    reason = "the parts of the journal in their order, on paper and as a hologram"
)]
pub fn finish(
    frame: &Frame,
    state: &FrameState<'_>,
    view: &JournalView<'_>,
    begun: &mut Begun,
    body: SectionOut,
) -> Finished {
    let mut items = std::mem::take(&mut begun.items);
    let mut hits = std::mem::take(&mut begun.hits);
    let content_at = items.len();
    // Room for the tabs, the decorations and the fade after the content: a People spread
    // had about 40 items after its content.
    items.reserve(body.items.len() + 128);
    items.extend(body.items);
    hits.extend(body.hits);
    let ctx = frame.ctx(view);
    let mut under = Vec::new();
    let tabs = match frame.hologram {
        Some(kind) => {
            let row = Under::of(kind, state.section);
            let tabs = holo::tabs(&mut under, &mut hits, frame, kind, state, &ctx);
            holo::separator(&mut under, frame, kind, row);
            // The Map section has its prompts in this row.
            if frame.form == Form::Book && state.section != Section::Map {
                holo::caption(&mut items, frame, kind, &ctx, &body.caption, row);
            }
            tabs
        }
        None => draw_tabs(&mut under, &mut items, &mut hits, frame, state, &ctx),
    };
    // The short book has no bottom edge for the caption: only its accessibility node stays.
    if frame.form == Form::Book
        && !frame.short
        && frame.hologram.is_none()
        && !body.caption.is_empty()
    {
        let caption = Text::new(&ctx, &body.caption, FontRole::Ui, 15.0, text::MUTED);
        let width = ctx.text_width(&caption);
        let mid = frame.pt(frame.width / 2.0, frame.height - 8.0 - 9.0);
        items.push(ctx.text(mid.x - width / 2.0, mid.y, caption));
    }
    if frame.hologram.is_none() {
        decorate(
            &mut items,
            frame,
            state,
            view,
            begun,
            content_at,
            [&under, &body.keep_clear],
            &tabs,
        );
    }
    items.extend(body.over);
    items.splice(begun.tabs_at..begun.tabs_at, under);
    if frame.form == Form::Page && body.scrolls {
        fade(&mut items, frame, state, &ctx);
    }

    let mut panel = A11yNode::new(ids::PANEL, A11yRole::TabPanel).with_name(state.section.title());
    let names: &[&str] = match frame.form {
        Form::Book => &[
            da_i18n::text("journal-left-page"),
            da_i18n::text("journal-right-page"),
        ],
        Form::Page => &[da_i18n::text("journal-page")],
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
        .with_name(da_i18n::text("journal-sections"))
        .with_children(tabs);
    tab_list.description = None;
    let mut node =
        A11yNode::new(ids::SCREEN, A11yRole::Dialog).with_name(da_i18n::text("journal-title"));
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
    Finished {
        items,
        chrome: begun.tabs_at,
        hits,
        node,
        focus: body.focus,
        tiles,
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

/// The scale of the contents of the top bar: the layout scale on tvOS, as the dialogs
/// (`SheetCtx::units`), else 1.
#[expect(clippy::cast_possible_truncation, reason = "a scale fits in f32")]
fn bar_units(view: &JournalView<'_>) -> f32 {
    if view.layout.kind == crate::layout::LayoutKind::TvRails {
        view.layout.scale as f32
    } else {
        1.0
    }
}

/// The close button of the top bar (Back with keys), with its right end and middle at
/// `at` (CSS px): the size of the close button of the dialogs (the user, 2026-12-22), which
/// grow by the layout scale on tvOS (`SheetCtx::units`). Gives its CSS rect.
fn close_button(
    items: &mut Vec<DrawItem>,
    hits: &mut Vec<HitRegion>,
    ctx: &Ctx<'_>,
    state: &FrameState<'_>,
    view: &JournalView<'_>,
    at: (f32, f32),
    keyed: bool,
) -> RectF {
    let d = ctx.s;
    let units = bar_units(view);
    let button = Ctx {
        s: d * units,
        ..*ctx
    };
    let hologram = ctx.skin() == Skin::DeepSpace;
    let side = 44.0 * units;
    let (right, mid) = at;
    let symbols: Vec<Symbol> = state
        .prompts
        .close
        .as_ref()
        .filter(|_| keyed)
        .map_or_else(Vec::new, Ctx::prompt_symbols);
    let back = Text::new(
        &button,
        da_i18n::text("common-back"),
        FontRole::Button,
        15.0,
        text::LIGHT,
    );
    let content = button.symbols_width(&symbols, 6.0) + 8.0 * button.s + button.text_width(&back);
    let width = if keyed {
        (content / d + 24.0 * units).max(side)
    } else {
        side
    };
    let rect = RectF::new(right - width, mid - side / 2.0, width, side);
    let device = RectF::new(rect.x * d, rect.y * d, rect.width * d, rect.height * d);
    let border = if state.focus == Some(ids::CLOSE) {
        gold::GOLD
    } else {
        panel::LINE_STRONG
    };
    let (radius, fill) = if hologram {
        (crate::hologram::RADIUS * units * d, rgba(6, 34, 80, 0.72))
    } else {
        (side / 2.0 * d, panel::P3)
    };
    items.extend(boxed(device, radius, Paint::Solid(fill), Some((d, border))));
    if keyed {
        let x = device.x + (device.width - content) / 2.0;
        let end = button.symbols(items, &symbols, x, mid * d, 6.0);
        items.push(button.text(end + 8.0 * button.s, mid * d, back));
        hits.push(hit(ids::CLOSE, device, 3, Some(0)));
    } else {
        let (half, width) = (6.5 * button.s, 2.4 * button.s);
        cross(items, device.center(), half, width, text::LIGHT);
        hits.push(hit_circle(ids::CLOSE, device, 3, Some(0)));
    }
    rect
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
    // The bar is as wide as the leather cover (the user, journal review 2), inside the safe
    // area.
    let pad = match (frame.form, frame.hologram) {
        (_, Some(_)) => 0.0,
        (Form::Book, None) => 32.0,
        (Form::Page, None) => 16.0,
    };
    let book = frame.book();
    // With the tabs of the data holocron.
    let book = frame.hologram.map_or(book, |kind| {
        let first = holo::tab_rect(frame, kind, 0, true).x;
        RectF::new(first, book.y, book.x + book.width - first, book.height)
    });
    let cover = frame.rect(book);
    let left = (cover.x / d).max(frame.safe.x + pad);
    let right = ((cover.x + cover.width) / d).min(frame.safe.x + frame.safe.width - pad);
    let bar = RectF::new(left, frame.safe.y, (right - left).max(0.0), frame.bar);
    let mid = bar.y + bar.height / 2.0;
    let dev = |rect: RectF| RectF::new(rect.x * d, rect.y * d, rect.width * d, rect.height * d);
    let keyed = matches!(state.input, InputKind::Keyboard | InputKind::Gamepad);
    let close_label = da_i18n::text("journal-close");
    let (journal, paused) = (da_i18n::text("journal-title"), da_i18n::text("hud-paused"));
    let close = close_button(
        items,
        hits,
        &ctx,
        state,
        view,
        (bar.x + bar.width, mid),
        keyed,
    );
    // The title and "Paused" grow with the close button (the user, 2026-12-22).
    let u = bar_units(view);
    let big = Ctx { s: d * u, ..ctx };
    let paused_line = Text::new(&big, paused, FontRole::UiBold, 12.0, panel::P0);
    let pill_w = big.text_width(&paused_line) / d + 20.0 * u;
    let pill_h = (12.0 * LINE_HEIGHT_EM + 8.0) * u;
    let pill = RectF::new(
        close.x - 12.0 * u - pill_w,
        mid - pill_h / 2.0,
        pill_w,
        pill_h,
    );
    let paused_line = if frame.hologram.is_some() {
        holo::paused_box(items, dev(pill), d * u);
        Text {
            color: Rgba::rgb(0xEA, 0xF7, 0xFF),
            ..paused_line
        }
    } else {
        items.extend(boxed(
            dev(pill),
            pill_h / 2.0 * d,
            Paint::Solid(gold::PALE),
            None,
        ));
        paused_line
    };
    items.push(big.caps_text((pill.x + 10.0 * u) * d, mid * d, paused_line));
    let size = if frame.form == Form::Book { 22.0 } else { 20.0 };
    let room = (pill.x - 12.0 * u - bar.x) * d;
    let mut title = Text::new(&big, journal, FontRole::Title, size, text::LIGHT).max(room);
    if frame.hologram.is_some() {
        // "Holocrón de datos" is long for a phone.
        let fit = |title: &Text<'_>| (room - d) / big.text_width(title).max(1.0);
        if fit(&title) < 0.7 {
            title.style.letter_spacing_em = 0.03;
        }
        title.style.size_px *= fit(&title).clamp(0.6, 1.0);
    }
    items.push(big.text(bar.x * d, mid * d, title));

    let mut close_node = A11yNode::new(ids::CLOSE, A11yRole::Button).with_name(close_label);
    close_node.bounds = Some(dev(close).round_out());
    close_node.focusable = true;
    close_node.clickable = true;
    vec![
        A11yNode::new(ids::TITLE, A11yRole::Heading).with_name(journal),
        A11yNode::new(ids::PAUSED, A11yRole::Label).with_name(paused),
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

/// `point` turned by `degrees` (clockwise on the screen) around `center`.
fn turn(center: PointF, point: PointF, degrees: f32) -> PointF {
    let (sin, cos) = (degrees * PI / 180.0).sin_cos();
    let (dx, dy) = (point.x - center.x, point.y - center.y);
    PointF::new(
        center.x + dx * cos - dy * sin,
        center.y + dx * sin + dy * cos,
    )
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

/// Places and draws the decorations of the spread ([`super::decor`]) around what
/// `items` from `content_at`, the closed tabs and the keep-clear items draw: the liquid marks under the page
/// shading, the edge items on top. The page form keeps them clear of its whole content
/// rect: its content scrolls, and the decorations must not move with it. For the same reason
/// it keeps them clear of the box of the open tab, not of its focus ring.
#[expect(clippy::too_many_arguments, reason = "the parts of one page")]
fn decorate(
    items: &mut Vec<DrawItem>,
    frame: &Frame,
    state: &FrameState<'_>,
    view: &JournalView<'_>,
    begun: &Begun,
    content_at: usize,
    [closed_tabs, keep_clear]: [&[DrawItem]; 2],
    tabs: &[A11yNode],
) {
    let (content, keep_clear) = match frame.form {
        Form::Book => (&items[content_at..], keep_clear),
        Form::Page => (&[][..], &[][..]),
    };
    let blocked: Vec<RectF> = content
        .iter()
        .chain(keep_clear)
        .chain(closed_tabs)
        .filter_map(|item| item_bounds(item, view.painter))
        .map(|rect| frame.journal_rect(rect))
        .chain(corner_rects(frame))
        .chain(if frame.form == Form::Page {
            let mut clear = frame.content(false);
            clear.extend(open_tab_room(frame, state.section, tabs));
            clear
        } else {
            Vec::new()
        })
        .collect();
    let open_sides = frame.form == Form::Page;
    let space = super::decor::Space::new(frame.width, frame.height, frame.pages(), &blocked);
    let space = if open_sides {
        space.open_sides()
    } else {
        space
    };
    let draw = |space| super::decor::draw(frame, state.decorations, space, view.painter);
    let drawn = if view.painter.real_widths() {
        let key = (*frame, *state.decorations, space);
        state
            .kept_decor
            .borrow_mut()
            .get_or_draw(key, |key| draw(key.2.clone()))
    } else {
        // A build that only collects its texts (`Ui::tap_prepare`): the texts of these
        // decorations were measured when they were kept.
        let kept = state
            .kept_decor
            .borrow()
            .any_of(frame, state.decorations, open_sides);
        kept.unwrap_or_else(|| draw(space))
    };
    for (at, marks) in begun.marks_at.iter().zip(drawn.marks).rev() {
        items.splice(*at..*at, marks);
    }
    items.extend(drawn.edge);
}

/// The bounds of what an item draws, in device px (none for shadows, clips and layers).
fn item_bounds(item: &DrawItem, measure: &dyn crate::TextMeasure) -> Option<RectF> {
    let grow = |rect: RectF, by: f32| {
        RectF::new(
            rect.x - by,
            rect.y - by,
            rect.width + by * 2.0,
            rect.height + by * 2.0,
        )
    };
    match item {
        #[expect(clippy::cast_precision_loss, reason = "screen sizes fit in f32")]
        DrawItem::FillRect { rect, .. } => Some(RectF::new(
            rect.x as f32,
            rect.y as f32,
            rect.width as f32,
            rect.height as f32,
        )),
        DrawItem::Fill { shape, .. } => shape_bounds(shape),
        DrawItem::Stroke { shape, stroke } => {
            shape_bounds(shape).map(|rect| grow(rect, stroke.width / 2.0))
        }
        #[expect(clippy::cast_precision_loss, reason = "screen sizes fit in f32")]
        DrawItem::Image(image) => Some(RectF::new(
            image.dest.x as f32,
            image.dest.y as f32,
            image.dest.width as f32,
            image.dest.height as f32,
        )),
        DrawItem::Text(line) => {
            let width: f32 = line
                .spans
                .iter()
                .map(|span| measure.width(&span.text, &span.style))
                .sum();
            let width = line.max_width.map_or(width, |most| width.min(most));
            let height = line
                .spans
                .iter()
                .map(|span| span.style.size_px * LINE_HEIGHT_EM)
                .fold(0.0, f32::max);
            Some(RectF::new(line.origin.x, line.origin.y, width, height))
        }
        _ => None,
    }
}

/// The bounds of a shape, in its own units.
fn shape_bounds(shape: &Shape) -> Option<RectF> {
    match shape {
        Shape::Rect(rect) | Shape::Ellipse(rect) | Shape::RoundRect { rect, .. } => Some(*rect),
        Shape::RingArc {
            center,
            outer_radius,
            ..
        } => Some(RectF::new(
            center.x - outer_radius,
            center.y - outer_radius,
            outer_radius * 2.0,
            outer_radius * 2.0,
        )),
        Shape::Polygon(points) => {
            (!points.is_empty()).then(|| crate::hud::bubble::bounds_of(points))
        }
        Shape::Path(commands) => {
            let points: Vec<PointF> = commands
                .iter()
                .filter_map(|command| match command {
                    PathCmd::MoveTo(point) | PathCmd::LineTo(point) => Some(*point),
                    PathCmd::QuadTo { to, .. } | PathCmd::CubicTo { to, .. } => Some(*to),
                    PathCmd::Close => None,
                })
                .collect();
            (!points.is_empty()).then(|| crate::hud::bubble::bounds_of(&points))
        }
    }
}

/// The brass corners of the book, in journal px: no decoration covers them.
fn corner_rects(frame: &Frame) -> Vec<RectF> {
    let book = frame.shown_book();
    let size = 48.0;
    [
        (book.x, book.y),
        (book.x + book.width - size, book.y),
        (book.x, book.y + book.height - size),
        (book.x + book.width - size, book.y + book.height - size),
    ]
    .into_iter()
    .map(|(x, y)| RectF::new(x - 8.0, y - 8.0, size + 8.0, size + 8.0))
    .collect()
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
pub(super) fn tab_symbols(state: &FrameState<'_>, section: Section, index: usize) -> Vec<Symbol> {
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

/// The accessibility node of the tab of `section` at `rect` (device px).
pub(super) fn tab_node(section: Section, open: bool, rect: RectF) -> A11yNode {
    let mut node = A11yNode::new(tab_id(section), A11yRole::Tab).with_name(section.title());
    node.selected = Some(open);
    node.focusable = true;
    node.clickable = true;
    node.bounds = Some(rect.round_out());
    node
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
    let book = frame.shown_book();
    let side = frame.form == Form::Book;
    let label_size = match (side, compact_tabs(book)) {
        (true, false) => 14.0,
        (true, true) => 12.0,
        (false, _) => 13.0,
    };
    let mut nodes = Vec::new();
    let mut fasteners = Vec::new();
    let mut closed_fasteners = Vec::new();
    let mut closed = Vec::new();
    let mut x = book.x + 24.0;
    let zoom = if state.input == InputKind::Gamepad {
        0.7
    } else {
        0.85
    };
    let small = Ctx {
        s: k * zoom,
        ..*ctx
    };
    let mut label_style = ctx.style(FontRole::UiBold, label_size);
    label_style.letter_spacing_em = 0.08;
    let label_of = |section: Section, style| Text {
        words: section.title(),
        role: FontRole::UiBold,
        style,
        color: ink::INK,
        max_width: None,
    };
    // The top tabs all have one width, the same for each open tab: the longest name and the
    // widest key or button (journal review 2).
    let top_width = Section::ALL.iter().enumerate().fold(
        (0.0_f32, 0.0_f32),
        |(name, keys), (index, &section)| {
            let symbols = tab_symbols(state, section, index);
            let symbols_w = if symbols.is_empty() {
                0.0
            } else {
                4.0 + small.symbols_width(&symbols, 4.0) / k
            };
            (
                name.max(ctx.text_width(&label_of(section, label_style)) / k),
                keys.max(symbols_w),
            )
        },
    );
    // Each tab keeps room for the widest key or button, also when it shows none (the open
    // tab), so that its name does not move (journal review 2).
    let (widest_name, keys_room) = top_width;
    let side_keys_room = Section::ALL
        .iter()
        .enumerate()
        .map(|(index, &section)| {
            let symbols = tab_symbols(state, section, index);
            if symbols.is_empty() {
                0.0
            } else {
                6.0 + symbols
                    .iter()
                    .map(|symbol| small.symbol_size(symbol).1 / k)
                    .fold(0.0, f32::max)
            }
        })
        .fold(0.0, f32::max);
    // A narrow cover (a phone) gets smaller gaps and tabs, so that the row stays on it.
    #[expect(clippy::cast_precision_loss, reason = "three tabs")]
    let count = Section::ALL.len() as f32;
    let room = book.width - 24.0 - 12.0;
    let (top_width, top_gap) = {
        let width = 14.0 + top_width.0 + top_width.1 + 14.0;
        if count * width + (count - 1.0) * 12.0 <= room {
            (width, 12.0)
        } else {
            let gap = 6.0;
            (((room - (count - 1.0) * gap) / count).min(width), gap)
        }
    };
    if !side {
        // The names get smaller for a long one on a narrow phone.
        let fit = (top_width - 8.0 - keys_room) / widest_name.max(1.0);
        label_style.size_px *= fit.clamp(0.7, 1.0);
    }
    let label_of = |section| label_of(section, label_style);
    for (index, &section) in Section::ALL.iter().enumerate() {
        let on = section == state.section;
        let symbols = tab_symbols(state, section, index);
        let symbols_w = small.symbols_width(&symbols, 4.0) / k;
        let symbols_h = symbols
            .iter()
            .map(|symbol| small.symbol_size(symbol).1 / k)
            .fold(0.0, f32::max);
        let label = label_of(section);
        let label_w = ctx.text_width(&label) / k;
        // The key or the gamepad button is at the right of the name (journal review 2).
        let content_w = label_w + keys_room;
        let rect = if side {
            side_tab(book, index)
        } else {
            // The open tab keeps the size and the place of the others (W8).
            let rect = RectF::new(x, book.y - 30.0, top_width, 40.0);
            x += top_width + top_gap;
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
        let start = layer.len();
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
        let id = tab_id(section);
        // A click or a tap selects the tab: no ring for the pointer (W6).
        let keyed = matches!(state.input, InputKind::Keyboard | InputKind::Gamepad);
        let focused = keyed && state.focus == Some(id);
        // A lifted tab takes its fastener with it, and no page lies on it.
        let lifted = focused && state.focus_look.is_some();
        if !on && !lifted {
            closed.push(shape.clone());
        }
        let mut own_fastener = Vec::new();
        fastener(&mut own_fastener, frame, section, side, rect);
        if !lifted {
            let held = if on {
                &mut fasteners
            } else {
                &mut closed_fasteners
            };
            held.append(&mut own_fastener);
        }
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
            let total = word_w + side_keys_room;
            let top = rect.y + (rect.height - total) / 2.0;
            let cx = rect.x + area_w / 2.0;
            let center = frame.pt(cx, top + word_w / 2.0);
            let transform = LayerTransform {
                center,
                degrees: -90.0,
                ..LayerTransform::NONE
            }
            .on_pixels();
            let center = transform.center;
            layer.push(DrawItem::PushLayer(Layer {
                opacity: 255,
                filter: None,
                cache: None,
                transform: Some(transform),
                fade: None,
            }));
            layer.push(ctx.text(center.x - word_w * k / 2.0, center.y, word));
            layer.push(DrawItem::PopLayer);
            if !symbols.is_empty() {
                let at = frame.pt(cx - symbols_w / 2.0, top + word_w + 6.0 + symbols_h / 2.0);
                small.symbols(layer, &symbols, at.x, at.y, 4.0);
            }
        } else {
            let at = frame.pt(
                rect.x + (rect.width - content_w) / 2.0,
                rect.y + rect.height / 2.0,
            );
            layer.push(ctx.text(at.x, at.y, label));
            if !symbols.is_empty() {
                small.symbols(layer, &symbols, at.x + (label_w + 4.0) * k, at.y, 4.0);
            }
        }
        if lifted {
            layer.append(&mut own_fastener);
            let scale = crate::focus_look::NARROW_LIFT_SCALE;
            crate::focus_look::wrap(layer, start, device, 10.0 * k, scale, k);
        } else if focused {
            items.push(focus_ring(ctx, device, 10.0 * k));
        }
        #[expect(clippy::cast_possible_truncation, reason = "three tabs")]
        hits.push(hit(id, device, 3, Some(1 + index as u32)));
        nodes.push(tab_node(section, on, device));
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
pub(super) fn side_tab(book: RectF, index: usize) -> RectF {
    let (top, step) = side_tab_rhythm(book);
    #[expect(clippy::cast_precision_loss, reason = "three tabs")]
    let y = book.y + top + index as f32 * step;
    RectF::new(book.x - 44.0, y, 70.0, step - SIDE_TAB_GAP)
}

/// The cover above and below the pages of the book form, in journal px.
const PAGE_TOP: f32 = 22.0;

const SIDE_TAB_GAP: f32 = 14.0;
const SIDE_TAB_LENGTH: f32 = 118.0;
const SIDE_TAB_TOP: f32 = 70.0;

/// The space above the first side tab and the step from one tab to the next. A cover too
/// short for the normal tabs (the short book) gets tabs that share its height, from a little
/// below the top edge of the pages (the user, 2026-12-24) to a little above the bottom of
/// the cover.
fn side_tab_rhythm(book: RectF) -> (f32, f32) {
    let step = SIDE_TAB_LENGTH + SIDE_TAB_GAP;
    if book.height >= SIDE_TAB_TOP + 3.0 * step + SIDE_TAB_TOP {
        return (SIDE_TAB_TOP, step);
    }
    let (margin, top) = (12.0, PAGE_TOP + 12.0);
    (top, (book.height - top - margin + SIDE_TAB_GAP) / 3.0)
}

/// Is the side tab shorter than normal?
fn compact_tabs(book: RectF) -> bool {
    side_tab_rhythm(book).1 < SIDE_TAB_LENGTH + SIDE_TAB_GAP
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

/// The room of the open tab of the page form with its fastener, in journal px.
fn open_tab_room(frame: &Frame, section: Section, tabs: &[A11yNode]) -> Option<RectF> {
    const FASTENER: f32 = 12.0;
    let open = Section::ALL.iter().position(|&each| each == section)?;
    let bounds = tabs.get(open)?.bounds?;
    #[expect(clippy::cast_precision_loss, reason = "screen sizes fit in f32")]
    let tab = frame.journal_rect(RectF::new(
        bounds.x as f32,
        bounds.y as f32,
        bounds.width as f32,
        bounds.height as f32,
    ));
    Some(RectF::new(
        tab.x - FASTENER,
        tab.y,
        tab.width + 2.0 * FASTENER,
        tab.height + tab_reach(section, false) + FASTENER,
    ))
}

/// The fastener of a tab (`tabFastener`): a clip on People, tape on Hints, red thread on
/// Map. It holds the part of the open tab that reaches onto the page ([`tab_reach`]); a
/// closed tab has no such part, so the open page covers its fastener. `tab` is the tab box
/// in journal px, without that part.
pub(super) fn fastener(
    items: &mut Vec<DrawItem>,
    frame: &Frame,
    section: Section,
    side: bool,
    tab: RectF,
) {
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
                (tab.height - 24.0).min(94.0),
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
    if frame.hologram.is_none() {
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
    }
    let keyed = matches!(state.input, InputKind::Keyboard | InputKind::Gamepad);
    let Some(prompt) = state.prompts.scroll.as_ref().filter(|_| keyed) else {
        return;
    };
    let symbols = Ctx::prompt_symbols(prompt);
    let words = Text::new(
        ctx,
        da_i18n::text("journal-scroll"),
        FontRole::Ui,
        13.0,
        text::LIGHT,
    );
    let symbols_w = ctx.symbols_width(&symbols, 4.0) / k;
    let height = symbols
        .iter()
        .map(|symbol| ctx.symbol_size(symbol).1 / k)
        .fold(13.0 * 1.2, f32::max)
        + 12.0;
    let width = 12.0 + symbols_w + 6.0 + ctx.text_width(&words) / k + 12.0;
    let bottom = frame.hologram.map_or(frame.height - 14.0, |kind| {
        holo::scroll_pill_bottom(frame, kind)
    });
    let pill = RectF::new(
        frame.width / 2.0 - width / 2.0,
        bottom - height,
        width,
        height,
    );
    let device = frame.rect(pill);
    let radius = match frame.hologram {
        Some(_) => crate::hologram::RADIUS * k,
        None => device.height / 2.0,
    };
    items.extend(boxed(
        device,
        radius,
        Paint::Solid(rgba(23, 19, 15, 0.9)),
        Some((k, panel::LINE)),
    ));
    let mid = device.y + device.height / 2.0;
    let x = ctx.symbols(items, &symbols, device.x + 12.0 * k, mid, 4.0);
    items.push(ctx.text(x + 6.0 * k, mid, words));
}
