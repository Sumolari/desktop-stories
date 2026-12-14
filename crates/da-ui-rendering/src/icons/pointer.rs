//! Mouse symbols, the tap hand and the walk pad (`symbols.js` `mouseSymbol`, `tapSymbol`,
//! `walkPadSymbol`; `input.css` `.walk-pad-quarter.is-down`), and the no-entry mark of the
//! walls (`fog/renderer.js` `drawNoEntry`).

use da_ui_model::Rgba;
use da_ui_model::input::symbols::MouseSymbol;

use super::svg::Affine;
use super::{Ends, GOLD, KEY_FACE, KEY_LINE, LIGHT, Pen, TapSurface, WalkQuarters, rgb};

pub(super) const MOUSE_SIZE: (f32, f32) = (20.0, 28.0);

pub(super) fn mouse(pen: &mut Pen<'_>, button: MouseSymbol) {
    pen.view_box(0.0, 0.0, MOUSE_SIZE, MOUSE_SIZE);
    let body = pen.path(
        "M10 1.5C5.3 1.5 1.5 5.3 1.5 10V18C1.5 22.7 5.3 26.5 10 26.5S18.5 22.7 18.5 18V10C18.5 5.3 14.7 1.5 10 1.5Z",
    );
    pen.fill(body.clone(), KEY_FACE);
    pen.stroke(body, KEY_LINE, 1.2, Ends::Plain);
    let lit = match button {
        MouseSymbol::Left => Some("M10 2.2C5.7 2.2 2.2 5.7 2.2 10V11.5H10Z"),
        MouseSymbol::Right => Some("M10 2.2C14.3 2.2 17.8 5.7 17.8 10V11.5H10Z"),
        MouseSymbol::Wheel => None,
    };
    if let Some(d) = lit {
        let shape = pen.path(d);
        pen.fill(shape, GOLD);
    }
    let lines = pen.path("M1.5 11.5H18.5M10 1.5V11.5");
    pen.stroke(lines, KEY_LINE, 1.2, Ends::Plain);
    if button == MouseSymbol::Wheel {
        // `<rect x="7.6" y="3.6" width="4.8" height="7.4" rx="2.4">`.
        let wheel = pen.path("M7.6 6A2.4 2.4 0 0 1 12.4 6V8.6A2.4 2.4 0 0 1 7.6 8.6Z");
        pen.fill(wheel.clone(), GOLD);
        pen.stroke(wheel, KEY_LINE, 0.8, Ends::Plain);
    }
    pen.css_units();
}

/// The width of the tap hand of `height` CSS px.
pub(super) fn tap_width(height: f32) -> f32 {
    (height * 0.8).round()
}

pub(super) fn tap(pen: &mut Pen<'_>, height: f32, surface: TapSurface) {
    const PAPER_SURFACE: Rgba = rgb(0x004A_3520);
    let (surface, line) = match surface {
        TapSurface::Dark => (GOLD, rgb(0x00BF_AE90)),
        TapSurface::Paper => (PAPER_SURFACE, PAPER_SURFACE),
    };
    pen.view_box(0.0, 0.0, (tap_width(height), height), (20.0, 25.0));
    pen.group(Affine::translate(20.0, 0.0).then(Affine::scale(-1.0, 1.0)));
    let outside = pen.transform;
    pen.group(
        Affine::translate(0.0, -1.1)
            .then(Affine::rotate_about(180.0, 10.0, 12.5))
            .then(Affine::translate(1.0, 0.0))
            .then(Affine::scale(0.95, 0.95)),
    );
    let hand = pen.path(
        "M6.4 14.8L5.6 4.6A1.8 1.8 0 0 1 9.2 4.4L9.9 12.5V10.6A1.4 1.4 0 0 1 12.7 10.6A1.43 1.43 0 0 1 15.5 11.2A1.4 1.4 0 0 1 18.2 12.4V17C18.2 21.2 15.5 23.6 11.8 23.6C9 23.6 7 22.6 5.6 20.6L1.3 13.4A1.7 1.7 0 0 1 4.3 11.8L6.4 14.8Z",
    );
    pen.stroke(hand, line, 1.5, Ends::RoundJoins);
    let knuckles = pen.path("M12.7 10.6V12.6M15.5 11.2V13");
    pen.stroke(knuckles, line, 1.1, Ends::RoundCaps);
    let creases = pen.path("M11.6 16.4V19.8M13.6 16.4V20.2M15.6 16.4V19.8");
    // `stroke-opacity="0.55"`.
    pen.stroke(creases, Rgba { a: 140, ..line }, 1.1, Ends::RoundCaps);
    pen.transform = outside;
    let touch = pen.path("M7.4 24.2H17.4M9.4 21.6L7.6 20.2M15.4 21.6L17.2 20.2");
    pen.stroke(touch, surface, 1.6, Ends::RoundCaps);
    pen.css_units();
}

/// The drop of the shadow under the walk pad (`drop-shadow(0 3px 0 #241D16)`).
pub(super) const WALK_PAD_SHADOW_DROP: f32 = 3.0;

pub(super) fn walk_pad(pen: &mut Pen<'_>, size: f32, held: WalkQuarters, knob: [f32; 2]) {
    const SHADOW: Rgba = rgb(0x0024_1D16);
    const HELD: Rgba = rgb(0x005A_4A36);
    const CENTER: Rgba = rgb(0x002A_231B);
    let c = size / 2.0;
    let r = c - 1.0;
    let r0 = size * 0.17;
    let at = |radius: f32, deg: f32| {
        let (sin, cos) = deg.to_radians().sin_cos();
        format!("{} {}", c + radius * cos, c + radius * sin)
    };
    let quarters = [
        (-90.0, held.up),
        (0.0, held.right),
        (90.0, held.down),
        (180.0, held.left),
    ];
    let sector = |mid: f32| {
        let (a1, a2) = (mid - 45.0, mid + 45.0);
        format!(
            "M{} L{} A{r} {r} 0 0 1 {} L{} A{r0} {r0} 0 0 0 {} Z",
            at(r0, a1),
            at(r, a1),
            at(r, a2),
            at(r0, a2),
            at(r0, a1)
        )
    };
    let center = |pen: &Pen<'_>| pen.circle(c + knob[0], c + knob[1], r0 - 4.0);
    // A drop shadow with no blur is the same shapes, moved down, in one color.
    pen.units(Affine::translate(0.0, f64::from(WALK_PAD_SHADOW_DROP)));
    for (mid, _) in quarters {
        let shape = pen.path(&sector(mid));
        pen.fill(shape.clone(), SHADOW);
        pen.stroke(shape, SHADOW, 1.5, Ends::Plain);
    }
    let shape = center(pen);
    pen.fill(shape.clone(), SHADOW);
    pen.stroke(shape, SHADOW, 1.5, Ends::Plain);
    pen.css_units();
    let m = f32::midpoint(r, r0);
    for (mid, lit) in quarters {
        let shape = pen.path(&sector(mid));
        pen.fill(shape.clone(), if lit { HELD } else { KEY_FACE });
        pen.stroke(shape, KEY_LINE, 1.5, Ends::Plain);
        let arrow = pen.path(&format!(
            "M{} L{} L{} Z",
            at(m + size * 0.07, mid),
            at(m - size * 0.04, mid - 17.0),
            at(m - size * 0.04, mid + 17.0)
        ));
        pen.fill(arrow, LIGHT);
    }
    // A moved stick leaves a dark well at the center of the pad.
    if knob[0].hypot(knob[1]) > 0.5 {
        let well = pen.circle(c, c, r0);
        pen.fill(well, SHADOW);
    }
    let shape = center(pen);
    pen.fill(shape.clone(), CENTER);
    pen.stroke(shape, KEY_LINE, 1.5, Ends::Plain);
}

pub(super) fn no_entry(pen: &mut Pen<'_>, side: f32) {
    const COLOR: Rgba = rgb(0x00E8_826A);
    pen.view_box(0.0, 0.0, (side, side), (24.0, 24.0));
    let ring = pen.circle(12.0, 12.0, 9.0);
    pen.stroke(ring, COLOR, 2.5, Ends::Plain);
    let slash = pen.path("M5.6 5.6L18.4 18.4");
    pen.stroke(slash, COLOR, 2.5, Ends::Plain);
    pen.css_units();
}
