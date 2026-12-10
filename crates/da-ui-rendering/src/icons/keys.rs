//! Key caps, styles B and D (`keys.js` `cap` and `macIcons`; `input.css` `.input-cap`):
//! a dark face with a 1 px border and a 3 px bottom border, the text in Josefin Sans 600
//! 13 px in capitals, or a macOS symbol as a thin line icon.

use da_ui_model::input::symbols::{KeyCap, MacIcon};

use super::{Ends, IconText, KEY_FACE, KEY_LINE, KeyBox, LIGHT, Pen, josefin, label_width};

const HEIGHT: f32 = 24.0;
const MIN_WIDTH: f32 = 24.0;
/// The left and right padding.
const PADDING: f32 = 6.0;
const BORDER: f32 = 1.0;
const BOTTOM: f32 = 3.0;
const RADIUS: f32 = 5.0;
const FONT_SIZE: f32 = 13.0;
const WEIGHT: u16 = 600;
const SPACING_EM: f32 = 0.06;
/// The line icon is 15 px, its `viewBox` 16 units, its line 1.3 units.
const ICON_SIZE: f32 = 15.0;
const ICON_VIEW: f32 = 16.0;
const ICON_LINE: f32 = 1.3;

/// The path data of the macOS symbols, in a `viewBox` of 16.
fn mac_path(icon: MacIcon) -> &'static str {
    match icon {
        MacIcon::Escape => "M3 3L8.5 8.5M3 7V3H7M9 2.6A5.6 5.6 0 1 1 2.6 9",
        MacIcon::Return => "M13 3V8H4M7 5L4 8L7 11",
        MacIcon::Shift => "M8 2L14 8.5H10.5V14H5.5V8.5H2Z",
        MacIcon::Control => "M3 10L8 4L13 10",
        MacIcon::Option => "M2 4H6L10 12H14M10 4H14",
        MacIcon::Command => {
            "M6 6H10V10H6ZM6 6V4.5A1.5 1.5 0 1 0 4.5 6H6M10 6V4.5A1.5 1.5 0 1 1 11.5 6H10M10 10V11.5A1.5 1.5 0 1 0 11.5 10H10M6 10V11.5A1.5 1.5 0 1 1 4.5 10H6"
        }
        MacIcon::Tab => "M2 8H12M9 5L12 8L9 11M14 4V12",
        MacIcon::Backspace => "M5.5 3H14V13H5.5L1.5 8ZM8 6L11 10M11 6L8 10",
    }
}

/// The width of the face content in CSS px: the icon, or the text less the space after
/// its last letter.
fn content_width(cap: &KeyCap, scale: f32, text: &IconText<'_>) -> f32 {
    match cap {
        KeyCap::Icon(_) => ICON_SIZE,
        KeyCap::Text(label) => {
            let style = josefin(WEIGHT, FONT_SIZE, SPACING_EM, scale);
            label_width(text, &label.to_uppercase(), &style, scale) - SPACING_EM * FONT_SIZE
        }
    }
}

pub(super) fn key_cap_size(cap: &KeyCap, scale: f32, text: &IconText<'_>) -> (f32, f32) {
    let width = 2.0 * (BORDER + PADDING) + content_width(cap, scale, text);
    (width.max(MIN_WIDTH), HEIGHT)
}

pub(super) fn key_cap(pen: &mut Pen<'_>, cap: &KeyCap) {
    let (width, height) = key_cap_size(cap, pen.scale, &pen.text);
    let key = KeyBox {
        width,
        height,
        radii: [RADIUS; 4],
        bottom: BOTTOM,
        face: KEY_FACE,
        line: KEY_LINE,
    };
    key.draw(pen);
    let center = key.content_center();
    match cap {
        KeyCap::Icon(icon) => {
            let half = ICON_SIZE / 2.0;
            pen.view_box(
                center.0 - half,
                center.1 - half,
                (ICON_SIZE, ICON_SIZE),
                (ICON_VIEW, ICON_VIEW),
            );
            let shape = pen.path(mac_path(*icon));
            pen.stroke(shape, LIGHT, ICON_LINE, Ends::Round);
            pen.css_units();
        }
        KeyCap::Text(label) => {
            let style = pen.style(WEIGHT, FONT_SIZE, SPACING_EM);
            pen.label(&label.to_uppercase(), style, LIGHT, center, SPACING_EM);
        }
    }
}
