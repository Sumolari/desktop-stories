//! Desktop Stories for a native app shell (the Swift app of iOS, iPadOS, tvOS and
//! macOS), through `UniFFI`. The shell gives the bytes of the game files, the key, pointer
//! and gamepad input with its time, and the times of its frames; [`Game`] runs the ticks
//! that are due and gives the pictures. All times are milliseconds of one clock of the
//! shell.
//!
//! A shell can show the window of the original ([`Game::picture`]), or the play area
//! alone ([`Game::play_area`]) with its own controls for the other parts ([`Game::hud`]).
//! Pointer positions are always pixels of the window of the original: a shell that shows
//! the play area alone adds [`Layout::play_left`] and [`Layout::play_top`].

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use da_engine::window::{CLIENT, PLAY_AREA};
use da_formats::GameData;
use da_frontend::{
    AUDIO_RATE, Action, Autoplay, BENCHMARK_SEEDS, DRIVER_FILES, FileNames, MAX_VOLUME, Play,
    Request, Synthesizer, TOGGLES, Toggle, Volume,
};
use da_input::{Change, Device, GamepadPoller, PointerAction, PointerEvent, Transition, w3c_key};

mod share;
mod ui;

pub use share::{
    FileShare, QrCode, ShareFolders, qr_code, replace_stored_game, stored_game, stored_game_folder,
};
pub use ui::{
    UiCursor, UiFrameSize, UiHelpTopic, UiMenuCommand, UiPixels, UiPlatform, UiPointerKind,
    UiPointerPhase, UiRequest,
};

uniffi::setup_scaffolding!();

/// The device of the controls of the shell itself, for example a menu item.
const SHELL: Device = Device::program(0);

/// An error for the shell, with a text for the player.
#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum GameError {
    Failed(String),
}

impl std::fmt::Display for GameError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Failed(text) => formatter.write_str(text),
        }
    }
}

impl std::error::Error for GameError {}

fn failed(error: impl std::fmt::Display) -> GameError {
    GameError::Failed(error.to_string())
}

/// Pixels with 4 bytes (red, green, blue, alpha) each, row by row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Picture {
    fn new(picture: da_frontend::Picture) -> Result<Self, GameError> {
        Ok(Self {
            width: u32::try_from(picture.width).map_err(failed)?,
            height: u32::try_from(picture.height).map_err(failed)?,
            rgba: picture.rgba,
        })
    }
}

/// The places of the window of the original, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct Layout {
    /// The size of [`Game::picture`].
    pub window_width: u32,
    pub window_height: u32,
    /// The top left pixel of the play area in the window.
    pub play_left: i32,
    pub play_top: i32,
    /// The width and height of [`Game::play_area`].
    pub play_size: u32,
}

/// The lit arrows of the main window.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the 4 independent arrows of the original"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct Arrows {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
}

/// The text that the game shows until the player closes it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TextBubble {
    pub text: String,
    /// The play-area pixel where the tail of the bubble points.
    pub anchor_x: i32,
    pub anchor_y: i32,
    pub scroll: u32,
    pub last_scroll: u32,
}

/// The item that the pointer carries, at a pixel of the window of the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct CarriedItem {
    pub item: u16,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum GameEnd {
    Won,
    Lost,
}

/// The window parts other than the play area (see [`da_frontend::Hud`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Hud {
    pub inventory: Vec<u16>,
    pub inventory_scroll: u16,
    pub weapon: Option<u16>,
    pub health_level: i16,
    pub health_points: i16,
    pub arrows: Arrows,
    pub score: Option<u16>,
    pub text: Option<TextBubble>,
    pub found_item: Option<u16>,
    pub carried: Option<CarriedItem>,
    pub map: bool,
    pub ended: Option<GameEnd>,
    pub dialog: Option<Vec<String>>,
}

impl From<da_frontend::Hud> for Hud {
    fn from(hud: da_frontend::Hud) -> Self {
        Self {
            inventory: hud.inventory,
            inventory_scroll: hud.inventory_scroll,
            weapon: hud.weapon,
            health_level: hud.health_level,
            health_points: hud.health_points,
            arrows: Arrows {
                up: hud.arrows.up,
                down: hud.arrows.down,
                left: hud.arrows.left,
                right: hud.arrows.right,
            },
            score: hud.score,
            text: hud.text.map(|text| TextBubble {
                text: text.text,
                anchor_x: text.anchor_x,
                anchor_y: text.anchor_y,
                scroll: u32::try_from(text.scroll).unwrap_or(u32::MAX),
                last_scroll: u32::try_from(text.last_scroll).unwrap_or(u32::MAX),
            }),
            found_item: hud.found_item,
            carried: hud.carried.map(|carried| CarriedItem {
                item: carried.item,
                x: carried.x,
                y: carried.y,
            }),
            map: hud.map,
            ended: hud.ended.map(|end| match end {
                da_engine::GameEnd::Won => GameEnd::Won,
                da_engine::GameEnd::Lost => GameEnd::Lost,
            }),
            dialog: hud.dialog,
        }
    }
}

/// Something that only the shell can do, for a command of the game.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ShellRequest {
    /// "Guardar Mundo": ask for a file with the name `name` first, and write `bytes`.
    SaveWorld { name: String, bytes: Vec<u8> },
}

/// A volume control (see [`da_frontend::Volume`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum VolumeControl {
    /// All sounds and music.
    Overall,
    Music,
    /// The sounds of the game, not the music.
    Effects,
}

impl From<VolumeControl> for Volume {
    fn from(control: VolumeControl) -> Self {
        match control {
            VolumeControl::Overall => Self::Overall,
            VolumeControl::Music => Self::Music,
            VolumeControl::Effects => Self::Effects,
        }
    }
}

/// The pointer actions of [`Game::pointer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PointerKind {
    Move,
    PrimaryDown,
    PrimaryUp,
    SecondaryDown,
    SecondaryUp,
    /// The pointer left the picture.
    Leave,
}

impl From<PointerKind> for PointerAction {
    fn from(kind: PointerKind) -> Self {
        match kind {
            PointerKind::Move => Self::Move,
            PointerKind::PrimaryDown => Self::PrimaryDown,
            PointerKind::PrimaryUp => Self::PrimaryUp,
            PointerKind::SecondaryDown => Self::SecondaryDown,
            PointerKind::SecondaryUp => Self::SecondaryUp,
            PointerKind::Leave => Self::Leave,
        }
    }
}

/// A toggle of the central list, with its state.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ToggleState {
    pub name: String,
    pub description: String,
    pub on: bool,
}

struct Inner {
    play: Play,
    /// The gamepads by the number that the shell gives them.
    gamepads: HashMap<u32, GamepadPoller>,
    requests: Vec<ShellRequest>,
    /// The log lines of the UI, for [`Game::take_log`].
    log: Vec<String>,
    /// The scripted player of the benchmark ([`Game::bench_start`]).
    bench: Option<Autoplay>,
    /// The player of the play test ([`Game::playtest_start`]).
    #[cfg(feature = "playtest")]
    pilot: Option<da_pilot::Pilot>,
    /// The folders of Share files ([`Game::ui_set_save_folders`]) and its server while
    /// the dialog shows.
    share_folders: Option<share::ShareFolders>,
    share: Option<da_file_server::FileServer>,
    /// Requests of this crate for the app, before those of the UI.
    ui_requests: Vec<UiRequest>,
}

impl Inner {
    /// The play test gives all the input.
    #[cfg_attr(
        not(feature = "playtest"),
        expect(clippy::unused_self, reason = "only the play test uses it")
    )]
    const fn takes_input(&self) -> bool {
        #[cfg(feature = "playtest")]
        return self.pilot.is_none();
        #[cfg(not(feature = "playtest"))]
        true
    }

    fn collect_requests(&mut self) {
        for request in self.play.take_requests() {
            let Request::SaveWorld { name, bytes } = request;
            self.requests.push(ShellRequest::SaveWorld {
                name: name.to_owned(),
                bytes,
            });
        }
    }
}

/// One game. All methods can be called from any thread; they wait for each other. The
/// methods of the Rust UI (`ui_*`) work only on the thread of [`Game::ui_start`].
#[derive(uniffi::Object)]
pub struct Game {
    inner: Mutex<Inner>,
    ui: ui::UiSlot,
}

impl Game {
    fn with_play(play: Play) -> Self {
        Self {
            inner: Mutex::new(Inner {
                play,
                gamepads: HashMap::new(),
                requests: Vec::new(),
                log: Vec::new(),
                bench: None,
                #[cfg(feature = "playtest")]
                pilot: None,
                share_folders: None,
                share: None,
                ui_requests: Vec::new(),
            }),
            ui: std::sync::Mutex::new(None),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panic in another call leaves the game as it was then; it can go on.
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Starts the slow work of the launch on threads, before the game and its view are there:
/// the music SoundFont (the first world waits for it; [`Game::new`] starts it too) and the
/// GPU device (see [`Game::ui_attach_metal_layer`]). It also sets `texture_cache`, the folder
/// where the renderer keeps the noise textures, which are slow to make. The app calls it once
/// at launch.
#[uniffi::export]
pub fn prefetch_launch(texture_cache: String) {
    da_ui_rendering::texture::set_cache_folder(texture_cache.into());
    da_frontend::prefetch_sound_font();
    ui::prefetch_gpu();
}

/// Waits until the SoundFont that [`prefetch_launch`] reads is ready. The audio output of
/// the app starts after it: both read much from the storage, and the first world needs the
/// SoundFont first.
#[uniffi::export]
pub fn wait_for_sound_font() {
    da_frontend::wait_for_sound_font();
}

/// The rate of the samples of [`Game::mix_audio`], in samples a second, for an audio output
/// that starts before the game.
#[must_use]
#[uniffi::export]
pub fn audio_rate() -> u32 {
    AUDIO_RATE
}

/// Whether the game can read `bytes` as its file `name`; `None` when it has no use for a file
/// with this name.
#[must_use]
#[uniffi::export]
pub fn check_game_file(name: &str, bytes: &[u8]) -> Option<bool> {
    da_frontend::check_game_file(name, bytes)
}

/// The names of the files of each game that the game needs, unpacked: the game data, then the
/// program.
#[must_use]
#[uniffi::export]
pub fn needed_game_files() -> Vec<Vec<String>> {
    FileNames::ALL
        .map(|names| vec![names.data.to_owned(), names.program.to_owned()])
        .to_vec()
}

#[uniffi::export]
impl Game {
    /// Reads the game from the bytes of `desktop.daw` (or `.da_`) and `deskadv.exe` (or
    /// `.ex_`), and shows the start-up image. Start the first game with
    /// [`Game::start_world`] after the sound files, as the original. Without a game, a walk
    /// starts one in `first_zone`.
    ///
    /// # Errors
    /// Returns an error when a file cannot be unpacked or decoded.
    #[uniffi::constructor]
    pub fn new(daw: &[u8], exe: &[u8], first_zone: u16) -> Result<Self, GameError> {
        use std::hash::{BuildHasher, RandomState};
        da_frontend::prefetch_sound_font();
        let game = GameData::from_bytes(daw, exe).map_err(failed)?;
        let mut play = Play::new(game, first_zone);
        // RandomState has random keys of the system.
        play.set_seed_source(|| RandomState::new().hash_one(0_u8));
        Ok(Self::with_play(play))
    }

    /// The places of the window of the original.
    #[must_use]
    pub fn layout(&self) -> Layout {
        let size = |pixels: i32| u32::try_from(pixels).unwrap_or(0);
        Layout {
            window_width: size(CLIENT.width()),
            window_height: size(CLIENT.height()),
            play_left: PLAY_AREA.left,
            play_top: PLAY_AREA.top,
            play_size: size(PLAY_AREA.width()),
        }
    }

    /// # Errors
    /// Returns an error when the zone does not exist or has no free cell.
    pub fn start(&self, zone: u16) -> Result<(), GameError> {
        self.lock().play.start(zone).map_err(GameError::Failed)
    }

    /// Starts a game in a new generated world, in its center zone (see
    /// [`Play::start_world`]).
    ///
    /// # Errors
    /// Returns an error when no seed gives a world.
    pub fn start_world(&self) -> Result<(), GameError> {
        self.lock().play.start_world().map_err(GameError::Failed)
    }

    /// Takes the options and the history of the world generator from the text of a
    /// `DESKADV.INI` file. An empty text gives the defaults of the original.
    pub fn load_profile(&self, text: &str) {
        self.lock().play.load_profile(text);
    }

    /// The text of `DESKADV.INI` with the options and the history of now.
    #[must_use]
    pub fn profile_text(&self) -> String {
        self.lock().play.profile_text()
    }

    /// A number that changes when [`Game::profile_text`] can change.
    #[must_use]
    pub fn profile_changes(&self) -> u64 {
        self.lock().play.profile_changes()
    }

    /// The end of the program. Save [`Game::profile_text`] after it.
    pub fn exit(&self) {
        self.lock().play.exit();
    }

    /// The names of the sound and music files that the game can use, in lowercase and
    /// unpacked. Give each file found to [`Game::add_sound_file`], also in its packed form
    /// (for example `push.wa_` for `push.wav`).
    #[must_use]
    pub fn sound_files(&self) -> Vec<String> {
        self.lock().play.sound_files()
    }

    /// # Errors
    /// Returns an error when the file cannot be unpacked or decoded.
    pub fn add_sound_file(&self, name: &str, bytes: &[u8]) -> Result<(), GameError> {
        self.lock()
            .play
            .add_sound_file(name, bytes)
            .map_err(GameError::Failed)
    }

    /// The names of the optional driver files, unpacked: `msadlib.drv` (Windows 3.1) and
    /// `sb16.vxd` (Windows 95). Give each file, also in its packed form (for example
    /// `msadlib.dr_`), to [`Game::add_driver_file`].
    #[must_use]
    pub fn driver_file_names(&self) -> Vec<String> {
        DRIVER_FILES.map(str::to_owned).to_vec()
    }

    /// Takes a driver file of [`Game::driver_file_names`]: the instruments of the Windows
    /// 3.11 or Windows 95 synthesizer.
    ///
    /// # Errors
    /// Returns an error when the file is not that driver.
    pub fn add_driver_file(&self, name: &str, bytes: &[u8]) -> Result<(), GameError> {
        self.lock()
            .play
            .add_driver_file(name, bytes)
            .map_err(GameError::Failed)
    }

    /// The licenses of the data of other projects in the program, with the license of the
    /// title logo first.
    #[must_use]
    pub fn notices(&self) -> String {
        format!(
            "{}\n\n{}",
            da_title_logo::NOTICE.trim(),
            da_frontend::notices()
        )
    }

    /// The names of the music synthesizers that can play (see `Play::synthesizers`).
    #[must_use]
    pub fn synthesizer_names(&self) -> Vec<String> {
        self.lock()
            .play
            .synthesizers()
            .iter()
            .map(|synthesizer| synthesizer.name().to_owned())
            .collect()
    }

    /// The name of the music synthesizer.
    #[must_use]
    pub fn synthesizer(&self) -> String {
        self.lock().play.synthesizer().name().to_owned()
    }

    /// Debug mode, a development tool (see `Play::debug_mode`): the app turns it on only in
    /// its debug builds. The core does not decide it, because the app can link a release
    /// build of the core.
    pub fn set_debug_mode(&self, on: bool) {
        self.lock().play.set_debug_mode(on);
    }

    /// Selects the music synthesizer by its name, only in debug mode; the profile keeps it.
    ///
    /// # Errors
    /// Returns an error when no synthesizer has that name.
    pub fn set_synthesizer(&self, name: &str) -> Result<(), GameError> {
        let synthesizer = Synthesizer::named(name)
            .ok_or_else(|| GameError::Failed(format!("no synthesizer {name}")))?;
        self.lock().play.set_synthesizer(synthesizer);
        Ok(())
    }

    /// The name of the help file of the game, unpacked. Give the file, also in its packed form
    /// (`deskadv.hl_`), to [`Game::add_help_file`].
    #[must_use]
    pub fn help_file_name(&self) -> String {
        self.lock().play.file_names().help.to_owned()
    }

    /// # Errors
    /// Returns an error when the file cannot be unpacked or read.
    pub fn add_help_file(&self, bytes: &[u8]) -> Result<(), GameError> {
        self.lock()
            .play
            .add_help_file(bytes)
            .map_err(GameError::Failed)
    }

    /// The rate of the samples of [`Game::mix_audio`], in samples a second.
    #[must_use]
    pub fn audio_rate(&self) -> u32 {
        AUDIO_RATE
    }

    /// The next `count` samples of the sounds and the music: mono, from -1 to 1, as the
    /// bytes of little-endian `f32` values. Bytes cross to Swift in one copy; a list of
    /// floats crossed one value at a time, which was a tenth of a CPU core of the Apple TV
    /// HD on the audio thread.
    #[must_use]
    pub fn mix_audio(&self, count: u32) -> Vec<u8> {
        let mut samples = vec![0.0; usize::try_from(count).unwrap_or(0)];
        self.lock().play.mix_audio(&mut samples);
        samples
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect()
    }

    /// Counts a frame at `time_ms`, runs the ticks that are due, and returns whether the
    /// picture changed.
    pub fn frame(&self, time_ms: f64) -> bool {
        let mut inner = self.lock();
        inner.play.count_frame(duration(time_ms));
        let changed = inner.play.advance_to(duration(time_ms));
        inner.collect_requests();
        changed
    }

    /// What the game asked of the shell since the last call.
    pub fn take_requests(&self) -> Vec<ShellRequest> {
        let mut inner = self.lock();
        inner.collect_requests();
        std::mem::take(&mut inner.requests)
    }

    /// Gives a key event with its W3C names: `code` (the place, for example `KeyA`) and
    /// `key` (the text, for example `q`), and whether it went down (also for a repeat) or
    /// up. Returns whether the key means something to the game.
    pub fn key(&self, code: &str, key: &str, down: bool, time_ms: f64) -> bool {
        let (code, character) = w3c_key(code, key);
        let change = if down { Change::Down } else { Change::Up };
        let mut inner = self.lock();
        let used = inner
            .play
            .key(Device::KEYBOARD, code, character, change, duration(time_ms));
        inner.collect_requests();
        used
    }

    /// Ends all keys, for example when the window loses the focus.
    pub fn release_keyboard(&self, time_ms: f64) {
        self.lock()
            .play
            .release_device(Device::KEYBOARD, duration(time_ms));
    }

    /// Gives a pointer event at (`x`, `y`), a pixel of the window of the original.
    pub fn pointer(&self, kind: PointerKind, x: i32, y: i32, time_ms: f64) {
        let mut inner = self.lock();
        inner.play.pointer(PointerEvent {
            device: Device::MOUSE,
            action: kind.into(),
            x,
            y,
            time: duration(time_ms),
        });
        inner.collect_requests();
    }

    /// Gives a poll of a gamepad in the W3C standard mapping: `index` is a number that
    /// the shell gives the gamepad, `buttons` holds true for each pressed button, and
    /// `axes` the axes, in the order of the standard mapping.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "UniFFI gives sequences as owned vectors"
    )]
    pub fn gamepad(&self, index: u32, buttons: Vec<bool>, axes: Vec<f32>, time_ms: f64) {
        let mut inner = self.lock();
        let events = inner.gamepads.entry(index).or_default().poll(
            Device::gamepad(index),
            &buttons,
            &axes,
            duration(time_ms),
        );
        for event in events {
            inner.play.control(event);
        }
        inner.collect_requests();
    }

    /// Ends all that a gamepad holds, when it goes away.
    pub fn gamepad_removed(&self, index: u32, time_ms: f64) {
        let mut inner = self.lock();
        inner.gamepads.remove(&index);
        inner
            .play
            .release_device(Device::gamepad(index), duration(time_ms));
    }

    /// The window got (`active`) or lost the focus. The original pauses while its window
    /// is not active.
    pub fn set_window_active(&self, active: bool, time_ms: f64) {
        self.lock()
            .play
            .set_window_active(active, duration(time_ms));
    }

    /// The window is minimized or hidden (for example the app went to the background), or
    /// shows again.
    pub fn set_minimized(&self, minimized: bool) {
        self.lock().play.set_minimized(minimized);
    }

    /// Whether `bytes` is a world file of this game, and not of an other one.
    #[must_use]
    pub fn is_world_of_this_game(&self, bytes: &[u8]) -> bool {
        self.lock().play.is_world_of_this_game(bytes)
    }

    /// "Abrir Mundo" with the bytes of the file that the player chose.
    pub fn open_world(&self, bytes: &[u8], time_ms: f64) {
        self.lock().play.open_world(bytes, duration(time_ms));
    }

    /// The world file of the game now (with the journal), to keep the game when the system
    /// stops the app; `None` when the game cannot be saved now (a speech, a zone change,
    /// the end of a world). Give it to [`Game::open_world`] at the next start.
    #[must_use]
    pub fn world_file_now(&self) -> Option<Vec<u8>> {
        self.lock().play.world_file_now()
    }

    /// The number of benchmark seeds.
    #[must_use]
    pub fn bench_seed_count(&self) -> u32 {
        u32::try_from(BENCHMARK_SEEDS.len()).unwrap_or(u32::MAX)
    }

    /// The benchmark: starts the world of benchmark seed `index` with the scripted player
    /// of the native benchmark (`da_ui_rendering/tests/benchmark.rs`), as `?bench` of the
    /// web page. Each frame of the UI then gives its input first. Gives the seed.
    ///
    /// # Errors
    /// Returns an error when the index has no seed or the seed gives no world.
    pub fn bench_start(&self, index: u32) -> Result<i32, GameError> {
        let seed = *usize::try_from(index)
            .ok()
            .and_then(|index| BENCHMARK_SEEDS.get(index))
            .ok_or_else(|| failed("no benchmark seed with this index"))?;
        let mut inner = self.lock();
        inner.play.set_world_seed(seed);
        inner.play.start_world().map_err(GameError::Failed)?;
        inner.bench = Some(Autoplay::new(seed.unsigned_abs()));
        Ok(seed)
    }

    /// What the scripted player did, as JSON (the counts of `da_frontend::AutoplayStats`);
    /// empty without a benchmark.
    #[must_use]
    pub fn bench_stats(&self) -> String {
        self.lock().bench.as_ref().map_or_else(String::new, |bench| {
            let stats = bench.stats();
            format!(
                "{{\"texts\":{},\"items\":{},\"zone_changes\":{},\"zones\":{},\"attacks\":{},\"pushes\":{},\"armed\":{}}}",
                stats.texts,
                stats.items,
                stats.zone_changes,
                stats.zones.len(),
                stats.attacks,
                stats.pushes,
                stats.armed
            )
        })
    }

    /// Ends the benchmark: the scripted player stops.
    pub fn bench_stop(&self) {
        self.lock().bench = None;
    }

    /// Plays the plan in `folder` (`da_pilot::Pilot`) from now on: the game then takes no
    /// other input.
    ///
    /// # Errors
    /// Returns an error when the plan cannot be read, or when the app was built without the
    /// play test.
    #[cfg_attr(
        not(feature = "playtest"),
        expect(unused_variables, reason = "only the play test uses them")
    )]
    pub fn playtest_start(&self, folder: &str, time_ms: f64) -> Result<(), GameError> {
        #[cfg(feature = "playtest")]
        {
            let mut inner = self.lock();
            let folder = std::path::Path::new(folder);
            let pilot = da_pilot::Pilot::start(folder, &mut inner.play, duration(time_ms));
            inner.pilot = Some(pilot.map_err(failed)?);
            Ok(())
        }
        #[cfg(not(feature = "playtest"))]
        Err(failed("this build has no play test"))
    }

    /// The play test ended and wrote its result.
    pub fn playtest_over(&self) -> bool {
        #[cfg(feature = "playtest")]
        return self
            .lock()
            .pilot
            .as_ref()
            .is_some_and(da_pilot::Pilot::done);
        #[cfg(not(feature = "playtest"))]
        false
    }

    /// The play area alone; with `with_text`, with the text bubble of the original.
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of the zone.
    pub fn play_area(&self, with_text: bool) -> Result<Picture, GameError> {
        Picture::new(self.lock().play.play_area(with_text).map_err(failed)?)
    }

    /// The window parts other than the play area.
    #[must_use]
    pub fn hud(&self) -> Hud {
        self.lock().play.hud().into()
    }

    /// The tile of an item, with transparent pixels.
    ///
    /// # Errors
    /// Returns an error when the tile does not exist.
    pub fn item_picture(&self, item: u16) -> Result<Picture, GameError> {
        Picture::new(self.lock().play.item_picture(item).map_err(failed)?)
    }

    #[must_use]
    pub fn item_name(&self, item: u16) -> String {
        self.lock().play.item_name(item).to_owned()
    }

    /// The pointer must not show: an item is carried.
    #[must_use]
    pub fn hides_cursor(&self) -> bool {
        self.lock().play.hides_cursor()
    }

    /// A short line about the game, for a title bar.
    #[must_use]
    pub fn status(&self) -> String {
        self.lock().play.status()
    }

    /// The lines for the player since the last call.
    pub fn take_log(&self) -> Vec<String> {
        let mut inner = self.lock();
        let mut lines = std::mem::take(&mut inner.log);
        lines.extend(inner.play.take_log());
        lines
    }

    /// All toggles of the central list, in its order.
    #[must_use]
    pub fn toggles(&self) -> Vec<ToggleState> {
        let toggles = self.lock().play.toggles();
        TOGGLES
            .iter()
            .map(|info| ToggleState {
                name: info.name.to_owned(),
                description: info.description.to_owned(),
                on: info
                    .name
                    .parse::<Toggle>()
                    .is_ok_and(|toggle| toggles.is_on(toggle)),
            })
            .collect()
    }

    /// # Errors
    /// Returns an error when no toggle has the name.
    pub fn set_toggle(&self, name: &str, on: bool) -> Result<(), GameError> {
        let toggle: Toggle = name.parse().map_err(failed)?;
        self.lock().play.set_toggle(toggle, on);
        Ok(())
    }

    /// The percent of a volume control, from 0 to [`Game::max_volume`].
    pub fn volume(&self, control: VolumeControl) -> u8 {
        self.lock().play.volume(control.into())
    }

    /// Sets a volume control; the profile keeps it.
    pub fn set_volume(&self, control: VolumeControl, percent: u8) {
        self.lock().play.set_volume(control.into(), percent);
    }

    /// The highest percent of a volume control: the sounds are as loud as in the original.
    pub fn max_volume(&self) -> u8 {
        MAX_VOLUME
    }

    /// Gives the map of the world (a debug action).
    pub fn give_map(&self) {
        self.shell_action(Action::GiveMap);
    }
}

impl Game {
    /// A press and a release of `action` from a control of the shell.
    fn shell_action(&self, action: Action) {
        let mut inner = self.lock();
        for change in [Change::Down, Change::Up] {
            inner.play.input(Transition {
                device: SHELL,
                action,
                change,
                time: Duration::ZERO,
            });
        }
    }
}

/// A time of the clock of the shell. A time that is not a number or is before zero is
/// zero.
fn duration(time_ms: f64) -> Duration {
    Duration::try_from_secs_f64(time_ms / 1000.0).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        Game::with_play(Play::new(da_engine::test_game::game(), 0))
    }

    #[test]
    fn the_layout_is_the_window_of_the_original() {
        let layout = game().layout();
        assert_eq!((layout.window_width, layout.window_height), (509, 314));
        assert_eq!(
            (layout.play_left, layout.play_top, layout.play_size),
            (12, 12, 288)
        );
    }

    #[test]
    fn keys_go_to_the_game_by_their_w3c_names() {
        let game = game();
        assert!(game.key("KeyW", "z", true, 0.0), "a walk key by its place");
        assert!(!game.key("KeyK", "k", true, 0.0), "no action");
    }

    #[test]
    fn without_a_game_there_is_no_world_file_and_no_benchmark() {
        let game = game();
        assert_eq!(game.world_file_now(), None);
        assert_eq!(game.bench_stats(), "");
        assert_eq!(game.bench_seed_count(), 3);
        assert!(game.bench_start(3).is_err(), "no seed with index 3");
        assert_eq!(game.bench_stats(), "");
    }

    #[test]
    fn a_damaged_game_file_gives_an_error_with_a_text() {
        let error = Game::new(b"no game", b"no program", 0)
            .err()
            .expect("an error");
        assert_ne!(error.to_string(), "");
    }

    #[test]
    fn a_game_starts_in_a_zone_and_tells_an_unknown_zone() {
        let game = game();
        assert_eq!(game.status(), "start-up image");
        game.start(0).expect("zone 0");
        assert_ne!(game.status(), "start-up image");
        let error = game.start(99).expect_err("no zone 99");
        assert!(error.to_string().contains("zone 99"), "{error}");
    }

    #[test]
    fn the_profile_keeps_the_options_of_the_shell() {
        let game = game();
        game.load_profile("[OPTIONS]\r\nDifficulty=80\r\n");
        assert!(game.profile_text().contains("Difficulty=80\r\n"));
        let changes = game.profile_changes();
        game.set_volume(VolumeControl::Overall, 250);
        game.set_volume(VolumeControl::Music, 40);
        game.set_volume(VolumeControl::Effects, 0);
        assert!(game.profile_changes() > changes);
        let again = self::game();
        again.load_profile(&game.profile_text());
        assert_eq!(again.volume(VolumeControl::Overall), again.max_volume());
        assert_eq!(again.volume(VolumeControl::Music), 40);
        assert_eq!(again.volume(VolumeControl::Effects), 0);
        let changes = again.profile_changes();
        again.exit();
        assert!(again.profile_changes() > changes);
        assert!(again.profile_text().contains("MIDILoad=1\r\n"));
    }

    #[test]
    fn the_toggles_change_by_their_names() {
        let game = game();
        let on = |game: &Game| -> Vec<String> {
            game.toggles()
                .into_iter()
                .filter(|toggle| toggle.on)
                .map(|toggle| toggle.name)
                .collect()
        };
        assert_eq!(game.toggles().len(), TOGGLES.len());
        assert_eq!(on(&game), Vec::<String>::new());
        game.set_toggle("smooth-movement", true).expect("a toggle");
        assert_eq!(on(&game), ["smooth-movement"]);
        let error = game.set_toggle("fly", true).expect_err("no such toggle");
        assert!(error.to_string().contains("fly"), "{error}");
    }

    #[test]
    fn the_synthesizer_changes_only_in_debug_mode() {
        let game = game();
        assert_eq!(game.synthesizer(), "Modern");
        game.set_synthesizer("Simple").expect("a synthesizer");
        assert_eq!(game.synthesizer(), "Modern", "not in debug mode");
        game.set_debug_mode(true);
        assert_eq!(game.synthesizer_names(), ["Modern", "Simple"]);
        game.set_synthesizer("Simple").expect("a synthesizer");
        assert_eq!(game.synthesizer(), "Simple");
        let error = game.set_synthesizer("Piano").expect_err("no such name");
        assert!(error.to_string().contains("Piano"), "{error}");
    }

    #[test]
    fn a_file_that_is_damaged_or_unknown_gives_an_error() {
        let game = game();
        assert_eq!(game.driver_file_names(), ["msadlib.drv", "sb16.vxd"]);
        for name in game.driver_file_names() {
            assert!(game.add_driver_file(&name, b"MZ").is_err(), "{name}");
        }
        assert_eq!(game.help_file_name(), "deskadv.hlp");
        assert!(game.add_help_file(b"no help").is_err());
        let mut data = da_engine::test_game::game();
        data.sounds = vec!["PUSH.WAV".to_owned()];
        let game = Game::with_play(Play::new(data, 0));
        assert!(game.sound_files().contains(&"push.wav".to_owned()));
        assert!(game.add_sound_file("push.wav", b"no sound").is_err());
    }

    #[test]
    fn the_notices_start_with_the_title_logo() {
        let notices = game().notices();
        assert!(notices.starts_with(da_title_logo::NOTICE.trim()));
        assert!(notices.ends_with(&da_frontend::notices()));
    }

    #[test]
    fn with_no_sound_files_the_mix_is_silence_of_the_asked_length() {
        let game = game();
        assert_eq!(game.audio_rate(), AUDIO_RATE);
        game.set_minimized(true);
        game.set_minimized(false);
        assert_eq!(game.mix_audio(64), [0; 64 * 4]);
    }

    /// The status of the game after 2 s with `input` before each frame.
    fn hero_after(game: &Game, input: impl Fn(&Game, f64)) -> String {
        for step in 0..100 {
            let time = f64::from(step) * 20.0;
            input(game, time);
            game.frame(time);
        }
        game.status()
    }

    #[test]
    fn a_held_key_and_a_held_pad_button_walk_until_their_end() {
        let start = {
            let game = game();
            game.start(0).expect("zone 0");
            hero_after(&game, |_, _| {})
        };
        let key = game();
        key.start(0).expect("zone 0");
        let moved = hero_after(&key, |game, time| {
            game.key("ArrowDown", "ArrowDown", true, time);
        });
        assert_ne!(moved, start, "the hero walked down");
        key.release_keyboard(2000.0);

        let pad = game();
        pad.start(0).expect("zone 0");
        let mut buttons = vec![false; 17];
        buttons[13] = true;
        let moved_by_pad = hero_after(&pad, |game, time| {
            game.gamepad(0, buttons.clone(), vec![0.0; 4], time);
        });
        assert_eq!(moved_by_pad, moved, "the D-pad walks as the arrow");
        pad.gamepad_removed(0, 2000.0);
        assert!(pad.lock().gamepads.is_empty());
    }

    #[test]
    fn the_frame_tells_when_the_picture_changed() {
        let game = game();
        game.start(0).expect("zone 0");
        assert!(game.frame(0.0), "the first picture of the game");
        assert!(!game.frame(0.0), "nothing changed");
        assert_eq!(game.take_requests(), []);
    }

    #[test]
    fn the_hud_gives_the_map_item_and_the_log_names_it() {
        let game = game();
        game.start(0).expect("zone 0");
        assert_eq!(game.hud().inventory, Vec::<u16>::new());
        game.take_log();
        game.give_map();
        let inventory = game.hud().inventory;
        assert_eq!(inventory.len(), 1);
        assert_eq!(
            game.item_name(inventory[0]),
            "",
            "the test game has no names"
        );
        assert_eq!(game.take_log().len(), 1);
        assert_eq!(game.take_log(), Vec::<String>::new());
    }

    #[test]
    fn the_pointer_carries_an_item_and_puts_it_back() {
        let game = game();
        game.start(0).expect("zone 0");
        game.give_map();
        let mut time = 0.0;
        let mut wait = |until: f64| {
            while time < until {
                time += 20.0;
                game.frame(time);
            }
        };
        wait(5000.0);
        // The first item of the list of the original window.
        let (x, y) = (320, 20);
        game.pointer(PointerKind::Move, x, y, 5010.0);
        game.pointer(PointerKind::PrimaryDown, x, y, 5010.0);
        wait(5400.0);
        game.pointer(PointerKind::PrimaryUp, x, y, 5410.0);
        wait(5800.0);
        assert!(game.hides_cursor());
        let carried = game.hud().carried.expect("a carried item");
        assert_eq!(carried.item, game.hud().inventory[0]);
        game.pointer(PointerKind::Move, x + 10, y, 5810.0);
        wait(6000.0);
        let moved = game.hud().carried.expect("still carried");
        assert_eq!((moved.x, moved.y), (carried.x + 10, carried.y));
        game.pointer(PointerKind::Leave, x, y, 6010.0);
        game.pointer(PointerKind::PrimaryDown, x, y, 6020.0);
        game.pointer(PointerKind::PrimaryUp, x, y, 6410.0);
        wait(6800.0);
        assert!(!game.hides_cursor());
    }

    #[test]
    fn the_pictures_have_four_bytes_for_each_pixel_and_need_their_tiles() {
        let mut data = da_engine::test_game::game();
        let item_tile = data.tiles[3].clone();
        data.tiles.resize(2000, item_tile);
        let game = Game::with_play(Play::new(data, 0));
        game.start(0).expect("zone 0");
        let image = game.play_area(false).expect("the play area");
        assert_eq!(
            image.rgba.len(),
            usize::try_from(image.width * image.height * 4).expect("a small size")
        );
        let item = game.item_picture(3).expect("tile 3");
        assert_eq!((item.width, item.height), (32, 32));
        assert_eq!(item.rgba.len(), 32 * 32 * 4);
        let error = game.item_picture(2001).expect_err("no tile 2001");
        assert!(error.to_string().contains("2001"), "{error}");
    }

    #[test]
    fn a_file_that_is_no_world_opens_a_message() {
        let game = game();
        game.start(0).expect("zone 0");
        game.set_window_active(false, 0.0);
        game.set_window_active(true, 0.0);
        assert_eq!(game.hud().dialog, None);
        game.open_world(b"not a world", 10.0);
        assert!(game.hud().dialog.is_some());
        assert_eq!(
            game.take_log(),
            ["Abrir Mundo: the file is not a world file"]
        );
    }

    #[test]
    fn each_part_of_the_hud_goes_to_the_shell() {
        let hud = da_frontend::Hud {
            inventory: vec![7, 8],
            inventory_scroll: 1,
            weapon: Some(9),
            health_level: 2,
            health_points: 30,
            arrows: da_engine::Neighbors {
                up: true,
                down: false,
                left: true,
                right: false,
            },
            score: Some(500),
            text: Some(da_frontend::TextBubble {
                text: "Hola".to_owned(),
                anchor_x: 10,
                anchor_y: 20,
                scroll: 1,
                last_scroll: 2,
                item: None,
            }),
            found_item: Some(11),
            carried: Some(da_frontend::CarriedItem {
                item: 8,
                x: -3,
                y: 4,
            }),
            map: true,
            ended: Some(da_engine::GameEnd::Won),
            dialog: Some(vec!["Sí".to_owned()]),
            selected: None,
        };
        let lost = da_frontend::Hud {
            ended: Some(da_engine::GameEnd::Lost),
            ..da_frontend::Hud::default()
        };
        assert_eq!(
            Hud::from(hud),
            Hud {
                inventory: vec![7, 8],
                inventory_scroll: 1,
                weapon: Some(9),
                health_level: 2,
                health_points: 30,
                arrows: Arrows {
                    up: true,
                    down: false,
                    left: true,
                    right: false,
                },
                score: Some(500),
                text: Some(TextBubble {
                    text: "Hola".to_owned(),
                    anchor_x: 10,
                    anchor_y: 20,
                    scroll: 1,
                    last_scroll: 2,
                }),
                found_item: Some(11),
                carried: Some(CarriedItem {
                    item: 8,
                    x: -3,
                    y: 4,
                }),
                map: true,
                ended: Some(GameEnd::Won),
                dialog: Some(vec!["Sí".to_owned()]),
            }
        );
        assert_eq!(Hud::from(lost).ended, Some(GameEnd::Lost));
    }

    #[test]
    fn each_pointer_kind_has_its_action() {
        for (kind, action) in [
            (PointerKind::Move, PointerAction::Move),
            (PointerKind::PrimaryDown, PointerAction::PrimaryDown),
            (PointerKind::PrimaryUp, PointerAction::PrimaryUp),
            (PointerKind::SecondaryDown, PointerAction::SecondaryDown),
            (PointerKind::SecondaryUp, PointerAction::SecondaryUp),
            (PointerKind::Leave, PointerAction::Leave),
        ] {
            assert_eq!(PointerAction::from(kind), action);
        }
    }

    #[test]
    fn a_time_out_of_range_is_zero() {
        assert_eq!(duration(f64::NAN), Duration::ZERO);
        assert_eq!(duration(-5.0), Duration::ZERO);
        assert_eq!(duration(1500.0), Duration::from_millis(1500));
    }
}
