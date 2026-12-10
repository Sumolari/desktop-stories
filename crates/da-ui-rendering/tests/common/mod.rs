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
