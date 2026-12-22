//! Scene shapes to triangles with `lyon`, for fills, strokes and stencil clips.
//!
//! The outline of each shape comes from [`crate::cpu::geometry::path`], so both back ends use
//! the same curves (the same rounded-rect radii rule, the same ring arcs). A dashed stroke
//! splits the outline with `tiny-skia` (`Path::dash`), as the CPU back end does, and then
//! `lyon` strokes each dash. The meshes are in scene pixels; [`MeshCache`] keeps them by shape,
//! stroke and scale.

use std::collections::HashMap;
use std::sync::Arc;

use da_ui_model::{LineCap, LineJoin, PathCmd, Shape, Stroke};
use lyon_tessellation::math::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, StrokeOptions,
    StrokeTessellator, StrokeVertex, VertexBuffers,
};

use crate::cpu::geometry;

/// The largest distance in device pixels between a curve and its straight segments.
pub const TOLERANCE_PX: f32 = 0.1;

/// The miter limit of `tiny-skia` (`Stroke::default()`) and of `lyon` is 4.
const MITER_LIMIT: f32 = 4.0;

/// Triangles: vertex positions in scene pixels, and three vertex indices for each triangle.
pub type Mesh = VertexBuffers<[f32; 2], u32>;

/// The triangles that fill `shape`. `None` if the shape has no area or `lyon` fails.
/// `scale` is device pixels for each scene pixel; it sets the tolerance of the curves.
#[must_use]
pub fn fill(shape: &Shape, scale: f32) -> Option<Mesh> {
    let (outline, rule) = geometry::path(shape)?;
    let rule = match rule {
        tiny_skia::FillRule::Winding => FillRule::NonZero,
        tiny_skia::FillRule::EvenOdd => FillRule::EvenOdd,
    };
    let path = to_lyon(&outline);
    let mut mesh = Mesh::new();
    FillTessellator::new()
        .tessellate_path(
            &path,
            &FillOptions::tolerance(tolerance(scale)).with_fill_rule(rule),
            &mut BuffersBuilder::new(&mut mesh, |vertex: FillVertex| vertex.position().to_array()),
        )
        .ok()?;
    Some(mesh)
}

/// The triangles of the stroke of `shape` (width, dash, cap and join of `stroke`). `None` if
/// the shape has no outline, the dash removes all of it, or `lyon` fails.
///
/// A width of zero or less is a hairline in `tiny-skia`; here it is one device pixel wide.
#[must_use]
pub fn stroke(shape: &Shape, stroke: &Stroke, scale: f32) -> Option<Mesh> {
    let (mut outline, _) = geometry::path(shape)?;
    if let Some(dash) = stroke.dash {
        let dash = tiny_skia::StrokeDash::new(vec![dash.on, dash.off], dash.offset)?;
        outline = outline.dash(&dash, scale.max(f32::MIN_POSITIVE))?;
    }
    let path = to_lyon(&outline);
    let width = if stroke.width > 0.0 {
        stroke.width
    } else {
        1.0 / scale.max(f32::MIN_POSITIVE)
    };
    let options = StrokeOptions::tolerance(tolerance(scale))
        .with_line_width(width)
        .with_line_cap(match stroke.cap {
            LineCap::Butt => lyon_tessellation::LineCap::Butt,
            LineCap::Round => lyon_tessellation::LineCap::Round,
            LineCap::Square => lyon_tessellation::LineCap::Square,
        })
        .with_line_join(match stroke.join {
            LineJoin::Miter => lyon_tessellation::LineJoin::Miter,
            LineJoin::Round => lyon_tessellation::LineJoin::Round,
            LineJoin::Bevel => lyon_tessellation::LineJoin::Bevel,
        })
        .with_miter_limit(MITER_LIMIT);
    let mut mesh = Mesh::new();
    StrokeTessellator::new()
        .tessellate_path(
            &path,
            &options,
            &mut BuffersBuilder::new(&mut mesh, |vertex: StrokeVertex| {
                vertex.position().to_array()
            }),
        )
        .ok()?;
    Some(mesh)
}

fn tolerance(scale: f32) -> f32 {
    TOLERANCE_PX / scale.max(f32::MIN_POSITIVE)
}

/// The same outline as a `lyon` path. Each `MoveTo` starts a new sub-path; `Close` closes it.
fn to_lyon(outline: &tiny_skia::Path) -> Path {
    let mut builder = Path::builder();
    let mut open = false;
    let mut last = point(0.0, 0.0);
    for segment in outline.segments() {
        let draws = !matches!(
            segment,
            tiny_skia::PathSegment::MoveTo(_) | tiny_skia::PathSegment::Close
        );
        if draws && !open {
            builder.begin(last);
            open = true;
        }
        match segment {
            tiny_skia::PathSegment::MoveTo(to) => {
                if open {
                    builder.end(false);
                }
                last = point(to.x, to.y);
                builder.begin(last);
                open = true;
            }
            tiny_skia::PathSegment::LineTo(to) => {
                last = point(to.x, to.y);
                builder.line_to(last);
            }
            tiny_skia::PathSegment::QuadTo(control, to) => {
                last = point(to.x, to.y);
                builder.quadratic_bezier_to(point(control.x, control.y), last);
            }
            tiny_skia::PathSegment::CubicTo(control1, control2, to) => {
                last = point(to.x, to.y);
                builder.cubic_bezier_to(
                    point(control1.x, control1.y),
                    point(control2.x, control2.y),
                    last,
                );
            }
            tiny_skia::PathSegment::Close => {
                if open {
                    builder.end(true);
                    open = false;
                }
            }
        }
    }
    if open {
        builder.end(false);
    }
    builder.build()
}

/// What a mesh is made from: a fill or a stroke of a shape at a scale.
#[derive(Clone, Copy, Debug)]
pub enum MeshKind<'a> {
    Fill,
    Stroke(&'a Stroke),
}

/// The meshes of the last frames, by shape, stroke and scale. When it has more than
/// `capacity` meshes, it removes the quarter of the meshes that were not used for the longest time.
pub struct MeshCache {
    capacity: usize,
    clock: u64,
    meshes: HashMap<Vec<u32>, (u64, Option<Arc<Mesh>>)>,
    /// The key of the last call: a call that finds its mesh makes no new key.
    key: Vec<u32>,
    hits: u64,
    misses: u64,
}

impl MeshCache {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            clock: 0,
            meshes: HashMap::new(),
            key: Vec::new(),
            hits: 0,
            misses: 0,
        }
    }

    /// The mesh of `shape` for `kind` at `scale`: from the cache, or made now and kept.
    /// `None` if the shape gives no triangles (the cache keeps that result too).
    pub fn get(&mut self, shape: &Shape, kind: MeshKind<'_>, scale: f32) -> Option<Arc<Mesh>> {
        self.clock += 1;
        write_key(&mut self.key, shape, kind, scale);
        if let Some((used, mesh)) = self.meshes.get_mut(self.key.as_slice()) {
            *used = self.clock;
            self.hits += 1;
            return mesh.clone();
        }
        self.misses += 1;
        let mesh = match kind {
            MeshKind::Fill => fill(shape, scale),
            MeshKind::Stroke(stroke_style) => stroke(shape, stroke_style, scale),
        }
        .filter(|mesh| !mesh.indices.is_empty())
        .map(Arc::new);
        if self.meshes.len() >= self.capacity {
            // Drop the oldest quarter at once: a search of the oldest mesh for each new mesh
            // is slow when a new screen makes many meshes.
            let mut used: Vec<u64> = self.meshes.values().map(|(used, _)| *used).collect();
            let cut = used.len() / 4;
            let (_, &mut last_dropped, _) = used.select_nth_unstable(cut);
            self.meshes.retain(|_, (used, _)| *used > last_dropped);
        }
        self.meshes
            .insert(self.key.clone(), (self.clock, mesh.clone()));
        mesh
    }

    /// The count of meshes in the cache.
    #[must_use]
    pub fn len(&self) -> usize {
        self.meshes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.meshes.is_empty()
    }

    /// The counts of calls of [`Self::get`] that found a mesh and that made one.
    #[must_use]
    pub const fn stats(&self) -> (u64, u64) {
        (self.hits, self.misses)
    }

    pub fn clear(&mut self) {
        self.meshes.clear();
    }
}

/// The bits of all numbers that change the mesh. The paint of a stroke does not change it.
fn write_key(key: &mut Vec<u32>, shape: &Shape, kind: MeshKind<'_>, scale: f32) {
    key.clear();
    key.push(scale.to_bits());
    match kind {
        MeshKind::Fill => key.push(0),
        MeshKind::Stroke(stroke) => {
            key.extend([
                1,
                stroke.width.to_bits(),
                stroke.cap as u32,
                stroke.join as u32,
            ]);
            if let Some(dash) = stroke.dash {
                key.extend([
                    1,
                    dash.on.to_bits(),
                    dash.off.to_bits(),
                    dash.offset.to_bits(),
                ]);
            } else {
                key.push(0);
            }
        }
    }
    let mut bits = |values: &[f32]| key.extend(values.iter().map(|value| value.to_bits()));
    match shape {
        Shape::Rect(rect) => bits(&[0.0, rect.x, rect.y, rect.width, rect.height]),
        Shape::RoundRect { rect, radii } => bits(&[
            1.0,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            radii.top_left,
            radii.top_right,
            radii.bottom_right,
            radii.bottom_left,
        ]),
        Shape::Ellipse(rect) => bits(&[2.0, rect.x, rect.y, rect.width, rect.height]),
        Shape::RingArc {
            center,
            inner_radius,
            outer_radius,
            start_deg,
            sweep_deg,
        } => bits(&[
            3.0,
            center.x,
            center.y,
            *inner_radius,
            *outer_radius,
            *start_deg,
            *sweep_deg,
        ]),
        Shape::Polygon(points) => {
            bits(&[4.0]);
            for point in points {
                bits(&[point.x, point.y]);
            }
        }
        Shape::Path(commands) => {
            bits(&[5.0]);
            for command in commands {
                match *command {
                    PathCmd::MoveTo(to) => bits(&[0.0, to.x, to.y]),
                    PathCmd::LineTo(to) => bits(&[1.0, to.x, to.y]),
                    PathCmd::QuadTo { control, to } => {
                        bits(&[2.0, control.x, control.y, to.x, to.y]);
                    }
                    PathCmd::CubicTo {
                        control1,
                        control2,
                        to,
                    } => bits(&[
                        3.0, control1.x, control1.y, control2.x, control2.y, to.x, to.y,
                    ]),
                    PathCmd::Close => bits(&[4.0]),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use da_ui_model::{Dash, Paint, PathCmd, PointF, Radii, RectF, Rgba, Shape, Stroke};

    use super::{MeshCache, MeshKind, fill, stroke};

    fn inside(mesh: &super::Mesh, left: f32, top: f32, right: f32, bottom: f32) -> bool {
        mesh.vertices.iter().all(|[x, y]| {
            (left - 0.01..=right + 0.01).contains(x) && (top - 0.01..=bottom + 0.01).contains(y)
        })
    }

    #[test]
    fn a_rect_fills_with_two_triangles() {
        let mesh = fill(&Shape::Rect(RectF::new(1.0, 2.0, 10.0, 20.0)), 1.0).expect("a mesh");
        assert_eq!(mesh.indices.len(), 6);
        assert!(inside(&mesh, 1.0, 2.0, 11.0, 22.0));
    }

    #[test]
    fn curves_fill_inside_their_box() {
        let rect = RectF::new(10.0, 20.0, 100.0, 40.0);
        for shape in [
            Shape::RoundRect {
                rect,
                radii: Radii {
                    top_left: 8.0,
                    top_right: 0.0,
                    bottom_right: 30.0,
                    bottom_left: 30.0,
                },
            },
            Shape::Ellipse(rect),
        ] {
            let mesh = fill(&shape, 2.0).expect("a mesh");
            assert!(mesh.indices.len() > 6 && mesh.indices.len().is_multiple_of(3));
            assert!(inside(&mesh, 10.0, 20.0, 110.0, 60.0));
        }
    }

    #[test]
    fn a_ring_arc_and_a_full_ring_fill() {
        let ring = |sweep_deg| Shape::RingArc {
            center: PointF::new(50.0, 50.0),
            inner_radius: 20.0,
            outer_radius: 30.0,
            start_deg: 0.0,
            sweep_deg,
        };
        for sweep in [90.0, 360.0] {
            let mesh = fill(&ring(sweep), 1.0).expect("a mesh");
            assert!(mesh.indices.len() >= 3, "no triangle");
            assert!(inside(&mesh, 20.0, 20.0, 80.0, 80.0));
        }
        let full = fill(&ring(360.0), 1.0).expect("a mesh");
        assert!(
            full.vertices
                .iter()
                .all(|[x, y]| (x - 50.0).hypot(y - 50.0) >= 19.9),
            "the even-odd rule leaves the hole clear"
        );
    }

    #[test]
    fn polygons_and_paths_fill() {
        let polygon = Shape::Polygon(vec![
            PointF::new(0.0, 0.0),
            PointF::new(10.0, 0.0),
            PointF::new(5.0, 8.0),
        ]);
        assert_eq!(fill(&polygon, 1.0).expect("a mesh").indices.len(), 3);
        let path = Shape::Path(vec![
            PathCmd::MoveTo(PointF::new(0.0, 0.0)),
            PathCmd::QuadTo {
                control: PointF::new(10.0, 0.0),
                to: PointF::new(10.0, 10.0),
            },
            PathCmd::CubicTo {
                control1: PointF::new(5.0, 12.0),
                control2: PointF::new(2.0, 12.0),
                to: PointF::new(0.0, 10.0),
            },
            PathCmd::Close,
        ]);
        assert!(fill(&path, 1.0).expect("a mesh").indices.len() > 3);
        assert!(fill(&Shape::Polygon(Vec::new()), 1.0).is_none());
    }

    #[test]
    fn a_stroke_grows_by_half_its_width() {
        let shape = Shape::Rect(RectF::new(10.0, 10.0, 20.0, 20.0));
        let line = Stroke::new(4.0, Paint::Solid(Rgba::rgb(0, 0, 0)));
        let mesh = stroke(&shape, &line, 1.0).expect("a mesh");
        assert!(inside(&mesh, 8.0, 8.0, 32.0, 32.0));
        assert!(mesh.vertices.iter().any(|[x, _]| (x - 8.0).abs() < 0.01));
    }

    #[test]
    fn a_dash_splits_the_stroke() {
        let shape = Shape::Path(vec![
            PathCmd::MoveTo(PointF::new(0.0, 0.0)),
            PathCmd::LineTo(PointF::new(100.0, 0.0)),
        ]);
        let mut line = Stroke::new(2.0, Paint::Solid(Rgba::rgb(0, 0, 0)));
        let solid = stroke(&shape, &line, 1.0).expect("a mesh");
        line.dash = Some(Dash {
            on: 10.0,
            off: 10.0,
            offset: 0.0,
        });
        let dashed = stroke(&shape, &line, 1.0).expect("a mesh");
        assert_eq!(solid.indices.len(), 6);
        assert_eq!(dashed.indices.len(), 5 * 6, "five dashes of two triangles");
    }

    #[test]
    fn the_cache_keeps_meshes_and_drops_the_oldest() {
        let mut cache = MeshCache::new(2);
        let a = Shape::Rect(RectF::new(0.0, 0.0, 1.0, 1.0));
        let b = Shape::Rect(RectF::new(0.0, 0.0, 2.0, 2.0));
        let c = Shape::Rect(RectF::new(0.0, 0.0, 3.0, 3.0));
        assert!(cache.get(&a, MeshKind::Fill, 1.0).is_some());
        assert!(cache.get(&a, MeshKind::Fill, 1.0).is_some());
        assert_eq!(cache.stats(), (1, 1));
        cache.get(&a, MeshKind::Fill, 2.0);
        assert_eq!(cache.stats(), (1, 2), "another scale is another mesh");
        let line = Stroke::new(1.0, Paint::Solid(Rgba::rgb(0, 0, 0)));
        cache.get(&a, MeshKind::Stroke(&line), 1.0);
        assert_eq!(cache.len(), 2);
        cache.get(&b, MeshKind::Fill, 1.0);
        cache.get(&c, MeshKind::Fill, 1.0);
        assert_eq!(cache.len(), 2);
        let (hits, misses) = cache.stats();
        cache.get(&c, MeshKind::Fill, 1.0);
        assert_eq!(cache.stats(), (hits + 1, misses));
    }
}
