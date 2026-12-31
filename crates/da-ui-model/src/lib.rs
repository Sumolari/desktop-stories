//! The logic of the Desktop Stories UI.
//!
//! This crate keeps the state of the UI and makes a [`Scene`]: a list of draw items that
//! `da-ui-rendering` draws with the GPU (`wgpu`) or the CPU (`tiny-skia`). This crate has
//! no drawing dependency. Layout needs the width of text, so it asks a [`TextMeasure`]
//! that the renderer gives.
//!
//! Coordinates are in device pixels, with `y` down. Angles are in degrees; 0° points to
//! `+x` (three o'clock) and the angle grows clockwise on the screen.
//!
//! Redraw only on change (answer 59): the scene is a list of [`Part`]s, each with its
//! bounds. [`Scene::damage_since`] compares two scenes and gives the changed areas as a
//! [`Damage`].

pub mod a11y;
pub mod autosave;
pub mod dialogs;
pub mod focus_look;
pub mod fog;
pub mod game_icon;
pub mod hit;
pub mod hologram;
pub mod hud;
pub mod hud_geometry;
pub mod input;
pub mod journal;
pub mod layout;
pub mod map;
pub mod mention;
pub mod options;
pub mod pad_icon;
pub mod qr;
pub mod save_name;
pub mod saves;
pub mod screens;
mod shadow_key;
pub mod skin;
pub mod theme;
pub mod ui;

use std::collections::{HashMap, HashSet};

/// A color with straight (not premultiplied) alpha, 8 bits for each channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    /// An opaque color.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
}

/// A rectangle in whole device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IntRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl IntRect {
    #[must_use]
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// The edges as `(left, top, right, bottom)`; right and bottom are outside the rect.
    #[must_use]
    pub fn edges(&self) -> (i64, i64, i64, i64) {
        let left = i64::from(self.x);
        let top = i64::from(self.y);
        (
            left,
            top,
            left + i64::from(self.width),
            top + i64::from(self.height),
        )
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// True if the two rects share at least one pixel.
    #[must_use]
    pub fn intersects(&self, other: &Self) -> bool {
        self.intersection(other).is_some()
    }

    /// The pixels in both rects, or `None` if no pixel is in both.
    #[must_use]
    pub fn intersection(&self, other: &Self) -> Option<Self> {
        let (l0, t0, r0, b0) = self.edges();
        let (l1, t1, r1, b1) = other.edges();
        Self::from_edges(l0.max(l1), t0.max(t1), r0.min(r1), b0.min(b1))
    }

    /// The smallest rect that holds the two rects. An empty rect adds nothing.
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let (l0, t0, r0, b0) = self.edges();
        let (l1, t1, r1, b1) = other.edges();
        Self::from_edges(l0.min(l1), t0.min(t1), r0.max(r1), b0.max(b1)).unwrap_or(*self)
    }

    /// True if the point is inside; the right and bottom edges are outside.
    #[must_use]
    pub fn contains(&self, point: PointF) -> bool {
        let (left, top, right, bottom) = self.edges();
        #[expect(
            clippy::cast_precision_loss,
            reason = "the edges come from i32 and u32 values, which f64 holds exactly"
        )]
        let (left, top, right, bottom) = (left as f64, top as f64, right as f64, bottom as f64);
        let (x, y) = (f64::from(point.x), f64::from(point.y));
        x >= left && x < right && y >= top && y < bottom
    }

    /// The center point.
    #[must_use]
    pub fn center(&self) -> PointF {
        RectF::from(*self).center()
    }

    /// A rect from its edges; `None` if it has no pixel. Edges out of the `i32` range are
    /// clamped.
    fn from_edges(left: i64, top: i64, right: i64, bottom: i64) -> Option<Self> {
        if right <= left || bottom <= top {
            return None;
        }
        let clamp = |value: i64| {
            i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
        };
        let size = |from: i64, to: i64| u32::try_from(to - from).unwrap_or(u32::MAX);
        Some(Self::new(
            clamp(left),
            clamp(top),
            size(left, right),
            size(top, bottom),
        ))
    }
}

/// A point in device pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointF {
    pub x: f32,
    pub y: f32,
}

impl PointF {
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// A rectangle in device pixels, not snapped to whole pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl RectF {
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[must_use]
    pub fn center(&self) -> PointF {
        PointF::new(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Whether `point` is in the rect (the right and bottom edges are out).
    #[must_use]
    pub fn contains(&self, point: PointF) -> bool {
        point.x >= self.x
            && point.y >= self.y
            && point.x < self.x + self.width
            && point.y < self.y + self.height
    }

    /// The smallest whole-pixel rect that holds this rect.
    #[must_use]
    pub fn round_out(&self) -> IntRect {
        let left = f64::from(self.x).floor();
        let top = f64::from(self.y).floor();
        let right = f64::from(self.x + self.width).ceil();
        let bottom = f64::from(self.y + self.height).ceil();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "`as` saturates; scene coordinates are far inside the i64 range"
        )]
        let edges = (left as i64, top as i64, right as i64, bottom as i64);
        IntRect::from_edges(edges.0, edges.1, edges.2, edges.3).unwrap_or(IntRect::new(0, 0, 0, 0))
    }
}

impl From<IntRect> for RectF {
    #[expect(
        clippy::cast_precision_loss,
        reason = "UI rects are far below 2^24 device pixels"
    )]
    fn from(rect: IntRect) -> Self {
        Self::new(
            rect.x as f32,
            rect.y as f32,
            rect.width as f32,
            rect.height as f32,
        )
    }
}

/// The id of one UI element. Hit regions ([`hit`]) and accessibility nodes ([`a11y`]) use
/// the same id for the same element, so an action from either one names the same element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WidgetId(pub u64);

impl WidgetId {
    /// The id of the window: the root of the accessibility tree.
    pub const ROOT: Self = Self(0);
}

/// The font families of the UI (`docs/ui-rework/decisions/style.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontFamily {
    /// Titles, key caps and button labels.
    JosefinSans,
    /// Game texts, bubbles and the journal.
    Alegreya,
    /// Alegreya slanted: the JS `font-style: italic` (`.jr-bubble-status`). The program has no
    /// italic file of Alegreya (the JS UI had none too), so the renderer slants the upright
    /// glyphs, as the browser did.
    AlegreyaItalic,
    /// Item names.
    Spectral,
    /// The monospace font `JetBrains Mono` (`--font-mono` of the JS UI): the Save file name
    /// and the About notices.
    Mono,
}

/// The style of one text run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub family: FontFamily,
    /// The CSS weight, 100 to 900.
    pub weight: u16,
    /// The font size in device pixels.
    pub size_px: f32,
    /// The space added after each letter, in em.
    pub letter_spacing_em: f32,
}

/// The width of text, for layout. `da-ui-rendering` implements it with the real fonts;
/// tests of this crate use a fixed-width fake.
pub trait TextMeasure {
    /// The width in device pixels of `text` on one line in `style`.
    fn width(&self, text: &str, style: &TextStyle) -> f32;
    /// The width in device pixels of each part `ranges` of `text` on one line in `style`:
    /// for the words of a paragraph. The ranges are in order and do not overlap. The
    /// default measures each part alone; a measure with fonts can shape `text` once.
    fn widths(&self, text: &str, ranges: &[std::ops::Range<usize>], style: &TextStyle) -> Vec<f32> {
        ranges
            .iter()
            .map(|range| self.width(&text[range.clone()], style))
            .collect()
    }
    /// From the top of the line box of a one-style line in `style` down to its baseline, in
    /// device pixels. The default is for measures with no fonts.
    fn baseline(&self, style: &TextStyle) -> f32 {
        style.size_px * 0.95
    }
    /// From the baseline up to the top of the capitals in `style`, in device pixels. The
    /// default is for measures with no fonts.
    fn cap_height(&self, style: &TextStyle) -> f32 {
        style.size_px * 0.7
    }
    /// Starts to shape each paragraph of `text` in `style` away from this thread, so that
    /// a later [`Self::widths`] or [`Self::width`] of it does not shape it here. False
    /// when this measure cannot (the default).
    fn prepare(&self, _text: &str, _style: &TextStyle) -> bool {
        false
    }
    /// True while texts of [`Self::prepare`] are still to shape.
    fn preparing(&self) -> bool {
        false
    }
    /// The [`Self::width`] of `text` when this measure has its shape now: `None` when a
    /// width would shape it (the default).
    fn shaped_width(&self, _text: &str, _style: &TextStyle) -> Option<f32> {
        None
    }
    /// The [`Self::widths`] of the parts of `text` when this measure has the shapes of all
    /// its paragraphs now: `None` when the widths would shape one (the default).
    fn shaped_widths(
        &self,
        _text: &str,
        _ranges: &[std::ops::Range<usize>],
        _style: &TextStyle,
    ) -> Option<Vec<f32>> {
        None
    }
    /// False when the widths are not the widths of the texts (a measure that only collects
    /// the texts gives 0): then a result made from them must not be kept.
    fn real_widths(&self) -> bool {
        true
    }
    /// An id that no other measure of the process has: a result made from the widths of
    /// this measure can be kept under it ([`journal::wrap_text`]). `None` keeps nothing
    /// (the default).
    fn cache_id(&self) -> Option<u64> {
        None
    }
}

/// The radius of each corner of a rounded rect, in device pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radii {
    pub top_left: f32,
    pub top_right: f32,
    pub bottom_right: f32,
    pub bottom_left: f32,
}

impl Radii {
    /// The same radius on the four corners.
    #[must_use]
    pub const fn all(radius: f32) -> Self {
        Self {
            top_left: radius,
            top_right: radius,
            bottom_right: radius,
            bottom_left: radius,
        }
    }
}

/// One step of a free path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCmd {
    MoveTo(PointF),
    LineTo(PointF),
    QuadTo {
        control: PointF,
        to: PointF,
    },
    CubicTo {
        control1: PointF,
        control2: PointF,
        to: PointF,
    },
    Close,
}

/// A shape to fill, stroke, clip with or blur for a shadow.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Rect(RectF),
    RoundRect {
        rect: RectF,
        radii: Radii,
    },
    /// The ellipse inside the rect (a circle if the rect is a square).
    Ellipse(RectF),
    /// A part of a ring between two radii, from `start_deg` clockwise through `sweep_deg`.
    /// A sweep of 360° or more is a full ring.
    RingArc {
        center: PointF,
        inner_radius: f32,
        outer_radius: f32,
        start_deg: f32,
        sweep_deg: f32,
    },
    /// A closed polygon (for example torn paper).
    Polygon(Vec<PointF>),
    /// A free path (for example an icon).
    Path(Vec<PathCmd>),
}

/// One color stop of a gradient; `offset` goes from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientStop {
    pub offset: f32,
    pub color: Rgba,
}

/// Parallel lines that repeat: stripes at 45°, paper lines, hatching.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinePattern {
    /// The direction of the lines.
    pub angle_deg: f32,
    /// The distance from one line to the next, across the lines.
    pub period_px: f32,
    /// The thickness of each line.
    pub line_px: f32,
    pub color: Rgba,
    /// The color between the lines; `None` leaves it clear.
    pub background: Option<Rgba>,
}

/// The noise textures (port of the SVG `feTurbulence` filters, answer 51). The back end makes
/// each one once as a tile that repeats, for each device pixel ratio, and keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoiseKind {
    /// The leather of the journal cover. The deleted CSS has no other noise.
    Leather,
}

/// The paint of a fill or stroke.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid(Rgba),
    Linear {
        start: PointF,
        end: PointF,
        stops: Vec<GradientStop>,
    },
    Radial {
        center: PointF,
        radius: f32,
        stops: Vec<GradientStop>,
    },
    Lines(LinePattern),
    /// A cached noise texture, repeated, with an opacity from 0 to 255.
    Noise {
        kind: NoiseKind,
        opacity: u8,
    },
}

/// A dash pattern: `on` px drawn, `off` px clear, starting `offset` px into the pattern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dash {
    pub on: f32,
    pub off: f32,
    pub offset: f32,
}

/// The form of the open ends of a stroke (CSS `stroke-linecap`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineCap {
    #[default]
    Butt,
    Round,
    Square,
}

/// The form of the corners of a stroke (CSS `stroke-linejoin`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// The line along the edge of a shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub paint: Paint,
    pub dash: Option<Dash>,
    pub cap: LineCap,
    pub join: LineJoin,
}

impl Stroke {
    /// A stroke with butt caps, miter joins and no dash (the CSS defaults).
    #[must_use]
    pub const fn new(width: f32, paint: Paint) -> Self {
        Self {
            width,
            paint,
            dash: None,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
        }
    }
}

/// A name for a picture that a back end makes once and keeps (a blur mask, a static
/// layer). Equal keys must mean equal pictures; the model chooses the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CacheKey(pub u64);

/// A texture that images come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureId {
    /// The game picture. `frame` changes when the picture changes, so the scene changes too.
    GameView { frame: u64 },
    /// The tiles of the game data (items).
    Tiles,
    /// The art of the UI (Mapa, the journal sprite).
    Art,
    /// The open holocron below the dialogs of *Yoda Stories*.
    Holocron,
    /// Another picture of the model (for example a help picture). `version` changes when the
    /// picture changes.
    Picture { id: u32, version: u64 },
}

/// A part of a texture, drawn into `dest` on whole device pixels: with nearest scaling, or with
/// mixed pixels when the host uploads the texture as a smooth one (the app icons).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Image {
    pub texture: TextureId,
    pub source: IntRect,
    pub dest: IntRect,
    /// A rotation around the center of `dest` after the scale (the corner art is at −3°).
    /// The back end scales with nearest first and then rotates with bilinear filtering.
    pub rotation_deg: f32,
    /// 0 to 255.
    pub opacity: u8,
}

impl Image {
    /// The scale from `source` to `dest` if it is the same whole number on both axes.
    #[must_use]
    pub fn integer_scale(&self) -> Option<u32> {
        let (sw, sh) = (self.source.width, self.source.height);
        if sw == 0
            || sh == 0
            || !self.dest.width.is_multiple_of(sw)
            || !self.dest.height.is_multiple_of(sh)
        {
            return None;
        }
        let scale = self.dest.width / sw;
        (scale == self.dest.height / sh).then_some(scale)
    }
}

/// A band behind the glyphs of a span: the gold band under words in capitals. It covers the
/// x range of the span glyphs; `top_em` and `bottom_em` are below the top of the line box,
/// in em of the span size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextBand {
    pub color: Rgba,
    pub top_em: f32,
    pub bottom_em: f32,
}

/// A part of a line with one style.
#[derive(Clone, Debug, PartialEq)]
pub struct TextSpan {
    pub text: String,
    pub style: TextStyle,
    pub color: Rgba,
    pub band: Option<TextBand>,
}

/// One line of text (a glyph run for each span). The layout breaks paragraphs into lines.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    /// The top left corner of the line box.
    pub origin: PointF,
    /// The spans, from left to right.
    pub spans: Vec<TextSpan>,
    /// With a width, a line that is too wide ends in "…".
    pub max_width: Option<f32>,
}

/// The blurred shadow or glow of a shape (CSS `box-shadow` and `drop-shadow`).
#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    /// The blurred mask, made once for this key and the form of the shape, the spread and the
    /// blur ([`Shadow::mask_key`]): a shadow follows the size of its element.
    pub cache: CacheKey,
    pub shape: Shape,
    pub offset: PointF,
    /// The CSS `box-shadow` blur radius: two times the standard deviation of the blur. The
    /// length in CSS `drop-shadow()` is the standard deviation, so give two times that length.
    pub blur_px: f32,
    /// The shape grows by this length before the blur (shrinks if negative). Rects, rounded
    /// rects, ellipses and ring arcs grow exactly; polygons and paths grow by a stroke with
    /// round joins and do not shrink.
    pub spread_px: f32,
    pub color: Rgba,
    /// An inner shadow, inside the shape.
    pub inset: bool,
}

/// The blurred shadow of the alpha of a picture (CSS `filter: drop-shadow()` on an image): the
/// opaque pixels of `image` cast it, so a sprite casts a shadow of its own outline.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageShadow {
    /// The blurred mask, made once for this key and the picture, its size, rotation and blur
    /// ([`ImageShadow::mask_key`]). A new texture in the slot of the picture makes the mask
    /// again.
    pub cache: CacheKey,
    /// The picture as [`DrawItem::Image`] draws it; its opacity scales the shadow.
    pub image: Image,
    pub offset: PointF,
    /// The CSS blur radius: two times the length in `drop-shadow()`, as for [`Shadow`].
    pub blur_px: f32,
    pub color: Rgba,
}

/// The pixels drawn before it in `rect` blur, then `tint` covers them (CSS
/// `backdrop-filter: blur()` with a color layer over it). In a layer it blurs the items of
/// the layer only. A back end must draw the pixels in `rect` again when pixels near them
/// change: [`Backdrop::reach`] gives how near.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Backdrop {
    pub rect: IntRect,
    /// The standard deviation of the Gaussian blur in device px.
    pub sigma: f32,
    pub tint: Rgba,
}

impl Backdrop {
    /// How far a change moves the blurred pixels, in device px (three standard deviations,
    /// and one more pixel).
    #[must_use]
    pub fn reach(&self) -> u32 {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a blur is small and `as` saturates"
        )]
        let reach = (self.sigma.max(0.0) * 3.0).ceil() as u32;
        reach + 1
    }
}

/// A color effect on a layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Filter {
    /// The CSS `sepia()` color matrix, `amount` from 0 to 1 (the fog content).
    Sepia { amount: f32 },
}

/// A group of items that the back end draws into its own surface and then blends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    /// 0 to 255.
    pub opacity: u8,
    pub filter: Option<Filter>,
    /// With a key, the back end can keep the drawn layer and draw it again with no work
    /// (static backgrounds; section 3.4 of the plan).
    pub cache: Option<CacheKey>,
    /// The drawn layer turns, grows and moves by this transform when it blends (CSS
    /// `transform`). The part bounds must hold the items before the transform, and the result.
    pub transform: Option<LayerTransform>,
    /// The drawn layer fades out toward the top and the bottom of a band, before the transform.
    pub fade: Option<Fade>,
}

/// A vertical fade of a layer, in device px: full opacity from `top + top_band` to
/// `bottom - bottom_band`, then a straight ramp to none at `top` and at `bottom`; none
/// out of `top..bottom`. A band of 0 gives a hard edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    pub top: f32,
    pub bottom: f32,
    pub top_band: f32,
    pub bottom_band: f32,
}

impl Fade {
    /// The opacity (0 to 1) at the height `y`.
    #[must_use]
    pub fn alpha(&self, y: f32) -> f32 {
        let ramp = |distance: f32, band: f32| {
            if band > 0.0 {
                (distance / band).clamp(0.0, 1.0)
            } else if distance >= 0.0 {
                1.0
            } else {
                0.0
            }
        };
        ramp(y - self.top, self.top_band).min(ramp(self.bottom - y, self.bottom_band))
    }

    /// The heights where the opacity changes its slope, from `from` to `to` in order, the
    /// ends included.
    #[must_use]
    pub fn stops(&self, from: f32, to: f32) -> Vec<f32> {
        let mut stops = vec![
            from,
            to,
            self.top,
            self.top + self.top_band,
            self.bottom - self.bottom_band,
            self.bottom,
        ];
        stops.retain(|y| (from..=to).contains(y));
        stops.sort_by(f32::total_cmp);
        stops.dedup();
        stops
    }
}

/// A transform around `center`: a scale by `scale`, then a turn by `degrees` (clockwise
/// for positive degrees, as CSS `rotate()` on the screen), then a move by `offset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerTransform {
    pub center: PointF,
    pub degrees: f32,
    pub scale: f32,
    pub offset: PointF,
}

impl LayerTransform {
    /// No change.
    pub const NONE: Self = Self {
        center: PointF { x: 0.0, y: 0.0 },
        degrees: 0.0,
        scale: 1.0,
        offset: PointF { x: 0.0, y: 0.0 },
    };

    /// The transform with its center and move on whole pixels. A turn of a multiple of 90°
    /// then puts each pixel of the layer on a pixel of the target: else each pixel mixes
    /// two, and the turned labels of the journal tabs were soft (the user, 2026-12-22).
    #[must_use]
    pub fn on_pixels(self) -> Self {
        let round = |point: PointF| PointF::new(point.x.round(), point.y.round());
        Self {
            center: round(self.center),
            offset: round(self.offset),
            ..self
        }
    }

    /// Where the transform puts `point`.
    #[must_use]
    pub fn apply(&self, point: PointF) -> PointF {
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        let (dx, dy) = (
            (point.x - self.center.x) * self.scale,
            (point.y - self.center.y) * self.scale,
        );
        PointF::new(
            self.center.x + self.offset.x + dx * cos - dy * sin,
            self.center.y + self.offset.y + dx * sin + dy * cos,
        )
    }
}

/// One thing to draw.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawItem {
    /// The items of the focused control with the focus look of tvOS. The UI turns it into
    /// the lifted control in a part of its own ([`focus_look::resolve`]) before a back end
    /// gets the scene, so a back end never draws one.
    Lift(Lift),
    /// Fill a rectangle with one color.
    FillRect {
        rect: IntRect,
        color: Rgba,
    },
    Fill {
        shape: Shape,
        paint: Paint,
    },
    Stroke {
        shape: Shape,
        stroke: Stroke,
    },
    Image(Image),
    Text(TextLine),
    Shadow(Shadow),
    ImageShadow(ImageShadow),
    /// The items up to the next [`DrawItem::PopClip`] draw only inside the shape.
    PushClip(Shape),
    PopClip,
    /// The items up to the next [`DrawItem::PopLayer`] go into the layer.
    PushLayer(Layer),
    PopLayer,
    Backdrop(Backdrop),
}

/// The focused control of a [`DrawItem::Lift`]: its device form, the scale of its lift, the
/// device px of one CSS px, and its items.
#[derive(Clone, Debug, PartialEq)]
pub struct Lift {
    pub rect: RectF,
    pub radius: f32,
    pub scale: f32,
    pub px: f32,
    /// The control is joined to a panel at its right side, at this x: it grows only to the
    /// other sides, and draws nothing past the panel edge.
    pub joined: Option<f32>,
    pub items: Vec<DrawItem>,
}

/// The id of a [`Part`], stable from frame to frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartId(pub u32);

/// One part of the UI (a HUD part, a screen, the play area) with its own items.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub id: PartId,
    /// All the pixels that the items of the part can change, shadows included. A back end
    /// may clip the part to it.
    pub bounds: IntRect,
    pub items: Vec<DrawItem>,
}

/// What the UI draws in one frame: the parts from back to front. The scene is data, so tests
/// can compare scenes with no pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub parts: Vec<Part>,
}

/// A scene that a back end cannot draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneError {
    /// Two parts have the same id.
    DuplicatePart(PartId),
    /// A part has a pop with no push, a pop of the wrong kind, or a push with no pop.
    Unbalanced(PartId),
}

impl Scene {
    #[must_use]
    pub const fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            parts: Vec::new(),
        }
    }

    /// The full scene as one rect.
    #[must_use]
    pub const fn rect(&self) -> IntRect {
        IntRect::new(0, 0, self.width, self.height)
    }

    /// All items from back to front.
    pub fn items(&self) -> impl Iterator<Item = &DrawItem> {
        self.parts.iter().flat_map(|part| part.items.iter())
    }

    /// Checks that part ids are unique and that each part closes each clip and layer that it
    /// opens, in order.
    ///
    /// # Errors
    ///
    /// The first part that breaks a rule.
    pub fn check(&self) -> Result<(), SceneError> {
        let mut ids = HashSet::new();
        for part in &self.parts {
            if !ids.insert(part.id) {
                return Err(SceneError::DuplicatePart(part.id));
            }
            let mut open = Vec::new();
            for item in &part.items {
                let balanced = match item {
                    DrawItem::PushClip(_) => {
                        open.push(false);
                        true
                    }
                    DrawItem::PushLayer(_) => {
                        open.push(true);
                        true
                    }
                    DrawItem::PopClip => open.pop() == Some(false),
                    DrawItem::PopLayer => open.pop() == Some(true),
                    _ => true,
                };
                if !balanced {
                    return Err(SceneError::Unbalanced(part.id));
                }
            }
            if !open.is_empty() {
                return Err(SceneError::Unbalanced(part.id));
            }
        }
        Ok(())
    }

    /// The areas that changed from `previous` to this scene. A part that is new, gone, or has
    /// other items or bounds damages its old and new bounds. A part that moved in the drawing
    /// order damages its bounds too. A new scene size damages all of it.
    #[must_use]
    pub fn damage_since(&self, previous: &Self) -> Damage {
        if (self.width, self.height) != (previous.width, previous.height) {
            return Damage::full(self.width, self.height);
        }
        let mut damage = Damage::default();
        let old: HashMap<PartId, &Part> =
            previous.parts.iter().map(|part| (part.id, part)).collect();
        let new_ids: HashSet<PartId> = self.parts.iter().map(|part| part.id).collect();
        let old_order: Vec<PartId> = previous
            .parts
            .iter()
            .map(|part| part.id)
            .filter(|id| new_ids.contains(id))
            .collect();
        let mut kept = 0;
        for part in &self.parts {
            let Some(before) = old.get(&part.id) else {
                damage.add(part.bounds);
                continue;
            };
            let same_place = old_order.get(kept) == Some(&part.id);
            kept += 1;
            if !same_place || before.bounds != part.bounds || before.items != part.items {
                damage.add(before.bounds);
                damage.add(part.bounds);
            }
        }
        for part in &previous.parts {
            if !new_ids.contains(&part.id) {
                damage.add(part.bounds);
            }
        }
        damage.clip(self.rect());
        damage
    }
}

/// The changed areas of a frame, as few rects that do not touch each other. More than
/// [`Damage::MAX_RECTS`] rects become one rect that holds them all.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Damage {
    rects: Vec<IntRect>,
}

impl Damage {
    pub const MAX_RECTS: usize = 8;

    /// The full scene.
    #[must_use]
    pub fn full(width: u32, height: u32) -> Self {
        let mut damage = Self::default();
        damage.add(IntRect::new(0, 0, width, height));
        damage
    }

    /// Marks `rect` as changed. Rects that overlap or touch become one rect.
    pub fn add(&mut self, rect: IntRect) {
        if rect.is_empty() {
            return;
        }
        let mut merged = rect;
        loop {
            let before = self.rects.len();
            self.rects.retain(|other| {
                if touches(&merged, other) {
                    merged = merged.union(other);
                    false
                } else {
                    true
                }
            });
            if self.rects.len() == before {
                break;
            }
        }
        self.rects.push(merged);
        if self.rects.len() > Self::MAX_RECTS {
            let all = self
                .rects
                .iter()
                .fold(IntRect::new(0, 0, 0, 0), |all, rect| all.union(rect));
            self.rects = vec![all];
        }
    }

    /// Adds all rects of `other`.
    pub fn merge(&mut self, other: &Self) {
        for rect in &other.rects {
            self.add(*rect);
        }
    }

    /// Keeps only the parts inside `bounds`.
    pub fn clip(&mut self, bounds: IntRect) {
        let rects = std::mem::take(&mut self.rects);
        for rect in rects {
            if let Some(inside) = rect.intersection(&bounds) {
                self.add(inside);
            }
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    #[must_use]
    pub fn rects(&self) -> &[IntRect] {
        &self.rects
    }

    #[must_use]
    pub fn into_rects(self) -> Vec<IntRect> {
        self.rects
    }
}

/// True if the rects overlap or share an edge.
fn touches(a: &IntRect, b: &IntRect) -> bool {
    let (l0, t0, r0, b0) = a.edges();
    let (l1, t1, r1, b1) = b.edges();
    l0 <= r1 && l1 <= r0 && t0 <= b1 && t1 <= b0
}

#[cfg(test)]
mod tests {
    use super::{
        Damage, DrawItem, FontFamily, Image, IntRect, Layer, Part, PartId, PointF, RectF, Rgba,
        Scene, SceneError, Shape, TextMeasure, TextStyle, TextureId,
    };

    struct FixedWidth;

    impl TextMeasure for FixedWidth {
        fn width(&self, text: &str, style: &TextStyle) -> f32 {
            #[expect(
                clippy::cast_precision_loss,
                reason = "test strings are short, so the count is exact in f32"
            )]
            let letters = text.chars().count() as f32;
            letters * style.size_px * (0.5 + style.letter_spacing_em)
        }
    }

    #[test]
    fn a_fake_measure_counts_letters_not_bytes() {
        let style = TextStyle {
            family: FontFamily::Alegreya,
            weight: 400,
            size_px: 10.0,
            letter_spacing_em: 0.1,
        };
        let measure: &dyn TextMeasure = &FixedWidth;
        assert!((measure.width("Ñandú", &style) - 30.0).abs() < 1e-4);
    }

    fn part(id: u32, bounds: IntRect, color: u8) -> Part {
        Part {
            id: PartId(id),
            bounds,
            items: vec![DrawItem::FillRect {
                rect: bounds,
                color: Rgba::rgb(color, 0, 0),
            }],
        }
    }

    fn scene(parts: Vec<Part>) -> Scene {
        Scene {
            parts,
            ..Scene::new(100, 100)
        }
    }

    #[test]
    fn rect_math_uses_open_right_and_bottom_edges() {
        let a = IntRect::new(0, 0, 10, 10);
        let b = IntRect::new(10, 0, 5, 5);
        assert!(!a.intersects(&b));
        assert_eq!(a.union(&b), IntRect::new(0, 0, 15, 10));
        assert!(a.contains(PointF::new(9.9, 0.0)));
        assert!(!a.contains(PointF::new(10.0, 0.0)));
        assert_eq!(
            a.intersection(&IntRect::new(-5, 5, 10, 10)),
            Some(IntRect::new(0, 5, 5, 5))
        );
        assert_eq!(
            RectF::new(0.5, 1.5, 2.0, 2.0).round_out(),
            IntRect::new(0, 1, 3, 3)
        );
    }

    #[test]
    fn an_equal_scene_has_no_damage() {
        let a = scene(vec![part(1, IntRect::new(0, 0, 10, 10), 1)]);
        assert!(a.damage_since(&a.clone()).is_empty());
    }

    #[test]
    fn a_changed_part_damages_its_old_and_new_bounds() {
        let before = scene(vec![
            part(1, IntRect::new(0, 0, 10, 10), 1),
            part(2, IntRect::new(50, 50, 10, 10), 1),
        ]);
        let after = scene(vec![
            part(1, IntRect::new(0, 0, 10, 10), 1),
            part(2, IntRect::new(70, 50, 10, 10), 1),
        ]);
        assert_eq!(
            after.damage_since(&before).rects(),
            [IntRect::new(50, 50, 10, 10), IntRect::new(70, 50, 10, 10)]
        );
    }

    #[test]
    fn new_gone_and_reordered_parts_are_damaged() {
        let a = IntRect::new(0, 0, 10, 10);
        let b = IntRect::new(40, 0, 10, 10);
        let c = IntRect::new(80, 0, 10, 10);
        let before = scene(vec![part(1, a, 1), part(2, b, 1)]);
        let gone_and_new = scene(vec![part(1, a, 1), part(3, c, 1)]);
        assert_eq!(gone_and_new.damage_since(&before).rects(), [c, b]);
        let reordered = scene(vec![part(2, b, 1), part(1, a, 1)]);
        let damage = reordered.damage_since(&before);
        assert_eq!(damage.rects().len(), 2);
        assert!(damage.rects().contains(&a) && damage.rects().contains(&b));
    }

    #[test]
    fn a_new_game_frame_damages_only_the_view() {
        let view = IntRect::new(10, 10, 32, 32);
        let frame = |frame| Part {
            id: PartId(1),
            bounds: view,
            items: vec![DrawItem::Image(Image {
                texture: TextureId::GameView { frame },
                source: IntRect::new(0, 0, 16, 16),
                dest: view,
                rotation_deg: 0.0,
                opacity: 255,
            })],
        };
        let hud = part(2, IntRect::new(60, 0, 40, 100), 3);
        let before = scene(vec![frame(1), hud.clone()]);
        let after = scene(vec![frame(2), hud]);
        assert_eq!(after.damage_since(&before).rects(), [view]);
    }

    #[test]
    fn a_new_size_damages_all_and_damage_is_clipped() {
        let a = scene(vec![part(1, IntRect::new(90, 90, 20, 20), 1)]);
        let bigger = Scene {
            width: 200,
            ..a.clone()
        };
        assert_eq!(
            bigger.damage_since(&a).rects(),
            [IntRect::new(0, 0, 200, 100)]
        );
        assert_eq!(
            a.damage_since(&scene(Vec::new())).rects(),
            [IntRect::new(90, 90, 10, 10)]
        );
    }

    #[test]
    fn damage_merges_touching_rects_and_caps_the_count() {
        let mut damage = Damage::default();
        damage.add(IntRect::new(0, 0, 10, 10));
        damage.add(IntRect::new(10, 0, 10, 10));
        assert_eq!(damage.rects(), [IntRect::new(0, 0, 20, 10)]);
        damage.add(IntRect::new(0, 0, 0, 5));
        assert_eq!(damage.rects().len(), 1);
        let mut many = Damage::default();
        for i in 0..=Damage::MAX_RECTS {
            let x = i32::try_from(i).expect("small") * 20;
            many.add(IntRect::new(x, 0, 5, 5));
        }
        assert_eq!(many.rects(), [IntRect::new(0, 0, 165, 5)]);
    }

    #[test]
    fn check_finds_unbalanced_pushes_and_duplicate_ids() {
        let rect = IntRect::new(0, 0, 10, 10);
        let with = |items| Part {
            id: PartId(1),
            bounds: rect,
            items,
        };
        let layer = Layer {
            opacity: 128,
            filter: None,
            cache: None,
            transform: None,
            fade: None,
        };
        let clip = Shape::Rect(RectF::from(rect));
        let good = scene(vec![with(vec![
            DrawItem::PushLayer(layer),
            DrawItem::PushClip(clip.clone()),
            DrawItem::PopClip,
            DrawItem::PopLayer,
        ])]);
        assert_eq!(good.check(), Ok(()));
        let crossed = scene(vec![with(vec![
            DrawItem::PushLayer(layer),
            DrawItem::PushClip(clip),
            DrawItem::PopLayer,
            DrawItem::PopClip,
        ])]);
        assert_eq!(crossed.check(), Err(SceneError::Unbalanced(PartId(1))));
        let open = scene(vec![with(vec![DrawItem::PushLayer(layer)])]);
        assert_eq!(open.check(), Err(SceneError::Unbalanced(PartId(1))));
        let twice = scene(vec![part(1, rect, 1), part(1, rect, 2)]);
        assert_eq!(twice.check(), Err(SceneError::DuplicatePart(PartId(1))));
    }

    #[test]
    fn integer_scale_needs_the_same_whole_scale_on_both_axes() {
        let image = |width, height| Image {
            texture: TextureId::Tiles,
            source: IntRect::new(0, 0, 32, 32),
            dest: IntRect::new(0, 0, width, height),
            rotation_deg: 0.0,
            opacity: 255,
        };
        assert_eq!(image(96, 96).integer_scale(), Some(3));
        assert_eq!(image(96, 64).integer_scale(), None);
        assert_eq!(image(48, 48).integer_scale(), None);
    }
}
