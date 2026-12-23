//! Textures: the noise of the SVG `feTurbulence` filters and the repeating line patterns
//! (section 3.6 and answer 51 of `docs/ui-rework/rust-ui-plan.md`).
//!
//! # Source of the noise
//!
//! [`turbulence`] is a port of the C reference code in SVG 1.1 (Second Edition), section
//! 15.24 "Filter primitive `feTurbulence`" (<https://www.w3.org/TR/SVG11/filters.html#feTurbulenceElement>):
//! the random generator of Park and Miller, `init` (the lattice and gradient tables),
//! `noise2` (the `s_curve` and `lerp` of the lattice), `turbulence` (the octaves and the
//! stitch values), and the spec text that changes a result to a color value. One change:
//! when a random gradient has length zero, the reference code divides by zero; this port
//! keeps a zero vector.
//!
//! # The UI filters
//!
//! The deleted HTML UI had three `feTurbulence` filters, all for the leather of the journal
//! cover (`.leather-oiled`, `web/ui/screens/journal/journal.css:102-104` at commit
//! `43f7f98`). Each one is a `feTurbulence` and then a `feColorMatrix`, with the default
//! `color-interpolation-filters: linearRGB`. So the noise and the matrix work in linear RGB,
//! and the result changes to sRGB at the end. [`noise`] makes the same layers, in the same
//! order as the CSS `background-image` list. The CSS had no paper noise.
//!
//! The point of a device pixel is as in Chromium: the center of the pixel in user space, plus
//! 0.5 (Skia `src/opts/SkRasterPipeline_opts.h`, stage `perlin_noise`:
//! `noiseVecX = (r + 0.5) * baseFrequencyX`). At a scale of 1 this is the pixel corner plus
//! one pixel. The golden test in `tests/texture.rs` compares this module with PNGs that
//! headless Chromium made from the same filters (`tests/texture/render.mjs`).
//!
//! Chromium uses at most 9 octaves (`fe_turbulence.cc` of Blink); the spec and this port have
//! no limit. Skia computes in `f32`; this port computes in `f64`, as the reference code.

pub mod cache;
pub mod lines;
pub mod turbulence;

use da_ui_model::NoiseKind;
use tiny_skia::{Pixmap, PixmapMut, PixmapPaint, PremultipliedColorU8, Transform};

pub use cache::{cached_noise_tile, set_cache_folder};
pub use lines::line_pattern;
use turbulence::{LANES, USE_LANES};
pub use turbulence::{Row, StitchTile, Turbulence, TurbulenceParams, TurbulenceType};

/// The offset in user space (CSS px) that Skia adds to the center of a pixel before it
/// samples the noise. See the module doc.
const SAMPLE_OFFSET: f64 = 0.5;

/// One SVG filter: a `feTurbulence`, then an optional `feColorMatrix type="matrix"`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseLayer {
    pub turbulence: TurbulenceParams,
    /// The 20 values of `feColorMatrix`, row by row (R, G, B, A rows; R, G, B, A, 1 columns).
    pub color_matrix: Option<[f64; 20]>,
    /// `true` for `color-interpolation-filters: linearRGB` (the default), `false` for `sRGB`.
    pub linear_rgb: bool,
}

const fn leather_layer(
    kind: TurbulenceType,
    base_frequency: (f64, f64),
    num_octaves: u32,
    seed: f64,
    color: [f64; 3],
    alpha: (f64, f64),
) -> NoiseLayer {
    NoiseLayer {
        turbulence: TurbulenceParams {
            kind,
            base_frequency,
            num_octaves,
            seed,
            stitch: None,
        },
        color_matrix: Some([
            0.0, 0.0, 0.0, 0.0, color[0], //
            0.0, 0.0, 0.0, 0.0, color[1], //
            0.0, 0.0, 0.0, 0.0, color[2], //
            0.0, 0.0, 0.0, alpha.0, alpha.1,
        ]),
        linear_rgb: true,
    }
}

/// The fine grain of the leather (filter `g`, `journal.css:102` at `43f7f98`).
pub const LEATHER_GRAIN: NoiseLayer = leather_layer(
    TurbulenceType::FractalNoise,
    (0.9, 0.9),
    3,
    7.0,
    [0.10, 0.06, 0.02],
    (1.1, -0.35),
);

/// The creases of the leather (filter `c`, `journal.css:103` at `43f7f98`).
pub const LEATHER_CREASES: NoiseLayer = leather_layer(
    TurbulenceType::Turbulence,
    (0.006, 0.022),
    4,
    3.0,
    [0.13, 0.06, 0.02],
    (-2.6, 0.62),
);

/// The large spots of the leather (filter `m`, `journal.css:104` at `43f7f98`).
pub const LEATHER_MOTTLE: NoiseLayer = leather_layer(
    TurbulenceType::FractalNoise,
    (0.018, 0.018),
    3,
    11.0,
    [0.2, 0.1, 0.04],
    (1.6, -0.55),
);

/// Makes the noise texture `kind` of `width` × `height` device pixels, with `scale` device
/// pixels for each CSS pixel. The texture has only the noise layers, on a clear background;
/// the color under them is a separate fill. A size of zero becomes one.
///
/// [`NoiseKind::Leather`]: [`LEATHER_MOTTLE`], then [`LEATHER_CREASES`], then
/// [`LEATHER_GRAIN`] on top, as the CSS `background-image` list. This function makes noise
/// for the full size and does not repeat; the back ends use [`noise_tile`].
#[must_use]
pub fn noise(kind: NoiseKind, width: u32, height: u32, scale: f32) -> Pixmap {
    noise_layers(kind, width, height, scale, None)
}

/// The side of the tile of [`noise_tile`], in CSS px. The CSS repeated a 1400 × 1000 tile; a
/// smaller tile is fast to make, and the cover shows only a small part of it.
pub const NOISE_TILE_CSS: f32 = 400.0;

/// Makes the noise texture `kind` as a square tile that repeats with no seam
/// (`stitchTiles="stitch"`): [`NOISE_TILE_CSS`] CSS px, with `scale` device pixels for each
/// CSS pixel. It does not depend on the scene size, so a resize does not make it again.
#[must_use]
pub fn noise_tile(kind: NoiseKind, scale: f32) -> Pixmap {
    let (layers, side) = tile_layers(kind, scale);
    render_layers(&layers, side, side, scale)
}

/// The rows `rows` of [`noise_tile`], one after the other, with the bytes that
/// [`noise_tile`] gives for them; a row past the tile gives no bytes.
#[must_use]
pub fn noise_tile_rows(kind: NoiseKind, scale: f32, rows: &[u32]) -> Vec<u8> {
    let (layers, side) = tile_layers(kind, scale);
    let set = LayerSet::new(&layers, side, scale);
    let row_bytes = side as usize * 4;
    let mut bytes = Vec::new();
    for &row in rows.iter().filter(|&&row| row < side) {
        let start = bytes.len();
        bytes.resize(start + row_bytes, 0);
        set.band(row as usize, &mut bytes[start..]);
    }
    bytes
}

/// The layers of [`noise_tile`] with their stitch, and the side of the tile in device
/// pixels.
fn tile_layers(kind: NoiseKind, scale: f32) -> ([NoiseLayer; 3], u32) {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small positive size"
    )]
    let side = (NOISE_TILE_CSS * scale).round().max(1.0) as u32;
    let css = f64::from(side) / f64::from(scale);
    let tile = StitchTile {
        x: SAMPLE_OFFSET,
        y: SAMPLE_OFFSET,
        width: css,
        height: css,
    };
    (layers(kind, Some(tile)), side)
}

fn noise_layers(
    kind: NoiseKind,
    width: u32,
    height: u32,
    scale: f32,
    stitch: Option<StitchTile>,
) -> Pixmap {
    render_layers(&layers(kind, stitch), width, height, scale)
}

fn layers(kind: NoiseKind, stitch: Option<StitchTile>) -> [NoiseLayer; 3] {
    match kind {
        NoiseKind::Leather => [LEATHER_MOTTLE, LEATHER_CREASES, LEATHER_GRAIN].map(|mut layer| {
            layer.turbulence.stitch = stitch;
            layer
        }),
    }
}

/// Makes the result of one filter as Chromium does: the noise in the filter color space, the
/// color matrix on straight alpha, clamped to 0..1, the change from linear RGB to sRGB, and
/// then premultiplied alpha at 8 bits.
#[must_use]
pub fn render_layer(layer: &NoiseLayer, width: u32, height: u32, scale: f32) -> Pixmap {
    render_layers(std::slice::from_ref(layer), width, height, scale)
}

/// Makes each layer as [`render_layer`] and draws each one over the ones before it, with
/// the tiny-skia source-over of `draw_pixmap`. The first layer is the result as it is: over
/// clear pixels, source-over gives the source again.
///
/// Each pixel is on its own, so bands of rows go to the cores: a renderer makes the noise
/// when it starts, and the Apple TV HD has two slow cores. Each band makes all the layers
/// and draws them; the blend of a pixel does not depend on its place, so the bands give the
/// bytes of one whole `draw_pixmap`.
fn render_layers(layers: &[NoiseLayer], width: u32, height: u32, scale: f32) -> Pixmap {
    let mut pixmap = new_pixmap(width, height);
    let set = LayerSet::new(layers, pixmap.width(), scale);
    let row_bytes = pixmap.width() as usize * 4;
    let data = pixmap.data_mut();
    let workers = worker_count();
    if workers == 1 {
        set.band(0, data);
    } else {
        let rows = (data.len() / row_bytes).div_ceil(workers).max(1);
        std::thread::scope(|scope| {
            for (number, bytes) in data.chunks_mut(rows * row_bytes).enumerate() {
                let set = &set;
                scope.spawn(move || set.band(number * rows, bytes));
            }
        });
    }
    pixmap
}

/// The layers of [`render_layers`] for one width and scale.
struct LayerSet {
    painters: Vec<LayerPainter>,
    /// The [`user_point`] of each column.
    columns: Vec<f64>,
    scale: f64,
    width: u32,
}

impl LayerSet {
    fn new(layers: &[NoiseLayer], width: u32, scale: f32) -> Self {
        let scale = f64::from(scale);
        Self {
            painters: layers.iter().map(LayerPainter::new).collect(),
            columns: (0..width as usize)
                .map(|column| user_point(column, scale))
                .collect(),
            scale,
            width,
        }
    }

    /// Makes whole rows from row `first_row` into `bytes`, which must be clear.
    fn band(&self, first_row: usize, bytes: &mut [u8]) {
        let row_bytes = self.width as usize * 4;
        #[allow(clippy::cast_possible_truncation)]
        let rows = (bytes.len() / row_bytes) as u32;
        let Some(mut out) = PixmapMut::from_bytes(bytes, self.width, rows) else {
            return;
        };
        let mut painters = self.painters.iter();
        if let Some(first) = painters.next() {
            first.fill(first_row, &self.columns, self.scale, out.pixels_mut());
        }
        for painter in painters {
            let mut top = new_pixmap(self.width, rows);
            painter.fill(first_row, &self.columns, self.scale, top.pixels_mut());
            out.draw_pixmap(
                0,
                0,
                top.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
}

/// One layer, with the parts of its color that are the same at each pixel.
struct LayerPainter {
    turbulence: Turbulence,
    color_matrix: Option<[f64; 20]>,
    linear_rgb: bool,
    used: [bool; 4],
    /// The channels whose matrix row has a zero for each input: their value (after the
    /// change to sRGB) is the last value of the row, the same at each pixel.
    fixed: [Option<f64>; 4],
}

impl LayerPainter {
    fn new(layer: &NoiseLayer) -> Self {
        let mut fixed = [None; 4];
        if let Some(matrix) = &layer.color_matrix {
            for (channel, value) in fixed.iter_mut().enumerate() {
                let row = &matrix[channel * 5..channel * 5 + 5];
                if row[..4].iter().all(|&factor| factor == 0.0) {
                    let constant = row[4].clamp(0.0, 1.0);
                    *value = Some(if layer.linear_rgb && channel < 3 {
                        SRGB.at(constant)
                    } else {
                        constant
                    });
                }
            }
        }
        Self {
            turbulence: Turbulence::new(&layer.turbulence),
            color_matrix: layer.color_matrix,
            linear_rgb: layer.linear_rgb,
            used: used_channels(layer.color_matrix.as_ref()),
            fixed,
        }
    }

    /// Fills `pixels`, whole rows from row `first_row` of the layer; `columns` has the
    /// [`user_point`] of each column.
    fn fill(
        &self,
        first_row: usize,
        columns: &[f64],
        scale: f64,
        pixels: &mut [PremultipliedColorU8],
    ) {
        for (number, row_pixels) in pixels.chunks_mut(columns.len()).enumerate() {
            let row = self.turbulence.row(user_point(first_row + number, scale));
            let ((lane_pixels, single_pixels), (lane_x, single_x)) = if USE_LANES {
                (
                    row_pixels.as_chunks_mut::<LANES>(),
                    columns.as_chunks::<LANES>(),
                )
            } else {
                ((&mut [][..], row_pixels), (&[][..], columns))
            };
            for (pixels, &x) in lane_pixels.iter_mut().zip(lane_x) {
                let mut noise = [[0.0; 4]; LANES];
                for channel in (0..4).filter(|&channel| self.used[channel]) {
                    let values = row.channel_lanes(channel, x);
                    for (pixel_noise, value) in noise.iter_mut().zip(values) {
                        pixel_noise[channel] = value;
                    }
                }
                for (pixel, pixel_noise) in pixels.iter_mut().zip(noise) {
                    *pixel = self.color(pixel_noise);
                }
            }
            for (pixel, &x) in single_pixels.iter_mut().zip(single_x) {
                let mut noise = [0.0; 4];
                for channel in (0..4).filter(|&channel| self.used[channel]) {
                    noise[channel] = row.channel(channel, x);
                }
                *pixel = self.color(noise);
            }
        }
    }

    /// The color of a pixel from the noise of each channel (0 where not used).
    fn color(&self, noise: [f64; 4]) -> PremultipliedColorU8 {
        let mut rgba = noise;
        if let Some(matrix) = &self.color_matrix {
            for (channel, value) in rgba.iter_mut().enumerate() {
                *value = self.fixed[channel].unwrap_or_else(|| {
                    let converted = matrix_row(matrix, channel, noise);
                    if self.linear_rgb && channel < 3 {
                        SRGB.at(converted)
                    } else {
                        converted
                    }
                });
            }
        } else if self.linear_rgb {
            for value in &mut rgba[..3] {
                *value = SRGB.at(*value);
            }
        }
        premultiply(rgba)
    }
}

/// The place in user space where pixel `pixel` of a row or column samples the noise.
fn user_point(pixel: usize, scale: f64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let pixel = pixel as f64;
    (pixel + 0.5) / scale + SAMPLE_OFFSET
}

/// The threads that work on the noise: one in a browser (no threads in wasm).
fn worker_count() -> usize {
    if cfg!(target_arch = "wasm32") {
        1
    } else {
        std::thread::available_parallelism().map_or(1, |count| count.get().min(8))
    }
}

fn new_pixmap(width: u32, height: u32) -> Pixmap {
    Pixmap::new(width.max(1), height.max(1)).unwrap_or_else(|| unreachable_size(width, height))
}

#[cold]
fn unreachable_size(width: u32, height: u32) -> ! {
    panic!("a {width} × {height} texture is too large for tiny-skia")
}

/// The noise channels that the color matrix reads (all four with no matrix).
fn used_channels(matrix: Option<&[f64; 20]>) -> [bool; 4] {
    let mut used = [true; 4];
    if let Some(matrix) = matrix {
        for (channel, flag) in used.iter_mut().enumerate() {
            *flag = (0..4).any(|row| matrix[row * 5 + channel] != 0.0);
        }
    }
    used
}

/// Row `row` of `feColorMatrix` on `rgba`, clamped to 0..1.
fn matrix_row(matrix: &[f64; 20], row: usize, rgba: [f64; 4]) -> f64 {
    let m = &matrix[row * 5..row * 5 + 5];
    (m[0] * rgba[0] + m[1] * rgba[1] + m[2] * rgba[2] + m[3] * rgba[3] + m[4]).clamp(0.0, 1.0)
}

/// The steps of [`SrgbTable`].
const SRGB_STEPS: usize = 4096;

/// [`linear_to_srgb`] in a table, with a line between two entries: `powf` is slow, mostly in
/// WebAssembly. The largest error is much less than one step of 8 bits.
struct SrgbTable(Box<[f64]>);

impl SrgbTable {
    fn new() -> Self {
        let mut table = vec![0.0; SRGB_STEPS + 1].into_boxed_slice();
        for (index, value) in table.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let linear = index as f64 / SRGB_STEPS as f64;
            *value = linear_to_srgb(linear);
        }
        Self(table)
    }

    /// The sRGB value of `linear`, clamped to 0..1.
    fn at(&self, linear: f64) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let place = linear.clamp(0.0, 1.0) * SRGB_STEPS as f64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let low = (place as usize).min(SRGB_STEPS - 1);
        #[allow(clippy::cast_precision_loss)]
        let part = place - low as f64;
        self.0[low] + (self.0[low + 1] - self.0[low]) * part
    }
}

static SRGB: std::sync::LazyLock<SrgbTable> = std::sync::LazyLock::new(SrgbTable::new);

/// The sRGB transfer function (IEC 61966-2-1).
fn linear_to_srgb(value: f64) -> f64 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

fn premultiply(rgba: [f64; 4]) -> PremultipliedColorU8 {
    let alpha = rgba[3];
    let byte = |value: f64| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let byte = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        byte
    };
    let a = byte(alpha);
    let channel = |value: f64| byte(value * alpha).min(a);
    PremultipliedColorU8::from_rgba(channel(rgba[0]), channel(rgba[1]), channel(rgba[2]), a)
        .unwrap_or(PremultipliedColorU8::TRANSPARENT)
}
