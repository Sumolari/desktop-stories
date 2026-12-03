use std::error::Error;
use std::fs;
use std::process::ExitCode;
use std::time::Duration;

use da_engine::{Direction, World};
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

Without a zone number the window shows the start-up image first.
Keys: arrows = walk (or leave the start-up image), Page Up/Page Down = next/previous zone,
Home = start-up image, Escape = quit.";

/// The largest zone is 18 × 18 tiles of 32 pixels.
const WINDOW_SIZE: u32 = 18 * 32;
/// The window shows a new frame at least this often, also when no event comes.
const REDRAW_INTERVAL: Duration = Duration::from_millis(250);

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

/// What the window shows: the start-up image or the game.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Page {
    Startup,
    Playing(World),
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (daw, exe, first_zone) = match args.as_slice() {
        [daw, exe] => (daw, exe, None),
        [daw, exe, zone] => (daw, exe, Some(zone.parse::<u16>()?)),
        _ => return Err(USAGE.into()),
    };
    let read = |path: &str| fs::read(path).map_err(|error| format!("{path}: {error}"));
    let game = GameData::from_bytes(&read(daw)?, &read(exe)?)?;
    let last_zone = u16::try_from(game.zones.len())?
        .checked_sub(1)
        .ok_or("the game data has no zones")?;
    let enter = |zone: u16| -> Result<Page> {
        let zone = zone.min(last_zone);
        Ok(Page::Playing(
            World::new(&game, zone).ok_or(format!("zone {zone} has no free cell"))?,
        ))
    };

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

    let mut page = match first_zone {
        Some(zone) => enter(zone)?,
        None => Page::Startup,
    };
    let mut texture = show_page(&mut canvas, &texture_creator, &game, &page)?;
    loop {
        canvas.set_draw_color(Color::RGB(0, 0, 0));
        canvas.clear();
        canvas.copy(&texture, None, None)?;
        canvas.present();

        let Some(event) = events.wait_event_timeout(REDRAW_INTERVAL) else {
            continue;
        };
        let key = match event {
            Event::Quit { .. }
            | Event::KeyDown {
                keycode: Some(Keycode::Escape),
                ..
            } => return Ok(()),
            Event::KeyDown {
                keycode: Some(key), ..
            } => key,
            _ => continue,
        };
        let next = match (&mut page, key) {
            (_, Keycode::Home) => Page::Startup,
            (Page::Startup, Keycode::Up | Keycode::Down | Keycode::Left | Keycode::Right) => {
                enter(first_zone.unwrap_or(0))?
            }
            (Page::Playing(world), Keycode::PageDown) => enter(world.zone.saturating_add(1))?,
            (Page::Playing(world), Keycode::PageUp) => enter(world.zone.saturating_sub(1))?,
            (Page::Playing(world), key) => {
                let Some(direction) = direction(key) else {
                    continue;
                };
                world.walk(&game, direction);
                page.clone()
            }
            (Page::Startup, _) => continue,
        };
        page = next;
        texture = show_page(&mut canvas, &texture_creator, &game, &page)?;
    }
}

fn direction(key: Keycode) -> Option<Direction> {
    match key {
        Keycode::Up => Some(Direction::Up),
        Keycode::Down => Some(Direction::Down),
        Keycode::Left => Some(Direction::Left),
        Keycode::Right => Some(Direction::Right),
        _ => None,
    }
}

/// Renders the page into a new texture and sets the window title and logical size for it.
fn show_page<'a>(
    canvas: &mut WindowCanvas,
    texture_creator: &'a TextureCreator<WindowContext>,
    game: &GameData,
    page: &Page,
) -> Result<Texture<'a>> {
    let (image, title) = match page {
        Page::Startup => (game.startup_image.clone(), "start-up image".to_owned()),
        Page::Playing(world) => {
            let zone = world.current_zone(game);
            let image = render::render_zone_with(zone, &game.tiles, &world.sprites(game))?;
            let title = format!(
                "zone {} of {} - kind {} - {}x{} - hero at {}, {}",
                world.zone,
                game.zones.len() - 1,
                zone.kind,
                zone.width,
                zone.height,
                world.hero.position.x,
                world.hero.position.y,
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
