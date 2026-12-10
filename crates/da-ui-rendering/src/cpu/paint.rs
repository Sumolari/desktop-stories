//! Scene paints as `tiny-skia` shaders. The shaders are in scene coordinates; the draw
//! transform moves them with the path.

use std::collections::HashMap;

use da_ui_model::{GradientStop, LinePattern, NoiseKind, Paint, Rgba};
use tiny_skia::{
    Color, FilterQuality, LinearGradient, Pattern, Pixmap, Point, RadialGradient, Shader,
    SpreadMode, Transform,
};

use crate::texture;

pub fn color(rgba: Rgba) -> Color {
    Color::from_rgba8(rgba.r, rgba.g, rgba.b, rgba.a)
}

/// The pictures that paints need: noise textures of the scene size and line pattern tiles.
/// Both start at the scene origin, so they stay in place when only a dirty rect draws.
pub struct PaintTextures {
    /// Device pixels for each CSS pixel, for the noise frequencies.
    scale: f32,
    size: (u32, u32),
    noise: HashMap<NoiseKind, Pixmap>,
    lines: Vec<(LinePattern, Pixmap)>,
}

impl PaintTextures {
    pub fn new() -> Self {
        Self {
            scale: 1.0,
            size: (0, 0),
            noise: HashMap::new(),
            lines: Vec::new(),
        }
    }

    pub fn set_scale(&mut self, scale: f32) {
        if scale.to_bits() != self.scale.to_bits() {
            self.scale = scale;
            self.noise.clear();
        }
    }

    pub fn set_size(&mut self, width: u32, height: u32) {
        if (width, height) != self.size {
            self.size = (width, height);
            self.noise.clear();
        }
    }

    /// Makes the picture that `paint` needs, if it is not made yet.
    pub fn prepare(&mut self, paint: &Paint) {
        match paint {
            Paint::Noise { kind, .. } => {
                let (width, height) = self.size;
                let scale = self.scale;
                self.noise
                    .entry(*kind)
                    .or_insert_with(|| texture::noise(*kind, width, height, scale));
            }
            // The pattern is in device pixels already, so the scale is 1.
            Paint::Lines(pattern) if !self.lines.iter().any(|(known, _)| known == pattern) => {
                self.lines
                    .push((*pattern, texture::line_pattern(pattern, 1.0)));
            }
            _ => {}
        }
    }

    /// Drops the line tiles that `used` does not have.
    pub fn keep_lines(&mut self, used: &[LinePattern]) {
        self.lines.retain(|(pattern, _)| used.contains(pattern));
    }

    /// The shader of `paint`, or `None` if it draws nothing (no stops, a period of zero, a
    /// picture that [`Self::prepare`] did not make).
    pub fn shader(&self, paint: &Paint) -> Option<Shader<'_>> {
        match paint {
            Paint::Solid(rgba) => Some(Shader::SolidColor(color(*rgba))),
            Paint::Linear { start, end, stops } => {
                let last = stops.last()?;
                LinearGradient::new(
                    Point::from_xy(start.x, start.y),
                    Point::from_xy(end.x, end.y),
                    gradient_stops(stops),
                    SpreadMode::Pad,
                    Transform::identity(),
                )
                .or(Some(Shader::SolidColor(color(last.color))))
            }
            Paint::Radial {
                center,
                radius,
                stops,
            } => {
                let last = stops.last()?;
                let center = Point::from_xy(center.x, center.y);
                RadialGradient::new(
                    center,
                    0.0,
                    center,
                    *radius,
                    gradient_stops(stops),
                    SpreadMode::Pad,
                    Transform::identity(),
                )
                .or(Some(Shader::SolidColor(color(last.color))))
            }
            Paint::Lines(pattern) => {
                if pattern.period_px <= 0.0 {
                    return None;
                }
                let (_, tile) = self.lines.iter().find(|(known, _)| known == pattern)?;
                Some(Pattern::new(
                    tile.as_ref(),
                    SpreadMode::Repeat,
                    FilterQuality::Nearest,
                    1.0,
                    Transform::identity(),
                ))
            }
            Paint::Noise { kind, opacity } => self.noise.get(kind).map(|noise| {
                Pattern::new(
                    noise.as_ref(),
                    SpreadMode::Pad,
                    FilterQuality::Nearest,
                    f32::from(*opacity) / 255.0,
                    Transform::identity(),
                )
            }),
        }
    }
}

fn gradient_stops(stops: &[GradientStop]) -> Vec<tiny_skia::GradientStop> {
    stops
        .iter()
        .map(|stop| tiny_skia::GradientStop::new(stop.offset, color(stop.color)))
        .collect()
}
