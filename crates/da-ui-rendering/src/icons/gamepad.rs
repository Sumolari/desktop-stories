//! Gamepad glyphs, style A "Dark keys" (`symbols.js` `face`, `diamond`, `padKey`,
//! `createKey`, `dpad`, `stick`; `gamepads.js` `styles.dark`). The text of the JS used
//! `system-ui`; here it is Josefin Sans, the font of all key text.

use da_ui_model::input::gamepad_ids::RemoteKind;
use da_ui_model::input::symbols::{
    CenterKey, CenterShape, FaceGlyph, FaceSpot, FaceSymbol, PadGlyph, PadKeyShape, RemotePart,
};
use da_ui_model::{GradientStop, Paint, Rgba, Shape};

use super::{
    Ends, GOLD, IconText, KEY_FACE, KEY_LINE, KeyBox, LIGHT, Pen, josefin, label_width, rgb,
};

/// The face of the round face buttons.
const FACE_BG: Rgba = rgb(0x002A_221A);
/// The ring of the dots of the generic diamond.
const RING: Rgba = rgb(0x008A_7656);
const KEY_WEIGHT: u16 = 700;
const KEY_SPACING_EM: f32 = 0.02;
const KEY_FONT: f32 = 12.0;
const ROUND_FONT: f32 = 15.0;
const KEY_MIN_WIDTH: f32 = 40.0;
const KEY_PADDING: f32 = 6.0;
const ROUND_SIZE: f32 = 26.0;
const BOTTOM: f32 = 3.0;
/// The dot on a pressed touch surface (`C.ink` of `remote-glyphs.js`).
const INK: Rgba = rgb(0x002A_1D10);

/// The kinds of key boxes of `padKey` and `createKey`.
#[derive(Clone, Copy)]
enum KeyKind {
    Shoulder,
    Trigger,
    /// A round center key, as big as the face buttons.
    Round(f32),
}

impl KeyKind {
    fn height(self) -> f32 {
        match self {
            Self::Shoulder => 24.0,
            Self::Trigger => 30.0,
            Self::Round(side) => side,
        }
    }

    fn key_box(self, width: f32) -> KeyBox {
        let (radii, bottom) = match self {
            Self::Shoulder => ([8.0; 4], BOTTOM),
            Self::Trigger => ([12.0, 12.0, 5.0, 5.0], BOTTOM),
            Self::Round(side) => ([side / 2.0; 4], 1.0),
        };
        KeyBox {
            width,
            height: self.height(),
            radii,
            bottom,
            face: KEY_FACE,
            line: KEY_LINE,
        }
    }
}

/// What is on a key box.
enum KeyFace<'a> {
    Text(String),
    /// A drawn icon of `roundIcons` ("≡" or "⧉").
    RoundIcon(&'a str),
    CreateRays,
}

fn key_of(glyph: PadGlyph, size: f32) -> Option<(KeyKind, KeyFace<'static>)> {
    match glyph {
        PadGlyph::Key { shape, text } => {
            let kind = match shape {
                PadKeyShape::Shoulder => KeyKind::Shoulder,
                PadKeyShape::Trigger => KeyKind::Trigger,
            };
            Some((kind, KeyFace::Text(text.to_uppercase())))
        }
        PadGlyph::Center(CenterKey { shape, text, .. }) => Some(match shape {
            CenterShape::Create => (KeyKind::Shoulder, KeyFace::CreateRays),
            CenterShape::Round if matches!(text, "≡" | "⧉") => {
                (KeyKind::Round(size), KeyFace::RoundIcon(text))
            }
            CenterShape::Round => (KeyKind::Round(size), KeyFace::Text(text.to_uppercase())),
            CenterShape::Pill => (KeyKind::Shoulder, KeyFace::Text(text.to_uppercase())),
        }),
        PadGlyph::Face { .. } | PadGlyph::DPad | PadGlyph::Stick(_) | PadGlyph::Remote { .. } => {
            None
        }
    }
}

fn key_width(kind: KeyKind, face: &KeyFace<'_>, scale: f32, text: &IconText<'_>) -> f32 {
    match (kind, face) {
        (KeyKind::Round(side), _) => side,
        (_, KeyFace::Text(label)) => {
            let style = josefin(KEY_WEIGHT, KEY_FONT, KEY_SPACING_EM, scale);
            (2.0 * (1.0 + KEY_PADDING) + label_width(text, label, &style, scale)).max(KEY_MIN_WIDTH)
        }
        // The rays are 16 px wide: less than the minimum width.
        _ => KEY_MIN_WIDTH,
    }
}

pub(super) fn glyph_size(
    glyph: PadGlyph,
    size: f32,
    scale: f32,
    text: &IconText<'_>,
) -> (f32, f32) {
    match key_of(glyph, size) {
        Some((kind, face)) => (key_width(kind, &face, scale, text), kind.height()),
        None => (size, size),
    }
}

pub(super) fn glyph(pen: &mut Pen<'_>, glyph: PadGlyph, size: f32) {
    if let Some((kind, face)) = key_of(glyph, size) {
        key(pen, kind, &face);
        return;
    }
    match glyph {
        PadGlyph::Face { spot, symbol } => face_button(pen, spot, symbol, size),
        PadGlyph::DPad => dpad(pen, size),
        PadGlyph::Stick(_) => stick(pen, &glyph.cap_text().unwrap_or_default(), size),
        PadGlyph::Remote { kind, part } => remote(pen, kind, part, size),
        PadGlyph::Key { .. } | PadGlyph::Center(_) => {}
    }
}

fn key(pen: &mut Pen<'_>, kind: KeyKind, face: &KeyFace<'_>) {
    let width = key_width(kind, face, pen.scale, &pen.text);
    let key_box = kind.key_box(width);
    key_box.draw(pen);
    let (cx, cy) = key_box.content_center();
    match face {
        KeyFace::Text(label) => {
            let font = if let KeyKind::Round(side) = kind {
                ROUND_FONT * side / ROUND_SIZE
            } else {
                KEY_FONT
            };
            let style = pen.style(KEY_WEIGHT, font, KEY_SPACING_EM);
            pen.label(label, style, LIGHT, (cx, cy), 0.0);
        }
        KeyFace::RoundIcon(icon) => {
            pen.view_box(cx - 7.0, cy - 7.0, (14.0, 14.0), (14.0, 14.0));
            if *icon == "≡" {
                let shape = pen.path("M3 4H11M3 7H11M3 10H11");
                pen.stroke(shape, LIGHT, 1.6, Ends::RoundCaps);
            } else {
                let shape =
                    pen.path("M5 6V3.5Q5 2.5 6 2.5H10.5Q11.5 2.5 11.5 3.5V7Q11.5 8 10.5 8H9");
                pen.stroke(shape, LIGHT, 1.4, Ends::RoundCaps);
                let shape = pen.path("M3.5 6H8A1 1 0 0 1 9 7V10.5A1 1 0 0 1 8 11.5H3.5A1 1 0 0 1 2.5 10.5V7A1 1 0 0 1 3.5 6Z");
                pen.stroke(shape, LIGHT, 1.4, Ends::Plain);
            }
            pen.css_units();
        }
        KeyFace::CreateRays => {
            pen.view_box(cx - 8.0, cy - 7.0, (16.0, 14.0), (16.0, 14.0));
            let shape = pen.path("M8 2.5V8.5M3 4.5L5.6 9.2M13 4.5L10.4 9.2");
            pen.stroke(shape, LIGHT, 2.0, Ends::RoundCaps);
            pen.css_units();
        }
    }
}

fn face_button(pen: &mut Pen<'_>, spot: FaceSpot, symbol: FaceSymbol, size: f32) {
    let text = match symbol.glyph {
        FaceGlyph::Diamond => {
            diamond(pen, spot, size);
            return;
        }
        FaceGlyph::Text(text) => text,
    };
    let half = size / 2.0;
    let shape = pen.circle(half, half, half);
    pen.fill(shape, KEY_LINE);
    let shape = pen.circle(half, half, half - 1.0);
    pen.fill(shape, FACE_BG);
    let color = symbol.color.unwrap_or(LIGHT);
    if is_playstation_shape(text) {
        // The shapes are drawn in a box of 24 units, 0.6 of the button.
        let shape_side = size * 0.6;
        pen.view_box(
            half - shape_side / 2.0,
            half - shape_side / 2.0,
            (shape_side, shape_side),
            (24.0, 24.0),
        );
        let shape = match text {
            "○" => pen.circle(12.0, 12.0, 6.0),
            "□" => pen.path("M6.5 6.5H17.5V17.5H6.5Z"),
            "△" => pen.path("M12 5.5L18.5 17H5.5Z"),
            _ => pen.path("M7 7L17 17M17 7L7 17"),
        };
        pen.stroke(shape, color, 2.5, Ends::Round);
        pen.css_units();
        return;
    }
    let style = pen.style(KEY_WEIGHT, (size * 0.47).round(), 0.0);
    pen.label(text, style, color, (half, half), 0.0);
}

/// The `PlayStation` shapes are paths, because Josefin Sans has no ✕. The JS UI drew them
/// as `system-ui` text, so these shapes are new: no path data in the JS or the mockups.
fn is_playstation_shape(text: &str) -> bool {
    matches!(text, "✕" | "○" | "□" | "△")
}

fn diamond(pen: &mut Pen<'_>, spot: FaceSpot, size: f32) {
    let d = (size * 0.36).round();
    let half = (size - d) / 2.0;
    let dots = [
        (FaceSpot::North, half, 0.0),
        (FaceSpot::South, half, size - d),
        (FaceSpot::West, 0.0, half),
        (FaceSpot::East, size - d, half),
    ];
    for (dot, x, y) in dots {
        let r = d / 2.0;
        if dot == spot {
            let shape = pen.circle(x + r, y + r, r);
            pen.fill(shape, GOLD);
        }
        let shape = pen.circle(x + r, y + r, r - 0.5);
        pen.stroke(shape, RING, 1.0, Ends::Plain);
    }
}

fn dpad(pen: &mut Pen<'_>, size: f32) {
    let a = size / 3.0;
    let (b, end) = (2.0 * a, size - 0.75);
    let shape = pen.path(&format!(
        "M{a} 0.75H{b}V{a}H{end}V{b}H{b}V{end}H{a}V{b}H0.75V{a}H{a}Z"
    ));
    pen.fill(shape.clone(), KEY_FACE);
    pen.stroke(shape, KEY_LINE, 1.5, Ends::RoundJoins);
}

fn stick(pen: &mut Pen<'_>, letter: &str, size: f32) {
    let half = size / 2.0;
    let inner = half - 2.0;
    let center = pen.base.point(f64::from(half), f64::from(half));
    let scale = pen.scale;
    let clear = Rgba { a: 0, ..KEY_FACE };
    let shape = pen.circle(half, half, inner);
    pen.fill_paint(
        shape,
        Paint::Radial {
            center,
            radius: size * 0.3 * scale,
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: KEY_FACE,
                },
                GradientStop {
                    offset: 0.28 / 0.3,
                    color: KEY_FACE,
                },
                GradientStop {
                    offset: 1.0,
                    color: clear,
                },
            ],
        },
    );
    // `box-shadow: inset 0 0 0 3px rgba(0,0,0,0.25)`.
    pen.fill(
        Shape::RingArc {
            center,
            inner_radius: (inner - 3.0).max(0.0) * scale,
            outer_radius: inner * scale,
            start_deg: 0.0,
            sweep_deg: 360.0,
        },
        Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 64,
        },
    );
    let shape = pen.circle(half, half, half - 1.0);
    pen.stroke(shape, KEY_LINE, 2.0, Ends::Plain);
    let style = pen.style(KEY_WEIGHT, KEY_FONT, 0.0);
    pen.label(letter, style, LIGHT, (half, half), 0.0);
}

/// A part of a Siri Remote on a face (`glyph` of `remote-glyphs.js`, a 24-unit view box).
/// The touch surface of the 1st generation is square, so its icons have a rounded square
/// face; the buttons are round, so the other icons have a round face.
fn remote(pen: &mut Pen<'_>, kind: RemoteKind, part: RemotePart, size: f32) {
    let half = size / 2.0;
    let square =
        kind == RemoteKind::Touch && matches!(part, RemotePart::Directions | RemotePart::Press);
    for (inset, color) in [(0.0, KEY_LINE), (1.0, FACE_BG)] {
        let shape = if square {
            rounded_square(pen, inset, size - inset, size * 0.25 - inset)
        } else {
            pen.circle(half, half, half - inset)
        };
        pen.fill(shape, color);
    }
    pen.view_box(0.0, 0.0, (size, size), (24.0, 24.0));
    match (kind, part) {
        (RemoteKind::Clickpad, RemotePart::Directions | RemotePart::Press) => {
            clickpad(pen, part == RemotePart::Press);
        }
        (RemoteKind::Touch, RemotePart::Directions | RemotePart::Press) => {
            // The square surface in a 30-unit box, so its corners keep off the round edge.
            let margin = 3.0 * size / 30.0;
            pen.view_box(
                margin,
                margin,
                (size - 2.0 * margin, size - 2.0 * margin),
                (24.0, 24.0),
            );
            touch_surface(pen, part == RemotePart::Press);
        }
        (RemoteKind::Clickpad, RemotePart::Back) => {
            let shape = pen.circle(12.0, 12.0, 9.5);
            pen.stroke(shape, LIGHT, 1.4, Ends::Plain);
            let shape = pen.path("M13.6 7.6L9.2 12L13.6 16.4");
            pen.stroke(shape, LIGHT, 2.0, Ends::Round);
        }
        // The round MENU button: the word as large as the face allows, so it can be read
        // at the size of a prompt.
        (RemoteKind::Touch, RemotePart::Back) => {
            pen.css_units();
            let style = pen.style(KEY_WEIGHT, 6.2 * size / 24.0, 0.0);
            pen.label("MENU", style, LIGHT, (half, half), 0.0);
        }
        (_, RemotePart::PlayPause) => {
            let shape = pen.circle(12.0, 12.0, 9.5);
            pen.stroke(shape, LIGHT, 1.4, Ends::Plain);
            for part in [
                "M7.4 8.6L12 12L7.4 15.4Z",
                "M13.4 8.6H15V15.4H13.4Z",
                "M16.2 8.6H17.8V15.4H16.2Z",
            ] {
                let shape = pen.path(part);
                pen.fill(shape, LIGHT);
            }
        }
    }
    pen.css_units();
}

/// A square from `low` to `high` on both axes, with corners of `radius`.
fn rounded_square(pen: &Pen<'_>, low: f32, high: f32, radius: f32) -> Shape {
    let (a, b) = (low + radius, high - radius);
    pen.path(&format!(
        "M{a} {low}H{b}A{radius} {radius} 0 0 1 {high} {a}V{b}A{radius} {radius} 0 0 1 {b} {high}\
         H{a}A{radius} {radius} 0 0 1 {low} {b}V{a}A{radius} {radius} 0 0 1 {a} {low}Z"
    ))
}

/// The clickpad: a ring in four parts round a center disc. `press` lights the disc, else
/// the whole ring is lit (the edges walk).
fn clickpad(pen: &mut Pen<'_>, press: bool) {
    for quarter in [
        "M5.6 5.6A9 9 0 0 1 18.4 5.6L15.2 8.8A4.5 4.5 0 0 0 8.8 8.8Z",
        "M18.4 5.6A9 9 0 0 1 18.4 18.4L15.2 15.2A4.5 4.5 0 0 0 15.2 8.8Z",
        "M18.4 18.4A9 9 0 0 1 5.6 18.4L8.8 15.2A4.5 4.5 0 0 0 15.2 15.2Z",
        "M5.6 18.4A9 9 0 0 1 5.6 5.6L8.8 8.8A4.5 4.5 0 0 0 8.8 15.2Z",
    ] {
        let shape = pen.path(quarter);
        pen.stroke(shape, LIGHT, 1.4, Ends::Plain);
    }
    if !press {
        let shape = pen.circle(12.0, 12.0, 9.0);
        pen.stroke(shape, GOLD, 2.4, Ends::Plain);
    }
    let shape = pen.circle(12.0, 12.0, 3.4);
    if press {
        pen.fill(shape.clone(), GOLD);
    }
    pen.stroke(shape, if press { GOLD } else { LIGHT }, 1.4, Ends::Plain);
}

/// The flat touch surface. `press` fills it, else its edges are lit with a thumb near one.
fn touch_surface(pen: &mut Pen<'_>, press: bool) {
    let frame = pen.path(
        "M7 3.5H17A3.5 3.5 0 0 1 20.5 7V17A3.5 3.5 0 0 1 17 20.5H7A3.5 3.5 0 0 1 3.5 17V7A3.5 3.5 0 0 1 7 3.5Z",
    );
    if press {
        pen.fill(frame.clone(), GOLD);
        pen.stroke(frame, GOLD, 1.4, Ends::Plain);
        let shape = pen.circle(12.0, 12.0, 2.6);
        pen.fill(shape, INK);
    } else {
        pen.stroke(frame, LIGHT, 1.4, Ends::Plain);
        let shape = pen.path("M8 6H16M18 8V16M8 18H16M6 8V16");
        pen.stroke(shape, GOLD, 2.2, Ends::RoundCaps);
        let shape = pen.circle(16.0, 9.0, 2.0);
        pen.fill(shape, LIGHT);
    }
}
