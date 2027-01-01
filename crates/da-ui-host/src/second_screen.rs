//! The GPU output for an external display next to the screen of the device. The UI decides
//! which of the two screens has the full UI ([`Ui::is_on_external_display`]): [`UiHost`]
//! draws it on its own output, and the copy of the game on the output of this module.
//!
//! [`Ui::is_on_external_display`]: da_ui_model::ui::Ui::is_on_external_display

use std::rc::Rc;

use da_frontend::Play;
use da_ui_rendering::fog::FogRenderer;
use da_ui_rendering::gpu::surface::SurfaceOutput;
use da_ui_rendering::{AnyRenderer, GpuRenderer, Renderer};

use super::{FirstScene, Output, UiHost, draw_ring, scaled, set_ratio, upload_art};

pub(super) struct SecondScreen {
    output: Output,
    fog: Option<FogRenderer>,
    /// The output is the one of the device: the UI host has the one of the external display.
    is_device: bool,
    /// The ring of the play area changed.
    pub(super) ring_waits: bool,
}

impl UiHost {
    /// Draws also on an external display of `width × height` device pixels. Gives false,
    /// and does nothing, when the CPU draws the UI.
    pub fn attach_external(
        &mut self,
        play: &Play,
        mut renderer: GpuRenderer,
        surface: SurfaceOutput,
        size: (u32, u32),
    ) -> bool {
        if !self.is_gpu() {
            return false;
        }
        self.detach_external();
        renderer.set_text(Rc::clone(&self.text));
        let mut output = Output::Gpu(AnyRenderer::Gpu(Box::new(renderer)), Box::new(surface));
        upload_art(&self.ui, &mut self.log, play, &mut output);
        self.second = Some(SecondScreen {
            output,
            fog: None,
            is_device: false,
            ring_waits: true,
        });
        self.resize_external(size);
        true
    }

    pub fn resize_external(&mut self, size: (u32, u32)) {
        if self.second.is_some() {
            self.ui.set_external_display(Some(size));
            self.follow_screens();
        }
    }

    /// The external display is gone. Gives whether it had the full UI.
    pub fn detach_external(&mut self) -> bool {
        let had_full_ui = self.ui.is_on_external_display();
        self.ui.set_external_display(None);
        self.follow_screens();
        self.second = None;
        had_full_ui
    }

    /// Exchanges the outputs when the full UI goes to the other screen.
    pub(super) fn follow_screens(&mut self) {
        let Some(second) = self.second.as_mut() else {
            return;
        };
        if second.is_device != self.ui.is_on_external_display() {
            second.is_device = !second.is_device;
            second.ring_waits = true;
            if let Some(output) = self.output.as_mut() {
                std::mem::swap(output, &mut second.output);
            }
            std::mem::swap(&mut self.fog, &mut second.fog);
            self.prepared = None;
            if matches!(self.first, FirstScene::Held(..)) {
                self.first = FirstScene::None;
            }
            self.ui.textures_lost();
        }
        if let Some(dpr) = self.ui.second_dpr() {
            set_ratio(&mut second.output, dpr);
        }
        self.apply_dpr();
    }

    /// Draws the second screen after the frame of the full UI.
    pub(super) fn draw_second(&mut self, play: &Play) {
        let Some(second) = self.second.as_mut() else {
            return;
        };
        if second.ring_waits {
            if let Some(ring) = self.ui.take_game_ring() {
                self.ring = Some(ring);
            }
            if let (Some(canvas), Some(ring)) = (self.ui.second_canvas(), self.ring.as_ref()) {
                let id = self.ui.game_view_texture();
                if let Some(texture) =
                    draw_ring(&mut second.output, &mut second.fog, canvas, id, ring, play)
                {
                    second.output.renderer().set_texture(id, texture);
                }
                second.ring_waits = false;
            }
        }
        let Some(frame) = self.ui.second_frame() else {
            return;
        };
        if let Err(error) = second.output.renderer().render(&frame.scene, &frame.damage) {
            self.log
                .push(format!("UI: the second screen failed: {error:?}"));
            return;
        }
        if let Output::Gpu(AnyRenderer::Gpu(renderer), surface) = &mut second.output {
            let size = (frame.scene.width, frame.scene.height);
            let (width, height) = scaled(size, frame.scale);
            surface.present(renderer, width, height, self.clock);
        }
    }
}

impl SecondScreen {
    pub(super) const fn output(&mut self) -> &mut Output {
        &mut self.output
    }
}
