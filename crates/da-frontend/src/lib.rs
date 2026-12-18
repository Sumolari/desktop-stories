//! What the front ends share. A front end changes the raw events of its devices into the
//! `da-input` types (keys, gamepad controls, pointer events) and gives them to [`Play`]
//! with their times; it shows the picture, the status line, the log lines and the help
//! of [`input`]. The meaning of each control is only in the bindings of [`input`].

mod audio;
mod autoplay;
pub mod frame_stats;
mod help;
mod hud;
pub mod input;
mod journal;
mod lock_thoughts;
mod motion;
mod ring;
mod selection;
mod speakers;
pub mod toggles;
mod ui_bindings;
mod walk_frames;
mod walk_to;
mod world_map;

use std::time::Duration;

use da_engine::world_file;
use da_engine::{
    Buttons, CRand, Command, DEFAULT_DIFFICULTY, DEFAULT_TICK_LENGTH, Event, GameEnd, GameState,
    Heading, MAX_TICK_LENGTH, MIN_PROFILE_TICK_LENGTH, MIN_TICK_LENGTH, Message, MouseAction,
    MouseEvent, Outcome, Point, Random, Scene, generator, map_view,
};
use da_formats::character::{CharacterKind, ITEM_FRAME};
use da_formats::profile::Profile;
use da_formats::save_extension::{self, ChunkId, Extension, ExtensionError};
use da_formats::tile::TILE_SIZE;
use da_formats::{GameData, ne};
use da_input::{
    Bindings, Change, Control, ControlEvent, DPadDiagonals, Device, KeyCode, Mixer, PointerAction,
    PointerEvent, Transition,
};
use da_render::{BubbleButton, MissingTile, TextView};
use da_session::Session;

pub use crate::audio::{AUDIO_RATE, DRIVER_FILES, MAX_VOLUME, Synthesizer, Volume};
pub use crate::autoplay::{Autoplay, AutoplayStats, BENCHMARK_SEEDS};
pub use crate::frame_stats::{FrameRates, FrameStats};
pub use crate::help::HELP_FILE;
use crate::help::{HelpKey, HelpView};
pub use crate::hud::{CarriedItem, Hud, TextBubble};
pub use crate::input::{Action, MENU_KEYS, default_bindings, gamepad_help, help_lines, key_help};
pub use crate::journal::{JournalEntry, JournalRequest, Speaker};
use crate::motion::{Cells, Motion, slide_back};
pub use crate::ring::{PlayAreaRing, PlayAreaTiles};
pub use crate::selection::{ItemKind, SelectedItem, UiMode};
pub use crate::speakers::speaker_name;
pub use crate::toggles::{TOGGLES, Toggle, ToggleInfo, Toggles};
pub use crate::ui_bindings::{
    BindingTable, Chord, Conflict, DEBUG_KEY_MODIFIERS, DebugTool, KeyModifiers, KeyStyle,
    UiAction, UiContext,
};
pub use crate::world_map::Terrain;
pub use da_audio::soundfont::FLUID_FILE_NAME as SOUND_FONT_FILE;
pub use da_engine::map_overview::{CellMark, MapCell, MapOverview};
pub use da_enhancements::ITEM_PLACEHOLDER;
use da_formats::help::Help as HelpFile;
pub use da_i18n::{Language, LanguageChoice};
pub use da_render::{
    BlockedTiles, Edge, OldZone, RING_SIZE, RingEdges, RingFrame, RingPicture, RingRect, RingStep,
    RingStyle, RingTiles, RingZone, TRANSPARENT_INDEX,
};

/// The timer of the text dialog (`SetTimer`, `seg4:0xC5DC`). At each tick it scrolls the
/// text by one line while a scroll button of the bubble shows as pushed (`seg4:0xD380`).
const TEXT_TIMER: Duration = Duration::from_millis(100);

/// A button of the bubble that the left mouse button holds, and the next tick of
/// [`TEXT_TIMER`].
#[derive(Debug, Clone, Copy)]
struct BubblePress {
    button: BubbleButton,
    next_tick: Duration,
}

/// The scroll bar of the inventory is a Windows scroll bar control. While the left button
/// holds an arrow or a page part, Windows sends the scroll message again: after a first
/// timer of 200 ms, then at each timer of 50 ms, while the pointer is still on the same
/// part. The timers come at the 55 ms ticks of the clock, so in QEMU (Windows for
/// Workgroups 3.11) the second line came about 220 ms after the press and then one line
/// each 55 ms.
const SCROLL_FIRST_REPEAT_BIOS_TICKS: u64 = 4;

/// A part of the scroll bar that the left mouse button holds, and the time of the next
/// repeat.
#[derive(Debug, Clone, Copy)]
struct ScrollPress {
    part: da_engine::inventory::ScrollPart,
    next_repeat: Duration,
}

/// The zone, the hero cell and the tick of a running game ([`Play::game_place`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GamePlace {
    pub zone: u16,
    pub hero_x: usize,
    pub hero_y: usize,
    /// The ticks since the start of the game.
    pub tick: u64,
}

/// A picture with 4 bytes (red, green, blue, alpha) for each pixel, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Seed of the random parts of the game. Fixed, so that two sessions with the same keys
/// play the same.
const SEED: u64 = 0;
/// How much one press of + or - changes the tick length.
const SPEED_STEP: Duration = Duration::from_millis(10);
/// The items of [`Action::TestItems`]: three healing items and one harmful item.
const TEST_ITEMS: [u16; 4] = [696, 1085, 1133, 1038];
/// The seed of the first new world of [`Play::new`]. The original takes the seeds from the
/// clock; a fixed seed makes two sessions with the same keys play the same, as [`SEED`]
/// does, for the tests. The hosts start from a random seed ([`random_world_seed`]).
const FIRST_WORLD_SEED: i32 = 1;

/// The largest seed of [`random_world_seed`]: half of the seeds, so that the generator can
/// try the seeds after it.
const MAX_RANDOM_WORLD_SEED: u64 = (i32::MAX / 2) as u64;

/// A seed for the first new world (see [`Play::set_world_seed`]), from 1 to
/// [`MAX_RANDOM_WORLD_SEED`], from `entropy`, a random number of the host.
#[must_use]
pub fn random_world_seed(entropy: u64) -> i32 {
    i32::try_from(entropy % MAX_RANDOM_WORLD_SEED + 1).unwrap_or(FIRST_WORLD_SEED)
}

/// The generator inputs of a world from a chosen seed: only the world size, no history, no
/// count of won games, so that the seed and the size alone decide the world.
fn seeded_world_options(world_size: u16) -> generator::Options {
    generator::Options {
        world_size,
        ..generator::Options::default()
    }
}
/// The strings of the program for the questions of the menu commands.
const NEW_WORLD_QUESTION: u16 = 0xE001;
const REPLAY_QUESTION: u16 = 0xE009;
const NO_STORY: u16 = 0xE01C;
const QUIT_QUESTION: u16 = 0xE01B;
const OPEN_WORLD_QUESTION: u16 = 3;
const MUSIC_OFF_MESSAGE: u16 = 4;

/// The fonts of the new UI, each with its license file (SIL Open Font License 1.1).
const FONTS: [(&str, &str); 4] = [
    (
        "Josefin Sans",
        include_str!("../../da-ui-rendering/fonts/josefin-sans/OFL.txt"),
    ),
    (
        "Spectral",
        include_str!("../../da-ui-rendering/fonts/spectral/OFL.txt"),
    ),
    (
        "Alegreya",
        include_str!("../../da-ui-rendering/fonts/alegreya/OFL.txt"),
    ),
    (
        "JetBrains Mono",
        include_str!("../../da-ui-rendering/fonts/jetbrains-mono/OFL.txt"),
    ),
];

/// The bitmap font of `da-render` (`fonts/helvB12.bdf`): the copyright and permission
/// notice of its license, and the trademark notice of the font file.
const BITMAP_FONT_LICENSE: &str = include_str!("../../da-render/fonts/COPYING.adobe-75dpi");
const BITMAP_FONT_TRADEMARK: &str =
    "Helvetica is a trademark of Linotype-Hell AG and/or its subsidiaries.";

/// The license notices of the Rust crates in the programs, from
/// `tools/notices/rust-crates.sh`.
const RUST_CRATES: &str = include_str!("../notices/rust-crates.txt");

/// A font license file of [`FONTS`] in two parts: the copyright line of the font, and the
/// text of the license (from the line of dashes over its title).
fn font_license_parts(file: &str) -> (&str, &str) {
    let copyright = file
        .split_once("\n\nThis Font Software is licensed")
        .map_or(file, |(copyright, _)| copyright);
    let text = file.find("\n---").map_or(file, |at| &file[at + 1..]);
    (copyright.trim(), text.trim())
}

/// The notices of the data, fonts and code of other projects in the program, each license
/// text one time: the SoundFont of the modern synthesizer (FluidR3Mono GM), the fonts of
/// the new UI ([`FONTS`], which have the same license), the bitmap font of `da-render`
/// and the Rust crates.
#[must_use]
pub fn notices() -> String {
    let (names, last) = FONTS.split_at(FONTS.len() - 1);
    let names: Vec<&str> = names.iter().map(|(name, _)| *name).collect();
    let copyrights: Vec<&str> = FONTS
        .iter()
        .map(|(_, file)| font_license_parts(file).0)
        .collect();
    format!(
        "The modern music synthesizer uses the SoundFont FluidR3Mono GM, version 2.315, \
         resampled to 22050 Hz, with only the instruments of the music of the game.\n\n\
         {fluid}\n\n\
         The interface uses the fonts {names} and {last}, under the SIL Open Font License, \
         Version 1.1.\n\n{copyrights}\n\n{ofl}\n\n\
         The program has the bitmap font helvB12 of the X.Org fonts (Adobe Helvetica Bold, \
         12 pixels). {BITMAP_FONT_TRADEMARK}\n\n{bitmap}\n\n{rust}",
        fluid = da_audio::soundfont::fluid_license().trim(),
        names = names.join(", "),
        last = last[0].0,
        copyrights = copyrights.join("\n\n"),
        ofl = font_license_parts(FONTS[0].1).1,
        bitmap = BITMAP_FONT_LICENSE.trim(),
        rust = RUST_CRATES.trim(),
    )
}

/// The dialog of "Acerca de".
const ABOUT_DIALOG: u16 = 100;
/// The longest line of a dialog, in characters of the debug font.
const DIALOG_LINE_LENGTH: usize = 44;
/// The world sizes of the original: "Más pequeño" (1) to "Más grande" (3). The middle size
/// is the first.
pub const WORLD_SIZES: std::ops::RangeInclusive<u16> = 1..=3;
const WORLD_SIZE: u16 = 2;

/// Section `OPTIONS` of `DESKADV.INI`. The original reads its keys at its start
/// (`seg3:0x481D`, with these defaults) and writes them at its end (`seg3:0x4B36`, in this
/// order). `PlaySound` and `PlayMusic` start at 1 (`seg3:0x47D2`).
const OPTIONS: &str = "OPTIONS";
const PLAY_SOUND: &str = "PlaySound";
const PLAY_MUSIC: &str = "PlayMusic";
const DIFFICULTY: &str = "Difficulty";
const GAME_SPEED: &str = "GameSpeed";
const WORLD_SIZE_KEY: &str = "WorldSize";
const COUNT: &str = "Count";
/// The guard of the original against a MIDI driver that stops the program: the start
/// writes -1 (`seg3:0xDA40`), the first edge slide of the run (`seg4:0x47E3`) and the end
/// with the music on (`seg4:0x9215`) write 1. When the start reads `PlayMusic=1` and
/// `MIDILoad=-1`, the last run stopped before both: it shows string 4 and turns the
/// music off. The start does this only on Windows 3.x (`seg3:0xDA3C`), so not with
/// [`Toggle::Windows95Music`]; the two writes of 1 have no version test.
const MIDI_LOAD: &str = "MIDILoad";
/// A section of `DESKADV.INI` that the original does not have: the value of each toggle
/// (key: its name, value: 1 or 0), written when it changes.
const TOGGLES_SECTION: &str = "Toggles";
/// A section of `DESKADV.INI` that the original does not have: the percent of each
/// [`Volume`] (key: its name), the [`Synthesizer`] and the mute, written when they change.
const VOLUME_SECTION: &str = "Volume";
/// The key of the [`Synthesizer`] (its name) in [`VOLUME_SECTION`].
const SYNTHESIZER_KEY: &str = "Synthesizer";
/// The key of the mute (1 or 0) in [`VOLUME_SECTION`].
const MUTED_KEY: &str = "Muted";
/// A section of `DESKADV.INI` that the original does not have: the settings of the
/// interface, written when they change.
const INTERFACE_SECTION: &str = "Interface";
/// The key of the [`LanguageChoice`] (`system`, `en` or `es`) in [`INTERFACE_SECTION`].
const LANGUAGE_KEY: &str = "Language";

#[derive(Debug)]
pub struct Play {
    game: GameData,
    /// No session shows the start-up image.
    session: Option<Session>,
    /// The zone of the last game, also when the start-up image shows.
    zone: u16,
    /// The tick length of the last game, for the next game.
    tick_length: Duration,
    /// The direction of the hero in the last game, also when the start-up image shows.
    /// A new game of the original keeps it (game `+0x9A`, `+0x9C`) when the pointer is
    /// not over the window.
    heading: Heading,
    /// The pointer, in the play area, while it is over the picture (the client area of
    /// the original window).
    pointer: Option<Point>,
    /// Lines for the player: texts of the game and results of the keys.
    log: Vec<String>,
    bubble_press: Option<BubblePress>,
    scroll_press: Option<ScrollPress>,
    /// The open text when it last scrolled, and the first line that its bubble shows. The text dialog of the original scrolls by itself: the game does not know it.
    text_scroll: Option<(Message, usize)>,
    redraw: bool,
    toggles: Toggles,
    /// The cells of the hero and the characters before and after the last tick.
    cells_before: Option<Cells>,
    cells_now: Option<Cells>,
    /// The ticks in a row in which the hero moved one cell, for
    /// [`Toggle::CompleteAnimations`].
    walk_ticks: u32,
    /// The smooth movement at the last [`Play::advance_to`].
    motion: Motion,
    frame_stats: FrameStats,
    /// The held controls of all devices.
    mixer: Mixer<Action>,
    /// Two neighbor D-pad arrows walk diagonally (the user, 2026-12-13).
    d_pad: DPadDiagonals,
    /// The zone changes of the generator in the current world.
    world_options: generator::Options,
    zone_memory: generator::ZoneMemory,
    /// `DESKADV.INI`: the options and the history of the generator.
    profile: Profile,
    /// The count of changes of [`Play::profile_text`].
    profile_changes: u64,
    /// An edge slide happened in this run (view `+0x34`).
    edge_slid: bool,
    /// The difficulty of each new game (`OPTIONS`, `Difficulty`).
    difficulty: u16,
    /// The first seed to try for the next world.
    next_world_seed: i32,
    /// The seed that the player chose for the next new world (the New game dialog): that
    /// world comes from this seed alone (see [`Play::new_world_from_seed_command`]).
    chosen_seed: Option<i32>,
    /// What the [`MIDI_LOAD`] guard did at the last profile load.
    music_guard: MusicGuard,
    /// The Ctrl and Shift keys that are down.
    modifiers: Modifiers,
    /// The window of the front end has the focus (the main window of the original is
    /// active).
    window_active: bool,
    /// The open modal dialog: the game pauses.
    dialog: Option<Dialog>,
    /// The help file of "Cómo Jugar", from [`Play::add_help_file`].
    help: Option<HelpFile>,
    /// The help viewer while it shows.
    help_view: Option<HelpView>,
    /// A new world that waits for the end of the world start effect.
    world_start: Option<WorldStart>,
    /// The pass of the world start effect that the picture shows.
    shown_world_start_pass: Option<u32>,
    requests: Vec<Request>,
    audio: audio::Audio,
    selection: selection::ItemSelection,
    journal: journal::Journal,
    lock_thoughts: lock_thoughts::LockThoughts,
    /// The tiles of the mentions by their names in capitals, for [`Play::mention_named`].
    mentions_by_name: std::collections::HashMap<String, u16>,
    ui_input: ui_bindings::UiInput,
}

/// Something that only the front end can do, for a command of the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// "Escóndeme" (Ctrl+E, command 0x8001, `seg4:0xADCC`): the original posts
    /// `WM_SYSCOMMAND` `SC_MINIMIZE` to its main window. The window is then not active,
    /// so the game pauses.
    Minimize,
    /// "Salir" (Ctrl+L, `seg4:0x918E`) after its question `0xE01B`: the original puts
    /// back a carried item first (the dialog does the same here: the window is not
    /// active), and on "Sí" it ends.
    Quit,
    /// "Guardar Mundo" (Ctrl+G, `seg3:0xC458`): the original shows a save box with the
    /// name `name` and the filter `*.wld`, and writes `bytes` to the file chosen. The game
    /// pauses while the box is open, because its window is not active.
    SaveWorld { name: &'static str, bytes: Vec<u8> },
    /// "Abrir Mundo" (Ctrl+A, `seg3:0xCC20`) after its question: the original shows an open
    /// box with the filter `*.wld`. Give the bytes of the file chosen to
    /// [`Play::open_world`].
    OpenWorld,
}

#[derive(Debug, Clone, Copy, Default)]
struct Modifiers {
    ctrl: bool,
    shift: bool,
}

/// The world start of the original (`seg5:0x0ED0`), before it sets up the new world: 5
/// passes of the zone change frames 0 to 4 over the old view (`seg4:0x0000`), each one
/// followed by a wait of 100 ms on the clock (`seg2:0x5D86`). The game does not run in
/// that time. Then the music stops (`seg4:0x6E34`) and sound 14 plays.
#[derive(Debug, Clone)]
struct WorldStart {
    state: GameState,
    /// The old view that the rings cover.
    scene: Scene,
    since: Option<Duration>,
}

const WORLD_START_PASSES: u32 = 5;
const WORLD_START_PASS: Duration = Duration::from_millis(100);

/// A modal dialog of the original.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Dialog {
    lines: Vec<String>,
    kind: DialogKind,
}

/// What the [`MIDI_LOAD`] guard did at the last profile load.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum MusicGuard {
    #[default]
    Quiet,
    /// It turned the music off and showed string 4.
    TurnedMusicOff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DialogKind {
    /// "Aceptar" only: Enter, Space, Escape or a click closes it.
    Information,
    /// A Yes/No box: the command runs on "Sí".
    Question(Question),
    /// A dialog with a scroll bar, "Aceptar" and "Cancelar".
    Slider(Slider),
    /// The help viewer of "Cómo Jugar" ([`HelpView`]).
    Help,
}

/// The scroll bar dialogs of the menu "Opciones". Each one keeps the value on "Aceptar"
/// only. The dialog field starts with the option value, not limited to the range, and each
/// scroll action puts the thumb position in it (`seg4:0xDB4F`). So "Aceptar" without a
/// move keeps a difficulty or a world size of the profile that is outside the range. The
/// speed dialog limits the value before it opens (`seg4:0x93A0`). The keys of the scroll bar: Left and Up one less, Right and Down one more, Page
/// Up and Page Down a tenth of the range (`(max - min + 1) / 10`, so 0 for the world
/// size), Home the least, End the most (`seg4:0xD73E`, `seg4:0xD948`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    /// "Dificultad de los Combates" (Ctrl+D, `seg4:0x924E`, dialog 111): `+0x109A`,
    /// 1 to 100.
    Difficulty,
    /// "Velocidad del Juego" (Ctrl+V, `seg4:0x937C`, dialog 215): 1 to 90 for a timer
    /// interval of 186 - value milliseconds, kept in 96 to 185.
    Speed,
    /// "Control del Mundo" (Ctrl+O, `seg4:0x949A`, dialog 218): the size of the next
    /// world (`+0x109E`), 1 to 3.
    WorldSize,
}

/// The timer interval of the speed dialog is this number less the value.
const SPEED_SCALE: i32 = 186;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Slider {
    setting: Setting,
    value: i32,
    moved: bool,
}

impl Setting {
    fn range(self) -> (i32, i32) {
        match self {
            Self::Difficulty => (1, 100),
            Self::Speed => (1, 90),
            Self::WorldSize => (1, 3),
        }
    }

    /// The title, the text above the scroll bar, and the labels at its two ends.
    fn texts(self) -> [&'static str; 4] {
        match self {
            Self::Difficulty => ["Dificultad de los Combates", "", "Fáciles", "Difíciles"],
            Self::Speed => ["Velocidad del Juego", "", "Lento", "Rápido"],
            Self::WorldSize => [
                "Control del Mundo",
                "Crear el SIGUIENTE Mundo...",
                "Más pequeño",
                "Más grande",
            ],
        }
    }
}

impl Slider {
    /// The new value for a key of the scroll bar, or `None` for another key.
    fn moved(self, code: KeyCode) -> Option<i32> {
        let (min, max) = self.setting.range();
        let page = (max - min + 1) / 10;
        let value = match code {
            KeyCode::ArrowLeft | KeyCode::ArrowUp => self.value - 1,
            KeyCode::ArrowRight | KeyCode::ArrowDown => self.value + 1,
            KeyCode::PageUp => self.value - page,
            KeyCode::PageDown => self.value + page,
            KeyCode::Home => min,
            KeyCode::End => max,
            _ => return None,
        };
        Some(value.clamp(min, max))
    }

    fn lines(self) -> Vec<String> {
        const BAR: i32 = 20;
        let [title, text, low, high] = self.setting.texts();
        let (min, max) = self.setting.range();
        let filled = (self.value - min) * BAR / (max - min).max(1);
        let bar: String = (0..=BAR)
            .map(|place| if place == filled { '#' } else { '-' })
            .collect();
        let mut lines = vec![title.to_owned()];
        if !text.is_empty() {
            lines.push(text.to_owned());
        }
        lines.push(format!("{low} {bar} {high}"));
        lines.push("Flechas: mover   Aceptar: Enter   Cancelar: Esc".to_owned());
        lines
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Question {
    NewWorld,
    ReplayStory,
    OpenWorld,
    Quit,
}

/// `text` in lines of at most `length` characters, broken between words.
fn wrap(text: &str, length: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= length => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

impl Play {
    /// Shows the start-up image. A front end then starts the first game with
    /// [`Play::start_world`]; without a game, a walk starts one in `first_zone`.
    #[must_use]
    pub fn new(game: GameData, first_zone: u16) -> Self {
        let zone_memory = generator::ZoneMemory::new(&game);
        let audio = audio::Audio::new(&game);
        let mentions_by_name = mentions_by_name(&game);
        Self {
            game,
            session: None,
            zone: first_zone,
            tick_length: DEFAULT_TICK_LENGTH,
            heading: Heading::NONE,
            pointer: None,
            log: Vec::new(),
            text_scroll: None,
            bubble_press: None,
            scroll_press: None,
            redraw: true,
            toggles: Toggles::default(),
            cells_before: None,
            cells_now: None,
            walk_ticks: 0,
            motion: Motion::default(),
            frame_stats: FrameStats::default(),
            mixer: Mixer::new(default_bindings()),
            d_pad: DPadDiagonals::default(),
            world_options: generator::Options {
                world_size: WORLD_SIZE,
                ..generator::Options::default()
            },
            zone_memory,
            profile: Profile::default(),
            profile_changes: 0,
            edge_slid: false,
            difficulty: DEFAULT_DIFFICULTY,
            next_world_seed: FIRST_WORLD_SEED,
            chosen_seed: None,
            music_guard: MusicGuard::Quiet,
            modifiers: Modifiers::default(),
            window_active: true,
            dialog: None,
            help: None,
            help_view: None,
            world_start: None,
            shown_world_start_pass: None,
            requests: Vec::new(),
            audio,
            selection: selection::ItemSelection::default(),
            journal: journal::Journal::default(),
            lock_thoughts: lock_thoughts::LockThoughts::default(),
            mentions_by_name,
            ui_input: ui_bindings::UiInput::default(),
        }
    }

    /// Records that the front end presents a frame at `now`, of any clock that has a
    /// precision of a millisecond or better. Call it once for each frame, before
    /// [`Play::advance_to`].
    pub fn count_frame(&mut self, now: Duration) {
        self.frame_stats.record(now);
    }

    #[must_use]
    pub fn frame_rates(&self) -> Option<FrameRates> {
        self.frame_stats.rates()
    }

    /// The times between the last `count` frames of [`Play::count_frame`], oldest first.
    pub fn recent_frame_times(&self, count: usize) -> impl Iterator<Item = Duration> + '_ {
        self.frame_stats.recent(count)
    }

    /// The place of the running game, for the debug views; `None` without a game.
    #[must_use]
    pub fn game_place(&self) -> Option<GamePlace> {
        let state = self.session.as_ref()?.state();
        Some(GamePlace {
            zone: state.world.zone,
            hero_x: state.world.hero.position.x,
            hero_y: state.world.hero.position.y,
            tick: state.tick,
        })
    }

    #[must_use]
    pub fn toggles(&self) -> Toggles {
        self.toggles
    }

    /// Changes a toggle, and writes it in the profile (section `Toggles`).
    pub fn set_toggle(&mut self, toggle: Toggle, on: bool) {
        self.apply_toggle(toggle, on);
        self.profile
            .set_int(TOGGLES_SECTION, toggle.info().name, i32::from(on));
        self.profile_changes += 1;
    }

    fn apply_toggle(&mut self, toggle: Toggle, on: bool) {
        self.toggles.set(toggle, on);
        if toggle == Toggle::Windows95Music {
            self.audio.windows_95 = on;
        }
        self.redraw = true;
    }

    /// The percent of a volume control (see [`Volume`]).
    #[must_use]
    pub fn volume(&self, control: Volume) -> u8 {
        self.audio.volume(control)
    }

    /// Sets a volume control, up to [`MAX_VOLUME`]; the profile keeps it.
    pub fn set_volume(&mut self, control: Volume, percent: u8) {
        self.audio.set_volume(control, percent);
        self.profile.set_int(
            VOLUME_SECTION,
            control.name(),
            i32::from(self.audio.volume(control)),
        );
        self.profile_changes += 1;
    }

    /// Whether the sound button of the new UI silences all output.
    #[must_use]
    pub const fn muted(&self) -> bool {
        self.audio.muted()
    }

    /// Silences all output (`true`) or gives it back, and keeps the volumes; the profile
    /// keeps it.
    pub fn set_muted(&mut self, muted: bool) {
        self.audio.set_muted(muted);
        self.profile
            .set_int(VOLUME_SECTION, MUTED_KEY, i32::from(muted));
        self.profile_changes += 1;
    }

    #[must_use]
    pub fn synthesizer(&self) -> Synthesizer {
        self.audio.synthesizer()
    }

    /// The synthesizers that can play now (see [`Synthesizer`]): the FM synthesizers need
    /// their driver files.
    #[must_use]
    pub fn synthesizers(&self) -> Vec<Synthesizer> {
        Synthesizer::ALL
            .into_iter()
            .filter(|&synthesizer| self.audio.available(synthesizer))
            .collect()
    }

    /// The language of the UI that the player chose. The profile keeps it.
    #[must_use]
    pub fn language_choice(&self) -> LanguageChoice {
        self.profile
            .string(INTERFACE_SECTION, LANGUAGE_KEY)
            .map_or(LanguageChoice::System, LanguageChoice::from_code)
    }

    pub fn set_language_choice(&mut self, choice: LanguageChoice) {
        if choice == self.language_choice() {
            return;
        }
        self.profile
            .set(INTERFACE_SECTION, LANGUAGE_KEY, choice.code());
        self.profile_changes += 1;
    }

    /// Selects the synthesizer of the music, a debug tool: only in debug mode (see
    /// [`Play::debug_mode`]), and only one of [`Play::synthesizers`]. The profile keeps it,
    /// for the next start in debug mode.
    pub fn set_synthesizer(&mut self, synthesizer: Synthesizer) {
        if !self.debug_mode() || !self.audio.available(synthesizer) {
            return;
        }
        self.audio.set_synthesizer(synthesizer);
        self.profile
            .set(VOLUME_SECTION, SYNTHESIZER_KEY, synthesizer.name());
        self.profile_changes += 1;
    }

    /// Selects the synthesizer of the profile in debug mode, when it can play; else, and
    /// out of debug mode, [`Synthesizer::Modern`].
    /// In debug mode, [`Toggle::FrameStats`] is on when the profile has no saved value for
    /// it; out of debug mode, its usual default applies.
    pub(crate) fn apply_debug_toggle_defaults(&mut self) {
        let info = Toggle::FrameStats.info();
        let default = info.default || self.debug_mode();
        let on = self
            .profile
            .int(TOGGLES_SECTION, info.name, i32::from(default))
            != 0;
        self.apply_toggle(Toggle::FrameStats, on);
    }

    pub(crate) fn select_saved_synthesizer(&mut self) {
        let saved = self
            .profile
            .string(VOLUME_SECTION, SYNTHESIZER_KEY)
            .and_then(Synthesizer::named)
            .filter(|&synthesizer| self.debug_mode() && self.audio.available(synthesizer));
        let synthesizer = saved.unwrap_or(Synthesizer::Modern);
        // A selected Modern that waits reads the bundled SoundFont only when music plays.
        if self.audio.synthesizer() != synthesizer {
            self.audio.set_synthesizer(synthesizer);
        }
    }

    /// Whether the modern synthesizer waits for its SoundFont, the file
    /// [`SOUND_FONT_FILE`]: a front end without the feature
    /// `bundled-soundfont` then gives it to [`Play::add_sound_font`].
    #[must_use]
    pub fn sound_font_wanted(&self) -> bool {
        self.audio.sound_font_wanted()
    }

    /// Takes the SoundFont of the modern synthesizer, packed or not.
    ///
    /// # Errors
    /// Returns an error when the data is not a SoundFont 2 file.
    pub fn add_sound_font(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.audio.add_sound_font(bytes)
    }

    /// Takes a driver file of [`DRIVER_FILES`], for the instruments of an FM
    /// [`Synthesizer`]. Without it, that synthesizer is not available.
    ///
    /// # Errors
    /// Returns an error when the file is not that driver.
    pub fn add_driver_file(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.audio.add_driver_file(name, bytes)?;
        self.select_saved_synthesizer();
        Ok(())
    }

    #[must_use]
    pub fn game(&self) -> &GameData {
        &self.game
    }

    #[must_use]
    pub fn last_zone(&self) -> u16 {
        u16::try_from(self.game.zones.len().saturating_sub(1)).unwrap_or(u16::MAX)
    }

    /// The zone of the current game, or of the next game when the start-up image shows.
    #[must_use]
    pub fn zone(&self) -> u16 {
        self.zone
    }

    /// Starts a new game in `zone`, with the tick length of the last game.
    ///
    /// # Errors
    /// Returns an error when the zone does not exist or has no free cell.
    pub fn start(&mut self, zone: u16) -> Result<(), String> {
        let state = GameState::new(&self.game, zone, SEED)
            .ok_or_else(|| format!("zone {zone} does not exist or has no free cell"))?;
        self.begin(state);
        Ok(())
    }

    /// The size of the next new world (see [`WORLD_SIZES`]).
    #[must_use]
    pub fn world_size(&self) -> u16 {
        self.world_options.world_size
    }

    /// Sets the size of the next new world, within [`WORLD_SIZES`].
    pub fn set_world_size(&mut self, size: u16) {
        self.world_options.world_size = size.clamp(*WORLD_SIZES.start(), *WORLD_SIZES.end());
        self.profile_changes += 1;
    }

    /// The combat difficulty ([`Setting::Difficulty`]).
    #[must_use]
    pub fn difficulty(&self) -> u16 {
        self.difficulty
    }

    /// Sets the combat difficulty, within [`da_engine::MIN_DIFFICULTY`] to
    /// [`da_engine::MAX_DIFFICULTY`], for this game and the next ones; the profile keeps it.
    pub fn set_difficulty(&mut self, difficulty: u16) {
        self.difficulty = difficulty.clamp(da_engine::MIN_DIFFICULTY, da_engine::MAX_DIFFICULTY);
        if let Some(session) = &mut self.session {
            session.state_mut().world.set_difficulty(self.difficulty);
        }
        self.profile_changes += 1;
    }

    /// The interval of the game timer ([`Setting::Speed`]).
    #[must_use]
    pub fn tick_length(&self) -> Duration {
        self.tick_length
    }

    /// Sets the interval of the game timer, within [`MIN_TICK_LENGTH`] to
    /// [`MAX_TICK_LENGTH`] as the + and − keys, for this game and the next ones; the
    /// profile keeps it.
    pub fn set_tick_length(&mut self, length: Duration) {
        self.tick_length = length.clamp(MIN_TICK_LENGTH, MAX_TICK_LENGTH);
        if let Some(session) = &mut self.session {
            session.state_mut().set_tick_length(self.tick_length);
        }
        self.profile_changes += 1;
    }

    /// Takes the options and the history of the generator from the text of a
    /// `DESKADV.INI` file, as the original reads them at its start. An empty text gives
    /// the defaults of the original. The world size can be outside [`WORLD_SIZES`], as in the
    /// original: the generator makes a world of size 2 for all sizes but 1 and 3
    /// (`seg3:0x8844`).
    pub fn load_profile(&mut self, text: &str) {
        let profile = Profile::parse(text);
        let default_speed = i32::try_from(DEFAULT_TICK_LENGTH.as_millis()).unwrap_or(0);
        let speed = profile.int(OPTIONS, GAME_SPEED, default_speed);
        let fastest = i32::try_from(MIN_PROFILE_TICK_LENGTH.as_millis()).unwrap_or(0);
        let slowest = i32::try_from(MAX_TICK_LENGTH.as_millis()).unwrap_or(0);
        let speed = u64::try_from(speed.clamp(fastest, slowest)).unwrap_or(0);
        self.tick_length = Duration::from_millis(speed);
        let word = |key, default: u16| {
            let value = profile.int(OPTIONS, key, i32::from(default));
            u16::try_from(value.rem_euclid(0x1_0000)).unwrap_or(0)
        };
        self.difficulty = word(DIFFICULTY, DEFAULT_DIFFICULTY);
        self.world_options.world_size = word(WORLD_SIZE_KEY, WORLD_SIZE);
        self.world_options.games_won = word(COUNT, 0);
        self.audio.play_sound = profile.int(OPTIONS, PLAY_SOUND, 1) != 0;
        self.audio
            .set_play_music(profile.int(OPTIONS, PLAY_MUSIC, 1) != 0);
        self.world_options.history = generator::History::read(&profile);
        for info in &TOGGLES {
            let on = profile.int(TOGGLES_SECTION, info.name, i32::from(info.default)) != 0;
            self.apply_toggle(info.toggle, on);
        }
        for control in Volume::CONTROLS {
            let percent = profile.int(VOLUME_SECTION, control.name(), i32::from(MAX_VOLUME));
            let percent = percent.clamp(0, i32::from(MAX_VOLUME));
            self.audio
                .set_volume(control, u8::try_from(percent).unwrap_or(MAX_VOLUME));
        }
        self.audio
            .set_muted(profile.int(VOLUME_SECTION, MUTED_KEY, 0) != 0);
        self.read_ui_bindings(&profile);
        self.profile = profile;
        self.music_guard = MusicGuard::Quiet;
        self.select_saved_synthesizer();
        self.apply_debug_toggle_defaults();
        if self.toggles.is_on(Toggle::Windows95Music) {
            return;
        }
        let midi_load = self.profile.int(OPTIONS, MIDI_LOAD, -1);
        if self.profile.int(OPTIONS, PLAY_MUSIC, -1) == 1 && midi_load == -1 {
            self.profile.set_int(OPTIONS, PLAY_MUSIC, 0);
            self.audio.set_play_music(false);
            self.profile_changes += 1;
            self.music_guard = MusicGuard::TurnedMusicOff;
            let mut lines = wrap(self.string(MUSIC_OFF_MESSAGE), DIALOG_LINE_LENGTH);
            lines.push("Aceptar: Enter".to_owned());
            self.open_dialog(lines, DialogKind::Information);
        } else if midi_load == 1 {
            self.profile.set_int(OPTIONS, MIDI_LOAD, -1);
            self.profile_changes += 1;
        }
    }

    /// The new UI has no [`MIDI_LOAD`] guard (the user, 2026-12-15): a browser on a phone
    /// often ends a page with no clean exit, so the guard turned the music off at the next
    /// start. The guard runs at the profile load, before the UI sets its mode: this turns
    /// the music on again and closes string 4.
    pub(crate) fn undo_music_guard(&mut self) {
        if std::mem::take(&mut self.music_guard) == MusicGuard::Quiet {
            return;
        }
        self.profile.set_int(OPTIONS, PLAY_MUSIC, 1);
        self.audio.set_play_music(true);
        self.profile_changes += 1;
        if self
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.kind == DialogKind::Information)
        {
            self.dialog = None;
            self.sync_active();
            self.redraw = true;
        }
    }

    /// The end of the program (see [`MIDI_LOAD`]). A front end calls it before it saves
    /// the profile for the last time.
    pub fn exit(&mut self) {
        if self.audio.play_music {
            self.profile.set_int(OPTIONS, MIDI_LOAD, 1);
            self.profile_changes += 1;
        }
    }

    /// The text of `DESKADV.INI` with the options and the history of now, as the original
    /// writes it.
    #[must_use]
    pub fn profile_text(&self) -> String {
        let mut profile = self.profile.clone();
        let speed = i32::try_from(self.tick_length.as_millis()).unwrap_or(0);
        let options = [
            (PLAY_SOUND, i32::from(self.audio.play_sound)),
            (PLAY_MUSIC, i32::from(self.audio.play_music)),
            (DIFFICULTY, i32::from(self.difficulty)),
            (GAME_SPEED, speed),
            (WORLD_SIZE_KEY, i32::from(self.world_options.world_size)),
            (COUNT, i32::from(self.world_options.games_won.cast_signed())),
        ];
        for (key, value) in options {
            profile.set_int(OPTIONS, key, value);
        }
        profile.text()
    }

    /// The requests since the last call, in order.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// The names of the files with the sounds and the music, in lowercase and unpacked.
    /// A front end gives each file that it finds to [`Play::add_sound_file`], also in
    /// its packed form (for example `push.wa_` for `push.wav`).
    #[must_use]
    pub fn sound_files(&self) -> Vec<String> {
        self.audio.files()
    }

    /// Takes the sounds of a file of [`Play::sound_files`].
    ///
    /// # Errors
    /// Returns an error when the file cannot be unpacked or decoded.
    pub fn add_sound_file(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.audio.add_file(name, bytes)
    }

    /// Writes the next samples of the sounds and the music into `out`: mono, from -1 to 1,
    /// at [`AUDIO_RATE`]. A front end asks for them as its audio output needs them.
    pub fn mix_audio(&mut self, out: &mut [f32]) {
        self.audio.mix(out);
    }

    /// A number that changes when [`Play::profile_text`] can change, so that a front end
    /// knows when to save the file.
    #[must_use]
    pub fn profile_changes(&self) -> u64 {
        self.profile_changes
    }

    /// Starts a new game in a debug world (see [`generator::debug_world`]): the goal zone
    /// is right of the start zone, and Marcus gives the item that it needs. The debug
    /// world does not go into the history of the generator.
    ///
    /// # Errors
    /// Returns an error when no seed gives a debug world.
    pub fn start_debug_world(&mut self) -> Result<(), String> {
        let first = self.next_world_seed;
        self.zone_memory.reload(&self.game);
        let world = generator::debug_world(
            &self.game,
            &mut self.zone_memory,
            &self.world_options,
            first,
        )
        .ok_or_else(|| format!("no seed from {first} on gives a debug world"))?;
        let state = GameState::start_world(&self.game, &world, &self.zone_memory)
            .ok_or_else(|| format!("the world of seed {} has no start zone", world.seed))?;
        self.next_world_seed = world.seed.wrapping_add(1);
        self.log.push(format!(
            "debug world: seed {}, goal puzzle {}",
            world.seed, world.goal
        ));
        self.begin(state);
        Ok(())
    }

    /// Starts a new game in a new world of the generator, in its center zone, with the
    /// tick length of the last game. Each world takes the next seed after the last world,
    /// and the generator keeps its history from one world to the next.
    ///
    /// The original builds a world and starts a game in it at its start, without a key
    /// (QEMU, 2026-12-09): a front end calls this after it gave the sound files to
    /// [`Play::add_sound_file`].
    ///
    /// # Errors
    /// Returns an error when no seed gives a world.
    pub fn start_world(&mut self) -> Result<(), String> {
        self.start_generated_world(false)
    }

    /// The next new world tries the seeds from `seed` on: the same seed gives the same
    /// world, for example for a benchmark.
    pub const fn set_world_seed(&mut self, seed: i32) {
        self.next_world_seed = seed;
    }

    /// [`Play::start_world`]; a replay sets the replay flag of the new game.
    fn start_generated_world(&mut self, replay: bool) -> Result<(), String> {
        let chosen = if replay {
            None
        } else {
            self.chosen_seed.take()
        };
        let first = chosen.unwrap_or(self.next_world_seed);
        let world = if chosen.is_some() {
            let options = seeded_world_options(self.world_options.world_size);
            self.zone_memory = generator::ZoneMemory::new(&self.game);
            generator::generate(
                &self.game,
                &mut self.zone_memory,
                &options,
                first..=i32::MAX,
            )
        } else {
            self.zone_memory.reload(&self.game);
            generator::generate(
                &self.game,
                &mut self.zone_memory,
                &self.world_options,
                first..,
            )
        }
        .ok_or_else(|| format!("no seed from {first} on gives a world"))?;
        let mut state = GameState::start_world(&self.game, &world, &self.zone_memory)
            .ok_or_else(|| format!("the world of seed {} has no start zone", world.seed))?;
        state.replay = replay;
        generator::History::write(&mut self.profile, &world);
        self.world_options.history = generator::History::read(&self.profile);
        self.profile_changes += 1;
        self.next_world_seed = world.seed.wrapping_add(1);
        self.log.push(format!("new world: seed {}", world.seed));
        self.begin_world(state);
        Ok(())
    }

    fn last_heading(&self) -> Heading {
        self.session
            .as_ref()
            .map_or(self.heading, |session| session.state().world.hero.heading)
    }

    /// Starts `state` at once: the starts of the front ends that the original does not
    /// have (a zone, a debug world).
    fn begin(&mut self, state: GameState) {
        self.world_start = None;
        self.journal.clear();
        self.install(state);
    }

    /// Starts the world of `state` as the original does (`seg5:0x0ED0`): without a game
    /// at once, else after the world start effect.
    fn begin_world(&mut self, state: GameState) {
        self.world_start = None;
        self.journal.clear();
        let Some(session) = self.session.take() else {
            self.audio.world_starts();
            self.install(state);
            return;
        };
        self.heading = session.state().world.hero.heading;
        self.world_start = Some(WorldStart {
            scene: session.scene(&self.game),
            state,
            since: None,
        });
        self.redraw = true;
    }

    /// The pass of the world start effect at `time`, or the end of the effect.
    fn world_start_pass(&mut self, time: Duration) -> Option<u32> {
        let start = self.world_start.as_mut()?;
        let since = *start.since.get_or_insert(time);
        let pass = time.saturating_sub(since).as_millis() / WORLD_START_PASS.as_millis();
        if pass < u128::from(WORLD_START_PASSES) {
            return u32::try_from(pass).ok();
        }
        let start = self.world_start.take()?;
        self.audio.world_starts();
        self.install(start.state);
        None
    }

    fn install(&mut self, mut state: GameState) {
        state.set_tick_length(self.tick_length);
        state.world.set_difficulty(self.difficulty);
        state.world.hero.heading = self.last_heading();
        if let Some(at) = self.pointer {
            state.new_game_mouse_moves(at);
        }
        self.zone = state.world.zone;
        self.cells_before = None;
        self.cells_now = Some(Cells::of(&state.world));
        self.walk_ticks = 0;
        self.audio.set_paused(state.controls.paused);
        self.session = Some(Session::new(state));
        self.audio.game_starts();
        self.sync_active();
        self.redraw = true;
    }

    /// Tells the game that the window of the front end got (`active`) or lost the focus.
    /// The original pauses while its window is not active (see
    /// [`da_engine::controls::Controls::inactive`]).
    pub fn set_window_active(&mut self, active: bool, time: Duration) {
        self.window_active = active;
        if let Some(session) = &mut self.session {
            let outcomes = session.advance_to(&self.game, time);
            self.report(&outcomes);
        }
        self.sync_active();
    }

    /// The front end minimized or restored the window: the sounds wait while it is
    /// minimized (see `Audio::set_minimized`).
    pub fn set_minimized(&mut self, minimized: bool) {
        self.audio.set_minimized(minimized);
    }

    /// Gives the game a [`Command::Active`] when the window or the Ctrl+F8 dialog changed
    /// whether the main window of the original would be active, or when a screen of the
    /// new UI opened or closed ([`Play::set_overlay_open`]).
    fn sync_active(&mut self) {
        let active = self.window_active && self.dialog.is_none() && !self.ui_overlay_open();
        if let Some(session) = &mut self.session
            && active == session.state().controls.inactive
        {
            session.queue(Command::Active(active));
        }
    }

    #[must_use]
    pub fn bindings(&self) -> &Bindings<Action> {
        self.mixer.bindings()
    }

    /// Uses other bindings from `time` of the front-end clock on.
    pub fn set_bindings(&mut self, bindings: Bindings<Action>, time: Duration) {
        let transitions = self.mixer.set_bindings(bindings, Device::KEYBOARD, time);
        self.run(&transitions);
    }

    /// Gives a keyboard key of `device` at `time` of the front-end clock: `code` is its
    /// place, if the platform knows it, and `character` the character that it types. A
    /// repeat of a held key is a [`Change::Down`] again. Returns whether the key has an
    /// action, so that the front end does not also use it (for example to scroll a page).
    pub fn key(
        &mut self,
        device: Device,
        code: Option<KeyCode>,
        character: Option<char>,
        change: Change,
        time: Duration,
    ) -> bool {
        if matches!(code, Some(KeyCode::ControlLeft | KeyCode::ControlRight)) {
            self.modifiers.ctrl = change == Change::Down;
        }
        if matches!(code, Some(KeyCode::ShiftLeft | KeyCode::ShiftRight)) {
            self.modifiers.shift = change == Change::Down;
        }
        self.chord_key_change(device, code, character, change, time);
        if self.dialog.is_some() {
            self.key_in_dialog(device, code, character, change, time);
            return true;
        }
        self.sync_bindings(time);
        if let Some(used) = self.modern_key(device, code, character, change, time) {
            return used;
        }
        if code == Some(KeyCode::F1) && change == Change::Down && !self.modifiers.ctrl {
            self.open_help(time);
            return true;
        }
        if code == Some(KeyCode::F8)
            && change == Change::Down
            && self.modifiers.ctrl
            && self.ui_mode() == UiMode::Classic
        {
            self.state_information(time);
            return true;
        }
        if change == Change::Down && self.modifiers.ctrl {
            match code {
                Some(KeyCode::KeyS) => {
                    self.audio.play_sound = !self.audio.play_sound;
                    self.option_changed("sound", self.audio.play_sound);
                    return true;
                }
                Some(KeyCode::KeyM) => {
                    self.audio.set_play_music(!self.audio.play_music);
                    self.option_changed("music", self.audio.play_music);
                    return true;
                }
                Some(KeyCode::KeyN) => {
                    self.menu_command(Question::NewWorld, true, time);
                    return true;
                }
                Some(KeyCode::KeyL) => {
                    self.menu_command(Question::Quit, true, time);
                    return true;
                }
                Some(KeyCode::KeyD) => {
                    self.open_slider(Setting::Difficulty, time);
                    return true;
                }
                Some(KeyCode::KeyV) => {
                    self.open_slider(Setting::Speed, time);
                    return true;
                }
                Some(KeyCode::KeyO) => {
                    self.open_slider(Setting::WorldSize, time);
                    return true;
                }
                Some(KeyCode::KeyE) => {
                    self.minimize(time);
                    return true;
                }
                Some(KeyCode::KeyR) => {
                    self.menu_command(Question::ReplayStory, true, time);
                    return true;
                }
                Some(KeyCode::KeyA) => {
                    self.menu_command(Question::OpenWorld, true, time);
                    return true;
                }
                Some(KeyCode::KeyG) => {
                    self.save_world(time);
                    return true;
                }
                Some(KeyCode::KeyC) => {
                    self.about(time);
                    return true;
                }
                Some(KeyCode::KeyU) => {
                    self.catch_up(time);
                    self.log.push("Uso de la Ayuda".to_owned());
                    let lines = help::USING_HELP
                        .iter()
                        .map(|line| (*line).to_owned())
                        .collect();
                    self.open_dialog(lines, DialogKind::Information);
                    return true;
                }
                _ => {}
            }
        }
        let Some(transitions) = self.mixer.key(device, code, character, change, time) else {
            if device == Device::KEYBOARD {
                self.other_key(change, time);
            }
            return false;
        };
        self.run(&transitions);
        true
    }

    /// Ctrl+F8 (`seg4:0x8BDA`): the original shows the modal dialog 191 "Información de
    /// Estado" with the zone number, the hero cell and the goal puzzle of the world
    /// (`+0x10D2`). The game pauses until the dialog closes.
    fn state_information(&mut self, time: Duration) {
        let Some(session) = &mut self.session else {
            return;
        };
        let outcomes = session.advance_to(&self.game, time);
        self.report(&outcomes);
        let Some(session) = &self.session else {
            return;
        };
        let world = &session.state().world;
        let goal = world.map.as_ref().map_or(0, |map| map.goal);
        let lines = vec![
            "Información de Estado".to_owned(),
            format!("La Zona Actual es la: {}", world.zone),
            format!(
                "X: {}  Y: {}  E: {goal}",
                world.hero.position.x, world.hero.position.y
            ),
            "Aceptar: Enter".to_owned(),
        ];
        self.log.push(format!(
            "Información de Estado: La Zona Actual es la: {} · X: {} · Y: {} · E: {goal}",
            world.zone, world.hero.position.x, world.hero.position.y,
        ));
        self.open_dialog(lines, DialogKind::Information);
    }

    /// The help file of "Cómo Jugar" (F1), [`HELP_FILE`] or its packed form.
    ///
    /// # Errors
    /// Returns an error when the file cannot be unpacked or read.
    pub fn add_help_file(&mut self, bytes: &[u8]) -> Result<(), String> {
        let bytes = da_formats::szdd::expand_if_packed(bytes).map_err(|error| error.to_string())?;
        let help = da_formats::help::read(&bytes).map_err(|error| error.to_string())?;
        self.help = Some(help);
        Ok(())
    }

    /// The help file of [`Play::add_help_file`], for a front end that shows the topics
    /// itself.
    #[must_use]
    pub fn help_file(&self) -> Option<&HelpFile> {
        self.help.as_ref()
    }

    /// "Cómo Jugar" (F1): the contents topic of the help file.
    fn open_help(&mut self, time: Duration) {
        self.catch_up(time);
        let Some(help) = &self.help else {
            self.log
                .push(format!("Cómo Jugar: no help file {HELP_FILE}"));
            let lines = vec![
                "Cómo Jugar".to_owned(),
                format!(
                    "No se encuentra el fichero de ayuda {}.",
                    HELP_FILE.to_uppercase()
                ),
                "Aceptar: Enter".to_owned(),
            ];
            self.open_dialog(lines, DialogKind::Information);
            return;
        };
        let view = HelpView::default();
        let lines = view.lines(help);
        self.log.push(format!("Cómo Jugar: {}", help.title));
        self.help_view = Some(view);
        self.open_dialog(lines, DialogKind::Help);
    }

    fn help_key(&mut self, code: KeyCode, time: Duration) {
        let (Some(help), Some(view), Some(dialog)) =
            (&self.help, &mut self.help_view, &mut self.dialog)
        else {
            return;
        };
        let topic = view.topic;
        match view.key(help, code, self.modifiers.shift) {
            HelpKey::Changed => {
                dialog.lines = view.lines(help);
                if view.topic != topic
                    && let Some(shown) = help.topics.get(view.topic)
                {
                    self.log.push(format!("Cómo Jugar: {}", shown.title));
                }
                self.redraw = true;
            }
            HelpKey::Close => {
                self.help_view = None;
                self.close_dialog(time);
            }
            HelpKey::Nothing => {}
        }
    }

    /// "Acerca de" (Ctrl+C): the texts of dialog 100 of the program, without its icon.
    fn about(&mut self, time: Duration) {
        self.catch_up(time);
        let Some(dialog) = self.game.dialogs.get(&ABOUT_DIALOG) else {
            return;
        };
        let mut controls: Vec<_> = dialog
            .controls
            .iter()
            .filter_map(|control| match &control.text {
                ne::Id::Name(text) if !text.is_empty() => Some((control, text.as_str())),
                _ => None,
            })
            .collect();
        controls.sort_by_key(|(control, _)| {
            (control.class == "button", control.rect[1], control.rect[0])
        });
        let mut lines = vec![dialog.caption.clone()];
        for (control, text) in controls {
            if control.class == "button" {
                lines.push(format!("{text}: Enter"));
                continue;
            }
            for line in text.split('\n').map(str::trim_end) {
                if line.chars().count() <= DIALOG_LINE_LENGTH {
                    lines.push(line.to_owned());
                } else {
                    lines.extend(wrap(line, DIALOG_LINE_LENGTH));
                }
            }
        }
        self.log.push(format!("Acerca de: {}", dialog.caption));
        self.open_dialog(lines, DialogKind::Information);
    }

    fn open_dialog(&mut self, lines: Vec<String>, kind: DialogKind) {
        self.dialog = Some(Dialog { lines, kind });
        self.sync_active();
        self.redraw = true;
    }

    /// A key while a dialog is open: the dialog takes it.
    fn key_in_dialog(
        &mut self,
        device: Device,
        code: Option<KeyCode>,
        character: Option<char>,
        change: Change,
        time: Duration,
    ) {
        if change == Change::Down
            && let Some(code) = code
        {
            self.dialog_key(code, time);
        } else if change == Change::Up
            && let Some(transitions) = self.mixer.key(device, code, character, change, time)
        {
            // The key that opened the dialog goes up in the dialog: without this, the
            // mixer keeps it held and its next press does nothing.
            let releases: Vec<_> = transitions
                .into_iter()
                .filter(|transition| matches!(transition.action, Action::Button(_)))
                .collect();
            self.run(&releases);
        }
    }

    /// A key that goes down while a dialog is open.
    fn dialog_key(&mut self, code: KeyCode, time: Duration) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let accept = matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space);
        match dialog.kind {
            DialogKind::Information => {
                if accept || code == KeyCode::Escape {
                    self.close_dialog(time);
                }
            }
            DialogKind::Question(question) => {
                if accept || matches!(code, KeyCode::KeyS | KeyCode::KeyY) {
                    self.close_dialog(time);
                    self.menu_command(question, false, time);
                } else if code == KeyCode::KeyN {
                    self.close_dialog(time);
                }
            }
            DialogKind::Help => self.help_key(code, time),
            DialogKind::Slider(slider) => {
                if let Some(value) = slider.moved(code) {
                    let slider = Slider {
                        value,
                        moved: true,
                        ..slider
                    };
                    dialog.kind = DialogKind::Slider(slider);
                    dialog.lines = slider.lines();
                    self.redraw = true;
                } else if accept {
                    self.close_dialog(time);
                    self.set_setting(slider);
                } else if code == KeyCode::Escape {
                    self.close_dialog(time);
                }
            }
        }
    }

    /// "Escóndeme": its menu item is off in the modes 1 and 6 (`seg5:0x0C52`).
    fn minimize(&mut self, time: Duration) {
        self.catch_up(time);
        let allowed = self
            .session
            .as_ref()
            .is_none_or(|session| !session.state().in_zone_change());
        if allowed {
            self.requests.push(Request::Minimize);
        }
    }

    /// Runs the ticks of the game until `time`.
    fn catch_up(&mut self, time: Duration) {
        if let Some(session) = &mut self.session {
            let outcomes = session.advance_to(&self.game, time);
            self.report(&outcomes);
        }
    }

    /// Opens the dialog of an option with its value of now.
    fn open_slider(&mut self, setting: Setting, time: Duration) {
        self.catch_up(time);
        let tick = i32::try_from(self.tick_length.as_millis()).unwrap_or(0);
        let value = match setting {
            Setting::Difficulty => i32::from(self.difficulty),
            Setting::Speed => SPEED_SCALE - tick,
            Setting::WorldSize => i32::from(self.world_options.world_size),
        };
        let (min, max) = setting.range();
        let slider = Slider {
            setting,
            value: value.clamp(min, max),
            moved: false,
        };
        self.open_dialog(slider.lines(), DialogKind::Slider(slider));
    }

    /// "Aceptar" of an option dialog.
    fn set_setting(
        &mut self,
        Slider {
            setting,
            value,
            moved,
        }: Slider,
    ) {
        if !moved && setting != Setting::Speed {
            return;
        }
        let value = u16::try_from(value).unwrap_or(0);
        match setting {
            Setting::Difficulty => {
                self.difficulty = value;
                if let Some(session) = &mut self.session {
                    session.state_mut().world.set_difficulty(value);
                }
                self.log.push(format!("difficulty: {value}"));
            }
            Setting::Speed => {
                let millis = SPEED_SCALE - i32::from(value);
                let length = Duration::from_millis(u64::try_from(millis).unwrap_or(0));
                self.tick_length = length.clamp(MIN_TICK_LENGTH, MAX_TICK_LENGTH);
                if let Some(session) = &mut self.session {
                    session.state_mut().set_tick_length(self.tick_length);
                }
                self.log
                    .push(format!("tick length: {} ms", self.tick_length.as_millis()));
            }
            Setting::WorldSize => {
                self.set_world_size(value);
                self.log.push(format!("world size: {value}"));
            }
        }
        self.profile_changes += 1;
    }

    /// "Nuevo Mundo" (Ctrl+N, `seg3:0xC308`), "Repetir Historia" (Ctrl+R, `seg5:0x0DC8`),
    /// "Abrir Mundo" (Ctrl+A, `seg3:0xCC20`) or "Salir" (Ctrl+L). While a game runs and has
    /// not ended (`+0x50` = 0), the original first asks (for "Salir" always) with a Yes/No
    /// box, string `0xE001`, `0xE009`, 3 or `0xE01B`. `MB_YESNO`: Enter, Space, S of a
    /// Spanish Windows or Y of an English one is "Sí", N is "No", Escape does nothing
    /// (QEMU).
    /// "Nuevo Mundo" as the menu gives it (Ctrl+N): during a game, the Yes/No question
    /// first. For the buttons and keys of the front ends that start a new world.
    pub fn new_world_command(&mut self, time: Duration) {
        self.menu_command(Question::NewWorld, true, time);
    }

    /// "Nuevo Mundo" with a world from `seed` alone (the New game dialog of the new UI; not
    /// in the original). The generator reads no history and no count of won games for
    /// this world, and it starts from fresh zone data, so the same seed and world size
    /// give the same world on every device. When `seed` gives no world, the generator
    /// tries the next seeds, as for each world: [`Play::world_seed`] then gives the seed
    /// of the world that it made. The history is written after the world as after each
    /// world, so the next world without a chosen seed avoids it. During a game, the
    /// Yes/No question comes first; a "No" forgets the seed. A negative seed counts as 0.
    pub fn new_world_from_seed_command(&mut self, seed: i32, time: Duration) {
        self.chosen_seed = Some(seed.max(0));
        self.menu_command(Question::NewWorld, true, time);
    }

    /// Whether [`Play::new_world_from_seed_command`] with `seed` and `world_size` makes the
    /// world of `seed` itself, and not of a later seed. Changes nothing.
    #[must_use]
    pub fn seed_makes_world(&self, seed: i32, world_size: u16) -> bool {
        let mut zones = generator::ZoneMemory::new(&self.game);
        generator::attempt(
            &self.game,
            &mut zones,
            &seeded_world_options(world_size),
            seed.max(0),
        )
        .is_some()
    }

    /// "Repetir Historia" as the menu gives it (Ctrl+R): during a game, the Yes/No
    /// question first.
    pub fn replay_story_command(&mut self, time: Duration) {
        self.menu_command(Question::ReplayStory, true, time);
    }

    /// "Guardar Mundo" as the menu gives it (Ctrl+G): see [`Play::can_save_world`].
    pub fn save_world_command(&mut self, time: Duration) {
        self.save_world(time);
    }

    /// Whether "Guardar Mundo" writes a file now ([`world_file::can_save`]).
    #[must_use]
    pub fn can_save_world(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| world_file::can_save(session.state()))
    }

    /// Closes the open dialog of the front end as its "OK" button (`ok`) or its "Cancel"
    /// button does: the command of a question runs only on OK ("Sí"), and a setting
    /// changes only on OK.
    pub fn answer_dialog(&mut self, ok: bool, time: Duration) {
        let Some(dialog) = &self.dialog else {
            return;
        };
        let kind = dialog.kind;
        self.help_view = None;
        self.close_dialog(time);
        match kind {
            DialogKind::Question(question) if ok => self.menu_command(question, false, time),
            DialogKind::Slider(slider) if ok => self.set_setting(slider),
            _ => {}
        }
        if matches!(kind, DialogKind::Question(Question::NewWorld)) && !ok {
            self.chosen_seed = None;
        }
    }

    fn menu_command(&mut self, command: Question, ask: bool, time: Duration) {
        self.catch_up(time);
        // The new UI has no menu: its dialogs replace the whole game state, so they need no
        // menu item that is on (a speech, a carried or found item, the map, a zone change).
        let modern = self.ui_mode() == UiMode::Modern && command != Question::Quit;
        let allowed = modern
            || self.session.as_ref().is_none_or(|session| {
                let state = session.state();
                match command {
                    Question::Quit => !state.in_zone_change(),
                    Question::NewWorld | Question::ReplayStory | Question::OpenWorld => {
                        state.world_commands_allowed()
                    }
                }
            });
        if !allowed {
            return;
        }
        let in_game = self
            .session
            .as_ref()
            .is_some_and(|session| session.state().world.ended.is_none());
        if ask && (in_game || command == Question::Quit) {
            let string = match command {
                Question::NewWorld => NEW_WORLD_QUESTION,
                Question::ReplayStory => REPLAY_QUESTION,
                Question::OpenWorld => OPEN_WORLD_QUESTION,
                Question::Quit => QUIT_QUESTION,
            };
            let mut lines = wrap(self.string(string), DIALOG_LINE_LENGTH);
            lines.push("Sí: Enter, S o Y   No: N".to_owned());
            self.open_dialog(lines, DialogKind::Question(command));
            return;
        }
        let started = match command {
            Question::NewWorld => self.start_world(),
            Question::ReplayStory => self.replay_story(),
            Question::OpenWorld => {
                self.requests.push(Request::OpenWorld);
                Ok(())
            }
            Question::Quit => {
                self.exit();
                self.requests.push(Request::Quit);
                Ok(())
            }
        };
        if let Err(error) = started {
            self.log.push(error);
        }
    }

    /// "Repetir Historia" after its question (`seg5:0x0DC8`): a new world with the goal
    /// of the current world (`+0x10D2`) or, with none, the last goal of the history. With
    /// no goal either, it shows string `0xE01C` and does nothing.
    ///
    /// # Errors
    /// Returns an error when no seed gives a world.
    pub fn replay_story(&mut self) -> Result<(), String> {
        let current = self
            .session
            .as_ref()
            .and_then(|session| session.state().world.map.as_ref())
            .map_or(0, |map| map.goal);
        let goal = if current > 0 {
            Some(current)
        } else {
            self.world_options.history.recent_goals.last().copied()
        };
        let Some(goal) = goal else {
            let mut lines = wrap(self.string(NO_STORY), DIALOG_LINE_LENGTH);
            lines.push("Aceptar: Enter".to_owned());
            self.log.push(lines[..lines.len() - 1].join(" "));
            self.open_dialog(lines, DialogKind::Information);
            return Ok(());
        };
        self.log.push(format!("replay: goal puzzle {goal}"));
        self.world_options.fixed_goal = Some(goal);
        let started = self.start_generated_world(true);
        self.world_options.fixed_goal = None;
        started
    }

    /// "Guardar Mundo" (Ctrl+G): asks the front end to save the world file of the game
    /// (see [`world_file::can_save`]). The file is the world file of the original, then
    /// the extension block of the port with the journal (see [`save_extension`]).
    fn save_world(&mut self, time: Duration) {
        self.catch_up(time);
        if let Some(bytes) = self.world_file_now() {
            let zone = self
                .session
                .as_ref()
                .map(|session| session.state().world.zone);
            self.log.push(format!(
                "Guardar Mundo: zone {}, {} bytes",
                zone.unwrap_or_default(),
                bytes.len()
            ));
            self.requests.push(Request::SaveWorld {
                name: world_file::DEFAULT_NAME,
                bytes,
            });
        }
    }

    /// The file that "Guardar Mundo" would write now (with the journal), or `None` when it
    /// cannot save now ([`world_file::can_save`]). A front end can keep it to open the game
    /// again after a reload (not in the original).
    #[must_use]
    pub fn world_file_now(&self) -> Option<Vec<u8>> {
        let state = self.session.as_ref()?.state();
        if !world_file::can_save(state) {
            return None;
        }
        let mut extension = Extension::default();
        extension.set(ChunkId::JOURNAL, self.journal_text().into_bytes());
        world_file::save(state, &self.game).and_then(|original| extension.to_file(&original))
    }

    /// "Abrir Mundo" with the file that the front end read: a new game in the world of
    /// the file, which also takes its difficulty. For a file that is not a world, the
    /// original shows string `0xE008` and the game goes on. A world file of the original
    /// opens with an empty journal. When the extension block is not valid, the world
    /// opens from the original data, and the log tells why.
    pub fn open_world(&mut self, bytes: &[u8], time: Duration) {
        self.catch_up(time);
        let random = self.session.as_ref().map_or_else(
            || Random::from(CRand::new(1)),
            |session| session.state().random.clone(),
        );
        let file = save_extension::split(bytes);
        match world_file::load(file.original, &self.game, random) {
            Ok(state) => {
                self.difficulty = state.world.difficulty();
                self.profile_changes += 1;
                self.log.push(format!(
                    "Abrir Mundo: zone {}, difficulty {}",
                    state.world.zone, self.difficulty
                ));
                self.audio.world_opens();
                self.begin_world(state);
                self.open_extension(file.extension);
            }
            Err(error) => {
                self.log.push(format!("Abrir Mundo: {error}"));
                let mut lines = wrap(self.string(world_file::NOT_A_WORLD), DIALOG_LINE_LENGTH);
                lines.push("Aceptar: Enter".to_owned());
                self.open_dialog(lines, DialogKind::Information);
            }
        }
    }

    /// Puts back the data of the extension block of an opened world file. Call it after
    /// [`Play::begin_world`], because that clears the journal.
    fn open_extension(&mut self, extension: Result<Option<Extension>, ExtensionError>) {
        let extension = match extension {
            Ok(Some(extension)) => extension,
            Ok(None) => {
                self.journal.file_had_no_block = true;
                return;
            }
            Err(error) => {
                self.log.push(format!(
                    "Abrir Mundo: only the original data loads: {error}"
                ));
                self.journal.file_had_no_block = true;
                return;
            }
        };
        if let Some(journal) = extension.get(ChunkId::JOURNAL) {
            let loaded = std::str::from_utf8(journal)
                .map_err(|error| error.to_string())
                .and_then(|text| self.load_journal(text));
            if let Err(error) = loaded {
                self.log
                    .push(format!("Abrir Mundo: the journal does not load: {error}"));
            }
        }
    }

    /// A string of the string table of the program.
    fn string(&self, id: u16) -> &str {
        self.game.strings.get(&id).map_or("", String::as_str)
    }

    /// "Sonido Activado" (Ctrl+S, `seg3:0xC0B2`) or "Música Activada" (Ctrl+M,
    /// `seg3:0xC140`) changed.
    fn option_changed(&mut self, name: &str, on: bool) {
        self.profile_changes += 1;
        self.log
            .push(format!("{name} {}", if on { "on" } else { "off" }));
    }

    /// "Aceptar" of the Ctrl+F8 dialog, or an answer to a question.
    fn close_dialog(&mut self, time: Duration) {
        self.catch_up(time);
        self.dialog = None;
        self.sync_active();
        self.redraw = true;
    }

    /// Gives the game a keyboard key without a game button, also a key of a front-end action:
    /// the original gets every key, and the release of any key ends the walk (`seg4:0x8D78`).
    fn other_key(&mut self, change: Change, time: Duration) {
        if let Some(session) = &mut self.session {
            let outcomes = session.advance_to(&self.game, time);
            session.queue(Command::OtherKey {
                down: change == Change::Down,
            });
            self.report(&outcomes);
        }
    }

    /// Gives a control of a device that went down or up, for example a gamepad button.
    pub fn control(&mut self, event: ControlEvent) {
        self.sync_bindings(event.time);
        for event in self.d_pad.control(event) {
            let transitions = self.mixer.control(event);
            self.run(&transitions);
        }
    }

    /// Starts or ends an action without a control: the input of a program, for example an
    /// agent, a script or a recorded stream.
    pub fn input(&mut self, transition: Transition<Action>) {
        let transitions = self.mixer.action(transition);
        self.run(&transitions);
    }

    /// Ends all that `device` holds, for example when a gamepad goes away or the window
    /// loses the keyboard focus.
    pub fn release_device(&mut self, device: Device, time: Duration) {
        self.d_pad.release(device);
        self.end_chord_keys(device, |_| true, time);
        let transitions = self.mixer.release_device(device, time);
        self.run(&transitions);
    }

    /// Ends the controls of `device` for which `released` is true. For a front end that
    /// can read the device state: then a lost event does not leave a control down.
    pub fn release_controls(
        &mut self,
        device: Device,
        released: impl Fn(Control) -> bool,
        time: Duration,
    ) {
        self.end_chord_keys(device, &released, time);
        let transitions = self.mixer.release_controls(device, released, time);
        self.run(&transitions);
    }

    /// Runs what the actions that started or ended do.
    fn run(&mut self, transitions: &[Transition<Action>]) {
        let Some(time) = transitions.first().map(|transition| transition.time) else {
            return;
        };
        let mut buttons_changed = false;
        for transition in transitions {
            let started =
                transition.change == Change::Down && !self.ui_stops_start(transition.action);
            match (transition.action, transition.change) {
                (Action::Button(button), _) => {
                    if started && [Buttons::UP, Buttons::DOWN].contains(&button) {
                        self.scroll_text(button == Buttons::DOWN);
                    }
                    if started && button == Buttons::CANCEL {
                        self.deselect_item();
                    }
                    buttons_changed = true;
                }
                (Action::Ui(UiAction::CloseDialog), Change::Up) => buttons_changed = true,
                (Action::Ui(UiAction::CloseDialog), Change::Down)
                    if self.ui_held_button(UiAction::CloseDialog).is_some() =>
                {
                    buttons_changed = true;
                }
                (action, change) => {
                    if transition.device == Device::KEYBOARD {
                        self.other_key(change, transition.time);
                    }
                    if started {
                        self.action(action, transition.time);
                    }
                }
            }
            if self.session.is_none()
                && self.world_start.is_none()
                && transition.change == Change::Down
                && transition.action.walks()
            {
                self.start_or_log(self.zone);
            }
        }
        if buttons_changed {
            self.give_held_buttons(time);
        }
    }

    /// The first line that the bubble of the open text shows.
    fn text_scroll(&self) -> usize {
        match (&self.text_scroll, self.open_text()) {
            (Some((scrolled, line)), Some(open)) if scrolled == open => *line,
            _ => 0,
        }
    }

    /// Debug mode only: opens `text` as a speech of the hero, to check the bubble (for
    /// example its scroll) with no game progress.
    pub fn debug_show_text(&mut self, text: &str) {
        if !self.debug_mode() {
            return;
        }
        if let Some(session) = self.session.as_mut() {
            session.state_mut().message = Some(Message {
                anchor: Point { x: 144, y: 144 },
                text: text.to_owned(),
                game_dialog: false,
                gives: None,
            });
            self.redraw = true;
        }
    }

    fn open_text(&self) -> Option<&Message> {
        self.session.as_ref()?.state().message.as_ref()
    }

    /// Up and Down scroll the open text by one line (`EM_LINESCROLL`, `seg4:0xC6EE`,
    /// `seg4:0xC77A`).
    fn scroll_text(&mut self, down: bool) {
        let Some(open) = self.open_text().cloned() else {
            return;
        };
        let line = self.text_scroll();
        let line = if down {
            (line + 1).min(da_render::last_scroll(&open.text))
        } else {
            line.saturating_sub(1)
        };
        self.text_scroll = Some((open, line));
        self.redraw = true;
    }

    /// What the bubble of the open text shows.
    fn text_view(&self) -> TextView {
        TextView {
            scroll: self.text_scroll(),
            pushed: self.pushed_bubble_button(),
        }
    }

    /// The enabled button of the bubble under the pointer.
    fn bubble_button_under_pointer(&self) -> Option<BubbleButton> {
        da_render::bubble_button_at(self.open_text()?, self.text_scroll(), self.pointer?)
    }

    /// The held button of the bubble, while the pointer is on it: as a Windows push button,
    /// it then shows as pushed.
    fn pushed_bubble_button(&self) -> Option<BubbleButton> {
        let press = self.bubble_press?;
        (self.bubble_button_under_pointer() == Some(press.button)).then_some(press.button)
    }

    /// The left mouse button on the buttons of the bubble. The text dialog gets these
    /// messages, and the game does not. A button acts when the left button goes up on it
    /// (`BN_CLICKED`): a scroll button scrolls by one line (`seg4:0xC6EE`, `seg4:0xC77A`),
    /// and the close button closes the text with OK (`seg4:0xC6C4`). Returns whether the
    /// bubble used the message.
    fn bubble_pointer(&mut self, action: MouseAction, time: Duration) -> bool {
        match action {
            MouseAction::LeftDown => {
                let Some(button) = self.bubble_button_under_pointer() else {
                    return false;
                };
                self.bubble_press = Some(BubblePress {
                    button,
                    next_tick: time + TEXT_TIMER,
                });
                self.redraw = true;
                true
            }
            MouseAction::LeftUp => {
                let Some(press) = self.bubble_press.take() else {
                    return false;
                };
                self.redraw = true;
                if self.open_text().is_none() {
                    return false;
                }
                if self.bubble_button_under_pointer() == Some(press.button) {
                    self.click_bubble_button(press.button, time);
                }
                true
            }
            _ => false,
        }
    }

    fn click_bubble_button(&mut self, button: BubbleButton, time: Duration) {
        match button {
            BubbleButton::ScrollUp => self.scroll_text(false),
            BubbleButton::ScrollDown => self.scroll_text(true),
            BubbleButton::Close => {
                if let Some(session) = &mut self.session {
                    let outcomes = session.advance_to(&self.game, time);
                    session.queue(Command::Press(Buttons::ACTION));
                    session.queue(Command::Release(Buttons::ACTION));
                    self.report(&outcomes);
                }
            }
        }
    }

    /// The ticks of [`TEXT_TIMER`] until `time`, while a button of the bubble is held. The
    /// phase of the original timer starts when the dialog opens; here it starts at the
    /// press.
    fn bubble_timer(&mut self, time: Duration) {
        while let Some(press) = self.bubble_press
            && press.next_tick <= time
        {
            self.bubble_press = Some(BubblePress {
                next_tick: press.next_tick + TEXT_TIMER,
                ..press
            });
            match self.pushed_bubble_button() {
                Some(BubbleButton::ScrollUp) => self.scroll_text(false),
                Some(BubbleButton::ScrollDown) => self.scroll_text(true),
                Some(BubbleButton::Close) | None => {}
            }
        }
    }

    /// The part of the scroll bar under the pointer, with the scroll position of the game.
    fn scroll_part_under_pointer(&self) -> Option<da_engine::inventory::ScrollPart> {
        let state = self.session.as_ref()?.state();
        da_engine::inventory::part_at(
            da_engine::window::from_play_area(self.pointer?),
            state.controls.inventory_scroll,
            state.world.inventory.len(),
        )
    }

    /// The repeats of a held part of the scroll bar until `time` (see
    /// [`SCROLL_FIRST_REPEAT_BIOS_TICKS`]). Each repeat is a press on the part again, as
    /// the game gets the same scroll message.
    fn scroll_timer(&mut self, time: Duration) {
        while let Some(press) = self.scroll_press
            && press.next_repeat <= time
        {
            self.scroll_press = Some(ScrollPress {
                next_repeat: press.next_repeat + da_engine::timer::BIOS_TICK,
                ..press
            });
            let Some(session) = &mut self.session else {
                return;
            };
            let outcomes = session.advance_to(&self.game, press.next_repeat);
            self.report(&outcomes);
            if self.scroll_part_under_pointer() == Some(press.part)
                && let (Some(session), Some(at)) = (&mut self.session, self.pointer)
            {
                session.mouse(MouseEvent {
                    action: MouseAction::LeftDown,
                    at,
                });
            }
        }
    }

    /// The buttons of the active actions. In [`UiMode::Modern`], Talk/use also takes a
    /// found item, as Attack and a click (the original takes it only with Attack).
    fn held_buttons(&self) -> Buttons {
        let held = self
            .mixer
            .active()
            .into_iter()
            .filter(|&action| !self.ui_stops_hold(action))
            .fold(Buttons::NONE, |held, action| match action {
                Action::Button(button) => held.with(button),
                Action::Ui(action) => self
                    .ui_held_button(action)
                    .map_or(held, |button| held.with(button)),
                _ => held,
            });
        let found_item = self
            .session
            .as_ref()
            .is_some_and(|session| session.state().found_item.is_some());
        if self.ui_mode() == UiMode::Modern && found_item && held.contains(Buttons::ACTION) {
            held.with(Buttons::ATTACK)
        } else {
            held
        }
    }

    /// Gives the buttons of the active actions to the game.
    fn give_held_buttons(&mut self, time: Duration) {
        let held = self.held_buttons();
        if let Some(session) = &mut self.session {
            // The ticks that were due before the event run first, so that the event
            // reaches the first tick after it.
            let outcomes = session.advance_to(&self.game, time);
            session.set_held(held);
            self.report(&outcomes);
        }
    }

    /// Runs the ticks that are due at `time` of the front-end clock. Returns whether the
    /// picture changed since the last call.
    pub fn advance_to(&mut self, time: Duration) -> bool {
        self.sync_bindings(time);
        if self.world_start.is_some() {
            let pass = self.world_start_pass(time);
            if pass.is_some() {
                if pass != self.shown_world_start_pass {
                    self.shown_world_start_pass = pass;
                    self.redraw = true;
                }
                return std::mem::take(&mut self.redraw);
            }
            self.shown_world_start_pass = None;
        }
        self.bubble_timer(time);
        self.scroll_timer(time);
        if let Some(session) = &mut self.session {
            let waits = session.waits_left();
            let outcomes = session.advance_to(&self.game, time);
            // The end of a wait (a step of the edge slide) shows the next picture.
            self.redraw |= session.waits_left() != waits;
            self.report(&outcomes);
        }
        let motion = self.current_motion();
        if motion != self.motion {
            self.motion = motion;
            self.redraw = true;
        }
        std::mem::take(&mut self.redraw)
    }

    /// With [`Toggle::SmoothMovement`], the motion of the hero and the characters for the
    /// part of the tick that went by, and the edge slide for the part of its step.
    fn current_motion(&self) -> Motion {
        let Some(session) = self
            .session
            .as_ref()
            .filter(|_| self.toggles.is_on(Toggle::SmoothMovement))
        else {
            return Motion::default();
        };
        let mut motion = match (&self.cells_before, &self.cells_now) {
            (Some(before), Some(now)) => Motion::between(before, now, session.tick_progress()),
            _ => Motion::default(),
        };
        motion.slide_back = session.wait_progress().map_or(0, slide_back);
        motion
    }

    /// Gives a pointer event, with the pointer at a pixel of the client area of the main
    /// window of the original ([`da_engine::window::CLIENT`]). The game gets it as a mouse
    /// message. Nothing happens on the start-up image.
    pub fn pointer(&mut self, event: PointerEvent) {
        self.scroll_timer(event.time);
        let in_window = Point {
            x: event.x,
            y: event.y,
        };
        // The picture is the window; the engine wants a point of the play area.
        let at = da_engine::window::to_play_area(in_window);
        self.pointer = (event.action != PointerAction::Leave
            && da_engine::window::CLIENT.contains(in_window))
        .then_some(at);
        if self.bubble_press.is_some() {
            self.redraw = true;
        }
        let action = match event.action {
            PointerAction::Move => MouseAction::Move,
            PointerAction::PrimaryDown => MouseAction::LeftDown,
            PointerAction::PrimaryUp => MouseAction::LeftUp,
            PointerAction::SecondaryDown => MouseAction::RightDown,
            PointerAction::SecondaryUp | PointerAction::Leave => return,
        };
        if let Some(dialog) = &self.dialog {
            if dialog.kind == DialogKind::Information && event.action == PointerAction::PrimaryUp {
                self.close_dialog(event.time);
            }
            return;
        }
        if self.bubble_pointer(action, event.time) {
            return;
        }
        let Some(session) = &mut self.session else {
            return;
        };
        // As for a key: the ticks that were due before the message run first.
        let outcomes = session.advance_to(&self.game, event.time);
        session.mouse(MouseEvent { action, at });
        self.report(&outcomes);
        match action {
            MouseAction::LeftDown => {
                self.scroll_press = self
                    .scroll_part_under_pointer()
                    .filter(|&part| part != da_engine::inventory::ScrollPart::Thumb)
                    .map(|part| ScrollPress {
                        part,
                        next_repeat: da_engine::timer::time_of(
                            da_engine::timer::tick_at(event.time) + SCROLL_FIRST_REPEAT_BIOS_TICKS,
                        ),
                    });
            }
            MouseAction::LeftUp => self.scroll_press = None,
            MouseAction::Move | MouseAction::RightDown => {}
        }
    }

    /// Drops `item` on the hero before the next tick.
    pub fn drop_item(&mut self, item: u16) {
        if let Some(session) = &mut self.session {
            session.queue(Command::DropItemOnHero { item });
        }
    }

    /// The game is paused: "Pausa" (P in the original, [`UiAction::Pause`]) stopped it.
    /// The pause of an inactive window is not this pause.
    #[must_use]
    pub fn paused(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| session.state().controls.paused)
    }

    /// Pauses the game or lets it go on, as "Pausa" ([`UiAction::Pause`]) does, but only
    /// when the state is not `paused` already (for the Pause and Resume items of a menu).
    /// The game does not pause while it cannot (see `GameState::can_pause`).
    pub fn set_paused(&mut self, paused: bool, time: Duration) {
        if self.paused() == paused {
            return;
        }
        if let Some(session) = &mut self.session {
            let outcomes = session.advance_to(&self.game, time);
            self.report(&outcomes);
        }
        if let Some(session) = &mut self.session {
            session.queue(Command::Pause);
            let outcomes = session.advance_to(&self.game, time);
            self.report(&outcomes);
        }
        self.redraw = true;
    }

    /// Whether the mouse cursor is hidden: the original calls `SetCursor(NULL)` when an
    /// item of the inventory is carried (`seg4:0x5B97`), and shows the cursor again when
    /// the item is put down (`seg4:0x6752`).
    #[must_use]
    pub fn hides_cursor(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| session.state().controls.carried.is_some())
    }

    #[must_use]
    pub fn inventory(&self) -> Vec<u16> {
        self.session
            .as_ref()
            .map_or_default(|session| session.state().world.inventory.clone())
    }

    #[must_use]
    pub fn item_name(&self, item: u16) -> &str {
        self.game.tile_names.get(&item).map_or("", String::as_str)
    }

    /// The tile of the mention with the name `name`, in any case: the face of a person or
    /// the tile of an item, for the mentions of the texts.
    #[must_use]
    pub fn mention_named(&self, name: &str) -> Option<u16> {
        self.mentions_by_name.get(&name.to_uppercase()).copied()
    }

    /// One line about the game: zone, hero cell, health, weapon and tick length.
    #[must_use]
    pub fn status(&self) -> String {
        let Some(session) = &self.session else {
            return if self.world_start.is_some() {
                "world start".to_owned()
            } else {
                "start-up image".to_owned()
            };
        };
        let state = session.state();
        let world = &state.world;
        let weapon = world
            .weapon
            .and_then(|number| self.game.characters.get(&number))
            .map_or("none", |character| character.name.as_str());
        let end = match world.ended {
            None => "",
            Some(GameEnd::Won) => " · game won",
            Some(GameEnd::Lost) => " · game lost",
        };
        format!(
            "zone {} of {} · hero at {}, {} · health {} · weapon {weapon} · tick {} ms{end}",
            world.zone,
            self.last_zone(),
            world.hero.position.x,
            world.hero.position.y,
            world.health.value(),
            state.tick_length().as_millis(),
        )
    }

    /// The lines for the player since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// The scene that the window shows, with the shifts of its sprites and the view of its
    /// text; none when only the start-up image shows.
    fn shown_scene(&self) -> Option<(Scene, Vec<da_render::Shift>, TextView)> {
        match (&self.session, &self.world_start) {
            (None, Some(start)) => {
                let mut scene = start.scene.clone();
                let pass = self.shown_world_start_pass.unwrap_or(0);
                scene.zone_change_frame = u8::try_from(pass).ok();
                Some((scene, Vec::new(), TextView::default()))
            }
            // The original shows the start-up image in the play area of its window, with
            // an empty inventory and gray arrows, from the program start until the game
            // starts: a game state before its first frame shows the same.
            (None, None) => GameState::new(&self.game, self.zone, 0).map(|state| {
                (
                    Scene::new(&self.game, &state),
                    Vec::new(),
                    TextView::default(),
                )
            }),
            (Some(session), _) => {
                let mut scene = session.scene(&self.game);
                if self.toggles.is_on(Toggle::CompleteAnimations) {
                    let world = &session.state().world;
                    walk_frames::complete_walk(&mut scene, &self.game, world, self.walk_ticks);
                }
                let shifts = self.motion.apply(&mut scene);
                Some((scene, shifts, self.text_view()))
            }
        }
    }

    /// The play area alone: the zone, the world map or the start-up image. With `with_text`
    /// the text bubble of the original shows in it; without, a shell shows [`Hud::text`]
    /// with its own controls. The dialogs of the front end do not show: they are in
    /// [`Hud::dialog`].
    ///
    /// # Errors
    /// Returns an error when the game data does not have a tile of the zone.
    pub fn play_area(&self, with_text: bool) -> Result<Picture, MissingTile> {
        let (image, palette) = match self.shown_scene() {
            Some((scene, shifts, text)) => (
                da_render::play_area_frame(&self.game, &scene, &shifts, with_text.then_some(text))?,
                da_render::window_palette(&da_render::scene_palette(&self.game, &scene)),
            ),
            None => (self.game.startup_image.clone(), self.game.palette.clone()),
        };
        Ok(Picture {
            width: image.width,
            height: image.height,
            rgba: image.to_rgba(&palette),
        })
    }

    /// The window parts other than the play area, for a shell that draws its own controls.
    #[must_use]
    pub fn hud(&self) -> Hud {
        let mut hud = self
            .shown_scene()
            .map_or_default(|(scene, _, _)| Hud::new(&scene, self.text_scroll()));
        hud.dialog = self.dialog.as_ref().map(|dialog| dialog.lines.clone());
        hud.selected = self.selected_item();
        if let (Some(text), Some(session)) = (hud.text.as_mut(), self.session.as_ref()) {
            text.item = journal::mentioned_item(&session.state().world, &text.text);
        }
        hud
    }

    /// The tile of `item` (32 × 32 pixels), with transparent pixels where the game draws
    /// nothing: for the inventory, the weapon and the carried item of a shell.
    ///
    /// # Errors
    /// Returns an error when the tile does not exist.
    pub fn item_picture(&self, item: u16) -> Result<Picture, MissingTile> {
        let palette = da_render::window_palette(&self.game.palette);
        Ok(Picture {
            width: TILE_SIZE,
            height: TILE_SIZE,
            rgba: da_render::tile_rgba(&self.game, item, &palette)?,
        })
    }

    fn action(&mut self, key: Action, time: Duration) {
        self.redraw = true;
        match key {
            Action::StartupImage => {
                self.heading = self.last_heading();
                self.session = None;
                self.world_start = None;
            }
            Action::NextZone => {
                self.start_or_log(self.zone.saturating_add(1).min(self.last_zone()));
            }
            Action::PreviousZone => self.start_or_log(self.zone.saturating_sub(1)),
            Action::NewWorld => self.new_world_command(time),
            Action::DebugWorld => {
                if let Err(error) = self.start_debug_world() {
                    self.log.push(error);
                }
            }
            Action::FlipToggle(toggle) => {
                let on = !self.toggles.is_on(toggle);
                self.set_toggle(toggle, on);
                self.log
                    .push(format!("{toggle}: {}", if on { "on" } else { "off" }));
            }
            Action::NextSynthesizer => {
                let all = self.synthesizers();
                let index = all.iter().position(|&now| now == self.synthesizer());
                let next = all[index.map_or(0, |index| (index + 1) % all.len())];
                self.set_synthesizer(next);
                self.log
                    .push(format!("synthesizer: {}", self.synthesizer().name()));
            }
            Action::DropItem(index) if self.select_with_key(index) => {}
            Action::UseSelectedItem => self.use_selected_on_hero(time),
            Action::DeselectItem => self.deselect_item(),
            Action::Ui(action) => self.ui_action(action),
            _ => self.game_action(key),
        }
    }

    /// The actions that change the current game outside the rules.
    fn game_action(&mut self, key: Action) {
        let Some(session) = &mut self.session else {
            return;
        };
        let state = session.state_mut();
        match key {
            Action::NextWeapon => {
                let line = equip_next_weapon(&self.game, state);
                self.log.push(line);
            }
            Action::TestItems => {
                state.world.inventory.extend(TEST_ITEMS);
                self.log_inventory();
            }
            Action::GiveMap => {
                let inventory = &mut state.world.inventory;
                inventory.retain(|&item| item != map_view::LOCATOR);
                inventory.insert(0, map_view::LOCATOR);
                self.log_inventory();
            }
            Action::Inventory => self.log_inventory(),
            Action::Pause => session.queue(Command::Pause),
            Action::DropItem(index) => match state.world.inventory.get(index) {
                Some(&item) => session.queue(Command::DropItemOnHero { item }),
                None => self.log.push(format!("no item {}", index + 1)),
            },
            Action::Faster | Action::Slower => {
                let length = state.tick_length();
                let changed = if key == Action::Faster {
                    length.saturating_sub(SPEED_STEP)
                } else {
                    length + SPEED_STEP
                };
                state.set_tick_length(changed.clamp(MIN_TICK_LENGTH, MAX_TICK_LENGTH));
                self.tick_length = state.tick_length();
                self.profile_changes += 1;
                self.log
                    .push(format!("tick length: {} ms", self.tick_length.as_millis()));
            }
            Action::Button(_)
            | Action::StartupImage
            | Action::NextZone
            | Action::PreviousZone
            | Action::NewWorld
            | Action::DebugWorld
            | Action::NextSynthesizer
            | Action::UseSelectedItem
            | Action::DeselectItem
            | Action::Ui(_)
            | Action::FlipToggle(_) => {}
        }
    }

    /// Starts a game in `zone`, or writes the error to the log.
    fn start_or_log(&mut self, zone: u16) {
        if let Err(error) = self.start(zone) {
            self.log.push(error);
        }
    }

    fn log_inventory(&mut self) {
        let items: Vec<String> = self
            .inventory()
            .iter()
            .enumerate()
            .map(|(index, &item)| format!("{} = {item} {}", index + 1, self.item_name(item)))
            .collect();
        self.log.push(format!("inventory: {}", items.join(", ")));
    }

    fn report(&mut self, outcomes: &[Outcome]) {
        for outcome in outcomes {
            self.redraw = true;
            self.journal.record(&self.game, outcome);
            if let Command::Tick(_) = outcome.command {
                self.cells_before = self.cells_now.take();
                self.cells_now = Some(Cells::of(&outcome.state.world));
                self.walk_ticks = walk_frames::walk_ticks(
                    self.cells_before.as_ref(),
                    self.cells_now.as_ref(),
                    self.walk_ticks,
                );
            }
            if outcome.command == Command::Pause {
                // Not in the original, which plays on during its pause (user request,
                // 2026-12-15): the sounds and the music wait.
                self.audio.set_paused(outcome.state.controls.paused);
                self.log.push(
                    if outcome.state.controls.paused {
                        "paused (press P to go on)"
                    } else {
                        "not paused"
                    }
                    .to_owned(),
                );
            }
            if let Command::DropItemOnHero { item } = outcome.command {
                let name = self.item_name(item);
                let line = if outcome.events.is_empty() {
                    format!("cannot drop {item} {name} now")
                } else {
                    format!("dropped {item} {name}")
                };
                self.log.push(line);
            }
            let said = outcome
                .events
                .iter()
                .any(|event| matches!(event, Event::Said { .. }));
            if let (true, Some(message)) = (said, &outcome.state.message) {
                self.log.push(format!("{} (press Enter)", message.text));
            }
            if !self.edge_slid
                && outcome.events.iter().any(
                    |event| matches!(event, Event::Wait { state, .. } if state.edge_slide.is_some()),
                )
            {
                self.edge_slid = true;
                if self.profile.int(OPTIONS, MIDI_LOAD, -1) == -1 {
                    self.profile.set_int(OPTIONS, MIDI_LOAD, 1);
                    self.profile_changes += 1;
                }
            }
            for event in &outcome.events {
                match *event {
                    Event::Sound { sound } => self.audio.sound(sound),
                    Event::ProgramWave { resource } => self.audio.program_wave(resource),
                    _ => {}
                }
            }
            if !outcome.state.in_zone_change() {
                self.audio.start_frames_ended();
            }
            for event in &outcome.events {
                if let Event::GameEnded { end } = *event {
                    let games_won = &mut self.world_options.games_won;
                    *games_won = end.games_won_after(*games_won);
                    self.profile_changes += 1;
                    if end == GameEnd::Won {
                        self.log.push(format!("game won: {games_won} games won"));
                    }
                }
            }
        }
        if let Some(text) = self.lock_thoughts.thought(outcomes, self.journal.entries())
            && let Some(session) = self.session.as_mut()
        {
            lock_thoughts::think(session.state_mut(), text);
        }
        self.offer_teleport();
    }

    /// The count of won games, which the next world uses (`DESKADV.INI`, `OPTIONS`,
    /// `Count`). It starts at 0, as the original without an INI file.
    #[must_use]
    pub fn games_won(&self) -> u16 {
        self.world_options.games_won
    }
}

/// Equips the next weapon of the game, after the last one none. Returns a log line.
fn equip_next_weapon(game: &GameData, state: &mut GameState) -> String {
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
        format!("weapon: {}", game.characters[&number].name)
    } else {
        state.world.weapon = None;
        "weapon: none".to_owned()
    }
}

/// The tiles of the mentions of `game` by their names in capitals: the faces of the people
/// ([`speakers::people`]), then the item tiles. A person comes before an item of the same
/// name (the item "Gabriela" is not Gabriela), and of two items with one name the first
/// tile counts.
fn mentions_by_name(game: &GameData) -> std::collections::HashMap<String, u16> {
    let mut items = std::collections::HashMap::new();
    for (name, face) in speakers::people(game) {
        items.entry(name.to_uppercase()).or_insert(face);
    }
    for (&tile, name) in &game.tile_names {
        let is_item = game
            .tiles
            .get(usize::from(tile))
            .is_some_and(|data| data.flags & da_formats::tile::flags::ITEM != 0);
        if is_item && !name.is_empty() {
            items.entry(name.to_uppercase()).or_insert(tile);
        }
    }
    for item in &da_enhancements::original().item_names {
        items.entry(item.name.clone()).or_insert(item.tile);
    }
    items
}

#[cfg(test)]
mod tests {
    use da_engine::{MIN_TICK_LENGTH, test_game};
    use da_formats::tile::TILE_SIZE;
    use da_input::GamepadButton;
    use da_render::Shift;

    use super::*;

    /// The usual time between two ticks at the default game speed: 3 BIOS ticks.
    const TICK: Duration = da_engine::timer::BIOS_TICK.saturating_mul(3);

    #[test]
    fn the_fonts_have_one_license_text_and_each_its_copyright() {
        let (_, first) = font_license_parts(FONTS[0].1);
        assert!(
            first.contains("SIL OPEN FONT LICENSE Version 1.1"),
            "{first}"
        );
        let notices = notices();
        assert_eq!(
            notices.matches("SIL OPEN FONT LICENSE Version 1.1").count(),
            1
        );
        for (name, file) in FONTS {
            let (copyright, text) = font_license_parts(file);
            assert_eq!(text, first, "{name}: the same license text");
            assert!(copyright.starts_with("Copyright"), "{name}: {copyright}");
            assert_eq!(notices.matches(copyright).count(), 1, "{name}");
        }
    }

    #[test]
    fn the_bitmap_font_notices_are_those_of_its_file() {
        let font = include_str!("../../da-render/fonts/helvB12.bdf");
        assert!(font.contains(BITMAP_FONT_TRADEMARK));
        assert!(font.contains("See COPYING.adobe-75dpi."));
        assert!(BITMAP_FONT_LICENSE.contains("Permission to use, copy, modify, distribute"));
        assert_eq!(notices().matches(BITMAP_FONT_LICENSE.trim()).count(), 1);
    }

    /// The crates of `notices/rust-crates.txt` are those of Cargo.lock: after a crate update,
    /// run `tools/notices/rust-crates.sh` again.
    #[test]
    fn the_crate_notices_name_the_crate_versions_of_cargo_lock() {
        let lock =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock"))
                .expect("Cargo.lock");
        let mut count = 0;
        for line in RUST_CRATES.lines() {
            let Some((_, crates)) = line.split_once("), for the crates ") else {
                continue;
            };
            let crates = crates.split(". The source code").next().unwrap_or(crates);
            for named in crates.trim_end_matches('.').split(", ") {
                let (name, version) = named.split_once(' ').expect("name and version");
                let entry = format!("name = \"{name}\"\nversion = \"{version}\"\n");
                assert!(lock.contains(&entry), "{named} is not in Cargo.lock");
                count += 1;
            }
        }
        assert!(count > 100, "{count} crates");
    }

    fn playing() -> Play {
        let mut play = Play::new(test_game::game(), 0);
        play.start(0).unwrap();
        play
    }

    /// A program device for the tests.
    const TEST: Device = Device::program(0);

    fn act(play: &mut Play, action: Action, change: Change, time: Duration) {
        play.input(Transition {
            device: TEST,
            action,
            change,
            time,
        });
    }

    /// Starts and ends `action` at once.
    fn tap(play: &mut Play, action: Action) {
        act(play, action, Change::Down, Duration::ZERO);
        act(play, action, Change::Up, Duration::ZERO);
    }

    fn key(play: &mut Play, code: KeyCode, change: Change, time: Duration) -> bool {
        play.key(Device::KEYBOARD, Some(code), None, change, time)
    }

    #[test]
    fn the_play_area_and_the_hud_give_the_parts_of_the_window() {
        let mut game = test_game::game();
        game.tiles.resize_with(2000, || da_formats::tile::Tile {
            flags: 0,
            pixels: Box::new([5; da_formats::tile::TILE_PIXELS]),
        });
        let mut play = Play::new(game, 0);
        play.start(0).unwrap();
        let area = play.play_area(false).unwrap();
        assert_eq!((area.width, area.height), (288, 288));
        play.session.as_mut().unwrap().state_mut().message = Some(Message {
            anchor: Point { x: 100, y: 120 },
            text: "Hola".into(),
            game_dialog: false,
            gives: None,
        });
        assert_eq!(
            play.play_area(false).unwrap(),
            area,
            "no bubble without the text"
        );
        assert_ne!(play.play_area(true).unwrap(), area);
        let hud = play.hud();
        let text = hud.text.unwrap();
        assert_eq!(
            (text.text.as_str(), text.anchor_x, text.anchor_y),
            ("Hola", 100, 120)
        );
        assert_eq!(hud.dialog, None);
        let item = play.item_picture(0).unwrap();
        assert_eq!(item.rgba.len(), TILE_SIZE * TILE_SIZE * 4);
    }

    /// As the original in QEMU: Down and Up scroll a long text by one line, until its last
    /// line shows; a new text starts at its first line.
    #[test]
    fn up_and_down_scroll_the_open_text() {
        let mut play = Play::new(test_game::game(), 0);
        play.start(0).unwrap();
        let open = |play: &mut Play, text: &str| {
            play.session.as_mut().unwrap().state_mut().message = Some(Message {
                anchor: Point::default(),
                text: text.into(),
                game_dialog: true,
                gives: None,
            });
        };
        let long = ["a"; 7].join("\n");
        open(&mut play, &long);
        tap(&mut play, Action::Button(Buttons::DOWN));
        assert_eq!(play.text_scroll(), 1);
        for _ in 0..5 {
            tap(&mut play, Action::Button(Buttons::DOWN));
        }
        assert_eq!(play.text_scroll(), 2, "7 lines, 5 show");
        tap(&mut play, Action::Button(Buttons::UP));
        assert_eq!(play.text_scroll(), 1);
        open(&mut play, &format!("{long}\nb"));
        assert_eq!(play.text_scroll(), 0);
    }

    #[test]
    fn the_cursor_hides_while_an_item_is_carried() {
        let mut play = Play::new(test_game::game(), 0);
        play.start(0).unwrap();
        let ms = Duration::from_millis;
        for time in (0..5000).step_by(20) {
            play.advance_to(ms(time));
        }
        play.session.as_mut().unwrap().state_mut().world.inventory = vec![1];
        let pointer = |play: &mut Play, action, time| {
            play.pointer(PointerEvent {
                device: Device::MOUSE,
                action,
                x: 320,
                y: 20,
                time,
            });
            play.advance_to(time + TICK);
        };
        pointer(&mut play, PointerAction::PrimaryDown, ms(5010));
        assert!(!play.hides_cursor());
        pointer(&mut play, PointerAction::PrimaryUp, ms(5400));
        assert!(play.hides_cursor());
        pointer(&mut play, PointerAction::PrimaryDown, ms(5800));
        pointer(&mut play, PointerAction::PrimaryUp, ms(6200));
        assert!(!play.hides_cursor());
    }

    /// The press at 5000 ms scrolls 1 line. The BIOS tick of the press is 91, so the first
    /// repeat comes at BIOS tick 95 (5217.9 ms) and the next at 96 (5272.8 ms).
    #[test]
    fn a_held_arrow_of_the_scroll_bar_repeats_as_a_windows_scroll_bar() {
        let mut play = Play::new(test_game::game(), 0);
        play.start(0).unwrap();
        let ms = Duration::from_millis;
        for time in (0..5000).step_by(20) {
            play.advance_to(ms(time));
        }
        play.session.as_mut().unwrap().state_mut().world.inventory = vec![1; 30];
        let scroll = |play: &Play| {
            play.session
                .as_ref()
                .unwrap()
                .state()
                .controls
                .inventory_scroll
        };
        let pointer = |play: &mut Play, action, time| {
            play.pointer(PointerEvent {
                device: Device::MOUSE,
                action,
                x: 488,
                y: 230,
                time,
            });
        };
        pointer(&mut play, PointerAction::PrimaryDown, ms(5000));
        play.advance_to(ms(5210));
        assert_eq!(scroll(&play), 1);
        play.advance_to(ms(5260));
        assert_eq!(scroll(&play), 2);
        pointer(&mut play, PointerAction::PrimaryUp, ms(5300));
        for time in (5300..6000).step_by(20) {
            play.advance_to(ms(time));
        }
        assert_eq!(scroll(&play), 3);
    }

    /// As the original in QEMU: a held scroll button scrolls at each tick of the timer of
    /// the dialog, the close button closes with OK when the left button goes up on it, and
    /// Esc closes with cancel. The game gets none of these mouse messages.
    #[test]
    fn the_bubble_buttons_scroll_and_close_the_text() {
        let mut play = Play::new(test_game::game(), 0);
        play.start(0).unwrap();
        let open = |play: &mut Play| {
            play.session.as_mut().unwrap().state_mut().message = Some(Message {
                anchor: Point { x: 144, y: 48 },
                text: ["a"; 7].join("\n"),
                game_dialog: true,
                gives: None,
            });
        };
        let pointer = |play: &mut Play, action, y, time| {
            play.pointer(PointerEvent {
                device: Device::MOUSE,
                action,
                x: 240,
                y,
                time,
            });
        };
        let (scroll_down, close) = (134, 150);
        let ms = Duration::from_millis;
        open(&mut play);
        pointer(&mut play, PointerAction::PrimaryDown, scroll_down, ms(0));
        assert_eq!(play.text_view().pushed, Some(BubbleButton::ScrollDown));
        play.advance_to(ms(150));
        assert_eq!(play.text_scroll(), 1);
        pointer(&mut play, PointerAction::PrimaryUp, scroll_down, ms(160));
        assert_eq!(
            play.text_view(),
            TextView {
                scroll: 2,
                pushed: None
            }
        );
        pointer(&mut play, PointerAction::PrimaryDown, close, ms(200));
        pointer(&mut play, PointerAction::PrimaryUp, close, ms(210));
        play.advance_to(ms(210) + TICK * 2);
        assert_eq!(play.open_text(), None);
        open(&mut play);
        key(&mut play, KeyCode::Escape, Change::Down, ms(1000));
        play.advance_to(ms(1000) + TICK * 2);
        assert_eq!(play.open_text(), None);
    }

    #[test]
    fn the_world_size_stays_in_the_sizes_of_the_original_and_the_map_goes_first() {
        let mut play = Play::new(test_game::game(), 0);
        assert_eq!(play.world_size(), 2);
        play.set_world_size(0);
        assert_eq!(play.world_size(), 1);
        play.set_world_size(9);
        assert_eq!(play.world_size(), 3);
        play.start(0).unwrap();
        play.session.as_mut().unwrap().state_mut().world.inventory = vec![1, map_view::LOCATOR];
        tap(&mut play, Action::GiveMap);
        assert_eq!(play.inventory(), [map_view::LOCATOR, 1]);
    }

    /// The steps of the edge slide are script waits of one tick: each end of a wait shows
    /// a new picture, also when no tick runs after it.
    #[test]
    fn the_end_of_each_wait_changes_the_picture() {
        use da_formats::action::Action as ScriptAction;
        use da_formats::opcode::{conditions as c, instructions as i};

        let mut game = test_game::game();
        let wall = i16::try_from(test_game::WALL).unwrap();
        let instruction = |opcode, arguments: [i16; 5]| da_formats::action::Command {
            opcode,
            arguments,
            text: String::new(),
        };
        game.actions.insert(
            0,
            vec![ScriptAction {
                conditions: vec![instruction(c::ZONE_SET_UP, [0; 5])],
                instructions: vec![
                    instruction(i::PLACE_TILE, [1, 1, 1, wall, 0]),
                    instruction(i::WAIT, [2, 0, 0, 0, 0]),
                    instruction(i::REMOVE_TILE, [1, 1, 1, 0, 0]),
                    instruction(i::WAIT, [2, 0, 0, 0, 0]),
                ],
            }],
        );
        let mut play = Play::new(game, 0);
        play.start(0).unwrap();
        let wall_shown = |play: &Play| {
            let scene = play.session.as_ref().unwrap().scene(&play.game);
            scene.cells[scene.width + 1][1] == Some(test_game::WALL)
        };
        let mut shown = wall_shown(&play);
        let mut wall_changes = 0;
        for step in 0..300 {
            let changed = play.advance_to(Duration::from_millis(step * 10));
            let now = wall_shown(&play);
            if now != shown {
                assert!(changed, "the picture changed at {} ms", step * 10);
                wall_changes += 1;
            }
            shown = now;
        }
        assert_eq!(
            wall_changes, 2,
            "the wall comes, then goes at the end of the first wait"
        );
    }

    /// A MIDI file with one note from its start, on channel 13 and on channel 1 (the two
    /// arrangements of the Microsoft dual format).
    fn short_midi() -> Vec<u8> {
        let mut bytes = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk".to_vec();
        let track = [
            0, 0x9C, 0x3C, 0x64, 0, 0x90, 0x3C, 0x64, 0x60, 0x8C, 0x3C, 0, 0, 0x80, 0x3C, 0, 0,
            0xFF, 0x2F, 0,
        ];
        bytes.extend(u32::try_from(track.len()).unwrap().to_be_bytes());
        bytes.extend(track);
        bytes
    }

    fn loudest_of(audio: &mut audio::Audio, count: usize) -> f32 {
        let mut out = vec![0.0; count];
        audio.mix(&mut out);
        out.iter()
            .fold(0.0, |loudest, sample| loudest.max(sample.abs()))
    }

    /// A4: the mute silences all output and keeps the volumes; the profile keeps it.
    #[test]
    fn the_mute_silences_the_music_and_the_profile_keeps_it() {
        let mut game = test_game::game();
        game.sounds = (0..15).map(|number| format!("S{number}.MID")).collect();
        let mut play = Play::new(game.clone(), 0);
        play.add_sound_file("s14.mid", &short_midi()).unwrap();
        play.audio.game_starts();
        play.audio.world_starts();
        assert!(loudest_of(&mut play.audio.clone(), 2205) > 0.01);
        play.set_muted(true);
        assert!(loudest_of(&mut play.audio.clone(), 2205) < 1e-6);
        assert_eq!(play.volume(Volume::Overall), MAX_VOLUME);
        let mut again = Play::new(game, 0);
        again.load_profile(&play.profile_text());
        assert!(again.muted());
        play.set_muted(false);
        assert!(loudest_of(&mut play.audio.clone(), 2205) > 0.01);
    }

    #[test]
    #[cfg(feature = "bundled-soundfont")]
    fn the_synthesizer_makes_the_music_again_and_the_profile_keeps_it() {
        let mut game = test_game::game();
        game.sounds = (0..15).map(|number| format!("S{number}.MID")).collect();
        let mut play = Play::new(game.clone(), 0);
        play.add_sound_file("s14.mid", &short_midi()).unwrap();
        play.audio.game_starts();
        assert_eq!(play.synthesizer(), Synthesizer::Modern, "the default");
        play.audio.world_starts();
        let modern = loudest_of(&mut play.audio.clone(), 2205);
        assert!(modern > 0.01, "the SoundFont: {modern}");
        play.set_synthesizer(Synthesizer::Simple);
        assert_eq!(
            play.synthesizer(),
            Synthesizer::Modern,
            "only in debug mode"
        );
        play.set_debug_mode(true);
        assert_eq!(
            play.synthesizers(),
            [Synthesizer::Modern, Synthesizer::Simple]
        );
        play.set_synthesizer(Synthesizer::Windows3);
        assert_eq!(play.synthesizer(), Synthesizer::Modern, "no driver file");
        play.set_synthesizer(Synthesizer::Simple);
        play.audio.world_starts();
        let simple = loudest_of(&mut play.audio.clone(), 2205);
        assert!(
            simple > 0.01 && (modern - simple).abs() > 1e-3,
            "{modern} {simple}"
        );
        assert!(play.profile_text().contains("Synthesizer=Simple"));
        let mut again = Play::new(game, 0);
        again.load_profile(&play.profile_text());
        assert_eq!(
            again.synthesizer(),
            Synthesizer::Modern,
            "out of debug mode"
        );
        again.set_debug_mode(true);
        assert_eq!(again.synthesizer(), Synthesizer::Simple, "the saved choice");
        again.set_debug_mode(false);
        assert_eq!(again.synthesizer(), Synthesizer::Modern);
        assert!(play.add_driver_file("msadlib.drv", b"MZ").is_err());
        assert!(play.add_driver_file("sb16.vxd", b"MZ").is_err());
        assert!(play.add_driver_file("other.drv", b"MZ").is_err());
    }

    #[test]
    fn the_volumes_scale_the_sound_and_the_profile_keeps_them() {
        let mut game = test_game::game();
        game.sounds = (0..15).map(|number| format!("S{number}.MID")).collect();
        let mut play = Play::new(game.clone(), 0);
        play.add_sound_file("s14.mid", &short_midi()).unwrap();
        play.audio.game_starts();
        play.audio.world_starts();
        let full = loudest_of(&mut play.audio.clone(), 2205);
        assert!(full > 0.01, "the music sounds: {full}");
        play.set_volume(Volume::Music, 50);
        let half = loudest_of(&mut play.audio.clone(), 2205);
        assert!((half - full / 2.0).abs() < 1e-4, "{full} {half}");
        play.set_volume(Volume::Overall, 0);
        assert_eq!(loudest_of(&mut play.audio.clone(), 2205), 0.0);
        play.set_volume(Volume::Effects, 250);
        assert_eq!(play.volume(Volume::Effects), MAX_VOLUME);

        let mut again = Play::new(game, 0);
        again.load_profile(&play.profile_text());
        assert_eq!(again.volume(Volume::Overall), 0);
        assert_eq!(again.volume(Volume::Music), 50);
        assert_eq!(again.volume(Volume::Effects), MAX_VOLUME);
    }

    #[test]
    fn the_profile_keeps_the_language_choice() {
        let mut play = Play::new(test_game::game(), 0);
        assert_eq!(play.language_choice(), LanguageChoice::System);
        let changes = play.profile_changes();
        play.set_language_choice(LanguageChoice::Fixed(Language::Spanish));
        assert_eq!(play.profile_changes(), changes + 1);
        play.set_language_choice(LanguageChoice::Fixed(Language::Spanish));
        assert_eq!(play.profile_changes(), changes + 1, "no change, no write");
        let mut again = Play::new(test_game::game(), 0);
        again.load_profile(&play.profile_text());
        assert_eq!(
            again.language_choice(),
            LanguageChoice::Fixed(Language::Spanish)
        );
    }

    #[test]
    fn the_profile_keeps_a_world_size_outside_the_sizes_of_the_dialog_as_the_original() {
        let mut play = Play::new(test_game::game(), 0);
        play.load_profile("[OPTIONS]\r\nWorldSize=7\r\n");
        assert_eq!(play.world_size(), 7);
        assert!(play.profile_text().contains("WorldSize=7\r\n"));
        play.open_slider(Setting::WorldSize, Duration::ZERO);
        assert!(matches!(
            play.dialog.as_ref().map(|dialog| &dialog.kind),
            Some(DialogKind::Slider(Slider { value: 3, .. }))
        ));
        // QEMU 2026-12-09: "Aceptar" without a move writes WorldSize=7 again.
        key(&mut play, KeyCode::Enter, Change::Down, Duration::ZERO);
        assert_eq!(play.world_size(), 7);
        play.open_slider(Setting::WorldSize, Duration::ZERO);
        key(&mut play, KeyCode::ArrowRight, Change::Down, Duration::ZERO);
        key(&mut play, KeyCode::Enter, Change::Down, Duration::ZERO);
        assert_eq!(play.world_size(), 3);
    }

    #[test]
    fn a_front_end_answers_a_dialog_with_ok_or_cancel() {
        let mut play = Play::new(test_game::game(), 0);
        play.load_profile("");
        play.start(0).unwrap();
        play.open_slider(Setting::WorldSize, Duration::ZERO);
        key(&mut play, KeyCode::ArrowLeft, Change::Down, Duration::ZERO);
        play.answer_dialog(false, Duration::ZERO);
        assert!(play.dialog.is_none());
        assert_eq!(play.world_size(), WORLD_SIZE);
        play.open_slider(Setting::WorldSize, Duration::ZERO);
        key(&mut play, KeyCode::ArrowLeft, Change::Down, Duration::ZERO);
        play.answer_dialog(true, Duration::ZERO);
        assert_eq!(play.world_size(), 1);
        play.answer_dialog(true, Duration::ZERO);
        assert!(play.dialog.is_none());
    }

    #[test]
    fn the_profile_gives_the_options_and_keeps_the_other_lines() {
        let mut play = Play::new(test_game::game(), 0);
        play.load_profile(
            "[OPTIONS]\r\nPlayMusic=0\r\nMIDILoad=-1\r\nDifficulty=80\r\nGameSpeed=20\r\n\
             WorldSize=3\r\nCount=4\r\n\r\n[Recent File List]\r\nFile1=C:\\DESKTOP.DAW\r\n",
        );
        assert_eq!(play.world_size(), 3);
        assert_eq!(play.games_won(), 4);
        play.start(0).unwrap();
        let state = play.session.as_ref().unwrap().state();
        assert_eq!(state.world.difficulty(), 80);
        assert_eq!(state.tick_length(), MIN_PROFILE_TICK_LENGTH);
        assert_eq!(
            play.profile_text(),
            "[OPTIONS]\r\nPlayMusic=0\r\nMIDILoad=-1\r\nDifficulty=80\r\nGameSpeed=95\r\n\
             WorldSize=3\r\nCount=4\r\nPlaySound=1\r\n\r\n[Recent File List]\r\n\
             File1=C:\\DESKTOP.DAW\r\n"
        );
    }

    #[test]
    fn the_option_dialogs_keep_a_value_on_aceptar_only() {
        let mut play = Play::new(test_game::game(), 0);
        play.load_profile("");
        play.start(0).unwrap();
        let at = Duration::ZERO;
        let dialog = |play: &mut Play, letter: KeyCode, keys: &[KeyCode]| {
            key(play, KeyCode::ControlLeft, Change::Down, at);
            key(play, letter, Change::Down, at);
            key(play, letter, Change::Up, at);
            key(play, KeyCode::ControlLeft, Change::Up, at);
            for &code in keys {
                key(play, code, Change::Down, at);
                key(play, code, Change::Up, at);
            }
            assert!(play.dialog.is_none());
        };
        dialog(
            &mut play,
            KeyCode::KeyV,
            &[KeyCode::ArrowRight, KeyCode::Enter],
        );
        assert_eq!(play.tick_length, Duration::from_millis(139));
        dialog(&mut play, KeyCode::KeyV, &[KeyCode::End, KeyCode::Enter]);
        assert_eq!(play.tick_length, MIN_TICK_LENGTH);
        dialog(
            &mut play,
            KeyCode::KeyD,
            &[KeyCode::PageDown, KeyCode::Escape],
        );
        assert_eq!(play.difficulty, 50);
        dialog(
            &mut play,
            KeyCode::KeyD,
            &[KeyCode::PageDown, KeyCode::Enter],
        );
        assert_eq!(play.difficulty, 60);
        let state = play.session.as_ref().unwrap().state();
        assert_eq!(state.world.difficulty(), 60);
        dialog(
            &mut play,
            KeyCode::KeyO,
            &[KeyCode::PageDown, KeyCode::Enter],
        );
        assert_eq!(play.world_size(), 2, "the page of the world size is 0");
        dialog(&mut play, KeyCode::KeyO, &[KeyCode::Home, KeyCode::Enter]);
        assert_eq!(play.world_size(), 1);
        assert!(
            play.profile_text()
                .contains("Difficulty=60\r\nGameSpeed=96\r\nWorldSize=1")
        );
    }

    #[test]
    fn the_settings_screen_sets_difficulty_and_speed_within_their_ranges() {
        let mut play = Play::new(test_game::game(), 0);
        play.load_profile("");
        play.start(0).unwrap();
        play.set_difficulty(0);
        assert_eq!(play.difficulty(), da_engine::MIN_DIFFICULTY);
        play.set_difficulty(70);
        assert_eq!(
            play.session.as_ref().unwrap().state().world.difficulty(),
            70
        );
        play.set_tick_length(Duration::from_millis(500));
        assert_eq!(play.tick_length(), MAX_TICK_LENGTH);
        play.set_tick_length(Duration::from_millis(120));
        assert_eq!(
            play.session.as_ref().unwrap().state().tick_length(),
            Duration::from_millis(120)
        );
        assert!(
            play.profile_text()
                .contains("Difficulty=70\r\nGameSpeed=120\r\n")
        );
    }

    /// The Pause and Resume items of an app menu set the pause, and do not flip it.
    #[test]
    fn set_paused_sets_the_pause_and_does_not_flip_it() {
        let mut play = Play::new(test_game::game(), 0);
        play.start(0).unwrap();
        let mut time = Duration::ZERO;
        while time < Duration::from_secs(5) {
            time += Duration::from_millis(20);
            play.advance_to(time);
        }
        // After the start frames of the zone: the game cannot pause during them.
        for (paused, again) in [(true, true), (false, false)] {
            play.set_paused(paused, time);
            time += Duration::from_millis(100);
            play.advance_to(time);
            assert_eq!(play.paused(), paused);
            play.set_paused(again, time);
            time += Duration::from_millis(100);
            play.advance_to(time);
            assert_eq!(play.paused(), paused, "a second call does not flip it");
        }
    }

    #[test]
    fn the_ctrl_f8_dialog_and_an_inactive_window_pause_the_game() {
        let mut play = Play::new(test_game::game(), 0);
        play.start(0).unwrap();
        let tick = |play: &Play| play.session.as_ref().unwrap().state().tick;
        let paused = |play: &Play| play.session.as_ref().unwrap().state().controls.inactive;
        let mut time = Duration::ZERO;
        let mut wait = |play: &mut Play, ms: u64| {
            time += Duration::from_millis(ms);
            play.advance_to(time);
            time
        };
        wait(&mut play, 1000);
        let at = wait(&mut play, 0);
        key(&mut play, KeyCode::ControlLeft, Change::Down, at);
        key(&mut play, KeyCode::F8, Change::Down, at);
        let at = wait(&mut play, 100);
        assert!(paused(&play));
        assert!(
            key(&mut play, KeyCode::KeyX, Change::Down, at),
            "the dialog takes the keys"
        );
        key(&mut play, KeyCode::Enter, Change::Down, at);
        assert!(play.dialog.is_none());
        let at = wait(&mut play, 1000);
        assert!(!paused(&play));
        let before = tick(&play);
        play.set_window_active(false, at);
        wait(&mut play, 1000);
        assert!(paused(&play));
        let at = wait(&mut play, 0);
        play.set_window_active(true, at);
        wait(&mut play, 1000);
        assert!(!paused(&play));
        assert!(tick(&play) > before);
    }

    #[test]
    fn an_empty_profile_gives_the_defaults_of_the_original() {
        let mut play = Play::new(test_game::game(), 0);
        play.load_profile("");
        assert_eq!(
            play.profile_text(),
            "[OPTIONS]\r\nPlaySound=1\r\nPlayMusic=1\r\nDifficulty=50\r\nGameSpeed=140\r\n\
             WorldSize=2\r\nCount=0\r\n"
        );
        let changes = play.profile_changes();
        play.set_world_size(1);
        assert!(play.profile_changes() > changes);
    }

    #[test]
    fn the_midi_load_guard_turns_the_music_off_after_a_run_that_stopped_early() {
        let mut play = Play::new(test_game::game(), 0);
        play.load_profile("[OPTIONS]\r\nPlayMusic=1\r\nMIDILoad=1\r\n");
        assert!(play.dialog.is_none());
        assert!(play.profile_text().contains("MIDILoad=-1\r\n"));
        play.exit();
        assert!(play.profile_text().contains("MIDILoad=1\r\n"));

        let mut stopped = Play::new(test_game::game(), 0);
        stopped.load_profile("[OPTIONS]\r\nPlayMusic=1\r\nMIDILoad=-1\r\n");
        assert!(stopped.dialog.is_some(), "string 4");
        assert!(!stopped.audio.play_music);
        assert!(
            stopped
                .profile_text()
                .contains("PlayMusic=0\r\nMIDILoad=-1\r\n")
        );
        stopped.exit();
        assert!(
            stopped.profile_text().contains("MIDILoad=-1\r\n"),
            "the music is off"
        );
    }

    /// The new UI undoes the guard: the music stays on and string 4 closes. The classic
    /// view keeps it.
    #[test]
    fn the_new_ui_has_no_midi_load_guard() {
        let stopped = "[OPTIONS]\r\nPlayMusic=1\r\nMIDILoad=-1\r\n";
        let mut classic = Play::new(test_game::game(), 0);
        classic.load_profile(stopped);
        classic.set_ui_mode(UiMode::Classic);
        assert!(!classic.audio.play_music);
        assert!(classic.dialog.is_some());

        let mut modern = Play::new(test_game::game(), 0);
        modern.load_profile(stopped);
        modern.set_ui_mode(UiMode::Modern);
        assert!(modern.audio.play_music);
        assert!(modern.dialog.is_none(), "no string 4");
        assert!(modern.profile_text().contains("PlayMusic=1\r\n"));
        modern.exit();
        assert!(modern.profile_text().contains("MIDILoad=1\r\n"));
    }

    #[test]
    fn the_windows_95_music_is_kept_in_the_profile_and_has_no_midi_load_guard() {
        let mut play = Play::new(test_game::game(), 0);
        play.load_profile("[OPTIONS]\r\nPlayMusic=1\r\nMIDILoad=-1\r\n");
        play.dialog = None;
        tap(&mut play, Action::FlipToggle(Toggle::Windows95Music));
        assert!(play.audio.windows_95);
        let text = play.profile_text();
        assert!(
            text.ends_with("\r\n[Toggles]\r\nwindows-95-music=1\r\n"),
            "{text}"
        );

        let mut next = Play::new(test_game::game(), 0);
        next.load_profile(&text.replace("PlayMusic=0", "PlayMusic=1"));
        assert!(next.toggles().is_on(Toggle::Windows95Music));
        assert!(next.audio.windows_95);
        assert!(next.dialog.is_none(), "no string 4");
        assert!(next.audio.play_music);
        assert!(next.profile_text().contains("PlayMusic=1\r\n"));
        next.exit();
        assert!(next.profile_text().contains("MIDILoad=1\r\n"));
    }

    #[test]
    fn a_walk_leaves_the_start_up_image() {
        let mut play = Play::new(test_game::game(), 0);
        assert_eq!(play.status(), "start-up image");
        tap(&mut play, Action::Button(Buttons::ACTION));
        assert_eq!(play.status(), "start-up image");
        key(&mut play, KeyCode::ArrowUp, Change::Down, Duration::ZERO);
        assert!(play.status().starts_with("zone 0 "), "{}", play.status());
        assert!(play.mixer.is_active(Action::Button(Buttons::UP)));
        tap(&mut play, Action::StartupImage);
        assert_eq!(play.status(), "start-up image");
    }

    /// `parity/mkgdb6.sh`: a new game of the original keeps the direction of the hero
    /// from the game before it, also after the start-up image.
    #[test]
    fn a_new_game_keeps_the_direction_of_the_hero() {
        let mut play = Play::new(test_game::game(), 0);
        play.start(0).unwrap();
        let heading = |play: &Play| play.session.as_ref().unwrap().state().world.hero.heading;
        assert_eq!(heading(&play), Heading::NONE);
        let mut state = play.session.as_ref().unwrap().state().clone();
        state.world.hero.heading = Heading::UP_LEFT;
        play.session = Some(Session::new(state));
        play.start(0).unwrap();
        assert_eq!(heading(&play), Heading::UP_LEFT);
        tap(&mut play, Action::StartupImage);
        play.start(0).unwrap();
        assert_eq!(heading(&play), Heading::UP_LEFT);
    }

    /// `parity/hdwatch2.gdb`: with the pointer over the window, the mouse moves of a new
    /// game set the direction from the pointer; after the pointer left, the direction of
    /// the last game stays.
    #[test]
    fn a_new_game_takes_the_direction_from_the_pointer_over_the_window() {
        let mut play = Play::new(test_game::game(), 0);
        play.start(0).unwrap();
        let pointer = |play: &mut Play, action, x, y| {
            play.pointer(PointerEvent {
                device: Device::MOUSE,
                action,
                x,
                y,
                time: Duration::ZERO,
            });
        };
        let heading = |play: &Play| play.session.as_ref().unwrap().state().world.hero.heading;
        let set_heading = |play: &mut Play, heading| {
            let mut state = play.session.as_ref().unwrap().state().clone();
            state.world.hero.heading = heading;
            play.session = Some(Session::new(state));
        };
        pointer(&mut play, PointerAction::Move, 212, 212);
        set_heading(&mut play, Heading::UP_LEFT);
        play.start(0).unwrap();
        assert_eq!(heading(&play), Heading::DOWN_RIGHT);
        pointer(&mut play, PointerAction::Leave, -1, -1);
        set_heading(&mut play, Heading::UP_LEFT);
        play.start(0).unwrap();
        assert_eq!(heading(&play), Heading::UP_LEFT);
    }

    #[test]
    fn a_tap_between_two_ticks_reaches_the_next_tick() {
        let mut play = playing();
        let start = Duration::from_secs(3);
        assert!(play.advance_to(start), "a new game must be drawn");
        assert!(key(
            &mut play,
            KeyCode::ArrowUp,
            Change::Down,
            start + TICK / 4
        ));
        assert!(key(
            &mut play,
            KeyCode::ArrowUp,
            Change::Up,
            start + TICK / 2
        ));
        assert!(play.advance_to(start + TICK));
        assert!(!play.advance_to(start + TICK + TICK / 2));
    }

    #[test]
    fn keys_without_an_action_are_not_used() {
        let mut play = playing();
        assert!(!key(&mut play, KeyCode::KeyQ, Change::Down, Duration::ZERO));
        assert!(play.key(
            Device::KEYBOARD,
            None,
            Some('N'),
            Change::Down,
            Duration::ZERO
        ));
        assert_eq!(play.zone(), play.last_zone());
    }

    #[test]
    fn the_release_of_a_key_without_an_action_ends_the_walk() {
        let mut play = playing();
        let walking = |play: &Play| play.session.as_ref().unwrap().state().controls.walking;
        let ticks = |play: &mut Play, from: u32, to: u32| {
            for tick in from..=to {
                play.advance_to(TICK * tick);
            }
        };
        key(&mut play, KeyCode::ArrowLeft, Change::Down, Duration::ZERO);
        ticks(&mut play, 1, 20);
        assert!(walking(&play));
        key(&mut play, KeyCode::KeyQ, Change::Down, TICK * 20);
        ticks(&mut play, 21, 21);
        assert!(walking(&play), "a key down without an action");
        key(&mut play, KeyCode::KeyQ, Change::Up, TICK * 21);
        ticks(&mut play, 22, 23);
        assert!(!walking(&play));
    }

    #[test]
    fn two_devices_hold_a_button_until_both_let_it_go() {
        let mut play = playing();
        let pad = Device::gamepad(3);
        let south = Control::Gamepad(GamepadButton::South);
        let attack = Action::Button(Buttons::ATTACK);
        let time = Duration::ZERO;
        key(&mut play, KeyCode::Space, Change::Down, time);
        play.control(ControlEvent {
            device: pad,
            control: south,
            change: Change::Down,
            time,
        });
        key(&mut play, KeyCode::Space, Change::Up, time);
        assert!(play.mixer.is_active(attack));
        play.release_device(pad, time);
        assert!(!play.mixer.is_active(attack));
    }

    #[test]
    fn a_drop_is_reported_at_the_next_tick() {
        let mut play = playing();
        play.drop_item(9999);
        play.advance_to(Duration::ZERO);
        play.advance_to(TICK);
        assert_eq!(play.take_log(), ["cannot drop 9999  now"]);
        assert_eq!(play.take_log(), Vec::<String>::new());
        tap(&mut play, Action::DropItem(0));
        assert_eq!(play.take_log(), ["no item 1"]);
    }

    #[test]
    fn a_random_world_seed_leaves_room_for_the_next_seeds() {
        assert_eq!(random_world_seed(0), 1);
        assert_eq!(
            random_world_seed(u64::MAX),
            random_world_seed(u64::MAX % MAX_RANDOM_WORLD_SEED)
        );
        for entropy in [1, 12_345, u64::MAX, MAX_RANDOM_WORLD_SEED - 1] {
            let seed = random_world_seed(entropy);
            assert!((1..=i32::MAX / 2).contains(&seed), "{entropy}: {seed}");
        }
    }

    #[test]
    fn the_speed_stays_in_the_limits_of_the_original_and_in_the_next_game() {
        let mut play = playing();
        for _ in 0..20 {
            tap(&mut play, Action::Faster);
        }
        act(&mut play, Action::Slower, Change::Down, Duration::ZERO);
        act(&mut play, Action::Slower, Change::Down, Duration::ZERO);
        let fastest = format!("tick {} ms", (MIN_TICK_LENGTH + SPEED_STEP).as_millis());
        assert!(play.status().ends_with(&fastest), "{}", play.status());
        play.start(0).unwrap();
        assert!(play.status().ends_with(&fastest), "{}", play.status());
    }

    /// The frame row (0 standing, 1 and 2 walking) of the hero sprite that `play` shows.
    fn shown_hero_row(play: &Play) -> Option<usize> {
        let (scene, _, _) = play.shown_scene()?;
        let hero = &play.session.as_ref()?.state().world.hero;
        let tiles: Vec<Option<u16>> = (0..3)
            .map(|row| da_engine::hero_frame(&play.game, hero.pose.heading, row))
            .collect();
        scene
            .sprites
            .iter()
            .filter(|sprite| (sprite.x, sprite.y) == (hero.position.x, hero.position.y))
            .find_map(|sprite| tiles.iter().position(|&tile| tile == Some(sprite.tile)))
    }

    /// Walks with each arrow held for 4 ticks, and gives the frame row of each tick in
    /// which the hero moved one cell.
    fn rows_of_steps(play: &mut Play) -> Vec<Option<usize>> {
        let mut time = Duration::from_secs(1);
        // The entry script of the zone runs first; the hero cannot walk then.
        for _ in 0..=10 {
            play.advance_to(time);
            time += TICK;
        }
        let mut rows = Vec::new();
        for arrow in [Buttons::DOWN, Buttons::LEFT, Buttons::RIGHT, Buttons::UP] {
            act(play, Action::Button(arrow), Change::Down, time);
            for _ in 0..4 {
                time += TICK;
                play.advance_to(time);
                if play.walk_ticks > 0 {
                    rows.push(shown_hero_row(play));
                }
            }
            act(play, Action::Button(arrow), Change::Up, time);
        }
        rows
    }

    #[test]
    fn complete_animations_show_the_two_walking_frames_in_turns_in_each_step() {
        let original = rows_of_steps(&mut playing());
        assert!(
            original.contains(&Some(0)),
            "the original stands in some steps: {original:?}"
        );
        let mut play = playing();
        tap(&mut play, Action::FlipToggle(Toggle::CompleteAnimations));
        assert_eq!(play.take_log(), ["complete-animations: on"]);
        let complete = rows_of_steps(&mut play);
        assert!(
            complete.len() >= 2,
            "the hero walks in a test zone: {complete:?}"
        );
        assert!(
            complete.contains(&Some(1)) && complete.contains(&Some(2)),
            "{complete:?}"
        );
        assert!(!complete.contains(&Some(0)), "{complete:?}");
    }

    #[test]
    fn smooth_movement_draws_the_hero_between_the_two_cells_of_a_step() {
        let mut play = playing();
        tap(&mut play, Action::FlipToggle(Toggle::SmoothMovement));
        assert_eq!(play.take_log(), ["smooth-movement: on"]);
        let mut time = Duration::from_secs(1);
        // The entry script of the zone runs first; the hero cannot walk then.
        for _ in 0..=10 {
            play.advance_to(time);
            time += TICK;
        }
        // A step through a door changes the zone; the test needs a step inside a zone.
        let arrows = [Buttons::DOWN, Buttons::LEFT, Buttons::RIGHT, Buttons::UP];
        let step = arrows.into_iter().cycle().take(40).find(|&arrow| {
            let before = play.cells_now.clone();
            // The release of a key before the tick stops the walk, so it comes after it.
            act(&mut play, Action::Button(arrow), Change::Down, time);
            time += TICK;
            play.advance_to(time);
            act(&mut play, Action::Button(arrow), Change::Up, time);
            let (Some(before), Some(now)) = (before, &play.cells_now) else {
                return false;
            };
            before.zone == now.zone && before.hero != now.hero
        });
        let step = step.expect("the hero can walk in a test zone");
        let full = TILE_SIZE.cast_signed();
        let expected = |part: isize| match step {
            Buttons::UP => Shift { x: 0, y: part },
            Buttons::DOWN => Shift { x: 0, y: -part },
            Buttons::LEFT => Shift { x: part, y: 0 },
            _ => Shift { x: -part, y: 0 },
        };
        assert_eq!(play.motion.hero, expected(full), "right after the tick");
        play.advance_to(time + TICK / 4);
        // The curve starts slowly: after 1/4 of the tick, 5/32 of the step is done.
        assert_eq!(play.motion.hero, expected(27), "a quarter of a tick later");
        assert!(play.advance_to(time + TICK / 2), "the picture changes");
        assert_eq!(play.motion.hero, expected(full / 2), "half a tick later");
        play.set_toggle(Toggle::SmoothMovement, false);
        play.advance_to(time + TICK / 2);
        assert_eq!(play.motion.hero, Shift::NONE, "without the toggle");
    }
    #[test]
    fn the_frames_give_the_frame_rates() {
        let mut play = playing();
        let mut now = Duration::ZERO;
        for _ in 0..30 {
            now += Duration::from_millis(10);
            play.count_frame(now);
            play.advance_to(now);
        }
        assert!(
            play.frame_rates()
                .is_some_and(|rates| (rates.average - 100.0).abs() < 0.01)
        );
    }

    #[test]
    fn the_zone_keys_stay_in_the_zones_of_the_game() {
        let mut play = playing();
        tap(&mut play, Action::PreviousZone);
        assert_eq!(play.zone(), 0);
        tap(&mut play, Action::NextZone);
        assert_eq!(play.zone(), play.last_zone());
        assert_eq!(play.take_log(), Vec::<String>::new());
    }
}
