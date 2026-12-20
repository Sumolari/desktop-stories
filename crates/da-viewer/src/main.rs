//! Desktop Adventures for Windows and Linux: the Rust UI in an SDL3 window.
//!
//! It also runs on macOS, for tests on the development Mac; the app for macOS is in `apple/`.

// A release build opens no console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Mutex, MutexGuard};

use da_frontend::Play;
use sdl3::EventPump;
use sdl3::messagebox::{MessageBoxFlag, show_simple_message_box};

mod app;
mod audio;
mod files;
mod files_window;
mod input;
mod keys;
mod options;
mod pads;
mod place;
mod screen;
mod surface;

use files::{GameFiles, Profile};
use files_window::FilesWindow;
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
    let options = Options::read(std::env::args().skip(1), cfg!(debug_assertions))?;
    if options.notices {
        println!(
            "{}\n\n{}",
            da_title_logo::NOTICE.trim(),
            da_frontend::notices()
        );
        return Ok(());
    }
    // A touch gives only touch events, and a pen only mouse events.
    sdl3::hint::set("SDL_TOUCH_MOUSE_EVENTS", "0");
    sdl3::hint::set("SDL_PEN_TOUCH_EVENTS", "0");
    let sdl = sdl3::init()?;
    let mut events = sdl.event_pump()?;
    let data_folder = match &options.data_folder {
        Some(folder) => folder.clone(),
        None => sdl3::filesystem::get_pref_path("DeskAdv", "DeskAdv")
            .map_err(|error| format!("no folder for the options: {error:?}"))?,
    };
    std::fs::create_dir_all(&data_folder)?;
    let languages: Vec<String> = sys_locale::get_locales().collect();
    da_i18n::set_current(da_i18n::Language::negotiate(&languages));

    let mut profile = Profile::new(&data_folder);
    let video = sdl.video()?;
    let mut inputs = Inputs::new(Pads::new(sdl.gamepad()?));
    let Some(play) = game(
        &video,
        &mut events,
        &mut inputs,
        &options,
        &data_folder,
        &profile.read(),
    )?
    else {
        return Ok(());
    };
    profile.loaded(&play);
    let app = app::App::new(&sdl, play, inputs, profile, data_folder, options)?;
    app::run(app, &mut events, &sdl)?;
    Ok(())
}

/// The game from the folder of the arguments, the kept copies, or the folder of the program;
/// else the player gives the files. `None` when the player quits.
fn game(
    video: &sdl3::VideoSubsystem,
    events: &mut EventPump,
    inputs: &mut Inputs,
    options: &Options,
    data_folder: &Path,
    profile: &str,
) -> Result<Option<Play>, Box<dyn Error>> {
    if let Some(folder) = &options.game_folder {
        let files = GameFiles::find(folder).ok_or_else(|| {
            format!(
                "{}: {}",
                folder.display(),
                da_i18n::text("apple-files-none")
            )
        })?;
        return Ok(Some(files.load(profile, options.debug)?));
    }
    let kept = data_folder.join("GameFiles");
    let program_folder = std::env::current_exe()
        .ok()
        .and_then(|program| program.parent().map(Path::to_path_buf));
    let mut problem = None;
    for folder in [Some(kept.clone()), program_folder].into_iter().flatten() {
        match GameFiles::find(&folder).map(|files| files.load(profile, options.debug)) {
            Some(Ok(play)) => return Ok(Some(play)),
            Some(Err(error)) => problem = Some(files::cannot_read(&error)),
            None => {}
        }
    }
    FilesWindow::open(video, inputs, &kept, options, problem)?.ask(events, profile)
}

/// The game, also after a panic of another thread in it.
fn lock(play: &Mutex<Play>) -> MutexGuard<'_, Play> {
    play.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
