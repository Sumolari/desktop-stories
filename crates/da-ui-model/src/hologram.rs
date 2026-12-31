//! The holograms of *Yoda Stories*: the windows of light of the speech and of the dialogs, the
//! holocron below a dialog, and the colors of what a dialog shows. Designs: "Hologram text 3"
//! and "Jedi holocron" (the user, 2026-12-28 and 2026-12-29).
//!
//! A dialog draws its content in the colors of [`crate::theme`], as in all skins, and
//! [`paint_dialog`] gives it the colors, the small corners and the lines of the hologram.

use crate::hud::draw::{inset, outset, round_rect, shadow};
use crate::layout::Layout;
use crate::skin::Skin;
use crate::theme::{danger, gold, ink, panel, rgba, text};
use crate::{
    CacheKey, DrawItem, GradientStop, Image, IntRect, LinePattern, Paint, PathCmd, PointF, Radii,
    RectF, Rgba, Shadow, Shape, Stroke, TextureId,
};

/// The corners of the boxes in a hologram, in CSS px.
pub const RADIUS: f32 = 3.0;

/// The dark color on the pale controls.
pub const DARK: Rgba = Rgba::rgb(0x06, 0x26, 0x4A);

/// The cut corners of the plate of the open tab, and its space in the place of the tab, in CSS px.
const PLATE_CUT: f32 = 10.0;
const PLATE_SIDE: f32 = 2.0;
const PLATE_TOP: f32 = 4.0;
/// The middle of the focus line round a plate, in CSS px from the plate.
const PLATE_RING: f32 = 4.0;
/// The growth of a cut at an angle of 45 degrees, for each px that its box grows on each side.
const CUT_GROWTH: f32 = 2.0 - std::f32::consts::SQRT_2;

/// The width and height of the picture of [`TextureId::Holocron`].
const CUBE: (i32, i32) = (20, 19);
/// The side of one pixel of that picture, in CSS px.
const CUBE_PIXEL: f32 = 2.0;
/// The top of the holocron and the narrow end of its light, below the window, in CSS px.
const CUBE_TOP: f32 = 22.0;
const BEAM_HEIGHT: f32 = 32.0;
/// The space that the holocron keeps from the bottom of the screen, in CSS px.
const CUBE_MARGIN: f32 = 8.0;
/// The width of the light at the window: a part of the window, up to a width in CSS px.
const BEAM_PART: f32 = 0.8;
const BEAM_MOST: f32 = 420.0;
/// The width of the light at the holocron, in parts of its width at the window.
const BEAM_END: f32 = 0.08;

/// The colors and the lengths (CSS px) of one window of light.
pub struct Light {
    /// The fill at the top and at the bottom.
    pub fill: [Rgba; 2],
    /// The bright bands at the two sides, and their width in parts of the width.
    pub sides: Option<(Rgba, f32)>,
    pub lines: Rgba,
    pub glow: Rgba,
    pub glow_blur: f32,
    pub inner_glow: Rgba,
    pub inner_blur: f32,
    /// The lines at the top and at the bottom.
    pub edge: Rgba,
    pub radius: f32,
    /// The keys of the masks of the glow and of the inner glow.
    pub keys: [u64; 2],
}

/// The window of a dialog: blue, or `red` for a warning.
fn dialog_light(red: bool) -> Light {
    let (fill, glow, edge) = if red {
        (
            [rgba(120, 14, 20, 0.9), rgba(84, 8, 16, 0.94)],
            Rgba::rgb(255, 80, 70),
            rgba(255, 170, 160, 0.95),
        )
    } else {
        (
            [rgba(10, 56, 120, 0.9), rgba(12, 62, 130, 0.94)],
            Rgba::rgb(80, 180, 255),
            rgba(170, 226, 255, 0.95),
        )
    };
    Light {
        fill,
        sides: None,
        lines: rgba(180, 230, 255, 0.07),
        glow: with_alpha(glow, 0.7),
        glow_blur: 18.0,
        inner_glow: with_alpha(glow, 0.32),
        inner_blur: 24.0,
        edge,
        radius: 0.0,
        keys: [0x5EE7_4010, 0x5EE7_4011],
    }
}

/// A window of light on `rect`, with `px` device px for each CSS px.
pub fn window(items: &mut Vec<DrawItem>, rect: RectF, light: &Light, px: f32) {
    let shape = if light.radius > 0.0 {
        round_rect(rect, light.radius * px)
    } else {
        Shape::Rect(rect)
    };
    outer_glow(items, rect, &shape, light, px);
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: Paint::Linear {
            start: PointF::new(rect.x, rect.y),
            end: PointF::new(rect.x, rect.y + rect.height),
            stops: stops(&[(0.0, light.fill[0]), (1.0, light.fill[1])]),
        },
    });
    if let Some((color, width)) = light.sides {
        let clear = Rgba { a: 0, ..color };
        items.push(DrawItem::Fill {
            shape: shape.clone(),
            paint: Paint::Linear {
                start: PointF::new(rect.x, rect.y),
                end: PointF::new(rect.x + rect.width, rect.y),
                stops: stops(&[
                    (0.0, color),
                    (width, clear),
                    (1.0 - width, clear),
                    (1.0, color),
                ]),
            },
        });
    }
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: lines(light.lines, None, px),
    });
    items.push(DrawItem::Shadow(Shadow {
        cache: CacheKey(light.keys[1]),
        shape,
        offset: PointF::new(0.0, 0.0),
        blur_px: light.inner_blur * px,
        spread_px: 0.0,
        color: light.inner_glow,
        inset: true,
    }));
    for y in [rect.y, rect.y + rect.height - px] {
        items.push(DrawItem::Fill {
            shape: Shape::Rect(RectF::new(rect.x, y, rect.width, px)),
            paint: Paint::Solid(light.edge),
        });
    }
}

/// The glow round the window. The window is not opaque, so the glow is clipped to the outside.
fn outer_glow(items: &mut Vec<DrawItem>, rect: RectF, shape: &Shape, light: &Light, px: f32) {
    let outer = RectF::from(outset(rect, 2.0 * light.glow_blur * px));
    items.push(DrawItem::PushClip(around(outer, rect)));
    items.push(shadow(
        light.keys[0],
        shape.clone(),
        0.0,
        light.glow_blur * px,
        light.glow,
    ));
    items.push(DrawItem::PopClip);
}

/// The room between two rects: the inner one turns the other way, so it is a hole.
pub(crate) fn around(outer: RectF, inner: RectF) -> Shape {
    let corners = |rect: RectF| {
        let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
        [
            PointF::new(rect.x, rect.y),
            PointF::new(right, rect.y),
            PointF::new(right, bottom),
            PointF::new(rect.x, bottom),
        ]
    };
    let mut hole = corners(inner);
    hole.reverse();
    let path = [corners(outer), hole]
        .into_iter()
        .flat_map(|[first, rest @ ..]| {
            std::iter::once(PathCmd::MoveTo(first))
                .chain(rest.map(PathCmd::LineTo))
                .chain(std::iter::once(PathCmd::Close))
        })
        .collect();
    Shape::Path(path)
}

/// The lines of a hologram: 1 CSS px of `color` in each 3.
pub(crate) fn lines(color: Rgba, background: Option<Rgba>, px: f32) -> Paint {
    Paint::Lines(LinePattern {
        angle_deg: 0.0,
        period_px: 3.0 * px,
        line_px: px,
        color,
        background,
    })
}

pub(crate) fn stops(stops: &[(f32, Rgba)]) -> Vec<GradientStop> {
    stops
        .iter()
        .map(|&(offset, color)| GradientStop { offset, color })
        .collect()
}

/// The window of a dialog on `panel`, and the holocron that shows it when there is room below
/// the window. `bottom` is the lowest place for the holocron; all in device px.
pub(crate) fn dialog_window(panel: RectF, bottom: f32, red: bool, px: f32) -> Vec<DrawItem> {
    let mut items = holocron(panel, bottom, red, px);
    window(&mut items, panel, &dialog_light(red), px);
    items
}

/// The color of the chevron of a popover: the light of the top line.
pub(crate) fn chevron_color() -> Rgba {
    dialog_light(false).edge
}

/// The picture of the holocron with its top middle at `top`. Each pixel of the picture is
/// `pixel` device px, as a whole number.
#[expect(clippy::cast_possible_truncation, reason = "a few device px")]
pub(crate) fn cube(top: PointF, pixel: f32) -> Image {
    let pixel = (pixel.round() as i32).max(1);
    Image {
        texture: TextureId::Holocron,
        source: IntRect::new(0, 0, CUBE.0.unsigned_abs(), CUBE.1.unsigned_abs()),
        dest: IntRect::new(
            top.x.round() as i32 - CUBE.0 * pixel / 2,
            top.y.round() as i32,
            (CUBE.0 * pixel).unsigned_abs(),
            (CUBE.1 * pixel).unsigned_abs(),
        ),
        rotation_deg: 0.0,
        opacity: u8::MAX,
    }
}

/// The light of the holocron, from its narrow end `tip` (two points) to its wide end `base`.
pub(crate) fn beam(tip: [PointF; 2], base: [PointF; 2], red: bool) -> DrawItem {
    let (near, far) = if red {
        (Rgba::rgb(255, 225, 220), Rgba::rgb(255, 106, 92))
    } else {
        (Rgba::rgb(214, 241, 255), Rgba::rgb(79, 180, 255))
    };
    let middle =
        |[a, b]: [PointF; 2]| PointF::new(f32::midpoint(a.x, b.x), f32::midpoint(a.y, b.y));
    let (start, end) = (middle(tip), middle(base));
    // The light goes straight to a side that is upright or level.
    let end = if (base[0].y - base[1].y).abs() < 0.5 {
        PointF::new(start.x, end.y)
    } else {
        PointF::new(end.x, start.y)
    };
    DrawItem::Fill {
        shape: Shape::Polygon(vec![tip[0], base[0], base[1], tip[1]]),
        paint: Paint::Linear {
            start,
            end,
            stops: stops(&[(0.0, with_alpha(near, 0.9)), (1.0, with_alpha(far, 0.22))]),
        },
    }
}

/// The holocron in the middle below `panel` and its light, or nothing when it does not fit.
fn holocron(panel: RectF, bottom: f32, red: bool, px: f32) -> Vec<DrawItem> {
    let base = panel.y + panel.height;
    let middle = panel.x + panel.width / 2.0;
    let cube = cube(PointF::new(middle, base + CUBE_TOP * px), CUBE_PIXEL * px);
    let end = RectF::from(cube.dest);
    if end.y + end.height + CUBE_MARGIN * px > bottom {
        return Vec::new();
    }
    let half = (panel.width * BEAM_PART).min(BEAM_MOST * px) / 2.0;
    let narrow = half * BEAM_END;
    let tip = base + BEAM_HEIGHT * px;
    let across = |half: f32, y: f32| [PointF::new(middle - half, y), PointF::new(middle + half, y)];
    vec![
        DrawItem::Image(cube),
        beam(across(narrow, tip), across(half, base), red),
    ]
}

/// What a color of a dialog is for: the same color of the theme can be a box and a line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Fill,
    Line,
    Ink,
}

/// The color in a hologram for a color of [`crate::theme`], with no alpha of the theme.
fn exact(color: Rgba, used: Use) -> Option<Rgba> {
    let same = |other: Rgba| (color.r, color.g, color.b) == (other.r, other.g, other.b);
    let any = |others: &[Rgba]| others.iter().any(|&other| same(other));
    let pale = Rgba::rgb(0xBF, 0xEB, 0xFF);
    let muted = Rgba::rgb(0xBF, 0xE0, 0xF7);
    let body = Rgba::rgb(0xEA, 0xF7, 0xFF);
    let white = Rgba::rgb(0xFF, 0xFF, 0xFF);
    if any(&[text::LIGHT, text::PAD]) {
        return Some(white);
    }
    if same(text::MUTED) {
        return Some(muted);
    }
    if same(crate::screens::sheet::BODY) {
        return Some(body);
    }
    if same(gold::GOLD) || same(gold::LIGHT) {
        return Some(pale);
    }
    if same(danger::FILL) {
        return Some(Rgba::rgb(0xC9, 0x3A, 0x30));
    }
    match used {
        Use::Fill if any(&[panel::P0, panel::P1]) => Some(rgba(6, 32, 76, 0.72)),
        Use::Fill if any(&[panel::P2, panel::P3]) => Some(rgba(8, 40, 92, 0.85)),
        Use::Fill if same(panel::LINE) => Some(rgba(74, 160, 226, 0.5)),
        Use::Line if same(panel::LINE) => Some(rgba(170, 226, 255, 0.35)),
        Use::Ink if same(ink::INK) => Some(body),
        Use::Ink if same(ink::NO_ENTRY) => Some(Rgba::rgb(0xFF, 0xD0, 0xC8)),
        _ if any(&[panel::P0, panel::P1]) => Some(DARK),
        _ if any(&[panel::LINE_STRONG, panel::LINE_DASHED]) => Some(rgba(170, 226, 255, 0.6)),
        _ if same(ink::RUST) => Some(pale),
        _ => None,
    }
}

fn color(from: Rgba, used: Use) -> Rgba {
    match exact(from, used) {
        // A button with only a border has a clear fill of the panel color.
        Some(to) if from.a == 0 => to,
        Some(to) => with_alpha(to, f32::from(to.a) * f32::from(from.a) / (255.0 * 255.0)),
        None => Skin::DeepSpace.color(from),
    }
}

fn with_alpha(color: Rgba, alpha: f32) -> Rgba {
    rgba(color.r, color.g, color.b, alpha)
}

/// Gives the colors of a hologram to the items of a dialog, with `px` device px for each CSS px. The items
/// before the clip of the window (the blur, the button of a popover, the window) are not
/// content: they get the colors of [`Skin::DeepSpace`].
pub fn paint_dialog(items: &mut [DrawItem], px: f32) {
    let window = items
        .iter()
        .position(|item| matches!(item, DrawItem::PushClip(Shape::Rect(_))))
        .unwrap_or(0);
    let (frame, content) = items.split_at_mut(window);
    Skin::DeepSpace.paint_items(frame);
    paint_content(content, px);
}

/// The colors and the corners of the content of a dialog.
pub fn paint_content(items: &mut [DrawItem], px: f32) {
    for item in items {
        match item {
            DrawItem::Lift(lift) => {
                paint_content(&mut lift.items, px);
                // A picture alone (an app icon) keeps its own corners.
                if !matches!(lift.items.first(), Some(DrawItem::Image(_))) {
                    lift.radius = lift.radius.min(RADIUS * px);
                }
                // The lines of a joined control are those of the window that it is joined to.
                let px = lift.joined.map_or(px, |_| lift.px);
                light_up(&mut lift.items, lift.joined, px);
            }
            DrawItem::Fill { shape, paint } => {
                let used = if is_thin(shape, px) {
                    Use::Line
                } else {
                    Use::Fill
                };
                repaint(paint, used);
                small_corners(shape, px);
            }
            DrawItem::Stroke { shape, stroke } => {
                repaint(&mut stroke.paint, Use::Line);
                small_corners(shape, px);
            }
            DrawItem::FillRect { color: fill, .. } => *fill = color(*fill, Use::Line),
            DrawItem::Text(line) => {
                for span in &mut line.spans {
                    span.color = color(span.color, Use::Ink);
                }
            }
            DrawItem::PushClip(shape) => small_corners(shape, px),
            other => Skin::DeepSpace.paint_items(std::slice::from_mut(other)),
        }
    }
}

fn repaint(paint: &mut Paint, used: Use) {
    match paint {
        Paint::Solid(solid) => *solid = color(*solid, used),
        // The fade at the edge of a list, to the color of the window.
        Paint::Linear { stops, .. }
            if stops.iter().all(|stop| {
                Rgba {
                    a: 255,
                    ..stop.color
                } == panel::P2
            }) =>
        {
            for stop in stops {
                stop.color = with_alpha(Rgba::rgb(11, 59, 125), f32::from(stop.color.a) / 255.0);
            }
        }
        other => {
            let mut item = [DrawItem::Fill {
                shape: Shape::Rect(RectF::default()),
                paint: other.clone(),
            }];
            Skin::DeepSpace.paint_items(&mut item);
            if let [DrawItem::Fill { paint, .. }] = item {
                *other = paint;
            }
        }
    }
}

/// A rule: a box of at most 2 CSS px in one direction.
fn is_thin(shape: &Shape, px: f32) -> bool {
    matches!(shape, Shape::Rect(rect) if rect.width.min(rect.height) <= 2.0 * px)
}

/// Boxes have the small corners of a hologram. Pills and circles keep their form.
fn small_corners(shape: &mut Shape, px: f32) {
    if let Shape::RoundRect { rect, radii } = shape {
        let pill = rect.width.min(rect.height) / 2.0 - 0.5;
        if radii.top_left < pill {
            *radii = Radii::all(radii.top_left.min(RADIUS * px));
        }
    }
}

/// The color and the lines of a joined control ([`crate::Lift::joined`]) at its joined side.
pub(crate) const JOINED_LIGHT: (Rgba, Rgba) = (
    Rgba::rgb(0x4D, 0x92, 0xC9),
    Rgba {
        r: 235,
        g: 248,
        b: 255,
        a: 38,
    },
);

/// The focused control on the Apple TV: brighter, with a glow, and with the lines of the
/// hologram on it.
fn light_up(items: &mut Vec<DrawItem>, joined: Option<f32>, px: f32) {
    let Some(at) = items
        .iter()
        .position(|item| matches!(item, DrawItem::Fill { .. }))
    else {
        return;
    };
    let DrawItem::Fill { shape, paint } = &mut items[at] else {
        return;
    };
    let shape = shape.clone();
    let joined = joined.and(match shape {
        Shape::Rect(rect) => Some(rect),
        _ => None,
    });
    let warning = Rgba::rgb(0xFF, 0xD0, 0xC8);
    if let Some(rect) = joined {
        // The light goes on into the window at the right of the tab.
        *paint = Paint::Linear {
            start: PointF::new(rect.x, rect.y),
            end: PointF::new(rect.x + rect.width, rect.y),
            stops: stops(&[(0.15, Rgba::rgb(0x12, 0x4B, 0x88)), (1.0, JOINED_LIGHT.0)]),
        };
    }
    // A button in the accent color and the plate of an open tab keep it.
    else if !matches!(paint, Paint::Solid(fill) if fill.a == u8::MAX)
        && !matches!(shape, Shape::Polygon(_))
    {
        *paint = Paint::Solid(Rgba::rgb(0x14, 0x50, 0x8F));
    }
    if let Some(DrawItem::Stroke { stroke, .. }) = items.get_mut(at + 1) {
        stroke.paint = Paint::Solid(Rgba::rgb(0xF2, 0xFB, 0xFF));
    }
    for item in items.iter_mut() {
        if let DrawItem::Text(line) = item {
            for span in line
                .spans
                .iter_mut()
                .filter(|span| span.color == danger::TEXT)
            {
                span.color = warning;
            }
        }
    }
    // The lines would make a pale plate darker.
    if !matches!(shape, Shape::Polygon(_)) {
        let between = joined.is_none().then_some(rgba(6, 40, 90, 0.13));
        items.insert(
            at + 1,
            DrawItem::Fill {
                shape: shape.clone(),
                paint: lines(JOINED_LIGHT.1, between, px),
            },
        );
    }
    items.insert(
        at,
        shadow(0x1A_F0_C6, shape, 0.0, 22.0 * px, rgba(130, 210, 255, 0.85)),
    );
}

/// The place of the plate of a tab in `place`, the place of the tab.
pub(crate) fn plate_rect(place: RectF, px: f32) -> RectF {
    RectF::new(
        place.x + PLATE_SIDE * px,
        place.y + PLATE_TOP * px,
        (place.width - 2.0 * PLATE_SIDE * px).max(0.0),
        (place.height - 2.0 * PLATE_TOP * px).max(0.0),
    )
}

/// The box of a plate with its two cut corners, `by` CSS px out of the plate.
fn plate_shape(plate: RectF, by: f32, px: f32) -> Shape {
    let rect = inset(plate, -by * px);
    let cut = ((PLATE_CUT + by * CUT_GROWTH) * px).min(rect.width.min(rect.height) / 2.0);
    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
    Shape::Polygon(vec![
        PointF::new(rect.x + cut, rect.y),
        PointF::new(right, rect.y),
        PointF::new(right, bottom - cut),
        PointF::new(right - cut, bottom),
        PointF::new(rect.x, bottom),
        PointF::new(rect.x, rect.y + cut),
    ])
}

/// The pale plate of the open tab of a dialog. Its words are [`DARK`].
pub(crate) fn plate(plate: RectF, px: f32) -> [DrawItem; 2] {
    let shape = plate_shape(plate, 0.0, px);
    let glow = rgba(130, 210, 255, 0.75);
    [
        shadow(0x5EE7_4012, shape.clone(), 0.0, 14.0 * px, glow),
        DrawItem::Fill {
            shape,
            paint: Paint::Linear {
                start: PointF::new(plate.x, plate.y),
                end: PointF::new(plate.x, plate.y + plate.height),
                stops: stops(&[
                    (0.0, Rgba::rgb(0xDD, 0xF4, 0xFF)),
                    (1.0, Rgba::rgb(0xA9, 0xDD, 0xFB)),
                ]),
            },
        },
    ]
}

/// The focus line round a plate, and the dark space between them. It goes under the plate.
pub(crate) fn plate_ring(plate: RectF, px: f32) -> [DrawItem; 2] {
    let shape = plate_shape(plate, PLATE_RING, px);
    [
        DrawItem::Fill {
            shape: shape.clone(),
            paint: Paint::Solid(Rgba::rgb(0x0B, 0x3A, 0x79)),
        },
        DrawItem::Stroke {
            shape,
            stroke: Stroke::new(2.0 * px, Paint::Solid(Rgba::rgb(0xF2, 0xFB, 0xFF))),
        },
    ]
}

/// A tab with the pointer on it.
pub(crate) fn plate_hover(plate: RectF, px: f32) -> [DrawItem; 2] {
    [
        DrawItem::Fill {
            shape: plate_shape(plate, 0.0, px),
            paint: Paint::Solid(rgba(191, 235, 255, 0.1)),
        },
        DrawItem::Stroke {
            shape: plate_shape(plate, -0.5, px),
            stroke: Stroke::new(px, Paint::Solid(rgba(191, 235, 255, 0.67))),
        },
    ]
}

/// The lowest place for the holocron of a dialog in `layout`, in device px.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "screen coordinates fit in f32"
)]
pub fn lowest(layout: &Layout) -> f32 {
    let viewport = &layout.viewport;
    ((viewport.height - viewport.safe_area.bottom) * viewport.dpr) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL: RectF = RectF {
        x: 100.0,
        y: 50.0,
        width: 400.0,
        height: 300.0,
    };

    fn has_holocron(bottom: f32, px: f32) -> bool {
        dialog_window(PANEL, bottom, false, px).iter().any(
            |item| matches!(item, DrawItem::Image(image) if image.texture == TextureId::Holocron),
        )
    }

    /// The top at 22 px, 19 pixels of 2 px, and the margin of 8 px: 68 px below the window.
    #[test]
    fn the_holocron_shows_only_with_room_below_the_window() {
        assert!(has_holocron(418.0, 1.0));
        assert!(!has_holocron(417.0, 1.0));
        assert!(has_holocron(486.0, 2.0));
        assert!(!has_holocron(485.0, 2.0));
    }

    #[test]
    fn the_same_color_is_a_box_or_a_line() {
        let solid = |color| Paint::Solid(color);
        let button = round_rect(RectF::new(0.0, 0.0, 90.0, 40.0), 12.0);
        let rule = Shape::Rect(RectF::new(0.0, 0.0, 90.0, 1.0));
        let mut items = vec![
            DrawItem::Fill {
                shape: button.clone(),
                paint: solid(panel::LINE),
            },
            DrawItem::Fill {
                shape: rule,
                paint: solid(panel::LINE),
            },
            DrawItem::Stroke {
                shape: button,
                stroke: Stroke::new(1.0, solid(panel::LINE)),
            },
        ];
        paint_content(&mut items, 1.0);
        let line = rgba(170, 226, 255, 0.35);
        let small = Radii::all(RADIUS);
        assert!(matches!(
            &items[0],
            DrawItem::Fill { shape: Shape::RoundRect { radii, .. }, paint: Paint::Solid(fill) }
                if *radii == small && *fill != line
        ));
        assert!(
            matches!(&items[1], DrawItem::Fill { paint: Paint::Solid(fill), .. } if *fill == line)
        );
        assert!(
            matches!(&items[2], DrawItem::Stroke { stroke, .. } if stroke.paint == solid(line))
        );
    }

    /// The button that opened a popover shows over the blur as it is in the game.
    #[test]
    fn the_items_before_the_window_are_not_content() {
        let button = DrawItem::Fill {
            shape: round_rect(RectF::new(0.0, 0.0, 90.0, 40.0), 12.0),
            paint: Paint::Solid(panel::P2),
        };
        let mut as_in_the_game = [button.clone()];
        Skin::DeepSpace.paint_items(&mut as_in_the_game);
        let mut items = vec![button.clone()];
        items.extend(dialog_window(PANEL, 900.0, false, 1.0));
        items.push(DrawItem::PushClip(Shape::Rect(PANEL)));
        items.push(button);
        items.push(DrawItem::PopClip);
        paint_dialog(&mut items, 1.0);
        assert_eq!(items[0], as_in_the_game[0]);
        assert_ne!(items[items.len() - 2], as_in_the_game[0]);
    }

    /// A clear fill keeps its place in a fade, but a button with only a border gets glass.
    #[test]
    fn the_alpha_of_the_theme_stays() {
        assert_eq!(color(Rgba { a: 0, ..panel::P2 }, Use::Fill).a, 217);
        assert_eq!(
            color(crate::theme::faded(text::LIGHT, 0.5), Use::Ink).a,
            128
        );
    }
}
