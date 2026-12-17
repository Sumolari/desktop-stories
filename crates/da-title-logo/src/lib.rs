//! The title logo of this game: "Desktop" in cream over "ADVENTURES" in red to cream, with
//! a black outline and shadow, for the title block of the UI ([`ART`], which the hosts give
//! to `da_ui_model::ui::Ui::set_title_art`).
//!
//! The letter shapes (`shapes`) come from the SF Fedora fonts of `ShyFonts`, which are
//! free for non-commercial use only. So this crate is apart from the engine and the UI,
//! which use only licenses that allow commercial use: a program for another game leaves it
//! out and gives its own art, or none (the UI then shows the name as text).

#[rustfmt::skip]
mod shapes;

use shapes::Seg;

use da_ui_model::hud::TitleArt;
use da_ui_model::{
    DrawItem, GradientStop, LineJoin, Paint, PathCmd, PointF, RectF, Rgba, Shape, Stroke,
};

/// The logo for the title block.
pub const ART: TitleArt = TitleArt {
    size: shapes::SIZE,
    draw: items,
    notice: NOTICE,
};

/// The license of this crate (the folder `LICENSE`: the source of the letter shapes and the
/// `ShyFonts` terms), for the About page.
pub const NOTICE: &str = include_str!("../LICENSE");

/// The colors of "ADVENTURES", from the top of each letter to its bottom.
const FIRE: [(f32, Rgba); 5] = [
    (0.0, Rgba::rgb(0xE2, 0x40, 0x1A)),
    (0.3, Rgba::rgb(0xF2, 0x6A, 0x1F)),
    (0.62, Rgba::rgb(0xFD, 0xB8, 0x13)),
    (0.82, Rgba::rgb(0xFF, 0xE9, 0x4A)),
    (1.0, Rgba::rgb(0xFF, 0xF9, 0xDA)),
];
const CREAM: Rgba = Rgba::rgb(0xF2, 0xE8, 0xD5);
const BLACK: Rgba = Rgba::rgb(0, 0, 0);

/// The logo in `place` (device px), a rect with the aspect of [`shapes::SIZE`].
fn items(place: RectF) -> Vec<DrawItem> {
    let k = place.width / shapes::SIZE.0;
    let (left, top) = (place.x, place.y);
    let at = |dx: f32, dy: f32| {
        move |x: f32, y: f32| PointF::new(left + (x + dx) * k, top + (y + dy) * k)
    };
    let word: Vec<&[Seg]> = shapes::ADVENTURES.iter().map(|(segs, _)| *segs).collect();

    let mut items = Vec::new();
    let (step_x, step_y) = shapes::SHADOW_STEP;
    for step in (1..=shapes::SHADOW_STEPS).rev() {
        let n = f32::from(step);
        items.push(DrawItem::Fill {
            shape: Shape::Path(path(&word, at(n * step_x, n * step_y))),
            paint: Paint::Solid(BLACK),
        });
    }
    let word_path = path(&word, at(0.0, 0.0));
    items.push(DrawItem::Stroke {
        shape: Shape::Path(word_path.clone()),
        stroke: Stroke {
            join: LineJoin::Round,
            ..Stroke::new(shapes::OUTLINE * k, Paint::Solid(BLACK))
        },
    });
    items.push(DrawItem::Fill {
        shape: Shape::Path(word_path),
        paint: Paint::Solid(BLACK),
    });
    for (segs, [x0, y0, x1, y1]) in shapes::ADVENTURES {
        let middle = f32::midpoint(x0, x1);
        items.push(DrawItem::Fill {
            shape: Shape::Path(path(&[segs], at(0.0, 0.0))),
            paint: Paint::Linear {
                start: at(0.0, 0.0)(middle, y0),
                end: at(0.0, 0.0)(middle, y1),
                stops: FIRE
                    .iter()
                    .map(|&(offset, color)| GradientStop { offset, color })
                    .collect(),
            },
        });
    }
    let faces: Vec<&[Seg]> = shapes::DESKTOP.iter().map(|(_, face)| *face).collect();
    let glyphs: Vec<&[Seg]> = shapes::DESKTOP.iter().map(|(glyph, _)| *glyph).collect();
    items.push(DrawItem::Fill {
        shape: Shape::Path(path(&faces, at(0.0, 0.0))),
        paint: Paint::Solid(CREAM),
    });
    items.push(DrawItem::Fill {
        shape: Shape::Path(path(&glyphs, at(0.0, 0.0))),
        paint: Paint::Solid(BLACK),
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
