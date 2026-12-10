//! Shadows (blurred shape masks) and the sepia filter.

use da_ui_model::{Filter, Rgba, Shadow};
use tiny_skia::{FillRule, LineJoin, Mask, Pixmap, PremultipliedColorU8, Stroke, Transform};

use super::geometry;
use crate::blur;

/// The blurred mask of a shadow, in its own pixels. Pixel `(0, 0)` is at `left`, `top` of the
/// shape (after the spread) in scene coordinates, minus the margin.
pub struct ShadowMask {
    alpha: Vec<u8>,
    width: u32,
    height: u32,
    /// From the shape bounds to the mask origin.
    margin: f32,
    /// The mask in one color; made again when the color changes.
    colored: Option<(Rgba, Pixmap)>,
}

impl ShadowMask {
    /// Makes the blurred mask of `shadow`. `None` if the shape has no area.
    pub fn new(shadow: &Shadow) -> Option<Self> {
        let sigma = shadow.blur_px.max(0.0) / 2.0;
        let (path, rule) = shadow_path(shadow)?;
        let bounds = path.bounds();
        #[expect(
            clippy::cast_precision_loss,
            reason = "the reach is a few hundred px at most"
        )]
        let reach = blur::reach(sigma) as f32;
        let margin = if shadow.inset {
            reach + shadow.offset.x.abs().max(shadow.offset.y.abs()).ceil() + 1.0
        } else {
            reach + 1.0
        };
        let size = |length: f32| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the length is positive and far below u32::MAX"
            )]
            let size = (length + 2.0 * margin).ceil() as u32;
            size
        };
        let (width, height) = (size(bounds.width()), size(bounds.height()));
        let mut mask = Mask::new(width, height)?;
        let mut to_local = Transform::from_translate(margin - bounds.left(), margin - bounds.top());
        if shadow.inset {
            to_local = to_local.pre_translate(shadow.offset.x, shadow.offset.y);
        }
        mask.fill_path(&path, rule, true, to_local);
        if let Some(outline) = spread_outline(shadow, &path) {
            mask.fill_path(&outline, FillRule::Winding, true, to_local);
        }
        if shadow.inset {
            mask.invert();
        }
        let mut alpha = mask.take();
        blur::blur_alpha(&mut alpha, width as usize, height as usize, sigma);
        Some(Self {
            alpha,
            width,
            height,
            margin,
            colored: None,
        })
    }

    /// The top left corner of the mask in scene pixels for `shadow` now.
    pub fn origin(&self, shadow: &Shadow) -> Option<(i32, i32)> {
        let (path, _) = shadow_path(shadow)?;
        let bounds = path.bounds();
        let (dx, dy) = if shadow.inset {
            (0.0, 0.0)
        } else {
            (shadow.offset.x, shadow.offset.y)
        };
        #[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
        let at = |value: f32| value.round() as i32;
        Some((
            at(bounds.left() - self.margin + dx),
            at(bounds.top() - self.margin + dy),
        ))
    }

    /// The mask in `color`, premultiplied.
    pub fn colored(&mut self, color: Rgba) -> Option<&Pixmap> {
        if self.colored.as_ref().is_none_or(|(old, _)| *old != color) {
            let mut pixmap = Pixmap::new(self.width, self.height)?;
            for (pixel, &coverage) in pixmap.pixels_mut().iter_mut().zip(&self.alpha) {
                let alpha = mul(color.a, coverage);
                *pixel = PremultipliedColorU8::from_rgba(
                    mul(color.r, alpha),
                    mul(color.g, alpha),
                    mul(color.b, alpha),
                    alpha,
                )
                .unwrap_or(PremultipliedColorU8::TRANSPARENT);
            }
            self.colored = Some((color, pixmap));
        }
        self.colored.as_ref().map(|(_, pixmap)| pixmap)
    }
}

/// `a × b / 255`, rounded.
fn mul(a: u8, b: u8) -> u8 {
    let product = u32::from(a) * u32::from(b) + 128;
    u8::try_from((product + (product >> 8)) >> 8).unwrap_or(u8::MAX)
}

/// The shape with the spread, where it can grow exactly; an inner shadow shrinks it.
fn shadow_path(shadow: &Shadow) -> Option<(tiny_skia::Path, FillRule)> {
    let spread = if shadow.inset {
        -shadow.spread_px
    } else {
        shadow.spread_px
    };
    match geometry::spread(&shadow.shape, spread) {
        Some(grown) => geometry::path(&grown),
        None => geometry::path(&shadow.shape),
    }
}

/// A round outline that grows a polygon or a path by a positive spread.
fn spread_outline(shadow: &Shadow, path: &tiny_skia::Path) -> Option<tiny_skia::Path> {
    if shadow.inset || shadow.spread_px <= 0.0 || geometry::spread(&shadow.shape, 0.0).is_some() {
        return None;
    }
    let stroke = Stroke {
        width: 2.0 * shadow.spread_px,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    path.stroke(&stroke, 1.0)
}

/// Applies `filter` to premultiplied pixels.
pub fn apply_filter(pixmap: &mut Pixmap, filter: Filter) {
    match filter {
        Filter::Sepia { amount } => sepia(pixmap, amount),
    }
}

/// The CSS `sepia()` matrix of the Filter Effects specification (the section of `sepia()`). Filter
/// functions work in sRGB, so the matrix applies to the stored values. The matrix has no
/// offset, so it applies to premultiplied values as well.
fn sepia(pixmap: &mut Pixmap, amount: f32) {
    let rest = 1.0 - amount.clamp(0.0, 1.0);
    let matrix = [
        [
            0.393 + 0.607 * rest,
            0.769 - 0.769 * rest,
            0.189 - 0.189 * rest,
        ],
        [
            0.349 - 0.349 * rest,
            0.686 + 0.314 * rest,
            0.168 - 0.168 * rest,
        ],
        [
            0.272 - 0.272 * rest,
            0.534 - 0.534 * rest,
            0.131 + 0.869 * rest,
        ],
    ];
    for pixel in pixmap.pixels_mut() {
        let alpha = pixel.alpha();
        if alpha == 0 {
            continue;
        }
        let rgb = [
            f32::from(pixel.red()),
            f32::from(pixel.green()),
            f32::from(pixel.blue()),
        ];
        let channel = |row: [f32; 3]| {
            let value = row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2];
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the value is clamped to 0..=alpha first"
            )]
            let value = value.round().clamp(0.0, f32::from(alpha)) as u8;
            value
        };
        *pixel = PremultipliedColorU8::from_rgba(
            channel(matrix[0]),
            channel(matrix[1]),
            channel(matrix[2]),
            alpha,
        )
        .unwrap_or(*pixel);
    }
}
