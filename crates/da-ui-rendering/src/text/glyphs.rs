//! The glyph images of both back ends, and their blend into a CPU pixmap.

use cosmic_text::{CacheKey, SwashContent, SwashImage};
use da_ui_model::Rgba;
use tiny_skia::{Mask, PixmapMut};

/// The key of a glyph image: font, glyph id, size, subpixel x offset and weight
/// (the `cosmic-text` cache key).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphKey(pub(super) CacheKey);

/// The pixels of a glyph image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GlyphPixels {
    /// One coverage byte per pixel; the text color gives the color.
    Alpha(Vec<u8>),
    /// Four bytes per pixel, RGBA with straight alpha (color fonts).
    Color(Vec<u8>),
}

/// A rasterized glyph. Its top left pixel is at (pen x + `left`, pen y − `top`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphImage {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub pixels: GlyphPixels,
}

impl GlyphImage {
    pub(super) fn from_swash(image: SwashImage) -> Option<Self> {
        let pixels = match image.content {
            SwashContent::Mask => GlyphPixels::Alpha(image.data),
            SwashContent::Color => GlyphPixels::Color(image.data),
            SwashContent::SubpixelMask => return None,
        };
        let placement = image.placement;
        (placement.width > 0 && placement.height > 0).then_some(Self {
            left: placement.left,
            top: placement.top,
            width: placement.width,
            height: placement.height,
            pixels,
        })
    }
}

/// `a × b / 255`, rounded.
fn mul(a: u8, b: u8) -> u8 {
    let product = u32::from(a) * u32::from(b) + 128;
    u8::try_from((product + (product >> 8)) >> 8).unwrap_or(u8::MAX)
}

/// Blends `image` with its pen at (`pen_x`, `pen_y`) into `target` (source over, premultiplied).
pub(super) fn blend(
    target: &mut PixmapMut,
    image: &GlyphImage,
    pen_x: i32,
    pen_y: i32,
    color: Rgba,
    clip: Option<&Mask>,
) {
    let target_width = target.width();
    let target_height = target.height();
    let clip = clip.filter(|mask| mask.width() == target_width && mask.height() == target_height);
    let data = target.data_mut();
    let left = i64::from(pen_x) + i64::from(image.left);
    let top = i64::from(pen_y) - i64::from(image.top);
    for row in 0..image.height {
        let Ok(target_y) = u32::try_from(top + i64::from(row)) else {
            continue;
        };
        if target_y >= target_height {
            break;
        }
        for column in 0..image.width {
            let Ok(target_x) = u32::try_from(left + i64::from(column)) else {
                continue;
            };
            if target_x >= target_width {
                break;
            }
            let pixel = (target_y * target_width + target_x) as usize;
            let source = (row * image.width + column) as usize;
            let coverage = clip.map_or(u8::MAX, |mask| mask.data()[pixel]);
            let (red, green, blue, alpha) = match &image.pixels {
                GlyphPixels::Alpha(alpha) => {
                    (color.r, color.g, color.b, mul(alpha[source], color.a))
                }
                GlyphPixels::Color(rgba) => {
                    let p = &rgba[source * 4..source * 4 + 4];
                    (p[0], p[1], p[2], mul(p[3], color.a))
                }
            };
            let alpha = mul(alpha, coverage);
            if alpha == 0 {
                continue;
            }
            let destination = &mut data[pixel * 4..pixel * 4 + 4];
            let keep = u8::MAX - alpha;
            for (channel, value) in destination.iter_mut().zip([red, green, blue, u8::MAX]) {
                *channel = mul(value, alpha).saturating_add(mul(*channel, keep));
            }
        }
    }
}
