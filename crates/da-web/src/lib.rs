//! Desktop Adventures in a web browser. The page (`web/`) gives the bytes of the game
//! files that the player chose, the key, mouse and gamepad input with its time, and the
//! `requestAnimationFrame` times; [`WebGame`] runs the ticks that are due and gives the
//! RGBA pixels for a canvas. All times are milliseconds of the page clock
//! (`performance.now()`).

use std::collections::HashMap;
use std::time::Duration;

use da_formats::GameData;
use da_frontend::{
    AUDIO_RATE, Action, DRIVER_FILES, HELP_FILE, MAX_VOLUME, MENU_KEYS, Play, Request, Synthesizer,
    TOGGLES, Toggle, Volume, help_lines,
};
use da_input::{
    Change, ControlKind, Device, GamepadPoller, GamepadStyle, PointerAction, PointerEvent,
    Transition, w3c_key,
};
use wasm_bindgen::prelude::*;

mod dialogs;
mod modern;

/// The device of the buttons of the page, for example "Give test items".
const PAGE: Device = Device::program(0);

#[wasm_bindgen]
pub struct WebGame {
    play: Play,
    /// The gamepads by their W3C `Gamepad.index`.
    gamepads: HashMap<u32, GamepadPoller>,
    /// The file of the last "Guardar Mundo", for the page to download.
    world_file: Option<Vec<u8>>,
    /// "Abrir Mundo" asks the page for a file.
    open_world: bool,
    /// The terrain of each zone that [`WebGame::zone_terrain`] gave.
    terrains: HashMap<u16, Option<da_frontend::Terrain>>,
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
        let game = GameData::from_bytes(daw, exe)?;
        Ok(Self {
            play: Play::new(game, first_zone),
            gamepads: HashMap::new(),
            world_file: None,
            open_world: false,
            terrains: HashMap::new(),
        })
    }

    #[must_use]
    pub fn last_zone(&self) -> u16 {
        self.play.last_zone()
    }

    #[must_use]
    pub fn zone(&self) -> u16 {
        self.play.zone()
    }

    /// # Errors
    /// Returns an error when the zone does not exist or has no free cell.
    pub fn start(&mut self, zone: u16) -> Result<(), JsError> {
        self.play.start(zone).map_err(|error| JsError::new(&error))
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

    /// "Nuevo Mundo" as the menu gives it (Ctrl+N), at `time_ms` (the page clock): during a
    /// game, the Yes/No question first.
    pub fn new_world_command(&mut self, time_ms: f64) {
        self.play.new_world_command(duration(time_ms));
    }

    /// Sets the size of the next new world: 1 is the smallest, 3 the largest.
    pub fn set_world_size(&mut self, size: u16) {
        self.play.set_world_size(size);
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

    #[must_use]
    pub fn world_size(&self) -> u16 {
        self.play.world_size()
    }

    /// The combat difficulty, 1 (easy) to 100 (hard).
    #[must_use]
    pub fn difficulty(&self) -> u16 {
        self.play.difficulty()
    }

    /// Sets the combat difficulty, kept in 1 to 100; the profile keeps it.
    pub fn set_difficulty(&mut self, difficulty: u16) {
        self.play.set_difficulty(difficulty);
    }

    /// The interval of the game timer in milliseconds: a smaller interval is a faster game.
    #[must_use]
    pub fn tick_length_ms(&self) -> u32 {
        u32::try_from(self.play.tick_length().as_millis()).unwrap_or(u32::MAX)
    }

    /// Sets the interval of the game timer in milliseconds, kept in the range of the + and
    /// − keys (96 to 185); the profile keeps it.
    pub fn set_tick_length_ms(&mut self, millis: u32) {
        self.play
            .set_tick_length(Duration::from_millis(u64::from(millis)));
    }

    /// Starts a game in a debug world: the goal zone is right of the start zone.
    ///
    /// # Errors
    /// Returns an error when no seed gives a debug world.
    pub fn start_debug_world(&mut self) -> Result<(), JsError> {
        self.play
            .start_debug_world()
            .map_err(|error| JsError::new(&error))
    }

    /// Gives a key event: its `code` and `key`, and whether it went down (also for a
    /// repeat) or up. Returns whether the key means something to the game.
    pub fn key(&mut self, code: &str, key: &str, down: bool, time_ms: f64) -> bool {
        let (code, character) = w3c_key(code, key);
        let change = if down { Change::Down } else { Change::Up };
        let used = self
            .play
            .key(Device::KEYBOARD, code, character, change, duration(time_ms));
        self.take_requests();
        used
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

    /// Tells the game that the page got (`active`) or lost the focus. The original pauses
    /// while its window is not active.
    pub fn set_window_active(&mut self, active: bool, time_ms: f64) {
        self.play.set_window_active(active, duration(time_ms));
    }

    /// Gives a mouse event: `action` is a name of [`PointerAction::NAMES`], and (`x`,
    /// `y`) is a pixel of the picture. Returns whether the action has that name.
    pub fn pointer(&mut self, action: &str, x: i32, y: i32, time_ms: f64) -> bool {
        let Some(action) = PointerAction::from_name(action) else {
            return false;
        };
        self.play.pointer(PointerEvent {
            device: Device::MOUSE,
            action,
            x,
            y,
            time: duration(time_ms),
        });
        true
    }

    /// Gives a poll of a gamepad with the W3C standard mapping: `index` is its
    /// `Gamepad.index`, `buttons` holds 1 for each pressed button, and `axes` the axes,
    /// in the order of the standard mapping.
    pub fn gamepad(&mut self, index: u32, buttons: &[u8], axes: &[f32], time_ms: f64) {
        let pressed: Vec<bool> = buttons.iter().map(|&button| button != 0).collect();
        let device = Device::gamepad(index);
        let events =
            self.gamepads
                .entry(index)
                .or_default()
                .poll(device, &pressed, axes, duration(time_ms));
        for event in events {
            self.play.control(event);
        }
    }

    /// Ends all that a gamepad holds, when it goes away.
    pub fn gamepad_removed(&mut self, index: u32, time_ms: f64) {
        self.gamepads.remove(&index);
        self.play
            .release_device(Device::gamepad(index), duration(time_ms));
    }

    /// The controls of each action: of the keyboard when `gamepad_id` is empty, else of a
    /// gamepad with this W3C `Gamepad.id`, with the button names of its maker.
    #[must_use]
    pub fn help(&self, gamepad_id: &str) -> Vec<web_help::HelpEntry> {
        let (kind, style) = if gamepad_id.is_empty() {
            (ControlKind::Keyboard, GamepadStyle::Generic)
        } else {
            (ControlKind::Gamepad, GamepadStyle::from_name(gamepad_id))
        };
        let menu_keys = MENU_KEYS
            .iter()
            .filter(|_| kind == ControlKind::Keyboard)
            .map(|(key, text)| (vec![(*key).to_owned()], (*text).to_owned()));
        help_lines(self.play.bindings(), kind, style)
            .into_iter()
            .chain(menu_keys)
            .map(|(labels, text)| web_help::HelpEntry { labels, text })
            .collect()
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

    /// The licenses of the data of other projects in the program.
    #[must_use]
    pub fn notices() -> String {
        da_frontend::notices()
    }

    /// The names of the music synthesizers.
    #[must_use]
    pub fn synthesizer_names() -> Vec<String> {
        Synthesizer::ALL
            .iter()
            .map(|synthesizer| synthesizer.name().to_owned())
            .collect()
    }

    /// The name of the music synthesizer.
    #[must_use]
    pub fn synthesizer(&self) -> String {
        self.play.synthesizer().name().to_owned()
    }

    /// Selects the music synthesizer by its name; the profile keeps it.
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

    /// Counts a frame at `time_ms` (the `requestAnimationFrame` time), runs the ticks
    /// that are due, and returns whether the picture changed.
    pub fn frame(&mut self, time_ms: f64) -> bool {
        self.play.count_frame(duration(time_ms));
        self.take_requests();
        self.play.advance_to(duration(time_ms))
    }

    pub fn give_map(&mut self) {
        self.page_action(Action::GiveMap);
    }

    pub fn give_test_items(&mut self) {
        self.page_action(Action::TestItems);
    }

    /// A press and a release of `action` from a control of the page.
    fn page_action(&mut self, action: Action) {
        for change in [Change::Down, Change::Up] {
            self.play.input(Transition {
                device: PAGE,
                action,
                change,
                time: Duration::ZERO,
            });
        }
    }

    #[must_use]
    pub fn status(&self) -> String {
        self.play.status()
    }

    #[must_use]
    pub fn hides_cursor(&self) -> bool {
        self.play.hides_cursor()
    }

    pub fn take_log(&mut self) -> Vec<String> {
        self.play.take_log()
    }

    /// The names of the volume controls: `Overall`, `Music` and `Effects`.
    #[must_use]
    pub fn volume_names() -> Vec<String> {
        Volume::CONTROLS
            .iter()
            .map(|control| control.name().to_owned())
            .collect()
    }

    /// The highest percent of a volume control: the sounds are as loud as in the original.
    #[must_use]
    pub fn max_volume() -> u8 {
        MAX_VOLUME
    }

    /// The percent of the volume control `name`.
    ///
    /// # Errors
    /// Returns an error when no volume control has the name.
    pub fn volume(&self, name: &str) -> Result<u8, JsError> {
        Ok(self.play.volume(volume_control(name)?))
    }

    /// Sets the volume control `name`; the profile keeps it.
    ///
    /// # Errors
    /// Returns an error when no volume control has the name.
    pub fn set_volume(&mut self, name: &str, percent: u8) -> Result<(), JsError> {
        self.play.set_volume(volume_control(name)?, percent);
        Ok(())
    }

    /// The names of all toggles, in the order of the central list.
    #[must_use]
    pub fn toggle_names() -> Vec<String> {
        TOGGLES.iter().map(|info| info.name.to_owned()).collect()
    }

    /// # Errors
    /// Returns an error when no toggle has the name.
    pub fn toggle_description(name: &str) -> Result<String, JsError> {
        let toggle: Toggle = name.parse()?;
        let info = toggle.info();
        Ok(format!(
            "{} (key {})",
            info.description,
            info.key.to_ascii_uppercase()
        ))
    }

    /// # Errors
    /// Returns an error when no toggle has the name.
    pub fn toggle_on(&self, name: &str) -> Result<bool, JsError> {
        Ok(self.play.toggles().is_on(name.parse()?))
    }

    /// # Errors
    /// Returns an error when no toggle has the name.
    pub fn set_toggle(&mut self, name: &str, on: bool) -> Result<(), JsError> {
        self.play.set_toggle(name.parse()?, on);
        Ok(())
    }

    /// The picture as a canvas `ImageData`.
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of the zone.
    pub fn picture(&self) -> Result<web_image::Picture, JsError> {
        web_image::Picture::new(self.play.picture()?)
    }
}

mod web_image {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(getter_with_clone)]
    pub struct Picture {
        pub width: u32,
        pub height: u32,
        pub rgba: Vec<u8>,
    }

    impl Picture {
        pub(crate) fn new(picture: da_frontend::Picture) -> Result<Self, JsError> {
            Ok(Self {
                width: u32::try_from(picture.width)?,
                height: u32::try_from(picture.height)?,
                rgba: picture.rgba,
            })
        }
    }
}

mod web_help {
    use wasm_bindgen::prelude::*;

    /// The labels of the controls of one action, and the text of the action.
    #[wasm_bindgen(getter_with_clone)]
    pub struct HelpEntry {
        pub labels: Vec<String>,
        pub text: String,
    }
}

fn volume_control(name: &str) -> Result<Volume, JsError> {
    Volume::CONTROLS
        .into_iter()
        .find(|control| control.name() == name)
        .ok_or_else(|| JsError::new(&format!("no volume control {name}")))
}

/// A time of the page clock. A time that is not a number or is before zero is zero.
fn duration(time_ms: f64) -> Duration {
    Duration::try_from_secs_f64(time_ms / 1000.0).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> WebGame {
        web_game(da_engine::test_game::game())
    }

    fn web_game(game: GameData) -> WebGame {
        WebGame {
            play: Play::new(game, 0),
            gamepads: HashMap::new(),
            world_file: None,
            open_world: false,
            terrains: HashMap::new(),
        }
    }

    #[test]
    fn only_keys_with_an_action_are_used() {
        let mut game = game();
        assert!(game.key("KeyA", "q", true, 0.0));
        assert!(game.key("BracketRight", "+", true, 0.0));
        assert!(game.key("Digit3", "3", true, 0.0));
        assert!(!game.key("Digit0", "0", true, 0.0));
        assert!(!game.key("KeyQ", "q", true, 0.0));
        assert!(game.key("Semicolon", "M", true, 0.0));
        assert!(game.toggle_on("smooth-movement").unwrap());
    }

    #[test]
    fn help_names_the_buttons_of_the_gamepad() {
        let game = game();
        let help = game.help("054c-0ce6-DualSense Wireless Controller");
        let attack = help
            .iter()
            .find(|entry| entry.text.starts_with("attack, take"))
            .unwrap();
        assert_eq!(attack.labels, ["✕", "□", "R2"]);
        let keys = game.help("");
        assert!(
            keys.iter()
                .any(|entry| entry.labels.first().is_some_and(|label| label == "Space"))
        );
    }

    /// A game in zone 0 of the test game, with the tiles that the ring around the zone
    /// needs.
    fn modern_game() -> WebGame {
        use da_formats::tile::{TILE_PIXELS, Tile};

        let mut data = da_engine::test_game::game();
        data.tiles.resize_with(200, || Tile {
            flags: 0,
            pixels: Box::new([5; TILE_PIXELS]),
        });
        let mut game = web_game(data);
        game.set_ui_mode("modern").unwrap();
        game.start(0).unwrap();
        for step in 1..=50 {
            game.frame(f64::from(step) * 50.0);
        }
        game
    }

    #[test]
    fn the_modern_mode_gives_the_play_area_with_its_ring() {
        let mut game = modern_game();
        assert_eq!(game.ui_mode(), "modern");
        let ring = game.play_area_ring(false).unwrap();
        assert_eq!((ring.width, ring.height), (352, 352));
        assert_eq!(WebGame::ring_size(), ring.width);
        assert_eq!(ring.style, "fog");
        let zone = ring.zone.expect("a zone");
        assert_eq!(zone.edge_up, "wall");
        let view = game.play_area(false).unwrap();
        assert_eq!(view.width, WebGame::play_area_size());
        assert!(
            game.world_map().is_none(),
            "a game in a zone has no world map"
        );
    }

    #[test]
    fn the_controls_of_the_modern_mode_reach_the_game_and_the_page() {
        let mut game = modern_game();
        assert_eq!(game.ui_context(), "game");
        assert!(game.key("KeyJ", "j", true, 3000.0));
        assert_eq!(game.take_ui_actions(), ["journal"]);
        assert!(game.ui_action("pause", true, 3100.0));
        assert!(game.ui_action("pause", false, 3150.0));
        game.frame(3400.0);
        assert!(game.paused());
        assert!(game.hud().paused);
        assert!(!game.ui_action("fly", true, 3500.0));
    }

    #[test]
    fn the_bindings_show_in_the_key_style() {
        let game = game();
        let bindings = game.bindings("mac-symbols", "").unwrap();
        let push = bindings.iter().find(|row| row.action == "push").unwrap();
        assert_eq!(push.keyboard_prompt.as_ref().unwrap().caps, ["⇧"]);
        assert!(push.is_default);
        let chord = WebGame::key_chord("KeyW", false, true, "names")
            .unwrap()
            .unwrap();
        assert_eq!(
            (chord.symbol.as_str(), chord.caps.as_slice()),
            (
                "shift+key/KeyW",
                ["Shift".to_owned(), "W".to_owned()].as_slice()
            )
        );
        let shift = WebGame::key_chord("ShiftLeft", false, true, "names")
            .unwrap()
            .unwrap();
        assert_eq!(shift.symbol, "key/ShiftLeft");
        let south = WebGame::gamepad_chord(0, "054c-0ce6-DualSense").unwrap();
        assert_eq!(
            (south.symbol.as_str(), south.device.as_str()),
            ("gamepad/south", "gamepad")
        );
        assert!(WebGame::gamepad_chord(99, "").is_none());
        assert!(
            WebGame::debug_tools()
                .iter()
                .any(|tool| tool.name == "next-zone")
        );
    }
}
