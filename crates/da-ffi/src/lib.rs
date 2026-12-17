//! Desktop Adventures for a native app shell (the Swift app of iOS, iPadOS, tvOS and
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
    AUDIO_RATE, Action, Autoplay, BENCHMARK_SEEDS, DRIVER_FILES, HELP_FILE, MAX_VOLUME, MENU_KEYS, Play, Request, Synthesizer,
    TOGGLES, Toggle, Volume, help_lines,
};
use da_input::{
    Change, ControlKind, Device, GamepadPoller, GamepadStyle, PointerAction, PointerEvent,
    Transition, w3c_key,
};

mod ui;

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

/// Something that only the shell can do, for a menu command of the original.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ShellRequest {
    /// "Escóndeme": minimize or hide the window. The game pauses.
    Minimize,
    /// "Salir": end the program, after [`Game::exit`] and a save of the profile.
    Quit,
    /// "Guardar Mundo": ask for a file with the name `name` first, and write `bytes`.
    SaveWorld { name: String, bytes: Vec<u8> },
    /// "Abrir Mundo": ask for a file, and give its bytes to [`Game::open_world`].
    OpenWorld,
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

/// The labels of the controls of one action, and the text of the action.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HelpEntry {
    pub labels: Vec<String>,
    pub text: String,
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
}

impl Inner {
    fn collect_requests(&mut self) {
        for request in self.play.take_requests() {
            self.requests.push(match request {
                Request::Minimize => ShellRequest::Minimize,
                Request::Quit => ShellRequest::Quit,
                Request::SaveWorld { name, bytes } => ShellRequest::SaveWorld {
                    name: name.to_owned(),
                    bytes,
                },
                Request::OpenWorld => ShellRequest::OpenWorld,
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
        let game = GameData::from_bytes(daw, exe).map_err(failed)?;
        let mut play = Play::new(game, first_zone);
        // RandomState has random keys of the system.
        let entropy = RandomState::new().hash_one(0_u8);
        play.set_world_seed(da_frontend::random_world_seed(entropy));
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

    /// The name of the help file of "Cómo Jugar" (F1), unpacked. Give the file, also in
    /// its packed form (`deskadv.hl_`), to [`Game::add_help_file`].
    #[must_use]
    pub fn help_file_name(&self) -> String {
        HELP_FILE.to_owned()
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

    /// The next `count` samples of the sounds and the music: mono, from -1 to 1.
    #[must_use]
    pub fn mix_audio(&self, count: u32) -> Vec<f32> {
        let mut samples = vec![0.0; usize::try_from(count).unwrap_or(0)];
        self.lock().play.mix_audio(&mut samples);
        samples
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

    /// The controls of each action: of the keyboard when `gamepad_name` is empty, else of
    /// a gamepad with this name, with the button names of its maker.
    #[must_use]
    pub fn help(&self, gamepad_name: &str) -> Vec<HelpEntry> {
        let (kind, style) = if gamepad_name.is_empty() {
            (ControlKind::Keyboard, GamepadStyle::Generic)
        } else {
            (ControlKind::Gamepad, GamepadStyle::from_name(gamepad_name))
        };
        let menu_keys = MENU_KEYS
            .iter()
            .filter(|_| kind == ControlKind::Keyboard)
            .map(|(key, text)| (vec![(*key).to_owned()], (*text).to_owned()));
        help_lines(self.lock().play.bindings(), kind, style)
            .into_iter()
            .chain(menu_keys)
            .map(|(labels, text)| HelpEntry { labels, text })
            .collect()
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
        assert!(game.key("KeyA", "q", true, 0.0));
        assert!(!game.key("KeyQ", "q", true, 0.0));
        assert!(game.key("Semicolon", "M", true, 0.0));
        assert!(
            game.toggles()
                .iter()
                .any(|toggle| toggle.name == "smooth-movement" && toggle.on)
        );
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
    fn a_time_out_of_range_is_zero() {
        assert_eq!(duration(f64::NAN), Duration::ZERO);
        assert_eq!(duration(-5.0), Duration::ZERO);
        assert_eq!(duration(1500.0), Duration::from_millis(1500));
    }
}
