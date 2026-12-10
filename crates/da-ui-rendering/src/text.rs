//! The fonts of the UI, and text shaping and drawing with `cosmic-text`.

use std::cell::RefCell;
use std::sync::Arc;

use cosmic_text::fontdb::{Database, Source};
use cosmic_text::{
    Attrs, Buffer, Color, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, Metrics, Shaping,
    SwashCache, Weight, Wrap,
};
use da_ui_model::{FontFamily, Rgba, TextMeasure, TextStyle};
use tiny_skia::{Paint, Pixmap, Rect, Transform};

const JOSEFIN_SANS: &[u8] = include_bytes!("../fonts/josefin-sans/JosefinSans-wght.ttf");
const ALEGREYA: &[u8] = include_bytes!("../fonts/alegreya/Alegreya-wght.ttf");
const SPECTRAL: &[u8] = include_bytes!("../fonts/spectral/Spectral-Medium.ttf");

const LINE_HEIGHT_EM: f32 = 1.3;

/// One line of shaped text.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapedLine {
    /// The width in device pixels.
    pub width: f32,
    /// The glyph ids, from left to right.
    pub glyphs: Vec<u16>,
}

/// The three fonts of the UI with a shaping and glyph cache.
///
/// `cosmic-text` needs mutable access to shape text, but [`TextMeasure`] gives only shared
/// access, so the state is in a [`RefCell`].
pub struct Text {
    state: RefCell<State>,
}

struct State {
    fonts: FontSystem,
    glyphs: SwashCache,
    josefin_sans: String,
    alegreya: String,
    spectral: String,
}

impl Default for Text {
    fn default() -> Self {
        Self::new()
    }
}

impl Text {
    /// Loads the three fonts from the binary. No system font is loaded.
    ///
    /// # Panics
    ///
    /// If a font in the binary has no family name (a build error).
    #[must_use]
    pub fn new() -> Self {
        let mut db = Database::new();
        let mut family_of = |bytes: &'static [u8]| {
            let id = db.load_font_source(Source::Binary(Arc::new(bytes)))[0];
            db.face(id).expect("the font was just loaded").families[0]
                .0
                .clone()
        };
        let josefin_sans = family_of(JOSEFIN_SANS);
        let alegreya = family_of(ALEGREYA);
        let spectral = family_of(SPECTRAL);
        Self {
            state: RefCell::new(State {
                fonts: FontSystem::new_with_locale_and_db("es-ES".to_owned(), db),
                glyphs: SwashCache::new(),
                josefin_sans,
                alegreya,
                spectral,
            }),
        }
    }

    /// Shapes `text` on one line. With `max_width`, a line that is too wide ends in "…".
    #[must_use]
    pub fn shape_line(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> ShapedLine {
        let state = &mut *self.state.borrow_mut();
        let buffer = state.line_buffer(text, style, max_width);
        let mut line = ShapedLine {
            width: 0.0,
            glyphs: Vec::new(),
        };
        for run in buffer.layout_runs() {
            line.width = line.width.max(run.line_w);
            line.glyphs
                .extend(run.glyphs.iter().map(|glyph| glyph.glyph_id));
        }
        line
    }

    /// Draws `text` on one line into `pixmap`; `(x, y)` is the top left corner of the line box.
    /// With `max_width`, a line that is too wide ends in "…".
    #[expect(
        clippy::too_many_arguments,
        reason = "phase 0 test entry; the scene item replaces it in phase 2"
    )]
    #[expect(
        clippy::cast_precision_loss,
        reason = "glyph pixel positions are far below 2^24"
    )]
    pub fn draw_line(
        &self,
        pixmap: &mut Pixmap,
        text: &str,
        style: &TextStyle,
        x: f32,
        y: f32,
        color: Rgba,
        max_width: Option<f32>,
    ) {
        let state = &mut *self.state.borrow_mut();
        let mut buffer = state.line_buffer(text, style, max_width);
        let color = Color::rgba(color.r, color.g, color.b, color.a);
        let mut paint = Paint {
            anti_alias: false,
            ..Paint::default()
        };
        buffer.draw(
            &mut state.fonts,
            &mut state.glyphs,
            color,
            |left, top, width, height, color| {
                let Some(rect) =
                    Rect::from_xywh(x + left as f32, y + top as f32, width as f32, height as f32)
                else {
                    return;
                };
                paint.set_color_rgba8(color.r(), color.g(), color.b(), color.a());
                pixmap.fill_rect(rect, &paint, Transform::identity(), None);
            },
        );
    }
}

impl TextMeasure for Text {
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        self.shape_line(text, style, None).width
    }
}

impl State {
    fn line_buffer(&mut self, text: &str, style: &TextStyle, max_width: Option<f32>) -> Buffer {
        let family = match style.family {
            FontFamily::JosefinSans => &self.josefin_sans,
            FontFamily::Alegreya => &self.alegreya,
            FontFamily::Spectral => &self.spectral,
        };
        let attrs = Attrs::new()
            .family(Family::Name(family))
            .weight(Weight(style.weight))
            .letter_spacing(style.letter_spacing_em);
        let metrics = Metrics::new(style.size_px, style.size_px * LINE_HEIGHT_EM);
        let mut buffer = Buffer::new(&mut self.fonts, metrics);
        buffer.set_wrap(Wrap::None);
        buffer.set_size(max_width, None);
        if max_width.is_some() {
            buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        }
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        buffer
    }
}
