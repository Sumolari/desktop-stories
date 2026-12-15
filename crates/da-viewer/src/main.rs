use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use da_engine::window::CLIENT;
use da_formats::GameData;
use da_frontend::{
    AUDIO_RATE, DRIVER_FILES, HELP_FILE, Picture, Play, Request, gamepad_help, key_help,
};
use da_input::{
    Axis, Change, Control, ControlEvent, Device, GamepadButton, GamepadStyle, KeyCode,
    PointerAction, PointerEvent, StickReader,
};
use sdl3::GamepadSubsystem;
use sdl3::audio::{AudioFormat, AudioSpec, AudioStreamOwner};
use sdl3::dialog::{self, DialogFileFilter};
use sdl3::event::{Event, WindowEvent};
use sdl3::gamepad::{self, Gamepad};
use sdl3::keyboard::{KeyboardState, Mod, Scancode};
use sdl3::mouse::{MouseButton, MouseUtil};
use sdl3::pixels::{Color, PixelFormat};
use sdl3::render::{ScaleMode, Texture, TextureCreator, WindowCanvas};
use sdl3::sys::render::SDL_LOGICAL_PRESENTATION_LETTERBOX;
use sdl3::video::WindowContext;

const USAGE: &str = "usage: da-viewer <daw-file> <exe-file> [zone-number]
       da-viewer --notices

Without a zone number the window shows the start-up image first, and the arrows start
zone 0. Texts of the game and results of the keys show in the terminal. Gamepads work
too; the terminal shows their buttons when they connect.
The options, the games won and the history of the world generator stay in DESKADV.INI,
in the folder of the exe file.
The sound and music files (packed as `.wa_` and `.mi_` or not) and the help file
(`deskadv.hl_` or `deskadv.hlp`) are read from the folder of the daw file. Put there also
`msadlib.drv` (Windows 3.1) or `sb16.vxd` (Windows 95) for the instruments of those music
synthesizers (key Y selects the synthesizer).
Close the window to quit.
`--notices` shows the licenses of the data of other projects in the program.
Keys of the game: ";

/// The window shows the client area of the main window of the original at twice its size.
const WINDOW_SCALE: u32 = 2;

/// A window size for `pixels` pixels of the picture.
fn window_size(pixels: i32) -> u32 {
    u32::try_from(pixels).unwrap_or(0) * WINDOW_SCALE
}

/// The shortest time of one frame. With vsync, presenting a frame waits for the screen
/// refresh, so frames are longer; without vsync, this limit keeps the loop from using a
/// whole processor core.
const MIN_FRAME_TIME: Duration = Duration::from_millis(2);
/// The SDL scancodes of the keys that `da-input` knows by place.
const SCANCODES: [(Scancode, KeyCode); 96] = [
    (Scancode::A, KeyCode::KeyA),
    (Scancode::B, KeyCode::KeyB),
    (Scancode::C, KeyCode::KeyC),
    (Scancode::D, KeyCode::KeyD),
    (Scancode::E, KeyCode::KeyE),
    (Scancode::F, KeyCode::KeyF),
    (Scancode::G, KeyCode::KeyG),
    (Scancode::H, KeyCode::KeyH),
    (Scancode::I, KeyCode::KeyI),
    (Scancode::J, KeyCode::KeyJ),
    (Scancode::K, KeyCode::KeyK),
    (Scancode::L, KeyCode::KeyL),
    (Scancode::M, KeyCode::KeyM),
    (Scancode::N, KeyCode::KeyN),
    (Scancode::O, KeyCode::KeyO),
    (Scancode::P, KeyCode::KeyP),
    (Scancode::Q, KeyCode::KeyQ),
    (Scancode::R, KeyCode::KeyR),
    (Scancode::S, KeyCode::KeyS),
    (Scancode::T, KeyCode::KeyT),
    (Scancode::U, KeyCode::KeyU),
    (Scancode::V, KeyCode::KeyV),
    (Scancode::W, KeyCode::KeyW),
    (Scancode::X, KeyCode::KeyX),
    (Scancode::Y, KeyCode::KeyY),
    (Scancode::Z, KeyCode::KeyZ),
    (Scancode::_0, KeyCode::Digit0),
    (Scancode::_1, KeyCode::Digit1),
    (Scancode::_2, KeyCode::Digit2),
    (Scancode::_3, KeyCode::Digit3),
    (Scancode::_4, KeyCode::Digit4),
    (Scancode::_5, KeyCode::Digit5),
    (Scancode::_6, KeyCode::Digit6),
    (Scancode::_7, KeyCode::Digit7),
    (Scancode::_8, KeyCode::Digit8),
    (Scancode::_9, KeyCode::Digit9),
    (Scancode::Up, KeyCode::ArrowUp),
    (Scancode::Down, KeyCode::ArrowDown),
    (Scancode::Left, KeyCode::ArrowLeft),
    (Scancode::Right, KeyCode::ArrowRight),
    (Scancode::Home, KeyCode::Home),
    (Scancode::End, KeyCode::End),
    (Scancode::PageUp, KeyCode::PageUp),
    (Scancode::PageDown, KeyCode::PageDown),
    (Scancode::Insert, KeyCode::Insert),
    (Scancode::Delete, KeyCode::Delete),
    (Scancode::Space, KeyCode::Space),
    (Scancode::Return, KeyCode::Enter),
    (Scancode::Escape, KeyCode::Escape),
    (Scancode::Tab, KeyCode::Tab),
    (Scancode::Backspace, KeyCode::Backspace),
    (Scancode::LShift, KeyCode::ShiftLeft),
    (Scancode::RShift, KeyCode::ShiftRight),
    (Scancode::LCtrl, KeyCode::ControlLeft),
    (Scancode::RCtrl, KeyCode::ControlRight),
    (Scancode::LAlt, KeyCode::AltLeft),
    (Scancode::RAlt, KeyCode::AltRight),
    (Scancode::LGui, KeyCode::MetaLeft),
    (Scancode::RGui, KeyCode::MetaRight),
    (Scancode::Kp0, KeyCode::Numpad0),
    (Scancode::Kp1, KeyCode::Numpad1),
    (Scancode::Kp2, KeyCode::Numpad2),
    (Scancode::Kp3, KeyCode::Numpad3),
    (Scancode::Kp4, KeyCode::Numpad4),
    (Scancode::Kp5, KeyCode::Numpad5),
    (Scancode::Kp6, KeyCode::Numpad6),
    (Scancode::Kp7, KeyCode::Numpad7),
    (Scancode::Kp8, KeyCode::Numpad8),
    (Scancode::Kp9, KeyCode::Numpad9),
    (Scancode::KpEnter, KeyCode::NumpadEnter),
    (Scancode::KpPlus, KeyCode::NumpadAdd),
    (Scancode::KpMinus, KeyCode::NumpadSubtract),
    (Scancode::KpPeriod, KeyCode::NumpadDecimal),
    (Scancode::Minus, KeyCode::Minus),
    (Scancode::Equals, KeyCode::Equal),
    (Scancode::LeftBracket, KeyCode::BracketLeft),
    (Scancode::RightBracket, KeyCode::BracketRight),
    (Scancode::Semicolon, KeyCode::Semicolon),
    (Scancode::Apostrophe, KeyCode::Quote),
    (Scancode::Comma, KeyCode::Comma),
    (Scancode::Period, KeyCode::Period),
    (Scancode::Slash, KeyCode::Slash),
    (Scancode::Backslash, KeyCode::Backslash),
    (Scancode::Grave, KeyCode::Backquote),
    (Scancode::F1, KeyCode::F1),
    (Scancode::F2, KeyCode::F2),
    (Scancode::F3, KeyCode::F3),
    (Scancode::F4, KeyCode::F4),
    (Scancode::F5, KeyCode::F5),
    (Scancode::F6, KeyCode::F6),
    (Scancode::F7, KeyCode::F7),
    (Scancode::F8, KeyCode::F8),
    (Scancode::F9, KeyCode::F9),
    (Scancode::F10, KeyCode::F10),
    (Scancode::F11, KeyCode::F11),
    (Scancode::F12, KeyCode::F12),
];
/// The full travel of an SDL stick or trigger axis.
const AXIS_RANGE: f32 = 32_767.0;

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

/// An open SDL gamepad: SDL gives its events only while it is open.
struct OpenGamepad {
    _gamepad: Gamepad,
    sticks: StickReader,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("da-viewer: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--notices"] {
        println!("{}", da_frontend::notices());
        return Ok(());
    }
    let (daw, exe, first_zone) = match args.as_slice() {
        [daw, exe] => (daw, exe, None),
        [daw, exe, zone] => (daw, exe, Some(zone.parse::<u16>()?)),
        _ => {
            let help = key_help(&da_frontend::default_bindings());
            return Err(format!("{USAGE}{help}.").into());
        }
    };
    let read = |path: &str| fs::read(path).map_err(|error| format!("{path}: {error}"));
    let game = GameData::from_bytes(&read(daw)?, &read(exe)?)?;
    let mut play = new_play(game, first_zone.unwrap_or(0));
    let profile_path = Path::new(exe).with_file_name(PROFILE_FILE);
    match fs::read(&profile_path) {
        Ok(bytes) => play.load_profile(&String::from_utf8_lossy(&bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => play.load_profile(""),
        Err(error) => return Err(format!("{}: {error}", profile_path.display()).into()),
    }
    let mut profile_saver = ProfileSaver::new(profile_path, &play);
    load_sounds_and_help(&mut play, Path::new(daw), &read(exe)?);
    print_toggles(&play);
    match first_zone {
        Some(zone) => play.start(zone)?,
        None => play.start_world()?,
    }

    let sdl = sdl3::init()?;
    let window = sdl
        .video()?
        .window(
            "da-viewer",
            window_size(CLIENT.width()),
            window_size(CLIENT.height()),
        )
        .position_centered()
        .resizable()
        .build()?;
    // The renderer reads this hint when it is made: then each present waits for the
    // screen refresh, so the window shows one frame for each refresh.
    if !sdl3::hint::set("SDL_RENDER_VSYNC", "1") {
        eprintln!("da-viewer: cannot ask for vsync; frames are limited to one each 2 ms");
    }
    let mut canvas = window.into_canvas();
    let texture_creator = canvas.texture_creator();
    let gamepads = sdl.gamepad()?;
    let mut open_gamepads: HashMap<u32, OpenGamepad> = HashMap::new();
    let mut events = sdl.event_pump()?;
    let mouse = sdl.mouse();
    let (audio, files) = (open_audio(&sdl), FileBoxes::new());

    let mut texture = None;
    let start = Instant::now();
    loop {
        for event in events.poll_iter() {
            if matches!(event, Event::Quit { .. }) {
                return profile_saver.exit(&mut play);
            }
            focus_event(&mut play, &event);
            if let Some(pointer) = pointer_event(&event, &canvas) {
                play.pointer(pointer);
            } else if let Some((code, character, change, time)) = key_event(&event) {
                play.key(Device::KEYBOARD, code, character, change, time);
            } else {
                gamepad_event(&mut play, &gamepads, &mut open_gamepads, &event);
            }
        }

        let now = Instant::now();
        play.count_frame(now.duration_since(start));
        // The same clock as the event times (SDL_GetTicksNS), in milliseconds.
        let time = Duration::from_millis(sdl3::timer::ticks());
        // In case a key event was lost, for example when the window lost the focus.
        let num_lock = sdl.keyboard().mod_state().contains(Mod::NUMMOD);
        let keyboard = events.keyboard_state();
        play.release_controls(
            Device::KEYBOARD,
            |control| match control {
                Control::Key(code) => !key_down(&keyboard, code, num_lock),
                _ => false,
            },
            time,
        );
        let redraw = play.advance_to(time);
        show_cursor(&mouse, &play);
        if serve_requests(&mut play, &mut canvas, audio.as_ref(), &files, time) {
            return profile_saver.save(&play);
        }
        profile_saver.save_if_changed(&play)?;
        for line in play.take_log() {
            println!("{line}");
        }
        if redraw || texture.is_none() {
            canvas
                .window_mut()
                .set_title(&format!("da-viewer - {}", play.status()))?;
            let picture = play.picture()?;
            texture = Some(upload(&mut canvas, &texture_creator, &picture)?);
        }
        if let Some(texture) = &texture {
            present(&mut canvas, texture)?;
        }
        std::thread::sleep(MIN_FRAME_TIME.saturating_sub(now.elapsed()));
    }
}

/// Gives the next samples to the audio stream, and does what the game asks of the front
/// end. Returns true when the game asks to quit.
fn serve_requests(
    play: &mut Play,
    canvas: &mut WindowCanvas,
    audio: Option<&AudioStreamOwner>,
    files: &FileBoxes,
    time: Duration,
) -> bool {
    if let Some(audio) = audio {
        feed_audio(play, audio);
    }
    for request in play.take_requests() {
        match request {
            Request::Minimize => {
                canvas.window_mut().minimize();
            }
            Request::Quit => return true,
            Request::SaveWorld { name, bytes } => files.save(canvas, name, bytes),
            Request::OpenWorld => files.open(canvas),
        }
    }
    files.serve(play, time);
    false
}

/// The file boxes of "Guardar Mundo" and "Abrir Mundo". SDL gives the choice later, and
/// maybe on another thread, so it comes back through a channel.
struct FileBoxes {
    sender: mpsc::Sender<FileChoice>,
    receiver: mpsc::Receiver<FileChoice>,
}

enum FileChoice {
    Save(PathBuf, Vec<u8>),
    Open(PathBuf),
}

/// The filters of the file boxes of the original (strings `0xE006` and `0xE007`).
const WORLD_FILTERS: [DialogFileFilter<'static>; 2] = [
    DialogFileFilter {
        name: "Archivos de Mundo (*.wld)",
        pattern: "wld",
    },
    DialogFileFilter {
        name: "Todos los archivos (*.*)",
        pattern: "*",
    },
];

impl FileBoxes {
    fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { sender, receiver }
    }

    fn save(&self, canvas: &WindowCanvas, name: &str, bytes: Vec<u8>) {
        let sender = self.sender.clone();
        let start = std::env::current_dir().map(|folder| folder.join(name)).ok();
        let shown = dialog::show_save_file_dialog(
            &WORLD_FILTERS,
            start,
            canvas.window(),
            Box::new(move |result, _| {
                if let Ok(Some(path)) = result.map(|paths| paths.into_iter().next()) {
                    sender.send(FileChoice::Save(path, bytes)).ok();
                }
            }),
        );
        if let Err(error) = shown {
            eprintln!("da-viewer: no save box: {error}");
        }
    }

    fn open(&self, canvas: &WindowCanvas) {
        let sender = self.sender.clone();
        let shown = dialog::show_open_file_dialog(
            &WORLD_FILTERS,
            std::env::current_dir().ok(),
            false,
            canvas.window(),
            Box::new(move |result, _| {
                if let Ok(Some(path)) = result.map(|paths| paths.into_iter().next()) {
                    sender.send(FileChoice::Open(path)).ok();
                }
            }),
        );
        if let Err(error) = shown {
            eprintln!("da-viewer: no open box: {error}");
        }
    }

    /// Writes or reads the files chosen since the last call.
    fn serve(&self, play: &mut Play, time: Duration) {
        while let Ok(choice) = self.receiver.try_recv() {
            match choice {
                FileChoice::Save(path, bytes) => match fs::write(&path, bytes) {
                    Ok(()) => println!("world saved to {}", path.display()),
                    Err(error) => eprintln!("da-viewer: {}: {error}", path.display()),
                },
                FileChoice::Open(path) => match fs::read(&path) {
                    Ok(bytes) => play.open_world(&bytes, time),
                    Err(error) => eprintln!("da-viewer: {}: {error}", path.display()),
                },
            }
        }
    }
}

/// A new game. Debug mode is a development tool: only a debug build has it.
fn new_play(game: GameData, first_zone: u16) -> Play {
    use std::hash::{BuildHasher, RandomState};
    let mut play = Play::new(game, first_zone);
    play.set_debug_mode(cfg!(debug_assertions));
    // RandomState has random keys of the system.
    let entropy = RandomState::new().hash_one(0_u8);
    play.set_world_seed(da_frontend::random_world_seed(entropy));
    play
}

/// Gives the sound, music and help files of the folder of `daw` to the game, and the WAVE
/// resources of the program. A missing file stays silent. The driver files
/// (`msadlib.drv` of Windows 3.1, `sb16.vxd` of Windows 95) are optional: they give the
/// instruments of the Windows 3.11 and Windows 95 synthesizers.
fn load_sounds_and_help(play: &mut Play, daw: &Path, exe: &[u8]) {
    let folder = daw.parent().unwrap_or(Path::new("."));
    let found: HashMap<String, PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            (name, entry.path())
        })
        .collect();
    for name in DRIVER_FILES {
        if let Some(bytes) = read_found(&found, name)
            && let Err(error) = play.add_driver_file(name, &bytes)
        {
            eprintln!("da-viewer: {error}");
        }
    }
    let mut missing = Vec::new();
    for name in play.sound_files() {
        let bytes = if name == "deskadv.exe" {
            Some(exe.to_vec())
        } else {
            read_found(&found, &name)
        };
        match bytes {
            Some(bytes) => {
                if let Err(error) = play.add_sound_file(&name, &bytes) {
                    eprintln!("da-viewer: {error}");
                }
            }
            None => missing.push(name),
        }
    }
    if !missing.is_empty() {
        eprintln!(
            "da-viewer: no sound files {} in {}",
            missing.join(", "),
            folder.display()
        );
    }
    match read_found(&found, HELP_FILE).map(|bytes| play.add_help_file(&bytes)) {
        Some(Ok(())) => {}
        Some(Err(error)) => eprintln!("da-viewer: {HELP_FILE}: {error}"),
        None => eprintln!(
            "da-viewer: no help file {HELP_FILE} in {}",
            folder.display()
        ),
    }
}

/// The bytes of the file `name` (lowercase), or of its packed form (last letter `_`).
fn read_found(found: &HashMap<String, PathBuf>, name: &str) -> Option<Vec<u8>> {
    let mut packed = name.to_owned();
    packed.pop();
    packed.push('_');
    found
        .get(name)
        .or_else(|| found.get(&packed))
        .and_then(|path| fs::read(path).ok())
}

/// The samples that wait in the audio stream: enough for a slow frame, few enough for
/// a short delay of the sounds.
const AUDIO_AHEAD: usize = AUDIO_RATE as usize / 15;

/// A stream to the default audio device; `None`, with a message, when there is none.
fn open_audio(sdl: &sdl3::Sdl) -> Option<AudioStreamOwner> {
    let open = || -> Result<AudioStreamOwner> {
        let spec = AudioSpec::new(
            Some(i32::try_from(AUDIO_RATE)?),
            Some(1),
            Some(AudioFormat::f32_sys()),
        );
        let stream = sdl
            .audio()?
            .open_playback_device(&spec)?
            .open_device_stream(Some(&spec))?;
        stream.resume()?;
        Ok(stream)
    };
    open()
        .inspect_err(|error| eprintln!("da-viewer: no sound: {error}"))
        .ok()
}

/// Puts the next samples of `play` into the audio stream.
fn feed_audio(play: &mut Play, audio: &AudioStreamOwner) {
    let queued = audio
        .queued_bytes()
        .ok()
        .and_then(|bytes| usize::try_from(bytes).ok())
        .unwrap_or(0)
        / size_of::<f32>();
    let mut samples = vec![0.0; AUDIO_AHEAD.saturating_sub(queued)];
    if samples.is_empty() {
        return;
    }
    play.mix_audio(&mut samples);
    if let Err(error) = audio.put_data_f32(&samples) {
        eprintln!("da-viewer: sound: {error}");
    }
}

/// The window got or lost the keyboard focus: the original pauses while its window is
/// not active.
fn focus_event(play: &mut Play, event: &Event) {
    let Event::Window {
        win_event,
        timestamp,
        ..
    } = *event
    else {
        return;
    };
    let time = Duration::from_nanos(timestamp);
    match win_event {
        WindowEvent::FocusLost => {
            play.release_device(Device::KEYBOARD, time);
            play.set_window_active(false, time);
        }
        WindowEvent::FocusGained => play.set_window_active(true, time),
        WindowEvent::Minimized => play.set_minimized(true),
        WindowEvent::Restored => play.set_minimized(false),
        _ => {}
    }
}

/// The profile file of the original, which keeps the options between sessions.
const PROFILE_FILE: &str = "DESKADV.INI";

/// Writes the profile file when the game changes it, and at the end.
struct ProfileSaver {
    path: PathBuf,
    saved_changes: u64,
}

impl ProfileSaver {
    fn new(path: PathBuf, play: &Play) -> Self {
        Self {
            path,
            saved_changes: play.profile_changes(),
        }
    }

    fn save_if_changed(&mut self, play: &Play) -> Result<()> {
        if play.profile_changes() == self.saved_changes {
            return Ok(());
        }
        self.save(play)
    }

    /// The end of the program: [`Play::exit`], then the last save.
    fn exit(&mut self, play: &mut Play) -> Result<()> {
        play.exit();
        self.save(play)
    }

    fn save(&mut self, play: &Play) -> Result<()> {
        fs::write(&self.path, play.profile_text())
            .map_err(|error| format!("{}: {error}", self.path.display()))?;
        self.saved_changes = play.profile_changes();
        Ok(())
    }
}

/// A keyboard key that went down or up: its place, its character, and its time on the
/// SDL clock (`SDL_GetTicksNS`). With Num Lock off, the number pad keys are the arrows,
/// Home, Page Up, End, Page Down and Insert, as for the original game.
fn key_event(event: &Event) -> Option<(Option<KeyCode>, Option<char>, Change, Duration)> {
    let (keycode, scancode, keymod, timestamp, change) = match *event {
        Event::KeyDown {
            keycode,
            scancode,
            keymod,
            timestamp,
            ..
        } => (keycode, scancode, keymod, timestamp, Change::Down),
        Event::KeyUp {
            keycode,
            scancode,
            keymod,
            timestamp,
            ..
        } => (keycode, scancode, keymod, timestamp, Change::Up),
        _ => return None,
    };
    let num_lock = keymod.contains(Mod::NUMMOD);
    let code = scancode
        .and_then(key_code)
        .map(|code| code.with_num_lock(num_lock));
    let character = keycode.and_then(|keycode| {
        let name = keycode.name();
        let mut characters = name.chars();
        match (characters.next(), characters.next()) {
            (Some(character), None) => Some(character.to_ascii_lowercase()),
            _ => None,
        }
    });
    Some((code, character, change, Duration::from_nanos(timestamp)))
}

fn key_code(scancode: Scancode) -> Option<KeyCode> {
    SCANCODES
        .iter()
        .find(|(known, _)| *known == scancode)
        .map(|&(_, code)| code)
}

/// Whether a key that gives `code` is down now.
fn key_down(keyboard: &KeyboardState, code: KeyCode, num_lock: bool) -> bool {
    SCANCODES.iter().any(|&(scancode, known)| {
        known.with_num_lock(num_lock) == code && keyboard.is_scancode_pressed(scancode)
    })
}

/// Opens and closes gamepads, and gives their buttons and axes to `play`.
fn gamepad_event(
    play: &mut Play,
    gamepads: &GamepadSubsystem,
    open: &mut HashMap<u32, OpenGamepad>,
    event: &Event,
) {
    match *event {
        Event::GamepadAdded { which, .. } => match gamepads.open(which) {
            Ok(gamepad) => {
                let name = gamepad.name().unwrap_or_default();
                let style = GamepadStyle::from_name(&name);
                println!(
                    "gamepad {} ({name}): {}",
                    which.raw(),
                    gamepad_help(play.bindings(), style)
                );
                open.insert(
                    which.raw(),
                    OpenGamepad {
                        _gamepad: gamepad,
                        sticks: StickReader::default(),
                    },
                );
            }
            Err(error) => eprintln!("da-viewer: cannot open gamepad {}: {error}", which.raw()),
        },
        Event::GamepadRemoved {
            which, timestamp, ..
        } => {
            open.remove(&which.raw());
            play.release_device(
                Device::gamepad(which.raw()),
                Duration::from_nanos(timestamp),
            );
        }
        Event::GamepadButtonDown {
            which,
            button,
            timestamp,
        }
        | Event::GamepadButtonUp {
            which,
            button,
            timestamp,
        } => {
            let Some(button) = gamepad_button(button) else {
                return;
            };
            let change = if matches!(event, Event::GamepadButtonDown { .. }) {
                Change::Down
            } else {
                Change::Up
            };
            play.control(ControlEvent {
                device: Device::gamepad(which.raw()),
                control: Control::Gamepad(button),
                change,
                time: Duration::from_nanos(timestamp),
            });
        }
        Event::GamepadAxisMotion {
            which,
            axis,
            value,
            timestamp,
        } => {
            let Some(gamepad) = open.get_mut(&which.raw()) else {
                return;
            };
            let axis = match axis {
                gamepad::Axis::LeftX => Axis::LeftX,
                gamepad::Axis::LeftY => Axis::LeftY,
                gamepad::Axis::RightX => Axis::RightX,
                gamepad::Axis::RightY => Axis::RightY,
                gamepad::Axis::TriggerLeft => Axis::LeftTrigger,
                gamepad::Axis::TriggerRight => Axis::RightTrigger,
            };
            let device = Device::gamepad(which.raw());
            let time = Duration::from_nanos(timestamp);
            let value = f32::from(value) / AXIS_RANGE;
            for event in gamepad.sticks.axis(device, axis, value, time) {
                play.control(event);
            }
        }
        _ => {}
    }
}

fn gamepad_button(button: gamepad::Button) -> Option<GamepadButton> {
    use gamepad::Button;
    Some(match button {
        Button::South => GamepadButton::South,
        Button::East => GamepadButton::East,
        Button::West => GamepadButton::West,
        Button::North => GamepadButton::North,
        Button::LeftShoulder => GamepadButton::LeftShoulder,
        Button::RightShoulder => GamepadButton::RightShoulder,
        Button::Back => GamepadButton::Back,
        Button::Start => GamepadButton::Start,
        Button::Guide => GamepadButton::Guide,
        Button::LeftStick => GamepadButton::LeftStick,
        Button::RightStick => GamepadButton::RightStick,
        Button::DPadUp => GamepadButton::DPadUp,
        Button::DPadDown => GamepadButton::DPadDown,
        Button::DPadLeft => GamepadButton::DPadLeft,
        Button::DPadRight => GamepadButton::DPadRight,
        _ => return None,
    })
}

/// Prints the toggles of the game, their values and their keys.
fn print_toggles(play: &Play) {
    for (info, on) in play.toggles().iter() {
        let value = if on { "on" } else { "off" };
        let key = info.key.to_ascii_uppercase();
        println!(
            "toggle {} = {value} (key {key}): {}",
            info.name, info.description
        );
    }
}

/// Hides the cursor of the system while the game hides it (see [`Play::hides_cursor`]).
fn show_cursor(mouse: &MouseUtil, play: &Play) {
    let hide = play.hides_cursor();
    if mouse.is_cursor_showing() == hide {
        mouse.show_cursor(!hide);
    }
}

/// A pointer event of the mouse, with the cursor in the pixels of the picture and the
/// time on the SDL clock.
fn pointer_event(event: &Event, canvas: &WindowCanvas) -> Option<PointerEvent> {
    let button_action = |button, down| match (button, down) {
        (MouseButton::Left, true) => Some(PointerAction::PrimaryDown),
        (MouseButton::Left, false) => Some(PointerAction::PrimaryUp),
        (MouseButton::Right, true) => Some(PointerAction::SecondaryDown),
        (MouseButton::Right, false) => Some(PointerAction::SecondaryUp),
        _ => None,
    };
    let (action, x, y, timestamp) = match event.get_converted_coords(canvas)? {
        Event::MouseMotion {
            x, y, timestamp, ..
        } => (PointerAction::Move, x, y, timestamp),
        Event::MouseButtonDown {
            mouse_btn,
            x,
            y,
            timestamp,
            ..
        } => (button_action(mouse_btn, true)?, x, y, timestamp),
        Event::MouseButtonUp {
            mouse_btn,
            x,
            y,
            timestamp,
            ..
        } => (button_action(mouse_btn, false)?, x, y, timestamp),
        Event::Window {
            win_event: WindowEvent::MouseLeave,
            timestamp,
            ..
        } => (PointerAction::Leave, -1.0, -1.0, timestamp),
        _ => return None,
    };
    Some(PointerEvent {
        device: Device::MOUSE,
        action,
        x: pixel(x),
        y: pixel(y),
        time: Duration::from_nanos(timestamp),
    })
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "a cursor position; the cast saturates"
)]
fn pixel(value: f32) -> i32 {
    value.floor() as i32
}

/// Shows `texture` on a black window.
fn present(canvas: &mut WindowCanvas, texture: &Texture) -> Result<()> {
    canvas.set_draw_color(Color::RGB(0, 0, 0));
    canvas.clear();
    canvas.copy(texture, None, None)?;
    canvas.present();
    Ok(())
}

/// Puts `picture` into a new texture and sets the logical size of the window for it.
fn upload<'a>(
    canvas: &mut WindowCanvas,
    texture_creator: &'a TextureCreator<WindowContext>,
    picture: &Picture,
) -> Result<Texture<'a>> {
    let width = u32::try_from(picture.width)?;
    let height = u32::try_from(picture.height)?;
    let mut texture =
        texture_creator.create_texture_streaming(PixelFormat::RGBA32, width, height)?;
    texture.set_scale_mode(ScaleMode::Nearest);
    texture.update(None, &picture.rgba, picture.width * 4)?;
    canvas.set_logical_size(width, height, SDL_LOGICAL_PRESENTATION_LETTERBOX)?;
    Ok(texture)
}
