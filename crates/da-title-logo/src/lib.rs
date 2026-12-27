//! The title logo of this game: a small white "DESKTOP" over "STORIES" in fire colors that
//! grows from left to right, slanted, with a dark red outline and a shadow, for the title
//! block of the UI ([`ART`], which the hosts give to `da_ui_model::ui::Ui::set_title_art`).
//!
//! The letter shapes (`shapes`) come from Josefin Sans, the font of the UI titles. A program
//! for another game leaves this crate out and gives its own art, or none (the UI then shows
//! the name as text).

#[rustfmt::skip]
#[expect(clippy::approx_constant, reason = "coordinates that look like 2π")]
mod shapes;

use shapes::Seg;

use da_ui_model::hud::TitleArt;
use da_ui_model::theme::panel;
use da_ui_model::{
    DrawItem, GradientStop, LineJoin, Paint, PathCmd, PointF, RectF, Rgba, Shape, Stroke,
};

/// The logo for the title block.
pub const ART: TitleArt = TitleArt {
    size: shapes::SIZE,
    draw: items,
    notice: NOTICE,
};

/// The license of this crate (the folder `LICENSE`: the source of the letter shapes), for the
/// About page.
pub const NOTICE: &str = include_str!("../LICENSE");

/// The colors of "STORIES" (from the game palette), from the top of each letter to its bottom.
const FIRE: [(f32, Rgba); 4] = [
    (0.0, Rgba::rgb(0xFF, 0xFF, 0x00)),
    (1.0 / 3.0, Rgba::rgb(0xEF, 0xB7, 0x00)),
    (2.0 / 3.0, Rgba::rgb(0xDF, 0x77, 0x00)),
    (1.0, Rgba::rgb(0xCF, 0x2F, 0x00)),
];
const WHITE: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);
/// The outline of "STORIES"; "DESKTOP" has the shadow color as outline, so it has no red edge.
const OUTLINE: Rgba = Rgba::rgb(0x43, 0x00, 0x00);

/// Black at 65 % over the title panel: the shadow is solid, so the overlaps of its shapes do
/// not show.
const SHADOW: Rgba = Rgba::rgb(dim(panel::P2.r), dim(panel::P2.g), dim(panel::P2.b));

const fn dim(channel: u8) -> u8 {
    #[expect(clippy::cast_possible_truncation, reason = "at most 255 * 35 / 100 = 89")]
    let value = (channel as u16 * 35 / 100) as u8;
    value
}

/// The logo in `place` (device px), a rect with the aspect of [`shapes::SIZE`].
fn items(place: RectF) -> Vec<DrawItem> {
    let k = place.width / shapes::SIZE.0;
    let (left, top) = (place.x, place.y);
    let at = |dx: f32, dy: f32| {
        move |x: f32, y: f32| PointF::new(left + (x + dx) * k, top + (y + dy) * k)
    };
    let stories: Vec<&[Seg]> = shapes::STORIES.iter().map(|(segs, _)| *segs).collect();
    let letters: Vec<&[Seg]> = stories.iter().copied().chain(shapes::DESKTOP).collect();
    let outline = |shape: Vec<PathCmd>, color: Rgba| DrawItem::Stroke {
        shape: Shape::Path(shape),
        stroke: Stroke {
            join: LineJoin::Round,
            ..Stroke::new(shapes::OUTLINE * k, Paint::Solid(color))
        },
    };

    let (shadow_x, shadow_y) = shapes::SHADOW;
    let shadow = path(&letters, at(shadow_x, shadow_y));
    let mut items = vec![
        outline(shadow.clone(), SHADOW),
        DrawItem::Fill {
            shape: Shape::Path(shadow),
            paint: Paint::Solid(SHADOW),
        },
        outline(path(&stories, at(0.0, 0.0)), OUTLINE),
        outline(path(&shapes::DESKTOP, at(0.0, 0.0)), SHADOW),
    ];
    for (segs, [_, y0, _, y1]) in shapes::STORIES {
        items.push(DrawItem::Fill {
            shape: Shape::Path(path(&[segs], at(0.0, 0.0))),
            paint: Paint::Linear {
                start: at(0.0, 0.0)(0.0, y0),
                end: at(0.0, 0.0)(0.0, y1),
                stops: FIRE
                    .iter()
                    .map(|&(offset, color)| GradientStop { offset, color })
                    .collect(),
            },
        });
    }
    items.push(DrawItem::Fill {
        shape: Shape::Path(path(&shapes::DESKTOP, at(0.0, 0.0))),
        paint: Paint::Solid(WHITE),
    });
    items
}

/// The shapes as one path, with `to` from logo units to device px.
fn path(shapes: &[&[Seg]], to: impl Fn(f32, f32) -> PointF) -> Vec<PathCmd> {
    shapes
        .iter()
        .flat_map(|segs| segs.iter())
        .map(|seg| match *seg {
            Seg::M(x, y) => PathCmd::MoveTo(to(x, y)),
            Seg::L(x, y) => PathCmd::LineTo(to(x, y)),
            Seg::Q(cx, cy, x, y) => PathCmd::QuadTo {
                control: to(cx, cy),
                to: to(x, y),
            },
            Seg::Z => PathCmd::Close,
        })
        .collect()
}
