//! Golden image check for the integration tests.
//!
//! A golden file is `tests/golden/<name>.png`. Set `DA_UI_GOLDEN_BLESS=1` to write or replace it.

use std::path::PathBuf;

const BLESS_VAR: &str = "DA_UI_GOLDEN_BLESS";

/// Compares `pixels` with `tests/golden/<name>.png` byte for byte (decoded RGBA).
///
/// # Panics
///
/// When the file is missing, cannot be read, or its pixels are not the same.
pub fn check_golden(name: &str, pixels: &tiny_skia::Pixmap) {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "tests",
        "golden",
        &format!("{name}.png"),
    ]
    .iter()
    .collect();
    if std::env::var(BLESS_VAR).is_ok_and(|value| value == "1") {
        pixels
            .save_png(&path)
            .unwrap_or_else(|error| panic!("cannot write {}: {error}", path.display()));
        return;
    }
    assert!(
        path.exists(),
        "golden file {} is missing; run the test with {BLESS_VAR}=1 to write it",
        path.display()
    );
    let expected = tiny_skia::Pixmap::load_png(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    assert_eq!(
        (expected.width(), expected.height()),
        (pixels.width(), pixels.height()),
        "golden {name}: the size is not the same; run with {BLESS_VAR}=1 if the change is correct"
    );
    if expected.data() != pixels.data() {
        let different = expected
            .pixels()
            .iter()
            .zip(pixels.pixels())
            .filter(|(a, b)| a != b)
            .count();
        panic!(
            "golden {name}: {different} pixels are not the same; run with {BLESS_VAR}=1 if the change is correct"
        );
    }
}

/// The picture of [`da_ui_model::TextureId::Holocron`].
///
/// # Panics
///
/// When the picture cannot be read.
#[allow(dead_code, reason = "only the tests with holograms use it")]
pub fn holocron() -> da_ui_rendering::Texture {
    let png = include_bytes!("../../art/holocron-cube.png");
    let pixmap = tiny_skia::Pixmap::decode_png(png).expect("the holocron");
    let rgba = pixmap.pixels().iter().flat_map(|pixel| {
        let color = pixel.demultiply();
        [color.red(), color.green(), color.blue(), color.alpha()]
    });
    da_ui_rendering::Texture::new(pixmap.width(), pixmap.height(), rgba.collect())
        .expect("a texture")
}

/// An atlas with `rows` rows of tiles: a diamond in each tile, a shade for each tile number (no
/// art of the original games).
///
/// # Panics
///
/// When the size of the atlas is not a `u32`.
#[allow(dead_code, reason = "only the tests with tiles use it")]
pub fn tiles(rows: usize) -> da_ui_rendering::Texture {
    const TILE: usize = 32;
    let columns = da_ui_model::hud::TILES_PER_ROW as usize;
    let (width, height) = (columns * TILE, rows * TILE);
    let mut rgba = vec![0; width * height * 4];
    for tile in 0..columns * rows {
        #[expect(clippy::cast_possible_truncation, reason = "tile numbers are small")]
        let shade = (tile * 37 % 200) as u8;
        let (left, top) = ((tile % columns) * TILE, (tile / columns) * TILE);
        for y in 0..TILE {
            for x in 0..TILE {
                if x.abs_diff(16) + y.abs_diff(16) > 13 {
                    continue;
                }
                let at = ((top + y) * width + left + x) * 4;
                let edge = x.abs_diff(16) + y.abs_diff(16) > 11;
                let pixel = if edge {
                    [0x2A, 0x1D, 0x10, 255]
                } else {
                    [255 - shade, 80 + shade / 2, shade, 255]
                };
                rgba[at..at + 4].copy_from_slice(&pixel);
            }
        }
    }
    da_ui_rendering::Texture::new(
        u32::try_from(width).unwrap(),
        u32::try_from(height).unwrap(),
        rgba,
    )
    .expect("the atlas size")
}
