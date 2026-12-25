//! The GPU surface of the SDL window.

use da_ui_rendering::GpuRenderer;
use da_ui_rendering::gpu::surface::{SurfaceOutput, connect as connect_surface};
use da_ui_rendering::select::Choice;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
};
use sdl3::video::Window;

/// A renderer that draws on `window` with the GPU, or the reason why it cannot. The caller
/// keeps the window until after the drop of the output.
pub fn connect(window: &Window) -> Result<(GpuRenderer, SurfaceOutput, Choice), String> {
    let display = window.display_handle().map_err(|error| error.to_string())?;
    let handle = window.window_handle().map_err(|error| error.to_string())?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
        Box::new(SdlDisplay(display.as_raw())),
    ));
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

/// The display connection of SDL. The GL back end of wgpu needs it in the instance to show
/// frames on Wayland: without it, Linux with no Vulkan driver had no GPU adapter.
#[derive(Debug)]
struct SdlDisplay(RawDisplayHandle);

// SAFETY: the handle is a pointer to the display connection of SDL; wgpu only gives it to
// the system calls of the display, which take it from any thread.
#[allow(unsafe_code, reason = "a raw display handle is not Send")]
unsafe impl Send for SdlDisplay {}

// SAFETY: as for Send.
#[allow(unsafe_code, reason = "a raw display handle is not Sync")]
unsafe impl Sync for SdlDisplay {}

impl HasDisplayHandle for SdlDisplay {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: `App` drops the renderer, and with it the instance, before the video
        // subsystem of SDL, which owns the connection.
        #[allow(unsafe_code, reason = "the handle comes from SDL")]
        Ok(unsafe { DisplayHandle::borrow_raw(self.0) })
    }
}
