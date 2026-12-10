//! Repeating line patterns: the CSS `repeating-linear-gradient` stripes of the deleted HTML
//! UI with two hard stops (a line, then a gap), and the hatching of the world map.
//!
//! [`LinePattern::angle_deg`] is the direction of the lines, clockwise from the X axis on the
//! screen (Y goes down). That is the same number as the angle of the CSS gradient: `0deg`
//! gives horizontal lines, `45deg` lines from the top left to the bottom right, `90deg`
//! vertical lines.
//!
//! The phase: a point `p` is on a line when `(p · n) mod period < line`, with `n` the CSS
//! gradient direction `(sin a, -cos a)` and `p` relative to the top left corner of the tile.
//! For a CSS gradient that starts at a corner of the box, this puts the lines where CSS puts
//! them when the tile starts at that corner. CSS stops that put the line after the gap (as
//! `transparent 0 6px, color 6px 7px`) need the tile moved by the gap.

use da_ui_model::{LinePattern, Rgba};
use tiny_skia::{Pixmap, PremultipliedColorU8};

/// Samples across one pixel, on each axis.
const SUBSAMPLES: u32 = 8;
/// The largest number of periods along one axis of a tile.
const MAX_PERIODS: u32 = 64;
/// The largest relative change of the period that fits a whole number of periods in a tile.
const MAX_STRETCH: f64 = 0.005;

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Rgba {
    Rgba { r, g, b, a }
}

/// The empty item slot of the journal: `repeating-linear-gradient(45deg, rgba(74, 53, 32,
/// 0.08) 0 4px, transparent 4px 8px)` (`journal.css:378` at `43f7f98`).
pub const JOURNAL_EMPTY_SLOT: LinePattern = LinePattern {
    angle_deg: 45.0,
    period_px: 8.0,
    line_px: 4.0,
    color: rgba(74, 53, 32, 20),
    background: None,
};

/// The "no map" sheet of the journal: as [`JOURNAL_EMPTY_SLOT`] with 5 px and 10 px
/// (`journal.css:911` at `43f7f98`).
pub const JOURNAL_NO_MAP: LinePattern = LinePattern {
    period_px: 10.0,
    line_px: 5.0,
    ..JOURNAL_EMPTY_SLOT
};

/// The fine lines of paper (pages, bubbles): `repeating-linear-gradient(0deg, rgba(90, 60,
/// 30, 0.05) 0 1px, transparent 1px 4px)` (`style.css:77`, `journal.css:212` and `:218` at
/// `43f7f98`).
pub const PAPER_LINES: LinePattern = LinePattern {
    angle_deg: 0.0,
    period_px: 4.0,
    line_px: 1.0,
    color: rgba(90, 60, 30, 13),
    background: None,
};

/// The ruled lines of a paper page: `repeating-linear-gradient(180deg, transparent 0 24px,
/// rgba(90, 60, 30, 0.08) 24px 25px)` (`style.css:83` at `43f7f98`). The CSS line is 24 px
/// below the top of each period: move the tile by 24 px.
pub const PAPER_PAGE_LINES: LinePattern = LinePattern {
    angle_deg: 180.0,
    period_px: 25.0,
    line_px: 1.0,
    color: rgba(90, 60, 30, 20),
    background: None,
};

/// The note card in the journal: `#DCD8C0 repeating-linear-gradient(0deg, transparent 0 6px,
/// rgba(70, 90, 120, 0.25) 6px 7px)` (`journal.css:660` at `43f7f98`). The CSS line is 6 px
/// above the bottom of each period: move the tile by 6 px.
pub const NOTE_LINES: LinePattern = LinePattern {
    angle_deg: 0.0,
    period_px: 7.0,
    line_px: 1.0,
    color: rgba(70, 90, 120, 64),
    background: Some(rgba(0xDC, 0xD8, 0xC0, 255)),
};

/// The page edges of the book (fine lines): `repeating-linear-gradient(90deg, rgba(122, 92,
/// 52, 0.55) 0 1px, transparent 1px 2.5px)` (`journal.css:172`; `:181` has `270deg`).
pub const PAGE_EDGE_FINE: LinePattern = LinePattern {
    angle_deg: 90.0,
    period_px: 2.5,
    line_px: 1.0,
    color: rgba(122, 92, 52, 140),
    background: None,
};

/// The page edges of the book (dark lines): `repeating-linear-gradient(90deg, transparent 0
/// 4px, rgba(80, 52, 20, 0.35) 4px 5px, transparent 5px 9px)` (`journal.css:173`; `:182` has
/// `270deg`). The CSS line is 4 px into each period: move the tile by 4 px.
pub const PAGE_EDGE_DARK: LinePattern = LinePattern {
    angle_deg: 90.0,
    period_px: 9.0,
    line_px: 1.0,
    color: rgba(80, 52, 20, 89),
    background: None,
};

/// The walls of the fog ring: as `repeating-linear-gradient(45deg, #3A2F22 0 6px, #241D16
/// 6px 12px)` (`LOOK.wall` and `paintWall` in `web/ui/fog/renderer.js` at `43f7f98`).
pub const WALL_STRIPES: LinePattern = LinePattern {
    angle_deg: 45.0,
    period_px: 12.0,
    line_px: 6.0,
    color: rgba(0x3A, 0x2F, 0x22, 255),
    background: Some(rgba(0x24, 0x1D, 0x16, 255)),
};

/// The hatching of a world map zone that the hero did not visit, for a cell of `cell_px` CSS
/// px: lines from the bottom left to the top right, `3 k` px wide, one each `6 k` px across,
/// `k = max(1, cell / 40)`, in `rgba(150, 144, 134, 0.4)` (`stripes` and `ground` in
/// `web/ui/screens/map/draw.js` at `43f7f98`; the canvas step `6 k √2` along X is `6 k`
/// across the lines).
#[must_use]
pub fn map_hatching(cell_px: f32) -> LinePattern {
    let k = (cell_px / 40.0).max(1.0);
    LinePattern {
        angle_deg: 135.0,
        period_px: 6.0 * k,
        line_px: 3.0 * k,
        color: rgba(150, 144, 134, 102),
        background: None,
    }
}

/// One axis of a tile: its size in device pixels and the signed number of periods in it.
struct Axis {
    size: u32,
    periods: f64,
}

/// The tile size along one axis for lines that repeat each `step` device pixels on it, and
/// the number of periods in the tile. The period changes by at most [`MAX_STRETCH`] (or by
/// the least change for up to [`MAX_PERIODS`] periods) so that the tile has whole pixels.
fn fit_axis(step: f64, sign: f64) -> Axis {
    if !step.is_finite() || step > f64::from(u16::MAX) {
        return Axis {
            size: 1,
            periods: 0.0,
        };
    }
    let mut best = (f64::INFINITY, 1, 1.0);
    for count in 1..=MAX_PERIODS {
        let exact = step * f64::from(count);
        let size = exact.round().max(1.0);
        let stretch = (size - exact).abs() / exact;
        if stretch < best.0 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let whole = size as u32;
            best = (stretch, whole, f64::from(count));
        }
        if stretch <= MAX_STRETCH {
            break;
        }
    }
    Axis {
        size: best.1,
        periods: best.2 * sign,
    }
}

fn premultiplied(color: Rgba) -> [f64; 4] {
    let a = f64::from(color.a) / 255.0;
    [
        f64::from(color.r) * a,
        f64::from(color.g) * a,
        f64::from(color.b) * a,
        f64::from(color.a),
    ]
}

/// Makes one tile of `pattern` at `scale` device pixels for each CSS pixel, to draw with
/// `SpreadMode::Repeat`. The lines are anti-aliased with 8 × 8 samples for each pixel.
#[must_use]
pub fn line_pattern(pattern: &LinePattern, scale: f32) -> Pixmap {
    let angle = f64::from(pattern.angle_deg).to_radians();
    let scale = f64::from(scale);
    let period = f64::from(pattern.period_px) * scale;
    let line = f64::from(pattern.line_px) * scale;
    let (nx, ny) = (angle.sin(), -angle.cos());
    let clean = |value: f64| if value.abs() < 1e-9 { 0.0 } else { value };
    let (nx, ny) = (clean(nx), clean(ny));
    let x = fit_axis(period / nx.abs(), nx.signum());
    let y = fit_axis(period / ny.abs(), ny.signum());
    let mut pixmap =
        Pixmap::new(x.size, y.size).unwrap_or_else(|| unreachable_tile(x.size, y.size));
    let fraction = (line / period).clamp(0.0, 1.0);
    let ink = premultiplied(pattern.color);
    let paper = pattern.background.map_or([0.0; 4], premultiplied);
    let width = f64::from(x.size);
    let height = f64::from(y.size);
    let samples = f64::from(SUBSAMPLES * SUBSAMPLES);
    let row_width = x.size as usize;
    for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let (px, py) = ((index % row_width) as f64, (index / row_width) as f64);
        let mut hits = 0u32;
        for sy in 0..SUBSAMPLES {
            for sx in 0..SUBSAMPLES {
                let fx = px + (f64::from(sx) + 0.5) / f64::from(SUBSAMPLES);
                let fy = py + (f64::from(sy) + 0.5) / f64::from(SUBSAMPLES);
                let phase = fx / width * x.periods + fy / height * y.periods;
                if phase.rem_euclid(1.0) < fraction {
                    hits += 1;
                }
            }
        }
        let cover = f64::from(hits) / samples;
        let mix = |channel: usize| paper[channel] * (1.0 - cover) + ink[channel] * cover;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let byte = |value: f64| value.round().clamp(0.0, 255.0) as u8;
        let a = byte(mix(3));
        *pixel = PremultipliedColorU8::from_rgba(
            byte(mix(0)).min(a),
            byte(mix(1)).min(a),
            byte(mix(2)).min(a),
            a,
        )
        .unwrap_or(PremultipliedColorU8::TRANSPARENT);
    }
    pixmap
}

#[cold]
fn unreachable_tile(width: u32, height: u32) -> ! {
    panic!("a {width} × {height} line tile is too large for tiny-skia")
}
