//! Paths to triangles with `lyon`, for the GPU back end.

use lyon_tessellation::math::{Box2D, point};
use lyon_tessellation::path::builder::BorderRadii;
use lyon_tessellation::path::{Path, Winding};
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, TessellationError, VertexBuffers,
};

/// Triangles: vertex positions in device pixels, and three vertex indices for each triangle.
pub type Triangles = VertexBuffers<[f32; 2], u16>;

/// A rectangle with round corners of `radius` device pixels.
#[must_use]
pub fn rounded_rect(x: f32, y: f32, width: f32, height: f32, radius: f32) -> Path {
    let mut builder = Path::builder();
    builder.add_rounded_rectangle(
        &Box2D::new(point(x, y), point(x + width, y + height)),
        &BorderRadii::new(radius),
        Winding::Positive,
    );
    builder.build()
}

/// The triangles that fill `path`; `tolerance` is the largest distance in device pixels
/// between a curve and its straight segments.
///
/// # Errors
///
/// If `lyon` cannot tessellate the path.
pub fn fill_triangles(path: &Path, tolerance: f32) -> Result<Triangles, TessellationError> {
    let mut triangles = Triangles::new();
    FillTessellator::new().tessellate_path(
        path,
        &FillOptions::tolerance(tolerance),
        &mut BuffersBuilder::new(&mut triangles, |vertex: FillVertex| {
            vertex.position().to_array()
        }),
    )?;
    Ok(triangles)
}

#[cfg(test)]
mod tests {
    use super::{fill_triangles, rounded_rect};

    #[test]
    fn a_rounded_rect_becomes_triangles_inside_its_box() {
        let triangles = fill_triangles(&rounded_rect(10.0, 20.0, 100.0, 40.0, 8.0), 0.25)
            .expect("lyon tessellates a rounded rect");
        assert!(triangles.indices.len() >= 6, "fewer than two triangles");
        assert_eq!(triangles.indices.len() % 3, 0);
        for [x, y] in &triangles.vertices {
            assert!((10.0..=110.0).contains(x) && (20.0..=60.0).contains(y));
        }
    }
}
