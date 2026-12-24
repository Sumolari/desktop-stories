//! The `wgpu` back end. Start at [`context`]: it tells how a kind of item plugs in.

pub mod backdrop;
pub mod context;
pub mod fog;
pub mod glyphs;
pub mod images;
mod item_area;
pub mod layers;
pub mod paint;
pub mod paths;
mod renderer;
pub mod shadow;
mod spares;
pub mod surface;
pub mod tiles;

pub use context::{GpuContext, GpuDraw};
pub use renderer::{GpuDraws, GpuRenderer};

/// A GPU device with no surface, for drawing to textures.
pub struct Headless {
    pub adapter: wgpu::AdapterInfo,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

/// Asks `wgpu` for an adapter with no surface and opens a device on it. `Ok(None)`: no adapter
/// (for example a Linux machine with no GPU driver). On the web, WebGL2 needs a surface, so
/// only WebGPU can give a headless adapter.
///
/// # Errors
///
/// If an adapter exists but it does not give a device.
pub async fn headless() -> Result<Option<Headless>, wgpu::RequestDeviceError> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = instance
        .request_adapter(&wgpu::RequestAdapterOptions::default())
        .await
    else {
        return Ok(None);
    };
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor::default())
        .await?;
    Ok(Some(Headless {
        adapter: adapter.get_info(),
        device,
        queue,
    }))
}
