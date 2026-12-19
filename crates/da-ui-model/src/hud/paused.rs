//! The pause: the play area blurs, and a "Paused" badge in its middle ends the pause on a
//! click (the user, 2026-12-17). It shows at every window size.

use super::draw::{Ctx, Text, focus_ring, hit, round_rect};
use super::{HudOut, HudState, part_id, widget_id};
use crate::a11y::{A11yLive, A11yNode, A11yRole};
use crate::layout::Part as Region;
use crate::theme::{FontRole, gold, panel};
use crate::{Backdrop, DrawItem, Paint, RectF, Rgba};

/// The standard deviation of the blur of the play area, in CSS px.
const BLUR: f32 = 6.0;
/// A light dark layer over the blur, so that the badge stands out.
const TINT: Rgba = Rgba {
    r: 0x17,
    g: 0x13,
    b: 0x0F,
    a: 0x40,
};
const TEXT_CSS: f32 = 16.0;
const BADGE_HEIGHT: f32 = 36.0;
const BADGE_PAD: f32 = 20.0;

/// The blur of the play area. Call it after the play area and before the parts over it
/// (the item prompts, the bubble), which stay sharp.
/// It covers all the play area, with its fog edges.
pub fn build_blur(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let (true, Some(play), Some(view)) =
        (state.paused, ctx.layout.rects.play, ctx.layout.rects.view)
    else {
        return;
    };
    let area = crate::layout::canvas_geometry(play, view, ctx.dpr).device;
    let blur = DrawItem::Backdrop(Backdrop {
        rect: area,
        sigma: ctx.px(BLUR),
        tint: TINT,
    });
    out.push_part(part_id::PAUSED_BLUR, area, vec![blur]);
}

/// The badge in the middle of the play area. Call it after all the parts over the play
/// area, so that nothing covers it.
pub fn build_badge(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let (true, Some(view)) = (state.paused, ctx.region(Region::View)) else {
        return;
    };
    let line = Text::new(
        ctx,
        da_i18n::text("hud-paused"),
        FontRole::UiBold,
        TEXT_CSS,
        panel::P0,
    );
    let width = ctx.text_width(&line) + 2.0 * ctx.px(BADGE_PAD);
    let height = ctx.px(BADGE_HEIGHT);
    let center = view.center();
    let badge = RectF::new(
        center.x - width / 2.0,
        center.y - height / 2.0,
        width,
        height,
    );
    let mut items = vec![DrawItem::Fill {
        shape: round_rect(badge, height / 2.0),
        paint: Paint::Solid(gold::PALE),
    }];
    items.push(ctx.text(badge.x + ctx.px(BADGE_PAD), center.y, line));
    if state.focus == Some(widget_id::PAUSED) {
        items.push(focus_ring(ctx, badge, height / 2.0));
    }
    out.push_part(
        part_id::PAUSED_BADGE,
        super::draw::outset(badge, ctx.px(4.0)),
        items,
    );
    out.hits.push(hit(widget_id::PAUSED, badge, 2, Some(9)));
    let mut node = A11yNode::new(widget_id::PAUSED, A11yRole::Button)
        .with_name(da_i18n::text("hud-paused-resume"))
        .with_bounds(badge.round_out());
    node.clickable = true;
    node.live = Some(A11yLive::Polite);
    out.a11y.push(node);
}
