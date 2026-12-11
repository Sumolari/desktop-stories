//! Output of the GPU back end to a `wgpu::Surface` (a window or a web canvas).
//!
//! [`GpuRenderer`] draws into its own RGBA8 texture. [`SurfaceOutput::present`] copies that
//! texture to the surface with a full-screen blit (`wgpu::util::TextureBlitter`) and presents
//! it. A blit works with each surface format and needs only `RENDER_ATTACHMENT`, which all
//! surfaces have. The frame texture holds sRGB-encoded values (the CPU back end blends the
//! same way), so the blit writes to a view with no sRGB conversion.
//!
//! The host makes the `wgpu::Instance` and the surface (for example
//! `SurfaceTarget::Canvas` on the web), then calls [`connect`].

use crate::gpu::{GpuContext, GpuRenderer};
use crate::select::{Choice, CpuReason, missing};

/// The surface and the blit to it.
pub struct SurfaceOutput {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// The format of the view that the blit writes: the surface format with no sRGB suffix.
    view_format: wgpu::TextureFormat,
    blitter: wgpu::util::TextureBlitter,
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
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..wgpu::RequestAdapterOptions::default()
        })
        .await
        .map_err(|_| CpuReason::NoAdapter)?;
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
    surface.configure(&device, &config);
    let info = adapter.get_info();
    // Linear: the host may show the scene smaller than its size ("Continue with smaller
    // tiles"). At the same size, each sample is a pixel center: the pixels do not change.
    let blitter = wgpu::util::TextureBlitterBuilder::new(&device, view_format)
        .sample_type(wgpu::FilterMode::Linear)
        .build();
    let renderer = GpuRenderer::new(GpuContext::new(device, queue));
    let output = SurfaceOutput {
        surface,
        config,
        view_format,
        blitter,
    };
    let choice = Choice::Gpu {
        adapter: info.name,
        backend: format!("{:?}", info.backend),
    };
    Ok((renderer, output, choice))
}

impl SurfaceOutput {
    /// Copies the last frame of `renderer` to the surface at `width × height` device pixels
    /// (the frame size, or less to show it smaller) and presents it. Gives `false` when there
    /// is no frame or the surface gave no texture (the host draws again at the next change).
    pub fn present(&mut self, renderer: &GpuRenderer, width: u32, height: u32) -> bool {
        let Some(frame) = renderer.frame_texture() else {
            return false;
        };
        let ctx = renderer.context();
        let (width, height) = (width.max(1), height.max(1));
        if (self.config.width, self.config.height) != (width, height) {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&ctx.device, &self.config);
        }
        let texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&ctx.device, &self.config);
                return false;
            }
            _ => return false,
        };
        let target = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.view_format),
            ..wgpu::TextureViewDescriptor::default()
        });
        let source = frame.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.blitter
            .copy(&ctx.device, &mut encoder, &source, &target);
        ctx.queue.submit([encoder.finish()]);
        ctx.queue.present(texture);
        true
    }
}
