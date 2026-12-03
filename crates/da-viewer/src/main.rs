use std::error::Error;
use std::fs;
use std::process::ExitCode;
use std::time::Duration;

use da_formats::GameData;
use da_formats::image::IndexedImage;
use da_formats::render;
use sdl3::event::Event;
use sdl3::keyboard::Keycode;
use sdl3::pixels::{Color, PixelFormat};
use sdl3::render::{ScaleMode, Texture, TextureCreator, WindowCanvas};
use sdl3::sys::render::SDL_LOGICAL_PRESENTATION_LETTERBOX;
use sdl3::video::WindowContext;

const USAGE: &str = "usage: da-viewer <daw-file> <exe-file> [zone-number]

Keys: Left/Right = previous/next zone, Up/Down = 10 zones forward/back,
Home = start-up image, Escape = quit.";

/// The largest zone is 18 × 18 tiles of 32 pixels.
const WINDOW_SIZE: u32 = 18 * 32;
/// The window shows a new frame at least this often, also when no event comes.
const REDRAW_INTERVAL: Duration = Duration::from_millis(250);
const BIG_STEP: usize = 10;

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("da-viewer: {error}");
            ExitCode::FAILURE
        }
    }
}

/// What the window shows: the start-up image or one zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Startup,
    Zone(usize),
}

impl Page {
    fn step(self, delta: isize, zone_count: usize) -> Self {
        let current = match self {
            Self::Startup => 0,
            Self::Zone(index) => index,
        };
        let target = current.saturating_add_signed(delta).min(zone_count - 1);
        Self::Zone(target)
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (daw, exe, first_page) = match args.as_slice() {
        [daw, exe] => (daw, exe, Page::Startup),
        [daw, exe, zone] => (daw, exe, Page::Zone(zone.parse()?)),
        _ => return Err(USAGE.into()),
    };
    let read = |path: &str| fs::read(path).map_err(|error| format!("{path}: {error}"));
    let game = GameData::from_bytes(&read(daw)?, &read(exe)?)?;
    if game.zones.is_empty() {
        return Err("the game data has no zones".into());
    }
    let first_page = first_page.step(0, game.zones.len());

    let sdl = sdl3::init()?;
    let window = sdl
        .video()?
        .window("da-viewer", WINDOW_SIZE, WINDOW_SIZE)
        .position_centered()
        .resizable()
        .build()?;
    let mut canvas = window.into_canvas();
    let texture_creator = canvas.texture_creator();
    let mut events = sdl.event_pump()?;

    let mut page = first_page;
    let mut texture = show_page(&mut canvas, &texture_creator, &game, page)?;
    loop {
        canvas.set_draw_color(Color::RGB(0, 0, 0));
        canvas.clear();
        canvas.copy(&texture, None, None)?;
        canvas.present();

        let Some(event) = events.wait_event_timeout(REDRAW_INTERVAL) else {
            continue;
        };
        let next = match event {
            Event::Quit { .. }
            | Event::KeyDown {
                keycode: Some(Keycode::Escape),
                ..
            } => return Ok(()),
            Event::KeyDown {
                keycode: Some(key), ..
            } => match key {
                Keycode::Right => page.step(1, game.zones.len()),
                Keycode::Left => page.step(-1, game.zones.len()),
                Keycode::Up => page.step(BIG_STEP.cast_signed(), game.zones.len()),
                Keycode::Down => page.step(-BIG_STEP.cast_signed(), game.zones.len()),
                Keycode::Home => Page::Startup,
                _ => page,
            },
            _ => page,
        };
        if next != page {
            page = next;
            texture = show_page(&mut canvas, &texture_creator, &game, page)?;
        }
    }
}

/// Renders the page into a new texture and sets the window title and logical size for it.
fn show_page<'a>(
    canvas: &mut WindowCanvas,
    texture_creator: &'a TextureCreator<WindowContext>,
    game: &GameData,
    page: Page,
) -> Result<Texture<'a>> {
    let (image, title) = match page {
        Page::Startup => (game.startup_image.clone(), "start-up image".to_owned()),
        Page::Zone(index) => {
            let zone = &game.zones[index];
            let image = render::render_zone(zone, &game.tiles)?;
            let title = format!(
                "zone {index} of {} - kind {} - {}x{}",
                game.zones.len() - 1,
                zone.kind,
                zone.width,
                zone.height
            );
            (image, title)
        }
    };
    canvas.window().set_title(&format!("da-viewer - {title}"))?;
    upload(canvas, texture_creator, &image, game)
}

fn upload<'a>(
    canvas: &mut WindowCanvas,
    texture_creator: &'a TextureCreator<WindowContext>,
    image: &IndexedImage,
    game: &GameData,
) -> Result<Texture<'a>> {
    let width = u32::try_from(image.width)?;
    let height = u32::try_from(image.height)?;
    let mut texture =
        texture_creator.create_texture_streaming(PixelFormat::RGBA32, width, height)?;
    texture.set_scale_mode(ScaleMode::Nearest);
    texture.update(None, &image.to_rgba(&game.palette), image.width * 4)?;
    canvas.set_logical_size(width, height, SDL_LOGICAL_PRESENTATION_LETTERBOX)?;
    Ok(texture)
}
