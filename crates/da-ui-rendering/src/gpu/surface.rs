//! Output of the GPU back end to a `wgpu::Surface` (a window or a web canvas).
//!
//! [`GpuRenderer`] draws into its own RGBA8 texture. [`SurfaceOutput::present`] copies that
//! texture to the surface with a full-screen blit (`shaders/present.wgsl`) and presents it. A
//! blit works with each surface format and needs only `RENDER_ATTACHMENT`, which all surfaces
//! have. The blit writes each pixel, so its pass clears the target and does not load it: with
//! a load (as `wgpu::util::TextureBlitter` does), wgpu first clears each new surface texture
//! in a pass of its own, and a tile GPU reads the target in again. The frame texture holds sRGB-encoded values (the CPU back end blends the
//! same way), so the blit writes to a view with no sRGB conversion.
//!
//! The host makes the `wgpu::Instance` and the surface (for example
//! `SurfaceTarget::Canvas` on the web), then calls [`connect`].

use crate::gpu::{GpuContext, GpuDraws, GpuRenderer};
use crate::select::{Choice, CpuReason, missing};

/// The surface and the blit to it.
pub struct SurfaceOutput {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// The format of the view that the blit writes: the surface format with no sRGB suffix.
    view_format: wgpu::TextureFormat,
    blit: Blit,
}

/// The blit pipeline and the bind group of the last frame texture.
struct Blit {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    source: Option<(wgpu::Texture, wgpu::BindGroup)>,
}

/// What [`SurfaceOutput::present`] did.
#[derive(Clone, Copy, Debug)]
pub struct Presented {
    /// Whether the surface shows the frame.
    pub shown: bool,
    /// The ms that the surface took to give a texture: the wait for a free drawable.
    pub wait: f64,
}

/// Asks `instance` for an adapter that can draw to `surface`, opens a device with the
/// limits of the adapter, and configures the surface at `width × height` device pixels.
///
/// # Errors
///
/// The reason for the CPU back end: no adapter, no device, a missing limit or format, or no
/// format for the surface.
pub async fn connect(
    instance: &wgpu::Instance,
    surface: wgpu::Surface<'static>,
    width: u32,
    height: u32,
) -> Result<(GpuRenderer, SurfaceOutput, Choice), CpuReason> {
    open(instance, Some(&surface))
        .await?
        .connect(surface, width, height)
}

/// A GPU device and the draws of its renderer before a surface: [`open`] can run on another
/// thread while the host makes its window (on the Apple TV HD the device took 300 ms, and the
/// draws 50 ms).
pub struct OpenGpu {
    adapter: wgpu::Adapter,
    draws: GpuDraws,
}

/// `given`, or an adapter of a GPU in its place when `given` draws on the CPU. With no power
/// preference, wgpu gives the first adapter of the first back end: on Linux, llvmpipe (Vulkan
/// on the CPU, 18 fps) came before the GPU of the GL back end (68 fps) on a 2010 laptop.
async fn gpu_before_cpu(
    instance: &wgpu::Instance,
    compatible_surface: Option<&wgpu::Surface<'_>>,
    given: wgpu::Adapter,
) -> wgpu::Adapter {
    let on_cpu = |adapter: &wgpu::Adapter| adapter.get_info().device_type == wgpu::DeviceType::Cpu;
    if !on_cpu(&given) {
        return given;
    }
    instance
        .enumerate_adapters(wgpu::Backends::all())
        .await
        .into_iter()
        .find(|adapter| {
            !on_cpu(adapter)
                && compatible_surface.is_none_or(|surface| adapter.is_surface_supported(surface))
        })
        .unwrap_or(given)
}

/// Opens a device of `instance`, for `compatible_surface` when the surface is there already.
///
/// # Errors
/// As [`connect`].
pub async fn open(
    instance: &wgpu::Instance,
    compatible_surface: Option<&wgpu::Surface<'_>>,
) -> Result<OpenGpu, CpuReason> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface,
            ..wgpu::RequestAdapterOptions::default()
        })
        .await
        .map_err(|_| CpuReason::NoAdapter)?;
    let adapter = gpu_before_cpu(instance, compatible_surface, adapter).await;
    if let Some(what) = missing(&adapter) {
        return Err(CpuReason::Missing(what));
    }
    // The default limits are higher than WebGL2 gives; the limits of the adapter always fit.
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                .using_resolution(adapter.limits()),
            ..wgpu::DeviceDescriptor::default()
        })
        .await
        .map_err(|error| CpuReason::NoDevice(error.to_string()))?;
    Ok(OpenGpu {
        adapter,
        draws: GpuDraws::new(GpuContext::new(device, queue)),
    })
}

impl OpenGpu {
    /// Whether the device can draw to `surface`.
    #[must_use]
    pub fn supports(&self, surface: &wgpu::Surface<'_>) -> bool {
        self.adapter.is_surface_supported(surface)
    }

    /// Configures `surface` for the device and makes the renderer.
    ///
    /// # Errors
    /// As [`connect`].
    pub fn connect(
        self,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<(GpuRenderer, SurfaceOutput, Choice), CpuReason> {
        let Self { adapter, draws } = self;
        let device = &draws.context().device;
        let mut config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or_else(|| CpuReason::Missing("no surface format".to_owned()))?;
        let caps = surface.get_capabilities(&adapter);
        if let Some(&plain) = caps
            .formats
            .iter()
            .find(|format| format.remove_srgb_suffix() == **format)
        {
            config.format = plain;
        }
        let view_format = config.format.remove_srgb_suffix();
        if view_format != config.format {
            config.view_formats = vec![view_format];
        }
        if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
        }
        config.present_mode = wgpu::PresentMode::Fifo;
        surface.configure(device, &config);
        let info = adapter.get_info();
        let blit = Blit::new(device, view_format);
        let renderer = GpuRenderer::from_draws(draws);
        let output = SurfaceOutput {
            surface,
            config,
            view_format,
            blit,
        };
        let choice = Choice::Gpu {
            adapter: info.name,
            backend: format!("{:?}", info.backend),
        };
        Ok((renderer, output, choice))
    }
}

impl SurfaceOutput {
    /// Copies the last frame of `renderer` to the surface at `width × height` device pixels
    /// (the frame size, or less to show it smaller) and presents it. Gives `false` when there
    /// is no frame or the surface gave no texture (the host draws again at the next change).
    /// `clock` gives the time in ms, for [`Presented::wait`].
    pub fn present(
        &mut self,
        renderer: &GpuRenderer,
        width: u32,
        height: u32,
        clock: fn() -> f64,
    ) -> Presented {
        let Some(frame) = renderer.frame_texture() else {
            return Presented {
                shown: false,
                wait: 0.0,
            };
        };
        self.show(renderer.context(), (width, height), clock, Some(frame))
    }

    /// The count of the textures of the surface: the Metal back end gives one more than the
    /// frames that can wait for the display.
    #[must_use]
    pub const fn texture_count(&self) -> u32 {
        self.config.desired_maximum_frame_latency + 1
    }

    /// Presents a black frame of `width × height` device pixels: each texture of the surface
    /// gets its first draw before the frames of a scene. On the Apple TV HD the first draws
    /// into them took up to 42 ms on the thread of the submits, in the first frames of the
    /// game. As [`Self::present`] otherwise.
    pub fn present_black(
        &mut self,
        renderer: &GpuRenderer,
        width: u32,
        height: u32,
        clock: fn() -> f64,
    ) -> Presented {
        self.show(renderer.context(), (width, height), clock, None)
    }

    /// Presents `frame` (black with none).
    fn show(
        &mut self,
        ctx: &GpuContext,
        (width, height): (u32, u32),
        clock: fn() -> f64,
        frame: Option<&wgpu::Texture>,
    ) -> Presented {
        let mut out = Presented {
            shown: false,
            wait: 0.0,
        };
        let (width, height) = (width.max(1), height.max(1));
        if (self.config.width, self.config.height) != (width, height) {
            ctx.wait_for_submits();
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&ctx.device, &self.config);
        }
        let asked = clock();
        ctx.wait_for_present();
        let current = self.surface.get_current_texture();
        out.wait = clock() - asked;
        let texture = match current {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                ctx.wait_for_submits();
                self.surface.configure(&ctx.device, &self.config);
                return out;
            }
            _ => return out,
        };
        let target = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.view_format),
            ..wgpu::TextureViewDescriptor::default()
        });
        let mut encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        match frame {
            Some(frame) => self.blit.copy(&ctx.device, &mut encoder, frame, &target),
            None => clear(&mut encoder, &target),
        }
        ctx.submit_later(None, encoder, Some(texture));
        out.shown = true;
        out
    }
}

/// A pass that makes `target` black.
fn clear(encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("present"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
}

impl Blit {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("present"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("present"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/present.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("present"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("present"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        // Linear: the host may show the scene smaller than its size ("Continue with smaller
        // tiles"). At the same size, each sample is a pixel center: the pixels do not change.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("present"),
            mag_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        Self {
            pipeline,
            layout,
            sampler,
            source: None,
        }
    }

    fn copy(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::Texture,
        target: &wgpu::TextureView,
    ) {
        if self.source.as_ref().is_none_or(|(kept, _)| kept != frame) {
            let view = frame.create_view(&wgpu::TextureViewDescriptor::default());
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("present"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.source = Some((frame.clone(), group));
        }
        let Some((_, group)) = &self.source else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("present"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}
