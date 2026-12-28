//! Tests of the text system: the fonts of the binary, shaping, measuring, line breaking,
//! capitals, bands, key cap metrics, the glyph cache and the CPU blend, with golden
//! pictures (`tests/golden/text-*.png`).

mod common;

use da_ui_model::{
    FontFamily, PointF, RectF, Rgba, TextBand, TextLine, TextMeasure, TextSpan, TextStyle,
};
use da_ui_rendering::Text;
use da_ui_rendering::text::{LINE_HEIGHT_EM, Paragraph};
use tiny_skia::{Mask, Pixmap};

const SAMPLE: &str = "¡ÁÉÍÓÚ Ñandú! ¿Pingüino?";
const INK: Rgba = Rgba::rgb(0x2b, 0x1d, 0x0e);
const PAPER: Rgba = Rgba::rgb(0xe6, 0xd2, 0xa4);
const LIGHT: Rgba = Rgba::rgb(0xf2, 0xe8, 0xd5);
const PANEL: Rgba = Rgba::rgb(0x22, 0x1c, 0x16);
const GOLD_BAND: Rgba = Rgba {
    r: 0xd9,
    g: 0xa4,
    b: 0x41,
    a: 0x8c,
};

fn style(family: FontFamily, weight: u16, size_px: f32, letter_spacing_em: f32) -> TextStyle {
    TextStyle {
        family,
        weight,
        size_px,
        letter_spacing_em,
    }
}

fn span(text: &str, style: TextStyle, color: Rgba) -> TextSpan {
    TextSpan {
        text: text.to_owned(),
        style,
        color,
        band: None,
    }
}

fn line(x: f32, y: f32, spans: Vec<TextSpan>, max_width: Option<f32>) -> TextLine {
    TextLine {
        origin: PointF::new(x, y),
        spans,
        max_width,
    }
}

fn canvas(width: u32, height: u32, color: Rgba) -> Pixmap {
    let mut pixmap = Pixmap::new(width, height).expect("the size is not zero");
    pixmap.fill(tiny_skia::Color::from_rgba8(
        color.r, color.g, color.b, color.a,
    ));
    pixmap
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

fn draw_on_clear(text: &Text, style: &TextStyle) -> u64 {
    let mut pixmap = Pixmap::new(640, 64).expect("the size is not zero");
    let sample = line(8.0, 8.0, vec![span(SAMPLE, *style, INK)], None);
    text.draw_line(&mut pixmap.as_mut(), &sample, None);
    ink(&pixmap)
}

#[test]
fn each_font_draws_the_spanish_sample() {
    let text = Text::new();
    let titles = draw_on_clear(&text, &style(FontFamily::JosefinSans, 700, 32.0, 0.1));
    let regular = draw_on_clear(&text, &style(FontFamily::Alegreya, 400, 32.0, 0.0));
    let bold = draw_on_clear(&text, &style(FontFamily::Alegreya, 800, 32.0, 0.0));
    let items = draw_on_clear(&text, &style(FontFamily::Spectral, 500, 32.0, 0.0));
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
fn spanish_capitals_have_glyphs_in_each_font() {
    assert_eq!("acción".to_uppercase(), "ACCIÓN");
    assert_eq!("¿sí?".to_uppercase(), "¿SÍ?");
    assert_eq!(
        "pingüino, ñandú, ¡ay!".to_uppercase(),
        "PINGÜINO, ÑANDÚ, ¡AY!"
    );
    let text = Text::new();
    let letters = "ÁÉÍÓÚÜÑ¡¿áéíóúüñ…";
    for family in [
        FontFamily::JosefinSans,
        FontFamily::Alegreya,
        FontFamily::Spectral,
    ] {
        let shaped = text.shape_line(letters, &style(family, 500, 16.0, 0.0), None);
        assert_eq!(shaped.glyphs.len(), letters.chars().count(), "{family:?}");
        assert!(
            !shaped.glyphs.contains(&0),
            "{family:?} has no glyph for a letter: {:?}",
            shaped.glyphs
        );
    }
}

/// The Japanese game files: the letters come from the font for them in each family.
#[test]
fn japanese_letters_have_glyphs_in_each_font() {
    let text = Text::new();
    for family in [
        FontFamily::JosefinSans,
        FontFamily::Alegreya,
        FontFamily::Spectral,
    ] {
        for weight in [400, 700] {
            let shaped =
                text.shape_line("ようやく話を聞…ヨ", &style(family, weight, 16.0, 0.0), None);
            assert!(!shaped.glyphs.contains(&0), "{family:?} {weight}");
        }
    }
}

/// A text has its shaped widths (with no shaping) only after a measure shaped it, and they
/// are the widths that the measure gives; the HUD painter gives the widths of its text
/// (the text warm-up of the journal measures with them, through the painter).
#[test]
fn the_shaped_widths_come_after_a_measure_and_through_the_painter() {
    let text = std::rc::Rc::new(Text::new());
    let painter = da_ui_rendering::hud::Painter::new(std::rc::Rc::clone(&text));
    let regular = style(FontFamily::JosefinSans, 400, 20.0, 0.0);
    let parts = [0..6, 6..12];
    let measures: [&dyn TextMeasure; 2] = [text.as_ref(), &painter];
    for measure in measures {
        assert_eq!(measure.shaped_width(SAMPLE, &regular), None);
        assert_eq!(measure.shaped_widths(SAMPLE, &parts, &regular), None);
    }
    let width = text.width(SAMPLE, &regular);
    let widths = text.widths(SAMPLE, &parts, &regular);
    for measure in measures {
        assert_eq!(measure.shaped_width(SAMPLE, &regular), Some(width));
        assert_eq!(
            measure.shaped_widths(SAMPLE, &parts, &regular),
            Some(widths.clone())
        );
    }
}

#[test]
fn letter_spacing_makes_the_line_wider() {
    let text = Text::new();
    let tight = text.width(SAMPLE, &style(FontFamily::JosefinSans, 700, 32.0, 0.0));
    let spaced = text.width(SAMPLE, &style(FontFamily::JosefinSans, 700, 32.0, 0.1));
    assert!(spaced > tight);
}

#[test]
fn a_long_name_ends_in_an_ellipsis() {
    let text = Text::new();
    let item = style(FontFamily::Spectral, 500, 16.0, 0.08);
    let name = "AMETRALLADORA DE LA LEGIÓN EXTRANJERA";
    let max_width = 120.0;
    let full = text.shape_line(name, &item, None);
    let cut = text.shape_line(name, &item, Some(max_width));
    let ellipsis = text.shape_line("\u{2026}", &item, None);
    assert!(full.width > max_width);
    assert!(cut.width <= max_width);
    assert!(cut.glyphs.len() < full.glyphs.len());
    assert_eq!(cut.glyphs.last(), ellipsis.glyphs.first());
}

#[test]
fn spans_give_glyph_ranges_and_bands() {
    let text = Text::new();
    let regular = style(FontFamily::Alegreya, 400, 16.0, 0.0);
    let caps = style(FontFamily::Alegreya, 800, 16.0, 0.0);
    let mut word = span("MARCUS", caps, INK);
    word.band = Some(TextBand {
        color: GOLD_BAND,
        top_em: 0.7,
        bottom_em: 1.2,
    });
    let sample = line(
        10.0,
        20.0,
        vec![
            span("Habla con ", regular, INK),
            word,
            span(" ya.", regular, INK),
        ],
        None,
    );
    let layout = text.layout_line(&sample);
    let ranges: Vec<(f32, f32)> = layout
        .span_ranges
        .iter()
        .map(|range| range.expect("each span has glyphs"))
        .collect();
    assert!(ranges[0].1 <= ranges[1].0 + 0.01, "{ranges:?}");
    assert!(ranges[1].1 <= ranges[2].0 + 0.01, "{ranges:?}");
    let word_width = text.width("MARCUS", &caps);
    assert!((ranges[1].1 - ranges[1].0 - word_width).abs() < 0.5);
    assert_eq!(layout.bands.len(), 1);
    let band = layout.bands[0];
    assert_eq!(band.color, GOLD_BAND);
    assert!((band.rect.x - (10.0 + ranges[1].0)).abs() < 0.01);
    assert!((band.rect.y - (20.0 + 0.7 * 16.0)).abs() < 0.01);
    assert!((band.rect.height - 0.5 * 16.0).abs() < 0.01);
    let whole = text.width("Habla con ", &regular) + word_width + text.width(" ya.", &regular);
    assert!(
        (layout.width - whole).abs() < 0.5,
        "{} {whole}",
        layout.width
    );
}

#[test]
fn cap_metrics_come_from_the_fonts() {
    let text = Text::new();
    for family in [
        FontFamily::JosefinSans,
        FontFamily::Alegreya,
        FontFamily::Spectral,
    ] {
        let metrics = text.cap_metrics(family, 600);
        assert!(
            (0.5..0.8).contains(&metrics.cap_height_em),
            "{family:?} {metrics:?}"
        );
        assert!(
            metrics.baseline_em > metrics.cap_height_em && metrics.baseline_em < LINE_HEIGHT_EM,
            "{family:?} {metrics:?}"
        );
    }
    let label = style(FontFamily::JosefinSans, 600, 12.0, 0.0);
    let bounds = RectF::new(100.0, 50.0, 24.0, 22.0);
    let origin = text.cap_centered_origin("W", &label, bounds);
    let metrics = text.font_metrics(&label);
    let cap_middle = origin.y + metrics.baseline - metrics.cap_height / 2.0;
    assert!((cap_middle - 61.0).abs() < 0.01);
    assert!((origin.x + text.width("W", &label) / 2.0 - 112.0).abs() < 0.01);
}

fn bubble_paragraph(text: &Text) -> (Vec<TextSpan>, Paragraph) {
    let regular = style(FontFamily::Alegreya, 400, 15.0, 0.0);
    let caps = style(FontFamily::Alegreya, 800, 15.0, 0.0);
    let mut word = span("ÍDOLO", caps, INK);
    word.band = Some(TextBand {
        color: GOLD_BAND,
        top_em: 0.75,
        bottom_em: 1.25,
    });
    let spans = vec![
        span("¿Buscas el ", regular, INK),
        word,
        span(
            " de oro? Está en el templo, más allá del río. ¡Ten cuidado con las serpientes!\nAdiós.",
            regular,
            INK,
        ),
    ];
    let paragraph = text.wrap(&spans, 200.0, 20.0);
    (spans, paragraph)
}

#[test]
fn paragraphs_break_at_words_and_keep_all_text() {
    let text = Text::new();
    let (spans, paragraph) = bubble_paragraph(&text);
    assert!(paragraph.lines.len() >= 4, "{paragraph:#?}");
    for row in &paragraph.lines {
        assert!(row.width <= 200.5, "{row:?}");
    }
    assert_eq!(
        paragraph.lines.last().map(|row| row.spans[0].text.as_str()),
        Some("Adiós.")
    );
    let all: String = spans.iter().map(|span| span.text.as_str()).collect();
    let words =
        |text: &str| -> Vec<String> { text.split_whitespace().map(str::to_owned).collect() };
    let joined: Vec<String> = paragraph
        .lines
        .iter()
        .flat_map(|row| {
            let line: String = row.spans.iter().map(|span| span.text.as_str()).collect();
            words(&line)
        })
        .collect();
    assert_eq!(joined, words(&all));
    let banded = paragraph
        .lines
        .iter()
        .flat_map(|row| &row.spans)
        .filter(|span| span.band.is_some())
        .count();
    assert_eq!(banded, 1);
    assert_eq!(paragraph.max_first_line(2), paragraph.lines.len() - 2);
    assert_eq!(paragraph.max_first_line(99), 0);
    let shown = paragraph.text_lines(PointF::new(0.0, 0.0), 1, 2);
    assert_eq!(shown.len(), 2);
    assert!((shown[1].origin.y - shown[0].origin.y - 20.0).abs() < 0.01);
    assert_eq!(shown[0].spans, paragraph.lines[1].spans);
}

#[test]
fn a_clear_mask_hides_the_text_and_a_full_mask_does_not() {
    let text = Text::new();
    let sample = line(
        4.0,
        4.0,
        vec![span(
            "Clip",
            style(FontFamily::Alegreya, 600, 20.0, 0.0),
            INK,
        )],
        None,
    );
    let mut hidden = Pixmap::new(80, 40).expect("the size is not zero");
    let clear = Mask::new(80, 40).expect("the size is not zero");
    text.draw_line(&mut hidden.as_mut(), &sample, Some(&clear));
    assert_eq!(ink(&hidden), 0);
    let mut full = Mask::new(80, 40).expect("the size is not zero");
    full.data_mut().fill(255);
    let mut masked = Pixmap::new(80, 40).expect("the size is not zero");
    text.draw_line(&mut masked.as_mut(), &sample, Some(&full));
    let mut free = Pixmap::new(80, 40).expect("the size is not zero");
    text.draw_line(&mut free.as_mut(), &sample, None);
    assert!(ink(&free) > 0);
    assert_eq!(masked.data(), free.data());
}

#[test]
fn the_glyph_cache_gives_the_same_images_after_a_clear() {
    let text = Text::new();
    let sample = line(
        0.25,
        0.0,
        vec![span("Ñ", style(FontFamily::Spectral, 500, 18.0, 0.0), INK)],
        None,
    );
    let key = text.layout_line(&sample).glyphs[0].key;
    let first = text.glyph_image(key).expect("Ñ has an image");
    text.set_device_pixel_ratio(2.0);
    let again = text.glyph_image(key).expect("Ñ has an image");
    assert_eq!(*first, *again);
    let space = line(
        0.0,
        0.0,
        vec![span(" ", style(FontFamily::Spectral, 500, 18.0, 0.0), INK)],
        None,
    );
    let space_key = text.layout_line(&space).glyphs[0].key;
    assert!(text.glyph_image(space_key).is_none());
}

#[test]
fn golden_titles_and_item_names() {
    let text = Text::new();
    let mut pixmap = canvas(260, 96, PANEL);
    let title = style(FontFamily::JosefinSans, 700, 16.0, 0.1);
    let item = style(FontFamily::Spectral, 500, 13.0, 0.08);
    let rows = [
        ("Opciones del juego".to_uppercase(), title),
        ("Diario de aventuras".to_uppercase(), title),
        ("Látigo de cuero".to_uppercase(), item),
        ("Llave de la pirámide".to_uppercase(), item),
    ];
    for (index, (label, style)) in rows.into_iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "four rows")]
        let y = 6.0 + 22.0 * index as f32;
        let row = line(8.0, y, vec![span(&label, style, LIGHT)], None);
        text.draw_line(&mut pixmap.as_mut(), &row, None);
    }
    common::check_golden("text-titles-items", &pixmap);
}

#[test]
fn golden_paragraph_with_weights_and_band() {
    let text = Text::new();
    let mut pixmap = canvas(216, 210, PAPER);
    let (_, paragraph) = bubble_paragraph(&text);
    for row in paragraph.text_lines(PointF::new(8.0, 4.0), 0, 7) {
        text.draw_line(&mut pixmap.as_mut(), &row, None);
    }
    let mut y = 4.0 + 20.0 * 7.0;
    for weight in [400, 600, 800] {
        let sample = line(
            8.0,
            y,
            vec![span(
                SAMPLE,
                style(FontFamily::Alegreya, weight, 14.0, 0.0),
                INK,
            )],
            None,
        );
        text.draw_line(&mut pixmap.as_mut(), &sample, None);
        y += 20.0;
    }
    common::check_golden("text-paragraph", &pixmap);
}

#[test]
fn golden_spectral_ellipsis_and_key_cap() {
    let text = Text::new();
    let mut pixmap = canvas(200, 76, PANEL);
    let item = style(FontFamily::Spectral, 500, 13.0, 0.08);
    let spanish = line(
        8.0,
        4.0,
        vec![span(
            SAMPLE,
            style(FontFamily::Spectral, 500, 14.0, 0.0),
            LIGHT,
        )],
        None,
    );
    text.draw_line(&mut pixmap.as_mut(), &spanish, None);
    let name = line(
        8.0,
        26.0,
        vec![span("AMETRALLADORA DE LA LEGIÓN EXTRANJERA", item, LIGHT)],
        Some(150.0),
    );
    text.draw_line(&mut pixmap.as_mut(), &name, None);
    let cap = RectF::new(8.0, 48.0, 24.0, 22.0);
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(0x3a, 0x31, 0x26, 0xff);
    pixmap.fill_rect(
        tiny_skia::Rect::from_xywh(cap.x, cap.y, cap.width, cap.height).expect("a valid rect"),
        &paint,
        tiny_skia::Transform::identity(),
        None,
    );
    let label = style(FontFamily::JosefinSans, 600, 12.0, 0.0);
    let origin = text.cap_centered_origin("Ñ", &label, cap);
    let key = TextLine {
        origin,
        spans: vec![span("Ñ", label, LIGHT)],
        max_width: None,
    };
    text.draw_line(&mut pixmap.as_mut(), &key, None);
    common::check_golden("text-spectral-ellipsis-key", &pixmap);
}

/// A47: the slanted Alegreya has the advances of the upright face and slanted glyphs (the
/// program has no italic file; the renderer slants the upright glyphs, as the browser did).
#[test]
fn alegreya_italic_slants_the_upright_glyphs() {
    let text = Text::new();
    let upright = style(FontFamily::Alegreya, 400, 30.0, 0.0);
    let italic = style(FontFamily::AlegreyaItalic, 400, 30.0, 0.0);
    assert!((text.width("Hola", &upright) - text.width("Hola", &italic)).abs() < 0.01);
    let draw = |style| {
        let mut pixmap = Pixmap::new(120, 50).expect("the size is not zero");
        let sample = line(4.0, 4.0, vec![span("l", style, INK)], None);
        text.draw_line(&mut pixmap.as_mut(), &sample, None);
        pixmap
    };
    let (a, b) = (draw(upright), draw(italic));
    assert_ne!(a.data(), b.data(), "the italic glyph is slanted");
}

#[test]
fn widths_of_words_match_each_word_alone_in_all_paragraphs() {
    let text = Text::new();
    let words = "Indy talks to the Sheriff about the old WHIP,\nthen the map:\n\n12 zones.\r\nSo\u{2029}far.";
    let ranges: Vec<std::ops::Range<usize>> = words
        .split([' ', '\n', '\r', '\u{2029}'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let start = word.as_ptr() as usize - words.as_ptr() as usize;
            start..start + word.len()
        })
        .collect();
    for style in [
        style(FontFamily::Spectral, 400, 18.0, 0.0),
        style(FontFamily::JosefinSans, 700, 13.0, 0.1),
    ] {
        let together = text.widths(words, &ranges, &style);
        for (range, width) in ranges.iter().zip(together) {
            let alone = text.width(&words[range.clone()], &style);
            assert!(
                (width - alone).abs() < 0.5,
                "{:?}: {width} together, {alone} alone",
                &words[range.clone()]
            );
        }
    }
}

#[test]
fn a_wrapped_talk_fits_its_width_after_each_line_end() {
    let text = Text::new();
    let regular = style(FontFamily::Alegreya, 400, 24.0, 0.0);
    let caps = style(FontFamily::Alegreya, 700, 24.0, 0.0);
    let talk = "¿Sabes cómo usar los objetos que vayas encontrando?\nPor ejemplo, para abrir una \
                puerta tienes que COGER la llave adecuada de la lista de objetos con el ratón y \
                hacer CLIC sobre la puerta.";
    let max_width = 360.0;
    let lines = da_ui_model::journal::wrap_text(talk, max_width, &regular, &caps, &text);
    assert!(lines.len() >= 5, "{lines:?}");
    for line in lines {
        let width = text.width(&talk[line.clone()], &regular);
        assert!(width <= max_width + 1.0, "{:?}: {width}", &talk[line]);
    }
}

/// The shaper thread of `TextMeasure::prepare` loads the fonts in the same order, so its
/// shapes give the same widths and glyph keys (with the font ids) as shapes made here.
#[test]
fn prepared_texts_measure_and_draw_as_texts_shaped_here() {
    let prepared = Text::new();
    let here = Text::new();
    let words = "Indy talks to the Sheriff about the old WHIP,\nthen the map: ¡Ñandú!";
    let ranges = [0..4, 5..10, 49..53, 63..70];
    let styles = [
        style(FontFamily::Alegreya, 400, 24.0, 0.0),
        style(FontFamily::AlegreyaItalic, 700, 18.0, 0.05),
        style(FontFamily::Mono, 400, 13.0, 0.0),
    ];
    for style in &styles {
        assert!(prepared.prepare(words, style), "the shaper starts");
    }
    let start = std::time::Instant::now();
    while prepared.preparing() {
        assert!(start.elapsed().as_secs() < 30, "the shaper ends its work");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    for style in &styles {
        assert_eq!(
            prepared.widths(words, &ranges, style),
            here.widths(words, &ranges, style)
        );
        for paragraph in words.split('\n') {
            let line = TextLine {
                origin: PointF::new(3.0, 4.0),
                spans: vec![TextSpan {
                    text: paragraph.to_owned(),
                    style: *style,
                    color: INK,
                    band: None,
                }],
                max_width: None,
            };
            assert_eq!(
                prepared.layout_line(&line).glyphs,
                here.layout_line(&line).glyphs
            );
        }
    }
}

/// The glyph images of the thread of `make_later` are those that the UI thread makes, and a
/// line that is sent is not sent again while the thread works or once its glyphs are kept.
#[test]
fn the_glyph_thread_makes_the_glyph_images_of_the_ui_thread() {
    let (made, here) = (Text::new(), Text::new());
    let lines: Vec<TextLine> = [
        (FontFamily::Alegreya, 400, 24.0, 3.25),
        (FontFamily::AlegreyaItalic, 700, 18.0, 7.5),
        (FontFamily::JosefinSans, 600, 40.0, 0.6),
    ]
    .into_iter()
    .map(|(family, weight, size, x)| {
        line(
            x,
            5.0,
            vec![span(SAMPLE, style(family, weight, size, 0.0), INK)],
            None,
        )
    })
    .collect();
    for line in &lines {
        assert!(made.make_later(line), "the thread starts");
        assert!(made.make_later(line), "the line waits");
    }
    let start = std::time::Instant::now();
    while made.take_made() {
        assert!(start.elapsed().as_secs() < 30, "the thread ends its work");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    for line in &lines {
        assert!(made.make_later(line), "the glyphs are kept");
        assert!(!made.take_made(), "nothing was sent again");
        let glyphs = made.layout_line(line).glyphs;
        assert_eq!(glyphs, here.layout_line(line).glyphs);
        for glyph in glyphs {
            assert_eq!(made.glyph_image(glyph.key), here.glyph_image(glyph.key));
        }
    }
}
