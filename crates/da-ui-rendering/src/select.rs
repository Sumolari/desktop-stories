//! The choice of the back end at start (section 3.1 of the plan): the GPU when `wgpu` gives an
//! adapter with the necessary limits and formats, else the CPU. The host shows the choice and
//! the adapter name in the debug panel.

use crate::gpu::context::{STENCIL_FORMAT, TARGET_FORMAT};
use crate::gpu::{GpuContext, GpuRenderer};
use crate::{CpuRenderer, RenderError, Renderer, Texture, TextureSlot};
use da_ui_model::{Damage, Scene, TextureId};

/// The smallest texture side that the GPU back end accepts. It is the WebGL2 minimum
/// (`wgpu::Limits::downlevel_webgl2_defaults`), and larger than the largest UI target.
pub const MIN_TEXTURE_SIDE: u32 = 2048;

/// Why the CPU back end draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CpuReason {
    /// The host asked for the CPU (the debug switch).
    Forced,
    /// `wgpu` gave no adapter.
    NoAdapter,
    /// The adapter did not give a device.
    NoDevice(String),
    /// The adapter does not have a necessary limit or format.
    Missing(String),
}

/// The back end that draws, for the debug panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Gpu { adapter: String, backend: String },
    Cpu(CpuReason),
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Gpu { adapter, backend } => write!(f, "GPU: {adapter} ({backend})"),
            Self::Cpu(reason) => write!(f, "CPU: {reason:?}"),
        }
    }
}

/// One of the two back ends.
pub enum AnyRenderer {
    Gpu(Box<GpuRenderer>),
    Cpu(Box<CpuRenderer>),
}

impl Renderer for AnyRenderer {
    fn set_texture(&mut self, id: TextureId, texture: Texture) {
        match self {
            Self::Gpu(renderer) => renderer.set_texture(id, texture),
            Self::Cpu(renderer) => renderer.set_texture(id, texture),
        }
    }

    fn set_texture_part(&mut self, id: TextureId, origin: (u32, u32), texture: Texture) {
        match self {
            Self::Gpu(renderer) => renderer.set_texture_part(id, origin, texture),
            Self::Cpu(renderer) => renderer.set_texture_part(id, origin, texture),
        }
    }

    fn remove_texture(&mut self, slot: TextureSlot) {
        match self {
            Self::Gpu(renderer) => renderer.remove_texture(slot),
            Self::Cpu(renderer) => renderer.remove_texture(slot),
        }
    }

    fn render(&mut self, scene: &Scene, damage: &Damage) -> Result<Damage, RenderError> {
        match self {
            Self::Gpu(renderer) => renderer.render(scene, damage),
            Self::Cpu(renderer) => renderer.render(scene, damage),
        }
    }

    fn warm(&mut self, scene: &Scene) {
        match self {
            Self::Gpu(renderer) => renderer.warm(scene),
            Self::Cpu(renderer) => renderer.warm(scene),
        }
    }

    fn warm_step(&mut self) -> bool {
        match self {
            Self::Gpu(renderer) => renderer.warm_step(),
            Self::Cpu(renderer) => renderer.warm_step(),
        }
    }
}

impl AnyRenderer {
    /// [`GpuRenderer::draw_fog`] on the GPU; `false` on the CPU.
    pub fn draw_fog(
        &mut self,
        id: TextureId,
        masks: &da_ui_model::fog::FogMasks,
        ring: &da_ui_model::fog::PlayAreaRing,
    ) -> bool {
        match self {
            Self::Gpu(renderer) => renderer.draw_fog(id, masks, ring),
            Self::Cpu(_) => false,
        }
    }

    /// [`GpuRenderer::set_tile_indexes`] on the GPU; nothing on the CPU.
    pub fn set_tile_indexes(&mut self, width: u32, height: u32, indexes: &[u8]) {
        if let Self::Gpu(renderer) = self {
            renderer.set_tile_indexes(width, height, indexes);
        }
    }

    /// [`GpuRenderer::draw_fog_tiles`] on the GPU; `false` on the CPU.
    pub fn draw_fog_tiles(
        &mut self,
        id: TextureId,
        masks: &da_ui_model::fog::FogMasks,
        tiles: &da_ui_model::fog::PlayAreaTiles,
    ) -> bool {
        match self {
            Self::Gpu(renderer) => renderer.draw_fog_tiles(id, masks, tiles),
            Self::Cpu(_) => false,
        }
    }

    /// Whether the renderer is on the GPU.
    #[must_use]
    pub const fn is_gpu(&self) -> bool {
        matches!(self, Self::Gpu(_))
    }
}

/// The missing limit or format of an adapter, or `None` if the GPU back end can use it.
#[must_use]
pub fn missing(adapter: &wgpu::Adapter) -> Option<String> {
    let side = adapter.limits().max_texture_dimension_2d;
    if side < MIN_TEXTURE_SIDE {
        return Some(format!(
            "max_texture_dimension_2d {side} < {MIN_TEXTURE_SIDE}"
        ));
    }
    let needs = [
        (
            TARGET_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ),
        (STENCIL_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT),
    ];
    needs.into_iter().find_map(|(format, usages)| {
        let features = adapter.get_texture_format_features(format);
        (!features.allowed_usages.contains(usages)).then(|| format!("{format:?} {usages:?}"))
    })
}

/// Picks the back end for drawing to textures (tests, and hosts that copy the frame). With
/// `force_cpu`, the CPU. A host with a surface asks `wgpu` for an adapter that can draw to the
/// surface, calls [`missing`] on it and then makes a [`GpuContext`] itself.
pub async fn select(force_cpu: bool) -> (AnyRenderer, Choice) {
    let cpu = |reason| (AnyRenderer::Cpu(Box::default()), Choice::Cpu(reason));
    if force_cpu {
        return cpu(CpuReason::Forced);
    }
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = instance
        .request_adapter(&wgpu::RequestAdapterOptions::default())
        .await
    else {
        return cpu(CpuReason::NoAdapter);
    };
    if let Some(what) = missing(&adapter) {
        return cpu(CpuReason::Missing(what));
    }
    let info = adapter.get_info();
    match adapter
        .request_device(&wgpu::DeviceDescriptor::default())
        .await
    {
        Ok((device, queue)) => (
            AnyRenderer::Gpu(Box::new(GpuRenderer::new(GpuContext::new(device, queue)))),
            Choice::Gpu {
                adapter: info.name,
                backend: format!("{:?}", info.backend),
            },
        ),
        Err(error) => cpu(CpuReason::NoDevice(error.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::{AnyRenderer, Choice, CpuReason, select};

    #[test]
    fn the_debug_switch_gives_the_cpu() {
        let (renderer, choice) = pollster::block_on(select(true));
        assert!(matches!(renderer, AnyRenderer::Cpu(_)));
        assert_eq!(choice, Choice::Cpu(CpuReason::Forced));
    }

    #[test]
    fn with_no_switch_the_choice_names_the_back_end() {
        let (renderer, choice) = pollster::block_on(select(false));
        println!("{choice}");
        match (renderer, choice) {
            (AnyRenderer::Gpu(_), Choice::Gpu { adapter, .. }) => assert_ne!(adapter.len(), 0),
            (AnyRenderer::Cpu(_), Choice::Cpu(reason)) => assert_ne!(reason, CpuReason::Forced),
            _ => panic!("the renderer and the choice do not agree"),
        }
    }
}
