use std::error::Error;
use std::fs;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use da_engine::{Buttons, MouseAction};
use da_formats::GameData;
use da_frontend::{Key, KeyChange, Picture, Play, Toggle, key_help};
use sdl3::event::Event;
use sdl3::keyboard::{KeyboardState, Keycode, Mod, Scancode};
use sdl3::mouse::MouseButton;
use sdl3::pixels::{Color, PixelFormat};
use sdl3::render::{ScaleMode, Texture, TextureCreator, WindowCanvas};
use sdl3::sys::render::SDL_LOGICAL_PRESENTATION_LETTERBOX;
use sdl3::video::WindowContext;

const USAGE: &str = "usage: da-viewer <daw-file> <exe-file> [zone-number]

Without a zone number the window shows the start-up image first, and the arrows start
zone 0. Texts of the game and results of the keys show in the terminal.
Keys of the viewer: Escape = quit.
Keys of the game: ";

/// The game picture is 18 × 18 tiles of 32 pixels.
const WINDOW_SIZE: u32 = 18 * 32;
/// The shortest time of one frame. With vsync, presenting a frame waits for the screen
/// refresh, so frames are longer; without vsync, this limit keeps the loop from using a
/// whole processor core.
const MIN_FRAME_TIME: Duration = Duration::from_millis(2);
/// The game buttons use the place of the key on the keyboard (scancode), as the original
/// game; the other keys use the character on the key (keycode), so that `+` works on
/// every keyboard layout. Space attacks, as in the original game, and also closes a
/// text.
const BUTTON_KEYS: [(Scancode, Buttons); 15] = [
    (Scancode::Up, Buttons::UP),
    (Scancode::Down, Buttons::DOWN),
    (Scancode::Left, Buttons::LEFT),
    (Scancode::Right, Buttons::RIGHT),
    (Scancode::Home, Buttons::UP_LEFT),
    (Scancode::PageUp, Buttons::UP_RIGHT),
    (Scancode::End, Buttons::DOWN_LEFT),
    (Scancode::PageDown, Buttons::DOWN_RIGHT),
    (Scancode::Space, Buttons::ACTION.with(Buttons::ATTACK)),
    (Scancode::Return, Buttons::ACTION),
    (Scancode::KpEnter, Buttons::ACTION),
    (Scancode::LShift, Buttons::PUSH),
    (Scancode::RShift, Buttons::PUSH),
    (Scancode::Insert, Buttons::ATTACK),
    (Scancode::A, Buttons::ATTACK),
];
/// With Num Lock off, the number pad keys are the arrows, Home, Page Up, End, Page Down
/// and Insert, as for the original game. With Num Lock on, they do not walk.
const NUM_PAD_KEYS: [(Scancode, Buttons); 9] = [
    (Scancode::Kp8, Buttons::UP),
    (Scancode::Kp2, Buttons::DOWN),
    (Scancode::Kp4, Buttons::LEFT),
    (Scancode::Kp6, Buttons::RIGHT),
    (Scancode::Kp7, Buttons::UP_LEFT),
    (Scancode::Kp9, Buttons::UP_RIGHT),
    (Scancode::Kp1, Buttons::DOWN_LEFT),
    (Scancode::Kp3, Buttons::DOWN_RIGHT),
    (Scancode::Kp0, Buttons::ATTACK),
];
const ITEM_KEYS: [Keycode; 9] = [
    Keycode::_1,
    Keycode::_2,
    Keycode::_3,
    Keycode::_4,
    Keycode::_5,
    Keycode::_6,
    Keycode::_7,
    Keycode::_8,
    Keycode::_9,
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

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (daw, exe, first_zone) = match args.as_slice() {
        [daw, exe] => (daw, exe, None),
        [daw, exe, zone] => (daw, exe, Some(zone.parse::<u16>()?)),
        _ => return Err(format!("{USAGE}{}.", key_help()).into()),
    };
    let read = |path: &str| fs::read(path).map_err(|error| format!("{path}: {error}"));
    let game = GameData::from_bytes(&read(daw)?, &read(exe)?)?;
    let mut play = Play::new(game, first_zone.unwrap_or(0));
    for (info, on) in play.toggles().iter() {
        let value = if on { "on" } else { "off" };
        let key = info.key.to_ascii_uppercase();
        println!(
            "toggle {} = {value} (key {key}): {}",
            info.name, info.description
        );
    }
    if let Some(zone) = first_zone {
        play.start(zone)?;
    }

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

    let mut texture = None;
    let start = Instant::now();
    loop {
        for event in events.poll_iter() {
            if let Event::Quit { .. } = event {
                return Ok(());
            }
            if let Some((action, x, y, time)) = mouse_event(&event, &canvas) {
                play.mouse(action, x, y, time);
                continue;
            }
            let Some(key_event) = KeyEvent::of(&event) else {
                continue;
            };
            match (key_event.change, key_event.keycode) {
                (KeyChange::Down, Some(Keycode::Escape)) => return Ok(()),
                _ => {
                    if let Some(key) = key_event.key() {
                        play.key(key, key_event.change, key_event.time);
                    }
                }
            }
        }

        let now = Instant::now();
        play.count_frame(now.duration_since(start));
        // The same clock as the event times (SDL_GetTicksNS), in milliseconds.
        let redraw = play.advance_to(Duration::from_millis(sdl3::timer::ticks()));
        // In case a key event was lost, for example when the window lost the focus.
        let num_lock = sdl.keyboard().mod_state().contains(Mod::NUMMOD);
        play.set_held(held_buttons(&events.keyboard_state(), num_lock));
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

/// A key that went down or up, with its time on the SDL clock (`SDL_GetTicksNS`).
struct KeyEvent {
    keycode: Option<Keycode>,
    scancode: Option<Scancode>,
    num_lock: bool,
    time: Duration,
    change: KeyChange,
}

impl KeyEvent {
    fn of(event: &Event) -> Option<Self> {
        let (keycode, scancode, keymod, timestamp, change) = match *event {
            Event::KeyDown {
                keycode,
                scancode,
                keymod,
                timestamp,
                repeat,
                ..
            } => (
                keycode,
                scancode,
                keymod,
                timestamp,
                if repeat {
                    KeyChange::Repeat
                } else {
                    KeyChange::Down
                },
            ),
            Event::KeyUp {
                keycode,
                scancode,
                keymod,
                timestamp,
                ..
            } => (keycode, scancode, keymod, timestamp, KeyChange::Up),
            _ => return None,
        };
        Some(Self {
            keycode,
            scancode,
            num_lock: keymod.contains(Mod::NUMMOD),
            time: Duration::from_nanos(timestamp),
            change,
        })
    }

    fn key(&self) -> Option<Key> {
        if let Some(button) = self
            .scancode
            .and_then(|scancode| button(scancode, self.num_lock))
        {
            return Some(Key::Button(button));
        }
        let keycode = self.keycode?;
        if let Some(index) = ITEM_KEYS.iter().position(|&key| key == keycode) {
            return Some(Key::DropItem(index));
        }
        Some(match keycode {
            Keycode::W => Key::NextWeapon,
            Keycode::G => Key::TestItems,
            Keycode::I => Key::Inventory,
            Keycode::Plus | Keycode::Equals | Keycode::KpPlus => Key::Faster,
            Keycode::Minus | Keycode::KpMinus => Key::Slower,
            Keycode::N => Key::NextZone,
            Keycode::P => Key::PreviousZone,
            Keycode::H => Key::StartupImage,
            _ => {
                let name = keycode.name();
                let mut letters = name.chars();
                let (Some(letter), None) = (letters.next(), letters.next()) else {
                    return None;
                };
                Key::FlipToggle(Toggle::of_key(letter)?)
            }
        })
    }
}

/// A mouse message of the game, with the cursor in the pixels of the picture and the
/// time on the SDL clock.
fn mouse_event(event: &Event, canvas: &WindowCanvas) -> Option<(MouseAction, i32, i32, Duration)> {
    let (action, x, y, timestamp) = match event.get_converted_coords(canvas)? {
        Event::MouseMotion {
            x, y, timestamp, ..
        } => (MouseAction::Move, x, y, timestamp),
        Event::MouseButtonDown {
            mouse_btn: MouseButton::Left,
            x,
            y,
            timestamp,
            ..
        } => (MouseAction::LeftDown, x, y, timestamp),
        Event::MouseButtonUp {
            mouse_btn: MouseButton::Left,
            x,
            y,
            timestamp,
            ..
        } => (MouseAction::LeftUp, x, y, timestamp),
        Event::MouseButtonDown {
            mouse_btn: MouseButton::Right,
            x,
            y,
            timestamp,
            ..
        } => (MouseAction::RightDown, x, y, timestamp),
        _ => return None,
    };
    Some((action, pixel(x), pixel(y), Duration::from_nanos(timestamp)))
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

/// The keys of the game buttons, with the number pad when Num Lock is off.
fn button_keys(num_lock: bool) -> impl Iterator<Item = (Scancode, Buttons)> {
    let num_pad = if num_lock { &[][..] } else { &NUM_PAD_KEYS[..] };
    BUTTON_KEYS.iter().chain(num_pad).copied()
}

fn button(scancode: Scancode, num_lock: bool) -> Option<Buttons> {
    button_keys(num_lock)
        .find(|(key, _)| *key == scancode)
        .map(|(_, button)| button)
}

fn held_buttons(keyboard: &KeyboardState, num_lock: bool) -> Buttons {
    button_keys(num_lock)
        .filter(|(scancode, _)| keyboard.is_scancode_pressed(*scancode))
        .fold(Buttons::NONE, |buttons, (_, button)| buttons.with(button))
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
