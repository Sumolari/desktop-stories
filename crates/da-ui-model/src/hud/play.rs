//! The page background and the play area: one picture of the play-area canvas (the clear
//! view and the fog ring, made by `da_ui_rendering::fog::FogRenderer`) at scale 1. Port of
//! `parts/play-area.js`.

use super::draw::{Ctx, hit};
use super::{HudOut, HudState, part_id, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::layout::{Part as Region, canvas_geometry};
use crate::{DrawItem, Image, IntRect, TextureId, theme};

pub fn build(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let viewport = ctx.layout.viewport;
    let screen =
        crate::layout::Rect::new(0.0, 0.0, viewport.width, viewport.height).to_device(ctx.dpr);
    out.push_part(
        part_id::BACKGROUND,
        screen,
        vec![DrawItem::FillRect {
            rect: screen,
            color: theme::PAGE,
        }],
    );
    let (Some(play), Some(view)) = (ctx.layout.rects.play, ctx.layout.rects.view) else {
        return;
    };
    let canvas = canvas_geometry(play, view, ctx.dpr);
    let source = IntRect::new(0, 0, canvas.device.width, canvas.device.height);
    out.push_part(
        part_id::PLAY,
        canvas.device,
        vec![DrawItem::Image(Image {
            texture: TextureId::GameView {
                frame: state.game_frame,
            },
            source,
            dest: canvas.device,
            rotation_deg: 0.0,
            opacity: 255,
        })],
    );
    if let Some(view) = ctx.region(Region::View) {
        out.hits.push(hit(widget_id::VIEW, view, 0, None));
        let mut node = A11yNode::new(widget_id::VIEW, A11yRole::Image)
            .with_name("Play area")
            .with_bounds(view.round_out());
        node.description =
            Some("Click or tap a place to walk there or to use the selected item".into());
        out.a11y.push(node);
    }
}
