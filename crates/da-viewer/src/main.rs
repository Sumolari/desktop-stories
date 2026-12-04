use std::error::Error;
use std::fs;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use da_engine::{Buttons, DEFAULT_TICK_LENGTH, GameState};
use da_formats::GameData;
use da_formats::character::{CharacterKind, ITEM_FRAME};
use da_formats::image::IndexedImage;
use sdl3::event::Event;
use sdl3::keyboard::{KeyboardState, Keycode, Scancode};
use sdl3::pixels::{Color, PixelFormat};
use sdl3::render::{ScaleMode, Texture, TextureCreator, WindowCanvas};
use sdl3::sys::render::SDL_LOGICAL_PRESENTATION_LETTERBOX;
use sdl3::video::WindowContext;

const USAGE: &str = "usage: da-viewer <daw-file> <exe-file> [zone-number]

Without a zone number the window shows the start-up image first.
Keys: arrows = walk (hold to keep walking; also leave the start-up image),
Space or Enter = close a message (the message text shows in the terminal),
Insert or A = attack, W = equip the next weapon (the viewer does not check the inventory),
Page Up/Page Down = previous/next zone, Home = start-up image, Escape = quit,
+ or - = faster or slower game (tick length 96 to 185 ms, default 140 ms, as in the
original \"Velocidad del Juego\" option).";

/// The game picture is 18 × 18 tiles of 32 pixels.
const WINDOW_SIZE: u32 = 18 * 32;
/// Seed of the random parts of the game. Fixed, so that two sessions with the same keys
/// play the same.
const SEED: u64 = 0;
/// How much one press of + or - changes the tick length.
const SPEED_STEP: Duration = Duration::from_millis(10);
/// When the window falls this far behind the game clock, it skips the missed ticks.
const MAX_LAG: Duration = Duration::from_secs(1);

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
    Playing(Box<GameState>),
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
    let enter = |zone: u16, tick_length: Duration| -> Result<Page> {
        let zone = zone.min(last_zone);
        let mut state =
            GameState::new(&game, zone, SEED).ok_or(format!("zone {zone} has no free cell"))?;
        state.set_tick_length(tick_length);
        Ok(Page::Playing(Box::new(state)))
    };
    let mut tick_length = DEFAULT_TICK_LENGTH;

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
        Some(zone) => enter(zone, tick_length)?,
        None => Page::Startup,
    };
    let mut texture = show_page(&mut canvas, &texture_creator, &game, &page)?;
    let mut next_tick = Instant::now();
    loop {
        let mut next_page = None;
        for event in events.poll_iter() {
            let Event::KeyDown {
                keycode: Some(key), ..
            } = event
            else {
                if let Event::Quit { .. } = event {
                    return Ok(());
                }
                continue;
            };
            next_page = match (&page, key) {
                (_, Keycode::Escape) => return Ok(()),
                (_, Keycode::Home) => Some(Page::Startup),
                (Page::Startup, Keycode::Up | Keycode::Down | Keycode::Left | Keycode::Right) => {
                    Some(enter(first_zone.unwrap_or(0), tick_length)?)
                }
                (Page::Playing(state), Keycode::PageDown) => {
                    Some(enter(state.world.zone.saturating_add(1), tick_length)?)
                }
                (Page::Playing(state), Keycode::PageUp) => {
                    Some(enter(state.world.zone.saturating_sub(1), tick_length)?)
                }
                (Page::Playing(state), _) if let Some(state) = changed(&game, state, key) => {
                    tick_length = state.tick_length();
                    Some(Page::Playing(state))
                }
                _ => next_page,
            };
        }

        let now = Instant::now();
        if now.duration_since(next_tick) > MAX_LAG {
            next_tick = now;
        }
        if let (None, Page::Playing(state)) = (&next_page, &page) {
            let buttons = held_buttons(&events.keyboard_state());
            let mut current = state.clone();
            while next_tick <= now {
                *current = current.step(&game, buttons).state;
                next_tick += current.tick_length();
            }
            if current.message != state.message
                && let Some(message) = &current.message
            {
                println!("{}\n(press Space or Enter)\n", message.text);
            }
            if current.world == state.world && current.message == state.message {
                page = Page::Playing(current);
            } else {
                next_page = Some(Page::Playing(current));
            }
        }
        if let Some(next) = next_page {
            page = next;
            texture = show_page(&mut canvas, &texture_creator, &game, &page)?;
        }

        present(&mut canvas, &texture)?;
        std::thread::sleep(
            next_tick
                .saturating_duration_since(Instant::now())
                .min(tick_length),
        );
    }
}

/// Shows `texture` on a black window.
fn present(canvas: &mut WindowCanvas, texture: &Texture) -> Result<()> {
    canvas.set_draw_color(Color::RGB(0, 0, 0));
    canvas.clear();
    canvas.copy(texture, None, None)?;
    canvas.present();
    Ok(())
}

/// The state after a key that changes the game: W for the weapon, + or - for the speed.
fn changed(game: &GameData, state: &GameState, key: Keycode) -> Option<Box<GameState>> {
    if key == Keycode::W {
        Some(with_next_weapon(game, state))
    } else {
        speed_key(key).map(|faster| with_speed_changed(state, faster))
    }
}

/// `Some(true)` for the keys that make the game faster, `Some(false)` for slower.
fn speed_key(key: Keycode) -> Option<bool> {
    match key {
        Keycode::Plus | Keycode::Equals | Keycode::KpPlus => Some(true),
        Keycode::Minus | Keycode::KpMinus => Some(false),
        _ => None,
    }
}

/// A copy of `state` with a tick length one step shorter (faster) or longer (slower).
fn with_speed_changed(state: &GameState, faster: bool) -> Box<GameState> {
    let mut state = Box::new(state.clone());
    let length = state.tick_length();
    state.set_tick_length(if faster {
        length.saturating_sub(SPEED_STEP)
    } else {
        length + SPEED_STEP
    });
    println!("tick length: {} ms", state.tick_length().as_millis());
    state
}

fn held_buttons(keyboard: &KeyboardState) -> Buttons {
    [
        (Scancode::Up, Buttons::UP),
        (Scancode::Down, Buttons::DOWN),
        (Scancode::Left, Buttons::LEFT),
        (Scancode::Right, Buttons::RIGHT),
        (Scancode::Space, Buttons::ACTION),
        (Scancode::Return, Buttons::ACTION),
        (Scancode::LShift, Buttons::PUSH),
        (Scancode::RShift, Buttons::PUSH),
        (Scancode::Insert, Buttons::ATTACK),
        (Scancode::A, Buttons::ATTACK),
    ]
    .into_iter()
    .filter(|(scancode, _)| keyboard.is_scancode_pressed(*scancode))
    .fold(Buttons::NONE, |buttons, (_, button)| buttons.with(button))
}

/// A copy of `state` with the next weapon of the game equipped, after the last one none.
fn with_next_weapon(game: &GameData, state: &GameState) -> Box<GameState> {
    let mut state = Box::new(state.clone());
    let weapons: Vec<(u16, u16)> = game
        .characters
        .iter()
        .filter(|(_, character)| character.kind == CharacterKind::Weapon)
        .filter_map(|(number, character)| Some((*number, character.frames[ITEM_FRAME]?)))
        .collect();
    let next = match state.world.weapon {
        None => weapons.first(),
        Some(current) => weapons
            .iter()
            .skip_while(|(number, _)| *number != current)
            .nth(1),
    };
    if let Some(&(number, item)) = next {
        state.world.equip_weapon(game, item);
        println!("weapon: {}", game.characters[&number].name);
    } else {
        state.world.weapon = None;
        println!("weapon: none");
    }
    state
}

/// Renders the page into a new texture and sets the window title and logical size for it.
/// The game picture is the same as in the videos of `da-tool play`.
fn show_page<'a>(
    canvas: &mut WindowCanvas,
    texture_creator: &'a TextureCreator<WindowContext>,
    game: &GameData,
    page: &Page,
) -> Result<Texture<'a>> {
    let (image, title) = match page {
        Page::Startup => (game.startup_image.clone(), "start-up image".to_owned()),
        Page::Playing(state) => {
            let world = &state.world;
            let zone = world.current_zone();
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
            (da_replay::frame(game, state)?, title)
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
