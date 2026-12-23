//! Layers: the renderer draws the items of a layer into a texture of the target size, then
//! this module blends the texture into the target below with the opacity and the filter, turned
//! by the transform of the layer (with bilinear filtering).

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use da_ui_model::{Filter, IntRect, Layer};

use super::context::{GpuContext, GpuDraw};

const SHADER: &str = include_str!("shaders/layer.wgsl");
/// Floats in one vertex: position (2), uv (2), opacity and sepia amount (2).
const FLOATS: usize = 6;

const ATTRIBUTES: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x2];

/// The layer composites of a frame.
pub struct LayerDraw {
    pipeline: wgpu::RenderPipeline,
    /// For passes with one sample and no stencil (`GpuRenderer::encode`).
    plain_pipeline: wgpu::RenderPipeline,
    /// The starts of the composites with no turn and no fade: their edges are on whole
    /// pixels, so their samples are all in or all out, and they draw the same pixels with
    /// one sample.
    plain: HashSet<u32>,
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
        let plain_pipeline = ctx.pipeline_with(
            "layer plain",
            &module,
            &buffers,
            &[&ctx.texture_layout],
            None,
            true,
        );
        Self {
            pipeline,
            plain_pipeline,
            plain: HashSet::new(),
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
        let rect = IntRect::new(0, 0, width, height);
        self.push_with(ctx, view, rect, layer, layer.transform.is_some())
    }

    /// Blends `view`, a texture that holds `rect` of the scene, with `layer`.
    pub fn push_at(
        &mut self,
        ctx: &GpuContext,
        view: &wgpu::TextureView,
        rect: IntRect,
        layer: &Layer,
    ) -> Range<u32> {
        self.push_with(ctx, view, rect, layer, layer.transform.is_some())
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
            transform: None,
            fade: None,
        };
        self.push_with(ctx, view, IntRect::new(0, 0, width, height), &layer, true)
    }

    #[expect(clippy::cast_precision_loss, reason = "UI sizes are far below 2^24")]
    fn push_with(
        &mut self,
        ctx: &GpuContext,
        view: &wgpu::TextureView,
        rect: IntRect,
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
        let (x0, y0) = (rect.x as f32, rect.y as f32);
        let (w, h) = (rect.width as f32, rect.height as f32);
        let turn = |[x, y]: [f32; 2]| match layer.transform {
            Some(transform) => {
                let point = transform.apply(da_ui_model::PointF::new(x, y));
                [point.x, point.y]
            }
            None => [x, y],
        };
        // One strip for each part of the fade (one strip with no fade): the opacity is
        // straight between the stops, so the interpolation of the vertices gives it exactly.
        // The ends of a strip take the line through its inside (a hard edge is a jump).
        let stops = layer
            .fade
            .map_or_else(|| vec![y0, y0 + h], |fade| fade.stops(y0, y0 + h));
        let alpha = |y: f32| layer.fade.map_or(1.0, |fade| fade.alpha(y));
        for pair in stops.windows(2) {
            let (top, bottom) = (pair[0], pair[1]);
            let corners = [[x0, top], [x0 + w, top], [x0 + w, bottom], [x0, bottom]];
            let (near, far) = (
                alpha(top + (bottom - top) * 0.25),
                alpha(top + (bottom - top) * 0.75),
            );
            let (start, end) = (near - (far - near) / 2.0, far + (far - near) / 2.0);
            let alphas = [start, start, end, end];
            for index in [0, 1, 2, 0, 2, 3] {
                let [x, y] = corners[index];
                self.floats.extend_from_slice(&turn([x, y]));
                self.floats.extend_from_slice(&[(x - x0) / w, (y - y0) / h]);
                self.floats
                    .extend_from_slice(&[opacity * alphas[index], sepia]);
            }
        }
        self.groups
            .insert(start, ctx.texture_bind_group(view, sampler));
        if layer.transform.is_none() && layer.fade.is_none() {
            self.plain.insert(start);
        }
        let count = u32::try_from(self.floats.len() / FLOATS).unwrap_or(u32::MAX);
        start..count
    }

    /// True when the composite of `range` has its edges on whole pixels (no turn, no fade).
    #[must_use]
    pub fn is_plain(&self, range: &Range<u32>) -> bool {
        self.plain.contains(&range.start)
    }

    /// Draws a composite of [`Self::is_plain`] into a pass with one sample and no stencil.
    pub fn draw_plain(&self, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        self.draw_with(pass, range, &self.plain_pipeline);
    }

    fn draw_with(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        range: Range<u32>,
        pipeline: &wgpu::RenderPipeline,
    ) {
        let (Some(buffer), Some(group)) = (&self.buffer, self.groups.get(&range.start)) else {
            return;
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, group, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(range, 0..1);
    }
}

impl GpuDraw for LayerDraw {
    fn begin_frame(&mut self) {
        self.floats.clear();
        self.groups.clear();
        self.plain.clear();
    }

    fn upload(&mut self, ctx: &GpuContext) {
        ctx.write_vertex_floats(&mut self.buffer, "layer vertices", &self.floats);
    }

    fn draw(&self, _ctx: &GpuContext, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) {
        self.draw_with(pass, range, &self.pipeline);
    }
}
