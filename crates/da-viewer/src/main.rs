//! Desktop Stories for Windows and Linux: the Rust UI in an SDL3 window.
//!
//! It also runs on macOS, for tests on the development Mac; the app for macOS is in `apple/`.

// A release build opens no console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Mutex, MutexGuard};

use da_formats::GameKind;
use da_frontend::Play;
use da_ui_host::game_folders::GameFolders;
use sdl3::EventPump;
use sdl3::messagebox::{MessageBoxFlag, show_simple_message_box};

mod app;
mod audio;
mod data_folder;
mod file_manager;
mod files;
mod files_window;
mod input;
mod keys;
mod options;
mod pads;
mod perf;
mod place;
mod screen;
mod surface;

use app::{Change, Start};
use files::{GameFiles, Profile};
use files_window::{Answer, FilesWindow};
use input::Inputs;
use options::Options;
use pads::Pads;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            let text = error.to_string();
            show_simple_message_box(MessageBoxFlag::ERROR, screen::TITLE, &text, None).ok();
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut options = Options::read(std::env::args().skip(1), cfg!(debug_assertions))?;
    if options.notices {
        println!("{}", da_frontend::notices());
        return Ok(());
    }
    // A touch gives only touch events, and a pen only mouse events.
    sdl3::hint::set("SDL_TOUCH_MOUSE_EVENTS", "0");
    sdl3::hint::set("SDL_PEN_TOUCH_EVENTS", "0");
    // The click that activates the window also presses the button under it.
    sdl3::hint::set("SDL_MOUSE_FOCUS_CLICKTHROUGH", "1");
    sdl3::set_app_metadata(
        Some(screen::TITLE),
        Some(env!("CARGO_PKG_VERSION")),
        Some(screen::APP_ID),
    )?;
    let sdl = sdl3::init()?;
    let mut events = sdl.event_pump()?;
    let data_folder = match &options.data_folder {
        Some(folder) => folder.clone(),
        None => sdl3::filesystem::get_pref_path("", data_folder::NAME)
            .map(data_folder::of_options)
            .map_err(|error| format!("no folder for the options: {error:?}"))?,
    };
    std::fs::create_dir_all(&data_folder)?;
    da_ui_rendering::texture::set_cache_folder(texture_cache(&options, &data_folder));
    let languages: Vec<String> = sys_locale::get_locales().collect();
    da_i18n::set_current(da_i18n::Language::negotiate(&languages));

    let mut profile = Profile::new(&data_folder);
    let video = sdl.video()?;
    let mut inputs = Inputs::new(Pads::new(sdl.gamepad()?));
    // A demo and a replay use the default options (see `da_pilot::Program::start`).
    let options_text = match options.program {
        Some(_) => String::new(),
        None => profile.read(),
    };
    let Some((mut play, mut folder)) = game(
        &video,
        &mut events,
        &mut inputs,
        &options,
        &data_folder,
        &options_text,
    )?
    else {
        return Ok(());
    };
    let mut start = Start::GoOn;
    loop {
        profile.loaded(&play);
        let app = app::App::new(
            &sdl,
            app::FirstGame { play, start },
            inputs,
            profile,
            data_folder.clone(),
            &folder,
            options.clone(),
        )?;
        let Some((app, next)) = run_or_change(app, &mut events, &sdl, &options, &data_folder)?
        else {
            return Ok(());
        };
        (inputs, profile) = app.end();
        app::FirstGame { play, start } = next;
        // The keys of the script are for the first game.
        options.keys.clear();
        folder = game_folders(&data_folder).of(play.game_kind());
    }
}

/// The folder of the noise textures, a cache: on Windows in the `%LOCALAPPDATA%` folder, so it
/// does not move with a roaming profile; in the data folder when the options give one, or
/// when there is no `%LOCALAPPDATA%` folder.
fn texture_cache(options: &Options, data_folder: &Path) -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA")
        .filter(|_| cfg!(windows) && options.data_folder.is_none())
        .map(|folder| data_folder::in_folder(Path::new(&folder)));
    local
        .unwrap_or_else(|| data_folder.to_path_buf())
        .join("Textures")
}

/// The folders with the copies of the files that the player gave.
fn game_folders(data_folder: &Path) -> GameFolders {
    GameFolders::new(data_folder.join("GameFiles"))
}

/// The folder of the files that the player gives, until Play.
fn new_folder(data_folder: &Path) -> PathBuf {
    data_folder.join("NewGameFiles")
}

/// Runs the game until the player ends it, or until the player gives other game files or picks
/// the other game: then gives the old app and the new game.
fn run_or_change(
    mut app: app::App,
    events: &mut EventPump,
    sdl: &sdl3::Sdl,
    options: &Options,
    data_folder: &Path,
) -> Result<Option<(app::App, app::FirstGame)>, Box<dyn Error>> {
    let video = sdl.video()?;
    let games = game_folders(data_folder);
    let new = new_folder(data_folder);
    loop {
        let Some((same_app, change)) = app::run(app, events, sdl)? else {
            return Ok(None);
        };
        app = same_app;
        if let Change::Game(game, start) = change {
            let shows = options.program.is_some();
            let profile = if shows {
                String::new()
            } else {
                app.profile_text()
            };
            match other_game(&games, game, &profile, options.debug) {
                Ok(play) => {
                    if !shows {
                        games.played(game)?;
                    }
                    return Ok(Some((app, app::FirstGame { play, start })));
                }
                Err(error) if shows => return Err(error.into()),
                Err(error) => app.show_error(&files::cannot_read(&error)),
            }
            continue;
        }
        files::remove(&new)?;
        app.set_waiting(true);
        let profile = app.profile_text();
        let answer = FilesWindow::open(&video, app.inputs(), &new, &games, options, None)?
            .changing()
            .ask(events, &profile)?;
        files::remove(&new)?;
        match answer {
            Answer::Play(play) => {
                let start = Start::NewWorld;
                return Ok(Some((app, app::FirstGame { play: *play, start })));
            }
            Answer::Leave => app.set_waiting(false),
            Answer::End => {
                app.end();
                return Ok(None);
            }
        }
    }
}

/// The game `game` from its kept copies.
fn other_game(
    games: &GameFolders,
    game: GameKind,
    profile: &str,
    debug: bool,
) -> Result<Play, String> {
    let files = GameFiles::find(&games.of(game))
        .ok_or_else(|| da_i18n::text("apple-files-none").to_owned())?;
    files.load(profile, debug)
}

/// The game from the folder of the arguments, the kept copies, or the folder of the program;
/// else the player gives the files. With the folder of its files. `None` when the player quits.
fn game(
    video: &sdl3::VideoSubsystem,
    events: &mut EventPump,
    inputs: &mut Inputs,
    options: &Options,
    data_folder: &Path,
    profile: &str,
) -> Result<Option<(Play, PathBuf)>, Box<dyn Error>> {
    if let Some(folder) = &options.game_folder {
        let files = GameFiles::find(folder).ok_or_else(|| {
            format!(
                "{}: {}",
                folder.display(),
                da_i18n::text("apple-files-none")
            )
        })?;
        let play = files.load(profile, options.debug)?;
        return Ok(Some((play, folder.clone())));
    }
    let games = game_folders(data_folder);
    games.repair()?;
    let first = match &options.program {
        Some(program) => program.first_game(&games.games())?,
        None => games.first(),
    };
    let kept = first.map(|game| games.of(game));
    let program_folder = std::env::current_exe()
        .ok()
        .and_then(|program| program.parent().map(Path::to_path_buf));
    let new = new_folder(data_folder);
    let mut problem = None;
    for folder in [kept, program_folder].into_iter().flatten() {
        match GameFiles::find(&folder).map(|files| files.load(profile, options.debug)) {
            Some(Ok(play)) => return Ok(Some((play, folder))),
            Some(Err(error)) => problem = Some(files::cannot_read(&error)),
            None => {}
        }
    }
    let window = FilesWindow::open(video, inputs, &new, &games, options, problem)?;
    Ok(match window.ask(events, profile)? {
        Answer::Play(play) => {
            let folder = games.of(play.game_kind());
            Some((*play, folder))
        }
        Answer::Leave | Answer::End => None,
    })
}

/// The game, also after a panic of another thread in it.
fn lock(play: &Mutex<Play>) -> MutexGuard<'_, Play> {
    play.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
