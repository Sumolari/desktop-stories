//! The Rust UI in a native Apple app (section 8.2 of `docs/ui-rework/rust-ui-plan.md`). The
//! work that is the same on all hosts is in `da_ui_host`; this module gives it to Swift.
//!
//! The app calls these methods in this order, all on the main thread:
//! 1. [`Game::ui_start`].
//! 2. The renderer: [`Game::ui_attach_metal_layer`] with the `CAMetalLayer` of the game
//!    view; if that fails, [`Game::ui_use_cpu`].
//! 3. [`Game::ui_set_viewport`] at the start and at each change of size, scale or safe area.
//! 4. `ui_key`, `ui_pointer`, `ui_wheel`, `ui_gamepad`, `ui_gamepad_removed` and `ui_focus`
//!    for the input, with the time of the app clock.
//! 5. [`Game::ui_frame`] once for each display frame. It runs the game ticks (do not call
//!    [`Game::frame`] too). The GPU path presents the frame itself. On the CPU path, when
//!    it gives `true`, show [`Game::ui_cpu_frame`].
//! 6. After each frame: [`Game::ui_cursor`], [`Game::ui_take_requests`] and
//!    [`Game::take_requests`].
//!
//! Positions from the app are in points; this module multiplies them by the scale of the
//! screen, as the UI works in device pixels.

use std::collections::HashMap;
use std::path::PathBuf;

use da_file_server::FileServer;
use da_formats::GameKind;
use da_frontend::AppIcon;
use da_pilot::{After, DemoOptions, Program};
use da_ui_host::UiHost;
use da_ui_host::game_folders::GameFolders;
use da_ui_host::save_folder::SaveFolder;
use da_ui_model::dialogs::{DialogId, NewWorld, ShareState};
use da_ui_model::input::{
    InputEvent, Mods, PointerButton, PointerButtons, PointerKind, PointerPhase, WheelUnit,
};
use da_ui_model::layout::{Insets, Viewport};
use da_ui_model::saves::ChosenSave;
use da_ui_model::screens::ScreenId;
use da_ui_model::screens::files::Given;
use da_ui_model::skin::Skin;
use da_ui_model::ui::{Cursor, HostRequest, Platform, Ui};
use da_ui_model::{PathCmd, PointF, Rgba};

use crate::share::{self, ShareFolders};
use crate::{Game, GameError, duration, failed};

/// The UI state, which only the thread that made it may use (the UI model and the renderer
/// are not `Send`). This is the only unsafe code of the module: see [`MainThread`].
pub(crate) type UiSlot = std::sync::Mutex<Option<MainThread<UiHost>>>;

/// The Apple system of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UiPlatform {
    MacOs,
    Ios,
    TvOs,
}

/// The kind of a pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UiPointerKind {
    Mouse,
    Touch,
    Pen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UiPointerPhase {
    Down,
    Move,
    Up,
    Cancel,
    /// The pointer left the view.
    Leave,
}

/// The shape of the pointer over the game view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UiCursor {
    Arrow,
    /// A pointing hand: something can be pressed.
    Hand,
    /// A closed hand: an item can be taken.
    Grab,
    NotAllowed,
    Hidden,
}

/// A request of the UI to the app.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum UiRequest {
    /// Show an open box for a world file that is not in the saves folder, then give the
    /// bytes to [`Game::ui_open_file`].
    OpenFile,
    /// Show the files screen, so that the player can give other game files. Comes only after
    /// [`Game::ui_set_game_files`].
    ChangeFiles,
    /// Give the save `name` to the player: the share sheet (iOS), or the Finder with the file
    /// of the saves folder selected (macOS).
    ExportSave {
        name: String,
        bytes: Vec<u8>,
    },
    /// Share files changed the game files: give them again with [`Game::ui_set_game_files`].
    GameFilesChanged,
    /// Share files: keep the game in progress, then start a new `Game` with the game files
    /// that are there now.
    RestartGame,
    /// End this game as when the app ends, make a new `Game` with the files of the game of
    /// `world`, and start it with [`Game::ui_start_chosen_world`]. Comes only after
    /// [`Game::ui_set_both_games`].
    PlayGame {
        world: UiNewWorld,
    },
    /// As [`Self::PlayGame`], but start the new `Game` with [`Game::ui_start_chosen_save`].
    PlaySave {
        save: UiChosenSave,
    },
    /// Give this link to the player with the share sheet (iOS).
    SendLink {
        link: String,
    },
    OpenUrl {
        url: String,
    },
    Fullscreen {
        on: bool,
    },
    Mute {
        on: bool,
    },
    CopyText {
        text: String,
    },
    /// Take this app icon. `name`: its name in the asset catalog, or `None` for the icon of the
    /// app itself. `png`: its picture with round corners and no margin.
    SetAppIcon {
        name: Option<String>,
        png: Vec<u8>,
    },
    /// After the question of Quit: end the program. Only on macOS (`Platform::can_quit`).
    Quit,
    /// Minimize the window. Only on macOS (`Platform::can_minimize`).
    Minimize,
}

/// A game that the app can play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UiGame {
    IndianaJones,
    YodaStories,
}

/// What the app plays by itself ([`da_pilot::Program`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum UiProgram {
    /// Worlds one after the other. `record`: the folder for their records. `options`: the
    /// arguments of [`demo_flags`] with their values.
    Demo {
        record: Option<String>,
        options: HashMap<String, String>,
    },
    /// The play of a record again.
    Replay { folder: String },
}

impl TryFrom<UiProgram> for Program {
    type Error = GameError;

    fn try_from(program: UiProgram) -> Result<Self, GameError> {
        Ok(match program {
            UiProgram::Demo { record, options } => Self::Demo {
                record: record.map(PathBuf::from),
                options: DemoOptions::read(options.iter().map(|(flag, value)| (&**flag, &**value)))
                    .map_err(failed)?,
            },
            UiProgram::Replay { folder } => Self::Replay(PathBuf::from(folder)),
        })
    }
}

/// The arguments of the program that set an option of a demo. Each needs a value.
#[must_use]
#[uniffi::export]
pub fn demo_flags() -> Vec<String> {
    DemoOptions::FLAGS.map(str::to_owned).into()
}

/// The game that the app loads first for `program`, of the `games` that have their files.
///
/// # Errors
/// When the options of the demo are wrong, their game has no files, or the plan of a record
/// cannot be read.
#[uniffi::export]
pub fn first_game_of_program(
    program: UiProgram,
    games: Vec<UiGame>,
) -> Result<Option<UiGame>, GameError> {
    let games: Vec<GameKind> = games.into_iter().map(GameKind::from).collect();
    let game = Program::try_from(program)?
        .first_game(&games)
        .map_err(failed)?;
    Ok(game.map(UiGame::from))
}

/// A new world that the player chose for the game that is not in play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct UiNewWorld {
    pub game: UiGame,
    pub size: u16,
    /// `None`: a world as the original makes it.
    pub seed: Option<i32>,
}

/// A save of the game that is not in play.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UiChosenSave {
    pub game: UiGame,
    pub name: String,
    pub modified_ms: i64,
    pub bytes: Vec<u8>,
}

/// The files that the game uses: the names of the game data, the program and the help, and the
/// counts of the sounds and the music.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UiGameFiles {
    /// The game of the needed files, also when one of them is not there.
    pub game: Option<UiGame>,
    pub data: Option<String>,
    pub program: Option<String>,
    pub sounds: u32,
    pub music: u32,
    pub help: Option<String>,
}

/// The color `0xRRGGBB` of the Rust UI in the skin of `game` (no game: the neutral skin), for
/// the screens that the app draws before a game runs.
#[must_use]
#[uniffi::export]
pub fn skin_color(game: Option<UiGame>, rgb: u32) -> u32 {
    let skin = game.map_or(Skin::Neutral, |game| Skin::of(game.into()));
    let [_, r, g, b] = rgb.to_be_bytes();
    let color = skin.color(Rgba { r, g, b, a: 255 });
    u32::from_be_bytes([0, color.r, color.g, color.b])
}

/// A filled shape of the icon of a game, in a box of 24 × 24 units.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct UiIconShape {
    pub steps: Vec<UiPathStep>,
    /// `0xRRGGBB`; `None` in an icon of one color.
    pub color: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct UiPathPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum UiPathStep {
    Move {
        to: UiPathPoint,
    },
    Line {
        to: UiPathPoint,
    },
    Curve {
        control1: UiPathPoint,
        control2: UiPathPoint,
        to: UiPathPoint,
    },
    Close,
}

/// The shapes of the icon of `game`, from the back to the front, in one color or `colored`.
#[must_use]
#[uniffi::export]
pub fn game_icon(game: UiGame, colored: bool) -> Vec<UiIconShape> {
    use da_ui_model::game_icon;
    let shapes: Vec<_> = if colored {
        let rgb = |Rgba { r, g, b, .. }: Rgba| u32::from_be_bytes([0, r, g, b]);
        let shapes = game_icon::colored(game.into()).into_iter();
        shapes
            .map(|(shape, color)| (shape, Some(rgb(color))))
            .collect()
    } else {
        let shapes = game_icon::shapes(game.into()).iter();
        shapes.map(|&shape| (shape, None)).collect()
    };
    let point = |at: PointF| UiPathPoint { x: at.x, y: at.y };
    shapes
        .into_iter()
        .map(|(shape, color)| UiIconShape {
            color,
            steps: shape
                .commands(|at| at)
                .into_iter()
                .map(|command| match command {
                    PathCmd::MoveTo(to) => UiPathStep::Move { to: point(to) },
                    PathCmd::LineTo(to) => UiPathStep::Line { to: point(to) },
                    PathCmd::CubicTo {
                        control1,
                        control2,
                        to,
                    } => UiPathStep::Curve {
                        control1: point(control1),
                        control2: point(control2),
                        to: point(to),
                    },
                    PathCmd::QuadTo { .. } => unreachable!("the icons have only cubic curves"),
                    PathCmd::Close => UiPathStep::Close,
                })
                .collect(),
        })
        .collect()
}

impl From<UiGame> for GameKind {
    fn from(game: UiGame) -> Self {
        match game {
            UiGame::IndianaJones => Self::Indy,
            UiGame::YodaStories => Self::Yoda,
        }
    }
}

/// What the files with `names` are, for a files screen and [`Game::ui_set_game_files`]. The app
/// gives only names of files that the game can read ([`crate::check_game_file`]).
#[must_use]
#[uniffi::export]
#[expect(
    clippy::needless_pass_by_value,
    reason = "UniFFI gives a list by value"
)]
pub fn given_game_files(names: Vec<String>) -> UiGameFiles {
    Given::of(&names).into()
}

impl From<Given> for UiGameFiles {
    fn from(given: Given) -> Self {
        let count = |files| u32::try_from(files).unwrap_or(u32::MAX);
        Self {
            game: given.game.map(UiGame::from),
            data: given.data,
            program: given.program,
            sounds: count(given.sounds),
            music: count(given.music),
            help: given.help,
        }
    }
}

impl From<GameKind> for UiGame {
    fn from(game: GameKind) -> Self {
        match game {
            GameKind::Indy => Self::IndianaJones,
            GameKind::Yoda => Self::YodaStories,
        }
    }
}

/// What the app does with files that the player gave ([`da_frontend::Arranged`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UiArrangedFiles {
    /// Two complete games, or empty: the player must choose one.
    pub choice: Vec<UiGameFiles>,
    /// The places of the files to keep.
    pub keep: Vec<u32>,
    /// The names of the kept files that go away.
    pub remove: Vec<String>,
    /// A file of an other game, which the app does not keep.
    pub not_used: Option<String>,
}

/// Sorts the files that the player gave: see [`da_frontend::arrange`].
#[must_use]
#[uniffi::export]
#[expect(
    clippy::needless_pass_by_value,
    reason = "UniFFI gives a list by value"
)]
pub fn arrange_game_files(
    kept: Vec<String>,
    new: Vec<String>,
    chosen: Option<UiGame>,
) -> UiArrangedFiles {
    let arranged = da_frontend::arrange(&kept, &new, chosen.map(GameKind::from));
    UiArrangedFiles {
        choice: arranged.choice.into_iter().map(UiGameFiles::from).collect(),
        keep: arranged
            .keep
            .into_iter()
            .filter_map(|index| u32::try_from(index).ok())
            .collect(),
        remove: arranged.remove,
        not_used: arranged.not_used,
    }
}

/// The game that has a file `name` as its game data, program or help.
#[must_use]
#[uniffi::export]
pub fn game_of_file(name: &str) -> Option<UiGame> {
    da_frontend::game_of_file(name).map(UiGame::from)
}

/// An item of the menu of the app: it does what its button in Options does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UiMenuCommand {
    NewGame,
    Save,
    Open,
    Help,
    About,
    Options,
    Pause,
    Resume,
}

/// A topic of the help file, for the help search of the app menu.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UiHelpTopic {
    pub index: u32,
    pub title: String,
    /// The words of the topic, with no pictures.
    pub text: String,
}

/// The size of the last frame in device pixels, and its scale on the screen.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct UiFrameSize {
    pub width: u32,
    pub height: u32,
    /// 1, or less after "Continue with smaller tiles": show the frame at this scale.
    pub scale: f64,
}

/// The last frame of the CPU back end: premultiplied RGBA, row by row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UiPixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The native hosts know their devices: unlike a web page (see
/// [`da_ui_model::ui::Ui::set_pointers`]), a touch screen with a fine pointer has one.
fn set_pointers(ui: &mut Ui, touch_screen: bool, fine_pointer: bool) {
    if touch_screen && fine_pointer {
        ui.set_keyboard_on_touch_screen();
    } else {
        ui.set_pointers(touch_screen, fine_pointer);
    }
}

#[uniffi::export]
impl Game {
    /// Starts the Rust UI for `platform`. `touch_screen` tells that the main pointer is a
    /// touch screen, and `fine_pointer` that the device has a mouse, a trackpad or a
    /// keyboard. Both together: a tablet with a keyboard, which starts with the keyboard
    /// prompts and keeps the touch layout where the desktop layout does not fit.
    /// `debug` is the debug mode of the build (a debug build of the app).
    pub fn ui_start(
        &self,
        platform: UiPlatform,
        touch_screen: bool,
        fine_pointer: bool,
        debug: bool,
    ) {
        let platform = match platform {
            UiPlatform::MacOs => Platform::MacOs,
            UiPlatform::Ios => Platform::Ios,
            UiPlatform::TvOs => Platform::TvOs,
        };
        let mut host = UiHost::new(platform, clock, debug);
        host.ui_mut().set_a11y_updates(false);
        set_pointers(host.ui_mut(), touch_screen, fine_pointer);
        host.ui_mut()
            .set_title_art(Some(da_ui_model::hud::title_logo::ART));
        let mut inner = self.lock();
        inner.play.set_debug_mode(debug);
        drop(inner);
        *self.ui_slot() = Some(MainThread::new(host));
    }

    /// Tells the pointers of the device again, as [`Game::ui_start`] does: for a mouse, a
    /// trackpad or a keyboard that connects after the start. As there, it has an effect only
    /// before the first input.
    pub fn ui_set_pointers(&self, touch_screen: bool, fine_pointer: bool) {
        self.with_ui(|host, _| set_pointers(host.ui_mut(), touch_screen, fine_pointer));
    }

    /// Tells the languages of the system for the app, most preferred first (BCP 47 tags):
    /// the UI uses the first that it has while the player chose the language of the system.
    /// The app gives them at the start and when they change.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "UniFFI gives sequences as owned vectors"
    )]
    pub fn ui_set_system_languages(&self, tags: Vec<String>) {
        self.with_ui(|host, _| host.ui_mut().set_system_languages(&tags));
    }

    /// The files that the game uses, for Options. An app where the player cannot give files does
    /// not call it.
    pub fn ui_set_game_files(&self, files: UiGameFiles) {
        self.with_ui(|host, _| {
            host.ui_mut().set_game_files(Given {
                game: files.game.map(GameKind::from),
                data: files.data,
                program: files.program,
                sounds: files.sounds as usize,
                music: files.music as usize,
                help: files.help,
            });
        });
    }

    /// The folders of the saves, of their thumbnails and of the game files, and the time zone
    /// of the device (minutes east of UTC). Call it after [`Game::ui_start`] and before
    /// the first frame: the save picker lists this folder, and Share files (tvOS) shares
    /// the three folders.
    ///
    /// # Errors
    /// When a folder cannot be made.
    pub fn ui_set_save_folders(
        &self,
        folders: ShareFolders,
        utc_offset_minutes: i32,
    ) -> Result<(), GameError> {
        let folder = SaveFolder::new(
            PathBuf::from(&folders.saves),
            PathBuf::from(&folders.thumbnails),
        )
        .map_err(failed)?;
        self.with_ui(|host, inner| {
            host.set_save_folder(folder, utc_offset_minutes);
            host.set_game_folders(GameFolders::new(PathBuf::from(&folders.game)));
            inner.share_folders = Some(folders);
        });
        Ok(())
    }

    /// Starts the game, with an autosave from now on: with `goes_on`, the newest autosave of
    /// this game goes on; else, or with none, a new world starts, as in the original. Call it
    /// after [`Game::ui_set_save_folders`], in place of [`Game::start_world`].
    pub fn ui_start_game(&self, goes_on: bool, time_ms: f64) {
        self.with_ui(|host, inner| {
            host.start_game(&mut inner.play, goes_on, duration(time_ms));
        });
    }

    /// Starts a demo or a replay in place of a game of the player. The game must have the
    /// default options, and no save folder. At the end of a world, the demo can ask for the
    /// other game ([`UiRequest::PlayGame`]): the app then loads it and starts the program
    /// again. A replay asks to quit at its end.
    ///
    /// # Errors
    /// When the options of the demo are wrong, or the files of the record cannot be read or
    /// written.
    pub fn ui_start_program(
        &self,
        program: UiProgram,
        games: Vec<UiGame>,
        time_ms: f64,
    ) -> Result<(), GameError> {
        let games = games.into_iter().map(GameKind::from).collect();
        let program = Program::try_from(program)?;
        let mut inner = self.lock();
        let show = program.start(&mut inner.play, games, duration(time_ms));
        inner.show = Some(show.map_err(failed)?);
        Ok(())
    }

    /// Starts the world of a [`UiRequest::PlayGame`], with an autosave from now on, in place of
    /// [`Game::ui_start_game`].
    pub fn ui_start_chosen_world(&self, world: UiNewWorld, time_ms: f64) {
        let world = NewWorld {
            game: world.game.into(),
            size: world.size,
            seed: world.seed,
        };
        self.with_ui(|host, inner| {
            host.start_chosen_world(&mut inner.play, world, duration(time_ms));
        });
    }

    /// Opens the save of a [`UiRequest::PlaySave`], with an autosave from now on, in place of
    /// [`Game::ui_start_game`].
    pub fn ui_start_chosen_save(&self, save: UiChosenSave, time_ms: f64) {
        let save = ChosenSave {
            game: save.game.into(),
            name: save.name,
            modified_ms: save.modified_ms,
            bytes: save.bytes,
        };
        self.with_ui(|host, inner| {
            host.start_chosen_save(&mut inner.play, save, duration(time_ms));
        });
    }

    /// Whether the files of both games are there: New game then lets the player pick one.
    pub fn ui_set_both_games(&self, on: bool) {
        self.with_ui(|host, _| host.ui_mut().set_both_games(on));
    }

    /// Writes the autosave now, and waits for the writes of the saves: before the program
    /// ends, or when the system can stop it.
    pub fn ui_leave(&self, time_ms: f64) {
        self.with_ui(|host, inner| host.leave(&mut inner.play, duration(time_ms)));
    }

    /// Draws with the GPU on `layer`, the address of the `CAMetalLayer` of the game view
    /// (`Unmanaged.passUnretained(layer).toOpaque()`), at `width × height` device pixels.
    /// Call it on the main thread, before the first frame. Gives the adapter and the back
    /// end, for the debug panel.
    ///
    /// # Errors
    /// No UI, no adapter or device, or no surface on the layer: use [`Game::ui_use_cpu`].
    pub fn ui_attach_metal_layer(
        &self,
        layer: u64,
        width: u32,
        height: u32,
    ) -> Result<String, GameError> {
        let mut slot = self.ui_slot();
        let host = slot
            .as_mut()
            .and_then(MainThread::get_mut)
            .ok_or_else(|| failed("the UI has not started on this thread"))?;
        let (renderer, output, choice) = metal::connect(layer, width, height)?;
        let choice = choice.to_string();
        host.use_gpu(&self.lock().play, renderer, output, choice.clone());
        Ok(choice)
    }

    /// Draws also on the `CAMetalLayer` of an external display, at `width × height` device
    /// pixels: a copy of the game for the play by touch, and the full UI while a gamepad
    /// plays. Call it on the main thread, as [`Game::ui_attach_metal_layer`].
    ///
    /// # Errors
    /// No UI, no GPU, or no surface on the layer.
    pub fn ui_attach_external(&self, layer: u64, width: u32, height: u32) -> Result<(), GameError> {
        let mut slot = self.ui_slot();
        let host = slot
            .as_mut()
            .and_then(MainThread::get_mut)
            .ok_or_else(|| failed("the UI has not started on this thread"))?;
        let (renderer, output, _) = metal::connect(layer, width, height)?;
        if host.attach_external(&self.lock().play, renderer, output, (width, height)) {
            Ok(())
        } else {
            Err(failed("the CPU draws the UI"))
        }
    }

    /// The new size of the external display in device pixels.
    pub fn ui_resize_external(&self, width: u32, height: u32) {
        self.with_ui(|host, _| host.resize_external((width, height)));
    }

    /// The external display is gone. Gives whether it had the full UI.
    pub fn ui_detach_external(&self) -> bool {
        self.with_ui(|host, _| host.detach_external())
            .unwrap_or(false)
    }

    /// The external display has the full UI: a gamepad plays.
    pub fn ui_on_external_display(&self) -> bool {
        self.with_ui(|host, _| host.ui().is_on_external_display())
            .unwrap_or(false)
    }

    /// Draws with the CPU back end; show [`Game::ui_cpu_frame`]. `reason` goes to the debug
    /// panel.
    pub fn ui_use_cpu(&self, reason: &str) {
        let mut slot = self.ui_slot();
        if let Some(host) = slot.as_mut().and_then(MainThread::get_mut) {
            host.use_cpu(&self.lock().play, reason);
        }
    }

    /// The size of the game view in points, the device pixels for each point, the
    /// safe-area insets in points, and whether the current input is touch.
    #[expect(
        clippy::too_many_arguments,
        reason = "UniFFI gives plain numbers; a record would be one more type for Swift"
    )]
    pub fn ui_set_viewport(
        &self,
        width: f64,
        height: f64,
        scale: f64,
        top: f64,
        right: f64,
        bottom: f64,
        left: f64,
        touch: bool,
    ) {
        self.with_ui(|host, _| {
            let mut viewport = Viewport::new(width, height, scale);
            viewport.safe_area = Insets {
                top,
                right,
                bottom,
                left,
            };
            viewport.touch = touch;
            host.set_viewport(viewport);
        });
    }

    /// A key event: W3C `code` and `key`, down or up, repeat, and the modifier keys.
    #[expect(
        clippy::too_many_arguments,
        clippy::fn_params_excessive_bools,
        reason = "the fields of a key event"
    )]
    pub fn ui_key(
        &self,
        code: &str,
        key: &str,
        down: bool,
        repeat: bool,
        shift: bool,
        ctrl: bool,
        alt: bool,
        meta: bool,
        time_ms: f64,
    ) {
        let event = InputEvent::Key {
            code: code.to_owned(),
            key: key.to_owned(),
            down,
            repeat,
            mods: Mods {
                shift,
                ctrl,
                alt,
                meta,
            },
        };
        self.ui_event(event, time_ms);
    }

    /// A pointer event at (`x`, `y`) in points of the game view. `button` is the button
    /// that changed (W3C order: 0 main, 1 middle, 2 secondary); `buttons` is the mask of
    /// the buttons that are down (1 main, 2 secondary, 4 middle).
    #[expect(clippy::too_many_arguments, reason = "the fields of a pointer event")]
    pub fn ui_pointer(
        &self,
        id: u64,
        kind: UiPointerKind,
        phase: UiPointerPhase,
        x: f64,
        y: f64,
        button: u8,
        buttons: u8,
        time_ms: f64,
    ) {
        let Some((x, y)) = self.with_ui(|host, _| (host.device(x), host.device(y))) else {
            return;
        };
        let event = InputEvent::Pointer {
            id,
            kind: match kind {
                UiPointerKind::Mouse => PointerKind::Mouse,
                UiPointerKind::Touch => PointerKind::Touch,
                UiPointerKind::Pen => PointerKind::Pen,
            },
            phase: match phase {
                UiPointerPhase::Down => PointerPhase::Down,
                UiPointerPhase::Move => PointerPhase::Move,
                UiPointerPhase::Up => PointerPhase::Up,
                UiPointerPhase::Cancel => PointerPhase::Cancel,
                UiPointerPhase::Leave => PointerPhase::Leave,
            },
            x,
            y,
            button: match button {
                0 => PointerButton::Primary,
                1 => PointerButton::Middle,
                2 => PointerButton::Secondary,
                other => PointerButton::Other(other),
            },
            buttons: PointerButtons {
                primary: buttons & 1 != 0,
                secondary: buttons & 2 != 0,
                middle: buttons & 4 != 0,
            },
        };
        self.ui_event(event, time_ms);
    }

    /// A scroll at (`x`, `y`) in points. With `lines`, `dx` and `dy` are lines (a mouse
    /// wheel); else points (a trackpad).
    pub fn ui_wheel(&self, x: f64, y: f64, dx: f64, dy: f64, lines: bool, time_ms: f64) {
        let Some(event) = self.with_ui(|host, _| {
            #[expect(clippy::cast_possible_truncation, reason = "wheel lines fit in f32")]
            let (dx, dy, unit) = if lines {
                (dx as f32, dy as f32, WheelUnit::Lines)
            } else {
                (host.device(dx), host.device(dy), WheelUnit::Pixels)
            };
            InputEvent::Wheel {
                x: host.device(x),
                y: host.device(y),
                dx,
                dy,
                unit,
            }
        }) else {
            return;
        };
        self.ui_event(event, time_ms);
    }

    /// A poll of a gamepad in the W3C standard mapping: its number, its name (it gives the
    /// button symbols), the button values (0 to 1) and the axes (-1 to 1).
    pub fn ui_gamepad(
        &self,
        index: u32,
        id: String,
        buttons: Vec<f32>,
        axes: Vec<f32>,
        time_ms: f64,
    ) {
        let event = InputEvent::Gamepad {
            index,
            id,
            buttons,
            axes,
        };
        self.ui_event(event, time_ms);
    }

    pub fn ui_gamepad_removed(&self, index: u32, time_ms: f64) {
        self.ui_event(InputEvent::GamepadRemoved { index }, time_ms);
    }

    /// The app got (`active`) or lost the focus.
    pub fn ui_focus(&self, active: bool, time_ms: f64) {
        self.ui_event(InputEvent::Focus { active }, time_ms);
    }

    /// An item of the menu of the app.
    pub fn ui_menu(&self, command: UiMenuCommand, time_ms: f64) {
        use da_ui_model::dialogs::DialogId;
        self.with_ui(|host, inner| {
            if !inner.takes_input() {
                return;
            }
            let (play, time) = (&mut inner.play, duration(time_ms));
            match command {
                UiMenuCommand::NewGame => host.open_dialog(play, DialogId::NewGame, time),
                UiMenuCommand::Save => host.open_dialog(play, DialogId::SaveGame, time),
                UiMenuCommand::Open => host.open_dialog(play, DialogId::OpenGame, time),
                UiMenuCommand::Help => host.open_dialog(play, DialogId::Help, time),
                UiMenuCommand::About => host.open_dialog(play, DialogId::About, time),
                UiMenuCommand::Options => host.open_options(play, time),
                UiMenuCommand::Pause => play.set_paused(true, time),
                UiMenuCommand::Resume => play.set_paused(false, time),
            }
        });
    }

    /// The topics of the help file, with their text. Empty with no help file.
    pub fn ui_help_topics(&self) -> Vec<UiHelpTopic> {
        use da_formats::help::Span;
        let inner = self.lock();
        let Some(help) = inner.play.help_file() else {
            return Vec::new();
        };
        help.topics
            .iter()
            .enumerate()
            .map(|(index, topic)| {
                let text = topic
                    .paragraphs
                    .iter()
                    .map(|paragraph| {
                        paragraph
                            .iter()
                            .map(|span| match span {
                                Span::Text(text) | Span::Link { text, .. } => text.as_str(),
                                Span::LineBreak | Span::Tab => " ",
                                Span::Picture(_) => "",
                            })
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                UiHelpTopic {
                    index: u32::try_from(index).unwrap_or(u32::MAX),
                    title: topic.title.clone(),
                    text,
                }
            })
            .collect()
    }

    /// Opens the help on the topic `index` of [`Self::ui_help_topics`].
    pub fn ui_help_topic(&self, index: u32, time_ms: f64) {
        self.with_ui(|host, inner| {
            if !inner.takes_input() {
                return;
            }
            let topic = usize::try_from(index).unwrap_or(usize::MAX);
            host.open_help_topic(&mut inner.play, topic, duration(time_ms));
        });
    }

    /// The game is paused (for the Pause and Resume items of the menu).
    pub fn ui_paused(&self) -> bool {
        self.lock().play.paused()
    }

    /// Runs the UI and the game to `time_ms` and draws the frame if it changed. Gives whether
    /// there are new pixels: on the CPU path, show [`Game::ui_cpu_frame`] then.
    ///
    /// # Panics
    /// The play test stops the app when it cannot write its files: the supervisor then
    /// tells the error.
    pub fn ui_frame(&self, time_ms: f64) -> bool {
        self.with_ui(|host, inner| {
            if let Some(bench) = &mut inner.bench {
                inner.play.autoplay(bench, duration(time_ms));
            }
            #[cfg(feature = "playtest")]
            if let Some(pilot) = &mut inner.pilot {
                let frame = pilot.frame(host, &mut inner.play, duration(time_ms));
                return frame.expect("the files of the play test can be written");
            }
            if let Some(show) = &mut inner.show {
                let changed = show.frame(host, &mut inner.play, duration(time_ms));
                inner.ui_requests.extend(show.after().map(after_program));
                return changed;
            }
            follow_share(host, inner);
            host.frame(&mut inner.play, duration(time_ms))
        })
        .unwrap_or(false)
    }

    /// The size and the scale of the last frame.
    pub fn ui_frame_size(&self) -> UiFrameSize {
        self.with_ui(|host, _| {
            let (width, height) = host.size();
            UiFrameSize {
                width,
                height,
                scale: host.scale(),
            }
        })
        .unwrap_or(UiFrameSize {
            width: 0,
            height: 0,
            scale: 1.0,
        })
    }

    /// The last frame of the CPU back end, or `None` on the GPU path.
    pub fn ui_cpu_frame(&self) -> Option<UiPixels> {
        self.with_ui(|host, _| {
            host.cpu_frame().map(|frame| UiPixels {
                width: frame.width(),
                height: frame.height(),
                rgba: frame.data().to_vec(),
            })
        })
        .flatten()
    }

    /// The pixels of the last frame of either back end (it waits for the GPU), for a debug
    /// picture: the terminal of the development Mac cannot take screenshots.
    pub fn ui_snapshot(&self) -> Option<UiPixels> {
        self.with_ui(|host, _| {
            host.frame_pixels().map(|(width, height, rgba)| UiPixels {
                width,
                height,
                rgba,
            })
        })
        .flatten()
    }

    /// The color around the game, as `0xRRGGBB`.
    pub fn ui_page_color(&self) -> u32 {
        self.with_ui(|host, _| {
            let color = host.ui().page_color();
            u32::from(color.r) << 16 | u32::from(color.g) << 8 | u32::from(color.b)
        })
        .unwrap_or(0)
    }

    pub fn ui_cursor(&self) -> UiCursor {
        match self.with_ui(|host, _| host.cursor()) {
            Some(Cursor::Hand) => UiCursor::Hand,
            Some(Cursor::Grab) => UiCursor::Grab,
            Some(Cursor::NotAllowed) => UiCursor::NotAllowed,
            Some(Cursor::Hidden) => UiCursor::Hidden,
            Some(Cursor::Arrow) | None => UiCursor::Arrow,
        }
    }

    /// The requests of the UI to the app since the last call.
    pub fn ui_take_requests(&self) -> Vec<UiRequest> {
        self.with_ui(|host, inner| {
            let mut out = std::mem::take(&mut inner.ui_requests);
            for request in host.take_requests() {
                if let HostRequest::ShareFiles(on) = request {
                    share_files(host, inner, on);
                } else {
                    out.extend(self::request(request));
                }
            }
            out
        })
        .unwrap_or_default()
    }

    /// The server of Share files runs: the screen must stay on.
    pub fn ui_shares_files(&self) -> bool {
        self.with_ui(|_, inner| inner.share.is_some())
            .unwrap_or_default()
    }

    /// The app goes to the background, or comes back. In the background the system stops the
    /// server, and can take its socket: Share files then starts a new one.
    pub(crate) fn share_in_background(&self, background: bool) {
        self.with_ui(|host, inner| {
            let shown = ScreenId::Dialog(DialogId::ShareFiles);
            if host.ui().screens().contains(&shown) {
                host.ui_mut().set_share_state(ShareState::Starting);
                share_files(host, inner, !background);
            }
        });
    }

    /// The bytes of the world file that the player chose after [`UiRequest::OpenFile`].
    pub fn ui_open_file(&self, bytes: &[u8], time_ms: f64) {
        self.with_ui(|host, inner| {
            host.open_file(&mut inner.play, bytes, duration(time_ms));
        });
    }

    /// The text of a paste: the seed field of New game takes its digits.
    pub fn ui_text_entered(&self, text: &str) {
        self.with_ui(|host, _| host.text_entered(text));
    }

    /// The back end that draws, for the debug panel.
    pub fn ui_renderer(&self) -> String {
        self.with_ui(|host, _| host.renderer_choice().to_owned())
            .unwrap_or_default()
    }

    /// The time in ms of each part of the last frame (ui, fog, upload, draw, present), then
    /// of its warm-up (a part of draw), its wait for a drawable (a part of present) and, with
    /// [`Self::ui_measure_gpu`], its GPU time.
    pub fn ui_last_frame(&self) -> Vec<f64> {
        self.with_ui(|host, _| {
            let mut parts = host.last_frame_parts().to_vec();
            parts.push(host.last_frame_warm());
            parts.push(host.last_frame_wait());
            parts.push(host.last_frame_gpu());
            parts
        })
        .unwrap_or_default()
    }

    /// Debug tool: wait for the GPU after each draw and measure its time, or with `passes`
    /// the time of each pass (`da_ui_host::UiHost::set_measure_gpu`).
    pub fn ui_measure_gpu(&self, on: bool, passes: bool) {
        self.with_ui(|host, _| host.set_measure_gpu(on, passes));
    }

    /// With [`Self::ui_measure_gpu`]: the passes of the last draw and the GPU ms of each.
    pub fn ui_last_passes(&self) -> String {
        self.with_ui(|host, _| host.last_passes().to_owned())
            .unwrap_or_default()
    }

    /// The mean time in ms of each part of a frame since the last call; starts a new count.
    pub fn ui_timing(&self) -> String {
        self.with_ui(|host, _| host.take_timing().summary())
            .unwrap_or_default()
    }
}

impl Game {
    fn ui_slot(&self) -> std::sync::MutexGuard<'_, Option<MainThread<UiHost>>> {
        self.ui
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Runs `work` with the UI and the game; `None` before [`Game::ui_start`] or on another
    /// thread. The UI lock comes first, then the game lock, always in this order.
    fn with_ui<T>(&self, work: impl FnOnce(&mut UiHost, &mut crate::Inner) -> T) -> Option<T> {
        let mut slot = self.ui_slot();
        let host = slot.as_mut().and_then(MainThread::get_mut)?;
        let mut inner = self.lock();
        let out = work(host, &mut inner);
        for line in host.take_log() {
            inner.log.push(line);
        }
        Some(out)
    }

    fn ui_event(&self, event: InputEvent, time_ms: f64) {
        self.with_ui(|host, inner| {
            if !inner.takes_input() {
                return;
            }
            host.event(&mut inner.play, event, duration(time_ms));
        });
    }
}

fn after_program(after: After) -> UiRequest {
    match after {
        // The demo chooses the size and the seed.
        After::Game(game) => UiRequest::PlayGame {
            world: UiNewWorld {
                game: game.into(),
                size: *da_frontend::WORLD_SIZES.start(),
                seed: None,
            },
        },
        After::End => UiRequest::Quit,
    }
}

/// Starts or stops the server of Share files, and tells the UI its state.
fn share_files(host: &mut UiHost, inner: &mut crate::Inner, on: bool) {
    stop_sharing(inner);
    if !on {
        return;
    }
    let playing = Some(inner.play.game_kind());
    let Some(folders) = &inner.share_folders else {
        host.ui_mut()
            .set_share_state(ShareState::Failed("no folders".to_owned()));
        return;
    };
    let state = match FileServer::start(
        folders.folders(playing),
        share::page(playing, share::ShareDevice::HERE),
    ) {
        Ok(server) => {
            let state = ShareState::Running {
                url: server.url().to_owned(),
                code: server.code().to_owned(),
            };
            inner.share = Some(server);
            state
        }
        Err(error) => ShareState::Failed(share::start_error(&error)),
    };
    host.ui_mut().set_share_state(state);
}

/// The end of the server waits for a request in progress: a thread does that.
fn stop_sharing(inner: &mut crate::Inner) {
    if let Some(server) = inner.share.take() {
        std::thread::spawn(move || drop(server));
    }
}

/// What Share files changed: the saves go to the picker again; the app reads the game
/// files again.
fn follow_share(host: &mut UiHost, inner: &mut crate::Inner) {
    let Some(server) = &inner.share else {
        return;
    };
    let changes = server.take_changes();
    if changes.saves {
        host.reload_saves();
    }
    if changes.game_files {
        inner.ui_requests.push(UiRequest::GameFilesChanged);
    }
}

fn request(request: HostRequest) -> Option<UiRequest> {
    Some(match request {
        HostRequest::UploadGamePicture
        | HostRequest::UploadTiles
        | HostRequest::UploadPicture(_)
        // The web page loads the SoundFont; the app has it in the program.
        | HostRequest::RetrySoundFont
        // `UiHost` serves the saves with the folder of `Game::ui_set_save_folders`;
        // `ui_take_requests` serves Share files.
        | HostRequest::ListSaves
        | HostRequest::WriteSave { .. }
        | HostRequest::KeepGame { .. }
        | HostRequest::DeleteSave { .. }
        | HostRequest::CacheSavePicture { .. }
        | HostRequest::UploadSavePicture(_)
        | HostRequest::UploadIcon(_)
        | HostRequest::ReadOtherSaves
        | HostRequest::ShareFiles(_) => return None,
        HostRequest::OpenFile => UiRequest::OpenFile,
        HostRequest::ChangeFiles => UiRequest::ChangeFiles,
        HostRequest::RestartGame => UiRequest::RestartGame,
        HostRequest::PlayGame(world) => UiRequest::PlayGame {
            world: UiNewWorld {
                game: world.game.into(),
                size: world.size,
                seed: world.seed,
            },
        },
        HostRequest::SendLink(link) => UiRequest::SendLink { link },
        HostRequest::PlaySave(save) => UiRequest::PlaySave {
            save: UiChosenSave {
                game: save.game.into(),
                name: save.name,
                modified_ms: save.modified_ms,
                bytes: save.bytes,
            },
        },
        HostRequest::ExportSave { name, bytes } => UiRequest::ExportSave { name, bytes },
        HostRequest::OpenUrl(url) => UiRequest::OpenUrl { url },
        HostRequest::Fullscreen(on) => UiRequest::Fullscreen { on },
        HostRequest::Mute(on) => UiRequest::Mute { on },
        HostRequest::CopyText(text) => UiRequest::CopyText { text },
        HostRequest::SetAppIcon(icon) => UiRequest::SetAppIcon {
            name: (icon != AppIcon::default()).then(|| icon.name().to_owned()),
            png: icon.png().to_vec(),
        },
        HostRequest::Quit => UiRequest::Quit,
        HostRequest::Minimize => UiRequest::Minimize,
    })
}

/// A clock in ms for the timing of the frames.
fn clock() -> f64 {
    use std::sync::OnceLock;
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

/// A value that only the thread that made it may use or drop.
///
/// The value is never touched on another thread: [`Self::get_mut`] gives `None` there, and
/// a drop there leaks the value. So the value can move to another thread inside the
/// wrapper (for example in the `Game` that Swift keeps), and the wrapper is `Send` even when
/// the value is not.
pub(crate) struct MainThread<T> {
    owner: std::thread::ThreadId,
    value: Option<T>,
}

impl<T> MainThread<T> {
    fn new(value: T) -> Self {
        Self {
            owner: std::thread::current().id(),
            value: Some(value),
        }
    }

    fn get_mut(&mut self) -> Option<&mut T> {
        if std::thread::current().id() == self.owner {
            self.value.as_mut()
        } else {
            None
        }
    }
}

impl<T> Drop for MainThread<T> {
    fn drop(&mut self) {
        if std::thread::current().id() != self.owner {
            std::mem::forget(self.value.take());
        }
    }
}

// SAFETY: the value is used and dropped only on the thread that made it (see the type).
#[allow(unsafe_code, reason = "the one unsafe item of the UI module")]
unsafe impl<T> Send for MainThread<T> {}

/// The `wgpu` surface on the `CAMetalLayer` of the app.
/// Opens the GPU device on a thread for the first [`Game::ui_attach_metal_layer`].
pub(crate) fn prefetch_gpu() {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos"))]
    metal::prefetch();
}

mod metal {
    use da_ui_rendering::GpuRenderer;
    use da_ui_rendering::gpu::surface::SurfaceOutput;
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos"))]
    use da_ui_rendering::gpu::surface::connect as connect_surface;
    use da_ui_rendering::select::Choice;

    use crate::{GameError, failed};

    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos"))]
    type Prepared =
        std::thread::JoinHandle<Option<(wgpu::Instance, da_ui_rendering::gpu::surface::OpenGpu)>>;

    /// The device that [`prefetch`] opens; the first [`connect`] takes it.
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos"))]
    static PREPARED: std::sync::Mutex<Option<Prepared>> = std::sync::Mutex::new(None);

    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos"))]
    pub(super) fn prefetch() {
        let mut prepared = PREPARED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if prepared.is_none() {
            *prepared = std::thread::Builder::new()
                .name("gpu".into())
                .spawn(|| {
                    let instance = instance();
                    let gpu =
                        pollster::block_on(da_ui_rendering::gpu::surface::open(&instance, None))
                            .ok()?;
                    Some((instance, gpu))
                })
                .ok();
        }
    }

    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos"))]
    pub(super) fn connect(
        layer: u64,
        width: u32,
        height: u32,
    ) -> Result<(GpuRenderer, SurfaceOutput, Choice), GameError> {
        let layer = std::ptr::with_exposed_provenance_mut::<std::ffi::c_void>(
            usize::try_from(layer).map_err(failed)?,
        );
        if layer.is_null() {
            return Err(failed("no layer"));
        }
        let surface_of = |instance: &wgpu::Instance| {
            // SAFETY: Swift gives the address of the `CAMetalLayer` of its game view on the
            // main thread, and keeps the view (and so the layer) while the game draws. wgpu
            // checks the class of the layer and keeps its own reference to it.
            #[allow(unsafe_code, reason = "wgpu has no safe target for a CAMetalLayer")]
            unsafe {
                instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer))
            }
            .map_err(failed)
        };
        let prepared = PREPARED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .and_then(|thread| thread.join().ok().flatten());
        if let Some((instance, gpu)) = prepared {
            let surface = surface_of(&instance)?;
            if gpu.supports(&surface)
                && let Ok(connected) = gpu.connect(surface, width, height)
            {
                return Ok(connected);
            }
        }
        let instance = instance();
        let surface = surface_of(&instance)?;
        pollster::block_on(connect_surface(&instance, surface, width, height))
            .map_err(|reason| failed(format!("{reason:?}")))
    }

    /// A Metal instance. The probe of indirect command buffers that wgpu-hal 31 runs when it
    /// opens a device is off in our copy (vendor/wgpu.patch). The Metal of the iOS and
    /// tvOS simulators stopped the app at the probe.
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos"))]
    fn instance() -> wgpu::Instance {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::METAL;
        wgpu::Instance::new(descriptor)
    }

    /// Other systems (the tests on Linux): no Metal.
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "tvos")))]
    pub(super) fn connect(
        _layer: u64,
        _width: u32,
        _height: u32,
    ) -> Result<(GpuRenderer, SurfaceOutput, Choice), GameError> {
        Err(failed("Metal is only on Apple systems"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> std::sync::Arc<Game> {
        std::sync::Arc::new(Game::with_play(da_frontend::Play::new(
            da_engine::test_game::game(),
            0,
        )))
    }

    #[test]
    fn the_cpu_back_end_draws_a_frame_of_the_view_in_device_pixels() {
        let game = game();
        game.ui_start(UiPlatform::MacOs, false, true, false);
        game.ui_use_cpu("test");
        game.ui_set_viewport(800.0, 500.0, 2.0, 0.0, 0.0, 0.0, 0.0, false);
        assert!(game.ui_frame(16.0), "the first frame has pixels");
        let size = game.ui_frame_size();
        assert_eq!((size.width, size.height), (1600, 1000));
        let frame = game.ui_cpu_frame().expect("a CPU frame");
        assert_eq!((frame.width, frame.height), (1600, 1000));
        assert_eq!(frame.rgba.len(), 1600 * 1000 * 4);
        assert!(game.ui_renderer().starts_with("CPU"));
    }

    #[test]
    fn another_thread_cannot_use_the_ui() {
        let game = game();
        game.ui_start(UiPlatform::MacOs, false, true, false);
        game.ui_use_cpu("test");
        game.ui_set_viewport(800.0, 500.0, 1.0, 0.0, 0.0, 0.0, 0.0, false);
        let other = std::sync::Arc::clone(&game);
        let drawn = std::thread::spawn(move || other.ui_frame(16.0))
            .join()
            .expect("the thread ends");
        assert!(!drawn, "the other thread gets no UI");
        assert!(game.ui_frame(16.0), "the main thread still draws");
        // A drop on another thread leaks the UI and does not touch it.
        std::thread::spawn(move || drop(game))
            .join()
            .expect("the thread ends");
    }

    /// A game in zone 0 with the UI on `platform` and the CPU back end, after a frame.
    fn started(platform: UiPlatform) -> std::sync::Arc<Game> {
        let game = game();
        game.start(0).expect("zone 0");
        game.ui_start(platform, false, true, false);
        game.ui_use_cpu("test");
        game.ui_set_viewport(1440.0, 900.0, 1.0, 0.0, 0.0, 0.0, 0.0, false);
        // The game runs: a new game does not pause in its first moments.
        for step in 0..=250 {
            game.ui_frame(f64::from(step) * 20.0);
        }
        game
    }

    /// The center, in points, of the node with the accessibility name `name`.
    fn center_of(game: &Game, name: &str) -> (f64, f64) {
        let bounds = game
            .with_ui(|host, _| {
                let full = host.a11y_full().expect("a tree");
                full.update
                    .nodes
                    .iter()
                    .find(|(_, node)| node.label() == Some(name))
                    .and_then(|(_, node)| node.bounds())
            })
            .flatten()
            .unwrap_or_else(|| panic!("no node {name}"));
        (
            f64::midpoint(bounds.x0, bounds.x1),
            f64::midpoint(bounds.y0, bounds.y1),
        )
    }

    fn screens(game: &Game) -> Vec<da_ui_model::screens::ScreenId> {
        game.with_ui(|host, _| host.ui().screens().to_vec())
            .expect("the UI")
    }

    fn press_key(game: &Game, code: &str, time: f64) {
        for down in [true, false] {
            game.ui_key(code, "", down, false, false, false, false, false, time);
        }
    }

    #[test]
    fn before_the_start_the_ui_calls_do_nothing() {
        let game = game();
        game.ui_use_cpu("test");
        game.ui_set_viewport(800.0, 500.0, 1.0, 0.0, 0.0, 0.0, 0.0, false);
        press_key(&game, "KeyJ", 0.0);
        game.ui_pointer(
            1,
            UiPointerKind::Mouse,
            UiPointerPhase::Down,
            1.0,
            1.0,
            0,
            1,
            0.0,
        );
        game.ui_wheel(1.0, 1.0, 0.0, 1.0, true, 0.0);
        assert!(!game.ui_frame(16.0));
        assert_eq!(
            game.ui_frame_size(),
            UiFrameSize {
                width: 0,
                height: 0,
                scale: 1.0
            }
        );
        assert_eq!(game.ui_cpu_frame(), None);
        assert_eq!(game.ui_snapshot(), None);
        assert_eq!(game.ui_page_color(), 0);
        assert_eq!(game.ui_cursor(), UiCursor::Arrow);
        assert_eq!(game.ui_take_requests(), []);
        assert_eq!(game.ui_renderer(), "");
        assert_eq!(game.ui_timing(), "");
        assert!(game.ui_attach_metal_layer(0, 1, 1).is_err());
    }

    #[test]
    fn with_no_metal_layer_the_cpu_back_end_stays() {
        let game = started(UiPlatform::MacOs);
        assert!(game.ui_attach_metal_layer(0, 100, 100).is_err());
        assert_eq!(game.ui_renderer(), "CPU: test");
    }

    #[test]
    fn the_snapshot_is_the_cpu_frame_and_the_timing_counts_the_frames() {
        let game = started(UiPlatform::MacOs);
        let frame = game.ui_cpu_frame();
        assert!(frame.is_some());
        let same = game.ui_snapshot() == frame;
        assert!(same);
        assert!(game.ui_timing().contains("of 251 frames"));
        assert!(game.ui_timing().contains("of 0 frames"), "a new count");
        let page = da_ui_model::theme::PAGE;
        assert_eq!(
            game.ui_page_color(),
            u32::from_be_bytes([0, page.r, page.g, page.b])
        );
    }

    #[test]
    fn the_start_input_follows_the_pointers_of_the_device() {
        use da_ui_model::input::detect::InputKind;
        let input = |touch_screen, fine_pointer| {
            let game = game();
            game.ui_start(UiPlatform::Ios, touch_screen, fine_pointer, false);
            game.with_ui(|host, _| host.ui().input())
        };
        assert_eq!(input(true, false), Some(InputKind::Touch));
        assert_eq!(
            input(true, true),
            Some(InputKind::Keyboard),
            "a tablet with a keyboard"
        );
        let game = game();
        game.ui_start(UiPlatform::Ios, true, false, false);
        game.ui_set_pointers(true, true);
        assert_eq!(
            game.with_ui(|host, _| host.ui().input()),
            Some(InputKind::Keyboard),
            "a keyboard that connects before the first input"
        );
        game.ui_start(UiPlatform::TvOs, false, true, false);
        assert_eq!(
            game.with_ui(|host, _| host.ui().input()),
            Some(InputKind::Gamepad)
        );
    }

    #[test]
    fn the_ui_takes_the_language_of_the_system() {
        let game = started(UiPlatform::MacOs);
        center_of(&game, "Options");
        game.ui_set_system_languages(vec!["es-ES".to_owned()]);
        game.ui_frame(6000.0);
        center_of(&game, "Opciones");
    }

    #[test]
    fn a_key_opens_a_screen_and_the_app_menu_opens_its_dialogs() {
        use da_ui_model::dialogs::DialogId;
        use da_ui_model::screens::ScreenId;
        let game = started(UiPlatform::MacOs);
        press_key(&game, "KeyJ", 6000.0);
        game.ui_frame(6010.0);
        assert_eq!(screens(&game), [ScreenId::Journal]);
        press_key(&game, "Escape", 6020.0);
        game.ui_frame(6030.0);
        assert_eq!(screens(&game), []);
        let mut time = 7000.0;
        for (command, screen) in [
            (UiMenuCommand::NewGame, ScreenId::Dialog(DialogId::NewGame)),
            (UiMenuCommand::Save, ScreenId::Dialog(DialogId::SaveGame)),
            (UiMenuCommand::Help, ScreenId::Dialog(DialogId::Help)),
            (UiMenuCommand::About, ScreenId::Dialog(DialogId::About)),
            (UiMenuCommand::Options, ScreenId::Options),
        ] {
            game.ui_menu(command, time);
            game.ui_frame(time + 10.0);
            assert_eq!(screens(&game), [screen], "{command:?}");
            press_key(&game, "Escape", time + 20.0);
            game.ui_frame(time + 30.0);
            assert_eq!(screens(&game), [], "{command:?}");
            time += 100.0;
        }
    }

    #[test]
    fn the_app_menu_pauses_and_resumes() {
        let game = started(UiPlatform::MacOs);
        assert!(!game.ui_paused());
        game.ui_menu(UiMenuCommand::Pause, 6000.0);
        assert!(game.ui_paused());
        game.ui_menu(UiMenuCommand::Resume, 6100.0);
        assert!(!game.ui_paused());
    }

    #[test]
    fn a_click_is_in_points_and_the_cursor_is_a_hand_over_a_button() {
        let game = started(UiPlatform::MacOs);
        game.ui_set_viewport(1440.0, 900.0, 2.0, 0.0, 0.0, 0.0, 0.0, false);
        game.ui_frame(6000.0);
        let (x, y) = center_of(&game, "Options");
        // The tree is in device pixels.
        let (x, y) = (x / 2.0, y / 2.0);
        let mouse = |phase, button, buttons, time| {
            game.ui_pointer(1, UiPointerKind::Mouse, phase, x, y, button, buttons, time);
        };
        mouse(UiPointerPhase::Move, 0, 0, 6010.0);
        game.ui_frame(6020.0);
        assert_eq!(game.ui_cursor(), UiCursor::Hand);
        for (button, mask) in [(1, 4), (2, 2), (3, 8)] {
            mouse(UiPointerPhase::Down, button, mask, 6030.0);
            mouse(UiPointerPhase::Up, button, 0, 6040.0);
        }
        game.ui_frame(6050.0);
        assert_eq!(screens(&game), [], "only the main button presses");
        mouse(UiPointerPhase::Down, 0, 1, 6060.0);
        mouse(UiPointerPhase::Cancel, 0, 0, 6070.0);
        game.ui_frame(6080.0);
        assert_eq!(screens(&game), [], "a cancelled press does nothing");
        mouse(UiPointerPhase::Down, 0, 1, 6090.0);
        mouse(UiPointerPhase::Up, 0, 0, 6100.0);
        game.ui_frame(6110.0);
        assert_eq!(screens(&game), [da_ui_model::screens::ScreenId::Options]);
        mouse(UiPointerPhase::Leave, 0, 0, 6120.0);
        game.ui_frame(6130.0);
        assert_eq!(game.ui_cursor(), UiCursor::Arrow);
    }

    #[test]
    fn a_touch_and_a_gamepad_change_the_prompts() {
        use da_ui_model::input::detect::InputKind;
        let game = game();
        game.ui_start(UiPlatform::Ios, true, false, false);
        game.ui_set_viewport(1440.0, 900.0, 1.0, 0.0, 0.0, 0.0, 0.0, true);
        let input = || game.with_ui(|host, _| host.ui().input());
        for (kind, prompts) in [
            (UiPointerKind::Mouse, InputKind::Mouse),
            (UiPointerKind::Touch, InputKind::Touch),
            (UiPointerKind::Mouse, InputKind::Mouse),
            (UiPointerKind::Pen, InputKind::Touch),
        ] {
            game.ui_pointer(7, kind, UiPointerPhase::Down, 1.0, 1.0, 0, 1, 6000.0);
            game.ui_pointer(7, kind, UiPointerPhase::Up, 1.0, 1.0, 0, 0, 6010.0);
            assert_eq!(input(), Some(prompts), "{kind:?}");
        }
        let mut buttons = vec![0.0; 17];
        buttons[0] = 1.0;
        game.ui_gamepad(0, "Pad".to_owned(), buttons, vec![0.0; 4], 6200.0);
        assert_eq!(input(), Some(InputKind::Gamepad));
        game.ui_gamepad_removed(0, 6300.0);
        game.ui_focus(false, 6400.0);
        game.ui_focus(true, 6500.0);
        assert!(!game.ui_paused());
    }

    #[test]
    fn a_wheel_turn_scrolls_a_page_by_lines_or_by_points() {
        for lines in [true, false] {
            let game = started(UiPlatform::MacOs);
            game.ui_menu(UiMenuCommand::About, 6000.0);
            game.ui_frame(6010.0);
            let before = game.ui_cpu_frame();
            game.ui_wheel(
                720.0,
                450.0,
                0.0,
                3.0 * if lines { 1.0 } else { 40.0 },
                lines,
                6020.0,
            );
            assert!(game.ui_frame(6030.0), "lines: {lines}");
            assert!(game.ui_cpu_frame() != before, "lines: {lines}");
        }
    }

    #[test]
    fn a_paste_goes_to_the_seed_field() {
        let game = started(UiPlatform::MacOs);
        game.ui_menu(UiMenuCommand::NewGame, 6000.0);
        game.ui_frame(6010.0);
        let before = game.ui_cpu_frame();
        game.ui_text_entered("42");
        assert!(game.ui_frame(6020.0));
        let changed = game.ui_cpu_frame() != before;
        assert!(changed);
    }

    #[test]
    fn open_shows_the_picker_and_takes_the_bytes_of_another_file() {
        let game = started(UiPlatform::MacOs);
        game.ui_take_requests();
        game.ui_menu(UiMenuCommand::Open, 6000.0);
        game.ui_frame(6010.0);
        assert_eq!(
            screens(&game),
            [da_ui_model::screens::ScreenId::Dialog(
                da_ui_model::dialogs::DialogId::OpenGame
            )]
        );
        game.take_log();
        game.ui_open_file(b"not a world", 6030.0);
        assert_eq!(
            game.take_log(),
            ["Abrir Mundo: the file is not a world file"]
        );
    }

    /// Share files (tvOS): the server runs while the dialog shows, and a save that a phone
    /// sends shows in the picker.
    #[test]
    fn share_files_runs_the_server_while_its_dialog_shows() {
        use da_ui_model::dialogs::{DialogId, ShareState};
        let root = std::env::temp_dir().join(format!("da-ffi-share-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let folder = |name: &str| root.join(name).to_string_lossy().into_owned();
        let game = started(UiPlatform::TvOs);
        game.ui_set_save_folders(
            ShareFolders {
                saves: folder("Saves"),
                thumbnails: folder("Thumbnails"),
                game: folder("GameFiles"),
                bundled_game: None,
            },
            60,
        )
        .expect("the folders");
        // A save made with a key goes into the folder: the UI frame, not the event, takes
        // the world file of the game. The test game can save only in a world.
        if game.with_ui(|_, inner| inner.play.can_save_world()) == Some(true) {
            game.ui_menu(UiMenuCommand::Save, 5000.0);
            game.ui_frame(5010.0);
            press_key(&game, "Enter", 5020.0);
            game.ui_frame(5030.0);
            game.ui_take_requests();
            game.ui_leave(5040.0);
            let mut saves = std::fs::read_dir(root.join("Saves")).expect("the saves");
            let save = saves.next().expect("a save").expect("its entry");
            std::fs::remove_file(save.path()).expect("the save");
        }
        game.with_ui(|host, inner| {
            host.open_dialog(&mut inner.play, DialogId::ShareFiles, duration(6000.0));
        });
        game.ui_frame(6010.0);
        game.ui_take_requests();
        let state = game.with_ui(|host, _| host.ui().dialogs().share().clone());
        let running = game.with_ui(|_, inner| inner.share.is_some());
        match state {
            Some(ShareState::Running { url, code }) => {
                assert!(url.starts_with("http://") && code.len() == 6);
                assert_eq!(running, Some(true));
                std::fs::write(root.join("Saves/SAVE0007.WLD"), b"x").expect("a save");
                // The server tells the change; here the test writes the file itself.
                game.with_ui(|host, _| host.reload_saves());
                // A thread reads the list; a later frame gives it to the UI.
                let names = || {
                    game.with_ui(|host, _| {
                        host.ui()
                            .dialogs()
                            .saves()
                            .rows()
                            .iter()
                            .map(|row| row.name.clone())
                            .collect::<Vec<_>>()
                    })
                };
                for step in 0..5000_u32 {
                    if names() != Some(Vec::new()) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    game.ui_frame(6020.0 + f64::from(step));
                }
                assert_eq!(names(), Some(vec!["SAVE0007.WLD".to_owned()]));
            }
            // A machine with no network: the dialog tells why.
            Some(ShareState::Failed(reason)) => assert_ne!(reason, ""),
            other => panic!("no state: {other:?}"),
        }
        // In the background, the server stops; it starts again when the app comes back.
        game.set_minimized(true);
        assert!(!game.ui_shares_files());
        game.set_minimized(false);
        assert_eq!(Some(game.ui_shares_files()), running);
        press_key(&game, "Escape", 6100.0);
        game.ui_frame(6110.0);
        game.ui_take_requests();
        assert_eq!(screens(&game), []);
        assert!(!game.ui_shares_files());
    }

    #[test]
    fn with_no_help_file_there_are_no_topics() {
        let game = started(UiPlatform::MacOs);
        assert_eq!(game.ui_help_topics(), []);
        game.ui_help_topic(3, 6000.0);
        game.ui_frame(6010.0);
        assert_eq!(
            screens(&game),
            [da_ui_model::screens::ScreenId::Dialog(
                da_ui_model::dialogs::DialogId::Help
            )]
        );
    }

    #[test]
    fn the_app_gets_only_the_requests_that_it_can_do() {
        use da_ui_model::screens::dialog_view::icon_choice::IconPicture;
        for upload in [
            HostRequest::UploadGamePicture,
            HostRequest::UploadTiles,
            HostRequest::UploadPicture(1),
            HostRequest::RetrySoundFont,
            HostRequest::ListSaves,
            HostRequest::UploadSavePicture(1),
            HostRequest::UploadIcon(IconPicture {
                icon: AppIcon::default(),
                side: 60,
                lifted: None,
            }),
            HostRequest::ShareFiles(true),
        ] {
            assert_eq!(request(upload), None);
        }
        for (from, to) in [
            (HostRequest::OpenFile, UiRequest::OpenFile),
            (HostRequest::ChangeFiles, UiRequest::ChangeFiles),
            (
                HostRequest::ExportSave {
                    name: "A.WLD".to_owned(),
                    bytes: vec![1],
                },
                UiRequest::ExportSave {
                    name: "A.WLD".to_owned(),
                    bytes: vec![1],
                },
            ),
            (
                HostRequest::OpenUrl("a:b".to_owned()),
                UiRequest::OpenUrl {
                    url: "a:b".to_owned(),
                },
            ),
            (
                HostRequest::Fullscreen(true),
                UiRequest::Fullscreen { on: true },
            ),
            (HostRequest::Mute(true), UiRequest::Mute { on: true }),
            (
                HostRequest::SetAppIcon(AppIcon::default()),
                UiRequest::SetAppIcon {
                    name: None,
                    png: AppIcon::default().png().to_vec(),
                },
            ),
            (
                HostRequest::CopyText("42".to_owned()),
                UiRequest::CopyText {
                    text: "42".to_owned(),
                },
            ),
            (HostRequest::Quit, UiRequest::Quit),
            (HostRequest::Minimize, UiRequest::Minimize),
        ] {
            assert_eq!(request(from), Some(to));
        }
    }

    #[test]
    fn a_click_on_the_mouse_gives_device_pixels() {
        let game = game();
        game.ui_start(UiPlatform::MacOs, false, true, false);
        game.ui_set_viewport(800.0, 500.0, 2.0, 0.0, 0.0, 0.0, 0.0, false);
        let pixels = game.with_ui(|host, _| host.device(10.5));
        assert_eq!(pixels, Some(21.0));
    }
}
