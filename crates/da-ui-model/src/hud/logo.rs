//! The title logo: "Desktop" in cream over "ADVENTURES" in red to cream, with a black
//! outline and shadow. The letter shapes are in `shapes`.

#[rustfmt::skip]
mod shapes;

use shapes::Seg;

use crate::{DrawItem, GradientStop, LineJoin, Paint, PathCmd, PointF, RectF, Rgba, Shape, Stroke};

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

/// The place of the logo in `room` (device px): as large as fits, at the left side and in the
/// middle from top to bottom.
pub fn fit(room: RectF) -> RectF {
    let (width, height) = shapes::SIZE;
    let k = (room.width / width).min(room.height / height);
    RectF::new(
        room.x,
        room.y + (room.height - height * k) / 2.0,
        width * k,
        height * k,
    )
}

/// The logo in `place` (device px), a rect from [`fit`].
pub fn items(place: RectF) -> Vec<DrawItem> {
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
