use std::error::Error;
use std::fs;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use da_engine::{Buttons, Command, DEFAULT_TICK_LENGTH, GameState, Outcome};
use da_formats::GameData;
use da_formats::character::{CharacterKind, ITEM_FRAME};
use da_formats::image::IndexedImage;
use da_session::Session;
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
1 to 9 = drop that inventory item on the hero, I = show the inventory in the terminal,
G = give the hero test items (Hierbabuena, Botiquín, Plátanos, Tequila),
Page Up/Page Down = previous/next zone, Home = start-up image, Escape = quit,
F = show the frames presented in the last second (one for each screen refresh),
+ or - = faster or slower game (tick length 96 to 185 ms, default 140 ms, as in the
original \"Velocidad del Juego\" option).";

/// The items that G gives: three healing items and one harmful item.
const TEST_ITEMS: [u16; 4] = [696, 1085, 1133, 1038];

/// The game picture is 18 × 18 tiles of 32 pixels.
const WINDOW_SIZE: u32 = 18 * 32;
/// Seed of the random parts of the game. Fixed, so that two sessions with the same keys
/// play the same.
const SEED: u64 = 0;
/// How much one press of + or - changes the tick length.
const SPEED_STEP: Duration = Duration::from_millis(10);
/// The shortest time of one frame. With vsync, presenting a frame waits for the screen
/// refresh, so frames are longer; without vsync, this limit keeps the loop from using a
/// whole processor core.
const MIN_FRAME_TIME: Duration = Duration::from_millis(2);
/// The keys of the buttons. The original game uses Shift to push and Space or Insert to
/// attack.
const KEYS: [(Scancode, Buttons); 10] = [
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
];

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
    Playing(Box<Session>),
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
        Ok(Page::Playing(Box::new(Session::new(state))))
    };
    let mut tick_length = DEFAULT_TICK_LENGTH;

    let sdl = sdl3::init()?;
    let window = sdl
        .video()?
        .window("da-viewer", WINDOW_SIZE, WINDOW_SIZE)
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
    let mut events = sdl.event_pump()?;

    let mut page = match first_zone {
        Some(zone) => enter(zone, tick_length)?,
        None => Page::Startup,
    };
    let mut texture = show_page(&mut canvas, &texture_creator, &game, &page)?;
    let mut frame_rate = FrameRate::new(Instant::now());
    loop {
        let mut next_page = None;
        let mut redraw = false;
        let mut outcomes = Vec::new();
        for event in events.poll_iter() {
            if let Event::Quit { .. } = event {
                return Ok(());
            }
            let Some(key_event) = KeyEvent::of(&event) else {
                continue;
            };
            if let Page::Playing(session) = &mut page {
                outcomes.extend(key_event.play(&game, session));
            }
            let (true, Some(key)) = (key_event.down, key_event.keycode) else {
                continue;
            };
            match (&mut page, key) {
                (_, Keycode::Escape) => return Ok(()),
                (_, Keycode::Home) => next_page = Some(Page::Startup),
                (_, Keycode::F) => println!("frames in the last second: {}", frame_rate.last),
                (Page::Startup, Keycode::Up | Keycode::Down | Keycode::Left | Keycode::Right) => {
                    next_page = Some(enter(first_zone.unwrap_or(0), tick_length)?);
                }
                (Page::Playing(session), Keycode::PageDown) => {
                    let zone = session.state().world.zone.saturating_add(1);
                    next_page = Some(enter(zone, tick_length)?);
                }
                (Page::Playing(session), Keycode::PageUp) => {
                    let zone = session.state().world.zone.saturating_sub(1);
                    next_page = Some(enter(zone, tick_length)?);
                }
                (Page::Playing(session), _) => {
                    redraw |= debug_key(&game, session, key);
                    tick_length = session.state().tick_length();
                }
                _ => {}
            }
        }

        let now = Instant::now();
        frame_rate.count(now);
        if let Page::Playing(session) = &mut page {
            // The same clock as the event times (SDL_GetTicksNS), in milliseconds.
            let sdl_now = Duration::from_millis(sdl3::timer::ticks());
            outcomes.extend(session.advance_to(&game, sdl_now));
            // In case a key event was lost, for example when the window lost the focus.
            session.set_held(held_buttons(&events.keyboard_state()));
        }
        for outcome in &outcomes {
            report(&game, outcome);
        }
        redraw |= !outcomes.is_empty();
        if let Some(next) = next_page {
            page = next;
            redraw = true;
        }
        if redraw {
            texture = show_page(&mut canvas, &texture_creator, &game, &page)?;
        }

        present(&mut canvas, &texture)?;
        std::thread::sleep(MIN_FRAME_TIME.saturating_sub(now.elapsed()));
    }
}

/// A key that went down or up, with its time on the SDL clock (`SDL_GetTicksNS`).
struct KeyEvent {
    keycode: Option<Keycode>,
    scancode: Option<Scancode>,
    time: Duration,
    down: bool,
}

impl KeyEvent {
    fn of(event: &Event) -> Option<Self> {
        let (keycode, scancode, timestamp, down) = match *event {
            Event::KeyDown {
                keycode,
                scancode,
                timestamp,
                ..
            } => (keycode, scancode, timestamp, true),
            Event::KeyUp {
                keycode,
                scancode,
                timestamp,
                ..
            } => (keycode, scancode, timestamp, false),
            _ => return None,
        };
        Some(Self {
            keycode,
            scancode,
            time: Duration::from_nanos(timestamp),
            down,
        })
    }

    /// Runs the ticks that were due before the event, then presses or releases its
    /// button, so that the event reaches the first tick after it.
    fn play(&self, game: &GameData, session: &mut Session) -> Vec<Outcome> {
        let outcomes = session.advance_to(game, self.time);
        match (self.scancode.and_then(button), self.down) {
            (Some(button), true) => session.press(button),
            (Some(button), false) => session.release(button),
            (None, _) => {}
        }
        outcomes
    }
}

/// Counts the frames that the window presents in each second.
struct FrameRate {
    start: Instant,
    frames: u32,
    /// The frames of the last whole second.
    last: u32,
}

impl FrameRate {
    fn new(now: Instant) -> Self {
        Self {
            start: now,
            frames: 0,
            last: 0,
        }
    }

    fn count(&mut self, now: Instant) {
        self.frames += 1;
        if now.duration_since(self.start) >= Duration::from_secs(1) {
            self.last = self.frames;
            self.frames = 0;
            self.start = now;
        }
    }
}

/// Prints what the player needs to know in the terminal: a new text, and the result of
/// a drop.
fn report(game: &GameData, outcome: &Outcome) {
    if let Command::DropItemOnHero { item } = outcome.command {
        if outcome.events.is_empty() {
            println!("cannot drop {item} {} now", item_name(game, item));
        } else {
            println!(
                "dropped {item} {}: {:?}",
                item_name(game, item),
                outcome.events
            );
        }
    }
    let said = outcome
        .events
        .iter()
        .any(|event| matches!(event, da_engine::Event::Said { .. }));
    if let (true, Some(message)) = (said, &outcome.state.message) {
        println!("{}\n(press Space or Enter)\n", message.text);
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

/// Handles the keys that change the game outside the rules: W for the weapon, G and 1 to
/// 9 for items, + or - for the speed. I only shows the inventory. Returns true when the
/// picture can change.
fn debug_key(game: &GameData, session: &mut Session, key: Keycode) -> bool {
    match key {
        Keycode::W => equip_next_weapon(game, session.state_mut()),
        Keycode::I => {
            print_inventory(game, session.state());
            return false;
        }
        Keycode::G => {
            session.state_mut().world.inventory.extend(TEST_ITEMS);
            print_inventory(game, session.state());
        }
        _ => {
            if let Some(index) = item_key(key) {
                match session.state().world.inventory.get(index) {
                    Some(&item) => session.queue(Command::DropItemOnHero { item }),
                    None => println!("no item {}", index + 1),
                }
                return false;
            }
            let Some(faster) = speed_key(key) else {
                return false;
            };
            change_speed(session.state_mut(), faster);
        }
    }
    true
}

/// The inventory index of keys 1 to 9.
fn item_key(key: Keycode) -> Option<usize> {
    [
        Keycode::_1,
        Keycode::_2,
        Keycode::_3,
        Keycode::_4,
        Keycode::_5,
        Keycode::_6,
        Keycode::_7,
        Keycode::_8,
        Keycode::_9,
    ]
    .iter()
    .position(|&number| number == key)
}

fn item_name(game: &GameData, item: u16) -> &str {
    game.tile_names
        .get(&item)
        .map_or("(no name)", String::as_str)
}

fn print_inventory(game: &GameData, state: &GameState) {
    println!("inventory:");
    for (index, &item) in state.world.inventory.iter().enumerate() {
        println!("  {} = {item} {}", index + 1, item_name(game, item));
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

/// Makes the tick length one step shorter (faster) or longer (slower).
fn change_speed(state: &mut GameState, faster: bool) {
    let length = state.tick_length();
    state.set_tick_length(if faster {
        length.saturating_sub(SPEED_STEP)
    } else {
        length + SPEED_STEP
    });
    println!("tick length: {} ms", state.tick_length().as_millis());
}

fn button(scancode: Scancode) -> Option<Buttons> {
    KEYS.iter()
        .find(|(key, _)| *key == scancode)
        .map(|(_, button)| *button)
}

fn held_buttons(keyboard: &KeyboardState) -> Buttons {
    KEYS.into_iter()
        .filter(|(scancode, _)| keyboard.is_scancode_pressed(*scancode))
        .fold(Buttons::NONE, |buttons, (_, button)| buttons.with(button))
}

/// Equips the next weapon of the game, after the last one none.
fn equip_next_weapon(game: &GameData, state: &mut GameState) {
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
}

/// Renders the page into a new texture and sets the window title and logical size for it.
/// The game picture is the same as in the videos of `da-cli render`.
fn show_page<'a>(
    canvas: &mut WindowCanvas,
    texture_creator: &'a TextureCreator<WindowContext>,
    game: &GameData,
    page: &Page,
) -> Result<Texture<'a>> {
    let (image, title) = match page {
        Page::Startup => (game.startup_image.clone(), "start-up image".to_owned()),
        Page::Playing(session) => {
            let world = &session.state().world;
            let zone = world.current_zone();
            let weapon = world
                .weapon
                .and_then(|number| game.characters.get(&number))
                .map_or("none", |character| character.name.as_str());
            let title = format!(
                "zone {} of {} - kind {} - {}x{} - hero at {}, {} - health {} - weapon {weapon}",
                world.zone,
                game.zones.len() - 1,
                zone.kind,
                zone.width,
                zone.height,
                world.hero.position.x,
                world.hero.position.y,
                world.health.value(),
            );
            (da_render::frame(game, &session.scene(game))?, title)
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
