//! Desktop Adventures in a web browser. The page (`web/`) gives the bytes of the game
//! files that the player chose, the key, mouse and gamepad input with its time, and the
//! `requestAnimationFrame` times; [`WebGame`] runs the ticks that are due, and its Rust UI
//! (`ui.rs`) draws the canvas. All times are milliseconds of the page clock
//! (`performance.now()`).

use std::collections::HashMap;
use std::time::Duration;

use da_formats::GameData;
use da_frontend::{
    AUDIO_RATE, Autoplay, BENCHMARK_SEEDS, DRIVER_FILES, HELP_FILE, Play, Request, Synthesizer,
};
use da_input::{Device, GamepadPoller};
use wasm_bindgen::prelude::*;

mod ui;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = Math, js_name = random)]
    fn math_random() -> f64;
}

/// A random number for the seed of the first world (`Math.random`).
#[cfg(target_arch = "wasm32")]
fn entropy() -> u64 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a number from 0 to 2^53"
    )]
    let value = (math_random() * 9_007_199_254_740_992.0) as u64;
    value
}

/// Outside a browser (the tests), the fixed first seed of `Play::new`.
#[cfg(not(target_arch = "wasm32"))]
const fn entropy() -> u64 {
    0
}

/// Gives the message of a panic to the page (`daShowPanic` of `web/main.js`): after a panic
/// the WebAssembly stops, and the page shows why.
fn show_panics() {
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = globalThis, js_name = daShowPanic)]
        fn show_panic(message: &str);
    }
    std::panic::set_hook(Box::new(|info| show_panic(&info.to_string())));
}

#[wasm_bindgen]
pub struct WebGame {
    play: Play,
    /// The gamepads by their W3C `Gamepad.index`.
    gamepads: HashMap<u32, GamepadPoller>,
    /// The file of the last "Guardar Mundo", for the page to download.
    world_file: Option<Vec<u8>>,
    /// "Abrir Mundo" asks the page for a file.
    open_world: bool,
    /// The Rust UI, after `ui_start` (`ui.rs`).
    ui: Option<ui::WebUi>,
    /// The scripted player of the benchmark (`?bench`), after [`WebGame::bench_start`].
    bench: Option<Autoplay>,
}

#[wasm_bindgen]
impl WebGame {
    /// Reads the game from the bytes of `desktop.daw` (or `.da_`) and `deskadv.exe` (or
    /// `.ex_`), and shows the start-up image. The arrows then start a game in
    /// `first_zone`.
    ///
    /// # Errors
    /// Returns an error when a file cannot be unpacked or decoded.
    #[wasm_bindgen(constructor)]
    pub fn new(daw: &[u8], exe: &[u8], first_zone: u16) -> Result<WebGame, JsError> {
        show_panics();
        let game = GameData::from_bytes(daw, exe)?;
        let mut play = Play::new(game, first_zone);
        play.set_world_seed(da_frontend::random_world_seed(entropy()));
        Ok(Self {
            play,
            gamepads: HashMap::new(),
            world_file: None,
            open_world: false,
            ui: None,
            bench: None,
        })
    }

    /// Starts a game in a new generated world, in its center zone.
    ///
    /// # Errors
    /// Returns an error when no seed gives a world.
    pub fn start_world(&mut self) -> Result<(), JsError> {
        self.play
            .start_world()
            .map_err(|error| JsError::new(&error))
    }

    /// The benchmark (`?bench`): starts the world of benchmark seed `index` (0 to
    /// [`WebGame::bench_seed_count`] - 1) with the scripted player of the native benchmark
    /// (`da_ui_rendering/tests/benchmark.rs`). Each frame then gives its input first.
    ///
    /// # Errors
    /// Returns an error when the index has no seed or the seed gives no world.
    pub fn bench_start(&mut self, index: usize) -> Result<i32, JsError> {
        let seed = *BENCHMARK_SEEDS
            .get(index)
            .ok_or_else(|| JsError::new("no benchmark seed with this index"))?;
        self.play.set_world_seed(seed);
        self.start_world()?;
        self.bench = Some(Autoplay::new(seed.unsigned_abs()));
        Ok(seed)
    }

    #[must_use]
    pub fn bench_seed_count() -> usize {
        BENCHMARK_SEEDS.len()
    }

    /// What the scripted player did, as JSON: the counts of `da_frontend::AutoplayStats`.
    #[must_use]
    pub fn bench_stats(&self) -> String {
        self.bench.as_ref().map_or_else(String::new, |bench| {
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
    pub fn bench_stop(&mut self) {
        self.bench = None;
    }

    /// Takes the options and the history of the world generator from the text of a
    /// `DESKADV.INI` file. An empty text gives the defaults of the original.
    pub fn load_profile(&mut self, text: &str) {
        self.play.load_profile(text);
    }

    /// The page is hidden (as a minimized window of the original) or shown again.
    pub fn set_minimized(&mut self, minimized: bool) {
        self.play.set_minimized(minimized);
    }

    /// The end of the program: the page calls it when it goes away, and then saves the
    /// profile.
    pub fn exit(&mut self) {
        self.play.exit();
    }

    /// The text of `DESKADV.INI` with the options and the history of now.
    #[must_use]
    pub fn profile_text(&self) -> String {
        self.play.profile_text()
    }

    /// A number that changes when [`WebGame::profile_text`] can change.
    #[must_use]
    pub fn profile_changes(&self) -> u64 {
        self.play.profile_changes()
    }

    /// The file of "Guardar Mundo" (Ctrl+G) once, if one came since the last call.
    pub fn take_world_file(&mut self) -> Option<Vec<u8>> {
        self.world_file.take()
    }

    /// The name that the save box of the original shows first.
    #[must_use]
    pub fn world_file_name() -> String {
        da_engine::world_file::DEFAULT_NAME.to_owned()
    }

    /// Whether "Abrir Mundo" (Ctrl+A) asked for a file since the last call. Give the bytes
    /// of the file to [`WebGame::open_world`].
    pub fn take_open_world(&mut self) -> bool {
        std::mem::take(&mut self.open_world)
    }

    /// The world file of the game now, to keep for a reload (`Play::world_file_now`);
    /// `None` when the game cannot be saved now.
    #[must_use]
    pub fn world_file_now(&self) -> Option<Vec<u8>> {
        self.play.world_file_now()
    }

    /// "Abrir Mundo" with the bytes of the file that the player chose.
    pub fn open_world(&mut self, bytes: &[u8], time_ms: f64) {
        self.play.open_world(bytes, duration(time_ms));
    }

    /// Keeps the requests that a page can serve. A page cannot minimize the window of the
    /// browser ("Escóndeme") or close itself ("Salir").
    fn take_requests(&mut self) {
        for request in self.play.take_requests() {
            match request {
                Request::SaveWorld { bytes, .. } => self.world_file = Some(bytes),
                Request::OpenWorld => self.open_world = true,
                Request::Minimize | Request::Quit => {}
            }
        }
    }

    /// Ends all keys, for example when the page loses the focus.
    pub fn release_keyboard(&mut self, time_ms: f64) {
        self.play
            .release_device(Device::KEYBOARD, duration(time_ms));
    }

    /// Ends all that a gamepad holds, when it goes away.
    pub fn gamepad_removed(&mut self, index: u32, time_ms: f64) {
        self.gamepads.remove(&index);
        self.play
            .release_device(Device::gamepad(index), duration(time_ms));
    }

    /// The names of the sound and music files that the game can use, in lowercase and
    /// unpacked. The page gives each file that it finds to [`WebGame::add_sound_file`],
    /// also in its packed form (for example `push.wa_` for `push.wav`).
    #[must_use]
    pub fn sound_files(&self) -> Vec<String> {
        self.play.sound_files()
    }

    /// Takes the sounds of a file of [`WebGame::sound_files`].
    ///
    /// # Errors
    /// Returns an error when the file cannot be unpacked or decoded.
    pub fn add_sound_file(&mut self, name: &str, bytes: &[u8]) -> Result<(), JsError> {
        self.play
            .add_sound_file(name, bytes)
            .map_err(|error| JsError::new(&error))
    }

    /// The names of the optional driver files, unpacked: `msadlib.drv` (Windows 3.1) and
    /// `sb16.vxd` (Windows 95). Give each file, also in its packed form (for example
    /// `msadlib.dr_`), to [`WebGame::add_driver_file`].
    #[must_use]
    pub fn driver_file_names() -> Vec<String> {
        DRIVER_FILES.map(str::to_owned).to_vec()
    }

    /// Takes a driver file of [`WebGame::driver_file_names`]: the instruments of the
    /// Windows 3.11 or Windows 95 synthesizer.
    ///
    /// # Errors
    /// Returns an error when the file is not that driver.
    pub fn add_driver_file(&mut self, name: &str, bytes: &[u8]) -> Result<(), JsError> {
        self.play
            .add_driver_file(name, bytes)
            .map_err(|error| JsError::new(&error))
    }

    /// The name of the SoundFont file of the modern synthesizer. The program does not
    /// contain it: when [`WebGame::sound_font_wanted`] is true, the page fetches it (`da-web`
    /// puts it in `pkg/`) and gives it to [`WebGame::add_sound_font`].
    #[must_use]
    pub fn sound_font_file_name() -> String {
        da_frontend::SOUND_FONT_FILE.to_owned()
    }

    /// Whether the modern synthesizer waits for its SoundFont.
    #[must_use]
    pub fn sound_font_wanted(&self) -> bool {
        self.play.sound_font_wanted()
    }

    /// Takes the SoundFont of the modern synthesizer, packed or not.
    ///
    /// # Errors
    /// Returns an error when the data is not a SoundFont 2 file.
    pub fn add_sound_font(&mut self, bytes: &[u8]) -> Result<(), JsError> {
        self.play
            .add_sound_font(bytes)
            .map_err(|error| JsError::new(&error))
    }

    /// Whether `?debug` can turn debug mode on: only in the build of the development
    /// server (feature `dev-tools`).
    #[must_use]
    pub fn debug_allowed() -> bool {
        cfg!(feature = "dev-tools")
    }

    /// The codes of the languages of the UI, for example `["en", "es"]`.
    #[must_use]
    pub fn languages() -> Vec<String> {
        da_i18n::Language::ALL
            .iter()
            .map(|language| language.code().to_owned())
            .collect()
    }

    /// The text `id` of the page (a `web-` message of the Fluent files) in the language with
    /// the code `language` (else English), with `values[i]` for the variable `names[i]`. A
    /// value that is a number is a number for Fluent (for plural forms).
    #[must_use]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "wasm-bindgen gives arrays as owned vectors"
    )]
    pub fn page_text(language: &str, id: &str, names: Vec<String>, values: Vec<String>) -> String {
        let language = da_i18n::Language::from_code(language).unwrap_or(da_i18n::Language::English);
        let values: Vec<(&str, da_i18n::Value<'_>)> = names
            .iter()
            .zip(&values)
            .map(|(name, value)| {
                let value = value
                    .parse::<f64>()
                    .map_or(da_i18n::Value::Text(value), da_i18n::Value::Number);
                (name.as_str(), value)
            })
            .collect();
        da_i18n::text_in_with(language, id, &values)
    }

    /// Selects the music synthesizer by its name, only in debug mode; the profile keeps it.
    ///
    /// # Errors
    /// Returns an error when no synthesizer has that name.
    pub fn set_synthesizer(&mut self, name: &str) -> Result<(), JsError> {
        let synthesizer = Synthesizer::named(name)
            .ok_or_else(|| JsError::new(&format!("no synthesizer {name}")))?;
        self.play.set_synthesizer(synthesizer);
        Ok(())
    }

    /// The name of the help file of "Cómo Jugar" (F1), unpacked. Give the file, also in
    /// its packed form (`deskadv.hl_`), to [`WebGame::add_help_file`].
    #[must_use]
    pub fn help_file_name() -> String {
        HELP_FILE.to_owned()
    }

    /// Takes the help file of "Cómo Jugar" (F1).
    ///
    /// # Errors
    /// Returns an error when the file cannot be unpacked or read.
    pub fn add_help_file(&mut self, bytes: &[u8]) -> Result<(), JsError> {
        self.play
            .add_help_file(bytes)
            .map_err(|error| JsError::new(&error))
    }

    /// The rate of the samples of [`WebGame::mix_audio`], in samples a second.
    #[must_use]
    pub fn audio_rate() -> u32 {
        AUDIO_RATE
    }

    /// The next `count` samples of the sounds and the music: mono, from -1 to 1.
    pub fn mix_audio(&mut self, count: usize) -> Vec<f32> {
        let mut samples = vec![0.0; count];
        self.play.mix_audio(&mut samples);
        samples
    }

    /// Debug mode only (`?debug&speech`): opens a long speech (`Play::debug_show_text`).
    pub fn debug_show_text(&mut self, text: &str) {
        self.play.debug_show_text(text);
    }

    pub fn take_log(&mut self) -> Vec<String> {
        let mut lines = self.play.take_log();
        lines.extend(self.take_ui_log());
        lines
    }
}

/// A time of the page clock. A time that is not a number or is before zero is zero.
fn duration(time_ms: f64) -> Duration {
    Duration::try_from_secs_f64(time_ms / 1000.0).unwrap_or_default()
}
