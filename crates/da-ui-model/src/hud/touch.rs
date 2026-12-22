//! The touch controls: the walk pad (four quarters with diagonal bands; the UI reads the
//! direction with `input::pad_math`) and the Attack hold button, which reads "Continue" while
//! a text shows. Port of `parts/touch-controls.js` and `.attack-button` of `input/input.css`.

use super::draw::{Ctx, Text, hit_circle, outset};
use super::{AttackMode, HudOut, HudState, Symbol, part_id, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::layout::Part as Region;
use crate::theme::{FontRole, text};
use crate::{DrawItem, Layer, Paint, RectF, Rgba, Shape};

const ATTACK_FACE: Rgba = Rgba::rgb(0x3A, 0x31, 0x26);
const ATTACK_FACE_DOWN: Rgba = Rgba::rgb(0x4A, 0x3F, 0x31);
const ATTACK_EDGE: Rgba = Rgba::rgb(0x6B, 0x5A, 0x44);

pub fn build(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let mut items = Vec::new();
    let mut bounds: Option<crate::IntRect> = None;
    if let Some(pad) = ctx.region(Region::WalkPad) {
        let symbol = Symbol::WalkPad {
            size: pad.width.min(pad.height) / ctx.s,
            held: state.touch.walk,
            knob: state.touch.knob,
        };
        items.extend(ctx.symbol(&symbol, pad));
        bounds = Some(outset(pad, ctx.px(12.0)));
        out.hits.push(hit_circle(widget_id::WALK_PAD, pad, 2, None));
        out.a11y.push(
            A11yNode::new(widget_id::WALK_PAD, A11yRole::Button)
                .with_name(da_i18n::text("hud-walk-pad"))
                .with_bounds(pad.round_out()),
        );
    }
    if let Some(rect) = ctx.region(Region::Attack) {
        attack(&mut items, state, ctx, rect);
        let rect_bounds = outset(rect, ctx.px(2.0));
        bounds = Some(bounds.map_or(rect_bounds, |b| b.union(&rect_bounds)));
        out.hits.push(hit_circle(widget_id::ATTACK, rect, 2, None));
        let mut node = A11yNode::new(widget_id::ATTACK, A11yRole::Button)
            .with_name(attack_label(state))
            .with_bounds(rect.round_out());
        node.disabled = state.touch.attack == AttackMode::Off;
        out.a11y.push(node);
    }
    if let Some(bounds) = bounds {
        out.push_part(part_id::TOUCH, bounds, items);
    }
}

fn attack_label(state: &HudState) -> &'static str {
    da_i18n::text(match state.touch.attack {
        AttackMode::Continue => "hud-continue",
        AttackMode::Push => "prompt-push",
        AttackMode::Take => "prompt-take",
        AttackMode::Attack | AttackMode::Off => "prompt-attack",
    })
}

/// The round Attack key: a 1 px edge, 4 px at the bottom; pressed: 1 px and 3 px lower text.
fn attack(items: &mut Vec<DrawItem>, state: &HudState, ctx: &Ctx<'_>, rect: RectF) {
    // Dimmed as the Map button before the map item: 40 % opacity.
    let dimmed = state.touch.attack == AttackMode::Off;
    if dimmed {
        items.push(DrawItem::PushLayer(Layer {
            opacity: 102,
            filter: None,
            cache: None,
            transform: None,
            fade: None,
        }));
    }
    let side = rect.width.min(rect.height);
    let circle = RectF::new(
        rect.center().x - side / 2.0,
        rect.center().y - side / 2.0,
        side,
        side,
    );
    let down = state.touch.attack_held;
    let bottom = ctx.px(if down { 1.0 } else { 4.0 });
    let edge = ctx.px(1.0);
    items.push(DrawItem::Fill {
        shape: Shape::Ellipse(circle),
        paint: Paint::Solid(ATTACK_EDGE),
    });
    let face = RectF::new(
        circle.x + edge,
        circle.y + edge,
        circle.width - 2.0 * edge,
        circle.height - edge - bottom,
    );
    items.push(DrawItem::Fill {
        shape: Shape::Ellipse(face),
        paint: Paint::Solid(if down { ATTACK_FACE_DOWN } else { ATTACK_FACE }),
    });
    let mut line = Text::new(
        ctx,
        attack_label(state),
        FontRole::UiBold,
        14.0,
        text::LIGHT,
    );
    line.style.letter_spacing_em = 0.1;
    let width = ctx.text_width(&line);
    let shift = if down { ctx.px(3.0) } else { 0.0 };
    items.push(ctx.caps_text(
        circle.center().x - width / 2.0,
        face.center().y + shift / 2.0,
        line,
    ));
    if dimmed {
        items.push(DrawItem::PopLayer);
    }
}
