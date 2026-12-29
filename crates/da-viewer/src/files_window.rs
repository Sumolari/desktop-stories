//! The small window that asks for the files of the original game, before the game window or
//! in its place when the player changes the files (`da_ui_model::screens::files`). The CPU
//! draws it.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use da_formats::GameKind;
use da_frontend::Play;
use da_ui_host::game_folders::GameFolders;
use da_ui_model::Damage;
use da_ui_model::input::{InputEvent, PointerPhase};
use da_ui_model::screens::files::{FilesAction, FilesScreen, WIDTH};
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{CpuRenderer, Renderer, Text};
use sdl3::EventPump;
use sdl3::dialog::{DialogCallback, DialogFileFilter, show_open_file_dialog};
use sdl3::event::{Event, WindowEvent};
use sdl3::mouse::{Cursor, SystemCursor};
use sdl3::video::{Window, WindowPos};

use crate::files::{self, GameFiles};
use crate::input::Inputs;
use crate::options::Options;
use crate::screen::{TITLE, show_picture, units_for_each_point, whole, write_picture};

/// The time between two looks at the gamepads.
const WAIT: Duration = Duration::from_millis(16);

/// How the files window ends.
pub enum Answer {
    Play(Box<Play>),
    /// The player closed the window, or pressed Quit or Cancel.
    Leave,
    /// The system ends the program.
    End,
}

/// Closing the last window ends the program, except while the player changes the files.
const QUIT_WITH_LAST_WINDOW: &str = "SDL_QUIT_ON_LAST_WINDOW_CLOSE";

pub struct FilesWindow<'a> {
    window: Window,
    inputs: &'a mut Inputs,
    /// The folder for the copies of the files, until Play puts them in `games`.
    kept: &'a Path,
    games: &'a GameFolders,
    options: &'a Options,
    screen: FilesScreen,
    text: Rc<Text>,
    renderer: CpuRenderer,
    /// The scale of the last frame.
    scale: f32,
    changed: bool,
    hand: Option<Cursor>,
    arrow: Option<Cursor>,
    on_button: bool,
    dropped: Vec<PathBuf>,
    /// The files of two games, until the player chooses one of them.
    waiting: Vec<PathBuf>,
    /// The answers of the file boxes.
    sender: mpsc::Sender<Vec<PathBuf>>,
    receiver: mpsc::Receiver<Vec<PathBuf>>,
    box_open: bool,
}

impl<'a> FilesWindow<'a> {
    /// `error` is the problem with the files that are there, if any.
    pub fn open(
        video: &sdl3::VideoSubsystem,
        inputs: &'a mut Inputs,
        kept: &'a Path,
        games: &'a GameFolders,
        options: &'a Options,
        error: Option<String>,
    ) -> Result<Self, Box<dyn Error>> {
        let mut builder = video.window(TITLE, 1, 1);
        builder.high_pixel_density().hidden();
        let window = builder.build()?;
        let text = Rc::new(Text::new());
        let mut renderer = CpuRenderer::new();
        renderer.set_text(Rc::clone(&text));
        let mut screen = FilesScreen::new();
        screen.given = files::given(kept);
        screen.error = error;
        let (sender, receiver) = mpsc::channel();
        Ok(Self {
            window,
            inputs,
            kept,
            games,
            options,
            screen,
            text,
            renderer,
            scale: 0.0,
            changed: true,
            hand: Cursor::from_system(SystemCursor::Hand).ok(),
            arrow: Cursor::from_system(SystemCursor::Arrow).ok(),
            on_button: false,
            dropped: Vec::new(),
            waiting: Vec::new(),
            sender,
            receiver,
            box_open: false,
        })
    }

    /// The player changes the files of the running game.
    pub fn changing(mut self) -> Self {
        self.screen.change = true;
        self
    }

    /// Waits until the player starts the game. `profile` is the text of the options of the
    /// game.
    pub fn ask(self, events: &mut EventPump, profile: &str) -> Result<Answer, Box<dyn Error>> {
        let quits = if self.screen.change { "0" } else { "1" };
        sdl3::hint::set(QUIT_WITH_LAST_WINDOW, quits);
        let answer = self.wait(events, profile);
        sdl3::hint::set(QUIT_WITH_LAST_WINDOW, "1");
        answer
    }

    fn wait(mut self, events: &mut EventPump, profile: &str) -> Result<Answer, Box<dyn Error>> {
        self.draw(events)?;
        self.window
            .set_position(WindowPos::Centered, WindowPos::Centered);
        self.window.show();
        self.window.raise();
        loop {
            let mut actions = Vec::new();
            let mut next = events.wait_event_timeout(WAIT);
            while let Some(event) = next {
                match event {
                    Event::Quit { .. } => return Ok(Answer::End),
                    Event::Window {
                        win_event: WindowEvent::CloseRequested,
                        ..
                    } => return Ok(Answer::Leave),
                    _ => {}
                }
                actions.extend(self.event(&event));
                next = events.poll_event();
            }
            for pad in self.inputs.pads.poll() {
                actions.extend(self.input(&pad));
            }
            for action in actions {
                match action {
                    FilesAction::Quit => return Ok(Answer::Leave),
                    FilesAction::ChooseFolder => self.choose_folder(),
                    FilesAction::ChooseFiles => self.choose_files(),
                    FilesAction::Use(game) => {
                        let waiting = std::mem::take(&mut self.waiting);
                        self.keep_other(&waiting, game);
                        self.add(waiting, Some(game));
                    }
                    FilesAction::Play => match self.load(profile) {
                        Ok(play) => return Ok(Answer::Play(Box::new(play))),
                        Err(error) => {
                            self.screen.error = Some(error);
                            self.changed = true;
                        }
                    },
                }
            }
            while let Ok(chosen) = self.receiver.try_recv() {
                self.box_open = false;
                self.add(chosen, None);
            }
            self.draw(events)?;
            if let Some((path, _)) = &self.options.snapshot {
                write_picture(self.renderer.frame().cloned(), path);
                return Ok(Answer::End);
            }
        }
    }

    fn load(&self, profile: &str) -> Result<Play, String> {
        let files = GameFiles::find(self.kept)
            .ok_or_else(|| da_i18n::text("apple-files-none").to_owned())?;
        let play = files
            .load(profile, self.options.debug)
            .map_err(|error| files::cannot_read(&error))?;
        self.games
            .replace(self.kept)
            .map_err(|error| files::cannot_read(&error.to_string()))?;
        Ok(play)
    }

    /// The player plays `game` of the two games in `paths`: the other one stays for later.
    fn keep_other(&self, paths: &[PathBuf], game: GameKind) {
        let other = match game {
            GameKind::Indy => GameKind::Yoda,
            GameKind::Yoda => GameKind::Indy,
        };
        if let Err(error) = files::store(paths, &self.games.of(other), Some(other)) {
            eprintln!("game files: {error}");
        }
    }

    /// Keeps copies of the game files in `paths`, and shows what is there now.
    fn add(&mut self, paths: Vec<PathBuf>, chosen: Option<GameKind>) {
        if paths.is_empty() {
            return;
        }
        match files::store(&paths, self.kept, chosen) {
            Ok(stored) => {
                self.screen.error = stored.problem();
                self.waiting = if stored.choice.is_empty() {
                    Vec::new()
                } else {
                    paths
                };
                self.screen.choice = stored.choice;
                self.screen.not_used = stored.not_used;
            }
            Err(error) => self.screen.error = Some(files::cannot_read(&error.to_string())),
        }
        self.screen.given = files::given(self.kept);
        self.changed = true;
    }

    fn event(&mut self, event: &Event) -> Option<FilesAction> {
        match event {
            Event::DropBegin { .. } => self.drag(true),
            Event::DropFile { filename, .. } => self.dropped.push(filename.into()),
            Event::DropComplete { .. } => {
                self.drag(false);
                let dropped = std::mem::take(&mut self.dropped);
                self.add(dropped, None);
            }
            Event::Window {
                win_event: WindowEvent::Exposed,
                ..
            } => self.changed = true,
            _ => {}
        }
        let input = self.inputs.event(event, &self.window)?;
        self.input(&input)
    }

    fn drag(&mut self, over: bool) {
        self.screen.dragging = over;
        self.changed = true;
    }

    fn input(&mut self, input: &InputEvent) -> Option<FilesAction> {
        if let InputEvent::Pointer {
            phase: PointerPhase::Move | PointerPhase::Leave,
            x,
            y,
            ..
        } = *input
        {
            self.show_cursor(self.screen.button_at(x, y).is_some());
        }
        // The focus can move with a key, a click and a gamepad.
        self.changed |= match input {
            InputEvent::Key { down, .. } => *down,
            InputEvent::Pointer { phase, .. } => *phase == PointerPhase::Down,
            InputEvent::Gamepad { buttons, .. } => buttons.iter().any(|value| *value > 0.5),
            _ => false,
        };
        self.screen.event(input)
    }

    fn show_cursor(&mut self, on_button: bool) {
        if on_button == self.on_button {
            return;
        }
        self.on_button = on_button;
        let cursor = if on_button { &self.hand } else { &self.arrow };
        if let Some(cursor) = cursor {
            cursor.set();
        }
    }

    // File boxes

    /// The function that gets the answer of a box; a cancel gives no paths.
    fn answer(&mut self) -> DialogCallback {
        self.box_open = true;
        let sender = self.sender.clone();
        Box::new(move |result, _| {
            sender.send(result.unwrap_or_default()).ok();
        })
    }

    fn choose_folder(&mut self) {
        if self.box_open {
            return;
        }
        let answer = self.answer();
        sdl3::dialog::show_open_folder_dialog(None::<&Path>, false, &self.window, answer);
    }

    fn choose_files(&mut self) {
        if self.box_open {
            return;
        }
        let answer = self.answer();
        let pattern = files::patterns();
        let filter = DialogFileFilter {
            name: da_i18n::text("web-files-drop-label"),
            pattern: &pattern,
        };
        let shown = show_open_file_dialog(&[filter], None::<&Path>, true, &self.window, answer);
        if let Err(error) = shown {
            self.box_open = false;
            eprintln!("no file box: {error}");
        }
    }

    /// Draws the screen when it changed, and gives the window the size of the content.
    fn draw(&mut self, events: &EventPump) -> Result<(), Box<dyn Error>> {
        let scale = self.window.display_scale();
        if scale <= 0.0 || (!self.changed && scale.to_bits() == self.scale.to_bits()) {
            return Ok(());
        }
        self.scale = scale;
        self.changed = false;
        self.renderer.set_device_pixel_ratio(scale);
        let painter = Painter::new(Rc::clone(&self.text));
        let scene = self.screen.build(f64::from(scale), &painter);
        let units = units_for_each_point(&self.window);
        let size = (
            whole(f64::from(WIDTH) * units),
            whole(f64::from(scene.height) / f64::from(scale) * units),
        );
        if self.window.size() != size {
            self.window.set_size(size.0, size.1)?;
            self.window.sync();
        }
        self.renderer
            .render(&scene, &Damage::full(scene.width, scene.height))
            .map_err(|error| format!("{error:?}"))?;
        if let Some(frame) = self.renderer.frame() {
            let page = self.screen.skin().color(da_ui_model::theme::PAGE);
            show_picture(&self.window, events, frame, 1.0, page, None)?;
        }
        Ok(())
    }
}
