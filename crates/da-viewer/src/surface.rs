//! The GPU surface of the SDL window.

use da_ui_rendering::GpuRenderer;
use da_ui_rendering::gpu::surface::{SurfaceOutput, connect as connect_surface};
use da_ui_rendering::select::Choice;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use sdl3::video::Window;

/// A renderer that draws on `window` with the GPU, or the reason why it cannot. The caller
/// keeps the window until after the drop of the output.
pub fn connect(window: &Window) -> Result<(GpuRenderer, SurfaceOutput, Choice), String> {
    let display = window.display_handle().map_err(|error| error.to_string())?;
    let handle = window.window_handle().map_err(|error| error.to_string())?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(display.as_raw()),
        raw_window_handle: handle.as_raw(),
    };
    // SAFETY: the handles are of a window that is open, and `Screen` drops the surface before
    // the window.
    #[allow(unsafe_code, reason = "the SDL window is not Send")]
    let surface =
        unsafe { instance.create_surface_unsafe(target) }.map_err(|error| error.to_string())?;
    let (width, height) = window.size_in_pixels();
    pollster::block_on(connect_surface(&instance, surface, width, height))
        .map_err(|reason| format!("{reason:?}"))
}
