//! The part of a host of the Rust UI that is the same on all platforms (web, Apple, SDL3).
//!
//! A host makes one [`UiHost`] and calls it in this order:
//! 1. [`UiHost::new`] with the platform and the clock of the host.
//! 2. A renderer: [`UiHost::use_gpu`] with a GPU renderer and its surface
//!    ([`da_ui_rendering::gpu::surface::connect`]), or [`UiHost::use_cpu`].
//! 3. [`UiHost::set_viewport`] at the start and at each change of size, scale or safe area.
//! 4. [`UiHost::event`] for each input, in device pixels, with the time of the host clock.
//! 5. [`UiHost::frame`] once for each display frame. It runs the game ticks. The GPU path
//!    presents the frame itself. On the CPU path, when it gives `true`, show each rect of
//!    [`UiHost::dirty`] from [`UiHost::cpu_frame`].
//! 6. After each frame: [`UiHost::cursor`], [`UiHost::take_requests`] and
//!    [`UiHost::take_a11y`].
//!
//! A host with a file system gives its saves folder with [`UiHost::set_save_folder`]: then
//! [`UiHost`] serves the requests of the saves itself (see [`save_folder`]).

pub mod game_folders;
pub mod icon;
pub mod save_folder;
pub mod save_worker;
mod second_screen;

use std::rc::Rc;

use accesskit::{ActionRequest, TreeUpdate};
use da_frontend::Play;
use da_ui_model::autosave::{AutosaveFile, Moment};
use da_ui_model::dialogs::NewWorld;
use da_ui_model::input::InputEvent;
use da_ui_model::layout::Viewport;
use da_ui_model::save_name::{NameClock, is_autosave};
use da_ui_model::saves::ChosenSave;
use da_ui_model::skin::Skin;
use da_ui_model::ui::{Cursor, GamePicture, GameRing, HostRequest, Platform, Ui};
use da_ui_model::{IntRect, TextureId};
use da_ui_rendering::fog::FogRenderer;
use da_ui_rendering::gpu::surface::SurfaceOutput;
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{AnyRenderer, CpuRenderer, GpuRenderer, Renderer, Text, Texture};
use game_folders::GameFolders;
use save_worker::Report;

/// The tiles in a row of the GPU tile atlas: 2048 pixels, the texture side that the GPU
/// back end needs at least ([`da_ui_rendering::select::MIN_TEXTURE_SIDE`]).
const TILE_COLUMNS: usize = 64;

/// The first scene of the GPU path (`UiHost::hold_first_scene`).
enum FirstScene {
    /// No scene came yet.
    None,
    /// The scene, while its warm-up runs in steps, the frames that it waited, and whether
    /// the game picture waits for its upload.
    Held(std::sync::Arc<da_ui_model::Scene>, u32, bool),
    /// A scene was drawn.
    Drawn,
}

/// The most frames that the first scene waits for its warm-up and for the surface
/// (`UiHost::hold_first_scene`): 0.6 s at 50 Hz.
const HELD_FRAMES: u32 = 30;

/// The jobs of the thread of the submits that take less than this many ms are fast
/// (`UiHost::surface_ready`).
const FAST_JOB_MS: f64 = 8.0;

/// The time in ms of the warm-up steps in a held frame (`UiHost::hold_first_scene`): those
/// frames draw nothing. 12 frames of one step each left 10 to 13 steps on the Apple TV HD.
const HELD_STEPS_MS: f64 = 4.0;

/// The parts of a frame that [`Timing`] measures, in this order.
pub const TIMING_PARTS: [&str; 5] = ["ui", "fog", "upload", "draw", "present"];

/// The renderer and, on the GPU path, its surface.
enum Output {
    Gpu(AnyRenderer, Box<SurfaceOutput>),
    Cpu(AnyRenderer),
}

impl Output {
    const fn renderer(&mut self) -> &mut AnyRenderer {
        match self {
            Self::Gpu(renderer, _) | Self::Cpu(renderer) => renderer,
        }
    }
}

/// The time in ms of the parts of [`UiHost::frame`] ([`TIMING_PARTS`]), to find what makes a
/// slow device slow.
#[derive(Clone, Copy, Debug, Default)]
pub struct Timing {
    pub frames: u32,
    pub pictures: u32,
    pub scenes: u32,
    pub parts: [f64; 5],
    /// The parts in the last frame only.
    pub last: [f64; 5],
    /// The part of `last` draw time that the warm-up took (`Renderer::warm`).
    pub last_warm: f64,
    /// The part of `last` present time that the surface took to give a texture (a wait for
    /// a free drawable: the display and the GPU are behind, not work of the frame).
    pub last_wait: f64,
    /// With [`UiHost::set_measure_gpu`]: the ms from the submit of the last frame until the
    /// GPU did all of its work.
    pub last_gpu: f64,
}

impl Timing {
    fn add(&mut self, part: usize, ms: f64) {
        self.parts[part] += ms;
        self.last[part] += ms;
    }

    /// The mean time of each part for each frame, and the counts, as one line of text.
    #[must_use]
    pub fn summary(&self) -> String {
        let frames = f64::from(self.frames.max(1));
        let [frame, fog, upload, draw, present] = self.parts.map(|ms| ms / frames);
        format!(
            "rust ms: ui {frame:.1} fog {fog:.1} upload {upload:.1} draw {draw:.1} \
             present {present:.1}; \
             pictures {} scenes {} of {} frames",
            self.pictures, self.scenes, self.frames
        )
    }
}

/// An accessibility update and the device pixels for each host point at that time: divide
/// the bounds of the update by it to get host points.
pub struct A11yUpdate {
    pub update: TreeUpdate,
    pub scale: f64,
}

/// The state of the Rust UI in a host.
pub struct UiHost {
    ui: Ui,
    text: Rc<Text>,
    clock: fn() -> f64,
    output: Option<Output>,
    /// The screen with the copy of the game ([`second_screen`]).
    second: Option<second_screen::SecondScreen>,
    choice: String,
    viewport: Option<Viewport>,
    /// The size of the last scene, in device pixels.
    size: (u32, u32),
    /// The scene shows at this scale ([`da_ui_model::ui::FrameOut::scale`]).
    scale: f64,
    /// The fog ring of the play area; it keeps its masks while the canvas stays.
    fog: Option<FogRenderer>,
    /// The last ring picture, for a new renderer.
    ring: Option<GameRing>,
    /// The rects of the last CPU frame that the host must show.
    dirty: Vec<IntRect>,
    cursor: Cursor,
    requests: Vec<HostRequest>,
    a11y: Vec<A11yUpdate>,
    log: Vec<String>,
    timing: Timing,
    debug: bool,
    measure_gpu: bool,
    measure_passes: bool,
    /// With [`UiHost::set_measure_gpu`]: the passes of the last draw and their GPU ms.
    last_passes: String,
    saves: Option<save_worker::SaveWorker>,
    game_folders: Option<GameFolders>,
    first: FirstScene,
    /// A scene that waits one frame for the level of its new blur
    /// ([`GpuRenderer::prepare_backdrop`]).
    prepared: Option<std::sync::Arc<da_ui_model::Scene>>,
    /// The black frames of the held frames, and how many of the last ones were fast jobs
    /// (`UiHost::surface_ready`).
    blacks: (u32, u32),
    /// The time zone of the host for the dates of the saves (minutes east of UTC).
    utc_offset_minutes: i32,
}

impl UiHost {
    /// A UI for `platform`. `clock` gives the time in ms for the timing of the frames (any
    /// start). `debug` is the debug mode of the build (it goes into each viewport).
    #[must_use]
    pub fn new(platform: Platform, clock: fn() -> f64, debug: bool) -> Self {
        da_i18n::load_later();
        let text = Rc::new(Text::new());
        let ui = Ui::new(platform, Box::new(Painter::new(Rc::clone(&text))));
        Self {
            ui,
            text,
            clock,
            output: None,
            second: None,
            choice: String::new(),
            viewport: None,
            size: (0, 0),
            scale: 1.0,
            fog: None,
            ring: None,
            dirty: Vec::new(),
            cursor: Cursor::Arrow,
            requests: Vec::new(),
            a11y: Vec::new(),
            log: Vec::new(),
            timing: Timing::default(),
            debug,
            measure_gpu: false,
            measure_passes: false,
            last_passes: String::new(),
            saves: None,
            game_folders: None,
            first: FirstScene::None,
            prepared: None,
            blacks: (0, 0),
            utc_offset_minutes: 0,
        }
    }

    /// Debug tool: after each draw, wait for the GPU and measure its time
    /// ([`Timing::last_gpu`]); with `passes`, the GPU time of each of its passes instead
    /// ([`Self::last_passes`]: each pass then goes to the GPU alone, with about 2 ms more on
    /// the Apple TV HD). The waits stop the CPU from working ahead of the GPU, so the frame
    /// rate can fall; use it only to find where the time goes.
    pub const fn set_measure_gpu(&mut self, on: bool, passes: bool) {
        self.measure_gpu = on;
        self.measure_passes = on && passes;
    }

    /// The saves of this host are in `folder`; `utc_offset_minutes` is its time zone. Call
    /// it before the first frame.
    pub fn set_save_folder(&mut self, folder: save_folder::SaveFolder, utc_offset_minutes: i32) {
        match save_worker::SaveWorker::start(folder) {
            Ok(worker) => self.saves = Some(worker),
            Err(error) => self.log.push(format!("saves: {error}")),
        }
        self.utc_offset_minutes = utc_offset_minutes;
        self.ui.set_name_clock(NameClock {
            now_ms: save_folder::now_ms,
            utc_offset_minutes,
        });
    }

    /// The saves folder of [`Self::set_save_folder`].
    #[must_use]
    pub fn save_folder(&self) -> Option<&save_folder::SaveFolder> {
        self.saves.as_ref().map(save_worker::SaveWorker::folder)
    }

    /// Starts the game of the program, with autosaves: with `goes_on`, the newest autosave of
    /// this game in the saves folder goes on. Else, or with none, a new world starts, as in
    /// the original.
    pub fn start_game(&mut self, play: &mut Play, goes_on: bool, time: std::time::Duration) {
        let fits = |bytes: &[u8]| {
            play.is_world_of_this_game(bytes) && play.world_file_summary(bytes).is_some()
        };
        let newest = self
            .save_folder()
            .filter(|_| goes_on)
            .and_then(|folder| folder.newest_autosave(fits));
        self.ui.turn_on_autosave();
        if let Some((file, bytes)) = newest {
            self.continue_game(play, file, &bytes, time);
        } else if let Err(error) = play.start_world() {
            self.log.push(format!("no new world: {error}"));
        }
    }

    /// Starts a new world that the player chose in the other game ([`HostRequest::PlayGame`]).
    pub fn start_chosen_world(
        &mut self,
        play: &mut Play,
        world: NewWorld,
        time: std::time::Duration,
    ) {
        self.ui.turn_on_autosave();
        play.set_world_size(world.size);
        match world.seed {
            Some(seed) => play.new_world_from_seed_command(seed, time),
            None => play.new_world_command(time),
        }
    }

    /// Opens a save that the player chose in the other game ([`HostRequest::PlaySave`]).
    pub fn start_chosen_save(
        &mut self,
        play: &mut Play,
        save: ChosenSave,
        time: std::time::Duration,
    ) {
        if is_autosave(&save.name) {
            let file = AutosaveFile {
                name: save.name,
                modified_ms: Some(save.modified_ms),
            };
            self.continue_game(play, file, &save.bytes, time);
        } else {
            self.ui.turn_on_autosave();
            self.open_file(play, &save.bytes, time);
        }
    }

    /// The folders of the game files: Open then reads the saves of the game that is not in play.
    pub fn set_game_folders(&mut self, folders: GameFolders) {
        self.game_folders = Some(folders);
    }

    /// The game goes on from the autosave `file`.
    pub fn continue_game(
        &mut self,
        play: &mut Play,
        file: AutosaveFile,
        bytes: &[u8],
        time: std::time::Duration,
    ) {
        self.ui.turn_on_autosave();
        self.ui.continue_game(play, file, bytes, time);
    }

    /// Writes the autosave now, before the program ends or the system can stop it. With a
    /// saves folder, the file is there at the return; else serve the requests.
    pub fn leave(&mut self, play: &mut Play, time: std::time::Duration) {
        self.autosave(play, Moment::Leave, time);
        let Some(saves) = &self.saves else {
            return;
        };
        saves.wait();
        if self.take_reports() {
            self.autosave(play, Moment::Leave, time);
            if let Some(saves) = &self.saves {
                saves.wait();
            }
        }
    }

    fn autosave(&mut self, play: &mut Play, moment: Moment, time: std::time::Duration) {
        for request in self.ui.autosave(play, moment, time) {
            if let Some(request) = self.serve_save(request) {
                self.requests.push(request);
            }
        }
    }

    /// Reads the saves folder again (another program changed it).
    pub fn reload_saves(&mut self) {
        if let Some(saves) = &self.saves {
            saves.list();
        }
    }

    /// Serves a request of the saves with the saves folder; gives back the other requests,
    /// and all when the host has no folder.
    fn serve_save(&mut self, request: HostRequest) -> Option<HostRequest> {
        if let HostRequest::UploadSavePicture(id) = request {
            if let Some(output) = self.output.as_mut() {
                upload(output, self.ui.save_picture(id));
            }
            return None;
        }
        let Some(saves) = &self.saves else {
            return Some(request);
        };
        match request {
            HostRequest::ListSaves => saves.list(),
            HostRequest::WriteSave {
                name,
                bytes,
                picture,
            } => saves.write(name, bytes, picture),
            HostRequest::KeepGame {
                name,
                bytes,
                modified_ms,
            } => saves.keep(name, bytes, modified_ms),
            HostRequest::DeleteSave { name } => saves.delete(name),
            HostRequest::ReadOtherSaves => {
                let game = self.ui.skin().other_game();
                if let Some((folders, game)) = self.game_folders.clone().zip(game) {
                    saves.read_others(folders, game, self.ui.unread_saves());
                }
            }
            HostRequest::CacheSavePicture {
                name,
                modified_ms,
                picture,
            } => saves.cache_picture(name, modified_ms, picture),
            request => return Some(request),
        }
        None
    }

    /// The UI model, for the settings of the host (pointers, notes).
    #[must_use]
    pub const fn ui(&self) -> &Ui {
        &self.ui
    }

    pub const fn ui_mut(&mut self) -> &mut Ui {
        &mut self.ui
    }

    /// Draws with `renderer` on `surface` from now on. `choice` names the adapter and the
    /// back end, for the debug panel.
    pub fn use_gpu(
        &mut self,
        play: &Play,
        mut renderer: GpuRenderer,
        surface: SurfaceOutput,
        choice: String,
    ) {
        renderer.set_text(Rc::clone(&self.text));
        let output = Output::Gpu(AnyRenderer::Gpu(Box::new(renderer)), Box::new(surface));
        self.set_output(play, output, choice);
    }

    /// Draws with the CPU back end from now on. `reason` goes to the debug panel.
    pub fn use_cpu(&mut self, play: &Play, reason: &str) {
        let mut renderer = CpuRenderer::new();
        renderer.set_text(Rc::clone(&self.text));
        let output = Output::Cpu(AnyRenderer::Cpu(Box::new(renderer)));
        self.set_output(play, output, format!("CPU: {reason}"));
    }

    /// The back end that draws, and the adapter for the GPU, for the debug panel.
    #[must_use]
    pub fn renderer_choice(&self) -> &str {
        &self.choice
    }

    /// Whether a renderer draws on the GPU.
    #[must_use]
    pub fn is_gpu(&self) -> bool {
        matches!(self.output, Some(Output::Gpu(..)))
    }

    /// A new viewport. Its debug mode is the one of [`Self::new`].
    pub fn set_viewport(&mut self, mut viewport: Viewport) {
        viewport.debug = self.debug;
        self.viewport = Some(viewport);
        self.apply_dpr();
        self.ui.set_viewport(viewport);
    }

    /// The device pixels for each host point (1 before the first viewport).
    #[must_use]
    pub fn dpr(&self) -> f64 {
        self.viewport.map_or(1.0, |viewport| viewport.dpr)
    }

    /// A position in host points, in device pixels.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "positions on a screen fit in f32"
    )]
    pub fn device(&self, points: f64) -> f32 {
        (points * self.dpr()) as f32
    }

    /// An input at `time` (positions in device pixels).
    pub fn event(&mut self, play: &mut Play, event: InputEvent, time: std::time::Duration) {
        self.ui.event(play, event, time);
        self.take_event_requests();
    }

    /// An action of the accessibility tree of the platform.
    pub fn a11y_action(
        &mut self,
        play: &mut Play,
        request: ActionRequest,
        time: std::time::Duration,
    ) {
        self.ui.a11y_action(play, request, time);
        self.take_event_requests();
    }

    /// The text of a paste or of a native text field.
    pub fn text_entered(&mut self, text: &str) {
        self.ui.text_entered(text);
        self.take_event_requests();
    }

    /// The host read the world file that the player chose after an `OpenFile` request.
    pub fn open_file(&mut self, play: &mut Play, bytes: &[u8], time: std::time::Duration) {
        self.ui.open_file(play, bytes, time);
        self.take_event_requests();
    }

    /// Opens a dialog, as its button in Options does (an item of an app menu).
    pub fn open_dialog(
        &mut self,
        play: &mut Play,
        dialog: da_ui_model::dialogs::DialogId,
        time: std::time::Duration,
    ) {
        self.ui.open_dialog(play, dialog, time);
        self.take_event_requests();
    }

    /// Opens the help on a topic (the help search of an app menu).
    pub fn open_help_topic(&mut self, play: &mut Play, topic: usize, time: std::time::Duration) {
        self.ui.open_help_topic(play, topic, time);
        self.take_event_requests();
    }

    /// Opens Options (an item of an app menu).
    pub fn open_options(&mut self, play: &mut Play, time: std::time::Duration) {
        self.ui.open_options(play, time);
        self.take_event_requests();
    }

    /// Runs the UI and the game to `time` and draws the frame if it changed. Gives whether
    /// the host has new pixels: on the CPU path, show [`Self::dirty`] then.
    pub fn frame(&mut self, play: &mut Play, time: std::time::Duration) -> bool {
        self.follow_screens();
        let shown = self.draw_frame(play, time, true);
        self.draw_second(play);
        let moment = if shown || self.scene_waits() {
            Moment::Busy
        } else {
            Moment::Idle
        };
        self.autosave(play, moment, time);
        shown
    }

    /// As [`Self::frame`], but the picture waits for the next frame: for a replay on a screen
    /// that is slower than that of the record. The UI and the game depend on each frame.
    pub fn frame_without_picture(&mut self, play: &mut Play, time: std::time::Duration) {
        self.follow_screens();
        self.draw_frame(play, time, false);
    }

    fn draw_frame(
        &mut self,
        play: &mut Play,
        time: std::time::Duration,
        with_picture: bool,
    ) -> bool {
        self.timing.last = [0.0; 5];
        self.timing.last_warm = 0.0;
        self.timing.last_wait = 0.0;
        self.timing.last_gpu = 0.0;
        self.take_reports();
        let start = (self.clock)();
        let out = self.ui.frame(play, time);
        self.timing.frames += 1;
        self.timing.add(0, (self.clock)() - start);
        self.cursor = out.cursor;
        self.scale = out.scale;
        let mut picture = false;
        for request in out.requests {
            match request {
                HostRequest::UploadGamePicture => {
                    picture = true;
                    if let Some(second) = self.second.as_mut() {
                        second.ring_waits = true;
                    }
                }
                HostRequest::UploadTiles => {
                    let tiles = self.ui.take_new_tiles(play);
                    for (origin, tile) in tiles {
                        if let Some(second) = self.second.as_mut() {
                            upload_part(second.output(), origin, tile.clone());
                        }
                        if let Some(output) = self.output.as_mut() {
                            upload_part(output, origin, tile);
                        }
                    }
                }
                HostRequest::UploadPicture(number) => {
                    if let Some(output) = self.output.as_mut() {
                        upload(output, self.ui.help_picture(play, number));
                    }
                }
                HostRequest::UploadIcon(picture) => {
                    if let Some(output) = self.output.as_mut()
                        && let Some(texture) = icon::texture(picture)
                    {
                        output.renderer().set_texture(picture.texture(), texture);
                    }
                }
                request => {
                    if let Some(request) = self.serve_save(request) {
                        self.requests.push(request);
                    }
                }
            }
        }
        if let Some(update) = out.a11y {
            let scale = self.dpr() / self.scale;
            self.a11y.push(A11yUpdate { update, scale });
        }
        if !with_picture {
            if picture {
                self.upload_game_picture(play);
            }
            self.prepared = out.scene.or(self.prepared.take());
            return false;
        }
        if let Some(shown) = self.hold_first_scene(play, out.scene.as_ref(), picture) {
            if let Some(scene) = &out.warm {
                self.warm(scene);
            }
            return shown;
        }
        if picture {
            self.upload_game_picture(play);
        }
        let full;
        let (scene, damage) = match (&out.scene, self.prepared.take()) {
            // The screen does not show the changes of the scene before.
            (Some(scene), Some(_)) => {
                full = da_ui_model::Damage::full(scene.width, scene.height);
                (Some(std::sync::Arc::clone(scene)), &full)
            }
            (Some(scene), None) => (Some(std::sync::Arc::clone(scene)), &out.damage),
            (None, Some(scene)) => {
                full = da_ui_model::Damage::full(scene.width, scene.height);
                (Some(scene), &full)
            }
            (None, None) => (None, &out.damage),
        };
        let drawn = scene.is_some();
        let shown = scene.is_some_and(|scene| {
            if self.prepare_backdrop(&scene) {
                self.prepared = Some(scene);
                false
            } else {
                self.draw(&scene, damage)
            }
        });
        // One piece of warm-up work in a frame: the build of a warm-up scene is one.
        if let Some(scene) = &out.warm {
            self.warm(scene);
        } else if !drawn {
            self.warm_step();
        }
        shown
    }

    /// Before the first draw of the GPU path: its first scene goes to the warm-up, and the
    /// next frames do one step of it each; the scene draws when the steps end, or after
    /// [`HELD_FRAMES`]. Until then the screen shows what it showed. The first draw made
    /// all glyph pictures, shadow masks, path meshes and targets in one frame (25 ms on the
    /// Apple TV HD). A held frame with no scene uploads the game picture in place of a
    /// step, when it waits (`picture`): the fog masks of a new canvas took 3 ms of the first
    /// frame. Gives whether the frame has new pixels, or `None` when the frame draws as
    /// usual (then the caller uploads the picture).
    fn hold_first_scene(
        &mut self,
        play: &Play,
        scene: Option<&std::sync::Arc<da_ui_model::Scene>>,
        picture: bool,
    ) -> Option<bool> {
        let gpu = self
            .output
            .as_mut()
            .is_some_and(|output| output.renderer().is_gpu());
        let held = std::mem::replace(&mut self.first, FirstScene::None);
        let (scene, waited, due) = match (scene, held) {
            (_, FirstScene::Drawn) => {
                self.first = FirstScene::Drawn;
                return None;
            }
            _ if !gpu => return None,
            (Some(scene), held) => {
                self.warm(scene);
                let (waited, due) = match held {
                    FirstScene::Held(_, waited, due) => (waited + 1, due),
                    _ => (0, false),
                };
                (std::sync::Arc::clone(scene), waited, due || picture)
            }
            (None, FirstScene::Held(scene, waited, due)) => {
                // The fog masks of a new canvas and the upload take a frame each.
                let picture = due || picture;
                let masks = picture && self.make_held_fog();
                if picture {
                    if !masks {
                        self.upload_game_picture(play);
                    }
                } else if !self.warm_step() {
                    if self.surface_ready(&scene) {
                        return Some(self.draw_held(play, &scene, false));
                    }
                } else {
                    // The frame that ends the steps does not draw too: the next one does.
                    let start = (self.clock)();
                    while (self.clock)() - start < HELD_STEPS_MS && self.warm_step() {}
                }
                (scene, waited + 1, masks)
            }
            (None, FirstScene::None) => return None,
        };
        if waited >= HELD_FRAMES {
            return Some(self.draw_held(play, &scene, due));
        }
        self.first = FirstScene::Held(scene, waited, due);
        Some(false)
    }

    /// After the warm-up steps of the first scene: whether the surface is ready for its
    /// draw. Until then each held frame presents a black frame
    /// ([`SurfaceOutput::present_black`]) when the thread of the submits is idle; the surface
    /// is ready when the jobs of the last black frames, one for each texture of the surface,
    /// were fast ([`FAST_JOB_MS`]). On the Apple TV HD the first jobs of that thread took up
    /// to 58 ms in the finish, the submit or the present, and the first frames of the game
    /// then waited up to 260 ms for it. The time of a black frame counts as present time.
    fn surface_ready(&mut self, scene: &da_ui_model::Scene) -> bool {
        let Some(Output::Gpu(AnyRenderer::Gpu(renderer), surface)) = self.output.as_mut() else {
            return true;
        };
        if !renderer.submits_fast(f64::INFINITY) {
            return false;
        }
        let (presented, fast) = &mut self.blacks;
        if *presented > 0 {
            *fast = if renderer.submits_fast(FAST_JOB_MS) {
                *fast + 1
            } else {
                0
            };
        }
        if *fast >= surface.texture_count() {
            return true;
        }
        *presented += 1;
        let start = (self.clock)();
        let (width, height) = scaled((scene.width, scene.height), self.scale);
        let shown = surface.present_black(renderer, width, height, self.clock);
        self.timing.add(4, (self.clock)() - start);
        self.timing.last_wait = shown.wait;
        false
    }

    fn draw_held(&mut self, play: &Play, scene: &da_ui_model::Scene, picture: bool) -> bool {
        if picture {
            self.upload_game_picture(play);
        }
        self.draw(scene, &da_ui_model::Damage::full(scene.width, scene.height))
    }

    fn upload_game_picture(&mut self, play: &Play) {
        self.upload_picture(play);
        self.timing.pictures += 1;
    }

    /// [`make_fog`] in a held frame: true when it made the fog ring now.
    fn make_held_fog(&mut self) -> bool {
        let start = (self.clock)();
        let made = self
            .ui
            .play_canvas()
            .is_some_and(|canvas| make_fog(&mut self.fog, canvas));
        self.timing.add(1, (self.clock)() - start);
        made
    }

    /// The timing since the last call; starts a new count.
    pub fn take_timing(&mut self) -> Timing {
        let timing = std::mem::take(&mut self.timing);
        self.timing.last = timing.last;
        self.timing.last_warm = timing.last_warm;
        self.timing.last_wait = timing.last_wait;
        self.timing.last_gpu = timing.last_gpu;
        timing
    }

    /// The time in ms of each part ([`TIMING_PARTS`]) of the last frame.
    #[must_use]
    pub const fn last_frame_parts(&self) -> [f64; 5] {
        self.timing.last
    }

    /// The time in ms of the warm-up in the last frame (a part of its draw time).
    #[must_use]
    pub const fn last_frame_warm(&self) -> f64 {
        self.timing.last_warm
    }

    /// The ms of the last frame that the surface took to give a texture ([`Timing::last_wait`]).
    #[must_use]
    pub const fn last_frame_wait(&self) -> f64 {
        self.timing.last_wait
    }

    /// With [`Self::set_measure_gpu`]: the passes of the last draw and the GPU ms of each.
    #[must_use]
    pub fn last_passes(&self) -> &str {
        &self.last_passes
    }

    /// The GPU ms of the last frame ([`Timing::last_gpu`]).
    #[must_use]
    pub const fn last_frame_gpu(&self) -> f64 {
        self.timing.last_gpu
    }

    /// The size of the last scene in device pixels.
    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The scale of the scene on the screen: 1, or less after "Continue with smaller tiles".
    #[must_use]
    pub const fn scale(&self) -> f64 {
        self.scale
    }

    /// The rects of the last CPU frame. Empty on the GPU path.
    #[must_use]
    pub fn dirty(&self) -> &[IntRect] {
        &self.dirty
    }

    /// The last frame of the CPU back end (premultiplied RGBA), or `None` on the GPU path.
    #[must_use]
    pub fn cpu_frame(&self) -> Option<&tiny_skia::Pixmap> {
        match &self.output {
            Some(Output::Cpu(AnyRenderer::Cpu(renderer))) => renderer.frame(),
            _ => None,
        }
    }

    /// The pixels of the last frame of either back end, as RGBA (premultiplied on the CPU
    /// path, opaque on the GPU path): width, height and the bytes. It waits for the GPU.
    /// For a debug picture of a host that cannot take screenshots.
    #[must_use]
    pub fn frame_pixels(&self) -> Option<(u32, u32, Vec<u8>)> {
        match &self.output {
            Some(Output::Cpu(AnyRenderer::Cpu(renderer))) => renderer
                .frame()
                .map(|frame| (frame.width(), frame.height(), frame.data().to_vec())),
            Some(Output::Gpu(AnyRenderer::Gpu(renderer), _)) => {
                let (width, height) = self.size;
                renderer.read_pixels().map(|pixels| (width, height, pixels))
            }
            _ => None,
        }
    }

    #[must_use]
    pub const fn cursor(&self) -> Cursor {
        self.cursor
    }

    /// The requests of the UI to the host since the last call.
    pub fn take_requests(&mut self) -> Vec<HostRequest> {
        std::mem::take(&mut self.requests)
    }

    /// The accessibility updates since the last call.
    pub fn take_a11y(&mut self) -> Vec<A11yUpdate> {
        std::mem::take(&mut self.a11y)
    }

    /// The full accessibility tree, for a new platform tree. Drops the waiting updates.
    pub fn a11y_full(&mut self) -> Option<A11yUpdate> {
        let scale = self.dpr() / self.scale;
        let update = self.ui.a11y_full_tree()?;
        self.a11y.clear();
        Some(A11yUpdate { update, scale })
    }

    /// The log lines of the UI since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// Takes what the thread of the saves did. Gives whether the game needs a new autosave.
    fn take_reports(&mut self) -> bool {
        let Some(saves) = &self.saves else {
            return false;
        };
        let mut taken = false;
        while let Some(report) = saves.report() {
            match report {
                Report::Listed(files) => self.ui.set_saves(files, self.utc_offset_minutes),
                Report::AutosaveTaken => {
                    self.ui.use_new_autosave();
                    taken = true;
                }
                Report::Read(save) => save.give(&mut self.ui),
                Report::Failed(error) => self.log.push(format!("saves: {error}")),
            }
        }
        taken
    }

    /// Keeps the requests that the last input made (for example `OpenFile`), so that the
    /// host serves them in the event of the press: a browser shows a file box only then.
    fn take_event_requests(&mut self) {
        for request in self.ui.take_requests() {
            if let Some(request) = self.serve_save(request) {
                self.requests.push(request);
            }
        }
    }

    fn set_output(&mut self, play: &Play, output: Output, choice: String) {
        self.output = Some(output);
        self.choice = choice;
        // Before the first viewport the ratio is not known yet: `set_viewport` sets it, and a
        // ratio of 1 now would make the slow noise tile for nothing.
        if self.viewport.is_some() {
            self.apply_dpr();
        }
        self.ui.textures_lost();
        let gpu = self
            .output
            .as_mut()
            .is_some_and(|output| output.renderer().is_gpu());
        self.ui.set_ring_steps(gpu);
        if let Some(output) = self.output.as_mut() {
            upload_art(&self.ui, &mut self.log, play, output);
        }
        self.upload_picture(play);
        if let Some(viewport) = self.viewport {
            // A new viewport makes the next frame give a full scene.
            self.ui.set_viewport(viewport);
        }
    }

    fn apply_dpr(&mut self) {
        let shown = self.ui.layout().map(|layout| layout.viewport.dpr);
        let dpr = match shown {
            Some(dpr) if self.ui.is_on_external_display() => dpr,
            _ => self.dpr(),
        };
        if let Some(output) = self.output.as_mut() {
            set_ratio(output, dpr);
        }
    }

    /// Uploads the play-area canvas: the game picture with its fog ring.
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
        let start = (self.clock)();
        let id = self.ui.game_view_texture();
        let texture = draw_ring(output, &mut self.fog, canvas, id, ring, play);
        let made = (self.clock)();
        self.timing.add(1, made - start);
        if let Some(texture) = texture {
            output.renderer().set_texture(id, texture);
        }
        self.timing.add(2, (self.clock)() - made);
    }

    /// Whether a scene waits for the next frame to draw: the last frame had work for it and
    /// no new pixels (the first scene, a scene with a new blur).
    #[must_use]
    pub const fn scene_waits(&self) -> bool {
        self.prepared.is_some() || matches!(self.first, FirstScene::Held(..))
    }

    /// [`GpuRenderer::prepare_backdrop`] on the GPU path; its time counts as render time.
    fn prepare_backdrop(&mut self, scene: &da_ui_model::Scene) -> bool {
        let Some(Output::Gpu(AnyRenderer::Gpu(renderer), _)) = self.output.as_mut() else {
            return false;
        };
        renderer.set_pass_clock(self.measure_passes.then_some(self.clock));
        let start = (self.clock)();
        let prepared = renderer.prepare_backdrop(scene);
        if prepared {
            self.last_passes = pass_times(renderer);
        }
        self.timing.add(3, (self.clock)() - start);
        prepared
    }

    /// Draws the scene of a frame. Gives whether the host has new pixels to show.
    /// Gives `scene` to `Renderer::warm`; its time counts as render time.
    fn warm(&mut self, scene: &da_ui_model::Scene) {
        let Some(output) = self.output.as_mut() else {
            return;
        };
        let start = (self.clock)();
        output.renderer().warm(scene);
        let ms = (self.clock)() - start;
        self.timing.add(3, ms);
        self.timing.last_warm += ms;
    }

    /// Gives a frame with no scene to [`Renderer::warm_step`]; its time counts as render time.
    fn warm_step(&mut self) -> bool {
        let Some(output) = self.output.as_mut() else {
            return false;
        };
        let start = (self.clock)();
        let more = output.renderer().warm_step();
        let ms = (self.clock)() - start;
        self.timing.add(3, ms);
        self.timing.last_warm += ms;
        more
    }

    fn draw(&mut self, scene: &da_ui_model::Scene, damage: &da_ui_model::Damage) -> bool {
        let Some(output) = self.output.as_mut() else {
            return false;
        };
        if let AnyRenderer::Gpu(renderer) = output.renderer() {
            renderer.set_pass_clock(self.measure_passes.then_some(self.clock));
        }
        let start = (self.clock)();
        self.timing.scenes += 1;
        if !matches!(self.first, FirstScene::Drawn) {
            // After the work of the first scene, before the warm-ups of the journal.
            self.text.start_shaper();
        }
        self.first = FirstScene::Drawn;
        let result = output.renderer().render(scene, damage);
        if let AnyRenderer::Gpu(renderer) = output.renderer() {
            self.last_passes = pass_times(renderer);
        }
        let render_end = (self.clock)();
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
                if self.measure_gpu {
                    renderer.wait_for_gpu();
                    self.timing.last_gpu = (self.clock)() - render_end;
                }
                let present_start = (self.clock)();
                let (width, height) = scaled(self.size, self.scale);
                let presented = surface.present(renderer, width, height, self.clock);
                self.timing.add(4, (self.clock)() - present_start);
                self.timing.last_wait = presented.wait;
                presented.shown
            }
            Output::Gpu(..) => false,
            Output::Cpu(_) => {
                self.dirty = drawn.rects().to_vec();
                !self.dirty.is_empty()
            }
        }
    }
}

/// Makes the fog ring of `canvas` in `fog` when it has none of it: its masks took 3 ms on the
/// Apple TV HD. True when it made it now.
/// The passes of the last draw of `renderer` and their GPU ms ([`UiHost::last_passes`]).
fn pass_times(renderer: &mut GpuRenderer) -> String {
    renderer
        .take_pass_times()
        .iter()
        .map(|(pass, ms)| format!("{pass}: {ms:.1}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn make_fog(fog: &mut Option<FogRenderer>, canvas: da_ui_model::fog::PlayCanvas) -> bool {
    if fog.as_ref().is_some_and(|fog| *fog.canvas() == canvas) {
        return false;
    }
    *fog = FogRenderer::new(canvas);
    true
}

/// Uploads the tile atlas ([`TextureId::Tiles`]) and the art of the UI
/// ([`TextureId::Art`]), for a new renderer.
fn upload_art(ui: &Ui, log: &mut Vec<String>, play: &Play, output: &mut Output) {
    upload(output, ui.tile_atlas(play));
    if output.renderer().is_gpu() {
        let atlas = play.tile_indexes(TILE_COLUMNS);
        match (u32::try_from(atlas.width), u32::try_from(atlas.height)) {
            (Ok(width), Ok(height)) => {
                output
                    .renderer()
                    .set_tile_indexes(width, height, &atlas.pixels);
            }
            _ => log.push("UI: the tile atlas is too large".to_owned()),
        }
    }
    match picture(include_bytes!(
        "../../da-ui-rendering/art/holocron-cube.png"
    )) {
        Some(cube) => output.renderer().set_texture(TextureId::Holocron, cube),
        None => log.push("UI: the holocron cannot be read".to_owned()),
    }
    match journal_art(Skin::of(play.game_kind())) {
        Some(art) => output.renderer().set_texture(TextureId::Art, art),
        None => log.push("UI: the journal art cannot be read".to_owned()),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a device pixel ratio fits in f32"
)]
fn set_ratio(output: &mut Output, dpr: f64) {
    match output.renderer() {
        AnyRenderer::Gpu(renderer) => renderer.set_device_pixel_ratio(dpr as f32),
        AnyRenderer::Cpu(renderer) => renderer.set_device_pixel_ratio(dpr as f32),
    }
}

/// Draws `ring` with its fog as the texture `id` of the GPU, or gives the picture that the
/// CPU made.
fn draw_ring(
    output: &mut Output,
    fog: &mut Option<FogRenderer>,
    canvas: da_ui_model::fog::PlayCanvas,
    id: TextureId,
    ring: &GameRing,
    play: &Play,
) -> Option<Texture> {
    make_fog(fog, canvas);
    let fog = fog.as_mut()?;
    let on_gpu = match ring {
        GameRing::Steps(tiles) => output.renderer().draw_fog_tiles(id, fog.masks(), tiles),
        GameRing::Picture(ring) => output.renderer().draw_fog(id, fog.masks(), ring),
    };
    if on_gpu {
        return None;
    }
    // The CPU fallback: no GPU renderer, or a ring that the GPU does not draw.
    match ring {
        GameRing::Picture(ring) => fog.texture(ring),
        GameRing::Steps(_) => fog.texture(&play.play_area_ring(false).ok()?),
    }
}

/// A size in device pixels at `scale`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is between 1 and the size, which is a u32"
)]
#[must_use]
pub fn scaled((width, height): (u32, u32), scale: f64) -> (u32, u32) {
    let side = |value: u32| {
        (f64::from(value) * scale)
            .round()
            .clamp(1.0, f64::from(value.max(1))) as u32
    };
    (side(width), side(height))
}

/// The art of the UI (`crates/da-ui-rendering/art`): the leather journal, or a holocron.
fn journal_art(skin: Skin) -> Option<Texture> {
    let png: &[u8] = match skin {
        Skin::Expedition | Skin::Neutral => {
            include_bytes!("../../da-ui-rendering/art/journal.png")
        }
        Skin::DeepSpace => include_bytes!("../../da-ui-rendering/art/holocron.png"),
    };
    picture(png)
}

/// A PNG picture as straight RGBA.
fn picture(png: &[u8]) -> Option<Texture> {
    let pixmap = tiny_skia::Pixmap::decode_png(png).ok()?;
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
/// Puts `picture` into the texture that the renderer has for it, at `origin`.
fn upload_part(output: &mut Output, origin: (u32, u32), picture: GamePicture) {
    if let Some(texture) = Texture::new(picture.width, picture.height, picture.rgba) {
        output
            .renderer()
            .set_texture_part(picture.texture, origin, texture);
    }
}

fn upload(output: &mut Output, picture: Option<GamePicture>) {
    let Some(picture) = picture else {
        return;
    };
    if let Some(texture) = Texture::new(picture.width, picture.height, picture.rgba) {
        output.renderer().set_texture(picture.texture, texture);
    }
}

#[cfg(test)]
mod tests {
    use super::UiHost;
    use super::save_folder::SaveFolder;
    use da_ui_model::ui::Platform;
    use std::time::{Duration, Instant};

    /// A list of the saves comes from a thread: the call that asks for it gives no list yet,
    /// and a later call of the frame gives the list to the UI.
    #[test]
    fn the_saves_are_listed_on_a_thread() {
        let root = std::env::temp_dir().join(format!("da-ui-host-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let folder =
            SaveFolder::new(root.join("Saves"), root.join("Thumbnails")).expect("the folders");
        folder
            .write("SAVE0001.WLD", &[1, 2, 3], None)
            .expect("written");
        let mut host = UiHost::new(Platform::MacOs, || 0.0, false);
        host.set_save_folder(folder, 0);
        host.reload_saves();
        assert!(!host.ui().dialogs().saves().listed());
        let deadline = Instant::now() + Duration::from_secs(10);
        while !host.ui().dialogs().saves().listed() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
            host.take_reports();
        }
        let saves = host.ui().dialogs().saves();
        assert!(saves.listed());
        assert_eq!(saves.rows().len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
