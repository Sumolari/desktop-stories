//! The host API of the Rust UI on the web (section 8.1 of `docs/ui-rework/rust-ui-plan.md`).
//!
//! The page (`web/app/ui-host.js`) calls these functions in this order:
//! 1. [`WebGame::ui_start`] with the platform name of the browser, its pointers, and the debug mode (`?debug`).
//! 2. The renderer: [`WebGame::connect_gpu`] on a canvas (WebGPU, then WebGL2) and
//!    [`WebGame::ui_use_gpu`]; if that fails, [`WebGame::ui_use_cpu`] for a 2D canvas.
//! 3. [`WebGame::ui_set_viewport`] at the start and at each change of size, DPR or safe area.
//! 4. The `ui_key`, `ui_pointer`, `ui_wheel`, `ui_gamepad`, `ui_gamepad_removed` and
//!    `ui_focus` functions for the input, with the time of the page clock.
//! 5. [`WebGame::ui_frame`] once for each `requestAnimationFrame`. It runs the game ticks
//!    (do not call [`WebGame::frame`] too). The GPU path presents the frame itself. On the
//!    CPU path, when it gives `true`, copy each rect of [`WebGame::ui_dirty`] with
//!    [`WebGame::ui_pixels`] and `putImageData`.
//! 6. After each frame: [`WebGame::ui_cursor`], [`WebGame::ui_take_requests`] and
//!    [`WebGame::ui_a11y`] (the DOM mirror). The mirror sends actions with
//!    [`WebGame::ui_a11y_action`].
//!
//! Positions from the page are in CSS pixels; this module multiplies them by the DPR, as the
//! UI works in device pixels. Bounds in the accessibility JSON are in CSS pixels.

use std::fmt::Write as _;
use std::rc::Rc;

use accesskit::TreeUpdate;
use accesskit::{Action, ActionData, ActionRequest, Live, Node, NodeId, Role, Toggled, TreeId};
use da_frontend::Play;
use da_ui_model::input::gamepad_ids::RemoteKind;
use da_ui_model::input::{
    InputEvent, Mods, PointerButton, PointerButtons, PointerKind, PointerPhase, WheelUnit,
};
use da_ui_model::layout::{Insets, Viewport};
use da_ui_model::ui::{Cursor, GamePicture, GameRing, HostRequest, Platform, Ui};
use da_ui_model::{IntRect, TextureId};
use da_ui_rendering::fog::FogRenderer;
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{AnyRenderer, CpuRenderer, Renderer, Text, Texture};
use wasm_bindgen::Clamped;
use wasm_bindgen::prelude::*;

use crate::{WebGame, duration};

/// The tiles in a row of the GPU tile atlas: 2048 pixels, the texture side that the GPU
/// back end needs at least ([`da_ui_rendering::select::MIN_TEXTURE_SIDE`]).
const TILE_COLUMNS: usize = 64;
/// The renderer and, on the GPU path, the surface of the canvas.
enum Output {
    #[cfg_attr(
        not(target_arch = "wasm32"),
        expect(dead_code, reason = "only the wasm build has canvas surfaces")
    )]
    Gpu(AnyRenderer, Box<surface::Output>),
    Cpu(AnyRenderer),
}

impl Output {
    const fn renderer(&mut self) -> &mut AnyRenderer {
        match self {
            Self::Gpu(renderer, _) | Self::Cpu(renderer) => renderer,
        }
    }
}

/// With `?debug`: the time in ms of the parts of [`WebGame::ui_frame`] since the last
/// [`WebGame::ui_timing`], to find what makes a slow device slow.
#[derive(Default)]
struct Timing {
    frames: u32,
    pictures: u32,
    scenes: u32,
    /// The UI frame, the fog picture, its upload, the draw of the scene, the present.
    parts: [f64; 5],
    /// The parts in the last frame only.
    last: [f64; 5],
}

impl Timing {
    /// Adds `ms` to part `part` of [`Self::parts`] and of [`Self::last`].
    fn add(&mut self, part: usize, ms: f64) {
        self.parts[part] += ms;
        self.last[part] += ms;
    }
}

/// A clock in ms: `performance.now` in the page.
#[cfg(target_arch = "wasm32")]
fn clock() -> f64 {
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = performance, js_name = now)]
        fn performance_now() -> f64;
    }
    performance_now()
}

#[cfg(not(target_arch = "wasm32"))]
fn clock() -> f64 {
    use std::sync::OnceLock;
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

/// The state of the Rust UI in the page.
pub(crate) struct WebUi {
    timing: Timing,
    ui: Ui,
    text: Rc<Text>,
    output: Option<Output>,
    choice: String,
    viewport: Option<Viewport>,
    /// The size of the last scene, in device pixels.
    size: (u32, u32),
    /// The scene shows at this scale ([`da_ui_model::ui::FrameOut::scale`]).
    scale: f64,
    /// The fog ring of the play area; it keeps its masks while the canvas stays.
    fog: Option<FogRenderer>,
    /// The walls picture that the renderer has.
    walls: Option<TextureId>,
    /// The last ring picture, for a new renderer.
    ring: Option<GameRing>,
    /// The rects of the last CPU frame that the page must copy.
    dirty: Vec<IntRect>,
    cursor: Cursor,
    requests: Vec<HostRequest>,
    /// Accessibility updates as JSON, for the DOM mirror.
    a11y: Vec<String>,
    log: Vec<String>,
    /// Debug mode (`?debug`).
    debug: bool,
}

impl WebUi {
    fn dpr(&self) -> f64 {
        self.viewport.map_or(1.0, |viewport| viewport.dpr)
    }

    /// A position of the page (CSS pixels) in device pixels.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "positions on a screen fit in f32"
    )]
    fn device(&self, css: f64) -> f32 {
        (css * self.dpr()) as f32
    }

    /// Uploads the play-area canvas: the game picture with its fog ring, and the walls
    /// picture when the scene shows a new one.
    fn upload_picture(&mut self, play: &Play) {
        if let Some(ring) = self.ui.take_game_ring() {
            self.ring = Some(ring);
        } else if self.ring.is_none() {
            self.ring = play.play_area_ring(false).ok().map(GameRing::Picture);
        }
        let Some(output) = self.output.as_mut() else {
            return;
        };
        let (Some(canvas), Some(ring)) = (self.ui.play_canvas(), self.ring.as_ref()) else {
            return;
        };
        let start = clock();
        if self.fog.as_ref().is_none_or(|fog| *fog.canvas() != canvas) {
            self.fog = FogRenderer::new(canvas);
        }
        let id = self.ui.game_view_texture();
        let on_gpu = self.fog.as_ref().is_some_and(|fog| match ring {
            GameRing::Steps(tiles) => output.renderer().draw_fog_tiles(id, fog.masks(), tiles),
            GameRing::Picture(ring) => output.renderer().draw_fog(id, fog.masks(), ring),
        });
        let texture = if on_gpu {
            None
        } else {
            // The CPU fallback: no GPU renderer, or a ring that the GPU does not draw.
            let made;
            let picture = match ring {
                GameRing::Picture(ring) => Some(ring),
                GameRing::Steps(_) => {
                    made = play.play_area_ring(false).ok();
                    made.as_ref()
                }
            };
            self.fog
                .as_mut()
                .zip(picture)
                .and_then(|(fog, ring)| fog.texture(ring))
        };
        let walls_id = self.ui.game_walls_texture();
        let walls = if walls_id == self.walls {
            None
        } else {
            walls_id.zip(self.fog.as_ref().and_then(FogRenderer::stripes_texture))
        };
        let made = clock();
        self.timing.add(1, made - start);
        if let Some(texture) = texture {
            output
                .renderer()
                .set_texture(self.ui.game_view_texture(), texture);
        }
        if let Some((id, texture)) = walls {
            output.renderer().set_texture(id, texture);
        }
        self.walls = walls_id;
        self.timing.add(2, clock() - made);
    }

    /// Uploads the tile atlas ([`TextureId::Tiles`]) and the art of the UI
    /// ([`TextureId::Art`]), for a new renderer.
    fn upload_art(&mut self, play: &Play) {
        let Some(output) = self.output.as_mut() else {
            return;
        };
        upload(output, self.ui.tile_atlas(play));
        if output.renderer().is_gpu() {
            let atlas = play.tile_indexes(TILE_COLUMNS);
            match (u32::try_from(atlas.width), u32::try_from(atlas.height)) {
                (Ok(width), Ok(height)) => {
                    output
                        .renderer()
                        .set_tile_indexes(width, height, &atlas.pixels);
                }
                _ => self.log.push("UI: the tile atlas is too large".to_owned()),
            }
        }
        match journal_art() {
            Some(art) => output.renderer().set_texture(TextureId::Art, art),
            None => self.log.push("UI: journal.png cannot be read".to_owned()),
        }
    }

    /// Keeps the requests that the last input made (for example `openFile`), so that the
    /// page serves them in the event of the press: a browser shows a file box only then.
    fn take_event_requests(&mut self) {
        self.requests.extend(self.ui.take_requests());
    }

    fn set_output(&mut self, play: &Play, output: Output, choice: String) {
        self.output = Some(output);
        self.choice = choice;
        self.apply_dpr();
        self.ui.textures_lost();
        self.walls = None;
        let gpu = self
            .output
            .as_mut()
            .is_some_and(|output| output.renderer().is_gpu());
        self.ui.set_ring_steps(gpu);
        self.upload_art(play);
        self.upload_picture(play);
        if let Some(viewport) = self.viewport {
            // A new viewport makes the next frame give a full scene.
            self.ui.set_viewport(viewport);
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "a device pixel ratio fits in f32"
    )]
    fn apply_dpr(&mut self) {
        let ratio = self.dpr() as f32;
        match self.output.as_mut().map(Output::renderer) {
            Some(AnyRenderer::Gpu(renderer)) => renderer.set_device_pixel_ratio(ratio),
            Some(AnyRenderer::Cpu(renderer)) => renderer.set_device_pixel_ratio(ratio),
            None => {}
        }
    }

    /// Draws the scene of a frame. Gives whether the page has new pixels to show.
    fn draw(&mut self, scene: &da_ui_model::Scene, damage: &da_ui_model::Damage) -> bool {
        let Some(output) = self.output.as_mut() else {
            return false;
        };
        let start = clock();
        self.timing.scenes += 1;
        let result = output.renderer().render(scene, damage);
        let render_end = clock();
        self.timing.add(3, render_end - start);
        let drawn = match result {
            Ok(drawn) => drawn,
            Err(error) => {
                self.log.push(format!("UI: the renderer failed: {error:?}"));
                return false;
            }
        };
        self.size = (scene.width, scene.height);
        match output {
            Output::Gpu(AnyRenderer::Gpu(renderer), surface) => {
                self.dirty.clear();
                let (width, height) = scaled(self.size, self.scale);
                let shown = surface.present(renderer, width, height);
                self.timing.add(4, clock() - render_end);
                shown
            }
            Output::Gpu(..) => false,
            Output::Cpu(_) => {
                self.dirty = drawn.rects().to_vec();
                !self.dirty.is_empty()
            }
        }
    }
}

#[wasm_bindgen]
impl WebGame {
    /// Starts the Rust UI. `platform` is `navigator.userAgentData.platform` or
    /// `navigator.platform` (it gives the key style of the prompts). `primary_coarse` is
    /// `matchMedia("(pointer: coarse)").matches` (the main pointer is a touch screen) and
    /// `any_fine` is `matchMedia("(any-pointer: fine)").matches` (the device has a mouse
    /// or a trackpad); [`Ui::set_pointers`] chooses the start input from them.
    pub fn ui_start(&mut self, platform: &str, primary_coarse: bool, any_fine: bool, debug: bool) {
        let text = Rc::new(Text::new());
        let mut ui = Ui::new(
            Platform::Web {
                name: platform.to_owned(),
            },
            Box::new(Painter::new(Rc::clone(&text))),
        );
        ui.set_pointers(primary_coarse, any_fine);
        self.play
            .set_debug_mode(debug && cfg!(feature = "dev-tools"));
        // The page has the classic view: the Debug tab of Options shows its switch.
        ui.set_classic_switch(Some(false));
        self.ui = Some(WebUi {
            ui,
            text,
            output: None,
            choice: String::new(),
            viewport: None,
            size: (0, 0),
            scale: 1.0,
            fog: None,
            walls: None,
            ring: None,
            timing: Timing::default(),
            dirty: Vec::new(),
            cursor: Cursor::Arrow,
            requests: Vec::new(),
            a11y: Vec::new(),
            log: Vec::new(),
            debug,
        });
    }

    /// Debug (`?tv`): the page acts as tvOS and a gamepad stands in for a Siri Remote.
    /// `remote` is `""` (off), `"touch"` (1st generation) or any other word (2nd
    /// generation, the clickpad).
    pub fn ui_set_tv_stand_in(&mut self, remote: &str) {
        let Some(web) = self.ui.as_mut() else {
            return;
        };
        let kind = match remote {
            "" => None,
            "touch" => Some(RemoteKind::Touch),
            _ => Some(RemoteKind::Clickpad),
        };
        web.ui.set_tv_stand_in(kind);
    }

    /// Draws with the CPU back end; the page shows the pixels in a 2D canvas. `reason` goes
    /// to the debug panel.
    pub fn ui_use_cpu(&mut self, reason: &str) {
        let WebGame { play, ui, .. } = self;
        let Some(web) = ui.as_mut() else {
            return;
        };
        let mut renderer = CpuRenderer::new();
        renderer.set_text(Rc::clone(&web.text));
        let output = Output::Cpu(AnyRenderer::Cpu(Box::new(renderer)));
        web.set_output(play, output, format!("CPU: {reason}"));
    }

    /// The back end that draws, and the adapter for the GPU, for the debug panel.
    #[must_use]
    pub fn ui_renderer(&self) -> String {
        self.ui
            .as_ref()
            .map_or_else(String::new, |web| web.choice.clone())
    }

    /// The size of the viewport in CSS pixels, the device pixels for each CSS pixel, the
    /// safe-area insets in CSS pixels, and whether the current input is touch.
    #[expect(
        clippy::too_many_arguments,
        reason = "the page gives plain numbers; a JS object would need serde"
    )]
    pub fn ui_set_viewport(
        &mut self,
        width: f64,
        height: f64,
        dpr: f64,
        top: f64,
        right: f64,
        bottom: f64,
        left: f64,
        touch: bool,
    ) {
        let Some(web) = self.ui.as_mut() else {
            return;
        };
        let mut viewport = Viewport::new(width, height, dpr);
        viewport.safe_area = Insets {
            top,
            right,
            bottom,
            left,
        };
        viewport.touch = touch;
        viewport.debug = web.debug;
        web.viewport = Some(viewport);
        web.apply_dpr();
        web.ui.set_viewport(viewport);
    }

    /// A key event: W3C `code` and `key`, down or up, repeat, and the modifier keys.
    #[expect(
        clippy::too_many_arguments,
        clippy::fn_params_excessive_bools,
        reason = "the page gives the fields of a KeyboardEvent"
    )]
    pub fn ui_key(
        &mut self,
        code: &str,
        key: &str,
        down: bool,
        repeat: bool,
        shift: bool,
        ctrl: bool,
        alt: bool,
        meta: bool,
        time_ms: f64,
    ) {
        let event = InputEvent::Key {
            code: code.to_owned(),
            key: key.to_owned(),
            down,
            repeat,
            mods: Mods {
                shift,
                ctrl,
                alt,
                meta,
            },
        };
        self.ui_event(event, time_ms);
    }

    /// A pointer event. `kind` is `PointerEvent.pointerType`; `phase` is `down`, `move`,
    /// `up`, `cancel` or `leave`; (`x`, `y`) is in CSS pixels of the canvas; `button` and
    /// `buttons` are `PointerEvent.button` and `PointerEvent.buttons`.
    #[expect(
        clippy::too_many_arguments,
        reason = "the page gives the fields of a PointerEvent"
    )]
    pub fn ui_pointer(
        &mut self,
        id: u32,
        kind: &str,
        phase: &str,
        x: f64,
        y: f64,
        button: i16,
        buttons: u16,
        time_ms: f64,
    ) {
        let Some(web) = self.ui.as_ref() else {
            return;
        };
        let phase = match phase {
            "down" => PointerPhase::Down,
            "move" => PointerPhase::Move,
            "up" => PointerPhase::Up,
            "cancel" => PointerPhase::Cancel,
            _ => PointerPhase::Leave,
        };
        let kind = match kind {
            "touch" => PointerKind::Touch,
            "pen" => PointerKind::Pen,
            _ => PointerKind::Mouse,
        };
        // W3C order: 0 main, 1 auxiliary (middle), 2 secondary; `buttons` is a bit mask
        // with 1 main, 2 secondary, 4 auxiliary.
        let button = match button {
            0 => PointerButton::Primary,
            1 => PointerButton::Middle,
            2 => PointerButton::Secondary,
            other => PointerButton::Other(u8::try_from(other).unwrap_or(u8::MAX)),
        };
        let event = InputEvent::Pointer {
            id: u64::from(id),
            kind,
            phase,
            x: web.device(x),
            y: web.device(y),
            button,
            buttons: PointerButtons {
                primary: buttons & 1 != 0,
                secondary: buttons & 2 != 0,
                middle: buttons & 4 != 0,
            },
        };
        self.ui_event(event, time_ms);
    }

    /// A wheel event at (`x`, `y`) in CSS pixels. `mode` is `WheelEvent.deltaMode`: 0
    /// pixels (CSS pixels, given to the UI in device pixels), 1 lines, 2 pages (given as
    /// lines).
    pub fn ui_wheel(&mut self, x: f64, y: f64, dx: f64, dy: f64, mode: u32, time_ms: f64) {
        let Some(web) = self.ui.as_ref() else {
            return;
        };
        let (dx, dy, unit) = if mode == 0 {
            (web.device(dx), web.device(dy), WheelUnit::Pixels)
        } else {
            #[expect(clippy::cast_possible_truncation, reason = "wheel lines fit in f32")]
            let lines = (dx as f32, dy as f32, WheelUnit::Lines);
            lines
        };
        let event = InputEvent::Wheel {
            x: web.device(x),
            y: web.device(y),
            dx,
            dy,
            unit,
        };
        self.ui_event(event, time_ms);
    }

    /// A poll of a gamepad with the W3C standard mapping: `Gamepad.index`, `Gamepad.id`,
    /// the button values and the axes.
    pub fn ui_gamepad(
        &mut self,
        index: u32,
        id: &str,
        buttons: Vec<f32>,
        axes: Vec<f32>,
        time_ms: f64,
    ) {
        let event = InputEvent::Gamepad {
            index,
            id: id.to_owned(),
            buttons,
            axes,
        };
        self.ui_event(event, time_ms);
    }

    pub fn ui_gamepad_removed(&mut self, index: u32, time_ms: f64) {
        self.ui_event(InputEvent::GamepadRemoved { index }, time_ms);
    }

    /// The page got (`active`) or lost the focus.
    pub fn ui_focus(&mut self, active: bool, time_ms: f64) {
        self.ui_event(InputEvent::Focus { active }, time_ms);
    }

    /// Runs the UI and the game to `time_ms` and draws the frame if it changed. Gives whether
    /// the page has new pixels: on the CPU path, copy [`WebGame::ui_dirty`] then.
    pub fn ui_frame(&mut self, time_ms: f64) -> bool {
        let WebGame {
            play, ui, bench, ..
        } = self;
        let Some(web) = ui.as_mut() else {
            return false;
        };
        web.timing.last = [0.0; 5];
        let start = clock();
        if let Some(bench) = bench {
            play.autoplay(bench, duration(time_ms));
        }
        let out = web.ui.frame(play, duration(time_ms));
        web.timing.frames += 1;
        web.timing.add(0, clock() - start);
        web.cursor = out.cursor;
        web.scale = out.scale;
        for request in out.requests {
            match request {
                HostRequest::UploadGamePicture => {
                    web.upload_picture(play);
                    web.timing.pictures += 1;
                }
                HostRequest::UploadTiles => {
                    if let Some(output) = web.output.as_mut() {
                        upload(output, web.ui.tile_atlas(play));
                    }
                }
                HostRequest::UploadPicture(number) => {
                    if let Some(output) = web.output.as_mut() {
                        upload(output, web.ui.help_picture(play, number));
                    }
                }
                HostRequest::UploadMiniature(zone) => {
                    if let Some(output) = web.output.as_mut() {
                        upload(output, web.ui.map_miniature(play, zone));
                    }
                }
                request => web.requests.push(request),
            }
        }
        if let Some(update) = &out.a11y {
            // Bounds of the scene to CSS px of the page.
            let dpr = web.dpr() / web.scale;
            web.a11y.push(tree_json(update, dpr));
        }
        let changed = out
            .scene
            .as_ref()
            .is_some_and(|scene| web.draw(scene, &out.damage));
        self.take_requests();
        changed
    }

    /// With `?debug`: the mean time in ms of each part of a frame since the last call, and
    /// how many frames had a new game picture and a new scene. Starts a new count.
    #[must_use]
    pub fn ui_timing(&mut self) -> String {
        let Some(web) = self.ui.as_mut() else {
            return String::new();
        };
        let timing = std::mem::take(&mut web.timing);
        web.timing.last = timing.last;
        let frames = f64::from(timing.frames.max(1));
        let [frame, fog, upload, draw, present] = timing.parts.map(|ms| ms / frames);
        format!(
            "rust ms: ui {frame:.1} fog {fog:.1} upload {upload:.1} draw {draw:.1} \
             present {present:.1}; \
             pictures {} scenes {} of {} frames",
            timing.pictures, timing.scenes, timing.frames
        )
    }

    /// The time in ms of the parts of the last [`WebGame::ui_frame`]: ui, fog, upload,
    /// draw and present (as in [`WebGame::ui_timing`]). For the benchmark of the page.
    #[must_use]
    pub fn ui_frame_parts(&self) -> Vec<f64> {
        self.ui
            .as_ref()
            .map_or_else(Vec::new, |web| web.timing.last.to_vec())
    }

    /// The width of the last scene in device pixels: the backing width of the canvas.
    #[must_use]
    pub fn ui_width(&self) -> u32 {
        self.ui.as_ref().map_or(0, |web| web.size.0)
    }

    /// The height of the last scene in device pixels: the backing height of the canvas.
    #[must_use]
    pub fn ui_height(&self) -> u32 {
        self.ui.as_ref().map_or(0, |web| web.size.1)
    }

    /// The scale of the scene on the screen: 1, or less after "Continue with smaller tiles".
    /// The CSS size of the canvas is the scene size × scale / DPR.
    #[must_use]
    pub fn ui_scale(&self) -> f64 {
        self.ui.as_ref().map_or(1.0, |web| web.scale)
    }

    /// The rects of the last CPU frame, four numbers each: x, y, width, height in device
    /// pixels. Empty on the GPU path.
    #[must_use]
    pub fn ui_dirty(&self) -> Vec<u32> {
        let Some(web) = self.ui.as_ref() else {
            return Vec::new();
        };
        web.dirty
            .iter()
            .flat_map(|rect| {
                let (x, y) = (rect.x.max(0).unsigned_abs(), rect.y.max(0).unsigned_abs());
                [x, y, rect.width, rect.height]
            })
            .collect()
    }

    /// A copy of the RGBA pixels of a rect of the last CPU frame, for `new ImageData(pixels,
    /// width, height)`. Empty if the rect is not in the frame.
    #[must_use]
    pub fn ui_pixels(&self, x: u32, y: u32, width: u32, height: u32) -> Clamped<Vec<u8>> {
        let frame = self.ui.as_ref().and_then(|web| match &web.output {
            Some(Output::Cpu(AnyRenderer::Cpu(renderer))) => renderer.frame(),
            _ => None,
        });
        let Some(frame) = frame else {
            return Clamped(Vec::new());
        };
        if x.saturating_add(width) > frame.width() || y.saturating_add(height) > frame.height() {
            return Clamped(Vec::new());
        }
        let (stride, x, width) = (
            to_usize(frame.width()) * 4,
            to_usize(x) * 4,
            to_usize(width) * 4,
        );
        let data = frame.data();
        let mut pixels = Vec::with_capacity(width * to_usize(height));
        for row in y..y + height {
            let start = to_usize(row) * stride + x;
            pixels.extend_from_slice(&data[start..start + width]);
        }
        Clamped(pixels)
    }

    /// The CSS color of the page around the canvas (`Ui::page_color`), as `#rrggbb`.
    #[must_use]
    pub fn ui_page_color(&self) -> String {
        let color = self
            .ui
            .as_ref()
            .map_or(da_ui_model::theme::PAGE, |web| web.ui.page_color());
        format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
    }

    /// The CSS `cursor` value for the canvas.
    #[must_use]
    pub fn ui_cursor(&self) -> String {
        match self.ui.as_ref().map_or(Cursor::Arrow, |web| web.cursor) {
            Cursor::Arrow => "default",
            Cursor::Hand => "pointer",
            Cursor::Grab => "grabbing",
            Cursor::NotAllowed => "not-allowed",
            Cursor::Hidden => "none",
        }
        .to_owned()
    }

    /// The requests of the UI to the page since the last call.
    pub fn ui_take_requests(&mut self) -> Vec<request::UiRequest> {
        let Some(web) = self.ui.as_mut() else {
            return Vec::new();
        };
        std::mem::take(&mut web.requests)
            .into_iter()
            .filter_map(request::UiRequest::new)
            .collect()
    }

    /// The accessibility updates since the last call, as a JSON array (see
    /// `web/app/a11y-mirror.js`), or `None` when none came.
    pub fn ui_a11y(&mut self) -> Option<String> {
        let web = self.ui.as_mut()?;
        if web.a11y.is_empty() {
            return None;
        }
        let updates = std::mem::take(&mut web.a11y);
        Some(format!("[{}]", updates.join(",")))
    }

    /// The bounds of the text field on the screen now (the seed field of New game), as x,
    /// y, width and height in CSS px of the page; empty when there is none. The page puts
    /// a transparent text input there, for the Paste menu of a long press.
    #[must_use]
    pub fn ui_text_field(&self) -> Vec<f64> {
        let Some(web) = self.ui.as_ref() else {
            return Vec::new();
        };
        let dpr = web.dpr() / web.scale;
        web.ui.text_field().map_or_else(Vec::new, |rect| {
            [
                f64::from(rect.x),
                f64::from(rect.y),
                f64::from(rect.width),
                f64::from(rect.height),
            ]
            .into_iter()
            .map(|number| number / dpr)
            .collect()
        })
    }

    /// The full accessibility tree as a JSON array of one update, for a new DOM mirror.
    pub fn ui_a11y_full(&mut self) -> Option<String> {
        let web = self.ui.as_mut()?;
        // Bounds of the scene to CSS px of the page.
        let dpr = web.dpr() / web.scale;
        let update = web.ui.a11y_full_tree()?;
        web.a11y.clear();
        Some(format!("[{}]", tree_json(&update, dpr)))
    }

    /// An action of the DOM mirror on the node `id` (the decimal id of the JSON): `click`,
    /// `focus`, `increment`, `decrement`, `setValue` (with `value`), `scrollUp` or
    /// `scrollDown`. Unknown ids and actions do nothing.
    pub fn ui_a11y_action(&mut self, id: &str, action: &str, value: Option<f64>, time_ms: f64) {
        let Ok(id) = id.parse::<u64>() else {
            return;
        };
        let (action, data) = match action {
            "click" => (Action::Click, None),
            "focus" => (Action::Focus, None),
            "increment" => (Action::Increment, None),
            "decrement" => (Action::Decrement, None),
            "setValue" => (Action::SetValue, value.map(ActionData::NumericValue)),
            "scrollUp" => (Action::ScrollUp, None),
            "scrollDown" => (Action::ScrollDown, None),
            _ => return,
        };
        let request = ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: NodeId(id),
            data,
        };
        let WebGame { play, ui, .. } = self;
        if let Some(web) = ui.as_mut() {
            web.ui.a11y_action(play, request, duration(time_ms));
            web.take_event_requests();
        }
    }

    /// The text about the SoundFont load of the page (`onSoundFontNote` of `audio.js`; ""
    /// for none), for the Debug tab of Options.
    pub fn ui_set_sound_font_note(&mut self, text: &str) {
        if let Some(web) = self.ui.as_mut() {
            web.ui.set_sound_font_note(Some(text.to_owned()));
        }
    }

    /// The text of a paste (Ctrl V, ⌘ V, or the Paste menu of the input over the seed
    /// field): the seed field of New game takes its digits.
    pub fn ui_text_entered(&mut self, text: &str) {
        if let Some(web) = self.ui.as_mut() {
            web.ui.text_entered(text);
        }
        self.take_requests();
    }

    /// The page read the world file that the player chose after an `openFile` request:
    /// the screens close and the game opens it (in place of [`WebGame::open_world`] while
    /// the Rust UI runs).
    pub fn ui_open_file(&mut self, bytes: &[u8], time_ms: f64) {
        let WebGame { play, ui, .. } = self;
        if let Some(web) = ui.as_mut() {
            web.ui.open_file(play, bytes, duration(time_ms));
        } else {
            play.open_world(bytes, duration(time_ms));
        }
        self.take_requests();
    }
}

impl WebGame {
    fn ui_event(&mut self, event: InputEvent, time_ms: f64) {
        let WebGame { play, ui, .. } = self;
        if let Some(web) = ui.as_mut() {
            web.ui.event(play, event, duration(time_ms));
            web.take_event_requests();
        }
        self.take_requests();
    }

    /// The log lines of the UI since the last call.
    pub(crate) fn take_ui_log(&mut self) -> Vec<String> {
        self.ui
            .as_mut()
            .map_or_else(Vec::new, |web| std::mem::take(&mut web.log))
    }
}

/// A size in device pixels at `scale`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is between 1 and the size, which is a u32"
)]
fn scaled((width, height): (u32, u32), scale: f64) -> (u32, u32) {
    let side = |value: u32| {
        (f64::from(value) * scale)
            .round()
            .clamp(1.0, f64::from(value.max(1))) as u32
    };
    (side(width), side(height))
}

/// The art of the UI (`crates/da-ui-rendering/art/journal.png`) as straight RGBA.
fn journal_art() -> Option<Texture> {
    let pixmap =
        tiny_skia::Pixmap::decode_png(include_bytes!("../../da-ui-rendering/art/journal.png"))
            .ok()?;
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    Texture::new(pixmap.width(), pixmap.height(), rgba)
}

/// Gives `picture` to the renderer as its texture.
fn upload(output: &mut Output, picture: Option<GamePicture>) {
    let Some(picture) = picture else {
        return;
    };
    if let Some(texture) = Texture::new(picture.width, picture.height, picture.rgba) {
        output.renderer().set_texture(picture.texture, texture);
    }
}

fn to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// The GPU surface on a canvas. Only the wasm build has `wgpu` surfaces of canvases; the
/// native build (tests, clippy) has an empty output that never presents.
mod surface {
    #[cfg(target_arch = "wasm32")]
    pub use da_ui_rendering::gpu::surface::SurfaceOutput as Output;

    #[cfg(not(target_arch = "wasm32"))]
    pub struct Output;

    #[cfg(not(target_arch = "wasm32"))]
    impl Output {
        #[expect(clippy::unused_self, reason = "the same form as the wasm output")]
        pub const fn present(
            &mut self,
            _renderer: &da_ui_rendering::GpuRenderer,
            _width: u32,
            _height: u32,
        ) -> bool {
            false
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod gpu {
    use da_ui_rendering::gpu::surface::{SurfaceOutput, connect};
    use da_ui_rendering::{AnyRenderer, GpuRenderer};
    use wasm_bindgen::prelude::*;

    use super::Output;
    use crate::WebGame;

    /// A GPU renderer with the surface of a canvas, before the UI takes it.
    #[wasm_bindgen]
    pub struct GpuSurface {
        renderer: GpuRenderer,
        output: SurfaceOutput,
        choice: String,
    }

    #[wasm_bindgen]
    impl GpuSurface {
        /// The adapter and the back end, for the debug panel.
        #[must_use]
        pub fn choice(&self) -> String {
            self.choice.clone()
        }
    }

    #[wasm_bindgen]
    impl WebGame {
        /// Makes a `wgpu` surface on `canvas` with WebGPU (`webgpu`) or WebGL2, and a GPU
        /// renderer for it, with a first size of `width × height` device pixels. A canvas
        /// keeps the first context kind that it gets: after a failure, give a new canvas.
        ///
        /// # Errors
        ///
        /// When the browser has no such API, or no adapter, device or surface format fits.
        pub async fn connect_gpu(
            canvas: web_sys::HtmlCanvasElement,
            webgpu: bool,
            width: u32,
            height: u32,
        ) -> Result<GpuSurface, JsError> {
            if webgpu && !wgpu::util::is_browser_webgpu_supported().await {
                return Err(JsError::new("the browser has no WebGPU"));
            }
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            descriptor.backends = if webgpu {
                wgpu::Backends::BROWSER_WEBGPU
            } else {
                wgpu::Backends::GL
            };
            let instance = wgpu::Instance::new(descriptor);
            let surface = instance
                .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
                .map_err(|error| JsError::new(&error.to_string()))?;
            let (renderer, output, choice) = connect(&instance, surface, width, height)
                .await
                .map_err(|reason| JsError::new(&format!("{reason:?}")))?;
            Ok(GpuSurface {
                renderer,
                output,
                choice: choice.to_string(),
            })
        }

        /// Draws with the GPU renderer of `gpu` from now on.
        pub fn ui_use_gpu(&mut self, gpu: GpuSurface) {
            let WebGame { play, ui, .. } = self;
            let Some(web) = ui.as_mut() else {
                return;
            };
            let mut renderer = gpu.renderer;
            renderer.set_text(std::rc::Rc::clone(&web.text));
            let output = Output::Gpu(AnyRenderer::Gpu(Box::new(renderer)), Box::new(gpu.output));
            web.set_output(play, output, gpu.choice);
        }
    }
}

mod request {
    use da_ui_model::ui::HostRequest;
    use wasm_bindgen::prelude::*;

    /// A request of the UI to the page. `kind` is `openFile`, `saveFile` (with `name` and
    /// `bytes`), `openUrl` (with `url`), `fullscreen` (with `on`), `mute` (with `on`),
    /// `classic` (with `on`: change to the classic view), `retrySoundFont`, `quit`,
    /// or `copyText` (with `text`: put it on the clipboard).
    #[wasm_bindgen(getter_with_clone)]
    pub struct UiRequest {
        pub kind: String,
        pub name: String,
        pub url: String,
        pub text: String,
        pub on: bool,
        pub bytes: Vec<u8>,
    }

    impl UiRequest {
        pub(super) fn new(request: HostRequest) -> Option<Self> {
            let mut out = Self {
                kind: String::new(),
                name: String::new(),
                url: String::new(),
                text: String::new(),
                on: false,
                bytes: Vec::new(),
            };
            match request {
                HostRequest::UploadGamePicture
                | HostRequest::UploadTiles
                | HostRequest::UploadPicture(_)
                | HostRequest::UploadMiniature(_) => return None,
                HostRequest::OpenFile => "openFile",
                HostRequest::SaveFile { name, bytes } => {
                    out.name = name;
                    out.bytes = bytes;
                    "saveFile"
                }
                HostRequest::OpenUrl(url) => {
                    out.url = url;
                    "openUrl"
                }
                HostRequest::Fullscreen(on) => {
                    out.on = on;
                    "fullscreen"
                }
                HostRequest::Mute(on) => {
                    out.on = on;
                    "mute"
                }
                HostRequest::Classic(on) => {
                    out.on = on;
                    "classic"
                }
                HostRequest::RetrySoundFont => "retrySoundFont",
                HostRequest::CopyText(text) => {
                    out.text = text;
                    "copyText"
                }
                HostRequest::Quit => "quit",
            }
            .clone_into(&mut out.kind);
            Some(out)
        }
    }
}

/// One accessibility update as JSON for the DOM mirror:
/// `{"root": id or null, "focus": id, "nodes": [node, …]}`. Ids are decimal strings (a
/// `u64` does not fit in a JS number). A node: `id`, `role` (an ARIA role), `name`,
/// `description`, `value`, `num` (`[value, min, max, step]`), `bounds` (`[x, y, width,
/// height]` in CSS pixels), `children`, `actions`, `disabled`, `selected`, `toggled`,
/// `live`, `modal`, `hidden`. Absent values are `null`.
fn tree_json(update: &TreeUpdate, dpr: f64) -> String {
    let mut json = String::from("{\"root\":");
    match &update.tree {
        Some(tree) => json_id(&mut json, tree.root),
        None => json.push_str("null"),
    }
    json.push_str(",\"focus\":");
    json_id(&mut json, update.focus);
    json.push_str(",\"nodes\":[");
    for (index, (id, node)) in update.nodes.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        node_json(&mut json, *id, node, dpr);
    }
    json.push_str("]}");
    json
}

fn node_json(json: &mut String, id: NodeId, node: &Node, dpr: f64) {
    json.push_str("{\"id\":");
    json_id(json, id);
    let _ = write!(json, ",\"role\":\"{}\"", aria_role(node.role()));
    for (key, value) in [
        ("name", node.label()),
        ("description", node.description()),
        ("value", node.value()),
    ] {
        let _ = write!(json, ",\"{key}\":");
        json_text(json, value);
    }
    json.push_str(",\"num\":");
    match node.numeric_value() {
        Some(value) => {
            let numbers = [
                value,
                node.min_numeric_value().unwrap_or(f64::NAN),
                node.max_numeric_value().unwrap_or(f64::NAN),
                node.numeric_value_step().unwrap_or(f64::NAN),
            ];
            json.push('[');
            for (index, number) in numbers.into_iter().enumerate() {
                if index > 0 {
                    json.push(',');
                }
                json_number(json, number);
            }
            json.push(']');
        }
        None => json.push_str("null"),
    }
    json.push_str(",\"bounds\":");
    match node.bounds() {
        Some(rect) => {
            json.push('[');
            for (index, number) in [rect.x0, rect.y0, rect.x1 - rect.x0, rect.y1 - rect.y0]
                .into_iter()
                .enumerate()
            {
                if index > 0 {
                    json.push(',');
                }
                json_number(json, number / dpr);
            }
            json.push(']');
        }
        None => json.push_str("null"),
    }
    json.push_str(",\"children\":[");
    for (index, child) in node.children().iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json_id(json, *child);
    }
    json.push_str("],\"actions\":[");
    let actions = [
        (Action::Click, "click"),
        (Action::Focus, "focus"),
        (Action::Increment, "increment"),
        (Action::Decrement, "decrement"),
        (Action::SetValue, "setValue"),
        (Action::ScrollUp, "scrollUp"),
        (Action::ScrollDown, "scrollDown"),
    ];
    let mut first = true;
    for (action, name) in actions {
        if node.supports_action(action) {
            if !first {
                json.push(',');
            }
            first = false;
            let _ = write!(json, "\"{name}\"");
        }
    }
    let toggled = match node.toggled() {
        Some(Toggled::True) => "true",
        Some(Toggled::False) => "false",
        Some(Toggled::Mixed) => "\"mixed\"",
        None => "null",
    };
    let selected = match node.is_selected() {
        Some(true) => "true",
        Some(false) => "false",
        None => "null",
    };
    let live = match node.live() {
        Some(Live::Polite) => "\"polite\"",
        Some(Live::Assertive) => "\"assertive\"",
        Some(Live::Off) | None => "null",
    };
    let _ = write!(
        json,
        "],\"disabled\":{},\"selected\":{selected},\"toggled\":{toggled},\"live\":{live},\
         \"modal\":{},\"hidden\":{}}}",
        node.is_disabled(),
        node.is_modal(),
        node.is_hidden()
    );
}

fn json_id(json: &mut String, id: NodeId) {
    let _ = write!(json, "\"{}\"", id.0);
}

fn json_number(json: &mut String, number: f64) {
    if number.is_finite() {
        let _ = write!(json, "{number}");
    } else {
        json.push_str("null");
    }
}

fn json_text(json: &mut String, text: Option<&str>) {
    let Some(text) = text else {
        json.push_str("null");
        return;
    };
    json.push('"');
    for character in text.chars() {
        match character {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '\n' => json.push_str("\\n"),
            character if u32::from(character) < 0x20 => {
                let _ = write!(json, "\\u{:04x}", u32::from(character));
            }
            character => json.push(character),
        }
    }
    json.push('"');
}

/// The ARIA role of an AccessKit role of the UI (`da_ui_model::a11y::A11yRole`).
const fn aria_role(role: Role) -> &'static str {
    match role {
        Role::Button => "button",
        Role::Link => "link",
        Role::Switch => "switch",
        Role::CheckBox => "checkbox",
        Role::RadioButton => "radio",
        Role::RadioGroup => "radiogroup",
        Role::Slider => "slider",
        Role::TabList => "tablist",
        Role::Tab => "tab",
        Role::TabPanel => "tabpanel",
        Role::Dialog => "dialog",
        Role::AlertDialog => "alertdialog",
        Role::List => "list",
        Role::ListItem => "listitem",
        Role::Heading => "heading",
        Role::Image => "img",
        Role::Status => "status",
        Role::Label => "note",
        _ => "group",
    }
}

#[cfg(test)]
mod tests {
    use da_ui_model::WidgetId;
    use da_ui_model::a11y::{A11yNode, A11yRole, A11yTree};

    use super::tree_json;

    #[test]
    fn the_mirror_json_has_roles_names_and_css_bounds() {
        let root = A11yNode::new(WidgetId(1), A11yRole::Window)
            .with_child(A11yNode::new(WidgetId(2), A11yRole::Button).with_name("Say \"hi\""));
        let update = A11yTree::new().full_update(&root, None).unwrap();
        let json = tree_json(&update, 2.0);
        assert!(json.starts_with("{\"root\":\"1\",\"focus\":\"1\",\"nodes\":["));
        assert!(json.contains("\"id\":\"2\",\"role\":\"button\",\"name\":\"Say \\\"hi\\\"\""));
        assert!(json.contains("\"children\":[\"2\"]"));
    }
}
