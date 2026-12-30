//! The icons of the gamepads for the choice of the button symbols: the outline of each gamepad with
//! its sticks, pads and buttons, in one color and with no logo.

use crate::game_icon::IconShape;
use crate::input::gamepad_ids::PadFamily;
use crate::{DrawItem, LineCap, LineJoin, Paint, PointF, RectF, Rgba, Shape, Stroke};

/// The box of an icon, in the units of the paths.
pub const WIDTH: f32 = 44.0;
pub const HEIGHT: f32 = 30.0;
const LINE: f32 = 1.6;

/// The center and the radius.
type Circle = (f32, f32, f32);

struct PadIcon {
    lines: &'static [IconShape],
    fills: &'static [IconShape],
    rings: &'static [Circle],
    dots: &'static [Circle],
}

const fn icon(family: PadFamily) -> &'static PadIcon {
    match family {
        PadFamily::Xbox => &XBOX,
        PadFamily::DualSense => &DUAL_SENSE,
        PadFamily::DualShock => &DUAL_SHOCK,
        PadFamily::Nintendo => &JOY_CONS,
        PadFamily::SteamDeck => &STEAM_DECK,
        PadFamily::SteamController => &STEAM_CONTROLLER,
        PadFamily::SteamController2015 => &STEAM_CONTROLLER_2015,
        PadFamily::SiriRemote | PadFamily::SiriRemoteTouch | PadFamily::Generic => &GENERIC,
    }
}

/// The icon of `family` in `rect` (device px), which has the proportions of [`WIDTH`] and
/// [`HEIGHT`].
#[must_use]
pub fn items(family: PadFamily, rect: RectF, color: Rgba) -> Vec<DrawItem> {
    let icon = icon(family);
    let unit = rect.width / WIDTH;
    let place = |at: PointF| PointF::new(rect.x + at.x * unit, rect.y + at.y * unit);
    let path = |shape: &IconShape| Shape::Path(shape.commands(place));
    let circle = |&(x, y, radius): &Circle| {
        let corner = place(PointF::new(x - radius, y - radius));
        let side = 2.0 * radius * unit;
        Shape::Ellipse(RectF::new(corner.x, corner.y, side, side))
    };
    let stroke = Stroke {
        cap: LineCap::Round,
        join: LineJoin::Round,
        ..Stroke::new(LINE * unit, Paint::Solid(color))
    };
    let lines = icon.lines.iter().map(path);
    let outlines = lines
        .chain(icon.rings.iter().map(circle))
        .map(|shape| DrawItem::Stroke {
            shape,
            stroke: stroke.clone(),
        });
    let fills = icon.fills.iter().map(path);
    let filled = fills
        .chain(icon.dots.iter().map(circle))
        .map(|shape| DrawItem::Fill {
            shape,
            paint: Paint::Solid(color),
        });
    outlines.chain(filled).collect()
}

const XBOX: PadIcon = PadIcon {
    lines: &[IconShape {
        path: "M22 5.2L16.5 5.2C15.2 4.2 13.8 3.6 12 3.6C8.6 3.6 6.9 5.4 5.9 8.6\
     C4.3 13.6 2.4 18.6 2.4 23.4C2.4 26.4 4.1 27.9 6.1 27.9\
     C8.7 27.9 9.9 25.9 11.6 23.7C13.1 21.8 14.5 21.2 17 21.2L22 21.2L27 21.2\
     C29.5 21.2 30.9 21.8 32.4 23.7C34.1 25.9 35.3 27.9 37.9 27.9\
     C39.9 27.9 41.6 26.4 41.6 23.4C41.6 18.6 39.7 13.6 38.1 8.6\
     C37.1 5.4 35.4 3.6 32 3.6C30.2 3.6 28.8 4.2 27.5 5.2L22 5.2Z",
    }],
    fills: &[IconShape {
        path: "M15.81 13.3L17.79 13.3L17.79 15.21L19.7 15.21L19.7 17.19L17.79 17.19\
     L17.79 19.1L15.81 19.1L15.81 17.19L13.9 17.19L13.9 15.21L15.81 15.21Z",
    }],
    rings: &[],
    dots: &[
        (22.0, 9.0, 1.6),
        (12.6, 10.4, 2.7),
        (27.2, 16.2, 2.7),
        (31.4, 7.6, 1.25),
        (31.4, 13.2, 1.25),
        (28.6, 10.4, 1.25),
        (34.2, 10.4, 1.25),
    ],
};

const DUAL_SENSE: PadIcon = PadIcon {
    lines: &[
        IconShape {
            path: "M22 5L13.4 5C12.6 4 11.5 3.6 10 3.6C7 3.6 5.6 5.2 4.8 8.4\
     C3.4 13.8 2.2 19 2.2 23.4C2.2 26.4 3.6 27.9 5.6 27.9\
     C8.1 27.9 9.2 26 10.2 23.4C11 21.2 12.2 20.6 14.4 20.6L22 20.6L29.6 20.6\
     C31.8 20.6 33 21.2 33.8 23.4C34.8 26 35.9 27.9 38.4 27.9\
     C40.4 27.9 41.8 26.4 41.8 23.4C41.8 19 40.6 13.8 39.2 8.4\
     C38.4 5.2 37 3.6 34 3.6C32.5 3.6 31.4 4 30.6 5L22 5Z",
        },
        IconShape {
            path: "M13.4 5C13.6 10 14.6 13 12.8 15.6C11.4 17.6 10.6 20 10.2 23.4",
        },
        IconShape {
            path: "M30.6 5C30.4 10 29.4 13 31.2 15.6C32.6 17.6 33.4 20 33.8 23.4",
        },
    ],
    fills: &[
        IconShape {
            path: "M16.2 5L27.8 5L26.9 11.2C26.8 12 26.3 12.4 25.5 12.4L18.5 12.4\
     C17.7 12.4 17.2 12 17.1 11.2Z",
        },
        IconShape {
            path: "M7.95 7.9L9.65 7.9L9.65 9.55L11.3 9.55L11.3 11.25L9.65 11.25L9.65 12.9\
     L7.95 12.9L7.95 11.25L6.3 11.25L6.3 9.55L7.95 9.55Z",
        },
    ],
    rings: &[],
    dots: &[
        (17.2, 16.6, 2.3),
        (26.8, 16.6, 2.3),
        (35.2, 8.1, 1.15),
        (35.2, 12.7, 1.15),
        (32.9, 10.4, 1.15),
        (37.5, 10.4, 1.15),
    ],
};

const DUAL_SHOCK: PadIcon = PadIcon {
    lines: &[
        IconShape {
            path: "M22 6.4L15 6.4C14.4 4.6 13.4 4 11.4 4C8.2 4 6.8 5 6 8\
     C4.4 13.8 2.6 19.6 2.6 24.2C2.6 26.8 3.8 27.9 5.4 27.9\
     C7.6 27.9 8.5 26.2 9.5 23.8C10.4 21.6 11.4 19.6 12.8 19.2\
     C13.6 21.4 15.2 22.4 17 22.4C18.8 22.4 20.2 21.4 20.8 19.8L22 19.8L23.2 19.8\
     C23.8 21.4 25.2 22.4 27 22.4C28.8 22.4 30.4 21.4 31.2 19.2\
     C32.6 19.6 33.6 21.6 34.5 23.8C35.5 26.2 36.4 27.9 38.6 27.9\
     C40.2 27.9 41.4 26.8 41.4 24.2C41.4 19.6 39.6 13.8 38 8C37.2 5 35.8 4 32.6 4\
     C30.6 4 29.6 4.6 29 6.4L22 6.4Z",
        },
        IconShape {
            path: "M18.6 3.8L25.4 3.8",
        },
    ],
    fills: &[
        IconShape {
            path: "M16.8 8.4L27.2 8.4L27.2 13.8L16.8 13.8Z",
        },
        IconShape {
            path: "M9.95 8.5L11.65 8.5L11.65 10.15L13.3 10.15L13.3 11.85L11.65 11.85L11.65 13.5\
     L9.95 13.5L9.95 11.85L8.3 11.85L8.3 10.15L9.95 10.15Z",
        },
    ],
    rings: &[],
    dots: &[
        (17.0, 18.4, 2.2),
        (27.0, 18.4, 2.2),
        (33.2, 8.4, 1.15),
        (33.2, 13.6, 1.15),
        (30.6, 11.0, 1.15),
        (35.8, 11.0, 1.15),
    ],
};

const JOY_CONS: PadIcon = PadIcon {
    lines: &[
        IconShape {
            path: "M19.4 2.4L13.4 2.4C9 2.4 6.4 5 6.4 9.4L6.4 20.6C6.4 25 9 27.6 13.4 27.6\
     L19.4 27.6Z",
        },
        IconShape {
            path: "M24.6 2.4L30.6 2.4C35 2.4 37.6 5 37.6 9.4L37.6 20.6\
     C37.6 25 35 27.6 30.6 27.6L24.6 27.6Z",
        },
    ],
    fills: &[],
    rings: &[],
    dots: &[
        (13.0, 9.6, 2.7),
        (31.0, 20.4, 2.7),
        (13.0, 15.7, 1.2),
        (13.0, 21.1, 1.2),
        (10.3, 18.4, 1.2),
        (15.7, 18.4, 1.2),
        (31.0, 6.7, 1.2),
        (31.0, 12.1, 1.2),
        (28.3, 9.4, 1.2),
        (33.7, 9.4, 1.2),
    ],
};

const STEAM_DECK: PadIcon = PadIcon {
    lines: &[IconShape {
        path: "M22 5.4L10 5.4C5 5.4 2 8 2 12L2 19C2 23 4.6 24.8 8 24.8L22 24.8L36 24.8\
     C39.4 24.8 42 23 42 19L42 12C42 8 39 5.4 34 5.4L22 5.4Z",
    }],
    fills: &[
        IconShape {
            path: "M13.6 8.8L30.4 8.8L30.4 21.4L13.6 21.4Z",
        },
        IconShape {
            path: "M5.4 16.8L10.2 16.8L10.2 21.2L5.4 21.2Z",
        },
        IconShape {
            path: "M33.8 16.8L38.6 16.8L38.6 21.2L33.8 21.2Z",
        },
    ],
    rings: &[],
    dots: &[(8.6, 11.8, 2.2), (35.4, 11.8, 2.2)],
};

const STEAM_CONTROLLER: PadIcon = PadIcon {
    lines: &[IconShape {
        path: "M22 3.8L15 3.8C14 3 12.6 2.6 11 2.6C7.4 2.6 5.2 4.4 4.4 8\
     C3.2 13.2 2 18.4 2 23C2 26.2 3.4 28 5.6 28\
     C7.6 28 8.8 27 10 25.6C10.8 24.8 11.8 24.6 13 24.6L22 24.6L31 24.6\
     C32.2 24.6 33.2 24.8 34 25.6C35.2 27 36.4 28 38.4 28\
     C40.6 28 42 26.2 42 23C42 18.4 40.8 13.2 39.6 8\
     C38.8 4.4 36.6 2.6 33 2.6C31.4 2.6 30 3 29 3.8L22 3.8Z",
    }],
    fills: &[
        IconShape {
            path: "M8.95 6L10.65 6L10.65 7.75L12.4 7.75L12.4 9.45L10.65 9.45L10.65 11.2L8.95 11.2L8.95 9.45L7.2 9.45L7.2 7.75L8.95 7.75Z",
        },
        IconShape {
            path: "M12.8 17.2L18.2 16.4L19 21.6L13.6 22.4Z",
        },
        IconShape {
            path: "M31.2 17.2L25.8 16.4L25 21.6L30.4 22.4Z",
        },
    ],
    rings: &[],
    dots: &[
        (22.0, 7.4, 1.3),
        (16.6, 12.2, 2.4),
        (27.4, 12.2, 2.4),
        (34.2, 6.3, 1.1),
        (34.2, 10.9, 1.1),
        (31.9, 8.6, 1.1),
        (36.5, 8.6, 1.1),
    ],
};

const STEAM_CONTROLLER_2015: PadIcon = PadIcon {
    lines: &[IconShape {
        path: "M22 3.8L13 3.8C7.4 3.8 4.8 7 4 11.4C3 16.4 2.2 20 2.2 23.6\
     C2.2 26.6 3.8 28 5.8 28C8.4 28 9.8 26.2 11.6 24.6C13.4 23 15 22.6 17.4 22.6\
     L22 22.6L26.6 22.6C29 22.6 30.6 23 32.4 24.6C34.2 26.2 35.6 28 38.2 28\
     C40.2 28 41.8 26.6 41.8 23.6C41.8 20 41 16.4 40 11.4C39.2 7 36.6 3.8 31 3.8\
     L22 3.8Z",
    }],
    fills: &[],
    rings: &[(12.4, 11.0, 4.3), (31.6, 11.0, 4.3)],
    dots: &[
        (22.0, 9.6, 1.6),
        (17.8, 18.4, 2.1),
        (26.2, 16.6, 1.0),
        (26.2, 20.2, 1.0),
        (24.4, 18.4, 1.0),
        (28.0, 18.4, 1.0),
    ],
};

const GENERIC: PadIcon = PadIcon {
    lines: &[
        IconShape {
            path: "M22 8L10.6 8C5.6 8 2.6 11 2.6 15.4C2.6 19.8 5.6 22.8 10.6 22.8\
     C13.6 22.8 15 21.4 17 21.4L22 21.4L27 21.4C29 21.4 30.4 22.8 33.4 22.8\
     C38.4 22.8 41.4 19.8 41.4 15.4C41.4 11 38.4 8 33.4 8L22 8Z",
        },
        IconShape {
            path: "M18.6 15.4L20.6 15.4",
        },
        IconShape {
            path: "M23.4 15.4L25.4 15.4",
        },
    ],
    fills: &[IconShape {
        path: "M10.18 11.8L12.62 11.8L12.62 14.18L15 14.18L15 16.62L12.62 16.62L12.62 19\
     L10.18 19L10.18 16.62L7.8 16.62L7.8 14.18L10.18 14.18Z",
    }],
    rings: &[],
    dots: &[
        (32.6, 12.5, 1.45),
        (32.6, 18.3, 1.45),
        (29.7, 15.4, 1.45),
        (35.5, 15.4, 1.45),
    ],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_family_has_its_own_icon_in_the_box() {
        let families = [
            PadFamily::Xbox,
            PadFamily::DualSense,
            PadFamily::DualShock,
            PadFamily::Nintendo,
            PadFamily::SteamDeck,
            PadFamily::SteamController,
            PadFamily::SteamController2015,
            PadFamily::Generic,
        ];
        let place = RectF::new(0.0, 0.0, WIDTH, HEIGHT);
        let mut icons = Vec::new();
        for family in families {
            let inside = |x: f32, y: f32| (0.0..=WIDTH).contains(&x) && (0.0..=HEIGHT).contains(&y);
            let icon = icon(family);
            for shape in icon.lines.iter().chain(icon.fills) {
                shape.commands(|at| {
                    assert!(inside(at.x, at.y), "{family:?}");
                    at
                });
            }
            for &(x, y, r) in icon.rings.iter().chain(icon.dots) {
                assert!(inside(x - r, y - r) && inside(x + r, y + r), "{family:?}");
            }
            let drawn = items(family, place, Rgba::rgb(1, 2, 3));
            assert!(!icons.contains(&drawn), "{family:?}");
            icons.push(drawn);
        }
    }
}
