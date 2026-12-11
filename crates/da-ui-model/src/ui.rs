//! The UI for a host (plan section 2.4): one [`Ui`] keeps the state of the game screen. The
//! host gives it the viewport, the input events and a call for each display frame.
//!
//! The steps of a host:
//! 1. [`Ui::new`] with the [`Platform`] and the [`HudPainter`] of the renderer (text widths
//!    and input symbols).
//! 2. [`Ui::set_viewport`] at the start and at each change of size, DPR or safe area.
//! 3. [`Ui::event`] for each input event, with the time of the front-end clock.
//! 4. [`Ui::frame`] once for each display frame. It runs the game ticks
//!    (`Play::advance_to`) and counts the frame (`Play::count_frame`): the host must not
//!    call them too. When [`FrameOut::scene`] is `None`, nothing changed: draw nothing and
//!    present nothing. Else draw the scene in the areas of [`FrameOut::damage`], scaled by
//!    [`FrameOut::scale`] (1 except after "Continue with smaller tiles").
//! 5. Game picture: when [`FrameOut::requests`] has [`HostRequest::UploadGamePicture`], get
//!    the picture with [`Ui::game_picture`], make the play-area canvas of
//!    [`Ui::play_canvas`] from it (the fog ring, `da_ui_rendering::fog::FogRenderer`) and
//!    give it to the renderer as the texture [`GamePicture::texture`] before the draw. The
//!    scene shows it with one `Image` of that texture.
//! 6. Set the cursor to [`FrameOut::cursor`]. Give [`FrameOut::a11y`] to the accessibility
//!    adapter (or the DOM mirror on the web); [`Ui::a11y_full_tree`] answers the first
//!    request of the adapter. Actions of the adapter come back as
//!    [`InputEvent::A11yAction`] or through [`Ui::a11y_action`].
//!
//! Input order (plan section 6.3): the screen stack first (see the `modal` module), then the
//! HUD hit regions, then the play area, then the game bindings of `Play`. The dialogs open
//! over the HUD; open one with [`Ui::open_dialog`], and give the file of
//! [`HostRequest::OpenFile`] to [`Ui::open_file`]. The journal, the map and Options are not
//! ported yet (answer 58): their buttons and their actions do nothing.

mod modal;
mod pointer;
mod state;
#[cfg(test)]
mod tests;

use std::time::Duration;

use accesskit::{ActionRequest, TreeUpdate};
use da_frontend::{Play, UiAction, UiContext, UiMode};
use da_input::{Change, Device, KeyCode, Transition, w3c_key};

use crate::a11y::{A11yAction, A11yNode, A11yRole, A11yTree, ScrollDirection};
use crate::fog::PlayCanvas;
use crate::hit::{HitMap, Hover};
use crate::hud::{self, HudOut, HudPainter, HudState, HudTarget};
use crate::input::detect::{InputKind, InputTracker};
use crate::input::gamepad_ids::{PadFamily, gamepad_family};
use crate::input::key_style::{KeyStyle, key_style};
use crate::input::to_core::CoreInput;
use crate::input::{InputEvent, Mods};
use crate::layout::{Layout, Viewport, WindowLayout, window_layout};
use crate::screens::{KeyRoute, ScreenId, ScreenKey, ScreenStack};
use crate::{Damage, PointF, Scene, TextureId, WidgetId};

use pointer::Pointers;

/// The device of the presses that the UI makes for a button (bubble Continue and Close,
/// Attack from the accessibility layer). The web host uses `Device::program(0)`.
const BUTTON_DEVICE: Device = Device::program(3);

/// The scroll of the inventory for one wheel line, in CSS px.
const WHEEL_LINE: f32 = 40.0;

/// How long the name of an icon tile shows after a click (`TOOLTIP_MS`).
const TOOLTIP_TIME: Duration = Duration::from_millis(1500);

/// The system that the host runs on. It gives the key style of the prompts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Platform {
    /// A browser. `name` is `navigator.userAgentData.platform` or `navigator.platform`
    /// (see [`key_style`]).
    Web {
        name: String,
    },
    MacOs,
    Ios,
    TvOs,
    Windows,
    Linux,
    SteamDeck,
}

impl Platform {
    /// The key style of the prompts (answer 24): macOS symbols on Apple systems and in
    /// browsers on macOS.
    #[must_use]
    pub fn key_style(&self) -> KeyStyle {
        match self {
            Self::Web { name } => key_style(name),
            Self::MacOs | Self::Ios | Self::TvOs => KeyStyle::MacSymbols,
            Self::Windows | Self::Linux | Self::SteamDeck => KeyStyle::Names,
        }
    }

    /// The symbols of the gamepad with the id `pad_id` (empty: no gamepad yet). With no
    /// gamepad id, a Steam Deck shows its own buttons (A8): its controls are the first input.
    #[must_use]
    pub fn pad_family(&self, pad_id: &str) -> PadFamily {
        if pad_id.is_empty() && *self == Self::SteamDeck {
            PadFamily::SteamDeck
        } else {
            gamepad_family(pad_id)
        }
    }

    /// Whether the program can end itself. A page cannot, so the web shows no Quit
    /// control (A21): the menu key Ctrl+L, which asks to quit, does nothing there.
    #[must_use]
    pub const fn can_quit(&self) -> bool {
        !matches!(self, Self::Web { .. })
    }

    /// The input that the prompts show before the first event.
    const fn first_input(&self) -> InputKind {
        match self {
            Self::Ios => InputKind::Touch,
            Self::TvOs | Self::SteamDeck => InputKind::Gamepad,
            Self::Web { .. } | Self::MacOs | Self::Windows | Self::Linux => InputKind::Keyboard,
        }
    }
}

/// The shape of the pointer that the host shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cursor {
    #[default]
    Arrow,
    /// Over an element that does something on a press.
    Hand,
    /// The game hides the cursor (`Play::hides_cursor`).
    Hidden,
}

/// A request of the UI to the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostRequest {
    /// The game picture or the play-area canvas changed: get the picture with
    /// [`Ui::game_picture`] and upload it as the texture of [`GamePicture::texture`].
    UploadGamePicture,
    /// The set of item tiles that the HUD shows changed: get the atlas with
    /// [`Ui::tile_atlas`] and upload it as the texture [`TextureId::Tiles`].
    UploadTiles,
    /// A help page shows the help picture `n` for the first time: get it with
    /// [`Ui::help_picture`] and upload it as the texture of [`GamePicture::texture`].
    UploadPicture(u16),
    /// [`Play::muted`] changed (the sound button, or the profile at the start). The output
    /// of [`Play`] is already silent; the host may also pause its own output.
    Mute(bool),
    /// The map shows the zone picture of `zone` for the first time: get it with
    /// [`Ui::map_miniature`] and upload it as the texture of [`GamePicture::texture`].
    UploadMiniature(u16),
    /// Change to the classic window of the host (`true`) or back (Options, Debug tab).
    Classic(bool),
    /// The player chose another synthesizer: after a failed load, the host may load the
    /// SoundFont again.
    RetrySoundFont,
    /// Open a saved game file: the host shows its file box for `*.wld` and gives the bytes
    /// to [`Ui::open_file`].
    OpenFile,
    /// Save `bytes` (a saved game, `*.wld`) in a file with the name `name`.
    SaveFile { name: String, bytes: Vec<u8> },
    /// Not sent yet.
    OpenUrl(String),
    /// Go into (`true`) or out of the full screen. Not sent yet.
    Fullscreen(bool),
    /// "Salir" of the game: the host ends the program (a page cannot).
    Quit,
}

/// What the host does after a frame.
#[derive(Clone, Debug)]
pub struct FrameOut {
    /// The scene to draw, or `None` when nothing changed: draw nothing, present nothing.
    pub scene: Option<Scene>,
    /// The areas of the scene that changed since the last scene. Full for the first scene
    /// and after a viewport change. Empty when `scene` is `None`.
    pub damage: Damage,
    /// The host draws the scene scaled by this. 1, or less than 1 after "Continue with
    /// smaller tiles" (the scene is then larger than the surface).
    pub scale: f64,
    pub cursor: Cursor,
    pub requests: Vec<HostRequest>,
    /// The changes of the accessibility tree, or `None` when it did not change.
    pub a11y: Option<TreeUpdate>,
}

/// Pixels of a texture for the renderer (the game picture or the tile atlas): straight
/// RGBA8, `width × height` pixels. For the game picture: the play
/// area of the core (9 × 9 tiles of 32 pixels) without the text bubble of the original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GamePicture {
    /// The texture id of these pixels in the scene.
    pub texture: TextureId,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The state of the UI of the game screen.
pub struct Ui {
    platform: Platform,
    painter: Box<dyn HudPainter>,
    viewport: Option<Viewport>,
    window: Option<WindowLayout>,
    /// The player chose "Continue with smaller tiles".
    continue_smaller: bool,
    tracker: InputTracker,
    core_input: CoreInput,
    stack: ScreenStack,
    modal: modal::Modal,
    pointers: Pointers,
    hits: HitMap,
    hover: Hover,
    focus: Option<WidgetId>,
    a11y: A11yTree,
    /// The last scene, and the state, layout and screens that made it.
    previous: Option<(Scene, HudState, Layout, modal::ScreensView)>,
    /// The root of the last accessibility tree.
    last_root: Option<A11yNode>,
    /// The number of the game picture; it grows at each change.
    game_frame: u64,
    /// The host must upload the game picture at the next frame.
    upload: bool,
    /// The mute that the host knows: it starts unmuted, and each change of
    /// [`Play::muted`] gives [`HostRequest::Mute`].
    host_muted: bool,
    requests: Vec<HostRequest>,
    inventory_scroll: f32,
    /// The item whose name shows, and the end of the show.
    tooltip: Option<(usize, Duration)>,
    /// The tiles in the atlas that the host has.
    atlas_tiles: Vec<u16>,
}

impl Ui {
    #[must_use]
    pub fn new(platform: Platform, painter: Box<dyn HudPainter>) -> Self {
        let first = platform.first_input();
        Self {
            platform,
            painter,
            viewport: None,
            window: None,
            continue_smaller: false,
            tracker: InputTracker::new(first),
            core_input: CoreInput::default(),
            stack: ScreenStack::new(),
            modal: modal::Modal::default(),
            pointers: Pointers::default(),
            hits: HitMap::new(),
            hover: Hover::default(),
            focus: None,
            a11y: A11yTree::new(),
            previous: None,
            last_root: None,
            game_frame: 0,
            upload: true,
            host_muted: false,
            requests: Vec::new(),
            inventory_scroll: 0.0,
            tooltip: None,
            atlas_tiles: Vec::new(),
        }
    }

    #[must_use]
    pub const fn platform(&self) -> &Platform {
        &self.platform
    }

    /// Sets the size, DPR and safe area. `viewport.touch` is ignored: the UI sets it from
    /// the input that the player uses. The next frame gives a full scene.
    pub fn set_viewport(&mut self, viewport: Viewport) {
        self.viewport = Some(viewport);
        self.lay_out();
    }

    /// The layout that shows now, or `None` before the first viewport.
    #[must_use]
    pub fn layout(&self) -> Option<&Layout> {
        self.window.as_ref().map(|window| &window.layout)
    }

    /// The input that the prompts show now (the last used device).
    #[must_use]
    pub const fn input(&self) -> InputKind {
        self.tracker.kind()
    }

    /// The canvas of the play area (the game picture with its fog ring) of the current
    /// layout, or `None` when the layout has no play area.
    #[must_use]
    pub fn play_canvas(&self) -> Option<PlayCanvas> {
        self.layout().and_then(PlayCanvas::from_layout)
    }

    /// Gives one input event to the UI at `time` of the front-end clock.
    pub fn event(&mut self, play: &mut Play, event: InputEvent, time: Duration) {
        modern(play);
        let dpr = self.dpr();
        #[expect(clippy::cast_possible_truncation, reason = "a DPR is small")]
        if self.tracker.observe(&event, dpr as f32) {
            self.lay_out();
        }
        match event {
            InputEvent::Key {
                code,
                key,
                down,
                repeat,
                mods,
            } => self.key(play, &code, &key, down, repeat, mods, time),
            InputEvent::Pointer { .. } => {
                let scale = self.scale();
                let view = self.view_rect();
                if let Some(sample) =
                    crate::input::to_core::PointerSample::of(&event, time).map(|mut sample| {
                        #[expect(clippy::cast_possible_truncation, reason = "a scale is small")]
                        let scale = scale as f32;
                        sample.x /= scale;
                        sample.y /= scale;
                        sample
                    })
                {
                    let point = PointF {
                        x: sample.x,
                        y: sample.y,
                    };
                    let ends = matches!(
                        sample.phase,
                        crate::input::PointerPhase::Up | crate::input::PointerPhase::Cancel
                    );
                    if !self.stack.screens().is_empty() {
                        self.screen_pointer(play, sample, time);
                        self.hover_at(sample.kind.hovers().then_some(point));
                        if !ends {
                            return;
                        }
                    }
                    let mut out = pointer::Ctx {
                        play,
                        core_input: &mut self.core_input,
                        hits: &self.hits,
                        view,
                        dpr,
                    };
                    let action = self.pointers.event(&mut out, sample);
                    self.hover_at(sample.kind.hovers().then_some(PointF {
                        x: sample.x,
                        y: sample.y,
                    }));
                    if matches!(sample.phase, crate::input::PointerPhase::Leave) {
                        self.hover_at(None);
                    }
                    if let Some(target) = action {
                        self.activate(play, target, time);
                    }
                }
            }
            InputEvent::Wheel { x, y, dy, unit, .. } => {
                let scale = self.scale_f32();
                let lines = match unit {
                    crate::input::WheelUnit::Lines => dy,
                    crate::input::WheelUnit::Pixels => dy / WHEEL_LINE / self.dpr_f32(),
                };
                let point = PointF {
                    x: x / scale,
                    y: y / scale,
                };
                if !self.screen_wheel(play, point, dy, unit, time) {
                    self.wheel(play, point, lines, time);
                }
            }
            InputEvent::Gamepad {
                index,
                ref buttons,
                ref axes,
                ..
            } => {
                let poll = self.core_input.poll_gamepad(index, buttons, axes, time);
                let poll = self.screen_pad(play, poll, buttons, axes, time);
                self.core_input.gamepad_to_core(play, &poll);
            }
            InputEvent::GamepadRemoved { .. } | InputEvent::Focus { .. } => {
                if matches!(event, InputEvent::Focus { active: false }) {
                    self.pointers.release_all(play, time);
                }
                self.core_input.to_core(play, &event, time);
            }
            InputEvent::A11yAction(request) => {
                if let Some(action) = A11yAction::from_request(&request) {
                    self.a11y_do(play, action, time);
                }
            }
        }
    }

    /// An action of the accessibility adapter: the same as
    /// `event(play, InputEvent::A11yAction(request), time)`.
    pub fn a11y_action(&mut self, play: &mut Play, request: ActionRequest, time: Duration) {
        self.event(play, InputEvent::A11yAction(request), time);
    }

    /// Runs the game to `time` and makes the frame.
    pub fn frame(&mut self, play: &mut Play, time: Duration) -> FrameOut {
        modern(play);
        play.count_frame(time);
        self.core_input.play_area.tick(play, time);
        if play.advance_to(time) {
            self.game_frame += 1;
            self.upload = true;
        }
        self.follow_screens(play, time);
        if self.tooltip.is_some_and(|(_, end)| time >= end) {
            self.tooltip = None;
        }
        let mut requests = std::mem::take(&mut self.requests);
        if self.upload && self.window.is_some() {
            self.upload = false;
            requests.push(HostRequest::UploadGamePicture);
        }
        let cursor = self.cursor(play);
        let scale = self.scale();
        let Some(window) = self.window.clone() else {
            return FrameOut {
                scene: None,
                damage: Damage::default(),
                scale,
                cursor,
                requests,
                a11y: None,
            };
        };
        let mut state = state::hud_state(play, self);
        state.game_frame = self.game_frame;
        let screens = self.screens_view(play);
        let unchanged =
            self.previous
                .as_ref()
                .is_some_and(|(_, old_state, old_layout, old_screens)| {
                    *old_state == state && *old_layout == window.layout && *old_screens == screens
                });
        if unchanged {
            return FrameOut {
                scene: None,
                damage: Damage::default(),
                scale,
                cursor,
                requests,
                a11y: None,
            };
        }
        let out = if window.too_small {
            hud::build_too_small(&window.layout.viewport, self.painter.as_ref())
        } else {
            let mut out = hud::build(&state, &window.layout, self.painter.as_ref());
            self.build_screens(&mut out, play, &window.layout, &state);
            out
        };
        // The tiles and pictures of this scene, before its draw.
        let mut tiles = atlas_tiles(&state);
        tiles.extend(&self.modal.screen_tiles);
        tiles.sort_unstable();
        tiles.dedup();
        if tiles != self.atlas_tiles {
            self.atlas_tiles = tiles;
            requests.push(HostRequest::UploadTiles);
        }
        requests.append(&mut self.requests);
        let a11y = self.a11y_update(&out, &window.layout);
        self.hits = HitMap::new();
        for &region in &out.hits {
            self.hits.push(region);
        }
        let (width, height) = device_size(&window.layout.viewport);
        let scene = Scene {
            width,
            height,
            parts: out.parts,
        };
        let damage = match &self.previous {
            Some((old, ..)) => scene.damage_since(old),
            None => Damage::full(width, height),
        };
        self.previous = Some((scene.clone(), state, window.layout, screens));
        FrameOut {
            scene: Some(scene),
            damage,
            scale,
            cursor,
            requests,
            a11y,
        }
    }

    /// The full accessibility tree, for the first update of an adapter
    /// (`ActivationHandler::request_initial_tree`). `None` before the first scene.
    pub fn a11y_full_tree(&mut self) -> Option<TreeUpdate> {
        let root = self.last_root.as_ref()?;
        let focus = self.focus.filter(|&id| contains(root, id));
        self.a11y.full_update(root, focus).ok()
    }

    /// The current game picture. `None` when the game data lacks a tile.
    #[must_use]
    pub fn game_picture(&self, play: &Play) -> Option<GamePicture> {
        let picture = play.play_area(false).ok()?;
        Some(GamePicture {
            texture: TextureId::GameView {
                frame: self.game_frame,
            },
            width: u32::try_from(picture.width).ok()?,
            height: u32::try_from(picture.height).ok()?,
            rgba: picture.rgba,
        })
    }

    /// The atlas of the item tiles for [`TextureId::Tiles`]: 32 × 32 tiles,
    /// [`hud::TILES_PER_ROW`] in each row, at [`hud::tile_source`]. Only the tiles that the
    /// HUD shows now have pixels; the rest is transparent. `None` before the first frame.
    #[must_use]
    pub fn tile_atlas(&self, play: &Play) -> Option<GamePicture> {
        let last = *self.atlas_tiles.iter().max()?;
        let width = hud::TILES_PER_ROW * crate::layout::GAME_TILE;
        let height = (u32::from(last) / hud::TILES_PER_ROW + 1) * crate::layout::GAME_TILE;
        let row_bytes = width as usize * 4;
        let mut rgba = vec![0; row_bytes * height as usize];
        for &tile in &self.atlas_tiles {
            let Ok(picture) = play.item_picture(tile) else {
                continue;
            };
            let at = hud::tile_source(tile);
            let (x, y) = (at.x.unsigned_abs() as usize, at.y.unsigned_abs() as usize);
            let tile_row = picture.width * 4;
            for (row, line) in picture.rgba.chunks_exact(tile_row).enumerate() {
                let start = (y + row) * row_bytes + x * 4;
                rgba[start..start + tile_row].copy_from_slice(line);
            }
        }
        Some(GamePicture {
            texture: TextureId::Tiles,
            width,
            height,
            rgba,
        })
    }

    fn lay_out(&mut self) {
        let Some(viewport) = self.viewport else {
            return;
        };
        let touch = self.tracker.kind() == InputKind::Touch;
        let window = window_layout(viewport.with_touch(touch), self.continue_smaller);
        if self.window.as_ref() != Some(&window) {
            self.window = Some(window);
            self.upload = true;
            self.pointers.forget();
        }
    }

    fn dpr(&self) -> f64 {
        self.layout().map_or(1.0, |layout| layout.viewport.dpr)
    }

    #[expect(clippy::cast_possible_truncation, reason = "a DPR is small")]
    fn dpr_f32(&self) -> f32 {
        self.dpr() as f32
    }

    fn scale(&self) -> f64 {
        self.window.as_ref().map_or(1.0, |window| window.scale)
    }

    #[expect(clippy::cast_possible_truncation, reason = "a scale is small")]
    fn scale_f32(&self) -> f32 {
        self.scale() as f32
    }

    /// The clear view in device px, or `None` without a play area.
    fn view_rect(&self) -> Option<crate::IntRect> {
        let layout = self.layout()?;
        if !layout.is_supported() || self.window.as_ref().is_some_and(|w| w.too_small) {
            return None;
        }
        Some(layout.rects.view?.to_device(layout.viewport.dpr))
    }

    fn hover_at(&mut self, point: Option<PointF>) {
        self.hover.update(&self.hits, point);
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of one key event and the core"
    )]
    fn key(
        &mut self,
        play: &mut Play,
        code: &str,
        key: &str,
        down: bool,
        repeat: bool,
        mods: Mods,
        time: Duration,
    ) {
        let (key_code, _) = w3c_key(code, key);
        let screen_key = ScreenKey {
            code: key_code,
            down,
            repeat,
            modifiers: da_frontend::KeyModifiers {
                ctrl: mods.ctrl,
                shift: mods.shift,
            },
        };
        if self.screen_key(play, screen_key, time) {
            return;
        }
        if down {
            if self.stack.top().is_some() {
                let route = self.stack.key_down(play, time, &screen_key, |_, _| false);
                if route != KeyRoute::Game {
                    return;
                }
            }
        } else if let Some(key_code) = key_code {
            let screen_used = self.release_screen_key(key_code);
            if self.stack.key_up(key_code) || screen_used {
                return;
            }
        }
        if down && mods.ctrl && key_code == Some(KeyCode::KeyL) && !self.platform.can_quit() {
            return;
        }
        self.core_input.key(play, code, key, down, time);
    }

    fn wheel(&mut self, play: &mut Play, point: PointF, lines: f32, time: Duration) {
        match self.hits.hit_test(point).and_then(hud::target) {
            Some(HudTarget::Item(_)) => self.scroll_inventory(lines * WHEEL_LINE),
            Some(HudTarget::BubbleContinue) if lines != 0.0 => {
                let action = if lines < 0.0 {
                    UiAction::ScrollUp
                } else {
                    UiAction::ScrollDown
                };
                press(play, action, time);
            }
            _ => {
                let inventory = self.hits.region(hud::widget_id::INVENTORY).map(|r| r.shape);
                if inventory.is_some_and(|shape| shape.contains(point)) {
                    self.scroll_inventory(lines * WHEEL_LINE);
                }
            }
        }
    }

    fn scroll_inventory(&mut self, delta: f32) {
        self.inventory_scroll = (self.inventory_scroll + delta).max(0.0);
    }

    /// A click on a HUD element (pointer or accessibility layer).
    fn activate(&mut self, play: &mut Play, target: HudTarget, time: Duration) {
        match target {
            HudTarget::Item(index) => {
                play.select_item(index);
                self.tooltip = Some((index, time + TOOLTIP_TIME));
            }
            HudTarget::Sound => {
                play.set_muted(!play.muted());
            }
            HudTarget::BubbleContinue => press(play, UiAction::Interact, time),
            HudTarget::BubbleClose => press(play, UiAction::CloseDialog, time),
            HudTarget::Attack => {
                let action = if play.ui_context() == UiContext::Text {
                    UiAction::Interact
                } else {
                    UiAction::Attack
                };
                press(play, action, time);
            }
            HudTarget::ContinueSmaller => {
                self.continue_smaller = true;
                self.lay_out();
            }
            HudTarget::Options => self.open_screen(play, ScreenId::Options, time),
            HudTarget::MapButton => self.open_map(play, time),
            HudTarget::JournalButton => self.open_screen(play, ScreenId::Journal, time),
            HudTarget::View | HudTarget::Weapon | HudTarget::WalkPad | HudTarget::Volume(_) => {}
        }
    }

    fn a11y_do(&mut self, play: &mut Play, action: A11yAction, time: Duration) {
        if self.page_a11y(play, &action, time) {
            return;
        }
        match action {
            A11yAction::Activate(id) => {
                if self.press_screen(play, id, time) {
                    return;
                }
                if let Some(target) = hud::target(id) {
                    self.activate(play, target, time);
                }
            }
            A11yAction::Focus(id) => self.focus = Some(id),
            A11yAction::Increment(id) | A11yAction::Decrement(id) => {
                if let Some(HudTarget::Volume(index)) = hud::target(id) {
                    let step = if matches!(action, A11yAction::Increment(_)) {
                        5
                    } else {
                        -5
                    };
                    pointer::change_volume(play, index, step);
                }
            }
            A11yAction::SetValue { id, value } => {
                if let Some(HudTarget::Volume(index)) = hud::target(id) {
                    pointer::set_volume(play, index, value);
                }
            }
            A11yAction::Scroll { id, direction, .. } => {
                let down = matches!(direction, ScrollDirection::Down | ScrollDirection::Right);
                match hud::target(id) {
                    Some(HudTarget::BubbleContinue) => {
                        let action = if down {
                            UiAction::ScrollDown
                        } else {
                            UiAction::ScrollUp
                        };
                        press(play, action, time);
                    }
                    _ if id == hud::widget_id::INVENTORY => {
                        self.scroll_inventory(if down { WHEEL_LINE } else { -WHEEL_LINE });
                    }
                    _ => {}
                }
            }
            A11yAction::ScrollIntoView(_) => {}
        }
    }

    fn a11y_update(&mut self, out: &HudOut, layout: &Layout) -> Option<TreeUpdate> {
        let root = root_node(out, layout);
        if self.focus.is_some_and(|id| !contains(&root, id)) {
            self.focus = None;
        }
        let update = self.a11y.update(&root, self.focus).ok().flatten();
        self.last_root = Some(root);
        update
    }

    fn cursor(&self, play: &Play) -> Cursor {
        if play.hides_cursor() {
            return Cursor::Hidden;
        }
        if !self.stack.screens().is_empty() {
            return if self.hovers_screen_control() {
                Cursor::Hand
            } else {
                Cursor::Arrow
            };
        }
        let map_available = play.has_map();
        match self.hover.current().and_then(hud::target) {
            Some(HudTarget::View | HudTarget::Weapon) | None => Cursor::Arrow,
            Some(HudTarget::MapButton) if !map_available => Cursor::Arrow,
            Some(_) => Cursor::Hand,
        }
    }
}

/// The UI of this crate is the modern UI of the core.
fn modern(play: &mut Play) {
    if play.ui_mode() != UiMode::Modern {
        play.set_ui_mode(UiMode::Modern);
    }
}

/// Starts and ends `action` at once, as a button of the UI.
fn press(play: &mut Play, action: UiAction, time: Duration) {
    for change in [Change::Down, Change::Up] {
        play.input(Transition {
            device: BUTTON_DEVICE,
            action: action.play_action(),
            change,
            time,
        });
    }
}

fn device_size(viewport: &Viewport) -> (u32, u32) {
    let size = |points: f64| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a screen size is small and not negative"
        )]
        let px = (points * viewport.dpr).round().max(0.0) as u32;
        px
    };
    (size(viewport.width), size(viewport.height))
}

/// The root of the accessibility tree: the window, with the HUD nodes.
fn root_node(out: &HudOut, layout: &Layout) -> A11yNode {
    let (width, height) = device_size(&layout.viewport);
    let mut root = A11yNode::new(WidgetId::ROOT, A11yRole::Window)
        .with_name("Desktop Adventures")
        .with_children(out.a11y.iter().cloned());
    root.bounds = Some(crate::IntRect::new(0, 0, width, height));
    root
}

fn contains(node: &A11yNode, id: WidgetId) -> bool {
    node.id == id || node.children.iter().any(|child| contains(child, id))
}

/// The item tiles that the HUD of `state` shows, sorted: the inventory, the weapon and the
/// map tile of the map button.
fn atlas_tiles(state: &HudState) -> Vec<u16> {
    let mut tiles: Vec<u16> = state
        .items
        .iter()
        .chain(&state.weapon)
        .map(|item| item.tile)
        .chain([hud::MAP_TILE])
        .collect();
    tiles.sort_unstable();
    tiles.dedup();
    tiles
}
