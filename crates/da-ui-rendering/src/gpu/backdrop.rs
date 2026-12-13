//! The blur of [`da_ui_model::Backdrop`] on the GPU. The renderer ends the pass of the
//! target at the backdrop; this module blurs the result into a texture of half the size, in
//! two passes (across, then down). The renderer then draws the result, the blurred texture
//! in the backdrop rect and the tint at the start of a new pass of the target.

use super::context::{GpuContext, f32_bytes};

const SHADER: &str = include_str!("shaders/blur.wgsl");

/// Each side of the blurred texture is 1 / `SHRINK` of the target side.
pub const SHRINK: u32 = 2;

/// The blur passes between two passes of a target.
pub struct BlurStep {
    /// The target as it was at the backdrop (the full size).
    pub source: wgpu::TextureView,
    /// After the pass across, and the result; both of [`BlurStep::size`].
    pub across: wgpu::TextureView,
    pub result: wgpu::TextureView,
    pub size: (u32, u32),
    /// The standard deviation in pixels of the result.
    pub sigma: f32,
}

/// The pipeline of the blur passes.
pub struct BlurDraw {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::BindGroupLayout,
}

impl BlurDraw {
    #[must_use]
    pub fn new(ctx: &GpuContext) -> Self {
        let params = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("blur"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
        let module = ctx.shader("blur", SHADER);
        let pipeline = ctx.pipeline_with(
            "blur",
            &module,
            &[],
            &[&ctx.texture_layout, &params],
            None,
            true,
        );
        Self { pipeline, params }
    }

    /// Records the two passes of `step`. `viewport` is the bind group 0 of all pipelines.
    pub fn encode(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        viewport: &wgpu::BindGroup,
        step: &BlurStep,
    ) {
        #[expect(clippy::cast_precision_loss, reason = "sizes are below 2^24")]
        let (width, height) = (step.size.0 as f32, step.size.1 as f32);
        let radius = (step.sigma * 3.0).ceil();
        let passes = [
            (&step.source, &step.across, [1.0 / width, 0.0]),
            (&step.across, &step.result, [0.0, 1.0 / height]),
        ];
        for (source, target, direction) in passes {
            let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("blur"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let values = [direction[0], direction[1], step.sigma, radius];
            ctx.queue.write_buffer(&buffer, 0, &f32_bytes(&values));
            let params = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("blur"),
                layout: &self.params,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
            let texture = ctx.texture_bind_group(source, &ctx.linear);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blur"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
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
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, viewport, &[]);
            pass.set_bind_group(1, &texture, &[]);
            pass.set_bind_group(2, &params, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
