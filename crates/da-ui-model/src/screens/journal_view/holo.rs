//! The frame of the data holocron, the journal of *Yoda Stories*: a window of light above a
//! holocron, with the open tab as a part of the window (design "Jedi holocron" with its phone
//! and Apple TV boards, the user, 2026-12-29). The sizes are journal px, as in [`super::book`].

use crate::hit::HitRegion;
use crate::hologram::{JOINED_LIGHT, around, beam, cube, lines, stops};
use crate::hud::Symbol;
use crate::hud::draw::{Ctx, Text, boxed, focus_ring, hit, outset, shadow};
use crate::input::detect::InputKind;
use crate::theme::{FontRole, faded, rgba};
use crate::{
    CacheKey, DrawItem, Fade, Layer, Lift, Paint, PathCmd, PointF, RectF, Rgba, Shadow, Shape,
    Stroke, TextStyle,
};

use super::book::{Frame, FrameState, tab_symbols};
use super::look::Look;
use super::{Section, tab_id};

/// The forms of the data holocron.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Two columns, in the size of the book.
    Wide,
    Tv,
    /// Two columns in a short window: a phone on its side.
    Short,
    /// One column with the tabs on top.
    Tall,
}

/// The row under the content: its space to the bottom of the window of light, its height and
/// the space over it.
#[derive(Clone, Copy)]
struct Row {
    below: f32,
    height: f32,
    above: f32,
}

impl Row {
    const fn total(self) -> f32 {
        self.below + self.height + self.above
    }
}

/// The holocron and its light.
struct Cube {
    /// The middle of the top of the picture, in journal px.
    top: PointF,
    /// CSS px for each pixel of the picture.
    pixel: f32,
    /// The ends of the light at the window.
    base: [PointF; 2],
}

/// The height of the picture of the holocron in its pixels.
const CUBE_HEIGHT: f32 = 19.0;
/// The light starts this many pixels of the picture under its top, and is this wide there (a
/// half of the width).
const TIP: (f32, f32) = (5.0, 8.0);
/// The smallest free space at a side of the window with no safe area, in CSS px.
const SIDE_MARGIN: f32 = 16.0;

impl Kind {
    /// The factor of the sizes of the boards, which are in the CSS px of a 1280 × 800 window, of a
    /// phone, and in 1/1000 of the width of a TV.
    const fn unit(self) -> f32 {
        match self {
            Self::Wide => 1.148,
            Self::Tv => 1.067,
            Self::Short | Self::Tall => 1.0,
        }
    }

    #[must_use]
    pub fn look(self) -> Look {
        let unit = self.unit();
        let text = match self {
            Self::Wide => 20.0 * unit,
            Self::Tv | Self::Short => 16.5 * unit,
            Self::Tall => 18.0,
        };
        Look::hologram(text, unit, matches!(self, Self::Tv | Self::Short))
    }

    /// The space from the window of light to its content: at the sides and at the top.
    fn pad(self) -> (f32, f32) {
        match self {
            Self::Wide => (39.0, 30.0),
            Self::Tv => (30.0, 21.0),
            Self::Short => (18.0, 13.0),
            Self::Tall => (16.0, 20.0),
        }
    }

    /// The row of the page buttons.
    const fn buttons(self) -> Row {
        let (below, height, above) = match self {
            Self::Wide => (24.0, 50.0, 23.0),
            Self::Tv => (17.0, 39.0, 13.0),
            Self::Short => (9.0, 44.0, 6.0),
            Self::Tall => (16.0, 44.0, 14.0),
        };
        Row {
            below,
            height,
            above,
        }
    }

    /// The row of the name of the section, or of the prompts of the map.
    const fn words(self) -> Row {
        let (below, height, above) = match self {
            Self::Wide => (20.0, 28.0, 16.0),
            Self::Tv => (15.0, 28.0, 13.0),
            Self::Short => (9.0, 16.0, 9.0),
            Self::Tall => (16.0, 0.0, 0.0),
        };
        Row {
            below,
            height,
            above,
        }
    }
}

/// The window of light, in journal px.
#[must_use]
pub fn panel_rect(frame: &Frame, kind: Kind) -> RectF {
    let (left, right, bottom) = margins(frame);
    match kind {
        Kind::Wide => RectF::new(162.0, 18.0, 1231.0, 678.0),
        Kind::Tv => RectF::new(152.0, 12.0, frame.width - 159.0, frame.height - 75.0),
        Kind::Short => {
            let x = left + 100.0;
            RectF::new(x, 0.0, frame.width - x - right, frame.height - bottom)
        }
        Kind::Tall => {
            let below = if tall_has_cube(frame) {
                (84.0 / frame.scale - bottom_inset(frame)).max(16.0)
            } else {
                bottom
            };
            let top = TALL_TOP + TALL_TAB + TALL_JOIN;
            RectF::new(14.0, top, frame.width - 28.0, frame.height - top - below)
        }
    }
}

const TALL_TOP: f32 = 4.0;
const TALL_TAB: f32 = 40.0;
/// The space between a closed tab and the window; the open tab goes over it.
const TALL_JOIN: f32 = 8.0;
/// A narrow window lower than this has no holocron: the content needs the room.
const TALL_CUBE_FROM: f32 = 560.0;

fn tall_has_cube(frame: &Frame) -> bool {
    frame.height >= TALL_CUBE_FROM
}

/// The free space under the safe area, in journal px.
fn bottom_inset(frame: &Frame) -> f32 {
    (frame.window.height - frame.safe.y - frame.safe.height) / frame.scale
}

/// The space that the window keeps from the left, right and bottom of the journal: only where
/// the safe area gives none.
fn margins(frame: &Frame) -> (f32, f32, f32) {
    let (safe, window) = (frame.safe, frame.window);
    let room = |inset: f32| ((SIDE_MARGIN - inset) / frame.scale).max(0.0);
    (
        room(safe.x),
        room(window.width - safe.x - safe.width),
        room(window.height - safe.y - safe.height),
    )
}

/// The box of the tab `index`. The open tab goes on to the window of light.
#[must_use]
pub fn tab_rect(frame: &Frame, kind: Kind, index: usize, open: bool) -> RectF {
    let panel = panel_rect(frame, kind);
    #[expect(clippy::cast_precision_loss, reason = "three tabs")]
    let at = index as f32;
    let (first, height, gap, width, join): (f32, f32, f32, f32, f32) = match kind {
        Kind::Tall => {
            let width = (panel.width - 2.0 * TALL_JOIN) / 3.0;
            let x = panel.x + at * (width + TALL_JOIN);
            let reach = if open { TALL_JOIN } else { 0.0 };
            return RectF::new(x, TALL_TOP, width, TALL_TAB + reach);
        }
        Kind::Wide => (25.0, 71.0, 14.0, 147.0, 13.0),
        Kind::Tv => (17.0, 55.5, 10.5, 145.0, 13.0),
        Kind::Short => (10.0, 44.0, 8.0, 100.0, 8.0),
    };
    let step = f32::min(height + gap, (panel.height - 2.0 * first + gap) / 3.0);
    RectF::new(
        panel.x - width,
        panel.y + first + at * step,
        if open { width } else { width - join },
        step - gap,
    )
}

/// The columns of the window, in journal px, with no padding at the top and the bottom.
#[must_use]
pub fn columns(frame: &Frame, kind: Kind) -> Vec<RectF> {
    let panel = panel_rect(frame, kind);
    let (side, _) = kind.pad();
    if kind == Kind::Tall {
        return vec![inset_sides(panel, side)];
    }
    let gap = column_gap(kind);
    let width = ((panel.width - 2.0 * side - 2.0 * gap) / 2.0).max(0.0);
    [panel.x + side, panel.x + side + width + 2.0 * gap]
        .map(|x| RectF::new(x, panel.y, width, panel.height))
        .to_vec()
}

fn inset_sides(rect: RectF, by: f32) -> RectF {
    RectF::new(
        rect.x + by,
        rect.y,
        (rect.width - 2.0 * by).max(0.0),
        rect.height,
    )
}

/// The space at each side of the line between the columns.
const fn column_gap(kind: Kind) -> f32 {
    match kind {
        Kind::Wide => 32.0,
        Kind::Tv => 25.0,
        Kind::Short | Kind::Tall => 16.0,
    }
}

/// What is under the content of a section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Under {
    Buttons,
    Words,
    /// The map of a phone on its side takes the height of the window.
    Nothing,
}

impl Under {
    #[must_use]
    pub fn of(kind: Kind, section: Section) -> Self {
        match (section, kind) {
            (Section::People, _) => Self::Buttons,
            (Section::Map, Kind::Short) => Self::Nothing,
            (Section::Hints | Section::Map, _) => Self::Words,
        }
    }

    fn row(self, kind: Kind) -> Row {
        match self {
            Self::Buttons => kind.buttons(),
            Self::Words => kind.words(),
            Self::Nothing => Row {
                below: kind.pad().1,
                height: 0.0,
                above: 0.0,
            },
        }
    }
}

/// The content of each column over `under`, in journal px.
#[must_use]
pub fn content(frame: &Frame, kind: Kind, under: Under) -> Vec<RectF> {
    let top = kind.pad().1;
    let below = under.row(kind).total();
    columns(frame, kind)
        .into_iter()
        .map(|column| {
            RectF::new(
                column.x,
                column.y + top,
                column.width,
                (column.height - top - below).max(0.0),
            )
        })
        .collect()
}

/// The row under the content, across all columns, in journal px.
#[must_use]
pub fn row(frame: &Frame, kind: Kind, under: Under) -> RectF {
    let panel = inset_sides(panel_rect(frame, kind), kind.pad().0);
    let row = under.row(kind);
    RectF::new(
        panel.x,
        panel.y + panel.height - row.below - row.height,
        panel.width,
        row.height,
    )
}

/// The holocron, when it has room.
fn place_cube(frame: &Frame, kind: Kind) -> Option<Cube> {
    let panel = panel_rect(frame, kind);
    let bottom = panel.y + panel.height;
    let across = |half: f32| {
        let middle = panel.x + panel.width / 2.0;
        [
            PointF::new(middle - half, bottom),
            PointF::new(middle + half, bottom),
        ]
    };
    let below = |space: f32, pixel: f32| Cube {
        top: PointF::new(panel.x + panel.width / 2.0, bottom + space),
        pixel,
        base: across(panel.width * 0.36),
    };
    match kind {
        Kind::Wide => Some(below(54.0, 3.0)),
        Kind::Tv => {
            // The pixels of the boards are 1/1000 of the width of the screen.
            Some(below(23.0, 2.0 * frame.window.width / 1000.0))
        }
        Kind::Tall => tall_has_cube(frame).then(|| below(34.0 / frame.scale, 2.0)),
        Kind::Short => {
            let last = tab_rect(frame, kind, 2, false);
            let top = PointF::new(last.x + last.width / 2.0, bottom - 54.0);
            let start = last.y + last.height + 14.0;
            (start + 24.0 <= top.y).then(|| Cube {
                top,
                pixel: 2.0,
                base: [
                    PointF::new(panel.x, start),
                    PointF::new(panel.x, top.y + 12.0),
                ],
            })
        }
    }
}

/// The window is opaque: a glow behind it would show where the window and the open tab join.
const FILL: [Rgba; 2] = [Rgba::rgb(8, 45, 100), Rgba::rgb(12, 62, 129)];
const EDGE: Rgba = Rgba {
    r: 190,
    g: 234,
    b: 255,
    a: 242,
};
const LINES: Rgba = Rgba {
    r: 180,
    g: 230,
    b: 255,
    a: 18,
};
/// The light at a side of the window, and its width as a part of the width of the window.
const BAND: (Rgba, f32) = (
    Rgba {
        r: 90,
        g: 190,
        b: 255,
        a: 89,
    },
    0.05,
);
const GLOW: Rgba = Rgba {
    r: 80,
    g: 180,
    b: 255,
    a: 191,
};
/// The blur of the glow and of the light inside the window, in CSS px of a computer.
const GLOW_BLUR: f32 = 18.0;
const INNER_BLUR: f32 = 26.0;

const fn clear(color: Rgba) -> Rgba {
    Rgba { a: 0, ..color }
}

/// `rect` with its sides on whole device px, so that parts that touch have no gap.
fn whole(rect: RectF) -> RectF {
    let (x, y) = (rect.x.round(), rect.y.round());
    RectF::new(
        x,
        y,
        (rect.x + rect.width).round() - x,
        (rect.y + rect.height).round() - y,
    )
}

fn fill(rect: RectF, paint: Paint) -> DrawItem {
    DrawItem::Fill {
        shape: Shape::Rect(rect),
        paint,
    }
}

fn linear(start: PointF, end: PointF, colors: &[(f32, Rgba)]) -> Paint {
    Paint::Linear {
        start,
        end,
        stops: stops(colors),
    }
}

/// The fill of the window of light at `panel` (device px): the tab takes the colors that the
/// window has at its height.
fn window_paint(panel: RectF) -> Paint {
    linear(
        PointF::new(panel.x, panel.y),
        PointF::new(panel.x, panel.y + panel.height),
        &[(0.0, FILL[0]), (1.0, FILL[1])],
    )
}

/// What is the same in each section: the holocron with its light, and the window of light with
/// no light at the side of the tabs ([`open_tab`] draws it).
pub fn chrome(items: &mut Vec<DrawItem>, frame: &Frame, kind: Kind) {
    let px = frame.k / kind.unit();
    let panel = whole(frame.rect(panel_rect(frame, kind)));
    if let Some(place) = place_cube(frame, kind) {
        let pixel = (place.pixel * frame.dpr).round().max(1.0);
        let top = frame.pt(place.top.x, place.top.y);
        // The whole picture stays on the screen.
        let lowest = frame.window.height * frame.dpr - (CUBE_HEIGHT + 2.0) * pixel;
        let top = PointF::new(top.x, top.y.min(lowest));
        items.push(DrawItem::Image(cube(top, pixel)));
        let y = top.y + TIP.0 * pixel;
        let half = TIP.1 * pixel;
        let base = place.base.map(|point| frame.pt(point.x, point.y));
        let tip = [PointF::new(top.x - half, y), PointF::new(top.x + half, y)];
        items.push(beam(tip, base, false));
    }
    glow(items, panel, panel, px);
    items.push(fill(panel, window_paint(panel)));
    items.push(fill(panel, lines(LINES, None, px)));
    if kind != Kind::Tall {
        let right = PointF::new(panel.x + panel.width, panel.y);
        let band = panel.width * BAND.1;
        items.push(fill(
            RectF::new(right.x - band, panel.y, band, panel.height),
            linear(
                right,
                PointF::new(right.x - band, panel.y),
                &[(0.0, BAND.0), (1.0, clear(BAND.0))],
            ),
        ));
    }
    inner_light(items, frame, kind, panel, px);
    let line = px.round().max(1.0);
    let bottom = panel.y + panel.height - line;
    let edges = match kind {
        Kind::Tall => vec![bottom],
        _ => vec![panel.y, bottom],
    };
    for y in edges {
        items.push(fill(
            RectF::new(panel.x, y, panel.width, line),
            Paint::Solid(EDGE),
        ));
    }
}

/// The light at the edges inside the window, drawn on `part` of it: the window or the open tab.
/// It goes out through the side of the tabs, past them, so that both parts have the same light
/// where they join.
fn inner_light(items: &mut Vec<DrawItem>, frame: &Frame, kind: Kind, part: RectF, px: f32) {
    let panel = whole(frame.rect(panel_rect(frame, kind)));
    let tab = frame.rect(tab_rect(frame, kind, 0, true));
    let reach = 2.0 * INNER_BLUR * px;
    let open = if kind == Kind::Tall {
        let reach = reach + tab.height;
        RectF::new(panel.x, panel.y - reach, panel.width, panel.height + reach)
    } else {
        let reach = reach + tab.width;
        RectF::new(panel.x - reach, panel.y, panel.width + reach, panel.height)
    };
    items.push(DrawItem::PushClip(Shape::Rect(part)));
    items.push(DrawItem::Shadow(Shadow {
        cache: CacheKey(0x4A52_0000_0040),
        shape: Shape::Rect(open),
        offset: PointF::new(0.0, 0.0),
        blur_px: INNER_BLUR * px,
        spread_px: 0.0,
        color: rgba(110, 200, 255, 0.28),
        inset: true,
    }));
    items.push(DrawItem::PopClip);
}

/// The glow round `rect`, clipped to the outside of `hole`.
fn glow(items: &mut Vec<DrawItem>, rect: RectF, hole: RectF, px: f32) {
    let outer = RectF::from(outset(rect, 2.0 * GLOW_BLUR * px));
    items.push(DrawItem::PushClip(around(outer, hole)));
    items.push(shadow(
        0x4A52_0000_0041,
        Shape::Rect(rect),
        0.0,
        GLOW_BLUR * px,
        GLOW,
    ));
    items.push(DrawItem::PopClip);
}

/// The light at the side of the tabs of the window. There is none in the rows of the open tab: the
/// tab goes on into the window there.
fn side_light(items: &mut Vec<DrawItem>, panel: RectF, tab: RectF, px: f32) {
    let width = panel.width * BAND.1;
    let soft = 44.0 * px;
    let end = tab.y + tab.height;
    let bottom = panel.y + panel.height;
    for (top, bottom, top_band, bottom_band) in
        [(panel.y, tab.y, 0.0, soft), (end, bottom, soft, 0.0)]
    {
        let rect = RectF::new(panel.x, top, width, (bottom - top).max(0.0));
        items.push(DrawItem::PushLayer(Layer {
            opacity: u8::MAX,
            filter: None,
            cache: None,
            transform: None,
            fade: Some(Fade {
                top,
                bottom,
                top_band,
                bottom_band,
            }),
        }));
        items.push(fill(
            rect,
            linear(
                PointF::new(panel.x, top),
                PointF::new(panel.x + width, top),
                &[(0.0, BAND.0), (1.0, clear(BAND.0))],
            ),
        ));
        items.push(DrawItem::PopLayer);
    }
}

/// The open tab at `tab`, joined to the window `panel` (device px).
fn open_tab(items: &mut Vec<DrawItem>, frame: &Frame, kind: Kind, tab: RectF, px: f32) {
    let panel = whole(frame.rect(panel_rect(frame, kind)));
    let line = px.round().max(1.0);
    // The glow does not fall on the window.
    let far = RectF::from(outset(panel, tab.width + tab.height));
    items.push(DrawItem::PushClip(around(far, panel)));
    glow(items, tab, tab, px);
    items.push(DrawItem::PopClip);
    items.push(fill(tab, window_paint(panel)));
    items.push(fill(tab, lines(LINES, None, px)));
    inner_light(items, frame, kind, tab, px);
    let bright = rgba(90, 190, 255, 0.45);
    let start = PointF::new(tab.x, tab.y);
    let end = match kind {
        Kind::Tall => PointF::new(tab.x, tab.y + 26.0 * px),
        _ => PointF::new(tab.x + 60.0 * px, tab.y),
    };
    items.push(fill(
        tab,
        linear(start, end, &[(0.0, bright), (1.0, clear(bright))]),
    ));
    let mut edges = vec![RectF::new(tab.x, tab.y, tab.width, line)];
    if kind == Kind::Tall {
        // The top line of the window goes round the tab.
        let end = tab.x + tab.width;
        edges.push(RectF::new(panel.x, panel.y, tab.x - panel.x, line));
        edges.push(RectF::new(end, panel.y, panel.x + panel.width - end, line));
    } else {
        edges.push(RectF::new(
            tab.x,
            tab.y + tab.height - line,
            tab.width,
            line,
        ));
    }
    items.extend(
        edges
            .into_iter()
            .filter(|edge| edge.width > 0.0)
            .map(|edge| fill(edge, Paint::Solid(EDGE))),
    );
}

/// The light of the focused tab of the Apple TV on the window, behind the content (the user,
/// 2026-12-29). It starts with the color and the lines that the tab has at the window
/// ([`crate::hologram::JOINED_LIGHT`]), in all the rows of the lifted tab.
fn leak(items: &mut Vec<DrawItem>, panel: RectF, tab: RectF, unit: f32, px: f32) {
    let middle = tab.y + tab.height / 2.0;
    let half = 104.0 * unit;
    let top = (middle - half).max(panel.y);
    let rect = RectF::new(panel.x, top, 250.0 * unit, middle + half - top);
    let soft = half - tab.height / 2.0 * OPEN_TAB_SCALE - crate::focus_look::PULL_PX * px;
    items.push(DrawItem::PushClip(Shape::Rect(panel)));
    items.push(DrawItem::PushLayer(Layer {
        opacity: u8::MAX,
        filter: None,
        cache: None,
        transform: None,
        fade: Some(Fade {
            top: middle - half,
            bottom: middle + half,
            top_band: soft,
            bottom_band: soft,
        }),
    }));
    let (color, line) = JOINED_LIGHT;
    let strips = [1.0, 0.92, 0.8, 0.62, 0.42, 0.26, 0.14, 0.05, 0.0];
    #[expect(clippy::cast_precision_loss, reason = "a few strips")]
    let at = |index: usize| index as f32 / (strips.len() - 1) as f32;
    let colors: Vec<(f32, Rgba)> = strips
        .iter()
        .enumerate()
        .map(|(index, &alpha)| (at(index), faded(color, alpha)))
        .collect();
    let end = PointF::new(rect.x + rect.width, 0.0);
    items.push(fill(rect, linear(PointF::new(rect.x, 0.0), end, &colors)));
    // A pattern of lines has one color: the lines fade in strips.
    for (index, &alpha) in strips.iter().enumerate().take(strips.len() - 1) {
        let left = (rect.x + at(index) * rect.width).round();
        let right = (rect.x + at(index + 1) * rect.width).round();
        items.push(fill(
            RectF::new(left, rect.y, right - left, rect.height),
            lines(faded(line, alpha), None, px),
        ));
    }
    items.push(DrawItem::PopLayer);
    items.push(DrawItem::PopClip);
}

/// The names of the tabs in one size, which fits the longest name.
struct Labels {
    style: TextStyle,
    /// The widest key or button, with the space before the name.
    keys: f32,
    /// The space at the sides of a tab, in device px.
    side: f32,
}

/// The names get this small, then the spaces of the tab get smaller too.
const TIGHT_NAMES: f32 = 0.75;

/// The names, keys and spaces of the tabs of `width` device px, with the space `margin` at the
/// sides and names of `name_px`.
fn labels(
    ctx: &Ctx<'_>,
    small: &Ctx<'_>,
    state: &FrameState<'_>,
    (width, margin, name_px): (f32, f32, f32),
) -> Labels {
    let mut style = ctx.style(FontRole::Button, name_px);
    style.letter_spacing_em = 0.08;
    let mut keys = 0.0_f32;
    let mut widest = 0.0_f32;
    for (index, &section) in Section::ALL.iter().enumerate() {
        let symbols = tab_symbols(state, section, index);
        if !symbols.is_empty() {
            keys = keys.max(small.symbols_width(&symbols, 4.0));
        }
        widest = widest.max(ctx.width(&section.title().to_uppercase(), &style));
    }
    let spaced = |side: f32, gap: f32| {
        let keys = if keys > 0.0 { keys + gap * ctx.s } else { 0.0 };
        let fit = (width - 2.0 * side * ctx.s - keys) / widest.max(1.0);
        (fit, keys, side * ctx.s)
    };
    let mut found = spaced(margin, 9.0);
    if found.0 < TIGHT_NAMES {
        found = spaced(7.0, 5.0);
    }
    let (fit, keys, side) = found;
    style.size_px *= fit.clamp(0.6, 1.0);
    Labels { style, keys, side }
}

/// The tabs, the light that belongs to them and the line between the columns. All of it goes
/// under the content.
pub fn tabs(
    items: &mut Vec<DrawItem>,
    hits: &mut Vec<HitRegion>,
    frame: &Frame,
    kind: Kind,
    state: &FrameState<'_>,
    ctx: &Ctx<'_>,
) -> Vec<crate::a11y::A11yNode> {
    let px = frame.k / kind.unit();
    let u = kind.unit();
    let panel = whole(frame.rect(panel_rect(frame, kind)));
    let unit = Ctx {
        s: frame.k * u,
        ..*ctx
    };
    let small = Ctx {
        s: unit.s
            * if state.input == InputKind::Gamepad {
                0.85
            } else {
                0.95
            },
        ..*ctx
    };
    let (size, space) = match kind {
        Kind::Wide => (15.0, 10.0),
        Kind::Tv | Kind::Short | Kind::Tall => (14.0, 12.0),
    };
    let closed_width = tab_rect(frame, kind, 0, false).width * frame.k;
    let labels = labels(&unit, &small, state, (closed_width, space, size));
    let mut nodes = Vec::new();
    for (index, &section) in Section::ALL.iter().enumerate() {
        let on = section == state.section;
        let tab = whole(frame.rect(tab_rect(frame, kind, index, on)));
        let id = tab_id(section);
        let keyed = matches!(state.input, InputKind::Keyboard | InputKind::Gamepad);
        let focused = keyed && state.focus == Some(id);
        let lifted = focused && on && state.focus_look.is_some() && kind != Kind::Tall;
        let face = Face {
            section,
            index,
            on,
            tab,
            labels: &labels,
        };
        if on {
            if kind != Kind::Tall {
                side_light(items, panel, tab, px);
            }
            if lifted {
                leak(items, panel, tab, unit.s, px);
                items.push(lifted_tab(&face, state, (&unit, &small), px));
            } else {
                open_tab(items, frame, kind, tab, px);
            }
        } else {
            items.extend(boxed(
                tab,
                0.0,
                Paint::Solid(rgba(8, 40, 92, 0.85)),
                Some((px.round().max(1.0), rgba(170, 226, 255, 0.55))),
            ));
        }
        if !lifted {
            face.draw(items, state, &unit, &small, kind);
        }
        if focused && !lifted {
            items.push(focus_ring(&unit, tab, 0.0));
        }
        #[expect(clippy::cast_possible_truncation, reason = "three tabs")]
        hits.push(hit(id, tab, 3, Some(1 + index as u32)));
        nodes.push(super::book::tab_node(section, on, tab));
    }
    nodes
}

/// The name and the key of one tab.
struct Face<'a> {
    section: Section,
    index: usize,
    on: bool,
    /// The box of the tab, in device px.
    tab: RectF,
    labels: &'a Labels,
}

impl Face<'_> {
    fn draw(
        &self,
        items: &mut Vec<DrawItem>,
        state: &FrameState<'_>,
        ctx: &Ctx<'_>,
        small: &Ctx<'_>,
        kind: Kind,
    ) {
        let symbols = tab_symbols(state, self.section, self.index);
        let name = Text {
            words: self.section.title(),
            role: FontRole::Button,
            style: self.labels.style,
            color: if self.on {
                Rgba::rgb(0xFF, 0xFF, 0xFF)
            } else {
                Rgba::rgb(0xBF, 0xE6, 0xFF)
            },
            max_width: None,
        };
        // The digits of a keyboard are before the name, the buttons of a gamepad after it.
        let digit = matches!(symbols.first(), Some(Symbol::KeyCap(_)));
        let middle = self.tab.y + self.tab.height / 2.0;
        let start = self.tab.x + self.labels.side;
        if kind == Kind::Tall {
            let keys = if symbols.is_empty() {
                0.0
            } else {
                self.labels.keys
            };
            let width = ctx.text_width(&name) + keys;
            // The name of the open tab stays at the height of the others.
            let middle = self.tab.y + TALL_TAB / 2.0 * ctx.s;
            let mut x = self.tab.x + (self.tab.width - width) / 2.0;
            if digit {
                small.symbols(items, &symbols, x, middle, 4.0);
                x += keys;
            }
            items.push(ctx.text(x, middle, name));
            if !digit {
                let x = x + ctx.text_width(&name) + keys - small.symbols_width(&symbols, 4.0);
                small.symbols(items, &symbols, x, middle, 4.0);
            }
            return;
        }
        if digit {
            small.symbols(items, &symbols, start, middle, 4.0);
            items.push(ctx.text(start + self.labels.keys, middle, name));
        } else {
            items.push(ctx.text(start, middle, name));
            let end = self.tab.x + self.tab.width - self.labels.side;
            small.symbols(
                items,
                &symbols,
                end - small.symbols_width(&symbols, 4.0),
                middle,
                4.0,
            );
        }
    }
}

/// The open tab with the focus on the Apple TV: it grows to the left and stays joined to the
/// window. [`crate::hologram`] gives it the light and the lines.
fn lifted_tab(
    face: &Face<'_>,
    state: &FrameState<'_>,
    (ctx, small): (&Ctx<'_>, &Ctx<'_>),
    px: f32,
) -> DrawItem {
    let tab = face.tab;
    let (right, bottom) = (tab.x + tab.width, tab.y + tab.height);
    let line = px.round().max(1.0);
    let half = line / 2.0;
    let mut items = vec![
        fill(tab, Paint::Solid(FILL[1])),
        DrawItem::Stroke {
            shape: Shape::Path(vec![
                PathCmd::MoveTo(PointF::new(right, tab.y + half)),
                PathCmd::LineTo(PointF::new(tab.x + half, tab.y + half)),
                PathCmd::LineTo(PointF::new(tab.x + half, bottom - half)),
                PathCmd::LineTo(PointF::new(right, bottom - half)),
            ]),
            stroke: Stroke::new(line, Paint::Solid(EDGE)),
        },
    ];
    face.draw(&mut items, state, ctx, small, Kind::Tv);
    DrawItem::Lift(Lift {
        rect: tab,
        radius: 0.0,
        scale: OPEN_TAB_SCALE,
        px,
        joined: Some(right),
        items,
    })
}

/// The open tab with the focus grows by this scale.
const OPEN_TAB_SCALE: f32 = 1.12;

/// The line between the columns, down to `under`.
pub fn separator(items: &mut Vec<DrawItem>, frame: &Frame, kind: Kind, under: Under) {
    let content = content(frame, kind, under);
    let [left, _] = content.as_slice() else {
        return;
    };
    let x = left.x + left.width + column_gap(kind);
    let rect = frame.rect(RectF::new(x, left.y, 0.0, left.height));
    let line = (frame.k / kind.unit()).round().max(1.0);
    items.push(fill(
        RectF::new(rect.x.round(), rect.y, line, rect.height),
        Paint::Solid(kind.look().rule),
    ));
}

/// The box "Paused" of the top bar at `rect`, with `px` device px for each CSS px.
pub fn paused_box(items: &mut Vec<DrawItem>, rect: RectF, px: f32) {
    let radius = crate::hologram::RADIUS * px;
    items.extend(boxed(
        rect,
        radius,
        Paint::Solid(rgba(11, 57, 122, 0.95)),
        Some((px, Rgba::rgb(0xBF, 0xEA, 0xFF))),
    ));
    items.push(DrawItem::Fill {
        shape: crate::hud::draw::round_rect(rect, radius),
        paint: lines(rgba(180, 230, 255, 0.12), None, px),
    });
}

/// The words of the section in the row under the content.
pub fn caption(
    items: &mut Vec<DrawItem>,
    frame: &Frame,
    kind: Kind,
    ctx: &Ctx<'_>,
    words: &str,
    under: Under,
) {
    let row = frame.rect(row(frame, kind, under));
    let look = kind.look();
    let line = Text::new(ctx, words, FontRole::Ui, 15.0 * look.unit, look.number);
    let width = ctx.text_width(&line);
    items.push(ctx.text(
        row.x + (row.width - width) / 2.0,
        row.y + row.height / 2.0,
        line,
    ));
}

/// The prompt "Scroll" of a narrow window with keys, at the bottom of the window of light.
#[must_use]
pub fn scroll_pill_bottom(frame: &Frame, kind: Kind) -> f32 {
    let panel = panel_rect(frame, kind);
    panel.y + panel.height - 8.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Insets, Viewport, compute_layout};
    use crate::skin::Skin;

    fn frame(width: f64, height: f64, tv: bool, inset: f64) -> (Frame, Kind) {
        let insets = Insets {
            top: inset,
            right: inset,
            bottom: inset,
            left: inset,
        };
        let viewport = Viewport::new(width, height, 2.0)
            .with_tv(tv)
            .with_safe_area(insets)
            .with_skin(Skin::DeepSpace);
        let frame = Frame::new(&compute_layout(viewport));
        let kind = frame.hologram.expect("the skin has a data holocron");
        (frame, kind)
    }

    /// In each form and size, the window of light and its tabs are on the screen, the content
    /// has room, and the tabs do not touch.
    #[test]
    fn the_window_fits_in_each_form() {
        for (width, height, tv, inset, expected) in [
            (1280.0, 800.0, false, 0.0, Kind::Wide),
            (1920.0, 1080.0, false, 0.0, Kind::Wide),
            (1024.0, 768.0, false, 0.0, Kind::Wide),
            (1920.0, 1080.0, true, 60.0, Kind::Tv),
            (852.0, 393.0, false, 21.0, Kind::Short),
            (667.0, 375.0, false, 0.0, Kind::Short),
            (393.0, 852.0, false, 34.0, Kind::Tall),
            (320.0, 568.0, false, 0.0, Kind::Tall),
            (820.0, 1180.0, false, 20.0, Kind::Tall),
        ] {
            let (frame, kind) = frame(width, height, tv, inset);
            let name = format!("{width} × {height}");
            assert_eq!(kind, expected, "{name}");
            let window = frame.window;
            let on_screen = |rect: RectF| {
                let rect = frame.rect(rect);
                rect.x >= 0.0
                    && rect.y >= 0.0
                    && rect.x + rect.width <= window.width * frame.dpr + 0.5
                    && rect.y + rect.height <= window.height * frame.dpr + 0.5
            };
            let panel = panel_rect(&frame, kind);
            assert!(on_screen(panel), "{name}: {panel:?}");
            let tabs = [0, 1, 2].map(|index| tab_rect(&frame, kind, index, false));
            for pair in tabs.windows(2) {
                assert!(on_screen(pair[0]) && on_screen(pair[1]), "{name}: {tabs:?}");
                let beside = pair[0].x + pair[0].width < pair[1].x;
                let under = pair[0].y + pair[0].height < pair[1].y;
                assert!(beside || under, "{name}: {tabs:?}");
            }
            for section in Section::ALL {
                for column in content(&frame, kind, Under::of(kind, section)) {
                    assert!(
                        column.width > 180.0 && column.height > 150.0,
                        "{name} {section:?}: {column:?}"
                    );
                }
            }
            if let Some(cube) = place_cube(&frame, kind) {
                let y = frame.pt(cube.top.x, cube.top.y).y;
                assert!(y < window.height * frame.dpr, "{name}");
            }
        }
    }
}
