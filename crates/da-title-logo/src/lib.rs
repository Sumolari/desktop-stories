//! The title logo of this game, for the title block of the UI ([`ART`], which the hosts give to
//! `da_ui_model::ui::Ui::set_title_art`). For *Desktop Adventures*: a small white "DESKTOP" over
//! "STORIES" in the colors of fire that grows from left to right, slanted, with a dark outline and
//! a shadow (`shapes`). For *Yoda Stories*: two lines of the same width in one color that go away
//! from the viewer (`receding`).
//!
//! The letter shapes come from Josefin Sans, the font of the UI titles. A program
//! for another game leaves this crate out and gives its own art, or none (the UI then shows
//! the name as text).

#[rustfmt::skip]
#[expect(clippy::approx_constant, reason = "coordinates that look like 2π")]
mod shapes;
#[rustfmt::skip]
mod receding;

use shapes::Seg;

use da_ui_model::hud::TitleArt;
use da_ui_model::skin::Skin;
use da_ui_model::theme::panel;
use da_ui_model::{
    DrawItem, GradientStop, LineJoin, Paint, PathCmd, PointF, RectF, Rgba, Shape, Stroke,
};

/// The logo for the title block.
pub const ART: TitleArt = TitleArt {
    size,
    draw: items,
    notice: NOTICE,
};

/// The license of this crate (the folder `LICENSE`: the source of the letter shapes), for the
/// About page.
pub const NOTICE: &str = include_str!("../LICENSE");

/// The colors of "STORIES".
struct Colors {
    /// From the top of each letter to its bottom, in equal steps.
    letters: [Rgba; 4],
    /// "DESKTOP" has the shadow color as outline, so it has no edge of this color.
    outline: Rgba,
}

/// From the palette of *Desktop Adventures*.
const FIRE: Colors = Colors {
    letters: [
        Rgba::rgb(0xFF, 0xFF, 0x00),
        Rgba::rgb(0xEF, 0xB7, 0x00),
        Rgba::rgb(0xDF, 0x77, 0x00),
        Rgba::rgb(0xCF, 0x2F, 0x00),
    ],
    outline: Rgba::rgb(0x43, 0x00, 0x00),
};
const STEEL: Colors = Colors {
    letters: [
        Rgba::rgb(0xFF, 0xFF, 0xFF),
        Rgba::rgb(0xDD, 0xE1, 0xEA),
        Rgba::rgb(0xB0, 0xB7, 0xC6),
        Rgba::rgb(0x7E, 0x87, 0x9B),
    ],
    outline: Rgba::rgb(0x1C, 0x20, 0x2A),
};
const WHITE: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);

/// Black at 65 % over the title panel: the shadow is solid, so the overlaps of its shapes do
/// not show.
const SHADOW: Rgba = Rgba::rgb(dim(panel::P2.r), dim(panel::P2.g), dim(panel::P2.b));

const fn dim(channel: u8) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "at most 255 * 35 / 100 = 89"
    )]
    let value = (channel as u16 * 35 / 100) as u8;
    value
}

/// The color of the logo of *Yoda Stories* (the user, 2026-12-28).
const YELLOW: Rgba = Rgba::rgb(0xF2, 0xD6, 0x4B);

fn size(skin: Skin) -> (f32, f32) {
    match skin {
        Skin::Expedition | Skin::Neutral => shapes::SIZE,
        Skin::DeepSpace => receding::SIZE,
    }
}

/// The logo in `place` (device px), a rect with the aspect of [`size`].
fn items(place: RectF, skin: Skin) -> Vec<DrawItem> {
    match skin {
        Skin::Expedition => growing(place, &FIRE),
        Skin::Neutral => growing(place, &STEEL),
        Skin::DeepSpace => receding(place, YELLOW),
    }
}

/// The two lines that go away from the viewer.
fn receding(place: RectF, color: Rgba) -> Vec<DrawItem> {
    let k = place.width / receding::SIZE.0;
    let letters = Shape::Path(path(&receding::WORDS, |x, y| {
        PointF::new(place.x + x * k, place.y + y * k)
    }));
    vec![
        DrawItem::Fill {
            shape: letters.clone(),
            paint: Paint::Solid(color),
        },
        DrawItem::Stroke {
            shape: letters,
            stroke: Stroke {
                join: LineJoin::Round,
                ..Stroke::new(receding::EDGE * k, Paint::Solid(color))
            },
        },
    ]
}

/// The slanted words that grow from left to right.
fn growing(place: RectF, colors: &Colors) -> Vec<DrawItem> {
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
        outline(path(&stories, at(0.0, 0.0)), colors.outline),
        outline(path(&shapes::DESKTOP, at(0.0, 0.0)), SHADOW),
    ];
    for (segs, [_, y0, _, y1]) in shapes::STORIES {
        items.push(DrawItem::Fill {
            shape: Shape::Path(path(&[segs], at(0.0, 0.0))),
            paint: Paint::Linear {
                start: at(0.0, 0.0)(0.0, y0),
                end: at(0.0, 0.0)(0.0, y1),
                stops: [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0]
                    .into_iter()
                    .zip(colors.letters)
                    .map(|(offset, color)| GradientStop { offset, color })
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
