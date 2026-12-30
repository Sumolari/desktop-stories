//! Fills and strokes of shapes on the GPU (`shaders/path.wgsl`), with one pipeline for each
//! kind of paint ([`PaintPipeline`]).
//!
//! Each item has its paint in a slot of one uniform buffer (a dynamic offset in group 1) and a
//! picture in group 2: the line pattern tile or the noise texture of the CPU back end
//! ([`crate::texture::line_pattern`] at scale 1, [`crate::texture::noise_tile`]),
//! read with `textureLoad` at the scene pixel, as `FilterQuality::Nearest`. Both repeat from the
//! scene origin, as on the CPU.
//!
//! Anti-aliasing: none. [`GpuContext::pipeline`] makes pipelines with one sample, so the edges
//! are hard; `lyon` makes curves with a tolerance of [`paths::TOLERANCE_PX`]. Each pixel whose
//! center is inside the triangles is drawn.

use std::collections::HashMap;
use std::num::NonZeroU64;
use std::ops::Range;

use da_ui_model::{GradientStop, LinePattern, NoiseKind, Paint, Rgba, Shape, Stroke};

use super::context::{GpuContext, GpuDraw, STENCIL_FORMAT};
use super::paths::{Mesh, MeshCache, MeshKind};
use crate::texture;

/// The most gradient stops that the shader reads. A gradient with more keeps its first
/// `MAX_STOPS - 1` stops and its last stop.
pub const MAX_STOPS: usize = 8;

/// The bytes of one paint in the uniform (`PathPaint` in the shader).
pub const PAINT_BYTES: usize = 16 * (3 + 2 + MAX_STOPS);

/// The distance between two paint slots: the largest `min_uniform_buffer_offset_alignment`.
const SLOT_BYTES: usize = 256;

/// The meshes that the cache keeps.
const MESH_CAPACITY: usize = 1024;

/// The line tiles that stay on the GPU before all are made again.
const LINE_CAPACITY: usize = 32;

/// Floats in each vertex: the device position, then the scene position for the paint.
const VERTEX_FLOATS: usize = 4;

const KIND_SOLID: u32 = 0;
const KIND_LINEAR: u32 = 1;
const KIND_RADIAL: u32 = 2;
const KIND_LINES: u32 = 3;
const KIND_NOISE: u32 = 4;

/// The pipelines of the kinds of paint. Lines and noise both read a picture. Most gradients have
/// two colors: they have pipelines of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PaintPipeline {
    Solid = 0,
    Linear = 1,
    Radial = 2,
    Picture = 3,
    LinearOfTwo = 4,
    RadialOfTwo = 5,
}

impl PaintPipeline {
    const ALL: [Self; 6] = [
        Self::Solid,
        Self::Linear,
        Self::Radial,
        Self::Picture,
        Self::LinearOfTwo,
        Self::RadialOfTwo,
    ];

    /// The shader of this kind: `shaders/path.wgsl` after its `KIND` and `MAX_STOPS`.
    fn source(self) -> String {
        let (kind, stops) = match self {
            Self::LinearOfTwo => (Self::Linear, 2),
            Self::RadialOfTwo => (Self::Radial, 2),
            _ => (self, MAX_STOPS),
        };
        format!(
            "const KIND: u32 = {}u;\nconst MAX_STOPS: u32 = {stops}u;\n{}",
            kind as u32,
            include_str!("shaders/path.wgsl")
        )
    }

    const fn of_kind(kind: u32, stops: u32) -> Self {
        match (kind, stops) {
            (KIND_LINEAR, ..=2) => Self::LinearOfTwo,
            (KIND_RADIAL, ..=2) => Self::RadialOfTwo,
            (KIND_LINEAR, _) => Self::Linear,
            (KIND_RADIAL, _) => Self::Radial,
            (KIND_LINES | KIND_NOISE, _) => Self::Picture,
            _ => Self::Solid,
        }
    }
}

/// What a stencil draw of [`PathDraw::draw_clip`] does where the stencil value is equal to the
/// reference: add one (push a clip) or remove one (pop it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipOp {
    Push,
    Pop,
}

/// The picture of a paint.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PictureId {
    Blank,
    Lines(usize),
    Noise(NoiseKind),
}

struct Picture {
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

/// One pushed item: its first vertex, its paint slot and its picture.
#[derive(Clone, Copy, Debug)]
struct Item {
    start: u32,
    slot: u32,
    picture: PictureId,
    pipeline: PaintPipeline,
}

struct Pipelines {
    /// One for each [`PaintPipeline`], in its order.
    fills: [wgpu::RenderPipeline; 6],
    clip_push: wgpu::RenderPipeline,
    clip_pop: wgpu::RenderPipeline,
    paint_layout: wgpu::BindGroupLayout,
    blank: Picture,
}

struct Buffers {
    vertices: Option<wgpu::Buffer>,
    paints: wgpu::Buffer,
    paint_group: wgpu::BindGroup,
    paint_capacity: usize,
}

/// The fills, strokes and clip shapes of a frame.
pub struct PathDraw {
    meshes: MeshCache,
    vertices: Vec<f32>,
    items: Vec<Item>,
    paints: Vec<u8>,
    /// Device pixels for each scene pixel, and the device position of the scene origin.
    scale: f32,
    offset: [f32; 2],
    /// Device pixels for each CSS pixel, for the noise tiles.
    css_scale: f32,
    noise: HashMap<NoiseKind, Picture>,
    lines: Vec<(LinePattern, Picture)>,
    pipelines: Option<Pipelines>,
    buffers: Option<Buffers>,
}

impl Default for PathDraw {
    fn default() -> Self {
        Self::new()
    }
}

impl PathDraw {
    #[must_use]
    pub fn new() -> Self {
        Self {
            meshes: MeshCache::new(MESH_CAPACITY),
            vertices: Vec::new(),
            items: Vec::new(),
            paints: Vec::new(),
            scale: 1.0,
            offset: [0.0, 0.0],
            css_scale: 1.0,
            noise: HashMap::new(),
            lines: Vec::new(),
            pipelines: None,
            buffers: None,
        }
    }

    /// The device pixels for each CSS pixel. A change makes the noise tiles again, as
    /// [`crate::cpu`] does.
    pub fn set_css_scale(&mut self, css_scale: f32) {
        if css_scale.to_bits() != self.css_scale.to_bits() {
            self.css_scale = css_scale;
            self.noise.clear();
        }
    }

    /// The transform of the next pushes: device = scene × `scale` + `offset`. The paints stay
    /// in scene pixels, so they move with the shape (as the transform of the CPU back end).
    pub const fn set_transform(&mut self, scale: f32, offset: [f32; 2]) {
        self.scale = scale;
        self.offset = offset;
    }

    /// The counts of mesh cache hits and misses.
    #[must_use]
    pub const fn cache_stats(&self) -> (u64, u64) {
        self.meshes.stats()
    }

    /// Sends the mesh of the fill (no `stroke`) or stroke of `shape` to a thread
    /// ([`MeshCache::make_later`]).
    pub fn make_later(&mut self, shape: &Shape, stroke: Option<&Stroke>) -> bool {
        let kind = stroke.map_or(MeshKind::Fill, MeshKind::Stroke);
        self.meshes.make_later(shape, kind, self.scale)
    }

    /// Keeps the meshes that the thread made. True while it makes more.
    pub fn take_made(&mut self) -> bool {
        self.meshes.take_made()
    }

    /// Adds the fill of `shape` with `paint`. An empty range if it draws nothing.
    pub fn push_fill(&mut self, ctx: &GpuContext, shape: &Shape, paint: &Paint) -> Range<u32> {
        let mesh = self.meshes.get(shape, MeshKind::Fill, self.scale);
        self.push(ctx, mesh.as_deref(), Some(paint))
    }

    /// Adds the stroke of `shape` (width, dash, cap, join and paint of `stroke`).
    pub fn push_stroke(&mut self, ctx: &GpuContext, shape: &Shape, stroke: &Stroke) -> Range<u32> {
        let mesh = self.meshes.get(shape, MeshKind::Stroke(stroke), self.scale);
        self.push(ctx, mesh.as_deref(), Some(&stroke.paint))
    }

    /// Adds the area of `shape` for a stencil write; draw it with [`Self::draw_clip`].
    pub fn push_clip(&mut self, ctx: &GpuContext, shape: &Shape) -> Range<u32> {
        let mesh = self.meshes.get(shape, MeshKind::Fill, self.scale);
        self.push(ctx, mesh.as_deref(), None)
    }

    /// Writes the area of `range` (from [`Self::push_clip`]) into the stencil: where the
    /// stencil value is equal to the reference, it adds or removes one. It writes no color.
    pub fn draw_clip(&self, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>, op: ClipOp) {
        let Some(pipelines) = &self.pipelines else {
            return;
        };
        let pipeline = match op {
            ClipOp::Push => &pipelines.clip_push,
            ClipOp::Pop => &pipelines.clip_pop,
        };
        self.draw_with(pass, range, |_| pipeline);
    }

    fn push(&mut self, ctx: &GpuContext, mesh: Option<&Mesh>, paint: Option<&Paint>) -> Range<u32> {
        let start = self.vertex_count();
        let (Some(mesh), slot) = (mesh, paint.map(encode)) else {
            return start..start;
        };
        let (bytes, picture) = match slot {
            None => (encode_solid(Rgba::rgb(0, 0, 0)), PictureId::Blank),
            Some(None) => return start..start,
            Some(Some(encoded)) => encoded,
        };
        self.ensure_pipelines(ctx);
        let picture = match (paint, picture) {
            (Some(Paint::Lines(pattern)), _) => self.line_picture(ctx, pattern),
            (Some(Paint::Noise { kind, .. }), _) => self.noise_picture(ctx, *kind),
            (_, other) => other,
        };
        let slot = u32::try_from(self.items.len()).unwrap_or(u32::MAX);
        let word = |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|byte| bytes[at + byte]));
        let mut padded = [0_u8; SLOT_BYTES];
        padded[..PAINT_BYTES].copy_from_slice(&bytes);
        self.paints.extend_from_slice(&padded);
        self.items.push(Item {
            start,
            slot,
            picture,
            pipeline: PaintPipeline::of_kind(word(0), word(4)),
        });
        self.vertices.reserve(mesh.indices.len() * VERTEX_FLOATS);
        for index in &mesh.indices {
            let Some([x, y]) = usize::try_from(*index)
                .ok()
                .and_then(|index| mesh.vertices.get(index))
            else {
                continue;
            };
            self.vertices.extend([
                x * self.scale + self.offset[0],
                y * self.scale + self.offset[1],
                *x,
                *y,
            ]);
        }
        start..self.vertex_count()
    }

    fn vertex_count(&self) -> u32 {
        u32::try_from(self.vertices.len() / VERTEX_FLOATS).unwrap_or(u32::MAX)
    }

    /// Makes the pipelines now, not at the first push.
    pub fn prepare_pipelines(&mut self, ctx: &GpuContext) {
        self.ensure_pipelines(ctx);
    }

    fn ensure_pipelines(&mut self, ctx: &GpuContext) {
        if self.pipelines.is_some() {
            return;
        }
        let modules = PaintPipeline::ALL.map(|kind| ctx.shader("path", &kind.source()));
        let module = &modules[PaintPipeline::Solid as usize];
        let paint_layout = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("path paint"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: NonZeroU64::new(PAINT_BYTES as u64),
                    },
                    count: None,
                }],
            });
        let attributes = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: (VERTEX_FLOATS * 4) as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attributes,
        })];
        let groups = [&paint_layout, &ctx.texture_layout];
        let fills = modules
            .each_ref()
            .map(|module| ctx.pipeline("path", module, &buffers, &groups));
        let clip = |label, pass_op| {
            let face = wgpu::StencilFaceState {
                compare: wgpu::CompareFunction::Equal,
                fail_op: wgpu::StencilOperation::Keep,
                depth_fail_op: wgpu::StencilOperation::Keep,
                pass_op,
            };
            let stencil = wgpu::DepthStencilState {
                format: STENCIL_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState {
                    front: face,
                    back: face,
                    read_mask: 0xff,
                    write_mask: 0xff,
                },
                bias: wgpu::DepthBiasState::default(),
            };
            ctx.pipeline_with(label, module, &buffers, &groups, stencil, false)
        };
        let clip_push = clip("path clip push", wgpu::StencilOperation::IncrementClamp);
        let clip_pop = clip("path clip pop", wgpu::StencilOperation::DecrementClamp);
        let blank = picture(ctx, "path blank", 1, 1, &[0, 0, 0, 0]);
        self.pipelines = Some(Pipelines {
            fills,
            clip_push,
            clip_pop,
            paint_layout,
            blank,
        });
    }

    fn line_picture(&mut self, ctx: &GpuContext, pattern: &LinePattern) -> PictureId {
        if let Some(index) = self.lines.iter().position(|(known, _)| known == pattern) {
            return PictureId::Lines(index);
        }
        if self.lines.len() >= LINE_CAPACITY {
            // The items of this frame may use the old tiles, so they stay until the next frame.
            if self.items.is_empty() {
                self.lines.clear();
            }
        }
        // The pattern is in device pixels already, so the scale is 1 (as the CPU back end).
        let tile = texture::line_pattern(pattern, 1.0);
        let made = picture(ctx, "path lines", tile.width(), tile.height(), tile.data());
        self.lines.push((*pattern, made));
        PictureId::Lines(self.lines.len() - 1)
    }

    /// Makes the noise tiles of the CSS scale now.
    pub fn prepare_noise(&mut self, ctx: &GpuContext) {
        self.noise_picture(ctx, NoiseKind::Leather);
    }

    fn noise_picture(&mut self, ctx: &GpuContext, kind: NoiseKind) -> PictureId {
        let scale = self.css_scale;
        self.noise.entry(kind).or_insert_with(|| {
            let pixmap = texture::cached_noise_tile(kind, scale);
            picture(
                ctx,
                "path noise",
                pixmap.width(),
                pixmap.height(),
                pixmap.data(),
            )
        });
        PictureId::Noise(kind)
    }

    fn picture_group(&self, id: PictureId) -> Option<&wgpu::BindGroup> {
        let picture = match id {
            PictureId::Blank => &self.pipelines.as_ref()?.blank,
            PictureId::Lines(index) => &self.lines.get(index)?.1,
            PictureId::Noise(kind) => self.noise.get(&kind)?,
        };
        Some(&picture.bind_group)
    }

    /// Draws the item that starts at `range.start` with the pipeline that `pipeline` gives
    /// for it.
    fn draw_with<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'_>,
        range: Range<u32>,
        pipeline: impl FnOnce(&Item) -> &'a wgpu::RenderPipeline,
    ) {
        if range.is_empty() {
            return;
        }
        let Some(buffers) = &self.buffers else {
            return;
        };
        let Some(vertices) = &buffers.vertices else {
            return;
        };
        let Ok(found) = self
            .items
            .binary_search_by_key(&range.start, |item| item.start)
        else {
            return;
        };
        let item = self.items[found];
        let Some(picture) = self.picture_group(item.picture) else {
            return;
        };
        let Ok(offset) = u32::try_from(item.slot as usize * SLOT_BYTES) else {
            return;
        };
        pass.set_pipeline(pipeline(&item));
        pass.set_bind_group(1, &buffers.paint_group, &[offset]);
        pass.set_bind_group(2, picture, &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.draw(range, 0..1);
    }
}

impl GpuDraw for PathDraw {
    fn begin_frame(&mut self) {
        self.vertices.clear();
        self.items.clear();
        self.paints.clear();
    }

    fn upload(&mut self, ctx: &GpuContext) {
        let Some(pipelines) = &self.pipelines else {
            return;
        };
        let needed = self.paints.len().max(SLOT_BYTES);
        let paints_fit = self
            .buffers
            .as_ref()
            .is_some_and(|buffers| buffers.paint_capacity >= needed);
        if !paints_fit {
            let capacity = needed.next_power_of_two();
            let paints = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("path paints"),
                size: capacity as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let paint_group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("path paints"),
                layout: &pipelines.paint_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &paints,
                        offset: 0,
                        size: NonZeroU64::new(PAINT_BYTES as u64),
                    }),
                }],
            });
            let vertices = self.buffers.take().and_then(|old| old.vertices);
            self.buffers = Some(Buffers {
                vertices,
                paints,
                paint_group,
                paint_capacity: capacity,
            });
        }
        if let Some(buffers) = &mut self.buffers {
            if !self.paints.is_empty() {
                ctx.write_buffer(&buffers.paints, &self.paints);
            }
            ctx.write_vertex_floats(&mut buffers.vertices, "path vertices", &self.vertices);
        }
    }

    fn draw(&self, _ctx: &GpuContext, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        if let Some(pipelines) = &self.pipelines {
            self.draw_with(pass, range, |item| &pipelines.fills[item.pipeline as usize]);
        }
    }
}

/// A texture of premultiplied RGBA8 pixels, with its bind group.
fn picture(ctx: &GpuContext, label: &str, width: u32, height: u32, rgba: &[u8]) -> Picture {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let made = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    ctx.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &made,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        size,
    );
    let view = made.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = ctx.texture_bind_group(&view, &ctx.nearest);
    Picture {
        _texture: made,
        bind_group,
    }
}

/// The uniform bytes of `paint` and the kind of picture that it reads. `None` if the paint
/// draws nothing (no stops, a line period of zero), as [`crate::cpu`] does.
fn encode(paint: &Paint) -> Option<([u8; PAINT_BYTES], PictureId)> {
    match paint {
        Paint::Solid(rgba) => Some((encode_solid(*rgba), PictureId::Blank)),
        Paint::Linear { start, end, stops } => {
            let last = stops.last()?;
            // `tiny-skia` gives no gradient for two equal points; the CPU back end then
            // fills with the last color.
            if start == end {
                return Some((encode_solid(last.color), PictureId::Blank));
            }
            let geometry = [start.x, start.y, end.x, end.y];
            Some((
                encode_raw(KIND_LINEAR, geometry, 0.0, stops),
                PictureId::Blank,
            ))
        }
        Paint::Radial {
            center,
            radius,
            stops,
        } => {
            let last = stops.last()?;
            if *radius <= 0.0 {
                return Some((encode_solid(last.color), PictureId::Blank));
            }
            let geometry = [center.x, center.y, *radius, 0.0];
            Some((
                encode_raw(KIND_RADIAL, geometry, 0.0, stops),
                PictureId::Blank,
            ))
        }
        Paint::Lines(pattern) => (pattern.period_px > 0.0).then(|| {
            (
                encode_raw(KIND_LINES, [0.0; 4], 1.0, &[]),
                PictureId::Lines(0),
            )
        }),
        Paint::Noise { kind, opacity } => Some((
            encode_raw(KIND_NOISE, [0.0; 4], f32::from(*opacity) / 255.0, &[]),
            PictureId::Noise(*kind),
        )),
    }
}

fn encode_solid(rgba: Rgba) -> [u8; PAINT_BYTES] {
    encode_raw(
        KIND_SOLID,
        [0.0; 4],
        1.0,
        &[GradientStop {
            offset: 0.0,
            color: rgba,
        }],
    )
}

fn encode_raw(
    kind: u32,
    geometry: [f32; 4],
    opacity: f32,
    stops: &[GradientStop],
) -> [u8; PAINT_BYTES] {
    let kept: Vec<GradientStop> = if stops.len() > MAX_STOPS {
        let mut kept = stops[..MAX_STOPS - 1].to_vec();
        kept.extend(stops.last().copied());
        kept
    } else {
        stops.to_vec()
    };
    let mut bytes = [0_u8; PAINT_BYTES];
    let count = u32::try_from(kept.len()).unwrap_or(0);
    let mut put = |at: usize, value: [u8; 4]| bytes[at..at + 4].copy_from_slice(&value);
    put(0, kind.to_le_bytes());
    put(4, count.to_le_bytes());
    for (index, value) in geometry.iter().enumerate() {
        put(16 + index * 4, value.to_le_bytes());
    }
    put(32, opacity.to_le_bytes());
    for (index, stop) in kept.iter().enumerate() {
        put(48 + index * 4, stop.offset.to_le_bytes());
        let Rgba { r, g, b, a } = stop.color;
        for (channel, value) in [r, g, b, a].into_iter().enumerate() {
            put(
                80 + index * 16 + channel * 4,
                (f32::from(value) / 255.0).to_le_bytes(),
            );
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use da_ui_model::{GradientStop, LinePattern, NoiseKind, Paint, PointF, Rgba};

    use super::{
        KIND_LINEAR, KIND_SOLID, MAX_STOPS, PAINT_BYTES, PaintPipeline, PictureId, encode,
    };

    #[test]
    fn the_shader_of_each_paint_is_valid_wgsl() {
        use wgpu::naga;
        for kind in PaintPipeline::ALL {
            let source = format!("{}\n{}", crate::gpu::context::VIEWPORT_WGSL, kind.source());
            let module = naga::front::wgsl::parse_str(&source).expect("the WGSL parses");
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap_or_else(|error| panic!("the WGSL of {kind:?} is not valid: {error}"));
        }
    }

    fn word(bytes: &[u8; PAINT_BYTES], at: usize) -> [u8; 4] {
        [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
    }

    fn float(bytes: &[u8; PAINT_BYTES], at: usize) -> f32 {
        f32::from_le_bytes(word(bytes, at))
    }

    fn stops(count: u8) -> Vec<GradientStop> {
        (0..count)
            .map(|index| GradientStop {
                offset: f32::from(index) / f32::from(count.max(2) - 1),
                color: Rgba::rgb(index, 0, 0),
            })
            .collect()
    }

    #[test]
    fn the_uniform_has_the_size_of_the_shader_struct() {
        // header, geometry, extra: 3 × 16; offsets: 2 × 16; colors: 8 × 16.
        assert_eq!(PAINT_BYTES, 208);
    }

    #[test]
    fn a_solid_paint_is_its_color_in_the_first_stop() {
        let (bytes, picture) = encode(&Paint::Solid(Rgba {
            r: 255,
            g: 0,
            b: 51,
            a: 102,
        }))
        .expect("a paint");
        assert_eq!(picture, PictureId::Blank);
        assert_eq!(u32::from_le_bytes(word(&bytes, 0)), KIND_SOLID);
        assert!((float(&bytes, 80) - 1.0).abs() < 1e-6);
        assert!((float(&bytes, 88) - 0.2).abs() < 1e-6);
        assert!((float(&bytes, 92) - 0.4).abs() < 1e-6);
    }

    #[test]
    fn a_gradient_keeps_its_first_stops_and_its_last() {
        let paint = Paint::Linear {
            start: PointF::new(0.0, 0.0),
            end: PointF::new(10.0, 0.0),
            stops: stops(12),
        };
        let (bytes, _) = encode(&paint).expect("a paint");
        assert_eq!(u32::from_le_bytes(word(&bytes, 0)), KIND_LINEAR);
        assert_eq!(u32::from_le_bytes(word(&bytes, 4)) as usize, MAX_STOPS);
        assert!(
            (float(&bytes, 48 + 7 * 4) - 1.0).abs() < 1e-6,
            "the last offset"
        );
    }

    #[test]
    fn paints_that_draw_nothing_or_one_color() {
        let empty = Paint::Radial {
            center: PointF::new(0.0, 0.0),
            radius: 4.0,
            stops: Vec::new(),
        };
        assert!(encode(&empty).is_none());
        let point = Paint::Radial {
            center: PointF::new(0.0, 0.0),
            radius: 0.0,
            stops: stops(2),
        };
        let (bytes, _) = encode(&point).expect("a paint");
        assert_eq!(u32::from_le_bytes(word(&bytes, 0)), KIND_SOLID);
        let flat = LinePattern {
            angle_deg: 45.0,
            period_px: 0.0,
            line_px: 1.0,
            color: Rgba::rgb(0, 0, 0),
            background: None,
        };
        assert!(encode(&Paint::Lines(flat)).is_none());
        let (bytes, picture) = encode(&Paint::Noise {
            kind: NoiseKind::Leather,
            opacity: 51,
        })
        .expect("a paint");
        assert_eq!(picture, PictureId::Noise(NoiseKind::Leather));
        assert!((float(&bytes, 32) - 0.2).abs() < 1e-6);
    }
}
