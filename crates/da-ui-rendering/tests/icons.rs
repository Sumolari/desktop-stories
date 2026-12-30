//! Tests of the input symbols (`da_ui_rendering::icons`): sizes, items inside their rect,
//! and golden pictures of the CPU back end (`tests/golden/icons-*.png`) for the key caps,
//! each pad family and the pointer symbols.

mod common;

use std::rc::Rc;

use da_input::Control;
use da_ui_model::input::gamepad_ids::{PadFamily, RemoteKind};
use da_ui_model::input::symbols::{
    KeyCap, MacIcon, MouseSymbol, PadGlyph, RemotePart, gamepad_glyph,
};
use da_ui_model::{
    Damage, DrawItem, IntRect, Part, PartId, PathCmd, PointF, RectF, Rgba, Scene, Shape,
};
use da_ui_rendering::icons::{Drawn, Icon, IconText, TapSurface, WalkQuarters};
use da_ui_rendering::{CpuRenderer, Renderer, Text};
use tiny_skia::Pixmap;

const PANEL: Rgba = Rgba::rgb(0x22, 0x1c, 0x16);
/// The space round and between the icons of a sheet, in CSS px.
const GAP: f32 = 8.0;
/// The face size of the gamepad glyphs in the JS UI.
const PAD_SIZE: f32 = 26.0;

const PAD_SYMBOLS: [&str; 15] = [
    "gamepad/south",
    "gamepad/east",
    "gamepad/west",
    "gamepad/north",
    "gamepad/left-shoulder",
    "gamepad/right-shoulder",
    "gamepad/left-trigger",
    "gamepad/right-trigger",
    "gamepad/back",
    "gamepad/start",
    "gamepad/dpad-up",
    "stick/left/up",
    "stick/right/up",
    "gamepad/left-stick",
    "gamepad/guide",
];

fn pad_icons(family: PadFamily) -> Vec<Icon> {
    PAD_SYMBOLS
        .iter()
        .map(|symbol| {
            let control = Control::from_symbol(symbol).expect("a symbol of the core");
            let glyph = gamepad_glyph(control, family).expect("a gamepad control");
            Icon::Pad {
                glyph,
                size: PAD_SIZE,
            }
        })
        .collect()
}

/// All parts of both Siri Remotes: the 2nd generation, then the 1st.
fn remote_icons() -> Vec<Icon> {
    [RemoteKind::Clickpad, RemoteKind::Touch]
        .into_iter()
        .flat_map(|kind| {
            [
                RemotePart::Directions,
                RemotePart::Press,
                RemotePart::Back,
                RemotePart::PlayPause,
            ]
            .map(|part| Icon::Pad {
                glyph: PadGlyph::Remote { kind, part },
                size: PAD_SIZE,
            })
        })
        .collect()
}

fn key_icons() -> Vec<Icon> {
    let mut icons: Vec<Icon> = [
        "W",
        "Esc",
        "Enter",
        "Shift",
        "Space",
        "Backspace",
        "1",
        "←",
        "F8",
    ]
    .iter()
    .map(|text| Icon::KeyCap(KeyCap::of(text)))
    .collect();
    icons.extend(
        [
            MacIcon::Escape,
            MacIcon::Return,
            MacIcon::Shift,
            MacIcon::Control,
            MacIcon::Option,
            MacIcon::Command,
            MacIcon::Tab,
            MacIcon::Backspace,
        ]
        .map(|icon| Icon::KeyCap(KeyCap::Icon(icon))),
    );
    icons
}

fn pointer_icons() -> Vec<Icon> {
    vec![
        Icon::Mouse(MouseSymbol::Left),
        Icon::Mouse(MouseSymbol::Right),
        Icon::Mouse(MouseSymbol::Wheel),
        Icon::Tap {
            height: 26.0,
            surface: TapSurface::Dark,
        },
        Icon::Tap {
            height: 26.0,
            surface: TapSurface::Paper,
        },
        Icon::WalkPad {
            size: 120.0,
            held: WalkQuarters::default(),
            knob: [0.0; 2],
        },
        Icon::WalkPad {
            size: 120.0,
            held: WalkQuarters {
                up: true,
                right: true,
                ..WalkQuarters::default()
            },
            knob: [0.0; 2],
        },
        // The stick moved right and a little down, as a finger moves it.
        Icon::WalkPad {
            size: 120.0,
            held: WalkQuarters {
                right: true,
                ..WalkQuarters::default()
            },
            knob: [30.0, 8.0],
        },
        Icon::NoEntry { side: 28.0 },
    ]
}

/// The icons in one row on a dark panel, each in a box of its own size.
fn sheet(icons: &[Icon], scale: f32, text: &IconText<'_>) -> (Scene, Vec<Drawn>) {
    let gap = GAP * scale;
    let mut x = gap;
    let mut drawn = Vec::new();
    let mut height: f32 = 0.0;
    for icon in icons {
        let (width, icon_height) = icon.size(scale, text);
        let one = icon.draw(RectF::new(x, gap, width, icon_height), scale, text);
        height = height.max(one.ink.y + one.ink.height);
        x += width + gap;
        drawn.push(one);
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the sheets are small"
    )]
    let (width, height) = (x.ceil() as u32, (height + gap).ceil() as u32);
    let mut items = vec![DrawItem::FillRect {
        rect: IntRect::new(0, 0, width, height),
        color: PANEL,
    }];
    items.extend(drawn.iter().flat_map(|one| one.items.iter().cloned()));
    let scene = Scene {
        width,
        height,
        parts: vec![Part {
            id: PartId(1),
            bounds: IntRect::new(0, 0, width, height),
            items,
        }],
    };
    (scene, drawn)
}

fn render(scene: &Scene, text: &Rc<Text>) -> Pixmap {
    let mut renderer = CpuRenderer::new();
    renderer.set_text(Rc::clone(text));
    renderer
        .render(scene, &Damage::full(scene.width, scene.height))
        .expect("the CPU back end draws the sheet");
    renderer.frame().expect("a frame").clone()
}

fn golden(name: &str, icons: &[Icon], scale: f32) {
    let text = Rc::new(Text::new());
    let services = IconText::new(&text);
    let (scene, _) = sheet(icons, scale, &services);
    common::check_golden(name, &render(&scene, &text));
}

fn points(shape: &Shape) -> Vec<PointF> {
    let corners = |r: &RectF| {
        vec![
            PointF::new(r.x, r.y),
            PointF::new(r.x + r.width, r.y + r.height),
        ]
    };
    match shape {
        Shape::Rect(rect) | Shape::Ellipse(rect) | Shape::RoundRect { rect, .. } => corners(rect),
        Shape::RingArc {
            center,
            outer_radius,
            ..
        } => corners(&RectF::new(
            center.x - outer_radius,
            center.y - outer_radius,
            2.0 * outer_radius,
            2.0 * outer_radius,
        )),
        Shape::Polygon(points) => points.clone(),
        Shape::Path(cmds) => {
            // Points on the curves, because control points can be out of the drawn line.
            let mut out = Vec::new();
            let mut last = PointF::default();
            for cmd in cmds {
                match *cmd {
                    PathCmd::MoveTo(to) | PathCmd::LineTo(to) => out.push(to),
                    PathCmd::QuadTo { control, to } => {
                        out.extend(curve(&[last, control, control, to]));
                    }
                    PathCmd::CubicTo {
                        control1,
                        control2,
                        to,
                    } => out.extend(curve(&[last, control1, control2, to])),
                    PathCmd::Close => {}
                }
                last = out.last().copied().unwrap_or_default();
            }
            out
        }
    }
}

/// Points on a cubic curve, 16 steps (a quad is near enough for a bounds check).
fn curve(p: &[PointF; 4]) -> Vec<PointF> {
    (0..=16_u8)
        .map(|step| {
            let t = f32::from(step) / 16.0;
            let u = 1.0 - t;
            let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            let at = |axis: fn(&PointF) -> f32| {
                weights
                    .iter()
                    .zip(p)
                    .map(|(weight, point)| weight * axis(point))
                    .sum()
            };
            PointF::new(at(|point| point.x), at(|point| point.y))
        })
        .collect()
}

/// Each shape of each icon is inside its ink rect, with room for half of its stroke.
fn assert_inside(drawn: &[Drawn]) {
    for one in drawn {
        let ink = one.ink;
        for item in &one.items {
            let (shape, room) = match item {
                DrawItem::Fill { shape, .. } => (shape, 0.01),
                DrawItem::Stroke { shape, stroke } => (shape, stroke.width / 2.0 + 0.01),
                DrawItem::Text(line) => {
                    assert!(
                        line.origin.x >= ink.x && line.origin.x < ink.x + ink.width,
                        "text {line:?} out of {ink:?}"
                    );
                    continue;
                }
                other => panic!("an icon has only fills, strokes and text: {other:?}"),
            };
            for point in points(shape) {
                assert!(
                    point.x >= ink.x - room
                        && point.x <= ink.x + ink.width + room
                        && point.y >= ink.y - room
                        && point.y <= ink.y + ink.height + room,
                    "{point:?} out of {ink:?} (room {room})"
                );
            }
        }
    }
}

#[test]
fn every_icon_draws_inside_its_rect_at_each_scale() {
    let text = Text::new();
    let services = IconText::new(&text);
    let mut icons = key_icons();
    icons.extend(pointer_icons());
    for family in [
        PadFamily::Xbox,
        PadFamily::DualShock,
        PadFamily::DualSense,
        PadFamily::Nintendo,
        PadFamily::SteamDeck,
        PadFamily::SteamController,
        PadFamily::SteamController2015,
        PadFamily::Generic,
    ] {
        icons.extend(pad_icons(family));
    }
    icons.extend(remote_icons());
    for scale in [1.0, 1.5, 2.0, 3.0] {
        let (scene, drawn) = sheet(&icons, scale, &services);
        scene.check().expect("a valid scene");
        assert_inside(&drawn);
        assert!(drawn.iter().all(|one| !one.items.is_empty()));
    }
}

#[test]
fn key_caps_have_the_sizes_of_the_css() {
    let text = Text::new();
    let services = IconText::new(&text);
    let size = |cap: &str| Icon::KeyCap(KeyCap::of(cap)).size(1.0, &services);
    assert_eq!(size("1"), (24.0, 24.0), "the minimum width");
    let (w, _) = size("W");
    assert!(w > 24.0, "W is wider than the minimum: {w}");
    assert_eq!(
        size("⌘"),
        (29.0, 24.0),
        "a 15 px icon, 6 px padding, 1 px borders"
    );
    let (wide, _) = size("Backspace");
    assert!(wide > 60.0, "{wide}");
    let (double, _) = Icon::KeyCap(KeyCap::of("⌘")).size(2.0, &services);
    assert!((double - 58.0).abs() < f32::EPSILON);
}

#[test]
fn gamepad_keys_have_the_sizes_of_the_js() {
    let text = Text::new();
    let services = IconText::new(&text);
    let size = |symbol: &str, family| {
        let glyph = gamepad_glyph(Control::from_symbol(symbol).unwrap(), family).unwrap();
        Icon::Pad { glyph, size: 26.0 }.size(1.0, &services)
    };
    assert_eq!(size("gamepad/south", PadFamily::Xbox), (26.0, 26.0));
    assert_eq!(size("gamepad/left-shoulder", PadFamily::Xbox), (40.0, 24.0));
    assert_eq!(size("gamepad/left-trigger", PadFamily::Xbox), (40.0, 30.0));
    assert_eq!(size("gamepad/start", PadFamily::Xbox), (26.0, 26.0));
    assert_eq!(size("gamepad/back", PadFamily::DualSense), (40.0, 24.0));
    let (options, _) = size("gamepad/start", PadFamily::DualShock);
    assert!(
        options > 40.0,
        "OPTIONS is wider than the minimum: {options}"
    );
}

#[test]
fn round_icons_and_shapes_are_drawings_not_text() {
    let text = Text::new();
    let services = IconText::new(&text);
    let has_text = |symbol: &str, family| {
        let glyph = gamepad_glyph(Control::from_symbol(symbol).unwrap(), family).unwrap();
        Icon::Pad { glyph, size: 26.0 }
            .draw(RectF::new(0.0, 0.0, 40.0, 40.0), 1.0, &services)
            .items
            .iter()
            .any(|item| matches!(item, DrawItem::Text(_)))
    };
    assert!(!has_text("gamepad/start", PadFamily::Xbox), "≡ is drawn");
    assert!(
        !has_text("gamepad/south", PadFamily::DualSense),
        "✕ is drawn"
    );
    assert!(
        !has_text("gamepad/back", PadFamily::DualSense),
        "Create is drawn"
    );
    assert!(
        !has_text("gamepad/south", PadFamily::Generic),
        "the diamond"
    );
    assert!(has_text("gamepad/south", PadFamily::Xbox), "A is text");
    assert!(has_text("gamepad/start", PadFamily::Nintendo), "+ is text");
}

#[test]
fn the_held_walk_pad_quarters_change_color() {
    let text = Text::new();
    let services = IconText::new(&text);
    let pad = |held| {
        Icon::WalkPad {
            size: 120.0,
            held,
            knob: [0.0; 2],
        }
        .draw(RectF::new(0.0, 0.0, 120.0, 120.0), 1.0, &services)
        .items
    };
    let idle = pad(WalkQuarters::default());
    let up = pad(WalkQuarters {
        up: true,
        ..WalkQuarters::default()
    });
    let different = idle.iter().zip(&up).filter(|(a, b)| a != b).count();
    assert_eq!(different, 1, "only the fill of the up quarter");
}

#[test]
fn golden_key_caps() {
    golden("icons-keys-1x", &key_icons(), 1.0);
    golden("icons-keys-2x", &key_icons(), 2.0);
}

#[test]
fn golden_pointer_symbols() {
    golden("icons-pointer-2x", &pointer_icons(), 2.0);
}

#[test]
fn golden_pad_families() {
    for (name, family) in [
        ("xbox", PadFamily::Xbox),
        ("dualshock", PadFamily::DualShock),
        ("dualsense", PadFamily::DualSense),
        ("nintendo", PadFamily::Nintendo),
        ("steam-deck", PadFamily::SteamDeck),
        ("steam-controller", PadFamily::SteamController),
        ("steam-controller-2015", PadFamily::SteamController2015),
        ("generic", PadFamily::Generic),
    ] {
        golden(&format!("icons-pad-{name}-2x"), &pad_icons(family), 2.0);
    }
    golden("icons-pad-siri-remotes-2x", &remote_icons(), 2.0);
}
