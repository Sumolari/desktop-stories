//! The game in its window: the events of SDL, the frames, and the requests of the UI.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use da_formats::GameKind;
use da_frontend::Play;
use da_frontend::toggles::Toggle;
use da_pilot::{After, Show};
use da_ui_host::UiHost;
use da_ui_host::save_folder::SaveFolder;
use da_ui_model::dialogs::NewWorld;
use da_ui_model::input::{InputEvent, Mods};
use da_ui_model::saves::ChosenSave;
use da_ui_model::ui::{Cursor, HostRequest, Platform};
use sdl3::EventPump;
use sdl3::dialog::{self, DialogFileFilter};
use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::{Mod, Scancode};
use sdl3::mouse::SystemCursor;

use crate::audio::Sound;
use crate::file_manager;
use crate::files::{self, Profile};
use crate::input::Inputs;
use crate::options::Options;
use crate::perf::PerfScript;
use crate::place::Place;
use crate::screen::{Screen, write_picture};
use crate::{lock, surface};

pub struct App {
    play: Arc<Mutex<Play>>,
    // Before the window: its surface must end first.
    host: UiHost,
    screen: Screen,
    video: sdl3::VideoSubsystem,
    mouse: sdl3::mouse::MouseUtil,
    /// The system cursors stay while they show.
    cursors: Vec<(Cursor, sdl3::mouse::Cursor)>,
    cursor: Cursor,
    inputs: Inputs,
    sound: Option<Sound>,
    profile: Profile,
    files: FileBoxes,
    /// The focus loss paused the game: the focus return ends that pause.
    paused_by_focus_loss: bool,
    screen_kept_on: bool,
    /// The folder of the options and of the place of the window.
    data_folder: PathBuf,
    /// The window lost its picture: the CPU path must show the whole frame.
    show_all: bool,
    options: Options,
    /// `--perf`: the script, and whether the frame graph was on before it.
    perf: Option<(PerfScript, bool)>,
    /// The demo or the replay that plays in place of the player.
    show: Option<Show>,
    /// How many keys of `--keys` are done.
    keys_pressed: u32,
}

thread_local! {
    /// The app while it runs. SDL calls the event watch of [`run`] inside its own functions,
    /// on the thread of the window.
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Calls `work` with the app, when no other call has it.
fn with_app<T>(work: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(work))
}

/// Runs the game until the player ends it. Gives the app back when the player wants other
/// game files or the other game.
pub fn run(
    app: App,
    events: &mut EventPump,
    sdl: &sdl3::Sdl,
) -> Result<Option<(App, Change)>, sdl3::Error> {
    APP.set(Some(app));
    // While the player moves or resizes the window on Windows, the system keeps the main
    // loop waiting, and only this watch gets the calls to draw.
    let watch = sdl.event()?.add_event_watch(|event: Event| {
        if let Event::Window {
            win_event: WindowEvent::Exposed,
            ..
        } = event
        {
            with_app(App::draw_while_sdl_waits);
        }
    });
    let change = loop {
        let start = Instant::now();
        let mut quit = false;
        while let Some(event) = events.poll_event() {
            quit |= matches!(event, Event::Quit { .. });
            with_app(|app| app.event(&event));
        }
        match with_app(|app| app.step(events)) {
            Some(Step::GoOn(shortest)) if !quit => {
                std::thread::sleep(shortest.saturating_sub(start.elapsed()));
            }
            Some(Step::Change(change)) if !quit => break Some(change),
            _ => break None,
        }
    };
    drop(watch);
    let app = APP.take();
    if let Some(change) = change {
        return Ok(app.map(|app| (app, change)));
    }
    if let Some(app) = app {
        app.end();
    }
    Ok(None)
}

/// What the player wants to change.
pub enum Change {
    /// Ask the player for other game files.
    Files,
    /// Play the other game, with this start.
    Game(GameKind, Start),
}

/// What the main loop does after a step.
enum Step {
    GoOn(Duration),
    Change(Change),
    End,
}

/// The clock of all game times.
fn now() -> Duration {
    use std::sync::OnceLock;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed()
}

fn clock() -> f64 {
    now().as_secs_f64() * 1000.0
}

const FIRST_KEY: Duration = Duration::from_secs(2);
const KEY_STEP: Duration = Duration::from_millis(500);

const fn platform() -> Platform {
    if cfg!(target_os = "windows") {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::MacOs
    } else {
        Platform::Linux
    }
}

/// The game of a new [`App`].
pub struct FirstGame {
    pub play: Play,
    pub start: Start,
}

/// How a game starts.
pub enum Start {
    /// The last game goes on; with none, a new world starts.
    GoOn,
    NewWorld,
    Chosen(NewWorld),
    Save(ChosenSave),
}

impl App {
    pub fn new(
        sdl: &sdl3::Sdl,
        FirstGame { mut play, start }: FirstGame,
        inputs: Inputs,
        profile: Profile,
        data_folder: PathBuf,
        game_folder: &Path,
        options: Options,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let video = sdl.video()?;
        let screen = Screen::open(&video, Place::read(&data_folder))?;
        let mut host = UiHost::new(platform(), clock, options.debug);
        host.ui_mut().set_a11y_updates(false);
        host.ui_mut().set_pointers(false, true);
        host.ui_mut().set_game_files(files::given(game_folder));
        let games = crate::game_folders(&data_folder);
        let show = match &options.program {
            Some(program) => {
                let playable = match options.game_folder {
                    Some(_) => vec![play.game_kind()],
                    None => games.games(),
                };
                Some(program.start(&mut play, playable, now())?)
            }
            None => None,
        };
        host.ui_mut().set_both_games(games.has_both());
        host.set_game_folders(games);
        host.ui_mut()
            .set_title_art(Some(da_ui_model::hud::title_logo::ART));
        if show.is_none() {
            match SaveFolder::new(saves_folder(&data_folder), data_folder.join("Thumbnails")) {
                Ok(folder) => host.set_save_folder(folder, utc_offset_minutes()),
                Err(error) => eprintln!("saves: no folder ({error})"),
            }
        }
        let languages: Vec<String> = sys_locale::get_locales().collect();
        host.ui_mut().set_system_languages(&languages);
        if options.perf {
            play.start_world()?;
        } else if show.is_none() {
            match start {
                Start::GoOn => host.start_game(&mut play, true, now()),
                Start::NewWorld => host.start_game(&mut play, false, now()),
                Start::Chosen(world) => host.start_chosen_world(&mut play, world, now()),
                Start::Save(save) => host.start_chosen_save(&mut play, save, now()),
            }
        }
        let gpu = if options.cpu {
            Err("--cpu".to_owned())
        } else {
            surface::connect(screen.window())
        };
        match gpu {
            Ok((renderer, output, choice)) => {
                println!("UI: {choice}");
                host.use_gpu(&play, renderer, output, choice.to_string());
            }
            Err(reason) => {
                println!("UI: the CPU draws ({reason})");
                host.use_cpu(&play, &reason);
            }
        }
        // The frame graph of debug builds is off while the script runs, as in a release build.
        let perf = options.perf.then(|| {
            let graph = play.toggles().is_on(Toggle::FrameStats);
            play.set_toggle(Toggle::FrameStats, false);
            (PerfScript::new(), graph)
        });
        let play = Arc::new(Mutex::new(play));
        let sound = Sound::start(sdl, &play);
        let app = Self {
            play,
            host,
            screen,
            mouse: sdl.mouse(),
            cursors: cursors(),
            cursor: Cursor::Arrow,
            inputs,
            sound,
            profile,
            files: FileBoxes::new(),
            paused_by_focus_loss: false,
            screen_kept_on: false,
            video,
            data_folder,
            show_all: false,
            options,
            perf,
            show,
            keys_pressed: 0,
        };
        app.mute(false);
        Ok(app)
    }

    /// One round of the main loop: the input of the gamepads, a frame, and the requests.
    fn step(&mut self, events: &EventPump) -> Step {
        let start = clock();
        if let Some((perf, _)) = &mut self.perf {
            for key in perf.due_keys(start) {
                self.host.event(&mut lock(&self.play), key, now());
            }
        }
        self.press_next_key();
        for pad in self.inputs.pads.poll() {
            self.input(pad);
        }
        let drawn = self.frame();
        let show_all = std::mem::take(&mut self.show_all);
        if !self.host.is_gpu()
            && (drawn || show_all)
            && let Err(error) = self.screen.show_cpu_frame(&self.host, events, show_all)
        {
            eprintln!("UI: {error}");
        }
        self.update_cursor();
        if let Some(next) = self.serve_requests() {
            return next;
        }
        self.serve_files();
        self.finish_frame();
        match self.show.as_mut().and_then(Show::after) {
            Some(After::Game(game)) => return Step::Change(Change::Game(game, Start::NewWorld)),
            Some(After::End) => return Step::End,
            None => {}
        }
        if self.perf_ends(start) {
            return Step::End;
        }
        self.screen.note_place();
        if let Some((path, delay)) = &self.options.snapshot
            && now() >= *delay
        {
            write_picture(self.picture(), path);
            return Step::End;
        }
        // A frame on the GPU waits for the screen. A frame with no change does not.
        let refresh = self.screen.refresh_time();
        Step::GoOn(if drawn && self.host.is_gpu() {
            refresh / 2
        } else {
            refresh
        })
    }

    /// `--keys`: presses the next key when its time comes.
    fn press_next_key(&mut self) {
        let due = FIRST_KEY + KEY_STEP * self.keys_pressed;
        let Some(code) = self.options.keys.get(self.keys_pressed as usize) else {
            return;
        };
        if now() < due {
            return;
        }
        self.keys_pressed += 1;
        for down in [true, false] {
            let event = InputEvent::Key {
                code: code.clone(),
                key: String::new(),
                down,
                repeat: false,
                mods: Mods::default(),
            };
            self.host.event(&mut lock(&self.play), event, now());
        }
    }

    /// `--perf`: counts the frame that started at `start`. Gives true at the end of the script.
    fn perf_ends(&mut self, start: f64) -> bool {
        let Some((perf, graph)) = &mut self.perf else {
            return false;
        };
        if perf.frame(start, clock(), &self.host.take_timing()) {
            return false;
        }
        lock(&self.play).set_toggle(Toggle::FrameStats, *graph);
        true
    }

    /// Runs the game to now and draws it. Gives whether the picture changed.
    fn frame(&mut self) -> bool {
        if let Some(viewport) = self.screen.new_viewport() {
            self.host.set_viewport(viewport);
        }
        let play = &mut lock(&self.play);
        match &mut self.show {
            Some(show) => show.frame(&mut self.host, play, now()),
            None => self.host.frame(play, now()),
        }
    }

    /// A frame from inside a function of SDL. The CPU path cannot show a frame there: its
    /// game waits.
    fn draw_while_sdl_waits(&mut self) {
        if self.host.is_gpu() {
            self.frame();
        }
    }

    /// Waits behind the files window, or comes back from it.
    pub fn set_waiting(&mut self, waiting: bool) {
        if waiting {
            self.set_active(false);
            self.screen.set_visible(false);
        } else {
            self.screen.set_visible(true);
            self.show_all = true;
            self.set_active(true);
        }
    }

    pub const fn inputs(&mut self) -> &mut Inputs {
        &mut self.inputs
    }

    /// The text of the options of the game now.
    pub fn profile_text(&self) -> String {
        lock(&self.play).profile_text()
    }

    /// Ends the game. Gives the parts for a game with other files.
    pub fn end(mut self) -> (Inputs, Profile) {
        if let Some(place) = self.screen.place()
            && let Err(error) = place.save(&self.data_folder)
        {
            eprintln!("the place of the window: {error}");
        }
        let mut play = lock(&self.play);
        self.host.leave(&mut play, now());
        if self.show.is_none() {
            play.exit();
            self.profile.save(&play);
        }
        drop(play);
        (self.inputs, self.profile)
    }

    // Input

    /// A demo and a replay take no input.
    fn input(&mut self, event: InputEvent) {
        if self.show.is_some() {
            return;
        }
        self.host.event(&mut lock(&self.play), event, now());
    }

    fn event(&mut self, event: &Event) {
        match *event {
            Event::Window { win_event, .. } => self.window_event(win_event),
            Event::KeyDown {
                scancode,
                keymod,
                repeat,
                ..
            } if self.window_key(scancode, keymod, repeat) => return,
            _ => {}
        }
        if let Some(input) = self.inputs.event(event, self.screen.window()) {
            self.input(input);
        }
    }

    fn window_event(&mut self, event: WindowEvent) {
        match event {
            WindowEvent::Exposed => self.show_all = true,
            WindowEvent::FocusGained => self.set_active(true),
            WindowEvent::FocusLost => self.set_active(false),
            WindowEvent::Minimized => lock(&self.play).set_minimized(true),
            WindowEvent::Restored => lock(&self.play).set_minimized(false),
            _ => {}
        }
    }

    /// The keys of the window: F11 and Alt+Enter change the full screen, Ctrl+V also pastes.
    /// Gives whether the game must not get the key.
    fn window_key(&mut self, scancode: Option<Scancode>, mods: Mod, repeat: bool) -> bool {
        let alt = mods.intersects(Mod::LALTMOD | Mod::RALTMOD);
        let ctrl = mods.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD);
        match scancode {
            Some(Scancode::F11) => {}
            Some(Scancode::Return) if alt => {}
            Some(Scancode::V) if ctrl && !repeat => {
                if let Ok(text) = self.video.clipboard().clipboard_text() {
                    self.host.text_entered(&text);
                }
                return false;
            }
            _ => return false,
        }
        if !repeat {
            self.screen.set_fullscreen(!self.screen.is_fullscreen());
        }
        true
    }

    // Pause

    fn paused(&self) -> bool {
        lock(&self.play).paused()
    }

    fn set_paused(&self, paused: bool) {
        lock(&self.play).set_paused(paused, now());
    }

    /// A window without the focus pauses the game. When it gets the focus again, the game
    /// goes on, but a pause from before the focus loss stays. A demo does not pause.
    fn set_active(&mut self, active: bool) {
        if self.show.is_some() {
            return;
        }
        if !active && !self.paused() {
            self.set_paused(true);
            self.paused_by_focus_loss = self.paused();
        } else if active && self.paused_by_focus_loss {
            self.paused_by_focus_loss = false;
            self.set_paused(false);
        }
        self.input(InputEvent::Focus { active });
    }

    // Frames

    fn update_cursor(&mut self) {
        let cursor = self.host.cursor();
        if cursor == self.cursor {
            return;
        }
        self.cursor = cursor;
        self.mouse.show_cursor(cursor != Cursor::Hidden);
        if let Some((_, shape)) = self.cursors.iter().find(|(known, _)| *known == cursor) {
            shape.set();
        }
    }

    fn finish_frame(&mut self) {
        let mut play = lock(&self.play);
        let show = self.show.as_mut().map_or_default(Show::take_log);
        for line in show
            .into_iter()
            .chain(play.take_log())
            .chain(self.host.take_log())
        {
            println!("{line}");
        }
        if self.show.is_none() {
            self.profile.save_if_changed(&play);
        }
        // While the game runs, the screen does not dim or sleep.
        let keep_on = !play.paused();
        drop(play);
        if keep_on != self.screen_kept_on {
            self.screen_kept_on = keep_on;
            let done = if keep_on {
                self.video.disable_screen_saver()
            } else {
                self.video.enable_screen_saver()
            };
            if let Err(error) = done {
                eprintln!("screen saver: {error}");
            }
        }
    }

    fn mute(&self, on: bool) {
        if let Some(sound) = &self.sound {
            sound.set_muted(on || self.options.muted);
        }
    }

    pub fn show_error(&self, text: &str) {
        let flag = sdl3::messagebox::MessageBoxFlag::ERROR;
        let title = crate::screen::TITLE;
        sdl3::messagebox::show_simple_message_box(flag, title, text, self.screen.window()).ok();
    }

    fn picture(&self) -> Option<tiny_skia::Pixmap> {
        let (width, height, rgba) = self.host.frame_pixels()?;
        tiny_skia::Pixmap::from_vec(rgba, tiny_skia::IntSize::from_wh(width, height)?)
    }

    // Requests

    /// Does what the UI and the game ask. Gives the step that ends the main loop, if one does.
    fn serve_requests(&mut self) -> Option<Step> {
        let mut next = None;
        for request in self.host.take_requests() {
            match request {
                HostRequest::OpenFile => self.open_box(),
                HostRequest::ExportSave { name, .. } => {
                    if let Some(folder) = self.host.save_folder() {
                        file_manager::show(folder.path(), &name);
                    }
                }
                HostRequest::OpenUrl(url) => {
                    if let Err(error) = sdl3::url::open_url(&url) {
                        eprintln!("{url}: {error}");
                    }
                }
                HostRequest::Fullscreen(on) => self.screen.set_fullscreen(on),
                HostRequest::Mute(on) => self.mute(on),
                HostRequest::CopyText(text) => {
                    if let Err(error) = self.video.clipboard().set_clipboard_text(&text) {
                        eprintln!("clipboard: {error}");
                    }
                }
                HostRequest::Quit => next = Some(Step::End),
                HostRequest::SetAppIcon(icon) => self.screen.set_icon(icon),
                HostRequest::Minimize => self.screen.minimize(),
                HostRequest::ChangeFiles => next = Some(Step::Change(Change::Files)),
                HostRequest::PlayGame(world) => {
                    next = Some(Step::Change(Change::Game(world.game, Start::Chosen(world))));
                }
                HostRequest::PlaySave(save) => {
                    next = Some(Step::Change(Change::Game(save.game, Start::Save(save))));
                }
                // The host part of all platforms serves the uploads, and the SoundFont is in
                // the program.
                HostRequest::UploadGamePicture
                | HostRequest::UploadTiles
                | HostRequest::UploadPicture(_)
                | HostRequest::RetrySoundFont
                // `UiHost` serves the saves with its folder; a desktop has no Share files.
                | HostRequest::ListSaves
                | HostRequest::WriteSave { .. }
                | HostRequest::KeepGame { .. }
                | HostRequest::DeleteSave { .. }
                | HostRequest::CacheSavePicture { .. }
                | HostRequest::UploadSavePicture(_)
                | HostRequest::UploadIcon(_)
                | HostRequest::ReadOtherSaves
                | HostRequest::ShareFiles(_)
                | HostRequest::SendLink(_)
                | HostRequest::RestartGame => {}
            }
        }
        next
    }

    fn open_box(&mut self) {
        let resume = self.pause_for_box();
        self.files.open(&self.screen, resume);
    }

    /// The game pauses while a file box shows. Gives whether the end of the box ends the
    /// pause: a pause of the player from before the box stays.
    fn pause_for_box(&self) -> bool {
        let resume = !self.paused();
        self.set_paused(true);
        resume
    }

    /// Opens the world file that the player chose in the box.
    fn serve_files(&mut self) {
        while let Ok(FileChoice { path, resume }) = self.files.receiver.try_recv() {
            if resume {
                if self.screen.window().has_input_focus() {
                    self.set_paused(false);
                } else {
                    self.paused_by_focus_loss = true;
                }
            }
            let Some(path) = path else { continue };
            let done = std::fs::read(&path)
                .map(|bytes| self.host.open_file(&mut lock(&self.play), &bytes, now()));
            if let Err(error) = done {
                eprintln!("{}: {error}", path.display());
            }
        }
    }
}

/// The system cursors of the shapes of the UI. SDL has no closed hand: an item that can be
/// taken shows the pointing hand.
fn cursors() -> Vec<(Cursor, sdl3::mouse::Cursor)> {
    [
        (Cursor::Arrow, SystemCursor::Arrow),
        (Cursor::Hand, SystemCursor::Hand),
        (Cursor::Grab, SystemCursor::Hand),
        (Cursor::NotAllowed, SystemCursor::No),
    ]
    .into_iter()
    .filter_map(|(cursor, shape)| Some((cursor, sdl3::mouse::Cursor::from_system(shape).ok()?)))
    .collect()
}

/// The answer of the open box.
struct FileChoice {
    /// The file, or `None` when the player canceled.
    path: Option<PathBuf>,
    resume: bool,
}

/// The file boxes of the system. SDL gives the answer later, and maybe on another thread,
/// so it comes back through a channel.
struct FileBoxes {
    sender: mpsc::Sender<FileChoice>,
    receiver: mpsc::Receiver<FileChoice>,
}

/// The world files. The pattern is also their name, which needs no translation.
const WORLD_FILTERS: [DialogFileFilter<'static>; 1] = [DialogFileFilter {
    name: "*.wld",
    pattern: "wld",
}];

impl FileBoxes {
    fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { sender, receiver }
    }

    /// The function that gets the answer of a box.
    fn answer(&self, resume: bool) -> dialog::DialogCallback {
        let sender = self.sender.clone();
        Box::new(move |result, _| {
            let path = result.ok().and_then(|paths| paths.into_iter().next());
            sender.send(FileChoice { path, resume }).ok();
        })
    }

    fn open(&self, screen: &Screen, resume: bool) {
        let shown = dialog::show_open_file_dialog(
            &WORLD_FILTERS,
            None::<&Path>,
            false,
            screen.window(),
            self.answer(resume),
        );
        self.check(shown, resume);
    }

    /// A box that does not show answers as a cancel.
    fn check(&self, shown: Result<(), dialog::DialogError>, resume: bool) {
        if let Err(error) = shown {
            eprintln!("no file box: {error}");
            self.sender.send(FileChoice { path: None, resume }).ok();
        }
    }
}

/// The folder of the saves: Saved Games on Windows, else `Saves` in the folder of the app.
fn saves_folder(data_folder: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Ok(folder) = sdl3::filesystem::get_user_folder(sdl3::filesystem::Folder::SAVEDGAMES) {
        return crate::data_folder::in_folder(&folder);
    }
    data_folder.join("Saves")
}

/// The time zone of the system now, in minutes east of UTC.
fn utc_offset_minutes() -> i32 {
    jiff::tz::TimeZone::system()
        .to_offset(jiff::Timestamp::now())
        .seconds()
        / 60
}
