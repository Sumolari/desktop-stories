//! Shadows (blurred shape masks) and the sepia filter.

use da_ui_model::{Filter, ImageShadow, IntRect, Rgba, Shadow};
use tiny_skia::{
    FillRule, FilterQuality, LineJoin, Mask, Paint, Pattern, Pixmap, PremultipliedColorU8,
    SpreadMode, Stroke, Transform,
};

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

    /// Makes the blurred mask of the alpha of `shadow.image`, whose texture is `texture`.
    /// `None` if the source is not in the texture or the picture has no area.
    pub fn of_image(texture: &Pixmap, shadow: &ImageShadow) -> Option<Self> {
        let image = &shadow.image;
        let inside = IntRect::new(0, 0, texture.width(), texture.height());
        if image.source.intersection(&inside) != Some(image.source) || image.dest.is_empty() {
            return None;
        }
        let sigma = shadow.blur_px.max(0.0) / 2.0;
        #[expect(
            clippy::cast_precision_loss,
            reason = "the reach is a few hundred px at most"
        )]
        let margin = blur::reach(sigma) as f32 + 1.0;
        let (left, top, right, bottom) = turned_bounds(image.dest, image.rotation_deg);
        let size = |length: f32| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the length is positive and far below u32::MAX"
            )]
            let size = (length + 2.0 * margin).ceil() as u32;
            size
        };
        let (width, height) = (size(right - left), size(bottom - top));
        let mut pixmap = Pixmap::new(width, height)?;
        #[expect(
            clippy::cast_precision_loss,
            reason = "picture sizes are far below 2^24"
        )]
        let (dest, source) = (
            tiny_skia::Rect::from_xywh(
                image.dest.x as f32,
                image.dest.y as f32,
                image.dest.width as f32,
                image.dest.height as f32,
            )?,
            (image.source.x as f32, image.source.y as f32),
        );
        let (sx, sy) = (
            dest.width() / f32_of(image.source.width),
            dest.height() / f32_of(image.source.height),
        );
        let to_dest = Transform::from_row(
            sx,
            0.0,
            0.0,
            sy,
            dest.x() - source.0 * sx,
            dest.y() - source.1 * sy,
        );
        let center = (
            dest.x() + dest.width() / 2.0,
            dest.y() + dest.height() / 2.0,
        );
        let place = Transform::from_translate(margin - left, margin - top).pre_concat(
            Transform::from_rotate_at(image.rotation_deg, center.0, center.1),
        );
        let quality = if image.rotation_deg == 0.0 {
            FilterQuality::Nearest
        } else {
            FilterQuality::Bilinear
        };
        let paint = Paint {
            shader: Pattern::new(
                texture.as_ref(),
                SpreadMode::Pad,
                quality,
                f32::from(image.opacity) / 255.0,
                to_dest,
            ),
            anti_alias: image.rotation_deg != 0.0,
            ..Paint::default()
        };
        pixmap.fill_rect(dest, &paint, place, None);
        let mut alpha: Vec<u8> = pixmap.pixels().iter().map(|pixel| pixel.alpha()).collect();
        blur::blur_alpha(&mut alpha, width as usize, height as usize, sigma);
        Some(Self {
            alpha,
            width,
            height,
            margin,
            colored: None,
        })
    }

    /// The top left corner of the mask of [`ShadowMask::of_image`] in scene pixels for
    /// `shadow` now.
    pub fn image_origin(&self, shadow: &ImageShadow) -> (i32, i32) {
        let (left, top, _, _) = turned_bounds(shadow.image.dest, shadow.image.rotation_deg);
        #[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
        let at = |value: f32| value.round() as i32;
        (
            at(left - self.margin + shadow.offset.x),
            at(top - self.margin + shadow.offset.y),
        )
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

/// The bounds (left, top, right, bottom) of `dest` turned by `degrees` around its center.
fn turned_bounds(dest: IntRect, degrees: f32) -> (f32, f32, f32, f32) {
    let (width, height) = (f32_of(dest.width), f32_of(dest.height));
    #[expect(
        clippy::cast_precision_loss,
        reason = "scene coordinates are far below 2^24"
    )]
    let center = (dest.x as f32 + width / 2.0, dest.y as f32 + height / 2.0);
    let (sin, cos) = degrees.to_radians().sin_cos();
    let half_x = (width * cos).abs() / 2.0 + (height * sin).abs() / 2.0;
    let half_y = (width * sin).abs() / 2.0 + (height * cos).abs() / 2.0;
    (
        center.0 - half_x,
        center.1 - half_y,
        center.0 + half_x,
        center.1 + half_y,
    )
}

#[expect(
    clippy::cast_precision_loss,
    reason = "picture sizes are far below 2^24"
)]
fn f32_of(length: u32) -> f32 {
    length as f32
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
