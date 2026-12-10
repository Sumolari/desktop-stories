//! The textures: the `feTurbulence` port against PNGs of headless Chromium (answer 51), and
//! CPU goldens of the line patterns.
//!
//! `tests/texture/render.mjs` makes the Chromium PNGs again from the SVG and HTML files next
//! to it; `tests/texture/chromium-version.txt` names the browser.

mod common;

use da_ui_model::NoiseKind;
use da_ui_rendering::texture::{
    self, LEATHER_CREASES, LEATHER_GRAIN, LEATHER_MOTTLE, NoiseLayer, StitchTile, TurbulenceParams,
    TurbulenceType, lines,
};
use tiny_skia::Pixmap;

/// The largest difference of one premultiplied channel from the Chromium PNG, for one filter.
/// Measured with Chromium 159.0.8154.6: at most 2 (the creases, where the matrix multiplies
/// the noise alpha by -2.6); the other filters at most 1.
const LAYER_TOLERANCE: u8 = 3;
/// The same for the three leather layers on top of each other: measured at most 4 (1×) and 3
/// (2×). Each layer is rounded to 8 bits before the next one goes on top.
const LEATHER_TOLERANCE: u8 = 5;

fn browser_png(name: &str) -> Pixmap {
    let path = format!("{}/tests/texture/{name}.png", env!("CARGO_MANIFEST_DIR"));
    Pixmap::load_png(&path).unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

/// Compares premultiplied pixels and prints the largest channel difference.
fn compare(name: &str, ours: &Pixmap, tolerance: u8) {
    let theirs = browser_png(name);
    assert_eq!(
        (theirs.width(), theirs.height()),
        (ours.width(), ours.height()),
        "{name}: size"
    );
    let mut max = 0;
    let mut over_one = 0;
    for (a, b) in theirs.data().iter().zip(ours.data()) {
        let diff = a.abs_diff(*b);
        max = max.max(diff);
        if diff > 1 {
            over_one += 1;
        }
    }
    eprintln!("{name}: max channel difference {max}, {over_one} channels differ by more than 1");
    assert!(
        max <= tolerance,
        "{name}: max channel difference {max} > {tolerance}"
    );
}

#[test]
fn leather_layers_match_chromium() {
    compare(
        "leather-grain",
        &texture::render_layer(&LEATHER_GRAIN, 256, 256, 1.0),
        LAYER_TOLERANCE,
    );
    compare(
        "leather-creases",
        &texture::render_layer(&LEATHER_CREASES, 256, 256, 1.0),
        LAYER_TOLERANCE,
    );
    compare(
        "leather-mottle",
        &texture::render_layer(&LEATHER_MOTTLE, 256, 256, 1.0),
        LAYER_TOLERANCE,
    );
    compare(
        "leather-grain@2x",
        &texture::render_layer(&LEATHER_GRAIN, 512, 512, 2.0),
        LAYER_TOLERANCE,
    );
    compare(
        "leather-mottle@2x",
        &texture::render_layer(&LEATHER_MOTTLE, 512, 512, 2.0),
        LAYER_TOLERANCE,
    );
}

#[test]
fn leather_matches_chromium() {
    compare(
        "leather",
        &texture::noise(NoiseKind::Leather, 256, 256, 1.0),
        LEATHER_TOLERANCE,
    );
    compare(
        "leather@2x",
        &texture::noise(NoiseKind::Leather, 512, 512, 2.0),
        LEATHER_TOLERANCE,
    );
}

#[test]
fn raw_fractal_noise_matches_chromium() {
    let layer = NoiseLayer {
        turbulence: TurbulenceParams {
            kind: TurbulenceType::FractalNoise,
            base_frequency: (0.05, 0.05),
            num_octaves: 2,
            seed: 0.0,
            stitch: None,
        },
        color_matrix: None,
        linear_rgb: true,
    };
    compare(
        "raw-fractal",
        &texture::render_layer(&layer, 128, 128, 1.0),
        LAYER_TOLERANCE,
    );
}

#[test]
fn raw_stitched_turbulence_matches_chromium() {
    let layer = NoiseLayer {
        turbulence: TurbulenceParams {
            kind: TurbulenceType::Turbulence,
            base_frequency: (0.03, 0.045),
            num_octaves: 3,
            seed: 5.0,
            stitch: Some(StitchTile {
                x: 0.0,
                y: 0.0,
                width: 128.0,
                height: 128.0,
            }),
        },
        color_matrix: None,
        linear_rgb: false,
    };
    compare(
        "raw-turbulence-stitch",
        &texture::render_layer(&layer, 128, 128, 1.0),
        LAYER_TOLERANCE,
    );
}

#[test]
fn line_patterns_match_goldens() {
    let cases = [
        ("texture-journal-empty-slot", lines::JOURNAL_EMPTY_SLOT, 1.0),
        (
            "texture-journal-empty-slot-2x",
            lines::JOURNAL_EMPTY_SLOT,
            2.0,
        ),
        ("texture-paper-lines", lines::PAPER_LINES, 1.0),
        ("texture-paper-lines-1_5x", lines::PAPER_LINES, 1.5),
        ("texture-note-lines", lines::NOTE_LINES, 1.0),
        ("texture-page-edge-fine", lines::PAGE_EDGE_FINE, 1.0),
        ("texture-wall-stripes", lines::WALL_STRIPES, 1.0),
        ("texture-map-hatching", lines::map_hatching(40.0), 1.0),
    ];
    for (name, pattern, scale) in cases {
        common::check_golden(name, &texture::line_pattern(&pattern, scale));
    }
}

#[test]
fn line_tiles_hold_whole_periods() {
    // 45°, 8 px: 8 √2 = 11.31 px along X; three periods are 33.94 px, so the tile is 34 px.
    let tile = texture::line_pattern(&lines::JOURNAL_EMPTY_SLOT, 1.0);
    assert_eq!((tile.width(), tile.height()), (34, 34));
    // 0°: one column; 4 px down.
    let tile = texture::line_pattern(&lines::PAPER_LINES, 1.0);
    assert_eq!((tile.width(), tile.height()), (1, 4));
    // 90°, 2.5 px: two periods in 5 px.
    let tile = texture::line_pattern(&lines::PAGE_EDGE_FINE, 1.0);
    assert_eq!((tile.width(), tile.height()), (5, 1));
}

#[test]
fn paper_lines_put_the_line_on_the_last_row() {
    let tile = texture::line_pattern(&lines::PAPER_LINES, 1.0);
    let alpha: Vec<u8> = tile.pixels().iter().map(|pixel| pixel.alpha()).collect();
    assert_eq!(alpha, [0, 0, 0, 13]);
}
