//! The pause: the play area blurs, and a "Paused" badge in its middle ends the pause on a
//! click (the user, 2026-12-17). It shows at every window size.

use super::draw::{Ctx, Text, focus_ring, hit, round_rect};
use super::{HudOut, HudState, part_id, widget_id};
use crate::a11y::{A11yLive, A11yNode, A11yRole};
use crate::layout::Part as Region;
use crate::theme::{FontRole, done, gold, panel};
use crate::{
    Backdrop, DrawItem, Layer, LineCap, LineJoin, Paint, PathCmd, PointF, RectF, Rgba, Shape,
    Stroke,
};
use std::time::Duration;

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
/// The banner "Game saved": its gap under the top of the play area, its success icon and
/// the gap between the icon and the text, in CSS px.
const SAVED_TOP: f32 = 16.0;
const SAVED_ICON: f32 = 20.0;
const SAVED_ICON_GAP: f32 = 10.0;
/// The banner slides down into the play area (ease out), stays, then fades out.
const SAVED_SLIDE: Duration = Duration::from_millis(350);
const SAVED_FADE: Duration = Duration::from_millis(400);

/// A step of the animation of the banner "Game saved".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedLook {
    /// The text id.
    pub text: &'static str,
    /// From 0 (above the play area) to 1 (in its place), eased.
    pub slide: f32,
    /// From 1 to 0 at the end.
    pub opacity: f32,
}

/// The look of the banner `elapsed` after its start, when it shows for `total`.
#[must_use]
pub fn saved_look(text: &'static str, elapsed: Duration, total: Duration) -> SavedLook {
    let part =
        |time: Duration, of: Duration| (time.as_secs_f32() / of.as_secs_f32()).clamp(0.0, 1.0);
    let left = total.saturating_sub(elapsed);
    SavedLook {
        text,
        slide: 1.0 - (1.0 - part(elapsed, SAVED_SLIDE)).powi(3),
        opacity: part(left, SAVED_FADE),
    }
}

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

/// The banner "Game saved" at the top of the play area, for a short time after a save; also
/// for a cheat, with its own text. It
/// takes no input.
pub fn build_saved(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let (Some(look), Some(view)) = (state.saved, ctx.region(Region::View)) else {
        return;
    };
    let line = Text::new(
        ctx,
        da_i18n::text(look.text),
        FontRole::UiBold,
        TEXT_CSS,
        crate::theme::text::LIGHT,
    );
    let icon = ctx.px(SAVED_ICON);
    let content = icon + ctx.px(SAVED_ICON_GAP) + ctx.text_width(&line);
    // The icon side is nearer to the edge: the round end of the pill holds it.
    let pad = ctx.px(BADGE_PAD);
    let width = content + pad * 1.6;
    let height = ctx.px(BADGE_HEIGHT);
    let place = RectF::new(
        view.center().x - width / 2.0,
        view.y + ctx.px(SAVED_TOP),
        width,
        height,
    );
    let hidden = place.y + place.height - view.y + ctx.px(4.0);
    let banner = RectF {
        y: place.y - hidden * (1.0 - look.slide),
        ..place
    };
    // While it slides, the banner shows only inside the play area, under its place.
    let outer = super::draw::inset(place, -ctx.px(4.0));
    let area = RectF::new(
        outer.x,
        view.y,
        outer.width,
        outer.y + outer.height - view.y,
    );
    let mut items = vec![DrawItem::PushClip(Shape::Rect(area))];
    let faded = look.opacity < 1.0;
    if faded {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "an opacity from 0 to 1"
        )]
        let opacity = (look.opacity * 255.0).round() as u8;
        items.push(DrawItem::PushLayer(Layer {
            opacity,
            filter: None,
            cache: None,
            transform: None,
            fade: None,
        }));
    }
    items.extend(super::draw::boxed(
        banner,
        height / 2.0,
        Paint::Solid(panel::P1),
        Some((ctx.px(1.0), gold::GOLD)),
    ));
    let left = banner.x + pad * 0.6;
    let middle = banner.center().y;
    success_icon(
        &mut items,
        ctx,
        RectF::new(left, middle - icon / 2.0, icon, icon),
    );
    items.push(ctx.caps_text(left + icon + ctx.px(SAVED_ICON_GAP), middle, line));
    if faded {
        items.push(DrawItem::PopLayer);
    }
    items.push(DrawItem::PopClip);
    out.push_part(part_id::SAVED, area.round_out(), items);
    let mut node = A11yNode::new(widget_id::SAVED, A11yRole::Label)
        .with_name(da_i18n::text(look.text))
        .with_bounds(banner.round_out());
    node.live = Some(A11yLive::Polite);
    out.a11y.push(node);
}

/// A green disc with a dark check mark in `rect` (device px).
fn success_icon(items: &mut Vec<DrawItem>, ctx: &Ctx<'_>, rect: RectF) {
    items.push(DrawItem::Fill {
        shape: Shape::Ellipse(rect),
        paint: Paint::Solid(done::LINE),
    });
    let at = |x: f32, y: f32| PointF::new(rect.x + rect.width * x, rect.y + rect.height * y);
    items.push(DrawItem::Stroke {
        shape: Shape::Path(vec![
            PathCmd::MoveTo(at(0.28, 0.52)),
            PathCmd::LineTo(at(0.44, 0.67)),
            PathCmd::LineTo(at(0.72, 0.36)),
        ]),
        stroke: Stroke {
            cap: LineCap::Round,
            join: LineJoin::Round,
            ..Stroke::new(ctx.px(2.2), Paint::Solid(panel::P0))
        },
    });
}

/// Puts the banner "Game saved" over the screens: a save from the picker goes back to
/// Options, which covers the HUD.
pub fn raise_saved(parts: &mut Vec<crate::Part>) {
    if let Some(at) = parts.iter().position(|part| part.id == part_id::SAVED) {
        let banner = parts.remove(at);
        parts.push(banner);
    }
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
