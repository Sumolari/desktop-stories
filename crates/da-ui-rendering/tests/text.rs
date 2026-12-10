//! Phase 0 test of the CPU text stack: `cosmic-text` shapes the fonts in the binary and draws
//! them into a `tiny-skia` pixmap.
//!
//! Set `DA_UI_RENDERING_PNG_DIR` to a folder to get the pictures as PNG files.

use da_ui_model::{FontFamily, Rgba, TextMeasure, TextStyle};
use da_ui_rendering::Text;
use tiny_skia::Pixmap;

const SAMPLE: &str = "¡ÁÉÍÓÚ Ñandú! ¿Pingüino?";
const INK: Rgba = Rgba {
    r: 0x2b,
    g: 0x1d,
    b: 0x0e,
    a: 0xff,
};

fn style(family: FontFamily, weight: u16, letter_spacing_em: f32) -> TextStyle {
    TextStyle {
        family,
        weight,
        size_px: 32.0,
        letter_spacing_em,
    }
}

/// The sum of the alpha of all pixels.
fn ink(pixmap: &Pixmap) -> u64 {
    pixmap
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|[_, _, _, alpha]| u64::from(*alpha))
        .sum()
}

fn draw(text: &Text, style: &TextStyle, name: &str) -> u64 {
    let mut pixmap = Pixmap::new(640, 64).expect("the size is not zero");
    text.draw_line(&mut pixmap, SAMPLE, style, 8.0, 8.0, INK, None);
    if let Some(folder) = std::env::var_os("DA_UI_RENDERING_PNG_DIR") {
        let folder = std::path::PathBuf::from(folder);
        std::fs::create_dir_all(&folder).expect("the PNG folder can be made");
        pixmap
            .save_png(folder.join(format!("{name}.png")))
            .expect("the PNG can be written");
    }
    ink(&pixmap)
}

#[test]
fn each_font_draws_the_spanish_sample() {
    let text = Text::new();
    let titles = draw(
        &text,
        &style(FontFamily::JosefinSans, 700, 0.1),
        "josefin-sans-700",
    );
    let regular = draw(
        &text,
        &style(FontFamily::Alegreya, 400, 0.0),
        "alegreya-400",
    );
    let bold = draw(
        &text,
        &style(FontFamily::Alegreya, 800, 0.0),
        "alegreya-800",
    );
    let items = draw(
        &text,
        &style(FontFamily::Spectral, 500, 0.0),
        "spectral-500",
    );
    println!(
        "ink: Josefin Sans 700 {titles}, Alegreya 400 {regular}, Alegreya 800 {bold}, Spectral 500 {items}"
    );
    for (name, value) in [
        ("Josefin Sans 700", titles),
        ("Alegreya 400", regular),
        ("Alegreya 800", bold),
        ("Spectral 500", items),
    ] {
        assert!(value > 0, "{name} draws no ink");
    }
    assert!(
        bold > regular,
        "the weight axis does nothing: 800 has {bold}, 400 has {regular}"
    );
}

#[test]
fn letter_spacing_makes_the_line_wider() {
    let text = Text::new();
    let tight = text.width(SAMPLE, &style(FontFamily::JosefinSans, 700, 0.0));
    let spaced = text.width(SAMPLE, &style(FontFamily::JosefinSans, 700, 0.1));
    println!("Josefin Sans 700 width: {tight} px, with 0.1em: {spaced} px");
    assert!(spaced > tight);
}

#[test]
fn a_long_name_ends_in_an_ellipsis() {
    let text = Text::new();
    let item = TextStyle {
        family: FontFamily::Spectral,
        weight: 500,
        size_px: 16.0,
        letter_spacing_em: 0.08,
    };
    let name = "AMETRALLADORA DE LA LEGIÓN EXTRANJERA";
    let max_width = 120.0;
    let full = text.shape_line(name, &item, None);
    let cut = text.shape_line(name, &item, Some(max_width));
    let ellipsis = text.shape_line("\u{2026}", &item, None);
    println!(
        "full {} px ({} glyphs), cut {} px ({} glyphs)",
        full.width,
        full.glyphs.len(),
        cut.width,
        cut.glyphs.len()
    );
    assert!(full.width > max_width);
    assert!(cut.width <= max_width);
    assert!(cut.glyphs.len() < full.glyphs.len());
    assert_eq!(cut.glyphs.last(), ellipsis.glyphs.first());
}
