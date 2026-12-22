//! Golden pictures of the CPU back end, the 9 × 9 rule and the dirty-rect rule.
//!
//! Write the golden files again with `DA_UI_GOLDEN_BLESS=1 cargo test -p da-ui-rendering --test cpu`.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    reason = "the test scenes use small whole numbers"
)]

mod common;
mod scenes;

use std::rc::Rc;
use std::time::Instant;

use common::check_golden;
use da_ui_model::{
    CacheKey, Damage, Dash, DrawItem, Filter, FontFamily, GradientStop, Image, IntRect, Layer,
    LineCap, LineJoin, LinePattern, NoiseKind, Paint, Part, PartId, PathCmd, PointF, Radii, RectF,
    Rgba, Scene, Shadow, Shape, Stroke, TextBand, TextLine, TextSpan, TextStyle, TextureId,
};
use da_ui_rendering::{CpuRenderer, Renderer, Text, Texture};
use tiny_skia::Pixmap;

const WIDTH: u32 = 96;
const HEIGHT: u32 = 64;

const PAPER: Rgba = Rgba::rgb(0xe8, 0xdc, 0xc0);
const INK: Rgba = Rgba::rgb(0x3a, 0x2a, 0x1a);
const RED: Rgba = Rgba::rgb(0xc0, 0x30, 0x20);
const BLUE: Rgba = Rgba::rgb(0x20, 0x50, 0xb0);
const GOLD: Rgba = Rgba::rgb(0xd8, 0xa8, 0x30);

fn background() -> DrawItem {
    DrawItem::FillRect {
        rect: IntRect::new(0, 0, WIDTH, HEIGHT),
        color: PAPER,
    }
}

fn one_part(width: u32, height: u32, items: Vec<DrawItem>) -> Scene {
    Scene {
        parts: vec![Part {
            id: PartId(1),
            bounds: IntRect::new(0, 0, width, height),
            items,
        }],
        ..Scene::new(width, height)
    }
}

fn small(items: Vec<DrawItem>) -> Scene {
    let mut all = vec![background()];
    all.extend(items);
    one_part(WIDTH, HEIGHT, all)
}

/// A 16 × 16 picture: each pixel has its own color, so a wrong source pixel shows.
fn game_picture() -> Texture {
    let mut rgba = Vec::new();
    for y in 0..16u8 {
        for x in 0..16u8 {
            rgba.extend_from_slice(&[x * 16, y * 16, (x ^ y) * 16, 255]);
        }
    }
    Texture::new(16, 16, rgba).expect("16 × 16 × 4 bytes")
}

/// An 8 × 8 picture with a clear corner and half-clear pixels.
fn item_picture() -> Texture {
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

fn renderer() -> CpuRenderer {
    let mut renderer = CpuRenderer::new();
    renderer.set_texture(TextureId::GameView { frame: 1 }, game_picture());
    renderer.set_texture(TextureId::Tiles, item_picture());
    renderer
}

fn render(scene: &Scene) -> Pixmap {
    render_with(&mut renderer(), scene)
}

fn render_with(renderer: &mut CpuRenderer, scene: &Scene) -> Pixmap {
    renderer
        .render(scene, &Damage::full(scene.width, scene.height))
        .expect("the scene is valid");
    renderer.frame().expect("a frame was drawn").clone()
}

fn fill(shape: Shape, color: Rgba) -> DrawItem {
    DrawItem::Fill {
        shape,
        paint: Paint::Solid(color),
    }
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> RectF {
    RectF::new(x, y, width, height)
}

fn stops(colors: &[Rgba]) -> Vec<GradientStop> {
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

fn torn_polygon() -> Shape {
    Shape::Polygon(vec![
        PointF::new(52.0, 6.0),
        PointF::new(90.0, 4.0),
        PointF::new(86.0, 30.0),
        PointF::new(70.0, 24.0),
        PointF::new(56.0, 32.0),
    ])
}

fn icon_path() -> Shape {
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

#[test]
fn golden_fill_rect() {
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
    check_golden("cpu_fill_rect", &render(&scene));
}

#[test]
fn golden_shapes() {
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
    check_golden("cpu_shapes", &render(&scene));
}

#[test]
fn golden_strokes() {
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
    check_golden("cpu_strokes", &render(&scene));
}

#[test]
fn golden_gradients() {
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
    check_golden("cpu_gradients", &render(&scene));
}

#[test]
fn golden_lines_and_noise() {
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
    check_golden("cpu_lines_noise", &render(&scene));
}

fn image(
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

#[test]
fn golden_images() {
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
    check_golden("cpu_images", &render(&scene));
}

fn text_line(origin: PointF) -> DrawItem {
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

#[test]
fn golden_text() {
    let mut renderer = renderer();
    renderer.set_text(Rc::new(Text::new()));
    let scene = small(vec![
        text_line(PointF::new(4.0, 6.0)),
        DrawItem::PushClip(Shape::Rect(rect(0.0, 34.0, 50.0, 30.0))),
        text_line(PointF::new(4.0, 36.0)),
        DrawItem::PopClip,
    ]);
    check_golden("cpu_text", &render_with(&mut renderer, &scene));
}

#[test]
fn golden_clips() {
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
    check_golden("cpu_clips", &render(&scene));
}

fn layer(opacity: u8, filter: Option<Filter>, cache: Option<CacheKey>) -> DrawItem {
    DrawItem::PushLayer(Layer {
        opacity,
        filter,
        cache,
        transform: None,
        fade: None,
    })
}

fn colorful() -> Vec<DrawItem> {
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

fn moved(items: Vec<DrawItem>, dx: f32) -> Vec<DrawItem> {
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

#[test]
fn golden_layers() {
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
    let mut renderer = renderer();
    let first = render_with(&mut renderer, &scene);
    check_golden("cpu_layers", &first);
    let again = render_with(&mut renderer, &scene);
    assert_eq!(
        first.data(),
        again.data(),
        "a cached layer draws the same pixels"
    );
}

#[test]
fn sepia_uses_the_css_matrix() {
    let scene = one_part(
        2,
        1,
        vec![
            layer(255, Some(Filter::Sepia { amount: 1.0 }), None),
            DrawItem::FillRect {
                rect: IntRect::new(0, 0, 1, 1),
                color: Rgba::rgb(100, 100, 100),
            },
            DrawItem::FillRect {
                rect: IntRect::new(1, 0, 1, 1),
                color: Rgba::rgb(255, 255, 255),
            },
            DrawItem::PopLayer,
        ],
    );
    let pixels = render(&scene);
    // 100 × (0.393 + 0.769 + 0.189), 100 × (0.349 + 0.686 + 0.168), 100 × (0.272 + 0.534 + 0.131).
    assert_eq!(&pixels.data()[..4], &[135, 120, 94, 255]);
    assert_eq!(&pixels.data()[4..], &[255, 255, 239, 255]);
}

fn shadow(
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

#[test]
fn golden_shadows() {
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
    check_golden("cpu_shadows", &render(&scene));
}

/// A layer grows and moves around its center when it blends (the focus lift of tvOS).
#[test]
fn a_lifted_layer_grows_and_moves_around_its_center() {
    let pixmap = render(&scenes::lifted_layer());
    for (x, y, red) in scenes::LIFTED_PIXELS {
        let pixel = pixmap.pixel(x, y).expect("in the frame");
        let is_red = (pixel.red(), pixel.green(), pixel.blue())
            == (scenes::RED.r, scenes::RED.g, scenes::RED.b);
        assert_eq!(is_red, red, "pixel {x}, {y}: {pixel:?}");
    }
}

/// A48, A54: a layer turns as one picture when it blends.
#[test]
fn golden_turned_layers() {
    check_golden("cpu_turned_layers", &render(&scenes::turned_layers()));
}

/// A15: the shadow of the alpha of a picture follows its outline, also turned.
#[test]
fn golden_image_shadows() {
    check_golden("cpu_image_shadows", &render(&scenes::image_shadows()));
}

/// The 9 × 9 rule: the clear view pixels are the game picture scaled with nearest, with no
/// change from the effects around the view.
#[test]
fn the_game_view_pixels_equal_the_picture_at_the_integer_scale() {
    let (width, height) = (200u32, 160u32);
    let view = IntRect::new(36, 24, 128, 112);
    let scale = 8;
    let source = IntRect::new(0, 2, 16, 14);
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
    let pixels = render(&one_part(width, height, items));
    let picture = game_picture();
    let clear = IntRect::new(view.x + 8, view.y + 8, 112, 96);
    let mut checked = 0;
    for y in clear.y..clear.y + 96 {
        for x in clear.x..clear.x + 112 {
            let (u, v) = (
                usize::try_from((x - view.x) / scale + source.x).expect("positive"),
                usize::try_from((y - view.y) / scale + source.y).expect("positive"),
            );
            let expected = &picture.rgba[(v * 16 + u) * 4..(v * 16 + u) * 4 + 4];
            let at = (usize::try_from(y).expect("positive") * width as usize
                + usize::try_from(x).expect("positive"))
                * 4;
            assert_eq!(&pixels.data()[at..at + 4], expected, "pixel {x}, {y}");
            checked += 1;
        }
    }
    assert_eq!(checked, 112 * 96);
}

#[expect(clippy::too_many_lines, reason = "one scene with all item kinds")]
fn rich_scene(step: u32) -> Scene {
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

/// Drawing only the damage of a new scene gives the pixels of a full redraw.
#[test]
fn a_dirty_rect_draw_equals_a_full_draw() {
    let before = rich_scene(1);
    let after = rich_scene(2);
    let damage = after.damage_since(&before);
    assert!(!damage.is_empty());
    let full_rect = IntRect::new(0, 0, after.width, after.height);
    assert!(damage.rects().iter().all(|rect| *rect != full_rect));

    let mut partial = renderer();
    render_with(&mut partial, &before);
    let drawn = partial.render(&after, &damage).expect("valid");
    assert_eq!(drawn, damage);
    let mut fresh = renderer();
    let full = render_with(&mut fresh, &after);
    let partial = partial.frame().expect("drawn");
    let differences = full
        .pixels()
        .iter()
        .zip(partial.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(differences, 0);
    check_golden("cpu_rich_scene", &full);
}

/// The backdrop blurs the bars under it; a change near it (the square moves under its edge)
/// draws the blurred pixels again, as a full draw does.
#[test]
fn a_backdrop_blurs_and_a_dirty_rect_under_it_equals_a_full_draw() {
    let before = scenes::backdrop(1);
    let after = scenes::backdrop(2);
    let damage = after.damage_since(&before);
    assert!(!damage.is_empty());
    let mut partial = renderer();
    render_with(&mut partial, &before);
    partial.render(&after, &damage).expect("valid");
    let full = render(&after);
    let partial = partial.frame().expect("drawn");
    let differences = full
        .pixels()
        .iter()
        .zip(partial.pixels())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(differences, 0);
    check_golden("cpu_backdrop", &full);
}

#[test]
fn the_first_frame_and_a_new_size_draw_all() {
    let scene = rich_scene(1);
    let mut renderer = renderer();
    let drawn = renderer.render(&scene, &Damage::default()).expect("valid");
    assert_eq!(drawn, Damage::full(scene.width, scene.height));
    let drawn = renderer.render(&scene, &Damage::default()).expect("valid");
    assert!(drawn.is_empty());
    let bigger = Scene {
        width: 200,
        ..scene
    };
    let drawn = renderer.render(&bigger, &Damage::default()).expect("valid");
    assert_eq!(drawn, Damage::full(200, scene.height));
}

/// A large scene for the timing: run with
/// `cargo test --release -p da-ui-rendering --test cpu -- --ignored --nocapture`.
fn desktop_scene(width: u32, height: u32) -> Scene {
    let mut parts = vec![Part {
        id: PartId(0),
        bounds: IntRect::new(0, 0, width, height),
        items: vec![
            DrawItem::Fill {
                shape: Shape::Rect(rect(0.0, 0.0, width as f32, height as f32)),
                paint: Paint::Radial {
                    center: PointF::new(width as f32 / 2.0, height as f32 / 2.0),
                    radius: width as f32 / 2.0,
                    stops: stops(&[PAPER, GOLD, INK]),
                },
            },
            DrawItem::Fill {
                shape: Shape::Rect(rect(0.0, 0.0, width as f32, height as f32)),
                paint: Paint::Noise {
                    kind: NoiseKind::Leather,
                    opacity: 40,
                },
            },
        ],
    }];
    let view = IntRect::new(288, 90, 864, 720);
    parts.push(Part {
        id: PartId(1),
        bounds: IntRect::new(view.x - 40, view.y - 40, view.width + 80, view.height + 80),
        items: vec![
            shadow(
                1,
                Shape::Rect(view.into()),
                PointF::new(0.0, 6.0),
                30.0,
                4.0,
                false,
            ),
            image(
                TextureId::GameView { frame: 1 },
                IntRect::new(0, 0, 16, 16),
                IntRect::new(view.x, view.y, 864, 720),
                0.0,
                255,
            ),
            layer(255, Some(Filter::Sepia { amount: 1.0 }), None),
            DrawItem::Fill {
                shape: Shape::RingArc {
                    center: view.center(),
                    inner_radius: 300.0,
                    outer_radius: 560.0,
                    start_deg: 0.0,
                    sweep_deg: 360.0,
                },
                paint: Paint::Radial {
                    center: view.center(),
                    radius: 560.0,
                    stops: stops(&[Rgba { a: 0, ..INK }, INK]),
                },
            },
            DrawItem::PopLayer,
        ],
    });
    for index in 0..8u32 {
        let y = 40 + index * 100;
        let card = Shape::RoundRect {
            rect: rect(1180.0, y as f32, 220.0, 80.0),
            radii: Radii::all(10.0),
        };
        parts.push(Part {
            id: PartId(10 + index),
            bounds: IntRect::new(1160, y as i32 - 20, 260, 120),
            items: vec![
                shadow(10, card.clone(), PointF::new(0.0, 4.0), 12.0, 0.0, false),
                DrawItem::Fill {
                    shape: card.clone(),
                    paint: Paint::Linear {
                        start: PointF::new(0.0, y as f32),
                        end: PointF::new(0.0, y as f32 + 80.0),
                        stops: stops(&[PAPER, GOLD]),
                    },
                },
                DrawItem::Stroke {
                    shape: card,
                    stroke: Stroke::new(2.0, Paint::Solid(INK)),
                },
                image(
                    TextureId::Tiles,
                    IntRect::new(0, 0, 8, 8),
                    IntRect::new(1196, y as i32 + 8, 64, 64),
                    0.0,
                    255,
                ),
            ],
        });
    }
    Scene {
        parts,
        ..Scene::new(width, height)
    }
}

#[test]
#[ignore = "timing; run in release with --ignored --nocapture"]
fn timing_of_a_full_frame_and_a_dirty_rect() {
    let scene = desktop_scene(1440, 900);
    let mut renderer = renderer();
    render_with(&mut renderer, &scene);
    let runs = 20u32;
    let start = Instant::now();
    for _ in 0..runs {
        renderer
            .render(&scene, &Damage::full(1440, 900))
            .expect("valid");
    }
    let full = start.elapsed() / runs;
    let mut dirty = Damage::default();
    dirty.add(IntRect::new(520, 300, 400, 300));
    let start = Instant::now();
    for _ in 0..runs {
        renderer.render(&scene, &dirty).expect("valid");
    }
    let partial = start.elapsed() / runs;
    println!("full 1440 × 900 frame: {full:?}; 400 × 300 dirty rect: {partial:?}");
}
