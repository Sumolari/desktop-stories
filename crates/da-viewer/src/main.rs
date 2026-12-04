use std::error::Error;
use std::fs;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use da_engine::Buttons;
use da_formats::GameData;
use da_formats::image::IndexedImage;
use da_frontend::{KEY_HELP, Key, KeyChange, Play};
use sdl3::event::Event;
use sdl3::keyboard::{KeyboardState, Keycode, Scancode};
use sdl3::pixels::{Color, PixelFormat};
use sdl3::render::{ScaleMode, Texture, TextureCreator, WindowCanvas};
use sdl3::sys::render::SDL_LOGICAL_PRESENTATION_LETTERBOX;
use sdl3::video::WindowContext;

const USAGE: &str = "usage: da-viewer <daw-file> <exe-file> [zone-number]

Without a zone number the window shows the start-up image first, and the arrows start
zone 0. Texts of the game and results of the keys show in the terminal.
Keys of the viewer: Escape = quit, F = show the frames presented in the last second (one
for each screen refresh).
Keys of the game: ";

/// The game picture is 18 × 18 tiles of 32 pixels.
const WINDOW_SIZE: u32 = 18 * 32;
/// The shortest time of one frame. With vsync, presenting a frame waits for the screen
/// refresh, so frames are longer; without vsync, this limit keeps the loop from using a
/// whole processor core.
const MIN_FRAME_TIME: Duration = Duration::from_millis(2);
/// The game buttons use the place of the key on the keyboard (scancode), as the original
/// game; the other keys use the character on the key (keycode), so that `+` works on
/// every keyboard layout.
const BUTTON_KEYS: [(Scancode, Buttons); 10] = [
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
        _ => return Err(format!("{USAGE}{KEY_HELP}.").into()),
    };
    let read = |path: &str| fs::read(path).map_err(|error| format!("{path}: {error}"));
    let game = GameData::from_bytes(&read(daw)?, &read(exe)?)?;
    let mut play = Play::new(game, first_zone.unwrap_or(0));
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
    let mut frame_rate = FrameRate::new(Instant::now());
    loop {
        for event in events.poll_iter() {
            if let Event::Quit { .. } = event {
                return Ok(());
            }
            let Some(key_event) = KeyEvent::of(&event) else {
                continue;
            };
            match (key_event.change, key_event.keycode) {
                (KeyChange::Down, Some(Keycode::Escape)) => return Ok(()),
                (KeyChange::Down, Some(Keycode::F)) => {
                    println!("frames in the last second: {}", frame_rate.last);
                }
                _ => {
                    if let Some(key) = key_event.key() {
                        play.key(key, key_event.change, key_event.time);
                    }
                }
            }
        }

        let now = Instant::now();
        frame_rate.count(now);
        // The same clock as the event times (SDL_GetTicksNS), in milliseconds.
        let redraw = play.advance_to(Duration::from_millis(sdl3::timer::ticks()));
        // In case a key event was lost, for example when the window lost the focus.
        play.set_held(held_buttons(&events.keyboard_state()));
        for line in play.take_log() {
            println!("{line}");
        }
        if redraw || texture.is_none() {
            canvas
                .window_mut()
                .set_title(&format!("da-viewer - {}", play.status()))?;
            let image = play.picture()?;
            texture = Some(upload(&mut canvas, &texture_creator, &image, play.game())?);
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
    time: Duration,
    change: KeyChange,
}

impl KeyEvent {
    fn of(event: &Event) -> Option<Self> {
        let (keycode, scancode, timestamp, change) = match *event {
            Event::KeyDown {
                keycode,
                scancode,
                timestamp,
                repeat,
                ..
            } => (
                keycode,
                scancode,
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
                timestamp,
                ..
            } => (keycode, scancode, timestamp, KeyChange::Up),
            _ => return None,
        };
        Some(Self {
            keycode,
            scancode,
            time: Duration::from_nanos(timestamp),
            change,
        })
    }

    fn key(&self) -> Option<Key> {
        if let Some(button) = self.scancode.and_then(button) {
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
            Keycode::PageDown => Key::NextZone,
            Keycode::PageUp => Key::PreviousZone,
            Keycode::Home => Key::StartupImage,
            _ => return None,
        })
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

/// Shows `texture` on a black window.
fn present(canvas: &mut WindowCanvas, texture: &Texture) -> Result<()> {
    canvas.set_draw_color(Color::RGB(0, 0, 0));
    canvas.clear();
    canvas.copy(texture, None, None)?;
    canvas.present();
    Ok(())
}

fn button(scancode: Scancode) -> Option<Buttons> {
    BUTTON_KEYS
        .iter()
        .find(|(key, _)| *key == scancode)
        .map(|(_, button)| *button)
}

fn held_buttons(keyboard: &KeyboardState) -> Buttons {
    BUTTON_KEYS
        .into_iter()
        .filter(|(scancode, _)| keyboard.is_scancode_pressed(*scancode))
        .fold(Buttons::NONE, |buttons, (_, button)| buttons.with(button))
}

/// Puts `image` into a new texture and sets the logical size of the window for it.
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
