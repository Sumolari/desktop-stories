//! The scenes of the Phase 2 CPU tests (`tests/cpu.rs`), copied, for the GPU compare tests.

#![allow(
    dead_code,
    clippy::let_and_return,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    clippy::too_many_lines,
    reason = "each test binary uses only some scenes; the bodies are copied unchanged from tests/cpu.rs, with small whole numbers"
)]

use da_ui_model::{
    Backdrop, CacheKey, Dash, DrawItem, Fade, Filter, FontFamily, GradientStop, Image, ImageShadow,
    IntRect, Layer, LayerTransform, LineCap, LineJoin, LinePattern, NoiseKind, Paint, Part, PartId,
    PathCmd, PointF, Radii, RectF, Rgba, Scene, Shadow, Shape, Stroke, TextBand, TextLine,
    TextSpan, TextStyle, TextureId,
};
use da_ui_rendering::Texture;

pub const WIDTH: u32 = 96;
pub const HEIGHT: u32 = 64;

pub const PAPER: Rgba = Rgba::rgb(0xe8, 0xdc, 0xc0);
pub const INK: Rgba = Rgba::rgb(0x3a, 0x2a, 0x1a);
pub const RED: Rgba = Rgba::rgb(0xc0, 0x30, 0x20);
pub const BLUE: Rgba = Rgba::rgb(0x20, 0x50, 0xb0);
pub const GOLD: Rgba = Rgba::rgb(0xd8, 0xa8, 0x30);

pub fn background() -> DrawItem {
    DrawItem::FillRect {
        rect: IntRect::new(0, 0, WIDTH, HEIGHT),
        color: PAPER,
    }
}

pub fn one_part(width: u32, height: u32, items: Vec<DrawItem>) -> Scene {
    Scene {
        parts: vec![Part {
            id: PartId(1),
            bounds: IntRect::new(0, 0, width, height),
            items,
        }],
        ..Scene::new(width, height)
    }
}

pub fn small(items: Vec<DrawItem>) -> Scene {
    let mut all = vec![background()];
    all.extend(items);
    one_part(WIDTH, HEIGHT, all)
}

/// A 16 × 16 picture: each pixel has its own color, so a wrong source pixel shows.
pub fn game_picture() -> Texture {
    let mut rgba = Vec::new();
    for y in 0..16u8 {
        for x in 0..16u8 {
            rgba.extend_from_slice(&[x * 16, y * 16, (x ^ y) * 16, 255]);
        }
    }
    Texture::new(16, 16, rgba).expect("16 × 16 × 4 bytes")
}

/// An 8 × 8 picture with a clear corner and half-clear pixels.
pub fn item_picture() -> Texture {
    let mut rgba = Vec::new();
    for y in 0..8u8 {
        for x in 0..8u8 {
            let alpha = if x + y < 3 {
                0
            } else if (x + y) % 3 == 0 {
                128
            } else {
                255
            };
            rgba.extend_from_slice(&[200, x * 30, y * 30, alpha]);
        }
    }
    Texture::new(8, 8, rgba).expect("8 × 8 × 4 bytes")
}

pub fn fill(shape: Shape, color: Rgba) -> DrawItem {
    DrawItem::Fill {
        shape,
        paint: Paint::Solid(color),
    }
}

pub fn rect(x: f32, y: f32, width: f32, height: f32) -> RectF {
    RectF::new(x, y, width, height)
}

pub fn stops(colors: &[Rgba]) -> Vec<GradientStop> {
    #[expect(clippy::cast_precision_loss, reason = "a few stops")]
    let last = (colors.len() - 1) as f32;
    colors
        .iter()
        .enumerate()
        .map(|(index, color)| GradientStop {
            #[expect(clippy::cast_precision_loss, reason = "a few stops")]
            offset: index as f32 / last,
            color: *color,
        })
        .collect()
}

pub fn torn_polygon() -> Shape {
    Shape::Polygon(vec![
        PointF::new(52.0, 6.0),
        PointF::new(90.0, 4.0),
        PointF::new(86.0, 30.0),
        PointF::new(70.0, 24.0),
        PointF::new(56.0, 32.0),
    ])
}

pub fn icon_path() -> Shape {
    Shape::Path(vec![
        PathCmd::MoveTo(PointF::new(10.0, 56.0)),
        PathCmd::QuadTo {
            control: PointF::new(24.0, 30.0),
            to: PointF::new(38.0, 56.0),
        },
        PathCmd::CubicTo {
            control1: PointF::new(30.0, 62.0),
            control2: PointF::new(18.0, 62.0),
            to: PointF::new(10.0, 56.0),
        },
        PathCmd::Close,
    ])
}
pub fn fill_rect() -> Scene {
    let scene = small(vec![
        DrawItem::FillRect {
            rect: IntRect::new(8, 8, 40, 24),
            color: RED,
        },
        DrawItem::FillRect {
            rect: IntRect::new(30, 20, 50, 36),
            color: Rgba { a: 128, ..BLUE },
        },
    ]);
    scene
}

pub fn shapes() -> Scene {
    let scene = small(vec![
        fill(Shape::Rect(rect(4.5, 4.5, 20.0, 14.0)), RED),
        fill(
            Shape::RoundRect {
                rect: rect(28.0, 4.0, 22.0, 26.0),
                radii: Radii {
                    top_left: 2.0,
                    top_right: 10.0,
                    bottom_right: 40.0,
                    bottom_left: 0.0,
                },
            },
            BLUE,
        ),
        fill(Shape::Ellipse(rect(4.0, 22.0, 30.0, 18.0)), GOLD),
        fill(
            Shape::RingArc {
                center: PointF::new(66.0, 46.0),
                inner_radius: 8.0,
                outer_radius: 16.0,
                start_deg: -90.0,
                sweep_deg: 225.0,
            },
            INK,
        ),
        fill(
            Shape::RingArc {
                center: PointF::new(88.0, 54.0),
                inner_radius: 3.0,
                outer_radius: 7.0,
                start_deg: 0.0,
                sweep_deg: 360.0,
            },
            RED,
        ),
        fill(torn_polygon(), Rgba { a: 160, ..INK }),
        fill(icon_path(), BLUE),
    ]);
    scene
}

pub fn strokes() -> Scene {
    let line = Shape::Path(vec![
        PathCmd::MoveTo(PointF::new(6.0, 10.0)),
        PathCmd::LineTo(PointF::new(40.0, 30.0)),
        PathCmd::LineTo(PointF::new(6.0, 50.0)),
    ]);
    let stroke = |width, color, cap, join, dash| Stroke {
        width,
        paint: Paint::Solid(color),
        dash,
        cap,
        join,
    };
    let scene = small(vec![
        DrawItem::Stroke {
            shape: line.clone(),
            stroke: stroke(6.0, INK, LineCap::Butt, LineJoin::Miter, None),
        },
        DrawItem::Stroke {
            shape: line,
            stroke: stroke(2.0, GOLD, LineCap::Round, LineJoin::Round, None),
        },
        DrawItem::Stroke {
            shape: Shape::RoundRect {
                rect: rect(50.5, 6.5, 40.0, 24.0),
                radii: Radii::all(6.0),
            },
            stroke: stroke(
                2.0,
                RED,
                LineCap::Butt,
                LineJoin::Miter,
                Some(Dash {
                    on: 5.0,
                    off: 3.0,
                    offset: 2.0,
                }),
            ),
        },
        DrawItem::Stroke {
            shape: Shape::Ellipse(rect(52.0, 38.0, 36.0, 20.0)),
            stroke: stroke(
                3.0,
                BLUE,
                LineCap::Round,
                LineJoin::Bevel,
                Some(Dash {
                    on: 0.5,
                    off: 6.0,
                    offset: 0.0,
                }),
            ),
        },
    ]);
    scene
}

pub fn gradients() -> Scene {
    let scene = small(vec![
        DrawItem::Fill {
            shape: Shape::Rect(rect(4.0, 4.0, 88.0, 24.0)),
            paint: Paint::Linear {
                start: PointF::new(4.0, 4.0),
                end: PointF::new(92.0, 28.0),
                stops: stops(&[RED, GOLD, Rgba { a: 0, ..BLUE }]),
            },
        },
        DrawItem::Fill {
            shape: Shape::Ellipse(rect(24.0, 30.0, 48.0, 32.0)),
            paint: Paint::Radial {
                center: PointF::new(48.0, 46.0),
                radius: 24.0,
                stops: stops(&[GOLD, INK]),
            },
        },
    ]);
    scene
}

pub fn lines_and_noise() -> Scene {
    let scene = small(vec![
        DrawItem::Fill {
            shape: Shape::Rect(rect(4.0, 4.0, 40.0, 56.0)),
            paint: Paint::Lines(LinePattern {
                angle_deg: 45.0,
                period_px: 6.0,
                line_px: 2.0,
                color: INK,
                background: Some(GOLD),
            }),
        },
        DrawItem::Fill {
            shape: Shape::RoundRect {
                rect: rect(48.0, 4.0, 44.0, 26.0),
                radii: Radii::all(6.0),
            },
            paint: Paint::Lines(LinePattern {
                angle_deg: 0.0,
                period_px: 5.0,
                line_px: 1.0,
                color: BLUE,
                background: None,
            }),
        },
        DrawItem::Fill {
            shape: Shape::Rect(rect(48.0, 34.0, 44.0, 26.0)),
            paint: Paint::Noise {
                kind: NoiseKind::Leather,
                opacity: 96,
            },
        },
        DrawItem::Fill {
            shape: Shape::Rect(rect(48.0, 34.0, 10.0, 26.0)),
            paint: Paint::Noise {
                kind: NoiseKind::Leather,
                opacity: 255,
            },
        },
    ]);
    scene
}

pub fn image(
    texture: TextureId,
    source: IntRect,
    dest: IntRect,
    rotation_deg: f32,
    opacity: u8,
) -> DrawItem {
    DrawItem::Image(Image {
        texture,
        source,
        dest,
        rotation_deg,
        opacity,
    })
}

pub fn images() -> Scene {
    let game = TextureId::GameView { frame: 1 };
    let scene = small(vec![
        image(
            game,
            IntRect::new(0, 0, 16, 16),
            IntRect::new(2, 2, 32, 32),
            0.0,
            255,
        ),
        image(
            TextureId::Tiles,
            IntRect::new(0, 0, 8, 8),
            IntRect::new(38, 2, 24, 24),
            0.0,
            255,
        ),
        image(
            TextureId::Tiles,
            IntRect::new(2, 2, 4, 4),
            IntRect::new(66, 2, 12, 12),
            0.0,
            128,
        ),
        image(
            game,
            IntRect::new(4, 4, 8, 8),
            IntRect::new(8, 38, 20, 20),
            0.0,
            255,
        ),
        image(
            TextureId::Tiles,
            IntRect::new(0, 0, 8, 8),
            IntRect::new(52, 30, 32, 32),
            -3.0,
            255,
        ),
        image(
            TextureId::Art,
            IntRect::new(0, 0, 8, 8),
            IntRect::new(80, 2, 8, 8),
            0.0,
            255,
        ),
    ]);
    scene
}

pub fn text_line(origin: PointF) -> DrawItem {
    let style = TextStyle {
        family: FontFamily::Alegreya,
        weight: 400,
        size_px: 14.0,
        letter_spacing_em: 0.0,
    };
    DrawItem::Text(TextLine {
        origin,
        spans: vec![
            TextSpan {
                text: "Mapa del ".to_owned(),
                style,
                color: INK,
                band: None,
            },
            TextSpan {
                text: "TEMPLO".to_owned(),
                style: TextStyle {
                    weight: 800,
                    ..style
                },
                color: INK,
                band: Some(TextBand {
                    color: GOLD,
                    top_em: 0.7,
                    bottom_em: 1.15,
                }),
            },
        ],
        max_width: Some(88.0),
    })
}

pub fn text() -> Scene {
    let scene = small(vec![
        text_line(PointF::new(4.0, 6.0)),
        DrawItem::PushClip(Shape::Rect(rect(0.0, 34.0, 50.0, 30.0))),
        text_line(PointF::new(4.0, 36.0)),
        DrawItem::PopClip,
    ]);
    scene
}

pub fn clips() -> Scene {
    let stripes = DrawItem::Fill {
        shape: Shape::Rect(rect(0.0, 0.0, 96.0, 64.0)),
        paint: Paint::Lines(LinePattern {
            angle_deg: -30.0,
            period_px: 8.0,
            line_px: 4.0,
            color: RED,
            background: Some(BLUE),
        }),
    };
    let scene = small(vec![
        DrawItem::PushClip(Shape::Rect(rect(4.0, 4.0, 40.0, 56.0))),
        DrawItem::PushClip(Shape::Ellipse(rect(-10.0, 10.0, 50.0, 44.0))),
        stripes.clone(),
        DrawItem::PopClip,
        fill(Shape::Rect(rect(30.0, 0.0, 30.0, 8.0)), INK),
        DrawItem::PopClip,
        DrawItem::PushClip(torn_polygon()),
        stripes,
        DrawItem::PopClip,
    ]);
    scene
}
pub fn layer(opacity: u8, filter: Option<Filter>, cache: Option<CacheKey>) -> DrawItem {
    DrawItem::PushLayer(Layer {
        opacity,
        filter,
        cache,
        transform: None,
        fade: None,
    })
}

pub fn colorful() -> Vec<DrawItem> {
    vec![
        fill(Shape::Rect(rect(0.0, 0.0, 20.0, 20.0)), RED),
        fill(
            Shape::Ellipse(rect(10.0, 6.0, 20.0, 20.0)),
            Rgba { a: 200, ..BLUE },
        ),
        image(
            TextureId::GameView { frame: 1 },
            IntRect::new(0, 0, 16, 16),
            IntRect::new(2, 2, 16, 16),
            0.0,
            255,
        ),
    ]
}

pub fn moved(items: Vec<DrawItem>, dx: f32) -> Vec<DrawItem> {
    items
        .into_iter()
        .map(|item| match item {
            DrawItem::Fill {
                shape: Shape::Rect(r),
                paint,
            } => DrawItem::Fill {
                shape: Shape::Rect(RectF { x: r.x + dx, ..r }),
                paint,
            },
            DrawItem::Fill {
                shape: Shape::Ellipse(r),
                paint,
            } => DrawItem::Fill {
                shape: Shape::Ellipse(RectF { x: r.x + dx, ..r }),
                paint,
            },
            DrawItem::Image(image) => {
                #[expect(clippy::cast_possible_truncation, reason = "small whole numbers")]
                let dx = dx as i32;
                DrawItem::Image(Image {
                    dest: IntRect {
                        x: image.dest.x + dx,
                        ..image.dest
                    },
                    ..image
                })
            }
            other => other,
        })
        .collect()
}

pub fn layers() -> Scene {
    let mut items = vec![layer(128, None, None)];
    items.extend(colorful());
    items.push(DrawItem::PopLayer);
    items.push(layer(255, Some(Filter::Sepia { amount: 1.0 }), None));
    items.extend(moved(colorful(), 32.0));
    items.push(DrawItem::PopLayer);
    items.push(layer(
        200,
        Some(Filter::Sepia { amount: 0.5 }),
        Some(CacheKey(7)),
    ));
    items.extend(moved(colorful(), 64.0));
    items.push(DrawItem::PopLayer);
    let scene = small(items);
    scene
}

pub fn shadow(
    cache: u64,
    shape: Shape,
    offset: PointF,
    blur_px: f32,
    spread_px: f32,
    inset: bool,
) -> DrawItem {
    DrawItem::Shadow(Shadow {
        cache: CacheKey(cache),
        shape,
        offset,
        blur_px,
        spread_px,
        color: Rgba { a: 180, ..INK },
        inset,
    })
}

pub fn shadows() -> Scene {
    let card = Shape::RoundRect {
        rect: rect(8.0, 8.0, 30.0, 20.0),
        radii: Radii::all(4.0),
    };
    let well = Shape::Rect(rect(8.0, 38.0, 30.0, 20.0));
    let scene = small(vec![
        shadow(1, card.clone(), PointF::new(2.0, 3.0), 6.0, 0.0, false),
        fill(card, GOLD),
        fill(well.clone(), PAPER),
        shadow(2, well, PointF::new(2.0, 2.0), 4.0, 1.0, true),
        shadow(3, torn_polygon(), PointF::new(0.0, 0.0), 8.0, 2.0, false),
        fill(torn_polygon(), RED),
        shadow(
            4,
            Shape::Ellipse(rect(60.0, 40.0, 24.0, 16.0)),
            PointF::new(0.0, 0.0),
            10.0,
            3.0,
            false,
        ),
    ]);
    scene
}

pub fn rich_scene(step: u32) -> Scene {
    let (width, height) = (160u32, 120u32);
    let step_f = f32::from(u16::try_from(step).expect("small"));
    let hud = |id, bounds: IntRect, color| Part {
        id: PartId(id),
        bounds,
        items: vec![
            shadow(
                u64::from(id),
                Shape::RoundRect {
                    rect: rect(
                        bounds.x as f32 + 6.0,
                        bounds.y as f32 + 6.0,
                        bounds.width as f32 - 12.0,
                        bounds.height as f32 - 12.0,
                    ),
                    radii: Radii::all(5.5),
                },
                PointF::new(1.5, 2.5),
                6.0,
                0.0,
                false,
            ),
            DrawItem::Fill {
                shape: Shape::RoundRect {
                    rect: rect(
                        bounds.x as f32 + 6.0,
                        bounds.y as f32 + 6.0,
                        bounds.width as f32 - 12.0,
                        bounds.height as f32 - 12.0,
                    ),
                    radii: Radii::all(5.5),
                },
                paint: Paint::Linear {
                    start: PointF::new(bounds.x as f32, bounds.y as f32),
                    end: PointF::new(bounds.x as f32, (bounds.y as f32) + bounds.height as f32),
                    stops: stops(&[color, INK]),
                },
            },
        ],
    };
    let mut view_items = vec![image(
        TextureId::GameView {
            frame: u64::from(step),
        },
        IntRect::new(0, 0, 16, 16),
        IntRect::new(40, 20, 64, 64),
        0.0,
        255,
    )];
    view_items.push(layer(
        200,
        Some(Filter::Sepia { amount: 1.0 }),
        Some(CacheKey(100)),
    ));
    view_items.push(DrawItem::Fill {
        shape: Shape::RingArc {
            center: PointF::new(72.0, 52.0),
            inner_radius: 24.0,
            outer_radius: 40.0,
            start_deg: 0.0,
            sweep_deg: 360.0,
        },
        paint: Paint::Lines(LinePattern {
            angle_deg: 45.0,
            period_px: 4.0,
            line_px: 1.5,
            color: INK,
            background: Some(PAPER),
        }),
    });
    view_items.push(DrawItem::PopLayer);
    Scene {
        parts: vec![
            Part {
                id: PartId(1),
                bounds: IntRect::new(0, 0, width, height),
                items: vec![DrawItem::Fill {
                    shape: Shape::Rect(rect(0.0, 0.0, 160.0, 120.0)),
                    paint: Paint::Radial {
                        center: PointF::new(80.0, 60.0),
                        radius: 100.0,
                        stops: stops(&[PAPER, GOLD]),
                    },
                }],
            },
            Part {
                id: PartId(2),
                bounds: IntRect::new(30, 10, 84, 84),
                items: view_items,
            },
            hud(
                3,
                IntRect::new(i32::try_from(step * 20).expect("small"), 90, 50, 30),
                RED,
            ),
            hud(4, IntRect::new(110, 0, 50, 40), BLUE),
            Part {
                id: PartId(5),
                bounds: IntRect::new(100, 60, 60, 30),
                items: vec![
                    DrawItem::PushClip(Shape::Ellipse(rect(100.0, 60.0, 60.0, 30.0))),
                    DrawItem::Stroke {
                        shape: Shape::Polygon(vec![
                            PointF::new(102.0 + step_f, 62.0),
                            PointF::new(158.0, 70.0),
                            PointF::new(120.0, 88.0),
                        ]),
                        stroke: Stroke {
                            dash: Some(Dash {
                                on: 4.0,
                                off: 2.0,
                                offset: 0.0,
                            }),
                            ..Stroke::new(2.0, Paint::Solid(RED))
                        },
                    },
                    DrawItem::PopClip,
                ],
            },
        ],
        ..Scene::new(width, height)
    }
}

/// The scene of the 9 × 9 rule test: the game view with a shadow, a sepia layer, fog on the
/// edges and a gold frame.
pub fn game_view_scene(width: u32, height: u32, view: IntRect, source: IntRect) -> Scene {
    let mut items = vec![
        DrawItem::FillRect {
            rect: IntRect::new(0, 0, width, height),
            color: PAPER,
        },
        shadow(
            1,
            Shape::Rect(view.into()),
            PointF::new(0.0, 0.0),
            24.0,
            6.0,
            false,
        ),
        image(TextureId::GameView { frame: 1 }, source, view, 0.0, 255),
        DrawItem::PushLayer(Layer {
            opacity: 230,
            filter: Some(Filter::Sepia { amount: 0.6 }),
            cache: None,
            transform: None,
            fade: None,
        }),
        DrawItem::PushClip(Shape::Rect(view.into())),
    ];
    // Fog: a frame of image and gradient on the view edges, outside the clear 9 × 9 tiles.
    let fog = |x: f32, y: f32, w: f32, h: f32| DrawItem::Fill {
        shape: Shape::Rect(rect(x, y, w, h)),
        paint: Paint::Radial {
            center: view.center(),
            radius: 90.0,
            stops: stops(&[Rgba { a: 0, ..INK }, INK]),
        },
    };
    items.extend([
        fog(36.0, 24.0, 128.0, 8.0),
        fog(36.0, 128.0, 128.0, 8.0),
        fog(36.0, 32.0, 8.0, 96.0),
        fog(156.0, 32.0, 8.0, 96.0),
        DrawItem::PopClip,
        DrawItem::PopLayer,
    ]);
    items.push(DrawItem::Stroke {
        shape: Shape::RoundRect {
            rect: RectF::from(view),
            radii: Radii::all(2.0),
        },
        stroke: Stroke::new(1.0, Paint::Solid(GOLD)),
    });
    one_part(width, height, items)
}

/// The item picture, straight and turned, each with the shadow of its alpha under it.
pub fn image_shadows() -> Scene {
    let picture = |dest: IntRect, rotation_deg: f32, opacity: u8| Image {
        texture: TextureId::Tiles,
        source: IntRect::new(0, 0, 8, 8),
        dest,
        rotation_deg,
        opacity,
    };
    let shadowed = |cache: u64, image: Image, offset: PointF, blur_px: f32| {
        [
            DrawItem::ImageShadow(ImageShadow {
                cache: CacheKey(cache),
                image,
                offset,
                blur_px,
                color: Rgba { a: 200, ..INK },
            }),
            DrawItem::Image(image),
        ]
    };
    let mut items = Vec::new();
    items.extend(shadowed(
        11,
        picture(IntRect::new(6, 6, 32, 32), 0.0, 255),
        PointF::new(0.0, 4.0),
        6.0,
    ));
    items.extend(shadowed(
        12,
        picture(IntRect::new(50, 10, 32, 32), -8.0, 255),
        PointF::new(2.0, 3.0),
        12.0,
    ));
    items.extend(shadowed(
        13,
        picture(IntRect::new(20, 40, 16, 16), 0.0, 128),
        PointF::new(3.0, 0.0),
        0.0,
    ));
    small(items)
}

/// Layers that turn: 90° around the center of the first group, −8° around the second; the
/// text turns as well.
pub fn turned_layers() -> Scene {
    let turned = |degrees: f32, center: PointF| {
        DrawItem::PushLayer(Layer {
            opacity: 255,
            filter: None,
            cache: None,
            transform: Some(LayerTransform {
                center,
                degrees,
                ..LayerTransform::NONE
            }),
            fade: None,
        })
    };
    let mut items = vec![turned(90.0, PointF::new(16.0, 16.0))];
    items.extend(colorful());
    items.push(DrawItem::PopLayer);
    items.push(turned(-8.0, PointF::new(64.0, 32.0)));
    items.extend(moved(colorful(), 44.0));
    items.push(text_line(PointF::new(44.0, 30.0)));
    items.push(DrawItem::PopLayer);
    small(items)
}

/// The size of the scene of [`small_part`]: its items cover less than half of it.
pub const SMALL_PART_SCENE: (u32, u32) = (WIDTH * 2, HEIGHT * 2);

/// Paper, and a part with `bounds` that holds a path clip, a picture, a shadow and text,
/// `dx` px to the right; with `lift`, in a layer that moves them `lift` px to the right.
pub fn small_part(bounds: IntRect, dx: i16, lift: Option<f32>) -> Scene {
    let (x, column) = (f32::from(dx), i32::from(dx));
    let mut items = Vec::new();
    if let Some(lift) = lift {
        items.push(DrawItem::PushLayer(Layer {
            opacity: 255,
            filter: None,
            cache: None,
            transform: Some(LayerTransform {
                center: PointF::new(48.0, 32.0),
                offset: PointF::new(lift, 0.0),
                ..LayerTransform::NONE
            }),
            fade: None,
        }));
    }
    items.extend([
        DrawItem::PushClip(Shape::Ellipse(rect(18.0 + x, 8.0, 40.0, 40.0))),
        fill(Shape::Rect(rect(10.0 + x, 4.0, 60.0, 50.0)), BLUE),
        DrawItem::PopClip,
        image(
            TextureId::GameView { frame: 1 },
            IntRect::new(0, 0, 16, 16),
            IntRect::new(24 + column, 30, 16, 16),
            0.0,
            255,
        ),
        shadow(
            11,
            Shape::Rect(rect(44.0 + x, 12.0, 14.0, 10.0)),
            PointF::new(2.0, 2.0),
            3.0,
            0.0,
            false,
        ),
        fill(Shape::Rect(rect(44.0 + x, 12.0, 14.0, 10.0)), GOLD),
        text_line(PointF::new(14.0 + x, 58.0)),
    ]);
    if lift.is_some() {
        items.push(DrawItem::PopLayer);
    }
    Scene {
        parts: vec![
            Part {
                id: PartId(1),
                bounds: IntRect::new(0, 0, WIDTH, HEIGHT),
                items: vec![background()],
            },
            Part {
                id: PartId(2),
                bounds,
                items,
            },
        ],
        ..Scene::new(SMALL_PART_SCENE.0, SMALL_PART_SCENE.1)
    }
}

/// A 10 × 10 red square in a layer that grows twice around the center of the square and moves
/// 10 px to the right: the square covers 25..45 across and 15..35 down.
pub fn lifted_layer() -> Scene {
    small(vec![
        DrawItem::PushLayer(Layer {
            opacity: 255,
            filter: None,
            cache: None,
            transform: Some(LayerTransform {
                center: PointF::new(25.0, 25.0),
                scale: 2.0,
                offset: PointF::new(10.0, 0.0),
                ..LayerTransform::NONE
            }),
            fade: None,
        }),
        fill(Shape::Rect(rect(20.0, 20.0, 10.0, 10.0)), RED),
        DrawItem::PopLayer,
    ])
}

/// Pixels of [`lifted_layer`] and whether each is red.
pub const LIFTED_PIXELS: [(u32, u32, bool); 6] = [
    (27, 17, true),
    (43, 33, true),
    (35, 25, true),
    (22, 25, false),
    (46, 25, false),
    (35, 37, false),
];

/// Thin bars of four colors under a backdrop with a blur of `sigma` over most of the
/// scene: the large blurs of the journal and the dialogs (10 CSS px at a scale of 1.5 to 3).
pub fn wide_backdrop(sigma: f32) -> Scene {
    backdrop_over(sigma, IntRect::new(40, 30, 400, 260))
}

/// As [`wide_backdrop`], with the backdrop over all the scene (a dialog over the game).
pub fn full_backdrop(sigma: f32) -> Scene {
    backdrop_over(sigma, IntRect::new(0, 0, 480, 320))
}

fn backdrop_over(sigma: f32, backdrop: IntRect) -> Scene {
    let (width, height) = (480, 320);
    let colors = [RED, BLUE, GOLD, INK];
    let mut items = vec![DrawItem::FillRect {
        rect: IntRect::new(0, 0, width, height),
        color: PAPER,
    }];
    for (bar, &color) in (0..60).zip(colors.iter().cycle()) {
        items.push(DrawItem::FillRect {
            rect: IntRect::new(bar * 8, 20 + bar % 5 * 6, 3, 260),
            color,
        });
    }
    items.push(fill(Shape::Rect(rect(200.0, 140.0, 40.0, 40.0)), RED));
    Scene {
        parts: vec![
            Part {
                id: PartId(1),
                bounds: IntRect::new(0, 0, width, height),
                items,
            },
            Part {
                id: PartId(2),
                bounds: IntRect::new(0, 0, width, height),
                items: vec![DrawItem::Backdrop(Backdrop {
                    rect: backdrop,
                    sigma,
                    tint: Rgba {
                        r: 10,
                        g: 8,
                        b: 6,
                        a: 115,
                    },
                })],
            },
        ],
        ..Scene::new(width, height)
    }
}

/// Colored bars, a square that moves with `step`, and over them a backdrop (blur and tint)
/// with a panel in a second part.
pub fn backdrop(step: u32) -> Scene {
    let (width, height) = (160, 120);
    let colors = [RED, BLUE, GOLD, INK];
    let mut items = vec![DrawItem::FillRect {
        rect: IntRect::new(0, 0, width, height),
        color: PAPER,
    }];
    for (bar, &color) in (0..20).zip(colors.iter().cycle()) {
        items.push(DrawItem::FillRect {
            rect: IntRect::new(bar * 8, 10 + bar % 3 * 4, 4, 90),
            color,
        });
    }
    items.push(fill(
        Shape::Rect(rect(14.0 + 6.0 * step as f32, 60.0, 12.0, 12.0)),
        RED,
    ));
    Scene {
        parts: vec![
            Part {
                id: PartId(1),
                bounds: IntRect::new(0, 0, width, height),
                items,
            },
            Part {
                id: PartId(2),
                bounds: IntRect::new(0, 0, width, height),
                items: vec![
                    DrawItem::Backdrop(Backdrop {
                        rect: IntRect::new(30, 20, 100, 80),
                        sigma: 4.0,
                        tint: Rgba {
                            r: 10,
                            g: 8,
                            b: 6,
                            a: 115,
                        },
                    }),
                    fill(Shape::Rect(rect(55.0, 45.0, 50.0, 30.0)), INK),
                ],
            },
        ],
        ..Scene::new(width, height)
    }
}

/// Colored bars in a layer that fades out at the top and the bottom of a band, over paper; a
/// second layer fades with a hard top edge and is turned.
pub fn faded_layer() -> Scene {
    let (width, height) = (160, 120);
    let colors = [RED, BLUE, GOLD, INK];
    let mut bars = vec![DrawItem::PushLayer(Layer {
        opacity: 230,
        filter: None,
        cache: None,
        transform: None,
        fade: Some(Fade {
            top: 12.0,
            bottom: 100.0,
            top_band: 20.0,
            bottom_band: 30.5,
        }),
    })];
    for (bar, &color) in (0..20).zip(colors.iter().cycle()) {
        bars.push(DrawItem::FillRect {
            rect: IntRect::new(bar * 8, 0, 6, height),
            color,
        });
    }
    bars.push(DrawItem::PopLayer);
    bars.push(DrawItem::PushLayer(Layer {
        opacity: 255,
        filter: None,
        cache: None,
        transform: Some(LayerTransform {
            center: PointF::new(80.0, 60.0),
            degrees: 10.0,
            ..LayerTransform::NONE
        }),
        fade: Some(Fade {
            top: 40.0,
            bottom: 90.0,
            top_band: 0.0,
            bottom_band: 25.0,
        }),
    }));
    bars.push(fill(Shape::Rect(rect(50.0, 30.0, 60.0, 70.0)), RED));
    bars.push(DrawItem::PopLayer);
    Scene {
        parts: vec![
            Part {
                id: PartId(1),
                bounds: IntRect::new(0, 0, width, height),
                items: vec![DrawItem::FillRect {
                    rect: IntRect::new(0, 0, width, height),
                    color: PAPER,
                }],
            },
            Part {
                id: PartId(2),
                bounds: IntRect::new(0, 0, width, height),
                items: bars,
            },
        ],
        ..Scene::new(width, height)
    }
}
