//! The speech bubble of *Yoda Stories*: a blue hologram over the blurred game, with scan lines, a
//! glow, and a beam of light from the speaker. Design: "Hologram text 3" (the user, 2026-12-28).

use super::draw::{Ctx, outset, round_rect, shadow};
use super::{HudOut, part_id};
use crate::mention::TextInk;
use crate::theme::{CAPS_BAND, rgba};
use crate::{
    Backdrop, CacheKey, DrawItem, GradientStop, LinePattern, Paint, PathCmd, PointF, RectF, Rgba,
    Shadow, Shape, TextBand,
};

pub const PROMPT: Rgba = Rgba::rgb(0xBF, 0xE6, 0xFF);

/// The standard deviation of the blur behind the card, in CSS px.
const BLUR: f32 = 5.0;
const RADIUS: f32 = 3.0;
const GLOW_BLUR: f32 = 14.0;
/// The bright bands at the two sides, in parts of the width.
const SIDE_LIGHT: f32 = 0.09;
/// The beam at the card, from the tip to the left and to the right, and half of its width at
/// the tip, in CSS px.
const BEAM: (f32, f32) = (92.0, 98.0);
const BEAM_TIP: f32 = 5.0;
/// The beam stays this far from the corners of the card, in CSS px.
const BEAM_INSET: f32 = 8.0;

pub fn text_ink() -> TextInk {
    TextInk {
        letters: Rgba::rgb(0xFF, 0xFF, 0xFF),
        band: TextBand {
            color: rgba(120, 205, 255, 0.3),
            ..CAPS_BAND
        },
    }
}

/// The track and the thumb of the scroll bar.
pub fn scroll_bar_colors() -> (Rgba, Rgba) {
    (rgba(170, 226, 255, 0.2), rgba(170, 226, 255, 0.8))
}

/// The card on `rect` and the beam from `tip`, the anchor pixel of the speaker. The blur goes
/// to `out` at once: the part with the items comes after it.
pub fn card(out: &mut HudOut, ctx: &Ctx<'_>, rect: RectF, tip: PointF) -> Vec<DrawItem> {
    let device = rect.round_out();
    out.push_part(
        part_id::BUBBLE_BLUR,
        device,
        vec![DrawItem::Backdrop(Backdrop {
            rect: device,
            sigma: ctx.px(BLUR),
            tint: Rgba {
                a: 0,
                ..Rgba::rgb(0, 0, 0)
            },
        })],
    );
    let shape = round_rect(rect, ctx.px(RADIUS));
    let mut items = beam(ctx, rect, tip);
    glow(&mut items, ctx, rect, &shape);
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: Paint::Linear {
            start: PointF::new(rect.x, rect.y),
            end: PointF::new(rect.x, rect.y + rect.height),
            stops: stops(&[(0.0, rgba(8, 44, 98, 0.74)), (1.0, rgba(10, 58, 124, 0.82))]),
        },
    });
    let (light, clear) = (rgba(90, 190, 255, 0.35), rgba(90, 190, 255, 0.0));
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: Paint::Linear {
            start: PointF::new(rect.x, rect.y),
            end: PointF::new(rect.x + rect.width, rect.y),
            stops: stops(&[
                (0.0, light),
                (SIDE_LIGHT, clear),
                (1.0 - SIDE_LIGHT, clear),
                (1.0, light),
            ]),
        },
    });
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: Paint::Lines(LinePattern {
            angle_deg: 0.0,
            period_px: ctx.px(3.0),
            line_px: ctx.px(1.0),
            color: rgba(180, 230, 255, 0.09),
            background: None,
        }),
    });
    items.push(DrawItem::Shadow(Shadow {
        cache: CacheKey(0xB0_B1_03),
        shape,
        offset: PointF::new(0.0, 0.0),
        blur_px: ctx.px(20.0),
        spread_px: 0.0,
        color: rgba(110, 200, 255, 0.4),
        inset: true,
    }));
    let edge = ctx.px(1.0);
    for y in [rect.y, rect.y + rect.height - edge] {
        items.push(DrawItem::Fill {
            shape: Shape::Rect(RectF::new(rect.x, y, rect.width, edge)),
            paint: Paint::Solid(rgba(170, 226, 255, 0.9)),
        });
    }
    items
}

/// The glow round the card. The card is not opaque, so the glow is clipped to the outside.
fn glow(items: &mut Vec<DrawItem>, ctx: &Ctx<'_>, rect: RectF, shape: &Shape) {
    let outer = RectF::from(outset(rect, ctx.px(2.0 * GLOW_BLUR)));
    items.push(DrawItem::PushClip(Shape::Path(frame(outer, rect))));
    items.push(shadow(
        0xB0_B1_02,
        shape.clone(),
        0.0,
        ctx.px(GLOW_BLUR),
        rgba(80, 180, 255, 0.75),
    ));
    items.push(DrawItem::PopClip);
}

/// The room between two rects: the inner one turns the other way, so it is a hole.
fn frame(outer: RectF, inner: RectF) -> Vec<PathCmd> {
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
    [corners(outer), hole]
        .into_iter()
        .flat_map(|[first, rest @ ..]| {
            std::iter::once(PathCmd::MoveTo(first))
                .chain(rest.map(PathCmd::LineTo))
                .chain(std::iter::once(PathCmd::Close))
        })
        .collect()
}

/// The light from the speaker: narrow and bright at `tip`, wide and weak at the card.
fn beam(ctx: &Ctx<'_>, rect: RectF, tip: PointF) -> Vec<DrawItem> {
    let base = if tip.y < rect.y {
        rect.y
    } else {
        rect.y + rect.height
    };
    let inset = ctx.px(BEAM_INSET);
    let left = (tip.x - ctx.px(BEAM.0)).max(rect.x + inset);
    let right = (tip.x + ctx.px(BEAM.1)).min(rect.x + rect.width - inset);
    let half = ctx.px(BEAM_TIP);
    let lens = RectF::new(
        tip.x - ctx.px(8.0),
        tip.y - ctx.px(2.0),
        ctx.px(16.0),
        ctx.px(4.0),
    );
    vec![
        DrawItem::Fill {
            shape: Shape::Polygon(vec![
                PointF::new(tip.x - half, tip.y),
                PointF::new(left, base),
                PointF::new(right, base),
                PointF::new(tip.x + half, tip.y),
            ]),
            paint: Paint::Linear {
                start: tip,
                end: PointF::new(tip.x, base),
                stops: stops(&[
                    (0.0, rgba(191, 233, 255, 0.85)),
                    (1.0, rgba(79, 180, 255, 0.25)),
                ]),
            },
        },
        shadow(
            0xB0_B1_04,
            Shape::Ellipse(lens),
            0.0,
            ctx.px(8.0),
            rgba(127, 208, 255, 0.9),
        ),
        DrawItem::Fill {
            shape: Shape::Ellipse(lens),
            paint: Paint::Solid(rgba(242, 251, 255, 0.85)),
        },
    ]
}

fn stops(stops: &[(f32, Rgba)]) -> Vec<GradientStop> {
    stops
        .iter()
        .map(|&(offset, color)| GradientStop { offset, color })
        .collect()
}
