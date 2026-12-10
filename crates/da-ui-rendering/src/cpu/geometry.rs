//! Scene shapes as `tiny-skia` paths.

use da_ui_model::{PathCmd, PointF, Radii, RectF, Shape};
use tiny_skia::{FillRule, Path, PathBuilder, Rect};

/// The distance of the control points of a quarter circle of radius 1 made with one cubic.
const QUARTER_KAPPA: f32 = 0.552_284_8;

/// The path of `shape` and the fill rule that it needs. `None` if the shape has no area.
pub fn path(shape: &Shape) -> Option<(Path, FillRule)> {
    let mut builder = PathBuilder::new();
    let mut rule = FillRule::Winding;
    match shape {
        Shape::Rect(rect) => builder.push_rect(to_rect(*rect)?),
        Shape::RoundRect { rect, radii } => round_rect(&mut builder, *rect, *radii),
        Shape::Ellipse(rect) => builder.push_oval(to_rect(*rect)?),
        Shape::RingArc {
            center,
            inner_radius,
            outer_radius,
            start_deg,
            sweep_deg,
        } => {
            rule = FillRule::EvenOdd;
            ring_arc(
                &mut builder,
                *center,
                inner_radius.max(0.0),
                *outer_radius,
                *start_deg,
                *sweep_deg,
            );
        }
        Shape::Polygon(points) => {
            let (first, rest) = points.split_first()?;
            builder.move_to(first.x, first.y);
            for point in rest {
                builder.line_to(point.x, point.y);
            }
            builder.close();
        }
        Shape::Path(commands) => {
            for command in commands {
                match *command {
                    PathCmd::MoveTo(to) => builder.move_to(to.x, to.y),
                    PathCmd::LineTo(to) => builder.line_to(to.x, to.y),
                    PathCmd::QuadTo { control, to } => {
                        builder.quad_to(control.x, control.y, to.x, to.y);
                    }
                    PathCmd::CubicTo {
                        control1,
                        control2,
                        to,
                    } => {
                        builder
                            .cubic_to(control1.x, control1.y, control2.x, control2.y, to.x, to.y);
                    }
                    PathCmd::Close => builder.close(),
                }
            }
        }
    }
    Some((builder.finish()?, rule))
}

/// `shape` grown by `spread` px on each side, if the shape can grow exactly.
pub fn spread(shape: &Shape, spread: f32) -> Option<Shape> {
    let grow = |rect: RectF| {
        RectF::new(
            rect.x - spread,
            rect.y - spread,
            (rect.width + 2.0 * spread).max(0.0),
            (rect.height + 2.0 * spread).max(0.0),
        )
    };
    Some(match shape {
        Shape::Rect(rect) => Shape::Rect(grow(*rect)),
        Shape::RoundRect { rect, radii } => {
            let corner = |radius: f32| {
                if radius > 0.0 {
                    (radius + spread).max(0.0)
                } else {
                    0.0
                }
            };
            Shape::RoundRect {
                rect: grow(*rect),
                radii: Radii {
                    top_left: corner(radii.top_left),
                    top_right: corner(radii.top_right),
                    bottom_right: corner(radii.bottom_right),
                    bottom_left: corner(radii.bottom_left),
                },
            }
        }
        Shape::Ellipse(rect) => Shape::Ellipse(grow(*rect)),
        Shape::RingArc {
            center,
            inner_radius,
            outer_radius,
            start_deg,
            sweep_deg,
        } => Shape::RingArc {
            center: *center,
            inner_radius: (inner_radius - spread).max(0.0),
            outer_radius: (outer_radius + spread).max(0.0),
            start_deg: *start_deg,
            sweep_deg: *sweep_deg,
        },
        Shape::Polygon(_) | Shape::Path(_) => return None,
    })
}

pub fn to_rect(rect: RectF) -> Option<Rect> {
    Rect::from_xywh(rect.x, rect.y, rect.width, rect.height)
}

/// A rounded rect with the CSS rule for radii that do not fit: all radii scale down by the
/// same factor.
fn round_rect(builder: &mut PathBuilder, rect: RectF, radii: Radii) {
    let Radii {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    } = radii;
    let fit = |side: f32, a: f32, b: f32| if a + b > side { side / (a + b) } else { 1.0 };
    let factor = fit(rect.width, top_left, top_right)
        .min(fit(rect.width, bottom_left, bottom_right))
        .min(fit(rect.height, top_left, bottom_left))
        .min(fit(rect.height, top_right, bottom_right));
    let [tl, tr, br, bl] =
        [top_left, top_right, bottom_right, bottom_left].map(|r| r.max(0.0) * factor);
    let (left, top) = (rect.x, rect.y);
    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
    let k = QUARTER_KAPPA;
    builder.move_to(left + tl, top);
    builder.line_to(right - tr, top);
    builder.cubic_to(
        right - tr + tr * k,
        top,
        right,
        top + tr - tr * k,
        right,
        top + tr,
    );
    builder.line_to(right, bottom - br);
    builder.cubic_to(
        right,
        bottom - br + br * k,
        right - br + br * k,
        bottom,
        right - br,
        bottom,
    );
    builder.line_to(left + bl, bottom);
    builder.cubic_to(
        left + bl - bl * k,
        bottom,
        left,
        bottom - bl + bl * k,
        left,
        bottom - bl,
    );
    builder.line_to(left, top + tl);
    builder.cubic_to(
        left,
        top + tl - tl * k,
        left + tl - tl * k,
        top,
        left + tl,
        top,
    );
    builder.close();
}

fn ring_arc(
    builder: &mut PathBuilder,
    center: PointF,
    inner: f32,
    outer: f32,
    start_deg: f32,
    sweep_deg: f32,
) {
    if sweep_deg.abs() >= 360.0 {
        builder.push_circle(center.x, center.y, outer);
        if inner > 0.0 {
            builder.push_circle(center.x, center.y, inner);
        }
        return;
    }
    let start = start_deg.to_radians();
    let end = (start_deg + sweep_deg).to_radians();
    let at = |radius: f32, angle: f32| {
        PointF::new(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        )
    };
    let first = at(outer, start);
    builder.move_to(first.x, first.y);
    arc(builder, center, outer, start, end);
    let inner_end = at(inner, end);
    builder.line_to(inner_end.x, inner_end.y);
    if inner > 0.0 {
        arc(builder, center, inner, end, start);
    }
    builder.close();
}

/// Adds cubics along the circle from angle `from` to `to` (radians); the path is at the
/// start point.
fn arc(builder: &mut PathBuilder, center: PointF, radius: f32, from: f32, to: f32) {
    let sweep = to - from;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the sweep is below one turn, so the count is 1 to 4"
    )]
    let segments = (sweep.abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.0) as u32;
    #[expect(clippy::cast_precision_loss, reason = "1 to 4")]
    let step = sweep / segments as f32;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    for index in 0..segments {
        #[expect(clippy::cast_precision_loss, reason = "0 to 3")]
        let a0 = from + step * index as f32;
        let a1 = a0 + step;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        builder.cubic_to(
            center.x + radius * (c0 - k * s0),
            center.y + radius * (s0 + k * c0),
            center.x + radius * (c1 + k * s1),
            center.y + radius * (s1 - k * c1),
            center.x + radius * c1,
            center.y + radius * s1,
        );
    }
}
