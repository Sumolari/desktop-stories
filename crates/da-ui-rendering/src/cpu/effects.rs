//! Shadows (blurred shape masks), the backdrop blur, the sepia filter and the layer fade.

use da_ui_model::{Fade, Filter, ImageShadow, IntRect, Layer, Rgba, Shadow};
use tiny_skia::{
    BlendMode, FillRule, FilterQuality, IntSize, LineJoin, Mask, Paint, Pattern, Pixmap,
    PixmapPaint, PremultipliedColorU8, Shader, SpreadMode, Stroke, Transform,
};

use super::geometry;
use crate::blur;

/// The blurred mask of a shadow, in its own pixels. Pixel `(0, 0)` is at `left`, `top` of the
/// shape (after the spread) in scene coordinates, minus the margin. A large blur keeps the
/// mask at 1 / `factor` of its size (see [`blur::reduction`]); [`blur::scale_up`] gives the
/// full size.
pub struct ShadowMask {
    /// The coverage at 1 / `factor` of the size, row by row.
    alpha: Vec<u8>,
    width: u32,
    height: u32,
    factor: u32,
    /// From the shape bounds to the mask origin.
    margin: f32,
    /// The mask in one color at the full size; made again when the color changes.
    colored: Option<(Rgba, Pixmap)>,
}

/// The coverage of a [`ShadowMask`] as it keeps it.
pub struct MaskPixels<'a> {
    /// The coverage at 1 / `factor` of the size, row by row.
    pub alpha: &'a [u8],
    /// The width and the height of `alpha`.
    pub small: (u32, u32),
    pub factor: u32,
    /// The width and the height of the mask at the full size.
    pub size: (u32, u32),
}

impl ShadowMask {
    /// The coverage of the mask, as it keeps it.
    #[must_use]
    pub fn pixels(&self) -> MaskPixels<'_> {
        MaskPixels {
            alpha: &self.alpha,
            small: (
                self.width.div_ceil(self.factor),
                self.height.div_ceil(self.factor),
            ),
            factor: self.factor,
            size: (self.width, self.height),
        }
    }

    /// The bytes that the mask keeps: the alpha and the colored copy.
    #[must_use]
    pub fn bytes(&self) -> usize {
        self.alpha.len()
            + self
                .colored
                .as_ref()
                .map_or(0, |(_, pixmap)| pixmap.data().len())
    }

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
        // A large blur works on a smaller mask (see `blur::reduction`).
        let factor = blur::reduction(sigma);
        let (small_width, small_height) = (width.div_ceil(factor), height.div_ceil(factor));
        let mut mask = Mask::new(small_width, small_height)?;
        #[expect(clippy::cast_precision_loss, reason = "a factor from 1 to 8")]
        let scale = 1.0 / factor as f32;
        let mut to_local = Transform::from_scale(scale, scale).pre_concat(
            Transform::from_translate(margin - bounds.left(), margin - bounds.top()),
        );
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
        let small = (small_width as usize, small_height as usize);
        blur::blur_alpha(&mut alpha, small.0, small.1, sigma * scale);
        Some(Self {
            alpha,
            width,
            height,
            factor,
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
            factor: 1,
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
            let pixels = self.pixels();
            let full = if self.factor > 1 {
                let small = (pixels.small.0 as usize, pixels.small.1 as usize);
                let size = (self.width as usize, self.height as usize);
                std::borrow::Cow::Owned(blur::scale_up(&self.alpha, small, self.factor, size))
            } else {
                std::borrow::Cow::Borrowed(&self.alpha[..])
            };
            for (pixel, &coverage) in pixmap.pixels_mut().iter_mut().zip(full.iter()) {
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

/// Blurs the pixels of `rect` (target pixels) with the standard deviation `sigma`, then
/// fills `tint` over them, where `mask` lets ([`da_ui_model::Backdrop`]). The blur reads the
/// pixels up to [`blur::reach`] around `rect`; past the target edges the edge pixels repeat.
pub fn backdrop(target: &mut Pixmap, rect: IntRect, sigma: f32, tint: Rgba, mask: Option<&Mask>) {
    let bounds = IntRect::new(0, 0, target.width(), target.height());
    let Some(rect) = rect.intersection(&bounds) else {
        return;
    };
    let reach = i32::try_from(blur::reach(sigma)).unwrap_or(i32::MAX / 4);
    if reach > 0
        && let Some(blurred) = blurred(target, rect, sigma, reach)
    {
        let paint = PixmapPaint {
            blend_mode: BlendMode::Source,
            ..PixmapPaint::default()
        };
        target.draw_pixmap(
            rect.x,
            rect.y,
            blurred.as_ref(),
            &paint,
            Transform::identity(),
            mask,
        );
    }
    let paint = Paint {
        shader: Shader::SolidColor(super::paint::color(tint)),
        anti_alias: false,
        ..Paint::default()
    };
    if let Some(area) = geometry::to_rect(rect.into()) {
        target.fill_rect(area, &paint, Transform::identity(), mask);
    }
}

/// The pixels of `rect` blurred, in a pixmap of the rect size.
fn blurred(target: &Pixmap, rect: IntRect, sigma: f32, reach: i32) -> Option<Pixmap> {
    let index = |value: i32| usize::try_from(value).unwrap_or(0);
    let (width, height) = (target.width().cast_signed(), target.height().cast_signed());
    // The plane covers `rect` and `2 × reach` px around it: the pixels in the inner reach are
    // read, the pixels in the outer reach take the blur that leaks out of the plane.
    let pad = 2 * reach;
    let (left, top) = (rect.x - pad, rect.y - pad);
    let plane_w = index(rect.width.cast_signed() + 2 * pad);
    let plane_h = index(rect.height.cast_signed() + 2 * pad);
    let data = target.data();
    let source = |x: i32, y: i32| {
        let (x, y) = (x.clamp(0, width - 1), y.clamp(0, height - 1));
        (index(y) * index(width) + index(x)) * 4
    };
    let mut out = vec![0u8; rect.width as usize * rect.height as usize * 4];
    let mut plane = vec![0u8; plane_w * plane_h];
    for channel in 0..4 {
        for (row, line) in plane.chunks_exact_mut(plane_w).enumerate() {
            let y = top + i32::try_from(row).unwrap_or(0);
            for (column, value) in line.iter_mut().enumerate() {
                let x = left + i32::try_from(column).unwrap_or(0);
                *value = data[source(x, y) + channel];
            }
        }
        blur::blur_alpha(&mut plane, plane_w, plane_h, sigma);
        let pad = index(pad);
        for (row, line) in out.chunks_exact_mut(rect.width as usize * 4).enumerate() {
            let from = &plane[(row + pad) * plane_w + pad..];
            for (pixel, &value) in line.as_chunks_mut::<4>().0.iter_mut().zip(from) {
                pixel[channel] = value;
            }
        }
    }
    // Rounding in each channel can put a color above its alpha.
    for pixel in out.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        for value in &mut pixel[..3] {
            *value = (*value).min(alpha);
        }
    }
    Pixmap::from_vec(out, IntSize::from_wh(rect.width, rect.height)?)
}

/// Applies the filter and then the fade of `layer` to its drawn pixels, whose row 0 is at the
/// scene height `origin_y`.
pub fn finish_layer(pixmap: &mut Pixmap, layer: Layer, origin_y: i32) {
    if let Some(filter) = layer.filter {
        apply_filter(pixmap, filter);
    }
    if let Some(fade) = layer.fade {
        apply_fade(pixmap, fade, origin_y);
    }
}

/// Applies `fade` to premultiplied pixels whose row 0 is at the scene height `origin_y`:
/// each row takes the opacity at its middle.
pub fn apply_fade(pixmap: &mut Pixmap, fade: Fade, origin_y: i32) {
    let width = pixmap.width() as usize * 4;
    for (row, pixels) in pixmap.data_mut().chunks_exact_mut(width).enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "scene rows are far below 2^24")]
        let y = (origin_y as f32) + row as f32 + 0.5;
        let alpha = fade.alpha(y);
        if alpha >= 1.0 {
            continue;
        }
        for value in pixels {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "0 to 255 times 0 to 1"
            )]
            let scaled = (f32::from(*value) * alpha).round() as u8;
            *value = scaled;
        }
    }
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
