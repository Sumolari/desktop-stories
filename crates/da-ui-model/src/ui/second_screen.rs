//! An external display next to the screen of the device. One of the two screens has the full
//! UI (the input, the menus and the journal), and the other a copy of the game screen with
//! no controls. The full UI is on the device, and goes to the external display while a
//! gamepad plays. The next touch brings it back.

use std::sync::Arc;

use super::{TV_SAFE_AREA, Ui, device_size, split_backdrops};
use crate::fog::{GameWalls, PlayCanvas, SideRegion};
use crate::hud::{self, HudCache, HudState, ItemPrompts, TouchState};
use crate::input::detect::InputKind;
use crate::layout::{Layout, Viewport, WindowLayout, window_layout};
use crate::{Damage, Scene};

/// The height of an external display in points, as the screen of tvOS.
const TV_HEIGHT: f64 = 1080.0;

/// The copy of the game screen on the screen that does not have the full UI.
pub(super) struct SecondView {
    pub(super) window: WindowLayout,
    /// The walls of the ring on the canvas of this view.
    pub(super) walls: Vec<SideRegion>,
    cache: HudCache,
    shown: Option<(Arc<Scene>, HudState)>,
}

impl SecondView {
    pub(super) fn new(window: WindowLayout) -> Self {
        Self {
            window,
            walls: Vec::new(),
            cache: HudCache::default(),
            shown: None,
        }
    }

    pub(super) fn draw_again(&mut self) {
        self.shown = None;
    }

    #[cfg(test)]
    pub(super) const fn shown(&self) -> Option<&(Arc<Scene>, HudState)> {
        self.shown.as_ref()
    }
}

/// What the second screen must draw.
pub struct SecondFrame {
    pub scene: Arc<Scene>,
    pub damage: Damage,
    pub scale: f64,
}

/// The viewport of an external display of `width × height` device pixels.
fn tv_viewport(width: u32, height: u32) -> Viewport {
    let dpr = f64::from(height.max(1)) / TV_HEIGHT;
    Viewport::new(f64::from(width) / dpr, TV_HEIGHT, dpr).with_safe_area(TV_SAFE_AREA)
}

impl Ui {
    /// An external display of `width × height` device pixels is there, or none.
    pub fn set_external_display(&mut self, size: Option<(u32, u32)>) {
        self.external = size.map(|(width, height)| tv_viewport(width, height));
        self.lay_out();
    }

    /// The external display has the full UI, and the device has the copy.
    #[must_use]
    pub const fn is_on_external_display(&self) -> bool {
        self.on_external
    }

    /// The play-area canvas of the second screen.
    #[must_use]
    pub fn second_canvas(&self) -> Option<PlayCanvas> {
        let view = self.second.as_ref()?;
        PlayCanvas::from_layout(&view.window.layout)
    }

    /// The device pixels for each point of the second screen.
    #[must_use]
    pub fn second_dpr(&self) -> Option<f64> {
        let view = self.second.as_ref()?;
        Some(view.window.layout.viewport.dpr)
    }

    /// The layout of the external display. With touch there are no keys or buttons to
    /// explain: the inventory has the place of the legend.
    pub(super) fn external_window(&self) -> Option<WindowLayout> {
        let touch = self.tracker.touch();
        let viewport = self.external?.with_tv(true).with_skin(self.skin);
        let mut window = window_layout(viewport, true);
        if touch {
            window.layout.hide_legend();
        }
        Some(window)
    }

    /// The scene of the second screen after [`Ui::frame`], when it changed.
    pub fn second_frame(&mut self) -> Option<SecondFrame> {
        let touch = self.tracker.touch();
        let (_, full, ..) = self.previous.as_ref()?;
        let view = self.second.as_mut()?;
        let mut state = copy_state(full, touch);
        state.game_walls = (!view.walls.is_empty()).then(|| GameWalls {
            walls: view.walls.clone(),
        });
        if view.shown.as_ref().is_some_and(|(_, old)| *old == state) {
            return None;
        }
        let layout: &Layout = &view.window.layout;
        let mut parts = if view.window.too_small {
            hud::build_too_small(&layout.viewport, self.painter.as_ref()).parts
        } else {
            hud::build_kept(&state, layout, self.painter.as_ref(), &mut view.cache).parts
        };
        hud::paused::raise_saved(&mut parts);
        for part in &mut parts {
            self.skin.paint_items(&mut part.items);
        }
        crate::focus_look::resolve(&mut parts, None);
        split_backdrops(&mut parts);
        let (width, height) = device_size(&layout.viewport);
        let scene = Arc::new(Scene {
            width,
            height,
            parts,
        });
        let damage = match &view.shown {
            Some((old, _)) => scene.damage_since(old),
            None => Damage::full(width, height),
        };
        view.shown = Some((Arc::clone(&scene), state));
        Some(SecondFrame {
            scene,
            damage,
            scale: view.window.scale,
        })
    }
}

/// The state of the full UI with nothing of its pointer, its focus and its debug graph. With
/// `touch`, also with no prompt of a gamepad that the player used before.
fn copy_state(full: &HudState, touch: bool) -> HudState {
    let mut state = HudState {
        inventory_scroll: 0.0,
        touch: TouchState::default(),
        frame_graph: None,
        hover: None,
        focus: None,
        drag: None,
        tooltip: None,
        ..full.clone()
    };
    if touch {
        state.input = InputKind::Touch;
        state.legend = Vec::new();
        state.item_prompts = ItemPrompts::default();
        state.map_prompt = None;
        state.journal_prompt = None;
        state.continue_prompt = None;
    }
    state
}
