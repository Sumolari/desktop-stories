//! The icons of the games on the files screen: a fedora with a whip, and two lightsabers.
//!
//! An icon has one color ([`shapes`]), or the colors of the things that it shows ([`colored`]): a
//! game with all its needed files has its colors. A gap separates the parts. The gaps are cut out
//! of the shapes, thus any background shows through them. `web/index.html` has the same paths: a test compares them.

use da_formats::GameKind;

use crate::theme::text;
use crate::{DrawItem, Paint, PathCmd, PointF, RectF, Rgba, Shape};

/// The side of the square box of an icon, in the units of the paths.
pub const SIZE: f32 = 24.0;

/// A filled shape of an icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconShape {
    /// An SVG path with only the absolute commands M, L, C and Z.
    pub path: &'static str,
}

/// The shapes of the icon of `game`, from the back to the front.
#[must_use]
pub fn shapes(game: GameKind) -> &'static [IconShape] {
    match game {
        GameKind::Indy => FEDORA_AND_WHIP,
        GameKind::Yoda => LIGHTSABERS,
    }
}

/// The white parts of the colored icons.
const PALE: Rgba = Rgba::rgb(0xF0, 0xEF, 0xEB);

/// The shapes of the icon of `game` with their colors, from the back to the front. These are colors
/// of real things: a skin does not change them.
#[must_use]
pub fn colored(game: GameKind) -> Vec<(IconShape, Rgba)> {
    const WHIP: Rgba = Rgba::rgb(0xC9, 0x8A, 0x4B);
    // Not the gold of the theme: the skins keep it (`skin::KEPT`).
    const FELT: Rgba = Rgba::rgb(0xD8, 0xA4, 0x41);
    const GREEN: Rgba = Rgba::rgb(0x7C, 0xD6, 0x55);
    const RED: Rgba = Rgba::rgb(0xE5, 0x60, 0x4D);
    match game {
        GameKind::Indy => {
            let [handle, lash, _, brim] = *FEDORA_AND_WHIP else {
                unreachable!("the parts of the icon");
            };
            vec![
                (handle, PALE),
                (lash, WHIP),
                (CROWN_ON_BAND, FELT),
                (HAT_BAND, PALE),
                (brim, FELT),
            ]
        }
        GameKind::Yoda => LIGHTSABERS
            .iter()
            .copied()
            .zip([GREEN, RED, PALE])
            .collect(),
    }
}

/// The icon of `game` in the square `rect` (device px): with its colors when the game has its
/// needed files.
#[must_use]
pub fn items(game: GameKind, has_files: bool, rect: RectF) -> Vec<DrawItem> {
    if has_files {
        return colored_items(game, rect);
    }
    let one_color = shapes(game).iter().map(|&shape| (shape, text::MUTED));
    draw(one_color, rect)
}

/// [`items`] on a pale background: the white parts and the icon of one color are `dark`.
#[must_use]
pub fn items_on_pale(game: GameKind, has_files: bool, rect: RectF, dark: Rgba) -> Vec<DrawItem> {
    let shapes = colored(game).into_iter().map(|(shape, color)| {
        let color = if has_files && color != PALE {
            color
        } else {
            dark
        };
        (shape, color)
    });
    draw(shapes, rect)
}

/// The colored icon of `game` in the square `rect` (device px).
#[must_use]
pub fn colored_items(game: GameKind, rect: RectF) -> Vec<DrawItem> {
    draw(colored(game).into_iter(), rect)
}

fn draw(shapes: impl Iterator<Item = (IconShape, Rgba)>, rect: RectF) -> Vec<DrawItem> {
    let unit = rect.width / SIZE;
    let place = |at: PointF| PointF::new(rect.x + at.x * unit, rect.y + at.y * unit);
    shapes
        .map(|(shape, color)| DrawItem::Fill {
            shape: Shape::Path(shape.commands(place)),
            paint: Paint::Solid(color),
        })
        .collect()
}

impl IconShape {
    /// The commands of the path, with `place` for each point.
    ///
    /// # Panics
    /// If the path has other commands or a wrong number.
    pub fn commands(&self, place: impl Fn(PointF) -> PointF) -> Vec<PathCmd> {
        self.path
            .split_inclusive(['M', 'L', 'C', 'Z'])
            .zip(self.path.split(['M', 'L', 'C', 'Z']).skip(1))
            .map(|(command, numbers)| {
                let numbers: Vec<f32> = numbers
                    .split_whitespace()
                    .map(|number| number.parse().expect("a number"))
                    .collect();
                let at =
                    |index: usize| place(PointF::new(numbers[2 * index], numbers[2 * index + 1]));
                match command.chars().last() {
                    Some('M') => PathCmd::MoveTo(at(0)),
                    Some('L') => PathCmd::LineTo(at(0)),
                    Some('C') => PathCmd::CubicTo {
                        control1: at(0),
                        control2: at(1),
                        to: at(2),
                    },
                    _ => PathCmd::Close,
                }
            })
            .collect()
    }
}

const FEDORA_AND_WHIP: &[IconShape] = &[
    IconShape {
        path: "M5.48 21.31C5.14 22.13 4.2 22.52 3.39 22.18C2.57 21.84 2.18 20.9 2.52 20.09\
               L4.47 15.4C4.88 15.46 5.32 15.4 5.72 15.18C6.53 14.81 7.4 14.49 8.43 14.21Z",
    },
    IconShape {
        path: "M19.13 12.54C21.86 13.96 23.05 15.58 23.05 18C23.05 21.53 19.74 23.6 15.63 23.35\
               C12.06 23.12 9.45 21.02 9.45 18.3C9.45 15.73 11.69 14.18 14.32 14.46\
               C16.64 14.71 18.19 16.53 17.72 18.54C17.59 19.1 17.03 19.45 16.46 19.32\
               C15.9 19.19 15.55 18.63 15.68 18.06C15.84 17.37 15.24 16.67 14.09 16.54\
               C12.6 16.39 11.55 17.12 11.55 18.3C11.55 19.77 13.19 21.09 15.76 21.25\
               C18.8 21.44 20.95 20.1 20.95 18C20.95 15.92 19.13 14.52 14.65 12.96\
               C16.46 12.67 17.86 12.54 19.13 12.54Z",
    },
    IconShape {
        path: "M6.88 7.81C6.6 4.85 6.89 2.37 8.15 1.66C9.12 1.16 10.01 2.06 11.19 1.85\
               C12.37 1.64 12.99 0.56 14.16 0.76C15.51 1.01 16.25 3.4 16.81 6.06Z",
    },
    IconShape {
        path: "M4.25 13.64C4.54 12.04 5.83 11.08 7.33 10.82L17.41 9.04\
               C18.91 8.78 20.45 9.24 21.27 10.64C21.51 11.08 21.09 11.48 20.59 11.41\
               C18.12 11.19 15.5 11.57 12.74 12.06C9.99 12.54 7.4 13.08 5.15 14.13\
               C4.7 14.37 4.18 14.14 4.25 13.64Z",
    },
];

/// The crown of the hat down to its band, which only the colored icon has.
const CROWN_ON_BAND: IconShape = IconShape {
    path: "M6.88 7.81C6.6 4.85 6.89 2.37 8.15 1.66C9.12 1.16 10.01 2.06 11.19 1.85\
           C12.37 1.64 12.99 0.56 14.16 0.76C15.51 1.01 16.25 3.4 16.81 6.06\
           L16.98 6.6L6.9 8.37Z",
};

const HAT_BAND: IconShape = IconShape {
    path: "M6.94 8.61L17.02 6.84L17.41 8.55L7.17 10.36Z",
};

const LIGHTSABERS: &[IconShape] = &[
    IconShape {
        path: "M20.78 3.22C21.21 3.65 21.21 4.35 20.78 4.78L8.78 16.78\
               C8.35 17.21 7.65 17.21 7.22 16.78C6.79 16.35 6.79 15.65 7.22 15.22L19.22 3.22\
               C19.65 2.79 20.35 2.79 20.78 3.22Z",
    },
    IconShape {
        path: "M14.48 12.92L16.78 15.22C17.21 15.65 17.21 16.35 16.78 16.78\
               C16.35 17.21 15.65 17.21 15.22 16.78L12.92 14.48\
               C12.49 14.05 12.49 13.35 12.92 12.92C13.35 12.49 14.05 12.49 14.48 12.92Z\
               M4.78 3.22L11.08 9.52C11.51 9.95 11.51 10.65 11.08 11.08\
               C10.65 11.51 9.95 11.51 9.52 11.08L3.22 4.78C2.79 4.35 2.79 3.65 3.22 3.22\
               C3.65 2.79 4.35 2.79 4.78 3.22Z",
    },
    IconShape {
        path: "M6.92 17.08C7.43 17.59 7.43 18.41 6.92 18.92L4.42 21.42\
               C3.91 21.93 3.09 21.93 2.58 21.42C2.07 20.91 2.07 20.09 2.58 19.58L5.08 17.08\
               C5.59 16.57 6.41 16.57 6.92 17.08ZM18.92 17.08L21.42 19.58\
               C21.93 20.09 21.93 20.91 21.42 21.42C20.91 21.93 20.09 21.93 19.58 21.42\
               L17.08 18.92C16.57 18.41 16.57 17.59 17.08 17.08\
               C17.59 16.57 18.41 16.57 18.92 17.08Z",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_shape_is_closed_and_in_the_box() {
        for shape in [GameKind::Indy, GameKind::Yoda]
            .into_iter()
            .flat_map(|game| {
                let colored = colored(game).into_iter().map(|(shape, _)| shape);
                shapes(game).iter().copied().chain(colored)
            })
        {
            let commands = shape.commands(|point| {
                assert!((0.0..=SIZE).contains(&point.x) && (0.0..=SIZE).contains(&point.y));
                point
            });
            assert!(matches!(commands.first(), Some(PathCmd::MoveTo(_))));
            assert_eq!(commands.last(), Some(&PathCmd::Close));
            let letters = shape.path.matches(|c: char| c.is_ascii_uppercase());
            assert_eq!(commands.len(), letters.count());
        }
    }

    #[test]
    fn the_skins_keep_the_colors() {
        use crate::skin::Skin;
        for game in [GameKind::Indy, GameKind::Yoda] {
            let icon = colored_items(game, RectF::new(0.0, 0.0, SIZE, SIZE));
            for skin in [Skin::Expedition, Skin::DeepSpace, Skin::Neutral] {
                let mut painted = icon.clone();
                skin.paint_items(&mut painted);
                assert_eq!(painted, icon, "{game:?} {skin:?}");
            }
        }
    }

    #[test]
    fn the_web_page_has_the_same_icons() {
        let page = include_str!("../../../web/index.html");
        for (id, game) in [("icon-indy", GameKind::Indy), ("icon-yoda", GameKind::Yoda)] {
            let paths: String = shapes(game)
                .iter()
                .map(|shape| {
                    let path = shape.path;
                    format!("<path d=\"{path}\"/>")
                })
                .collect::<Vec<_>>()
                .concat();
            let icon = format!(
                "<svg id=\"{id}\" viewBox=\"0 0 24 24\" fill=\"currentColor\">{paths}</svg>"
            );
            assert!(page.contains(&icon), "web/index.html needs {icon}");
        }
    }
}
