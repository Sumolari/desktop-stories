//! The page background and the play area: the picture of the play-area canvas (the clear
//! view and the fog ring, made by `da_ui_rendering::fog::FogRenderer`) with one pixel for
//! each game pixel, at the integer scale of the canvas, and the walls over it (stripes,
//! shadow and no-entry mark as draw items). Port of
//! `parts/play-area.js`.

use super::draw::{Ctx, hit};
use super::{HudOut, HudState, part_id, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::fog::{PlayCanvas, block_grid, wall_items};
use crate::layout::Part as Region;
use crate::{DrawItem, Image, IntRect, RectF, Shape, TextureId, theme};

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
    let Some(canvas) = PlayCanvas::from_layout(ctx.layout) else {
        return;
    };
    let device = crate::layout::canvas_geometry(play, view, ctx.dpr).device;
    let grid = block_grid(&canvas);
    let size = |blocks: i32| u32::try_from(blocks.max(0)).unwrap_or(0);
    // The grid starts on the view, so its first blocks can start before the canvas: the
    // clip cuts them as the canvas does.
    let mut items = vec![
        DrawItem::PushClip(Shape::Rect(RectF::from(device))),
        DrawItem::Image(Image {
            texture: TextureId::GameView {
                frame: state.game_frame,
            },
            source: IntRect::new(0, 0, size(grid.columns), size(grid.rows)),
            dest: IntRect::new(
                device.x + grid.x,
                device.y + grid.y,
                size(grid.columns * canvas.block),
                size(grid.rows * canvas.block),
            ),
            rotation_deg: 0.0,
            opacity: 255,
        }),
        DrawItem::PopClip,
    ];
    if let Some(walls) = &state.game_walls {
        items.extend(wall_items(
            &canvas,
            (device.x, device.y),
            &walls.walls,
            TextureId::GameWalls {
                version: walls.version,
            },
        ));
    }
    out.push_part(part_id::PLAY, device, items);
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
