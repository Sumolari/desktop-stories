//! The blur of [`da_ui_model::Backdrop`] on the GPU. The renderer ends the pass of the
//! target at the backdrop; this module makes the result smaller in steps of half the size
//! (each pixel the mean of 2 × 2), then blurs it in two passes (across, then down); the
//! last pass also puts the tint over the result. The renderer then draws the result, the
//! blurred and tinted texture stretched in the backdrop rect, at the start of a new pass of
//! the target. On the Apple TV HD each full-screen draw of a 1080p pass took about 3 ms of
//! the GPU: the tint as a rect of its own was one more.
//!
//! A large blur works on a smaller texture ([`shrink`]): it keeps at least
//! [`MIN_SMALL_SIGMA`] texels of standard deviation there, so the stretched result stays
//! smooth. Each pass reads two texels with one bilinear sample (the weights of the two
//! give the place between them), so a pass takes about half the samples of the weights.

use std::collections::HashMap;
use std::sync::Mutex;

use wgpu::util::DeviceExt;

use super::context::{GpuContext, f32_bytes};

const SHADER: &str = include_str!("shaders/blur.wgsl");

/// The smallest standard deviation, in texels of the small texture, that [`shrink`] keeps.
const MIN_SMALL_SIGMA: f32 = 3.0;
/// The largest [`shrink`].
const MAX_SHRINK: u32 = 16;
/// The most taps on each side of a pass (the shader keeps two in each of 16 vectors).
const MAX_TAPS: usize = 32;

/// Each side of the blurred texture is 1 / `shrink(sigma)` of the target side, for a blur of
/// `sigma` target pixels: a power of two from 2.
#[must_use]
pub fn shrink(sigma: f32) -> u32 {
    let mut shrink = 2;
    #[expect(clippy::cast_precision_loss, reason = "a small power of two")]
    while shrink < MAX_SHRINK && sigma / (shrink * 2) as f32 >= MIN_SMALL_SIGMA {
        shrink *= 2;
    }
    shrink
}

/// The blur passes between two passes of a target.
pub struct BlurStep {
    /// The target as it was at the backdrop (the full size).
    pub source: wgpu::TextureView,
    /// The smaller copies of the source, each half the size of the one before; the last is
    /// of [`BlurStep::size`].
    pub smaller: Vec<wgpu::TextureView>,
    /// After the pass across, and the result; both of [`BlurStep::size`].
    pub across: wgpu::TextureView,
    pub result: wgpu::TextureView,
    pub size: (u32, u32),
    /// The standard deviation in pixels of the result.
    pub sigma: f32,
    /// The premultiplied color over the result.
    pub tint: [f32; 4],
}

/// The most parameter sets that [`BlurDraw`] keeps; more empties the store.
const KEPT_PARAMS: usize = 16;

/// The pipeline of the blur passes.
pub struct BlurDraw {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::BindGroupLayout,
    /// The uniform buffers and bind groups of the pass parameters, by the bits of the
    /// direction, the sigma and the tint: a new buffer for each pass, written through the
    /// queue, was most of the CPU time of the blur.
    kept: Mutex<HashMap<[u32; 7], (wgpu::Buffer, wgpu::BindGroup)>>,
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
        Self {
            pipeline,
            params,
            kept: Mutex::new(HashMap::new()),
        }
    }

    /// The bind group of a pass along `step` (one source texel in UV units) with a blur of
    /// `sigma` texels (0: one bilinear sample) and `tint` over the result: kept, or new.
    fn params_group(
        &self,
        ctx: &GpuContext,
        step: [f32; 2],
        sigma: f32,
        tint: [f32; 4],
    ) -> wgpu::BindGroup {
        let key = [step[0], step[1], sigma, tint[0], tint[1], tint[2], tint[3]].map(f32::to_bits);
        let Ok(mut kept) = self.kept.lock() else {
            return self.new_params(ctx, step, sigma, tint).1;
        };
        if !kept.contains_key(&key) && kept.len() >= KEPT_PARAMS {
            kept.clear();
        }
        kept.entry(key)
            .or_insert_with(|| self.new_params(ctx, step, sigma, tint))
            .1
            .clone()
    }

    fn new_params(
        &self,
        ctx: &GpuContext,
        step: [f32; 2],
        sigma: f32,
        tint: [f32; 4],
    ) -> (wgpu::Buffer, wgpu::BindGroup) {
        let (middle, taps) = linear_taps(sigma);
        #[expect(clippy::cast_precision_loss, reason = "at most MAX_TAPS")]
        let mut values = vec![step[0], step[1], taps.len() as f32, middle];
        values.extend(tint);
        for slot in 0..MAX_TAPS {
            let (offset, weight) = taps.get(slot).copied().unwrap_or_default();
            values.extend([offset, weight]);
        }
        let buffer = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("blur"),
                contents: &f32_bytes(&values),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blur"),
            layout: &self.params,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        (buffer, group)
    }

    /// Records the passes of `step`. `viewport` is the bind group 0 of all pipelines.
    pub fn encode(
        &self,
        ctx: &GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        viewport: &wgpu::BindGroup,
        step: &BlurStep,
    ) {
        #[expect(clippy::cast_precision_loss, reason = "sizes are below 2^24")]
        let (width, height) = (step.size.0 as f32, step.size.1 as f32);
        let mut passes = Vec::new();
        let mut from = &step.source;
        let none = [0.0; 4];
        for smaller in &step.smaller {
            passes.push((from, smaller, [0.0, 0.0], 0.0, none));
            from = smaller;
        }
        passes.push((from, &step.across, [1.0 / width, 0.0], step.sigma, none));
        passes.push((
            &step.across,
            &step.result,
            [0.0, 1.0 / height],
            step.sigma,
            step.tint,
        ));
        for (source, target, direction, sigma, tint) in passes {
            let params = self.params_group(ctx, direction, sigma, tint);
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

/// The weights of a Gaussian blur of `sigma` texels out to three standard deviations, for
/// bilinear samples: the weight of the middle texel, and for each pair of texels after it
/// the place between them (in texels) and the sum of their weights. All weights on both
/// sides sum to 1.
fn linear_taps(sigma: f32) -> (f32, Vec<(f32, f32)>) {
    if sigma <= 0.0 {
        return (1.0, Vec::new());
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small positive radius"
    )]
    let radius = ((sigma * 3.0).ceil() as usize).min(MAX_TAPS * 2);
    let weight = |texel: usize| {
        #[expect(clippy::cast_precision_loss, reason = "a small texel count")]
        let distance = texel as f32;
        if texel > radius {
            0.0
        } else {
            (-distance * distance / (2.0 * sigma * sigma)).exp()
        }
    };
    let total = weight(0) + 2.0 * (1..=radius).map(weight).sum::<f32>();
    let taps = (1..=radius)
        .step_by(2)
        .map(|first| {
            let (near, far) = (weight(first), weight(first + 1));
            #[expect(clippy::cast_precision_loss, reason = "a small texel count")]
            let place = first as f32 + far / (near + far);
            (place, (near + far) / total)
        })
        .collect();
    (1.0 / total, taps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_blurs_use_smaller_textures() {
        assert_eq!(shrink(4.0), 2);
        assert_eq!(shrink(10.0), 2);
        assert_eq!(shrink(15.0), 4);
        assert_eq!(shrink(30.0), 8);
        assert_eq!(shrink(1000.0), MAX_SHRINK);
    }

    #[test]
    fn the_taps_sum_to_one_and_lie_between_their_texels() {
        for sigma in [0.5, 1.0, 3.75, 7.5, 20.0] {
            let (middle, taps) = linear_taps(sigma);
            let sum = middle + 2.0 * taps.iter().map(|tap| tap.1).sum::<f32>();
            assert!((sum - 1.0).abs() < 1e-5, "{sigma}: {sum}");
            assert!(taps.len() <= MAX_TAPS);
            for (pair, &(place, _)) in taps.iter().enumerate() {
                #[expect(clippy::cast_precision_loss, reason = "a small count")]
                let first = (pair * 2 + 1) as f32;
                assert!((first..=first + 1.0).contains(&place), "{sigma}: {place}");
            }
        }
    }
}
