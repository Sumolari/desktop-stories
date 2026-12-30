//! The fonts of the UI, and text shaping, measuring and drawing with `cosmic-text`
//! (section 4 of `docs/ui-rework/rust-ui-plan.md`).
//!
//! [`Text`] keeps one `FontSystem` with the fonts of the binary, a cache of shaped
//! lines and paragraphs, and one glyph image cache for the two back ends. The CPU back end
//! calls [`Text::draw_line`]; the GPU back end calls [`Text::layout_line`] and
//! [`Text::glyph_image`] and puts the same glyph images in its atlas.
//!
//! The line box: a line is `LINE_HEIGHT_EM` × (largest span size) high, and the glyphs are
//! centered in it (ascent + descent in the middle, as CSS half-leading).

mod glyph_maker;
mod glyphs;
mod paragraph;
mod shaper;

use std::cell::RefCell;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use cosmic_text::fontdb::{Database, Source};
use cosmic_text::{
    Attrs, Buffer, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, LayoutGlyph, Metrics,
    Shaping, Style, SwashCache, Weight, Wrap,
};
use da_ui_model::{
    FontFamily, IntRect, PointF, RectF, Rgba, TextLine, TextMeasure, TextSpan, TextStyle,
};
use rustc_hash::FxHashMap as HashMap;
use tiny_skia::{Mask, Paint, PixmapMut, Rect, Transform};

pub use glyphs::{GlyphImage, GlyphKey, GlyphPixels};
pub use paragraph::{Paragraph, ParagraphLine};

/// The font of the texts of the UI, also for the page of the file server.
pub const JOSEFIN_SANS: &[u8] = include_bytes!("../../fonts/josefin-sans/JosefinSans-wght.ttf");
const ALEGREYA: &[u8] = include_bytes!("../../fonts/alegreya/Alegreya-wght.ttf");
const SPECTRAL: &[u8] = include_bytes!("../../fonts/spectral/Spectral-Medium.ttf");
/// The font of the codes and the numbers.
pub const MONO: &[u8] = include_bytes!("../../fonts/jetbrains-mono/JetBrainsMono-wght.ttf");
/// The letters that no other font has: the texts of the Japanese game files.
const JAPANESE: &[u8] = include_bytes!("../../fonts/mplus-1p/MPLUS1p-Medium.ttf");

/// The height of the line box of a [`TextLine`], in em of its largest span.
pub const LINE_HEIGHT_EM: f32 = 1.3;

/// When a cache has this many entries, it is cleared before the next entry.
const CACHE_LIMIT: usize = 4096;

/// One line of shaped text.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapedLine {
    /// The width in device pixels.
    pub width: f32,
    /// The glyph ids, from left to right.
    pub glyphs: Vec<u16>,
}

/// The vertical metrics of a style, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    /// From the baseline up to the top of the alignment box.
    pub ascent: f32,
    /// From the baseline down to the bottom of the alignment box (positive).
    pub descent: f32,
    /// From the baseline up to the top of the capitals.
    pub cap_height: f32,
    /// The height of the line box of a one-style [`TextLine`].
    pub line_height: f32,
    /// From the top of that line box down to the baseline.
    pub baseline: f32,
}

/// [`FontMetrics`] in em of the font size, for a family and weight. Key caps use it to put
/// the capitals in the middle of the cap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapMetrics {
    /// From the top of the line box ([`LINE_HEIGHT_EM`] high) down to the baseline.
    pub baseline_em: f32,
    /// From the baseline up to the top of the capitals.
    pub cap_height_em: f32,
}

/// One glyph of a [`LineLayout`], on whole device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    pub key: GlyphKey,
    /// The pen position of the glyph: add the image `left` and subtract the image `top`.
    pub x: i32,
    pub y: i32,
    pub color: Rgba,
}

/// A band behind the glyphs of a span, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedBand {
    pub rect: RectF,
    pub color: Rgba,
}

/// A [`TextLine`] made ready to draw: first the bands, then the glyphs.
#[derive(Clone, Debug, PartialEq)]
pub struct LineLayout {
    pub bands: Vec<PlacedBand>,
    pub glyphs: Vec<PlacedGlyph>,
    /// The width of the line (after the ellipsis, if any).
    pub width: f32,
    /// The x range of the glyphs of each span, from the line origin. `None` if the span has
    /// no glyph (empty, or cut by the ellipsis).
    pub span_ranges: Vec<Option<(f32, f32)>>,
}

/// The fonts of the UI with the shaping and glyph caches.
///
/// `cosmic-text` needs mutable access to shape text, but [`TextMeasure`] gives only shared
/// access, so the state is in a [`RefCell`].
pub struct Text {
    state: RefCell<State>,
    /// [`TextMeasure::cache_id`].
    id: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct StyleKey {
    family: FontFamily,
    weight: u16,
    size_bits: u32,
    letter_spacing_bits: u32,
}

impl StyleKey {
    fn new(style: &TextStyle) -> Self {
        Self {
            family: style.family,
            weight: style.weight,
            size_bits: style.size_px.to_bits(),
            letter_spacing_bits: style.letter_spacing_em.to_bits(),
        }
    }

    fn size(self) -> f32 {
        f32::from_bits(self.size_bits)
    }
}

/// The key of a shaped line or paragraph: the text and style of each span and the width.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct RunKey {
    spans: Vec<(String, StyleKey)>,
    width_bits: Option<u32>,
}

impl RunKey {
    fn new<'a>(
        spans: impl IntoIterator<Item = (&'a str, &'a TextStyle)>,
        width: Option<f32>,
    ) -> Self {
        Self {
            spans: spans
                .into_iter()
                .map(|(text, style)| (text.to_owned(), StyleKey::new(style)))
                .collect(),
            width_bits: width.map(f32::to_bits),
        }
    }

    fn max_size(&self) -> f32 {
        self.spans
            .iter()
            .map(|(_, style)| style.size())
            .fold(0.0, f32::max)
    }
}

/// A shaped line in line coordinates: x from the line start, y from the baseline.
struct LineShape {
    width: f32,
    /// From the top of the line box down to the baseline.
    baseline: f32,
    /// The glyphs; `metadata` is the span index.
    glyphs: Vec<LayoutGlyph>,
    /// The pixels of the glyph images, from the whole pixel of the line origin
    /// ([`Text::glyphs_area`]).
    ink: OnceLock<IntRect>,
}

struct State {
    fonts: FontSystem,
    scaler: SwashCache,
    josefin_sans: String,
    alegreya: String,
    spectral: String,
    mono: String,
    lines: HashMap<RunKey, Arc<LineShape>>,
    paragraphs: HashMap<RunKey, Arc<Vec<paragraph::LineRange>>>,
    glyphs: HashMap<GlyphKey, Option<Arc<GlyphImage>>>,
    device_pixel_ratio: f32,
    /// Made at the first [`TextMeasure::prepare`]; `Err` when there is no thread for it.
    shaper: Option<Result<shaper::Shaper, ()>>,
    /// Made at the first [`Text::make_later`]; `Err` when there is no thread for it.
    glyph_maker: Option<Result<glyph_maker::GlyphMaker, ()>>,
}

impl Default for Text {
    fn default() -> Self {
        Self::new()
    }
}

impl Text {
    /// Loads the five fonts from the binary. No system font is loaded.
    ///
    /// # Panics
    ///
    /// If a font in the binary has no family name (a build error).
    #[must_use]
    pub fn new() -> Self {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        Self {
            state: RefCell::new(State::new()),
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        }
    }

    /// Tells the device pixel ratio. When it changes, all caches are cleared (all sizes in
    /// the scene change, so no old entry is used again).
    pub fn set_device_pixel_ratio(&self, ratio: f32) {
        let state = &mut *self.state.borrow_mut();
        if state.device_pixel_ratio.to_bits() != ratio.to_bits() {
            state.device_pixel_ratio = ratio;
            state.clear_caches();
        }
    }

    /// Clears the shaped lines and paragraphs and the glyph images.
    pub fn clear_caches(&self) {
        self.state.borrow_mut().clear_caches();
    }

    /// Shapes `text` on one line. With `max_width`, a line that is too wide ends in "…".
    #[must_use]
    pub fn shape_line(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> ShapedLine {
        let shape = self
            .state
            .borrow_mut()
            .line(&RunKey::new([(text, style)], max_width));
        ShapedLine {
            width: shape.width,
            glyphs: shape.glyphs.iter().map(|glyph| glyph.glyph_id).collect(),
        }
    }

    /// Starts the thread of [`TextMeasure::prepare`] now, not at the first text: it loads
    /// its own fonts, and on the Apple TV HD (two cores) that slowed the frame of the first
    /// text to 9 ms.
    pub fn start_shaper(&self) {
        let state = &mut *self.state.borrow_mut();
        state.shaper.get_or_insert_with(shaper::Shaper::start);
    }

    /// The vertical metrics of `style` (from the font tables, at the weight of `style`).
    ///
    /// # Panics
    ///
    /// If the font of the binary has no glyph for "H" (a build error).
    #[must_use]
    pub fn font_metrics(&self, style: &TextStyle) -> FontMetrics {
        let state = &mut *self.state.borrow_mut();
        let shape = state.line(&RunKey::new([("H", style)], None));
        let glyph = shape.glyphs.first().expect("the fonts have a glyph for H");
        let font = state
            .fonts
            .get_font(glyph.font_id, glyph.font_weight)
            .expect("the glyph comes from a loaded font");
        let swash = font.as_swash();
        let coords: Vec<i16> = swash
            .variations()
            .normalized_coords([(u32::from_be_bytes(*b"wght"), f32::from(style.weight))])
            .collect();
        let metrics = swash.metrics(&coords).scale(style.size_px);
        let cap_height = if metrics.cap_height > 0.0 {
            metrics.cap_height
        } else {
            metrics.ascent * 0.7
        };
        FontMetrics {
            ascent: metrics.ascent,
            descent: metrics.descent,
            cap_height,
            line_height: style.size_px * LINE_HEIGHT_EM,
            baseline: shape.baseline,
        }
    }

    /// [`Text::font_metrics`] in em of the size, for `family` at `weight`.
    #[must_use]
    pub fn cap_metrics(&self, family: FontFamily, weight: u16) -> CapMetrics {
        const SIZE: f32 = 100.0;
        let metrics = self.font_metrics(&TextStyle {
            family,
            weight,
            size_px: SIZE,
            letter_spacing_em: 0.0,
        });
        CapMetrics {
            baseline_em: metrics.baseline / SIZE,
            cap_height_em: metrics.cap_height / SIZE,
        }
    }

    /// The origin of a one-line `text` in `style` so that it is centered in `bounds`:
    /// horizontally by its width, vertically by the middle of the capitals (key caps).
    #[must_use]
    pub fn cap_centered_origin(&self, text: &str, style: &TextStyle, bounds: RectF) -> PointF {
        let width = self.width(text, style);
        let metrics = self.font_metrics(style);
        let center = bounds.center();
        let baseline = center.y + metrics.cap_height / 2.0;
        PointF::new(center.x - width / 2.0, baseline - metrics.baseline)
    }

    /// Places the glyphs and bands of `line` in device pixels.
    #[must_use]
    pub fn layout_line(&self, line: &TextLine) -> LineLayout {
        let shape = self.state.borrow_mut().line(&line_key(line));
        let mut span_ranges: Vec<Option<(f32, f32)>> = vec![None; line.spans.len()];
        for glyph in &shape.glyphs {
            if let Some(range) = span_ranges.get_mut(glyph.metadata) {
                let (start, end) = (glyph.x, glyph.x + glyph.w);
                *range = Some(range.map_or((start, end), |(a, b)| (a.min(start), b.max(end))));
            }
        }
        let origin = line.origin;
        let bands = line
            .spans
            .iter()
            .zip(&span_ranges)
            .filter_map(|(span, range)| {
                let band = span.band?;
                let (start, end) = (*range)?;
                let size = span.style.size_px;
                Some(PlacedBand {
                    rect: RectF::new(
                        origin.x + start,
                        origin.y + band.top_em * size,
                        end - start,
                        (band.bottom_em - band.top_em) * size,
                    ),
                    color: band.color,
                })
            })
            .collect();
        let last = line.spans.len().saturating_sub(1);
        let glyphs = shape
            .glyphs
            .iter()
            .filter_map(|glyph| {
                let span = line.spans.get(glyph.metadata.min(last))?;
                let physical = glyph.physical((origin.x, origin.y + shape.baseline), 1.0);
                Some(PlacedGlyph {
                    key: GlyphKey(physical.cache_key),
                    x: physical.x,
                    y: physical.y,
                    color: span.color,
                })
            })
            .collect();
        LineLayout {
            bands,
            glyphs,
            width: shape.width,
            span_ranges,
        }
    }

    /// The pixels that the glyphs of `line` can change, measured once for each shape: a text
    /// that scrolls has a new origin in each frame. Each other subpixel offset of the origin
    /// moves and grows a glyph image by a pixel at most, and the area has room for that.
    #[must_use]
    pub fn glyphs_area(&self, line: &TextLine) -> IntRect {
        const ROOM: i32 = 2;
        let state = &mut *self.state.borrow_mut();
        let shape = state.line(&line_key(line));
        let (x, y) = (whole_px(line.origin.x), whole_px(line.origin.y));
        let ink = *shape.ink.get_or_init(|| {
            let at = (line.origin.x, line.origin.y + shape.baseline);
            shape
                .glyphs
                .iter()
                .filter_map(|glyph| {
                    let physical = glyph.physical(at, 1.0);
                    let image = state.glyph(GlyphKey(physical.cache_key))?;
                    Some(IntRect::new(
                        physical.x.saturating_add(image.left).saturating_sub(x),
                        physical.y.saturating_sub(image.top).saturating_sub(y),
                        image.width,
                        image.height,
                    ))
                })
                .fold(IntRect::new(0, 0, 0, 0), |area, glyph| area.union(&glyph))
        });
        if ink.width == 0 || ink.height == 0 {
            return IntRect::new(0, 0, 0, 0);
        }
        IntRect::new(
            ink.x.saturating_add(x).saturating_sub(ROOM),
            ink.y.saturating_add(y).saturating_sub(ROOM),
            ink.width + ROOM.unsigned_abs() * 2,
            ink.height + ROOM.unsigned_abs() * 2,
        )
    }

    /// The image of one glyph, made once and kept. `None` for a glyph with no image (a
    /// space).
    #[must_use]
    pub fn glyph_image(&self, key: GlyphKey) -> Option<Arc<GlyphImage>> {
        self.state.borrow_mut().glyph(key)
    }

    /// Sends `line` to a thread that shapes it and makes the images of its glyphs, if some
    /// of them are not kept yet; [`Self::take_made`] keeps them. False when there is no
    /// thread for it (the web).
    pub fn make_later(&self, line: &TextLine) -> bool {
        let state = &mut *self.state.borrow_mut();
        let key = line_key(line);
        let glyphs: Vec<GlyphKey> = match state.lines.get(&key) {
            Some(shape) => glyph_keys(shape, line).collect(),
            None => Vec::new(),
        };
        let Ok(maker) = state
            .glyph_maker
            .get_or_insert_with(glyph_maker::GlyphMaker::start)
        else {
            return false;
        };
        let known =
            |glyph: &GlyphKey| state.glyphs.contains_key(glyph) || maker.waiting.contains(glyph);
        let shaped = state.lines.contains_key(&key) || maker.shapes(&key);
        if shaped && glyphs.iter().all(known) {
            return true;
        }
        if !maker.send(line, key, &glyphs) {
            state.glyph_maker = Some(Err(()));
            return false;
        }
        true
    }

    /// Keeps the shapes and glyph images that the thread of [`Self::make_later`] made. True
    /// while it makes more.
    pub fn take_made(&self) -> bool {
        let state = &mut *self.state.borrow_mut();
        let Some(Ok(maker)) = &mut state.glyph_maker else {
            return false;
        };
        let (ready, waiting) = maker.take();
        if waiting.is_none() {
            state.glyph_maker = Some(Err(()));
        }
        for (key, shape, images) in ready {
            if !state.lines.contains_key(&key) {
                state.keep_line(key, shape);
            }
            for (glyph, image) in images {
                state.keep_glyph(glyph, image);
            }
        }
        waiting.unwrap_or(false)
    }

    /// Draws `line` into `target`: first the bands of the spans, then the glyphs. With
    /// `clip`, each pixel is multiplied by the mask value (the mask has the size of
    /// `target`).
    pub fn draw_line(&self, target: &mut PixmapMut, line: &TextLine, clip: Option<&Mask>) {
        let layout = self.layout_line(line);
        for band in &layout.bands {
            let Some(rect) =
                Rect::from_xywh(band.rect.x, band.rect.y, band.rect.width, band.rect.height)
            else {
                continue;
            };
            let mut paint = Paint {
                anti_alias: false,
                ..Paint::default()
            };
            let Rgba { r, g, b, a } = band.color;
            paint.set_color_rgba8(r, g, b, a);
            target.fill_rect(rect, &paint, Transform::identity(), clip);
        }
        for glyph in &layout.glyphs {
            if let Some(image) = self.glyph_image(glyph.key) {
                glyphs::blend(target, &image, glyph.x, glyph.y, glyph.color, clip);
            }
        }
    }
}

impl TextMeasure for Text {
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        self.state
            .borrow_mut()
            .line(&RunKey::new([(text, style)], None))
            .width
    }

    /// Shapes each paragraph of `text` once, and adds the advances of the glyphs that start
    /// in each range: a new buffer for each word was most of the time of the first build of
    /// a journal page (22 ms on the Apple TV HD). Each paragraph is shaped alone, because a
    /// shaped line has the glyphs of one paragraph only, with positions from its start. The
    /// split is at each paragraph separator of Unicode (bidi class B), as in cosmic-text.
    fn widths(&self, text: &str, ranges: &[Range<usize>], style: &TextStyle) -> Vec<f32> {
        let mut state = self.state.borrow_mut();
        part_widths(text, ranges, |paragraph| {
            Some(state.line(&RunKey::new([(paragraph, style)], None)))
        })
        .unwrap_or_default()
    }

    fn shaped_width(&self, text: &str, style: &TextStyle) -> Option<f32> {
        let state = self.state.borrow();
        let shape = state.lines.get(&RunKey::new([(text, style)], None))?;
        Some(shape.width)
    }

    fn shaped_widths(
        &self,
        text: &str,
        ranges: &[Range<usize>],
        style: &TextStyle,
    ) -> Option<Vec<f32>> {
        let state = self.state.borrow();
        part_widths(text, ranges, |paragraph| {
            state
                .lines
                .get(&RunKey::new([(paragraph, style)], None))
                .cloned()
        })
    }

    fn baseline(&self, style: &TextStyle) -> f32 {
        self.font_metrics(style).baseline
    }

    fn cap_height(&self, style: &TextStyle) -> f32 {
        self.font_metrics(style).cap_height
    }

    fn prepare(&self, text: &str, style: &TextStyle) -> bool {
        let state = &mut *self.state.borrow_mut();
        text.split(is_paragraph_end)
            .all(|paragraph| state.prepare(RunKey::new([(paragraph, style)], None)))
    }

    fn preparing(&self) -> bool {
        self.state.borrow_mut().take_shapes()
    }

    fn cache_id(&self) -> Option<u64> {
        Some(self.id)
    }
}

/// The widths of the parts `ranges` of `text` from the shape of each paragraph that
/// `shape` gives; `None` when it gives none for one.
fn part_widths(
    text: &str,
    ranges: &[Range<usize>],
    mut shape: impl FnMut(&str) -> Option<Arc<LineShape>>,
) -> Option<Vec<f32>> {
    let mut widths = vec![0.0; ranges.len()];
    for paragraph in text.split(is_paragraph_end) {
        let start = paragraph.as_ptr() as usize - text.as_ptr() as usize;
        for glyph in &shape(paragraph)?.glyphs {
            let at = start + glyph.start;
            let index = ranges.partition_point(|range| range.end <= at);
            if let Some(range) = ranges.get(index)
                && range.contains(&at)
            {
                widths[index] += glyph.w;
            }
        }
    }
    Some(widths)
}

fn is_paragraph_end(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2029}')
}

/// The keys of the glyph images of `line` with the shape `shape` (as [`Text::layout_line`]
/// places them: the subpixel offset is part of the key).
fn glyph_keys<'a>(shape: &'a LineShape, line: &TextLine) -> impl Iterator<Item = GlyphKey> + 'a {
    let at = (line.origin.x, line.origin.y + shape.baseline);
    shape
        .glyphs
        .iter()
        .map(move |glyph| GlyphKey(glyph.physical(at, 1.0).cache_key))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a place in a window is far below 2^31"
)]
fn whole_px(at: f32) -> i32 {
    at.floor() as i32
}

fn line_key(line: &TextLine) -> RunKey {
    RunKey::new(
        line.spans
            .iter()
            .map(|span: &TextSpan| (span.text.as_str(), &span.style)),
        line.max_width,
    )
}

impl State {
    /// Loads the five fonts from the binary, always in the same order: the font ids of the
    /// glyphs of each `State` are then the same (the shaper has one of its own).
    fn new() -> Self {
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
        let mono = family_of(MONO);
        family_of(JAPANESE);
        Self {
            fonts: FontSystem::new_with_locale_and_db("es-ES".to_owned(), db),
            scaler: SwashCache::new(),
            josefin_sans,
            alegreya,
            spectral,
            mono,
            lines: HashMap::default(),
            paragraphs: HashMap::default(),
            glyphs: HashMap::default(),
            device_pixel_ratio: 1.0,
            shaper: None,
            glyph_maker: None,
        }
    }

    fn clear_caches(&mut self) {
        self.lines.clear();
        self.paragraphs.clear();
        self.glyphs.clear();
    }

    fn family(&self, family: FontFamily) -> &str {
        match family {
            FontFamily::JosefinSans => &self.josefin_sans,
            FontFamily::Alegreya | FontFamily::AlegreyaItalic => &self.alegreya,
            FontFamily::Spectral => &self.spectral,
            FontFamily::Mono => &self.mono,
        }
    }

    fn attrs(&self, style: StyleKey) -> Attrs<'_> {
        let size = style.size();
        Attrs::new()
            .family(Family::Name(self.family(style.family)))
            .weight(Weight(style.weight))
            .style(if style.family == FontFamily::AlegreyaItalic {
                Style::Italic
            } else {
                Style::Normal
            })
            .letter_spacing(f32::from_bits(style.letter_spacing_bits))
            .metrics(Metrics::new(size, size * LINE_HEIGHT_EM))
    }

    /// A buffer with the spans of `key`, shaped. The metadata of each glyph is its span.
    fn buffer(&mut self, key: &RunKey, wrap: Wrap) -> Buffer {
        let size = key.max_size().max(1.0);
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * LINE_HEIGHT_EM));
        let width = key.width_bits.map(f32::from_bits);
        buffer.set_wrap(wrap);
        buffer.set_size(width, None);
        if width.is_some() && wrap == Wrap::None {
            buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        }
        let default = key
            .spans
            .first()
            .map_or_else(Attrs::new, |(_, style)| self.attrs(*style));
        let spans: Vec<(&str, Attrs<'_>)> = key
            .spans
            .iter()
            .enumerate()
            .map(|(index, (text, style))| (text.as_str(), self.attrs(*style).metadata(index)))
            .collect();
        buffer.set_rich_text(spans, &default, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        buffer
    }

    fn line(&mut self, key: &RunKey) -> Arc<LineShape> {
        if let Some(shape) = self.lines.get(key) {
            return Arc::clone(shape);
        }
        if let Some(width) = key.width_bits.map(f32::from_bits) {
            // A line that fits in its width has the shape of the line with no width (the
            // ellipsis is only for a line that does not fit). The lifted control of the
            // focus look grows over frames, and each width shaped its text again: 2 ms of
            // the first frame of the pause menu on the Apple TV HD.
            let free = RunKey {
                spans: key.spans.clone(),
                width_bits: None,
            };
            let shape = self.line(&free);
            if shape.width <= width {
                self.keep_line(key.clone(), Arc::clone(&shape));
                return shape;
            }
        }
        let buffer = self.buffer(key, Wrap::None);
        let shape = Arc::new(buffer.layout_runs().next().map_or_else(
            || LineShape {
                width: 0.0,
                baseline: key.max_size() * LINE_HEIGHT_EM,
                glyphs: Vec::new(),
                ink: OnceLock::new(),
            },
            |run| LineShape {
                width: run.line_w,
                baseline: run.line_y - run.line_top,
                glyphs: run.glyphs.to_vec(),
                ink: OnceLock::new(),
            },
        ));
        self.keep_line(key.clone(), Arc::clone(&shape));
        shape
    }

    fn keep_line(&mut self, key: RunKey, shape: Arc<LineShape>) {
        if self.lines.len() >= CACHE_LIMIT {
            self.lines.clear();
        }
        self.lines.insert(key, shape);
    }

    /// Sends `key` to the shaper, if it is not kept already. False when there is no shaper.
    fn prepare(&mut self, key: RunKey) -> bool {
        if self.lines.contains_key(&key) {
            return true;
        }
        let shaper = self.shaper.get_or_insert_with(shaper::Shaper::start);
        let sent = shaper.as_mut().is_ok_and(|shaper| shaper.send(key));
        if !sent {
            self.shaper = Some(Err(()));
        }
        sent
    }

    /// Keeps the shapes that the shaper made. True while it has more to make.
    fn take_shapes(&mut self) -> bool {
        let Some(Ok(shaper)) = &mut self.shaper else {
            return false;
        };
        let (ready, waiting) = shaper.take();
        let lost = waiting.is_none();
        for (key, shape) in ready {
            self.keep_line(key, shape);
        }
        if lost {
            self.shaper = Some(Err(()));
        }
        waiting.unwrap_or(false)
    }

    fn glyph(&mut self, key: GlyphKey) -> Option<Arc<GlyphImage>> {
        if let Some(image) = self.glyphs.get(&key) {
            return image.clone();
        }
        let image = self
            .scaler
            .get_image_uncached(&mut self.fonts, key.0)
            .and_then(GlyphImage::from_swash)
            .map(Arc::new);
        self.keep_glyph(key, image.clone());
        image
    }

    fn keep_glyph(&mut self, key: GlyphKey, image: Option<Arc<GlyphImage>>) {
        if self.glyphs.len() >= CACHE_LIMIT {
            self.glyphs.clear();
        }
        self.glyphs.insert(key, image);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The area that [`Text::glyphs_area`] measured at one origin holds the glyph images of
    /// the line at each other subpixel offset.
    #[test]
    fn the_area_of_a_line_holds_its_glyphs_at_each_origin() {
        let text = Text::new();
        let line = |x, y| TextLine {
            origin: PointF::new(x, y),
            spans: vec![TextSpan {
                text: "(Aj) fly, ÁÇ_|".to_owned(),
                style: TextStyle {
                    family: FontFamily::Mono,
                    weight: 400,
                    size_px: 17.3,
                    letter_spacing_em: 0.0,
                },
                color: Rgba::rgb(1, 2, 3),
                band: None,
            }],
            max_width: None,
        };
        for step in 0..64_u8 {
            let at = f32::from(step);
            let line = line(20.0 + at * 0.13, 40.0 - at * 1.37);
            let area = text.glyphs_area(&line);
            for glyph in text.layout_line(&line).glyphs {
                let Some(image) = text.glyph_image(glyph.key) else {
                    continue;
                };
                let (x, y) = (glyph.x + image.left, glyph.y - image.top);
                let pixels = IntRect::new(x, y, image.width, image.height);
                assert_eq!(area.union(&pixels), area, "step {step}");
            }
        }
    }

    /// `State::line` gives a line that fits in its width the shape of the line with no
    /// width: the shape of the buffer with the width (an ellipsis only when the line does not
    /// fit) has the same glyphs. A narrow width still ends the line in an ellipsis.
    #[test]
    fn a_line_that_fits_has_the_shape_of_the_line_with_no_width() {
        let mut state = State::new();
        let style = TextStyle {
            family: FontFamily::JosefinSans,
            weight: 700,
            size_px: 30.0,
            letter_spacing_em: 0.08,
        };
        let glyphs = |glyphs: &[cosmic_text::LayoutGlyph]| -> Vec<(u16, u32, u32)> {
            glyphs
                .iter()
                .map(|glyph| (glyph.glyph_id, glyph.x.to_bits(), glyph.w.to_bits()))
                .collect()
        };
        let free = state.line(&RunKey::new([("REANUDAR", &style)], None));
        for width in [free.width + 0.5, 486.4, 501.0, 510.7] {
            let key = RunKey::new([("REANUDAR", &style)], Some(width));
            let buffer = state.buffer(&key, Wrap::None);
            let run = buffer.layout_runs().next().expect("a line");
            assert_eq!(run.line_w.to_bits(), free.width.to_bits(), "{width}");
            assert_eq!(glyphs(run.glyphs), glyphs(&free.glyphs), "{width}");
            assert_eq!(state.line(&key).glyphs.len(), free.glyphs.len());
        }
        let narrow = state.line(&RunKey::new([("REANUDAR", &style)], Some(free.width / 2.0)));
        assert!(
            narrow.width <= free.width / 2.0,
            "{} of {}",
            narrow.width,
            free.width
        );
    }
}
