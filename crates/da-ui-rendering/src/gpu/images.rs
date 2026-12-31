//! Images and fill rects: textured quads.
//!
//! The textures hold premultiplied alpha (`set_texture` converts them). Images with no
//! rotation sample with nearest (a [`Texture::smooth`] one: linear); their corners are whole device pixels, because `dest` is an
//! [`IntRect`]. A rotated image takes two steps, as the CPU back end: first a nearest scale of
//! `source` into a texture of the size of `dest`, then a rotated quad with linear sampling.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use da_ui_model::{Image, IntRect, Rgba, TextureId};

use super::context::{GpuContext, GpuDraw, TARGET_FORMAT};
use crate::{Texture, TextureSlot};

const SHADER: &str = include_str!("shaders/image.wgsl");
/// A small shift of the sample points, in texels. At a scale that is not a whole number some
/// pixel centers fall on a texel edge; the shift picks the texel that `tiny-skia` picks.
const NUDGE: f32 = 1.0e-3;
/// Floats in one vertex: position (2), uv (2), premultiplied color (4), edge size (2).
const FLOATS: usize = 10;

const ATTRIBUTES: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x2];

fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: (FLOATS * 4) as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRIBUTES,
    }
}

struct GpuTexture {
    width: u32,
    height: u32,
    /// Kept to take the next picture of the same size (the game view: one for each tick).
    texture: wgpu::Texture,
    /// With the sampler of the texture: nearest, or linear when it is `smooth`.
    sampled: wgpu::BindGroup,
    smooth: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ScaledKey {
    slot: TextureSlot,
    source: IntRect,
    width: u32,
    height: u32,
}

struct Scaled {
    view: wgpu::TextureView,
    linear: wgpu::BindGroup,
}

/// A vertex list on the CPU and its buffer on the GPU.
#[derive(Default)]
struct Vertices {
    floats: Vec<f32>,
    buffer: Option<wgpu::Buffer>,
}

impl Vertices {
    fn count(&self) -> u32 {
        u32::try_from(self.floats.len() / FLOATS).unwrap_or(u32::MAX)
    }

    /// Adds two triangles for the quad `corners` (top left, top right, bottom right, bottom
    /// left) with the uv rect `uv` (left, top, right, bottom).
    fn quad(
        &mut self,
        corners: [[f32; 2]; 4],
        uv: [f32; 4],
        color: [f32; 4],
        edge: [f32; 2],
    ) -> Range<u32> {
        let start = self.count();
        let uvs = [
            [uv[0], uv[1]],
            [uv[2], uv[1]],
            [uv[2], uv[3]],
            [uv[0], uv[3]],
        ];
        for index in [0, 1, 2, 0, 2, 3] {
            self.floats.extend_from_slice(&corners[index]);
            self.floats.extend_from_slice(&uvs[index]);
            self.floats.extend_from_slice(&color);
            self.floats.extend_from_slice(&edge);
        }
        start..self.count()
    }

    fn upload(&mut self, ctx: &GpuContext, label: &str) {
        ctx.write_vertex_floats(&mut self.buffer, label, &self.floats);
    }
}

/// The images and fill rects of a frame.
pub struct ImageDraw {
    pipeline: wgpu::RenderPipeline,
    scale_pipeline: wgpu::RenderPipeline,
    textures: HashMap<TextureSlot, GpuTexture>,
    white: wgpu::BindGroup,
    vertices: Vertices,
    /// The bind group of each pushed range, by its first vertex.
    groups: HashMap<u32, wgpu::BindGroup>,
    scaled: HashMap<ScaledKey, Scaled>,
    used: HashSet<ScaledKey>,
    /// The first steps of new rotated images: the key and the range in `scale_vertices`.
    jobs: Vec<(ScaledKey, Range<u32>)>,
    scale_vertices: Vertices,
}

impl ImageDraw {
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let module = ctx.shader("image", SHADER);
        let buffers = [Some(vertex_layout())];
        let pipeline = ctx.pipeline("image", &module, &buffers, &[&ctx.texture_layout]);
        let scale_pipeline = ctx.pipeline_with(
            "image scale",
            &module,
            &buffers,
            &[&ctx.texture_layout],
            None,
            true,
        );
        let (_, white) = upload(ctx, 1, 1, &[255; 4]);
        let white = ctx.texture_bind_group(&white, &ctx.nearest);
        Self {
            pipeline,
            scale_pipeline,
            textures: HashMap::new(),
            white,
            vertices: Vertices::default(),
            groups: HashMap::new(),
            scaled: HashMap::new(),
            used: HashSet::new(),
            jobs: Vec::new(),
            scale_vertices: Vertices::default(),
        }
    }

    /// Puts `texture` in the slot of `id` (premultiplied first, when it has straight alpha).
    pub fn set_texture(&mut self, ctx: &GpuContext, id: TextureId, texture: &Texture) {
        let slot = TextureSlot::from(id);
        let rgba = premultiplied_pixels(texture);
        self.scaled.retain(|key, _| key.slot != slot);
        if let Some(old) = self.textures.get(&slot)
            && (old.width, old.height, old.smooth)
                == (texture.width, texture.height, texture.smooth)
        {
            write(ctx, &old.texture, &rgba);
            return;
        }
        let (gpu_texture, view) = upload(ctx, texture.width, texture.height, &rgba);
        let sampler = if texture.smooth {
            &ctx.linear
        } else {
            &ctx.nearest
        };
        self.textures.insert(
            slot,
            GpuTexture {
                width: texture.width,
                height: texture.height,
                texture: gpu_texture,
                sampled: ctx.texture_bind_group(&view, sampler),
                smooth: texture.smooth,
            },
        );
    }

    /// Puts a texture that the GPU made (`width` × `height`, premultiplied) in the slot of
    /// `id`.
    pub fn set_gpu_texture(
        &mut self,
        ctx: &GpuContext,
        id: TextureId,
        texture: wgpu::Texture,
        (width, height): (u32, u32),
    ) {
        let slot = TextureSlot::from(id);
        if self
            .textures
            .get(&slot)
            .is_some_and(|old| old.texture == texture)
        {
            // The same texture with new pixels (the fog blocks of each picture).
            return;
        }
        self.scaled.retain(|key, _| key.slot != slot);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.textures.insert(
            slot,
            GpuTexture {
                width,
                height,
                texture,
                sampled: ctx.texture_bind_group(&view, &ctx.nearest),
                smooth: false,
            },
        );
    }

    /// Puts `texture` into the texture of the slot of `id` at `origin`, as
    /// [`crate::Renderer::set_texture_part`].
    pub fn set_texture_part(
        &mut self,
        ctx: &GpuContext,
        id: TextureId,
        origin: (u32, u32),
        texture: &Texture,
    ) {
        let slot = TextureSlot::from(id);
        let Some(old) = self.textures.get(&slot) else {
            return;
        };
        if !texture.fits_at(origin, (old.width, old.height)) {
            return;
        }
        ctx.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &old.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: origin.0,
                    y: origin.1,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &premultiplied_pixels(texture),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(texture.width * 4),
                rows_per_image: Some(texture.height),
            },
            wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
        );
        self.scaled.retain(|key, _| key.slot != slot);
    }

    pub fn remove_texture(&mut self, slot: TextureSlot) {
        self.textures.remove(&slot);
        self.scaled.retain(|key, _| key.slot != slot);
    }

    /// A rect of one color.
    pub fn push_rect(&mut self, rect: IntRect, color: Rgba) -> Range<u32> {
        let range = self.vertices.quad(
            corners(rect),
            [0.0, 0.0, 1.0, 1.0],
            premultiplied(color),
            [0.0; 2],
        );
        self.groups.insert(range.start, self.white.clone());
        range
    }

    /// An image. `None`: it draws nothing (no texture, `source` out of the texture, or no
    /// area).
    pub fn push_image(&mut self, ctx: &GpuContext, image: &Image) -> Option<Range<u32>> {
        let slot = TextureSlot::from(image.texture);
        let texture = self.textures.get(&slot)?;
        let inside = IntRect::new(0, 0, texture.width, texture.height);
        if image.source.intersection(&inside) != Some(image.source) || image.dest.is_empty() {
            return None;
        }
        let opacity = f32::from(image.opacity) / 255.0;
        let color = [opacity; 4];
        if image.rotation_deg == 0.0 {
            let uv = uv_rect(image.source, texture.width, texture.height);
            let range = self.vertices.quad(corners(image.dest), uv, color, [0.0; 2]);
            self.groups.insert(range.start, texture.sampled.clone());
            return Some(range);
        }
        let key = ScaledKey {
            slot,
            source: image.source,
            width: image.dest.width,
            height: image.dest.height,
        };
        if !self.scaled.contains_key(&key) {
            let view = target_texture(ctx, key.width, key.height);
            let linear = ctx.texture_bind_group(&view, &ctx.linear);
            let uv = uv_rect(image.source, texture.width, texture.height);
            let whole = IntRect::new(0, 0, key.width, key.height);
            let range = self
                .scale_vertices
                .quad(corners(whole), uv, [1.0; 4], [0.0; 2]);
            self.jobs.push((key, range));
            self.scaled.insert(key, Scaled { view, linear });
        }
        self.used.insert(key);
        let scaled = self.scaled.get(&key)?;
        let rect = corners(border(image.dest));
        let center = [
            f32::midpoint(rect[0][0], rect[2][0]),
            f32::midpoint(rect[0][1], rect[2][1]),
        ];
        let (sin, cos) = image.rotation_deg.to_radians().sin_cos();
        let rotated = rect.map(|[x, y]| {
            let (dx, dy) = (x - center[0], y - center[1]);
            [
                center[0] + dx * cos - dy * sin,
                center[1] + dx * sin + dy * cos,
            ]
        });
        let size = size_f32(image.dest);
        let uv = [
            -1.0 / size[0],
            -1.0 / size[1],
            1.0 + 1.0 / size[0],
            1.0 + 1.0 / size[1],
        ];
        let range = self.vertices.quad(rotated, uv, color, size);
        self.groups.insert(range.start, scaled.linear.clone());
        Some(range)
    }

    /// Draws the first steps of the new rotated images. Call after [`GpuDraw::upload`] and
    /// before the passes that draw the images.
    pub fn encode_scales(&self, ctx: &GpuContext, encoder: &mut wgpu::CommandEncoder) {
        let Some(buffer) = &self.scale_vertices.buffer else {
            return;
        };
        for (key, range) in &self.jobs {
            let (Some(scaled), Some(texture)) =
                (self.scaled.get(key), self.textures.get(&key.slot))
            else {
                continue;
            };
            let viewport = ctx.viewport(key.width, key.height);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("image scale"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &scaled.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.scale_pipeline);
            pass.set_bind_group(0, &viewport.bind_group, &[]);
            pass.set_bind_group(1, &texture.sampled, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(range.clone(), 0..1);
        }
    }
}

impl GpuDraw for ImageDraw {
    fn begin_frame(&mut self) {
        self.vertices.floats.clear();
        self.scale_vertices.floats.clear();
        self.groups.clear();
        self.jobs.clear();
        let used = std::mem::take(&mut self.used);
        if !used.is_empty() {
            self.scaled.retain(|key, _| used.contains(key));
        }
    }

    fn upload(&mut self, ctx: &GpuContext) {
        self.vertices.upload(ctx, "image vertices");
        self.scale_vertices.upload(ctx, "image scale vertices");
    }

    fn draw(&self, _ctx: &GpuContext, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        self.draw_with(pass, range, &self.pipeline);
    }
}

impl ImageDraw {
    /// As [`GpuDraw::draw`], in a pass with one sample and no stencil.
    pub fn draw_plain(&self, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        self.draw_with(pass, range, &self.scale_pipeline);
    }

    fn draw_with(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        range: Range<u32>,
        pipeline: &wgpu::RenderPipeline,
    ) {
        let (Some(buffer), Some(group)) = (&self.vertices.buffer, self.groups.get(&range.start))
        else {
            return;
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(range, 0..1);
    }
}

/// A texture of `TARGET_FORMAT` to draw into and to sample.
#[must_use]
pub fn target_texture(ctx: &GpuContext, width: u32, height: u32) -> wgpu::TextureView {
    new_target(&ctx.device, width, height)
}

/// A texture of `TARGET_FORMAT` to draw into, to sample and to copy into (a spare can take
/// the place of the frame, which gets the copies of the parts that draw alone), from
/// `device` (on any thread).
#[must_use]
pub fn new_target(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// A texture with the RGBA8 pixels `rgba`.
/// A new texture with `rgba` (premultiplied), and its view.
/// The pixels of `texture`, premultiplied.
fn premultiplied_pixels(texture: &Texture) -> std::borrow::Cow<'_, [u8]> {
    if texture.premultiplied {
        return std::borrow::Cow::Borrowed(&texture.rgba);
    }
    let mut pixels = texture.rgba.clone();
    // An opaque pixel is the same premultiplied.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        if alpha != 255 {
            for value in &mut pixel[..3] {
                *value = u8::try_from((u16::from(*value) * alpha + 127) / 255).unwrap_or(u8::MAX);
            }
        }
    }
    std::borrow::Cow::Owned(pixels)
}

fn upload(
    ctx: &GpuContext,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> (wgpu::Texture, wgpu::TextureView) {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("picture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TARGET_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    write(ctx, &texture, rgba);
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

/// Puts `rgba` (premultiplied, the size of `texture`) in `texture`.
fn write(ctx: &GpuContext, texture: &wgpu::Texture, rgba: &[u8]) {
    let size = texture.size();
    ctx.write_texture(
        texture.as_image_copy(),
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size.width * 4),
            rows_per_image: Some(size.height),
        },
        size,
    );
}

#[expect(clippy::cast_precision_loss, reason = "UI sizes are far below 2^24")]
fn corners(rect: IntRect) -> [[f32; 2]; 4] {
    let (left, top) = (rect.x as f32, rect.y as f32);
    let (right, bottom) = (left + rect.width as f32, top + rect.height as f32);
    [[left, top], [right, top], [right, bottom], [left, bottom]]
}

#[expect(clippy::cast_precision_loss, reason = "UI sizes are far below 2^24")]
fn uv_rect(source: IntRect, width: u32, height: u32) -> [f32; 4] {
    let (w, h) = (width as f32, height as f32);
    let (x, y) = (source.x as f32 + NUDGE, source.y as f32 + NUDGE);
    [
        x / w,
        y / h,
        (x + source.width as f32) / w,
        (y + source.height as f32) / h,
    ]
}

/// `color` as premultiplied floats.
#[must_use]
pub fn premultiplied(color: Rgba) -> [f32; 4] {
    let alpha = f32::from(color.a) / 255.0;
    [
        f32::from(color.r) / 255.0 * alpha,
        f32::from(color.g) / 255.0 * alpha,
        f32::from(color.b) / 255.0 * alpha,
        alpha,
    ]
}

/// `rect` with one more pixel on each side.
/// The quad of a rotated image is one pixel larger on each side, so the shader can fade the
/// edges as the anti-aliasing of the CPU back end does.
const fn border(rect: IntRect) -> IntRect {
    IntRect::new(rect.x - 1, rect.y - 1, rect.width + 2, rect.height + 2)
}

#[expect(clippy::cast_precision_loss, reason = "UI sizes are far below 2^24")]
const fn size_f32(rect: IntRect) -> [f32; 2] {
    [rect.width as f32, rect.height as f32]
}
