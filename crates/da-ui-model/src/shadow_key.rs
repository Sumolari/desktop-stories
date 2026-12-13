//! The keys of the shadow masks that the back ends keep. A mask depends on the form of its
//! shape and not on its position, so the key is the key of the model with the form of the
//! shape, the blur and the spread. When an element changes its size, its shadow changes too.

use std::hash::{DefaultHasher, Hash, Hasher};

use crate::{CacheKey, ImageShadow, PathCmd, PointF, Shadow, Shape};

impl Shadow {
    /// The key of the blurred mask of this shadow.
    #[must_use]
    pub fn mask_key(&self) -> CacheKey {
        let mut hasher = DefaultHasher::new();
        self.cache.hash(&mut hasher);
        hash_floats(&mut hasher, &[self.blur_px, self.spread_px]);
        self.inset.hash(&mut hasher);
        hash_form(&mut hasher, &self.shape);
        CacheKey(hasher.finish())
    }
}

impl ImageShadow {
    /// The key of the blurred mask of this shadow.
    #[must_use]
    pub fn mask_key(&self) -> CacheKey {
        let mut hasher = DefaultHasher::new();
        self.cache.hash(&mut hasher);
        self.image.texture.hash(&mut hasher);
        let source = self.image.source;
        (source.x, source.y, source.width, source.height).hash(&mut hasher);
        (self.image.dest.width, self.image.dest.height).hash(&mut hasher);
        hash_floats(&mut hasher, &[self.image.rotation_deg, self.blur_px]);
        CacheKey(hasher.finish())
    }
}

fn hash_floats(hasher: &mut DefaultHasher, values: &[f32]) {
    for value in values {
        value.to_bits().hash(hasher);
    }
}

/// Hashes the shape relative to one of its points, so that the position does not count.
fn hash_form(hasher: &mut DefaultHasher, shape: &Shape) {
    let point = |hasher: &mut DefaultHasher, at: PointF, from: PointF| {
        hash_floats(hasher, &[at.x - from.x, at.y - from.y]);
    };
    match shape {
        Shape::Rect(rect) => {
            0u8.hash(hasher);
            hash_floats(hasher, &[rect.width, rect.height]);
        }
        Shape::RoundRect { rect, radii } => {
            1u8.hash(hasher);
            hash_floats(
                hasher,
                &[
                    rect.width,
                    rect.height,
                    radii.top_left,
                    radii.top_right,
                    radii.bottom_right,
                    radii.bottom_left,
                ],
            );
        }
        Shape::Ellipse(rect) => {
            2u8.hash(hasher);
            hash_floats(hasher, &[rect.width, rect.height]);
        }
        Shape::RingArc {
            inner_radius,
            outer_radius,
            start_deg,
            sweep_deg,
            ..
        } => {
            3u8.hash(hasher);
            hash_floats(
                hasher,
                &[*inner_radius, *outer_radius, *start_deg, *sweep_deg],
            );
        }
        Shape::Polygon(points) => {
            4u8.hash(hasher);
            let from = points.first().copied().unwrap_or_default();
            for &at in points {
                point(hasher, at, from);
            }
        }
        Shape::Path(commands) => {
            5u8.hash(hasher);
            let from = commands
                .iter()
                .find_map(|command| match *command {
                    PathCmd::MoveTo(at) | PathCmd::LineTo(at) => Some(at),
                    PathCmd::QuadTo { to, .. } | PathCmd::CubicTo { to, .. } => Some(to),
                    PathCmd::Close => None,
                })
                .unwrap_or_default();
            for command in commands {
                match *command {
                    PathCmd::MoveTo(at) => {
                        0u8.hash(hasher);
                        point(hasher, at, from);
                    }
                    PathCmd::LineTo(at) => {
                        1u8.hash(hasher);
                        point(hasher, at, from);
                    }
                    PathCmd::QuadTo { control, to } => {
                        2u8.hash(hasher);
                        point(hasher, control, from);
                        point(hasher, to, from);
                    }
                    PathCmd::CubicTo {
                        control1,
                        control2,
                        to,
                    } => {
                        3u8.hash(hasher);
                        point(hasher, control1, from);
                        point(hasher, control2, from);
                        point(hasher, to, from);
                    }
                    PathCmd::Close => 4u8.hash(hasher),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{CacheKey, PointF, Radii, RectF, Rgba, Shadow, Shape};

    fn shadow(rect: RectF) -> Shadow {
        Shadow {
            cache: CacheKey(7),
            shape: Shape::RoundRect {
                rect,
                radii: Radii::all(4.0),
            },
            offset: PointF::new(0.0, 2.0),
            blur_px: 8.0,
            spread_px: 0.0,
            color: Rgba::rgb(0, 0, 0),
            inset: false,
        }
    }

    #[test]
    fn the_mask_key_changes_with_the_size_and_not_with_the_position() {
        let first = shadow(RectF::new(10.0, 10.0, 100.0, 40.0));
        let moved = shadow(RectF::new(50.0, 70.0, 100.0, 40.0));
        let grown = shadow(RectF::new(10.0, 10.0, 120.0, 40.0));
        assert_eq!(first.mask_key(), moved.mask_key());
        assert_ne!(first.mask_key(), grown.mask_key());
    }
}
