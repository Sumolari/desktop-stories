//! Layers: the renderer draws the items of a layer into a texture of the target size, then
//! this module blends the texture into the target below with the opacity and the filter, turned
//! by the rotation of the layer (with bilinear filtering).

use std::collections::HashMap;
use std::ops::Range;

use da_ui_model::{Filter, Layer};

use super::context::{GpuContext, GpuDraw, f32_bytes};

const SHADER: &str = include_str!("shaders/layer.wgsl");
/// Floats in one vertex: position (2), uv (2), opacity and sepia amount (2).
const FLOATS: usize = 6;

const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x2];

/// The layer composites of a frame.
pub struct LayerDraw {
    pipeline: wgpu::RenderPipeline,
    floats: Vec<f32>,
    buffer: Option<wgpu::Buffer>,
    groups: HashMap<u32, wgpu::BindGroup>,
}

impl LayerDraw {
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let module = ctx.shader("layer", SHADER);
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: (FLOATS * 4) as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRIBUTES,
        })];
        let pipeline = ctx.pipeline("layer", &module, &buffers, &[&ctx.texture_layout]);
        Self {
            pipeline,
            floats: Vec::new(),
            buffer: None,
            groups: HashMap::new(),
        }
    }

    /// Blends `view` (a texture of `width × height`, the size of the target) with `layer`.
    pub fn push(
        &mut self,
        ctx: &GpuContext,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
        layer: &Layer,
    ) -> Range<u32> {
        self.push_with(ctx, view, (width, height), layer, layer.rotation.is_some())
    }

    /// Draws `view`, of any size, over the target of `width × height` with bilinear
    /// filtering (the blurred texture of a backdrop).
    pub fn push_stretched(
        &mut self,
        ctx: &GpuContext,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Range<u32> {
        let layer = Layer {
            opacity: u8::MAX,
            filter: None,
            cache: None,
            rotation: None,
            fade: None,
        };
        self.push_with(ctx, view, (width, height), &layer, true)
    }

    #[expect(clippy::cast_precision_loss, reason = "UI sizes are far below 2^24")]
    fn push_with(
        &mut self,
        ctx: &GpuContext,
        view: &wgpu::TextureView,
        (width, height): (u32, u32),
        layer: &Layer,
        linear: bool,
    ) -> Range<u32> {
        let start = u32::try_from(self.floats.len() / FLOATS).unwrap_or(u32::MAX);
        let sampler = if linear { &ctx.linear } else { &ctx.nearest };
        let opacity = f32::from(layer.opacity) / 255.0;
        let sepia = match layer.filter {
            Some(Filter::Sepia { amount }) => amount.clamp(0.0, 1.0),
            None => 0.0,
        };
        let (w, h) = (width as f32, height as f32);
        let turn = |[x, y]: [f32; 2]| match layer.rotation {
            Some(rotation) => {
                let (sin, cos) = rotation.degrees.to_radians().sin_cos();
                let (dx, dy) = (x - rotation.center.x, y - rotation.center.y);
                [
                    rotation.center.x + dx * cos - dy * sin,
                    rotation.center.y + dx * sin + dy * cos,
                ]
            }
            None => [x, y],
        };
        // One strip for each part of the fade (one strip with no fade): the opacity is
        // straight between the stops, so the interpolation of the vertices gives it exactly.
        // The ends of a strip take the line through its inside (a hard edge is a jump).
        let stops = layer
            .fade
            .map_or_else(|| vec![0.0, h], |fade| fade.stops(0.0, h));
        let alpha = |y: f32| layer.fade.map_or(1.0, |fade| fade.alpha(y));
        for pair in stops.windows(2) {
            let (top, bottom) = (pair[0], pair[1]);
            let corners = [[0.0, top], [w, top], [w, bottom], [0.0, bottom]];
            let (near, far) = (
                alpha(top + (bottom - top) * 0.25),
                alpha(top + (bottom - top) * 0.75),
            );
            let (start, end) = (near - (far - near) / 2.0, far + (far - near) / 2.0);
            let alphas = [start, start, end, end];
            for index in [0, 1, 2, 0, 2, 3] {
                let [x, y] = corners[index];
                self.floats.extend_from_slice(&turn([x, y]));
                self.floats.extend_from_slice(&[x / w, y / h]);
                self.floats
                    .extend_from_slice(&[opacity * alphas[index], sepia]);
            }
        }
        self.groups
            .insert(start, ctx.texture_bind_group(view, sampler));
        let count = u32::try_from(self.floats.len() / FLOATS).unwrap_or(u32::MAX);
        start..count
    }
}

impl GpuDraw for LayerDraw {
    fn begin_frame(&mut self) {
        self.floats.clear();
        self.groups.clear();
    }

    fn upload(&mut self, ctx: &GpuContext) {
        ctx.write_vertices(&mut self.buffer, "layer vertices", &f32_bytes(&self.floats));
    }

    fn draw(&self, _ctx: &GpuContext, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        let (Some(buffer), Some(group)) = (&self.buffer, self.groups.get(&range.start)) else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(range, 0..1);
    }
}
