//! The input symbols as scene items, so both back ends draw them: key caps (styles B and
//! D), gamepad glyphs for each pad family (style A, "Dark keys"), mouse symbols, the tap
//! hand, the walk pad and the no-entry mark.
//!
//! `da_ui_model::input::symbols` gives what to draw (glyph, color, name); this module has
//! the drawings. The numbers come from the deleted JS UI (`git show 43f7f98:` on
//! `web/ui/input/symbols.js`, `web/ui/input/input.css`, `web/ui/fog/renderer.js`) and from
//! the mockups in `docs/ui-rework/mockups` (`keys.js`, `gamepads.js`, `input-prompts.js`).
//! Sizes are in CSS px; `scale` is the number of device px for each CSS px.

mod gamepad;
mod keys;
mod pointer;
mod svg;

use da_ui_model::input::symbols::{KeyCap, MouseSymbol, PadGlyph};
use da_ui_model::{
    DrawItem, FontFamily, LineCap, LineJoin, Paint, PathCmd, PointF, RectF, Rgba, Shape, Stroke,
    TextLine, TextMeasure, TextSpan, TextStyle,
};

use crate::text::{CapMetrics, Text};
use svg::Affine;

/// The text services that the icons need: widths for the key sizes, and the cap metrics of
/// Josefin Sans (the font of all key text) to center the text on the capitals, as the CSS
/// `text-box: trim-both cap alphabetic` does.
#[derive(Clone, Copy)]
pub struct IconText<'a> {
    pub measure: &'a dyn TextMeasure,
    pub josefin_sans: CapMetrics,
}

impl<'a> IconText<'a> {
    /// The services of the fonts in the binary. The key text has weights 600 and 700; the
    /// metrics are those of 600 (Josefin Sans is one variable font).
    #[must_use]
    pub fn new(text: &'a Text) -> Self {
        Self {
            measure: text,
            josefin_sans: text.cap_metrics(FontFamily::JosefinSans, 600),
        }
    }
}

/// Which quarters of the walk pad are held (lit).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag for each quarter of the pad"
)]
pub struct WalkQuarters {
    pub up: bool,
    pub right: bool,
    pub down: bool,
    pub left: bool,
}

/// The surface under the tap hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TapSurface {
    /// Gold surface and light lines, on dark panels.
    Dark,
    /// One ink color, on paper.
    Paper,
}

/// One input symbol.
#[derive(Clone, Debug, PartialEq)]
pub enum Icon {
    /// A key cap (styles B and D are the same cap; style D gets [`KeyCap::Icon`]s).
    KeyCap(KeyCap),
    /// A gamepad glyph. `size` is the side of the round face buttons, the D-pad and the
    /// sticks (26 in the JS UI); the other keys have fixed sizes.
    Pad {
        glyph: PadGlyph,
        size: f32,
    },
    Mouse(MouseSymbol),
    /// The tap hand, `height` CSS px high.
    Tap {
        height: f32,
        surface: TapSurface,
    },
    /// The walk pad of `size` CSS px, with the held quarters lit and its center circle (the
    /// stick) moved by `knob` CSS px.
    WalkPad {
        size: f32,
        held: WalkQuarters,
        knob: [f32; 2],
    },
    /// The no-entry mark of the walls, `side` CSS px.
    NoEntry {
        side: f32,
    },
}

/// The items of one icon, and the rect of all the pixels that they can change.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub items: Vec<DrawItem>,
    pub ink: RectF,
}

impl Icon {
    /// The layout size in device px (width, height).
    #[must_use]
    pub fn size(&self, scale: f32, text: &IconText<'_>) -> (f32, f32) {
        let (width, height) = self.css_size(scale, text);
        (width * scale, height * scale)
    }

    /// The items of the icon, centered in `rect` (device px). The top left corner of the icon
    /// is on a whole device px, so the 1 px borders stay sharp.
    #[must_use]
    pub fn draw(&self, rect: RectF, scale: f32, text: &IconText<'_>) -> Drawn {
        let (width, height) = self.size(scale, text);
        let left = (rect.x + (rect.width - width) / 2.0).round();
        let top = (rect.y + (rect.height - height) / 2.0).round();
        let mut pen = Pen::new(left, top, scale, *text);
        match self {
            Self::KeyCap(cap) => keys::key_cap(&mut pen, cap),
            Self::Pad { glyph, size } => gamepad::glyph(&mut pen, *glyph, *size),
            Self::Mouse(button) => pointer::mouse(&mut pen, *button),
            Self::Tap { height, surface } => pointer::tap(&mut pen, *height, *surface),
            Self::WalkPad { size, held, knob } => {
                pointer::walk_pad(&mut pen, *size, *held, *knob);
            }
            Self::NoEntry { side } => pointer::no_entry(&mut pen, *side),
        }
        let below = match self {
            Self::WalkPad { .. } => pointer::WALK_PAD_SHADOW_DROP * scale,
            _ => 0.0,
        };
        Drawn {
            items: pen.items,
            ink: RectF::new(left, top, width, height + below),
        }
    }

    fn css_size(&self, scale: f32, text: &IconText<'_>) -> (f32, f32) {
        match self {
            Self::KeyCap(cap) => keys::key_cap_size(cap, scale, text),
            Self::Pad { glyph, size } => gamepad::glyph_size(*glyph, *size, scale, text),
            Self::Mouse(_) => pointer::MOUSE_SIZE,
            Self::Tap { height, .. } => (pointer::tap_width(*height), *height),
            Self::WalkPad { size, .. } => (*size, *size),
            Self::NoEntry { side } => (*side, *side),
        }
    }
}

const fn rgb(hex: u32) -> Rgba {
    let [_, r, g, b] = hex.to_be_bytes();
    Rgba { r, g, b, a: 255 }
}

/// The text color of the UI (`--text`).
const LIGHT: Rgba = rgb(0x00F2_E8D5);
const GOLD: Rgba = rgb(0x00D9_A441);
/// The face of keys and of the mouse.
const KEY_FACE: Rgba = rgb(0x003A_3126);
/// The border of keys and the lines of the mouse and the pads.
const KEY_LINE: Rgba = rgb(0x006B_5A44);

/// The round ends of the line icons (`stroke-linecap` and `stroke-linejoin`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ends {
    /// The SVG and canvas defaults: butt caps, miter joins.
    Plain,
    RoundCaps,
    RoundJoins,
    Round,
}

/// Draws in the coordinates of one drawing (CSS px or an SVG `viewBox`) into device px.
struct Pen<'a> {
    items: Vec<DrawItem>,
    /// From CSS px of the icon box to device px.
    base: Affine,
    /// From the current drawing units to device px.
    transform: Affine,
    scale: f32,
    text: IconText<'a>,
}

impl<'a> Pen<'a> {
    fn new(left: f32, top: f32, scale: f32, text: IconText<'a>) -> Self {
        let base = Affine::translate(f64::from(left), f64::from(top))
            .then(Affine::scale(f64::from(scale), f64::from(scale)));
        Self {
            items: Vec::new(),
            base,
            transform: base,
            scale,
            text,
        }
    }

    /// Draws in the units of `inner` (an SVG group transform in CSS px) from now on.
    fn units(&mut self, inner: Affine) {
        self.transform = self.base.then(inner);
    }

    /// Goes into an SVG group with the transform `inner`.
    fn group(&mut self, inner: Affine) {
        self.transform = self.transform.then(inner);
    }

    /// Draws in CSS px of the icon box from now on.
    fn css_units(&mut self) {
        self.transform = self.base;
    }

    /// An SVG `viewBox` of `view_width` × `view_height` in a box at (`x`, `y`) CSS px of
    /// `width` × `height`, centered as `preserveAspectRatio="xMidYMid meet"` does.
    fn view_box(&mut self, x: f32, y: f32, size: (f32, f32), view: (f32, f32)) {
        let unit = (size.0 / view.0).min(size.1 / view.1);
        let left = x + (size.0 - view.0 * unit) / 2.0;
        let top = y + (size.1 - view.1 * unit) / 2.0;
        self.units(
            Affine::translate(f64::from(left), f64::from(top))
                .then(Affine::scale(f64::from(unit), f64::from(unit))),
        );
    }

    fn path(&self, d: &str) -> Shape {
        Shape::Path(svg::parse(d, &self.transform))
    }

    fn cmds(&self, cmds: &[PathCmd]) -> Shape {
        let point = |p: PointF| self.transform.point(f64::from(p.x), f64::from(p.y));
        Shape::Path(
            cmds.iter()
                .map(|cmd| match *cmd {
                    PathCmd::MoveTo(to) => PathCmd::MoveTo(point(to)),
                    PathCmd::LineTo(to) => PathCmd::LineTo(point(to)),
                    PathCmd::QuadTo { control, to } => PathCmd::QuadTo {
                        control: point(control),
                        to: point(to),
                    },
                    PathCmd::CubicTo {
                        control1,
                        control2,
                        to,
                    } => PathCmd::CubicTo {
                        control1: point(control1),
                        control2: point(control2),
                        to: point(to),
                    },
                    PathCmd::Close => PathCmd::Close,
                })
                .collect(),
        )
    }

    /// The circle of radius `r` round (`cx`, `cy`) in the current units.
    fn circle(&self, cx: f32, cy: f32, r: f32) -> Shape {
        if self.transform.keeps_axes() {
            let from = self.transform.point(f64::from(cx - r), f64::from(cy - r));
            let to = self.transform.point(f64::from(cx + r), f64::from(cy + r));
            return Shape::Ellipse(RectF::new(from.x, from.y, to.x - from.x, to.y - from.y));
        }
        self.path(&format!(
            "M{} {cy}A{r} {r} 0 1 1 {} {cy}A{r} {r} 0 1 1 {} {cy}Z",
            cx + r,
            cx - r,
            cx + r
        ))
    }

    fn fill(&mut self, shape: Shape, color: Rgba) {
        self.fill_paint(shape, Paint::Solid(color));
    }

    fn fill_paint(&mut self, shape: Shape, paint: Paint) {
        self.items.push(DrawItem::Fill { shape, paint });
    }

    /// A stroke `width` units wide (the current units).
    #[expect(clippy::cast_possible_truncation, reason = "stroke widths are small")]
    fn stroke(&mut self, shape: Shape, color: Rgba, width: f32, ends: Ends) {
        let mut stroke = Stroke::new(
            (f64::from(width) * self.transform.length_scale()) as f32,
            Paint::Solid(color),
        );
        if matches!(ends, Ends::RoundCaps | Ends::Round) {
            stroke.cap = LineCap::Round;
        }
        if matches!(ends, Ends::RoundJoins | Ends::Round) {
            stroke.join = LineJoin::Round;
        }
        self.items.push(DrawItem::Stroke { shape, stroke });
    }

    /// The style of Josefin Sans at `size` CSS px.
    fn style(&self, weight: u16, size: f32, spacing_em: f32) -> TextStyle {
        TextStyle {
            family: FontFamily::JosefinSans,
            weight,
            size_px: size * self.scale,
            letter_spacing_em: spacing_em,
        }
    }

    /// One line of `text` centered on (`cx`, `cy`) CSS px of the icon box: the middle of the
    /// capitals is at `cy`. `trim_em` comes off the right end (the CSS `margin-right` that
    /// takes back the space after the last letter).
    fn label(
        &mut self,
        text: &str,
        style: TextStyle,
        color: Rgba,
        center: (f32, f32),
        trim_em: f32,
    ) {
        let size = style.size_px / self.scale;
        let width = label_width(&self.text, text, &style, self.scale) - trim_em * size;
        let metrics = self.text.josefin_sans;
        let baseline = center.1 + metrics.cap_height_em * size / 2.0;
        let top = baseline - metrics.baseline_em * size;
        let origin = self
            .base
            .point(f64::from(center.0 - width / 2.0), f64::from(top));
        self.items.push(DrawItem::Text(TextLine {
            origin,
            spans: vec![TextSpan {
                text: text.to_owned(),
                style,
                color,
                band: None,
            }],
            max_width: None,
        }));
    }
}

/// The width of `text` in CSS px (with the space after each letter).
fn label_width(text: &IconText<'_>, label: &str, style: &TextStyle, scale: f32) -> f32 {
    text.measure.width(label, style) / scale
}

/// The style of Josefin Sans at `size` CSS px, for sizes before a pen exists.
fn josefin(weight: u16, size: f32, spacing_em: f32, scale: f32) -> TextStyle {
    TextStyle {
        family: FontFamily::JosefinSans,
        weight,
        size_px: size * scale,
        letter_spacing_em: spacing_em,
    }
}

/// The corners of a box: (horizontal, vertical) radius at top left, top right, bottom right
/// and bottom left.
type Corners = [(f32, f32); 4];

/// A rect with elliptic corners, as path commands in the current units.
fn rounded_box(x: f32, y: f32, width: f32, height: f32, corners: Corners) -> Vec<PathCmd> {
    // The handle length of a quarter ellipse made of one cubic curve.
    const K: f32 = 0.552_284_8;
    let [tl, tr, br, bl] = corners;
    let (right, bottom) = (x + width, y + height);
    let p = PointF::new;
    let quarter = |from: PointF, corner: PointF, to: PointF| PathCmd::CubicTo {
        control1: p(
            from.x + (corner.x - from.x) * K,
            from.y + (corner.y - from.y) * K,
        ),
        control2: p(to.x + (corner.x - to.x) * K, to.y + (corner.y - to.y) * K),
        to,
    };
    vec![
        PathCmd::MoveTo(p(x + tl.0, y)),
        PathCmd::LineTo(p(right - tr.0, y)),
        quarter(p(right - tr.0, y), p(right, y), p(right, y + tr.1)),
        PathCmd::LineTo(p(right, bottom - br.1)),
        quarter(
            p(right, bottom - br.1),
            p(right, bottom),
            p(right - br.0, bottom),
        ),
        PathCmd::LineTo(p(x + bl.0, bottom)),
        quarter(p(x + bl.0, bottom), p(x, bottom), p(x, bottom - bl.1)),
        PathCmd::LineTo(p(x, y + tl.1)),
        quarter(p(x, y + tl.1), p(x, y), p(x + tl.0, y)),
        PathCmd::Close,
    ]
}

/// A CSS box with a border: the border box filled with the border color, then the padding
/// box filled with `face`. `bottom` is the bottom border width; the other borders are 1 px.
/// The inner radii are the outer radii less the border widths, as in CSS.
struct KeyBox {
    width: f32,
    height: f32,
    /// The outer radius at top left, top right, bottom right and bottom left.
    radii: [f32; 4],
    bottom: f32,
    face: Rgba,
    line: Rgba,
}

impl KeyBox {
    fn draw(&self, pen: &mut Pen<'_>) {
        let r = self.radii;
        let outer: Corners = [(r[0], r[0]), (r[1], r[1]), (r[2], r[2]), (r[3], r[3])];
        let inner_corner = |radius: f32, vertical_border: f32| {
            ((radius - 1.0).max(0.0), (radius - vertical_border).max(0.0))
        };
        let inner: Corners = [
            inner_corner(r[0], 1.0),
            inner_corner(r[1], 1.0),
            inner_corner(r[2], self.bottom),
            inner_corner(r[3], self.bottom),
        ];
        let shape = pen.cmds(&rounded_box(0.0, 0.0, self.width, self.height, outer));
        pen.fill(shape, self.line);
        let shape = pen.cmds(&rounded_box(
            1.0,
            1.0,
            self.width - 2.0,
            self.height - 1.0 - self.bottom,
            inner,
        ));
        pen.fill(shape, self.face);
    }

    /// The middle of the content box (between the borders).
    fn content_center(&self) -> (f32, f32) {
        (
            self.width / 2.0,
            1.0 + (self.height - 1.0 - self.bottom) / 2.0,
        )
    }
}
