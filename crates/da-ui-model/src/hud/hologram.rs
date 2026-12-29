//! The speech bubble of *Yoda Stories*: a blue hologram over the blurred game, with scan lines, a
//! glow, and a beam of light from the speaker. Design: "Hologram text 3" (the user, 2026-12-28).

use super::draw::{Ctx, shadow};
use super::{HudOut, part_id};
use crate::hologram::{Light, RADIUS, stops, window};
use crate::mention::TextInk;
use crate::theme::{CAPS_BAND, rgba};
use crate::{Backdrop, DrawItem, Paint, PointF, RectF, Rgba, Shape, TextBand};

pub const PROMPT: Rgba = Rgba::rgb(0xBF, 0xE6, 0xFF);

/// The standard deviation of the blur behind the card, in CSS px.
const BLUR: f32 = 5.0;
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
    let mut items = beam(ctx, rect, tip);
    window(&mut items, rect, &light(), ctx.px(1.0));
    items
}

pub(crate) fn light() -> Light {
    Light {
        fill: [rgba(8, 44, 98, 0.74), rgba(10, 58, 124, 0.82)],
        sides: Some((rgba(90, 190, 255, 0.35), 0.09)),
        lines: rgba(180, 230, 255, 0.09),
        glow: rgba(80, 180, 255, 0.75),
        glow_blur: 14.0,
        inner_glow: rgba(110, 200, 255, 0.4),
        inner_blur: 20.0,
        edge: rgba(170, 226, 255, 0.9),
        radius: RADIUS,
        keys: [0xB0_B1_02, 0xB0_B1_03],
    }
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
