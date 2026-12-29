//! The cache keys of the journal and pause menu pictures (`Ui::keep_pictures`): a hash of the
//! items of a part. The last keys stay with their items, so that a part that did not change
//! (each frame of a lifted tab) needs no new hash.
//!
//! Each [`Feed`] takes its value apart with no `..`, so that a new field does not build
//! until the hash has it too: two items that are not equal give other keys. A float goes in
//! as its bits (-0.0 is not 0.0), as the Debug text of the items did before, which cost
//! about 1 ms of each frame of a new journal part on the Apple TV HD.

use std::hash::{DefaultHasher, Hash, Hasher};

use crate::{
    Backdrop, CacheKey, Dash, DrawItem, Fade, Filter, GradientStop, Image, ImageShadow, Layer,
    LayerTransform, Lift, LinePattern, Paint, PartId, PathCmd, PointF, Radii, RectF, Shadow, Shape,
    Stroke, TextBand, TextLine, TextSpan, TextStyle,
};

/// The keys that stay: a few journal parts (its cover, and its sections) and the dialogs.
const KEPT: usize = 12;

#[derive(Default)]
pub struct PictureKeys {
    /// Most recent last.
    kept: Vec<(PartId, Vec<DrawItem>, CacheKey)>,
}

impl PictureKeys {
    /// The key of `items` of the part `id`: equal items give equal keys.
    pub fn key(&mut self, id: PartId, items: &[DrawItem]) -> CacheKey {
        if let Some(at) = self
            .kept
            .iter()
            .position(|(kept_id, kept, _)| *kept_id == id && kept.as_slice() == items)
        {
            let entry = self.kept.remove(at);
            let key = entry.2;
            self.kept.push(entry);
            return key;
        }
        let mut hasher = DefaultHasher::new();
        id.hash(&mut hasher);
        items.feed(&mut hasher);
        let key = CacheKey(hasher.finish());
        if self.kept.len() >= KEPT {
            self.kept.remove(0);
        }
        self.kept.push((id, items.to_vec(), key));
        key
    }
}

/// All of a value into a hash (see the module).
trait Feed {
    fn feed(&self, hasher: &mut DefaultHasher);
}

impl Feed for f32 {
    fn feed(&self, hasher: &mut DefaultHasher) {
        hasher.write_u32(self.to_bits());
    }
}

/// The values that have `Hash` already.
macro_rules! feed_by_hash {
    ($($kind:ty),*) => {$(
        impl Feed for $kind {
            fn feed(&self, hasher: &mut DefaultHasher) {
                self.hash(hasher);
            }
        }
    )*};
}

feed_by_hash!(
    u8,
    u16,
    bool,
    String,
    crate::Rgba,
    crate::IntRect,
    crate::FontFamily,
    crate::LineCap,
    crate::LineJoin,
    crate::NoiseKind,
    crate::TextureId,
    CacheKey
);

impl<T: Feed> Feed for [T] {
    fn feed(&self, hasher: &mut DefaultHasher) {
        hasher.write_usize(self.len());
        for value in self {
            value.feed(hasher);
        }
    }
}

impl<T: Feed> Feed for Vec<T> {
    fn feed(&self, hasher: &mut DefaultHasher) {
        self.as_slice().feed(hasher);
    }
}

impl<T: Feed> Feed for Option<T> {
    fn feed(&self, hasher: &mut DefaultHasher) {
        match self {
            None => hasher.write_u8(0),
            Some(value) => {
                hasher.write_u8(1);
                value.feed(hasher);
            }
        }
    }
}

/// Feeds each value in turn.
macro_rules! feed {
    ($hasher:expr; $($value:expr),* $(,)?) => {
        {
            $($value.feed($hasher);)*
        }
    };
}

impl Feed for DrawItem {
    fn feed(&self, hasher: &mut DefaultHasher) {
        std::mem::discriminant(self).hash(hasher);
        match self {
            Self::Lift(lift) => lift.feed(hasher),
            Self::FillRect { rect, color } => feed!(hasher; rect, color),
            Self::Fill { shape, paint } => feed!(hasher; shape, paint),
            Self::Stroke { shape, stroke } => feed!(hasher; shape, stroke),
            Self::Image(image) => image.feed(hasher),
            Self::Text(line) => line.feed(hasher),
            Self::Shadow(shadow) => shadow.feed(hasher),
            Self::ImageShadow(shadow) => shadow.feed(hasher),
            Self::PushClip(shape) => shape.feed(hasher),
            Self::PushLayer(layer) => layer.feed(hasher),
            Self::Backdrop(backdrop) => backdrop.feed(hasher),
            Self::PopClip | Self::PopLayer => {}
        }
    }
}

impl Feed for Lift {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            rect,
            radius,
            scale,
            px,
            joined,
            items,
        } = self;
        feed!(hasher; rect, radius, scale, px, joined, items);
    }
}

impl Feed for PointF {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self { x, y } = self;
        feed!(hasher; x, y);
    }
}

impl Feed for RectF {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            x,
            y,
            width,
            height,
        } = self;
        feed!(hasher; x, y, width, height);
    }
}

impl Feed for Radii {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        } = self;
        feed!(hasher; top_left, top_right, bottom_right, bottom_left);
    }
}

impl Feed for PathCmd {
    fn feed(&self, hasher: &mut DefaultHasher) {
        std::mem::discriminant(self).hash(hasher);
        match self {
            Self::MoveTo(to) | Self::LineTo(to) => to.feed(hasher),
            Self::QuadTo { control, to } => feed!(hasher; control, to),
            Self::CubicTo {
                control1,
                control2,
                to,
            } => feed!(hasher; control1, control2, to),
            Self::Close => {}
        }
    }
}

impl Feed for Shape {
    fn feed(&self, hasher: &mut DefaultHasher) {
        std::mem::discriminant(self).hash(hasher);
        match self {
            Self::Rect(rect) | Self::Ellipse(rect) => rect.feed(hasher),
            Self::RoundRect { rect, radii } => feed!(hasher; rect, radii),
            Self::RingArc {
                center,
                inner_radius,
                outer_radius,
                start_deg,
                sweep_deg,
            } => feed!(hasher; center, inner_radius, outer_radius, start_deg, sweep_deg),
            Self::Polygon(points) => points.feed(hasher),
            Self::Path(commands) => commands.feed(hasher),
        }
    }
}

impl Feed for GradientStop {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self { offset, color } = self;
        feed!(hasher; offset, color);
    }
}

impl Feed for LinePattern {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            angle_deg,
            period_px,
            line_px,
            color,
            background,
        } = self;
        feed!(hasher; angle_deg, period_px, line_px, color, background);
    }
}

impl Feed for Paint {
    fn feed(&self, hasher: &mut DefaultHasher) {
        std::mem::discriminant(self).hash(hasher);
        match self {
            Self::Solid(color) => color.feed(hasher),
            Self::Linear { start, end, stops } => feed!(hasher; start, end, stops),
            Self::Radial {
                center,
                radius,
                stops,
            } => feed!(hasher; center, radius, stops),
            Self::Lines(pattern) => pattern.feed(hasher),
            Self::Noise { kind, opacity } => feed!(hasher; kind, opacity),
        }
    }
}

impl Feed for Dash {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self { on, off, offset } = self;
        feed!(hasher; on, off, offset);
    }
}

impl Feed for Stroke {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            width,
            paint,
            dash,
            cap,
            join,
        } = self;
        feed!(hasher; width, paint, dash, cap, join);
    }
}

impl Feed for Image {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            texture,
            source,
            dest,
            rotation_deg,
            opacity,
        } = self;
        feed!(hasher; texture, source, dest, rotation_deg, opacity);
    }
}

impl Feed for TextStyle {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            family,
            weight,
            size_px,
            letter_spacing_em,
        } = self;
        feed!(hasher; family, weight, size_px, letter_spacing_em);
    }
}

impl Feed for TextBand {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            color,
            top_em,
            bottom_em,
        } = self;
        feed!(hasher; color, top_em, bottom_em);
    }
}

impl Feed for TextSpan {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            text,
            style,
            color,
            band,
        } = self;
        feed!(hasher; text, style, color, band);
    }
}

impl Feed for TextLine {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            origin,
            spans,
            max_width,
        } = self;
        feed!(hasher; origin, spans, max_width);
    }
}

impl Feed for Shadow {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            cache,
            shape,
            offset,
            blur_px,
            spread_px,
            color,
            inset,
        } = self;
        feed!(hasher; cache, shape, offset, blur_px, spread_px, color, inset);
    }
}

impl Feed for ImageShadow {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            cache,
            image,
            offset,
            blur_px,
            color,
        } = self;
        feed!(hasher; cache, image, offset, blur_px, color);
    }
}

impl Feed for Backdrop {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self { rect, sigma, tint } = self;
        feed!(hasher; rect, sigma, tint);
    }
}

impl Feed for Filter {
    fn feed(&self, hasher: &mut DefaultHasher) {
        std::mem::discriminant(self).hash(hasher);
        match self {
            Self::Sepia { amount } => amount.feed(hasher),
        }
    }
}

impl Feed for LayerTransform {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            center,
            degrees,
            scale,
            offset,
        } = self;
        feed!(hasher; center, degrees, scale, offset);
    }
}

impl Feed for Fade {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            top,
            bottom,
            top_band,
            bottom_band,
        } = self;
        feed!(hasher; top, bottom, top_band, bottom_band);
    }
}

impl Feed for Layer {
    fn feed(&self, hasher: &mut DefaultHasher) {
        let Self {
            opacity,
            filter,
            cache,
            transform,
            fade,
        } = self;
        feed!(hasher; opacity, filter, cache, transform, fade);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FontFamily, IntRect, Rgba};

    fn rect(x: i32) -> DrawItem {
        DrawItem::FillRect {
            rect: IntRect::new(x, 0, 4, 4),
            color: Rgba::rgb(1, 2, 3),
        }
    }

    #[test]
    fn equal_items_give_equal_keys_and_other_items_other_keys() {
        let mut keys = PictureKeys::default();
        let first = keys.key(PartId(1), &[rect(0)]);
        assert_eq!(keys.key(PartId(1), &[rect(0)]), first);
        assert_ne!(keys.key(PartId(1), &[rect(1)]), first);
        assert_ne!(keys.key(PartId(2), &[rect(0)]), first);
        let mut fresh = PictureKeys::default();
        assert_eq!(
            fresh.key(PartId(1), &[rect(0)]),
            first,
            "the key comes from the items"
        );
    }

    fn key_of(item: DrawItem) -> CacheKey {
        PictureKeys::default().key(PartId(1), &[item])
    }

    fn text(words: &str, x: f32) -> DrawItem {
        DrawItem::Text(TextLine {
            origin: PointF::new(x, 2.0),
            spans: vec![TextSpan {
                text: words.to_owned(),
                style: TextStyle {
                    family: FontFamily::Alegreya,
                    weight: 400,
                    size_px: 16.0,
                    letter_spacing_em: 0.0,
                },
                color: Rgba::rgb(1, 2, 3),
                band: None,
            }],
            max_width: None,
        })
    }

    #[test]
    fn each_field_and_each_float_bit_counts() {
        assert_eq!(
            key_of(text("Bonifacio", 1.0)),
            key_of(text("Bonifacio", 1.0))
        );
        assert_ne!(
            key_of(text("Bonifacio", 1.0)),
            key_of(text("Bonifacia", 1.0))
        );
        assert_ne!(
            key_of(text("Bonifacio", 0.0)),
            key_of(text("Bonifacio", -0.0))
        );
        let spans = |words: &[&str]| {
            let DrawItem::Text(mut line) = text("", 1.0) else {
                unreachable!()
            };
            let span = line.spans[0].clone();
            line.spans = words
                .iter()
                .map(|&words| TextSpan {
                    text: words.to_owned(),
                    ..span.clone()
                })
                .collect();
            key_of(DrawItem::Text(line))
        };
        assert_ne!(
            spans(&["ab", "c"]),
            spans(&["a", "bc"]),
            "a text keeps its end"
        );
        let lift = |items| {
            key_of(DrawItem::Lift(Lift {
                rect: RectF::new(0.0, 0.0, 4.0, 4.0),
                radius: 1.0,
                scale: 1.1,
                px: 2.0,
                joined: None,
                items,
            }))
        };
        assert_ne!(
            lift(vec![rect(0)]),
            lift(vec![rect(1)]),
            "the items in a lift"
        );
        assert_ne!(
            lift(vec![DrawItem::PopClip]),
            lift(vec![DrawItem::PopLayer])
        );
    }
}
