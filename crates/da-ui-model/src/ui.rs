//! The UI for a host (plan section 2.4): one [`Ui`] keeps the state of the game screen. The
//! host gives it the viewport, the input events and a call for each display frame.
//!
//! The steps of a host:
//! 1. [`Ui::new`] with the [`Platform`] and the [`HudPainter`] of the renderer (text widths
//!    and input symbols).
//! 2. [`Ui::set_viewport`] at the start and at each change of size, DPR or safe area.
//! 3. [`Ui::event`] for each input event, with the time of the front-end clock.
//! 4. [`Ui::frame`] once for each display frame. It runs the game ticks
//!    (`Play::advance_to`) and counts the frame (`Play::count_frame`): the host must not
//!    call them too. When [`FrameOut::scene`] is `None`, nothing changed: draw nothing and
//!    present nothing. Else draw the scene in the areas of [`FrameOut::damage`], scaled by
//!    [`FrameOut::scale`] (1 except after "Continue with smaller tiles").
//! 5. Game picture: when [`FrameOut::requests`] has [`HostRequest::UploadGamePicture`], take
//!    the ring picture with [`Ui::take_game_ring`], make the play-area canvas of
//!    [`Ui::play_canvas`] from it (the fog ring, `da_ui_rendering::fog::FogRenderer`) and
//!    give it to the renderer as the texture [`Ui::game_view_texture`] before the draw. The
//!    scene shows the picture as an image, and draws the walls over it.
//! 6. Set the cursor to [`FrameOut::cursor`]. Give [`FrameOut::a11y`] to the accessibility
//!    adapter (or the DOM mirror on the web); [`Ui::a11y_full_tree`] answers the first
//!    request of the adapter. Actions of the adapter come back as
//!    [`InputEvent::A11yAction`] or through [`Ui::a11y_action`].
//!
//! Input order (plan section 6.3): the screen stack first (see the `modal` module), then the
//! HUD hit regions, then the play area, then the game bindings of `Play`. The dialogs open
//! over the HUD; open one with [`Ui::open_dialog`], and give the file of
//! [`HostRequest::OpenFile`] to [`Ui::open_file`]. The journal, the map and Options are not
//! ported yet (answer 58): their buttons and their actions do nothing.

mod cheats;
mod modal;
mod picture_keys;
mod pointer;
mod second_screen;
mod state;
mod warm_dialogs;

pub use second_screen::SecondFrame;

/// The ring of the play area for [`HostRequest::UploadGamePicture`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameRing {
    /// The picture, made on the CPU.
    Picture(PlayAreaRing),
    /// The steps that draw the picture on a GPU ([`Ui::set_ring_steps`]).
    Steps(PlayAreaTiles),
}

impl GameRing {
    /// What the ring shows, and the current zone in it.
    #[must_use]
    pub const fn style_zone(&self) -> (RingStyle, Option<RingZone>) {
        match self {
            Self::Picture(ring) => (ring.style, ring.zone),
            Self::Steps(tiles) => (tiles.ring.style, tiles.ring.zone),
        }
    }
}

/// The state of the SoundFont load of a host, for a note in the Sound tab of Options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SoundFontNote {
    Loading,
    /// The load failed, with the error of the host.
    Failed(String),
}

impl SoundFontNote {
    /// The note in the current language.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Loading => da_i18n::text("options-soundfont-loading").to_owned(),
            Self::Failed(error) => da_i18n::text_with(
                "options-soundfont-failed",
                &[("error", error.as_str().into())],
            ),
        }
    }
}

#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::Duration;

use accesskit::{ActionRequest, TreeUpdate};
use da_app_icon::AppIcon;
use da_frontend::{
    Play, PlayAreaRing, PlayAreaTiles, RingStyle, RingZone, Toggle, Toggles, UiAction, UiContext,
};
use da_input::{Change, Device, Transition, w3c_key};

use crate::a11y::{A11yAction, A11yNode, A11yRole, A11yTree, ScrollDirection};
use crate::autosave::{Autosave, AutosaveFile, Moment};
use crate::dialogs::DialogId;
use crate::fog::{GameWalls, PlayCanvas, SideRegion, ring_walls};
use crate::hit::{HitMap, Hover};
use crate::hud::frame_graph::FrameGraph;
use crate::hud::{self, HudOut, HudPainter, HudState, HudTarget};
use crate::input::detect::{InputKind, InputTracker};
use crate::input::gamepad_ids::{PadFamily, RemoteKind, gamepad_family};
use crate::input::key_style::{KeyStyle, key_style};
use crate::input::remote::{RemoteCommand, RemoteContext, RemoteInput, Thumb};
use crate::input::to_core::CoreInput;
use crate::input::{InputEvent, Mods};
use crate::layout::{Layout, Viewport, WindowLayout, window_layout};
use crate::save_name::NameClock;
use crate::saves::{ChosenSave, SavePicture};
use crate::screens::dialog_view::SaveExport;
use crate::screens::dialog_view::icon_choice::IconPicture;
use crate::screens::files::Given;
use crate::screens::sheet::ButtonIcon;
use crate::screens::{KeyRoute, ScreenId, ScreenKey, ScreenStack};
use crate::skin::Skin;
use crate::{Damage, PointF, Scene, TextureId, WidgetId};

use pointer::Pointers;

/// The device of the presses that the UI makes for a button (bubble Continue and Close,
/// Attack from the accessibility layer). The web host uses `Device::program(0)`.
const BUTTON_DEVICE: Device = Device::program(3);

/// The scroll of the inventory for one wheel line, in CSS px.
pub(crate) const WHEEL_LINE: f32 = 40.0;

/// How long the name of an icon tile shows after a click (`TOOLTIP_MS`).
const TOOLTIP_TIME: Duration = Duration::from_millis(1500);
/// How long the banner "Game saved" shows after a save.
const SAVED_TIME: Duration = Duration::from_millis(2500);

/// The system that the host runs on. It gives the key style of the prompts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Platform {
    /// A browser. `name` is `navigator.userAgentData.platform` or `navigator.platform`
    /// (see [`key_style`]).
    Web {
        name: String,
    },
    MacOs,
    Ios,
    TvOs,
    Windows,
    Linux,
    SteamDeck,
}

impl Platform {
    /// The system has open and save boxes for files that the app can show at once: not a
    /// browser (it saves into its downloads) and not tvOS (no file boxes).
    #[must_use]
    pub const fn has_file_boxes(&self) -> bool {
        matches!(
            self,
            Self::MacOs | Self::Ios | Self::Windows | Self::Linux | Self::SteamDeck
        )
    }

    /// The button of the picker that gives a save to the player: the file manager with the save
    /// selected on a desktop system, a download in a browser, the share sheet on iOS. tvOS has
    /// Share files in its place.
    #[must_use]
    pub fn save_export(&self) -> Option<SaveExport> {
        let (label, icon) = match self {
            Self::Web { .. } => (da_i18n::text("saves-download"), ButtonIcon::Download),
            Self::Ios => (da_i18n::text("saves-share"), ButtonIcon::Share),
            Self::MacOs => (da_i18n::text("saves-show-finder"), ButtonIcon::Folder),
            Self::Windows | Self::Linux | Self::SteamDeck => {
                (da_i18n::text("saves-show-explorer"), ButtonIcon::Folder)
            }
            Self::TvOs => return None,
        };
        Some(SaveExport { label, icon })
    }

    /// The app shares its files with a server of its own (Share files): tvOS, which has no
    /// other way to get files, and iOS.
    #[must_use]
    pub const fn has_file_server(&self) -> bool {
        matches!(self, Self::TvOs | Self::Ios)
    }

    /// The file server is the only way to give files to the app and to get them.
    #[must_use]
    pub const fn needs_file_server(&self) -> bool {
        matches!(self, Self::TvOs)
    }

    /// The app can end itself: a desktop system (Options shows Quit). Not a browser (a page
    /// cannot close itself), iOS or tvOS (their apps do not quit).
    #[must_use]
    pub const fn can_quit(&self) -> bool {
        matches!(
            self,
            Self::MacOs | Self::Windows | Self::Linux | Self::SteamDeck
        )
    }

    /// The app can minimize its window: a desktop system with windows (not the game mode
    /// of a Steam Deck).
    #[must_use]
    pub const fn can_minimize(&self) -> bool {
        matches!(self, Self::MacOs | Self::Windows | Self::Linux)
    }

    /// The icons that the app can take: a browser and the game mode of a Steam Deck have none.
    #[must_use]
    pub fn app_icons(&self) -> Vec<AppIcon> {
        match self {
            Self::Web { .. } | Self::SteamDeck => Vec::new(),
            Self::TvOs => AppIcon::all().filter(|icon| icon.has_glass()).collect(),
            Self::MacOs | Self::Ios | Self::Windows | Self::Linux => AppIcon::all().collect(),
        }
    }

    /// The key style of the prompts (answer 24): macOS symbols on Apple systems and in
    /// browsers on macOS.
    #[must_use]
    pub fn key_style(&self) -> KeyStyle {
        match self {
            Self::Web { name } => key_style(name),
            Self::MacOs | Self::Ios | Self::TvOs => KeyStyle::MacSymbols,
            Self::Windows | Self::Linux | Self::SteamDeck => KeyStyle::Names,
        }
    }

    /// The symbols of the gamepad with the id `pad_id` (empty: no gamepad yet). With no
    /// gamepad id, a Steam Deck shows its own buttons (A8): its controls are the first input.
    #[must_use]
    pub fn pad_family(&self, pad_id: &str) -> PadFamily {
        if pad_id.is_empty() && *self == Self::SteamDeck {
            PadFamily::SteamDeck
        } else {
            gamepad_family(pad_id)
        }
    }

    /// The input that the prompts show before the first event.
    const fn first_input(&self) -> InputKind {
        match self {
            Self::Ios => InputKind::Touch,
            Self::TvOs | Self::SteamDeck => InputKind::Gamepad,
            Self::Web { .. } | Self::MacOs | Self::Windows | Self::Linux => InputKind::Keyboard,
        }
    }
}

/// The shape of the pointer that the host shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cursor {
    #[default]
    Arrow,
    /// Over an element that does something on a press.
    Hand,
    /// Over an item in the view that the hero can take (`Play::item_at`): a closed,
    /// grabbing hand.
    Grab,
    /// Over a control that is disabled now (its accessibility node is disabled).
    NotAllowed,
    /// The game hides the cursor (`Play::hides_cursor`).
    Hidden,
}

/// A request of the UI to the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostRequest {
    /// The game picture or the play-area canvas changed: get the picture with
    /// [`Ui::game_picture`] and upload it as the texture of [`GamePicture::texture`].
    UploadGamePicture,
    /// The set of item tiles that the HUD shows changed: get the atlas with
    /// [`Ui::tile_atlas`] and upload it as the texture [`TextureId::Tiles`].
    UploadTiles,
    /// A help page shows the help picture `n` for the first time: get it with
    /// [`Ui::help_picture`] and upload it as the texture of [`GamePicture::texture`].
    UploadPicture(u16),
    /// [`Play::muted`] changed (the sound button, or the profile at the start). The output
    /// of [`Play`] is already silent; the host may also pause its own output.
    Mute(bool),
    /// The player chose another synthesizer: after a failed load, the host may load the
    /// SoundFont again.
    RetrySoundFont,
    /// Open a saved game file that is not in the list of saves (Other file… of the
    /// picker): the host shows its file box for `*.wld` and gives the bytes to
    /// [`Ui::open_file`].
    OpenFile,
    /// Give the saved games again with [`Ui::set_saves`]: at the start, when the picker
    /// opens, and after a change.
    ListSaves,
    /// Write `bytes` (a saved game, `*.wld`) into the save `name` (a new file, or in place
    /// of the file), and cache `picture` as its thumbnail. A [`Self::ListSaves`] follows.
    WriteSave {
        name: String,
        bytes: Vec<u8>,
        picture: Option<SavePicture>,
    },
    /// Write `bytes` into the autosave `name`, with no thumbnail ([`crate::autosave`]). When
    /// the file is there with a date that is not `modified_ms` and not that of the last write
    /// of the host, do not write: call [`Ui::use_new_autosave`].
    KeepGame {
        name: String,
        bytes: Vec<u8>,
        modified_ms: Option<i64>,
    },
    /// Delete the save `name` and its thumbnail. A [`Self::ListSaves`] follows.
    DeleteSave { name: String },
    /// Cache `picture` as the thumbnail of the save `name` as it was at `modified_ms`.
    CacheSavePicture {
        name: String,
        modified_ms: i64,
        picture: SavePicture,
    },
    /// Give the save `name` to the player, as [`Platform::save_export`] tells.
    ExportSave { name: String, bytes: Vec<u8> },
    /// The picker shows saves of the game that is not in play: read [`Ui::unread_saves`] with the
    /// files of that game ([`da_frontend::SaveReader`]), and give each one to
    /// [`Ui::set_save_read`].
    ReadOtherSaves,
    /// A save thumbnail shows for the first time: get it with [`Ui::save_picture`] and
    /// upload it as its texture.
    UploadSavePicture(u32),
    /// App icon shows this picture for the first time: upload it with this side as
    /// [`IconPicture::texture`].
    UploadIcon(IconPicture),
    /// Take this app icon: at the start when it is not the default, and after a choice.
    SetAppIcon(AppIcon),
    /// Start (`true`) or stop the file server of the app (tvOS, Share files); give its
    /// state with [`Ui::set_share_state`].
    ShareFiles(bool),
    /// Give this link of Share files to the player: the share sheet of the system.
    SendLink(String),
    /// Share files: start the game again with the game files that are there now (tvOS).
    /// Keep the game in progress first, as when the app ends.
    RestartGame,
    /// Change the game: write the autosave of the game in play, load the files of the other
    /// game, and start this world. Comes only after [`Ui::set_both_games`].
    PlayGame(crate::dialogs::NewWorld),
    /// As [`Self::PlayGame`], but the other game starts with this save.
    PlaySave(ChosenSave),
    /// Not sent yet.
    OpenUrl(String),
    /// Go into (`true`) or out of the full screen. Not sent yet.
    Fullscreen(bool),
    /// Put `text` on the clipboard of the system (the Copy button of the seed in
    /// Options). The UI does not send it on tvOS, which has no clipboard.
    CopyText(String),
    /// Show the files screen, so that the player can give other game files. Comes only after
    /// [`Ui::set_game_files`].
    ChangeFiles,
    /// Quit (the Quit link of Options or `UiAction::Quit`, after a question): the host ends
    /// the program. Only on a desktop system ([`Platform::can_quit`]).
    Quit,
    /// `UiAction::Minimize`: the host minimizes its window. Only on a desktop system
    /// ([`Platform::can_minimize`]).
    Minimize,
}

/// What the host does after a frame.
#[derive(Clone, Debug)]
pub struct FrameOut {
    /// The scene to draw, or `None` when nothing changed: draw nothing, present nothing.
    /// Shared with the scene that the next frame compares with, in place of a copy.
    pub scene: Option<Arc<Scene>>,
    /// The areas of the scene that changed since the last scene. Full for the first scene
    /// and after a viewport change. Empty when `scene` is `None`.
    pub damage: Damage,
    /// The host draws the scene scaled by this. 1, or less than 1 after "Continue with
    /// smaller tiles" (the scene is then larger than the surface).
    pub scale: f64,
    pub cursor: Cursor,
    pub requests: Vec<HostRequest>,
    /// The changes of the accessibility tree, or `None` when it did not change.
    pub a11y: Option<TreeUpdate>,
    /// A scene to give to `Renderer::warm` after the draw of `scene`, or `None`: a screen
    /// that is not open yet, so that its first frame is not slow.
    pub warm: Option<Scene>,
}

impl FrameOut {
    /// A frame with nothing to draw.
    fn no_scene(scale: f64, cursor: Cursor, requests: Vec<HostRequest>) -> Self {
        Self {
            scene: None,
            damage: Damage::default(),
            scale,
            cursor,
            requests,
            a11y: None,
            warm: None,
        }
    }
}

/// Pixels of a texture for the renderer (the game picture or the tile atlas): straight
/// RGBA8, `width × height` pixels. For the game picture: the play
/// area of the core (9 × 9 tiles of 32 pixels) without the text bubble of the original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GamePicture {
    /// The texture id of these pixels in the scene.
    pub texture: TextureId,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The frame graph takes a new snapshot at most this often.
const FRAME_GRAPH_STEP: Duration = Duration::from_millis(100);

/// The state of the UI of the game screen.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent switches of the host and of the frame"
)]
pub struct Ui {
    platform: Platform,
    painter: Box<dyn HudPainter>,
    viewport: Option<Viewport>,
    window: Option<WindowLayout>,
    /// The external display, and whether it has the full UI (the `second_screen` module).
    external: Option<Viewport>,
    on_external: bool,
    second: Option<second_screen::SecondView>,
    /// The player chose "Continue with smaller tiles".
    continue_smaller: bool,
    /// The colors of the game that runs (`Self::follow_skin`).
    skin: Skin,
    /// The picture of the game name in the title block ([`Self::set_title_art`]).
    title_art: Option<crate::hud::TitleArt>,
    tracker: InputTracker,
    core_input: CoreInput,
    /// The Siri Remote: layout A and push mode (decisions/input-siri-remote.md).
    remote: RemoteInput,
    /// Debug: the UI acts as on tvOS, and each gamepad stands in for this Siri Remote.
    tv_stand_in: Option<RemoteKind>,
    /// The focused widget and the time when the focus came to it (the rise of the lift).
    focus_moved: (Option<WidgetId>, Duration),
    /// The focus look of tvOS in this frame: on the tvOS layout, with a Siri Remote.
    focus_look: Option<crate::focus_look::FocusLook>,
    /// The lifted controls of the last build ([`crate::DrawItem::Lift`]), and the look of
    /// the last scene: a new look draws only the lifted part (`Self::lift_only`).
    lifts: Vec<crate::Lift>,
    /// The last gamepad id of [`Self::pad_family`] and its family: the family reads the id
    /// in lower case, and the UI asks for it several times in each frame.
    last_pad_family: std::cell::RefCell<(String, PadFamily)>,
    /// The cache keys of the journal and pause menu pictures (`Self::keep_pictures`).
    picture_keys: picture_keys::PictureKeys,
    shown_look: Option<crate::focus_look::FocusLook>,
    /// The rolls of the health percent ([`crate::hud::roller`]).
    health_roller: crate::hud::roller::Roller,
    /// The last snapshot of the frame graph and its time ([`FRAME_GRAPH_STEP`]).
    frame_graph: Option<(Duration, FrameGraph)>,
    stack: ScreenStack,
    modal: modal::Modal,
    pointers: Pointers,
    hits: HitMap,
    hover: Hover,
    /// The place of the pointer that hovers, for the grab cursor over an item of the view.
    hover_point: Option<PointF>,
    focus: Option<WidgetId>,
    a11y: A11yTree,
    /// The frames make accessibility updates (`Self::set_a11y_updates`).
    a11y_updates: bool,
    /// The last scene, and the state, layout and screens that made it.
    previous: Option<(Arc<Scene>, HudState, Layout, modal::ScreensView)>,
    /// HUD parts from the frames before (`hud::build_kept`).
    hud_cache: hud::HudCache,
    /// The root of the last accessibility tree.
    last_root: Option<A11yNode>,
    /// The number of the game picture; it grows at each change.
    game_frame: u64,
    /// The host must upload the game picture at the next frame.
    upload: bool,
    /// The game picture changed while the journal covered it: the picture behind the
    /// journal stays still, and the new one comes when the journal closes.
    held_picture: bool,
    /// The ring picture of the last upload, until the host takes it.
    game_ring: Option<GameRing>,
    /// Make the ring as steps for a GPU ([`Self::set_ring_steps`]).
    ring_steps: bool,
    /// The canvas and the walls of the last ring.
    walls: (Option<PlayCanvas>, Vec<SideRegion>),
    /// The toggles of the last frame: a change (for example the border lines of the fog)
    /// changes the play-area picture also while the game is paused.
    toggles: Toggles,
    /// The mute that the host knows: it starts unmuted, and each change of
    /// [`Play::muted`] gives [`HostRequest::Mute`].
    host_muted: bool,
    requests: Vec<HostRequest>,
    inventory_scroll: f32,
    /// `HudOut::bubble_step` of the last frame.
    bubble_step: Option<f32>,
    /// The item whose name shows, and the end of the show.
    tooltip: Option<(usize, Duration)>,
    /// The banner "Game saved" shows from this time, for [`SAVED_TIME`].
    banner: Option<(Duration, &'static str)>,
    /// The tiles in the atlas, in order. The atlas only takes tiles in, so that a tile that
    /// shows again needs no upload, and a new tile is a small upload.
    atlas_tiles: Vec<u16>,
    /// The tiles of `atlas_tiles` that the host does not have yet.
    atlas_new: Vec<u16>,
    /// The modifier keys of the last key event (Ctrl for answer E4).
    mods: Mods,
    /// Mouse presses in the game that Ctrl made right-button presses, by pointer id.
    ctrl_clicks: std::collections::HashSet<u64>,
    /// The language of the system for the UI (see [`Self::set_system_languages`]).
    system_language: da_i18n::Language,
    /// The files that the game uses (see [`Self::set_game_files`]).
    game_files: Option<Given>,
    autosave: Autosave,
}

/// The safe area of tvOS in points (the margins that the TV may cut off), for the TV debug
/// switch.
const TV_SAFE_AREA: crate::layout::Insets = crate::layout::Insets {
    top: 60.0,
    right: 80.0,
    bottom: 60.0,
    left: 80.0,
};

impl Ui {
    #[must_use]
    pub fn new(platform: Platform, painter: Box<dyn HudPainter>) -> Self {
        let first = platform.first_input();
        let mut modal = modal::Modal::default();
        modal
            .dialogs
            .set_file_boxes(platform.has_file_boxes() || matches!(platform, Platform::Web { .. }));
        if platform == Platform::Ios {
            modal
                .dialogs
                .set_share_form(crate::dialogs::ShareForm::Link);
        }
        Self {
            platform,
            painter,
            viewport: None,
            window: None,
            external: None,
            on_external: false,
            second: None,
            continue_smaller: false,
            skin: Skin::default(),
            title_art: None,
            tracker: InputTracker::new(first),
            core_input: CoreInput::default(),
            remote: RemoteInput::default(),
            tv_stand_in: None,
            focus_moved: (None, Duration::ZERO),
            focus_look: None,
            lifts: Vec::new(),
            last_pad_family: std::cell::RefCell::new((String::new(), PadFamily::Generic)),
            picture_keys: picture_keys::PictureKeys::default(),
            shown_look: None,
            health_roller: crate::hud::roller::Roller::default(),
            frame_graph: None,
            stack: ScreenStack::new(),
            modal,
            pointers: Pointers::default(),
            hits: HitMap::new(),
            hover: Hover::default(),
            hover_point: None,
            focus: None,
            a11y: A11yTree::new(),
            a11y_updates: true,
            previous: None,
            hud_cache: hud::HudCache::default(),
            last_root: None,
            game_frame: 0,
            upload: true,
            held_picture: false,
            game_ring: None,
            ring_steps: false,
            walls: (None, Vec::new()),
            toggles: Toggles::default(),
            host_muted: false,
            // The picker needs the names of the saves before the first save.
            requests: vec![HostRequest::ListSaves],
            inventory_scroll: 0.0,
            bubble_step: None,
            tooltip: None,
            banner: None,
            system_language: da_i18n::Language::English,
            game_files: None,
            autosave: Autosave::default(),
            atlas_tiles: Vec::new(),
            atlas_new: Vec::new(),
            mods: Mods::default(),
            ctrl_clicks: std::collections::HashSet::new(),
        }
    }

    #[must_use]
    pub const fn platform(&self) -> &Platform {
        &self.platform
    }

    /// Sets the size, DPR and safe area. `viewport.touch` is ignored: the UI sets it from
    /// the input that the player uses. The next frame gives a full scene.
    pub fn set_viewport(&mut self, viewport: Viewport) {
        self.viewport = Some(viewport);
        self.lay_out();
    }

    /// The layout that shows now, or `None` before the first viewport.
    #[must_use]
    pub fn layout(&self) -> Option<&Layout> {
        self.window.as_ref().map(|window| &window.layout)
    }

    /// Sets the picture of the game name in the title block; `None` (the start) shows the
    /// name as text. The host chooses the art of its game ([`crate::hud::title_logo`]).
    pub const fn set_title_art(&mut self, art: Option<crate::hud::TitleArt>) {
        self.title_art = art;
    }

    /// Tells the pointers of the device: whether its primary pointer is coarse (a touch
    /// screen), and whether it has any fine pointer (a mouse or a trackpad). A coarse
    /// primary pointer starts the touch input, also with a fine pointer: iOS Safari says
    /// that it has a fine pointer after a text input had the focus, on the next page loads
    /// of the tab. Else a fine pointer starts the keyboard input (see [`Self::set_fine_pointer`]).
    pub fn set_pointers(&mut self, primary_coarse: bool, any_fine: bool) {
        self.set_fine_pointer(any_fine && !primary_coarse);
    }

    /// Tells whether the device has a fine pointer (a mouse or a trackpad). The UI then
    /// thinks a keyboard is there (a laptop, a desktop, a tablet with a keyboard); with only
    /// coarse pointers (touch) it shows the touch prompts and controls. It has an effect
    /// only before the first input, and not on tvOS (answer F1).
    pub fn set_fine_pointer(&mut self, fine: bool) {
        if self.platform == Platform::TvOs {
            return;
        }
        let first = if fine {
            InputKind::Keyboard
        } else {
            InputKind::Touch
        };
        if self.tracker.start_with(first) {
            self.lay_out();
        }
    }

    /// Gives the files that the game uses. Options then has a link to a window that shows
    /// them, with a button to change them ([`HostRequest::ChangeFiles`]). A host where the player cannot give files does
    /// not call it.
    pub fn set_game_files(&mut self, files: Given) {
        self.game_files = Some(files);
    }

    /// Opens the autosave `file` with its `bytes` at the start of the program: the game goes
    /// on in that file.
    pub fn continue_game(
        &mut self,
        play: &mut Play,
        file: AutosaveFile,
        bytes: &[u8],
        time: Duration,
    ) {
        self.modal.dialogs.saves_mut().set_opened(file);
        play.open_world(bytes, time);
    }

    /// The game in play has an autosave from now on ([`crate::autosave`]).
    pub const fn turn_on_autosave(&mut self) {
        self.autosave.turn_on();
    }

    /// The clock for the names of the files that the game writes. Call it before the first frame.
    pub fn set_name_clock(&mut self, clock: NameClock) {
        self.autosave.set_clock(clock);
        self.modal.dialogs.saves_mut().set_clock(clock);
    }

    /// The requests of the autosave: call it after each frame.
    pub fn autosave(
        &mut self,
        play: &mut Play,
        moment: Moment,
        time: Duration,
    ) -> Vec<HostRequest> {
        let opened = self.modal.dialogs.saves_mut().take_opened();
        self.autosave.follow(play, opened, moment, time)
    }

    /// The answer to a [`HostRequest::KeepGame`] whose file another program changed.
    pub fn use_new_autosave(&mut self) {
        self.autosave.use_new_file();
    }

    /// Tells that the device is a touch screen with a keyboard, a mouse or a trackpad (an
    /// iPad with a keyboard case): the UI starts with the keyboard prompts and no touch
    /// controls, and where the desktop layout does not fit, it keeps the touch layout with
    /// no touch controls. The first touch shows them. It has an effect only before the
    /// first input, and not on tvOS.
    pub fn set_keyboard_on_touch_screen(&mut self) {
        if self.platform != Platform::TvOs && self.tracker.start_with_keyboard_on_touch_screen() {
            self.lay_out();
        }
    }

    /// The input that the prompts show now (answer F1: the last used keyboard or gamepad,
    /// else the last mouse or touch).
    #[must_use]
    pub const fn input(&self) -> InputKind {
        self.tracker.kind()
    }

    /// The canvas of the play area (the game picture with its fog ring) of the current
    /// layout, or `None` when the layout has no play area.
    #[must_use]
    pub fn play_canvas(&self) -> Option<PlayCanvas> {
        self.layout().and_then(PlayCanvas::from_layout)
    }

    /// Follows the input that the player uses. Gives whether `event` ends here: the device
    /// shows a copy of the game, or the touch of `event` brought the full UI back to it and
    /// is no touch of a control.
    fn observe(&mut self, play: &mut Play, event: &InputEvent, time: Duration) -> bool {
        let was_on_external = self.on_external;
        if self.tracker.observe(event, self.dpr_f32()) {
            self.lay_out();
        }
        if self.on_external != was_on_external {
            // The release of a finger on the copy does not come here.
            self.pointers.release_all(play, time);
        }
        (was_on_external || self.on_external)
            && matches!(event, InputEvent::Pointer { .. } | InputEvent::Wheel { .. })
    }

    /// Gives one input event to the UI at `time` of the front-end clock.
    pub fn event(&mut self, play: &mut Play, event: InputEvent, time: Duration) {
        if self.observe(play, &event, time) {
            return;
        }
        let dpr = self.dpr();
        match event {
            InputEvent::Key {
                code,
                key,
                down,
                repeat,
                mods,
            } => {
                self.mods = mods;
                self.key(play, &code, &key, down, repeat, mods, time);
            }
            InputEvent::Pointer { .. } => {
                let scale = self.scale();
                let view = self.view_rect();
                if let Some(sample) =
                    crate::input::to_core::PointerSample::of(&event, time).map(|mut sample| {
                        #[expect(clippy::cast_possible_truncation, reason = "a scale is small")]
                        let scale = scale as f32;
                        sample.x /= scale;
                        sample.y /= scale;
                        sample
                    })
                {
                    let point = PointF {
                        x: sample.x,
                        y: sample.y,
                    };
                    let sample = self.ctrl_click(sample, point);
                    let ends = matches!(
                        sample.phase,
                        crate::input::PointerPhase::Up | crate::input::PointerPhase::Cancel
                    );
                    if !self.stack.screens().is_empty() {
                        self.screen_pointer(play, sample, time);
                        self.hover_at(sample.kind.hovers().then_some(point));
                        if !ends {
                            return;
                        }
                    }
                    let mut out = pointer::Ctx {
                        play,
                        core_input: &mut self.core_input,
                        hits: &self.hits,
                        view,
                        dpr,
                        bubble_step: self.bubble_step,
                    };
                    let action = self.pointers.event(&mut out, sample);
                    self.hover_at(sample.kind.hovers().then_some(PointF {
                        x: sample.x,
                        y: sample.y,
                    }));
                    if matches!(sample.phase, crate::input::PointerPhase::Leave) {
                        self.hover_at(None);
                    }
                    if let Some(target) = action {
                        self.activate(play, target, time);
                    }
                }
            }
            InputEvent::Wheel { x, y, dy, unit, .. } => {
                let scale = self.scale_f32();
                let lines = match unit {
                    crate::input::WheelUnit::Lines => dy,
                    crate::input::WheelUnit::Pixels => dy / WHEEL_LINE / self.dpr_f32(),
                };
                let point = PointF {
                    x: x / scale,
                    y: y / scale,
                };
                if !self.screen_wheel(play, point, dy, unit, time) {
                    self.wheel(play, point, lines, time);
                }
            }
            InputEvent::Gamepad {
                index,
                ref id,
                ref buttons,
                ref axes,
            } => self.gamepad(play, index, id, buttons, axes, time),
            InputEvent::GamepadRemoved { .. } | InputEvent::Focus { .. } => {
                if matches!(event, InputEvent::Focus { active: false }) {
                    self.mods = Mods::default();
                    self.pointers.release_all(play, time);
                }
                self.core_input.to_core(play, &event, time);
            }
            InputEvent::A11yAction(request) => {
                if let Some(action) = A11yAction::from_request(&request) {
                    self.a11y_do(play, action, time);
                }
            }
        }
    }

    /// Answer E4: a mouse press with Ctrl in the game (not on a part of the HUD, with no
    /// screen open) is a right-button press, until its release. No prompt shows it.
    fn ctrl_click(
        &mut self,
        mut sample: crate::input::to_core::PointerSample,
        point: PointF,
    ) -> crate::input::to_core::PointerSample {
        use crate::input::{PointerButton, PointerKind, PointerPhase};
        let id = sample.id;
        let right = match sample.phase {
            PointerPhase::Down => {
                let take = self.mods.ctrl
                    && sample.kind == PointerKind::Mouse
                    && sample.button == PointerButton::Primary
                    && self.stack.screens().is_empty()
                    && matches!(
                        self.hits.hit_test(point).map(crate::hud::target),
                        None | Some(Some(crate::hud::HudTarget::View))
                    );
                if take {
                    self.ctrl_clicks.insert(id);
                }
                take
            }
            PointerPhase::Up | PointerPhase::Cancel => self.ctrl_clicks.remove(&id),
            _ => self.ctrl_clicks.contains(&id),
        };
        if right {
            sample.button = PointerButton::Secondary;
            sample.buttons.secondary = sample.buttons.primary;
            sample.buttons.primary = false;
        }
        sample
    }

    /// One poll of a gamepad: a Siri Remote goes through its translator first, then the
    /// screens and the core get the controls.
    fn gamepad(
        &mut self,
        play: &mut Play,
        index: u32,
        id: &str,
        buttons: &[f32],
        axes: &[f32],
        time: Duration,
    ) {
        let mut poll = self.core_input.poll_gamepad(index, buttons, axes, time);
        if self.pad_family(id).remote().is_some() {
            let context = self.remote_context(play);
            let thumb = Thumb {
                device: Device::gamepad(index),
                at: (
                    axes.first().copied().unwrap_or(0.0),
                    axes.get(1).copied().unwrap_or(0.0),
                ),
                time,
            };
            let on_tabs =
                self.screens().last() == Some(&ScreenId::Journal) && self.modal.journal.on_tabs();
            self.remote.set_heavy(on_tabs);
            let (events, commands) =
                self.remote
                    .translate(std::mem::take(&mut poll.events), thumb, context);
            poll.events = events;
            for command in commands {
                match command {
                    RemoteCommand::PauseMenu => self.open_dialog(play, DialogId::Pause, time),
                }
            }
        }
        let remote = self.pad_family(id).remote().is_some();
        let poll = self.screen_pad(play, poll, buttons, axes, remote, time);
        self.core_input.gamepad_to_core(play, &poll);
    }

    /// Where the input of a Siri Remote goes now.
    fn remote_context(&self, play: &Play) -> RemoteContext {
        if !self.stack.screens().is_empty() {
            RemoteContext::Screen
        } else if play.ui_context() == UiContext::Text {
            RemoteContext::Text
        } else {
            RemoteContext::Game
        }
    }

    /// The focus look of tvOS (decision 74): on the tvOS layout, while a Siri Remote is the
    /// input.
    fn follow_focus_look(
        &mut self,
        layout: &crate::layout::Layout,
        input: InputKind,
        time: Duration,
    ) {
        if self.focus_moved.0 != self.focus {
            self.focus_moved = (self.focus, time);
        }
        let remote = input == InputKind::Gamepad && self.has_remote();
        self.focus_look =
            (layout.kind == crate::layout::LayoutKind::TvRails && remote).then(|| {
                crate::focus_look::FocusLook {
                    pull: self.remote.pull(),
                    rise: crate::focus_look::FocusLook::rise_after(
                        time.saturating_sub(self.focus_moved.1),
                    ),
                }
            });
    }

    /// The gamepad of the player is a Siri Remote.
    fn has_remote(&self) -> bool {
        self.pad_family(self.tracker.gamepad_id())
            .remote()
            .is_some()
    }

    /// The player uses a Siri Remote now.
    fn remote_in_use(&self) -> bool {
        self.input() == InputKind::Gamepad && self.has_remote()
    }

    /// Whether push mode of the Siri Remote is on.
    #[must_use]
    pub const fn remote_push_mode(&self) -> bool {
        self.remote.push_mode()
    }

    /// An action of the accessibility adapter: the same as
    /// `event(play, InputEvent::A11yAction(request), time)`.
    pub fn a11y_action(&mut self, play: &mut Play, request: ActionRequest, time: Duration) {
        self.event(play, InputEvent::A11yAction(request), time);
    }

    /// Runs the game to `time`, and counts a new game picture when it changed. A screen
    /// covers the game with its blur: the picture waits under it, as the game is paused,
    /// so that the GPU does not blur it again in each frame. A toggle of Options can change
    /// the look of the game under the screen.
    fn next_game_picture(&mut self, play: &mut Play, time: Duration) {
        if play.advance_to(time) {
            self.held_picture = true;
        }
        let toggled = play.toggles() != self.toggles;
        if toggled || (self.held_picture && self.screens().is_empty()) {
            self.toggles = play.toggles();
            self.held_picture = false;
            self.game_frame += 1;
            self.upload = true;
        }
    }

    /// The item name, the banner "Game saved" and "Seed copied" end at their time.
    fn end_timers(&mut self, time: Duration) {
        if self.tooltip.is_some_and(|(_, end)| time >= end) {
            self.tooltip = None;
        }
        if self
            .banner
            .is_some_and(|(start, _)| time >= start + SAVED_TIME)
        {
            self.banner = None;
        }
        self.end_seed_copied(time);
        self.tick_options(time);
    }

    /// Runs the game to `time` and makes the frame.
    pub fn frame(&mut self, play: &mut Play, time: Duration) -> FrameOut {
        play.count_frame(time);
        self.core_input.play_area.tick(play, time);
        for event in self.remote.tick(time) {
            play.control(event);
        }
        self.follow_skin(play);
        self.next_game_picture(play, time);
        self.follow_language(play);
        self.follow_screens(play, time);
        self.read_one_save(play);
        self.prepare_terrains(play);
        self.end_timers(time);
        self.glide(play, time);
        let mut requests = std::mem::take(&mut self.requests);
        if self.upload && self.window.is_some() {
            self.upload = false;
            self.make_game_ring(play);
            requests.push(HostRequest::UploadGamePicture);
        }
        let cursor = self.cursor(play);
        let scale = self.scale();
        let Some(window) = self.window.clone() else {
            return FrameOut::no_scene(scale, cursor, requests);
        };
        let mut state = self.hud_state(play, time);
        state.game_frame = self.game_frame;
        state.game_walls = (!self.walls.1.is_empty()).then(|| GameWalls {
            walls: self.walls.1.clone(),
        });
        self.follow_focus_look(&window.layout, state.input, time);
        let screens = self.screens_view(play);
        // A look that comes or goes puts the items of the lifted controls in other parts.
        let unchanged = self.shown_look.is_some() == self.focus_look.is_some()
            && self
                .previous
                .as_ref()
                .is_some_and(|(_, old_state, old_layout, old_screens)| {
                    *old_state == state && *old_layout == window.layout && *old_screens == screens
                });
        if unchanged {
            let (scene, damage) = self.lift_only(device_size(&window.layout.viewport)).unzip();
            let lifted = scene.is_some();
            let warm = self.warm_scene(play, &window, state.input, time, lifted, &mut requests);
            return FrameOut {
                scene,
                damage: damage.unwrap_or_default(),
                warm,
                ..FrameOut::no_scene(scale, cursor, requests)
            };
        }
        let out = if window.too_small {
            hud::build_too_small(&window.layout.viewport, self.painter.as_ref())
        } else {
            let mut out = hud::build_kept(
                &state,
                &window.layout,
                self.painter.as_ref(),
                &mut self.hud_cache,
            );
            self.build_screens(&mut out, play, &window.layout, &state);
            hud::paused::raise_saved(&mut out.parts);
            // A screen with its own focus (the journal) sets it in its build: its lift
            // starts to rise in this frame, not fully lifted for one frame.
            self.follow_focus_look(&window.layout, state.input, time);
            out
        };
        // The tiles and pictures of this scene, before its draw.
        if self.take_in_tiles(&state) {
            requests.push(HostRequest::UploadTiles);
        }
        requests.append(&mut self.requests);
        let a11y = self.a11y_update(&out, &window.layout);
        self.bubble_step = out.bubble_step;
        self.hits = out.hits.iter().copied().collect();
        let (width, height) = device_size(&window.layout.viewport);
        let scene = Arc::new(Scene {
            width,
            height,
            parts: self.resolve_lifts(out.parts),
        });
        let damage = match &self.previous {
            Some((old, ..)) => scene.damage_since(old),
            None => Damage::full(width, height),
        };
        let warm = self.warm_scene(play, &window, state.input, time, true, &mut requests);
        // A screen that keeps its own focus (the journal) drew its new focus in this build.
        // When this build started with the focus of its last build, the HUD drew no focus of
        // its own, so the next frame needs no build for the new focus: on the Apple TV HD
        // each move of the focus in the journal built it twice.
        let built_focus = self.modal.own_focus;
        if let Some(modal::OwnFocus(focus)) = built_focus
            && self.modal.last_own_focus == Some(modal::OwnFocus(state.focus))
        {
            state.focus = focus;
        }
        self.modal.last_own_focus = built_focus;
        self.previous = Some((Arc::clone(&scene), state, window.layout, screens));
        FrameOut {
            scene: Some(scene),
            damage,
            scale,
            cursor,
            requests,
            a11y,
            warm,
        }
    }

    /// The built `parts` with their lifted controls in the lift part; keeps them as built
    /// for [`Self::lift_only`].
    fn resolve_lifts(&mut self, mut parts: Vec<crate::Part>) -> Vec<crate::Part> {
        self.paint(&mut parts);
        self.lifts = crate::focus_look::lifts(&parts);
        crate::focus_look::resolve(&mut parts, self.focus_look);
        self.shown_look = self.focus_look;
        let pause = matches!(self.screens(), [ScreenId::Dialog(DialogId::Pause)]);
        self.keep_pictures(&mut parts, pause);
        split_backdrops(&mut parts);
        self.raise_frame_graph(&mut parts);
        parts
    }

    /// Puts the items of the journal parts, and with `pause` of the pause menu, in a layer
    /// with a cache key from their content (after the blur, which reads the parts under
    /// it): the GPU keeps the picture of each key ([`crate::Layer::cache`]), and draws it
    /// in the warm-ups (`Self::warm_journal`, `Self::warm_pause`). A new section then
    /// draws as one picture: on the Apple TV HD it took 40 to 60 ms to draw. The frame
    /// that opens the pause menu then draws its panel from the picture. Options and the
    /// dialogs have a picture only of the state that `Self::warm_dialog` drew: a picture of
    /// each move of the focus would be more work than its draw.
    pub(super) fn keep_pictures(&mut self, parts: &mut [crate::Part], pause: bool) {
        use crate::screens::journal_view::{CHROME_PART, PART};
        for part in parts.iter_mut().filter(|part| {
            part.id == CHROME_PART
                || part.id == PART
                || (pause && part.id == modal::PAUSE_PART)
                || self.modal.shows_warm_dialog(part)
        }) {
            let start = over_backdrop(&part.items);
            if start >= part.items.len() {
                continue;
            }
            // The part of a dialog has the id of its place in the stack: over the game in the
            // warm-up, also over Options when it opens.
            let id = modal::picture_part(part.id);
            let key = self.picture_keys.key(id, &part.items[start..]);
            part.items.insert(
                start,
                crate::DrawItem::PushLayer(crate::Layer {
                    opacity: u8::MAX,
                    filter: None,
                    cache: Some(key),
                    transform: None,
                    fade: None,
                }),
            );
            part.items.push(crate::DrawItem::PopLayer);
        }
    }

    /// Over a screen, the frame graph goes on top of all ([`crate::hud::frame_graph::raise`]).
    fn raise_frame_graph(&self, parts: &mut Vec<crate::Part>) {
        if !self.screens().is_empty() {
            crate::hud::frame_graph::raise(parts);
        }
    }

    /// Only the focus look can have changed since the last build, and it was on and stays
    /// on: the last scene with the new lifted part, or `None` when there is nothing new to
    /// draw. The other parts are as they were; the host has drawn the last scene and let it
    /// go, so its parts move into the new scene with no copy (on the Apple TV HD the copy,
    /// the compare and the drop of all parts were a third of the UI work of a rise frame).
    fn lift_only(&mut self, (width, height): (u32, u32)) -> Option<(Arc<Scene>, Damage)> {
        use crate::focus_look::{PART, lift_part};
        if self.shown_look == self.focus_look {
            return None;
        }
        self.shown_look = self.focus_look;
        let new = lift_part(&self.lifts, self.focus_look?);
        let over_screen = !self.screens().is_empty();
        let previous = self.previous.as_mut()?;
        let shown = previous.0.parts.iter().any(|part| part.id == PART);
        if (previous.0.width, previous.0.height) != (width, height) || (new.is_none() && !shown) {
            return None;
        }
        let mut scene = Arc::unwrap_or_clone(std::mem::take(&mut previous.0));
        let at = scene.parts.iter().position(|part| part.id == PART);
        let old = at.map(|at| scene.parts.remove(at));
        let mut damage = Damage::default();
        if old != new {
            for part in old.iter().chain(&new) {
                damage.add(part.bounds);
            }
        }
        if let Some(new) = new {
            scene.parts.insert(at.unwrap_or(scene.parts.len()), new);
            if over_screen {
                crate::hud::frame_graph::raise(&mut scene.parts);
            }
        }
        damage.clip(scene.rect());
        let scene = Arc::new(scene);
        previous.0 = Arc::clone(&scene);
        Some((scene, damage))
    }

    /// The scene of [`FrameOut::warm`] (see `Ui::warm_pause`, `Ui::warm_dialog` and
    /// `Ui::warm_journal`), at the size of the scenes of `window`. Over a screen, none in a
    /// frame that draws (`drawn`: a new scene, or the rise of a lift): the build of the
    /// warm-up would add to a frame of input or of an animation.
    fn warm_scene(
        &mut self,
        play: &Play,
        window: &WindowLayout,
        input: InputKind,
        time: Duration,
        drawn: bool,
        requests: &mut Vec<HostRequest>,
    ) -> Option<Scene> {
        let over_options = self.screens() == [ScreenId::Options];
        if !over_options {
            self.modal.options_rest = warm_dialogs::OptionsRest::default();
        }
        if window.too_small || (drawn && !self.screens().is_empty()) {
            return None;
        }
        // The first frames of a world are slow on the Apple TV HD for other work: the Metal
        // threads end the first frame, and the kernel compresses memory. A warm-up step of
        // 2 ms there took 7 to 20 ms.
        let seed = play.world_seed();
        if self.screens().is_empty() && self.modal.warm_from.is_none_or(|(world, _)| world != seed)
        {
            self.modal.warm_from = Some((seed, time));
        }
        let (_, from) = self.modal.warm_from?;
        if time.saturating_sub(from) < modal::WARM_AFTER {
            return None;
        }
        let (width, height) = device_size(&window.layout.viewport);
        if over_options
            && let Some(parts) = self.warm_under_dialog(play, &window.layout, input, time)
        {
            return Some(Scene {
                width,
                height,
                parts,
            });
        }
        if let Some(parts) = self.warm_pause(play, &window.layout, input, (width, height)) {
            return Some(Scene {
                width,
                height,
                parts,
            });
        }
        let ready = if over_options {
            self.modal.options_rest.is_over()
        } else {
            self.journal_is_warm(play, (width, height))
        };
        let after_journal = if ready {
            &warm_dialogs::AFTER_JOURNAL[..]
        } else {
            &[]
        };
        for &screen in std::iter::once(&ScreenId::Options).chain(after_journal) {
            let key = ((width, height), input);
            match self.warm_dialog(screen, play, &window.layout, key, time, requests) {
                warm_dialogs::WarmUp::Waits => return None,
                warm_dialogs::WarmUp::Draws(parts) => {
                    return Some(Scene {
                        width,
                        height,
                        parts,
                    });
                }
                warm_dialogs::WarmUp::Done => {}
            }
        }
        let mut parts = self.warm_journal(play, &window.layout, input, (width, height), time)?;
        self.put_under_pause_parts(&mut parts);
        let tiles = std::mem::take(&mut self.modal.warm_tiles);
        if self.take_in(tiles) && !requests.contains(&HostRequest::UploadTiles) {
            requests.push(HostRequest::UploadTiles);
        }
        Some(Scene {
            width,
            height,
            parts,
        })
    }

    /// Over the pause menu, puts the shown parts under its blur (the paused game) under the
    /// warm-up `parts` of the journal, with the blur of the journal in a part of its own: the
    /// journal opens over the same game, and the renderer draws the game with that blur
    /// before it opens (`GpuRenderer::next_level`).
    fn put_under_pause_parts(&self, parts: &mut Vec<crate::Part>) {
        let Some((shown, ..)) = &self.previous else {
            return;
        };
        if !matches!(self.screens(), [ScreenId::Dialog(DialogId::Pause)]) {
            return;
        }
        let under = shown
            .parts
            .iter()
            .position(|part| matches!(part.items.first(), Some(crate::DrawItem::Backdrop(_))))
            .unwrap_or(0);
        if under > 0 {
            parts.splice(0..0, shown.parts[..under].iter().cloned());
            split_backdrops(parts);
        }
    }

    /// With `on` false the frames make no accessibility updates (`FrameOut::a11y`): for a
    /// host with no screen reader, as the tree of a frame took 0.6 ms on the Apple TV HD.
    /// The full tree (`Self::a11y_full_tree`) stays; the first update after `on` is full.
    pub fn set_a11y_updates(&mut self, on: bool) {
        if on && !self.a11y_updates {
            self.a11y = A11yTree::new();
        }
        self.a11y_updates = on;
    }

    /// The full accessibility tree, for the first update of an adapter
    /// (`ActivationHandler::request_initial_tree`). `None` before the first scene.
    pub fn a11y_full_tree(&mut self) -> Option<TreeUpdate> {
        let root = self.last_root.as_ref()?;
        let focus = self.focus.filter(|&id| contains(root, id));
        self.a11y.full_update(root, focus).ok()
    }

    /// Makes the ring picture for the host, and the walls of the ring.
    fn make_game_ring(&mut self, play: &Play) {
        self.game_ring = if self.ring_steps {
            play.play_area_tiles().ok().map(GameRing::Steps)
        } else {
            play.play_area_ring(false).ok().map(GameRing::Picture)
        };
        let canvas = self.play_canvas();
        let walls = match (&canvas, &self.game_ring) {
            (Some(canvas), Some(ring)) => {
                let (style, zone) = ring.style_zone();
                ring_walls(canvas, style, zone)
            }
            _ => Vec::new(),
        };
        self.walls = (canvas, walls);
        let second_canvas = self.second_canvas();
        if let Some(view) = self.second.as_mut() {
            view.walls = match (&second_canvas, &self.game_ring) {
                (Some(canvas), Some(ring)) => {
                    let (style, zone) = ring.style_zone();
                    ring_walls(canvas, style, zone)
                }
                _ => Vec::new(),
            };
        }
    }

    /// The ring picture for [`HostRequest::UploadGamePicture`]: `None` after the first call
    /// or when the game data lacks a tile.
    pub fn take_game_ring(&mut self) -> Option<GameRing> {
        self.game_ring.take()
    }

    /// With `on`, [`Self::take_game_ring`] gives the steps that draw the ring on a GPU
    /// ([`GameRing::Steps`]) in place of the picture: for a host with a GPU renderer.
    pub const fn set_ring_steps(&mut self, on: bool) {
        self.ring_steps = on;
    }

    /// The texture id of the current game picture, for a host that makes the picture itself
    /// (the play area with its fog ring).
    #[must_use]
    pub const fn game_view_texture(&self) -> TextureId {
        TextureId::GameView {
            frame: self.game_frame,
        }
    }

    /// The current game picture. `None` when the game data lacks a tile.
    #[must_use]
    pub fn game_picture(&self, play: &Play) -> Option<GamePicture> {
        let picture = play.play_area(false).ok()?;
        Some(GamePicture {
            texture: self.game_view_texture(),
            width: u32::try_from(picture.width).ok()?,
            height: u32::try_from(picture.height).ok()?,
            rgba: picture.rgba,
        })
    }

    /// The atlas of the item tiles for [`TextureId::Tiles`], for a new renderer: 32 × 32
    /// tiles, [`hud::TILES_PER_ROW`] in each row, at [`hud::tile_source`]. Each tile of the
    /// game has a place, so the atlas keeps its size when tiles come in
    /// ([`Self::take_new_tiles`]). Only the tiles that the HUD showed have pixels; the rest is
    /// transparent. `None` when the game has no tiles.
    #[must_use]
    pub fn tile_atlas(&self, play: &Play) -> Option<GamePicture> {
        let count = u32::try_from(play.game().tiles.len())
            .ok()
            .filter(|&count| count > 0)?;
        let width = hud::TILES_PER_ROW * crate::layout::GAME_TILE;
        let height = count.div_ceil(hud::TILES_PER_ROW) * crate::layout::GAME_TILE;
        let row_bytes = width as usize * 4;
        let mut rgba = vec![0; row_bytes * height as usize];
        for ((x, y), tile) in self
            .atlas_tiles
            .iter()
            .filter_map(|&tile| tile_part(play, tile))
        {
            let tile_row = tile.width as usize * 4;
            for (row, line) in tile.rgba.chunks_exact(tile_row).enumerate() {
                let start = (y as usize + row) * row_bytes + x as usize * 4;
                if let Some(place) = rgba.get_mut(start..start + tile_row) {
                    place.copy_from_slice(line);
                }
            }
        }
        Some(GamePicture {
            texture: TextureId::Tiles,
            width,
            height,
            rgba,
        })
    }

    /// Puts the tiles of the HUD and of the screens that the atlas does not have yet into
    /// it. True when a tile came in.
    fn take_in_tiles(&mut self, state: &HudState) -> bool {
        let mut tiles = atlas_tiles(state);
        tiles.extend(&self.modal.screen_tiles);
        self.take_in(tiles)
    }

    /// Puts `tiles` that the atlas does not have yet into it. True when a tile came in.
    fn take_in(&mut self, mut tiles: Vec<u16>) -> bool {
        tiles.retain(|tile| self.atlas_tiles.binary_search(tile).is_err());
        tiles.sort_unstable();
        tiles.dedup();
        if tiles.is_empty() {
            return false;
        }
        self.atlas_tiles.extend(&tiles);
        self.atlas_tiles.sort_unstable();
        self.atlas_new.extend(tiles);
        true
    }

    /// The tiles that came into the atlas since the last call (a frame with
    /// [`HostRequest::UploadTiles`]), each with the place of its top left corner in
    /// [`Self::tile_atlas`]: the host puts each one into the atlas that it has.
    pub fn take_new_tiles(&mut self, play: &Play) -> Vec<((u32, u32), GamePicture)> {
        std::mem::take(&mut self.atlas_new)
            .into_iter()
            .filter_map(|tile| tile_part(play, tile))
            .collect()
    }

    /// Debug (web): with `Some(kind)`, the UI acts as on tvOS (layout T1) and each gamepad
    /// stands in for a Siri Remote of `kind`: A is the press, X is Play/Pause, Start is
    /// Back or MENU, and the D-pad and the left stick are the directions.
    pub fn set_tv_stand_in(&mut self, remote: Option<RemoteKind>) {
        self.tv_stand_in = remote;
        self.lay_out();
    }

    /// The HUD of this frame at `time`, with the roll of the health percent.
    fn hud_state(&mut self, play: &Play, time: Duration) -> HudState {
        let mut state = state::hud_state(play, self);
        let percent =
            crate::hud_geometry::health_state(state.health_level, state.health_points).percent;
        state.health_roll = self.health_roller.update(percent, time);
        state.frame_graph = self.frame_graph(play, time);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a part from 0 to 1 in steps of 5 %"
        )]
        let hold = self
            .remote
            .push_hold(time)
            .map(|part| (part * 20.0).round() as u8 * 5);
        state.push_hold = hold;
        state.saved = self.banner.map(|(start, text)| {
            hud::paused::saved_look(text, time.saturating_sub(start), SAVED_TIME)
        });
        state
    }

    /// The frame graph in debug mode with [`Toggle::FrameStats`]. It changes at most each
    /// [`FRAME_GRAPH_STEP`], so that the graph does not draw the HUD again in each frame.
    /// Over a screen it is the top part ([`crate::hud::frame_graph::raise`]), and its game
    /// place stays as it was: the place text (with the tick, which goes on under the journal)
    /// is in the inventory under the blur, and a change there draws the whole screen again.
    fn frame_graph(&mut self, play: &Play, time: Duration) -> Option<FrameGraph> {
        if !(play.debug_mode() && play.toggles().is_on(Toggle::FrameStats)) {
            self.frame_graph = None;
            return None;
        }
        let due = self
            .frame_graph
            .as_ref()
            .is_none_or(|(at, _)| time.saturating_sub(*at) >= FRAME_GRAPH_STEP);
        if due {
            let mut graph = FrameGraph::new(play);
            if let Some((_, old)) = &self.frame_graph
                && !self.screens().is_empty()
            {
                graph.place = old.place;
            }
            self.frame_graph = Some((time, graph));
        }
        self.frame_graph.as_ref().map(|(_, graph)| graph.clone())
    }

    /// The symbols and the translation of the gamepad with the id `pad_id`.
    fn pad_family(&self, pad_id: &str) -> PadFamily {
        if let Some(kind) = self.tv_stand_in {
            return kind.family();
        }
        let mut last = self.last_pad_family.borrow_mut();
        if last.0 != pad_id || pad_id.is_empty() {
            *last = (pad_id.to_owned(), self.platform.pad_family(pad_id));
        }
        last.1
    }

    /// Tells the languages of the system, most preferred first (BCP 47 tags, as `es-ES`):
    /// the UI uses the first that it has, or English, when the language is automatic and
    /// the UI does not have the language of the game files.
    pub fn set_system_languages<S: AsRef<str>>(&mut self, tags: &[S]) {
        self.system_language = da_i18n::Language::negotiate(tags);
    }

    /// The language of the automatic choice: the one of the game files, or of the system.
    fn automatic_language(&self, play: &Play) -> da_i18n::Language {
        play.game_language().unwrap_or(self.system_language)
    }

    /// Uses the language that the player chose ([`Play::language_choice`]). After a change, the layout is new (the texts have other widths) and the
    /// next frame draws all again.
    fn follow_language(&mut self, play: &Play) {
        let language = play
            .language_choice()
            .language(self.automatic_language(play));
        if language != da_i18n::current() {
            da_i18n::set_current(language);
            self.lay_out();
            self.draw_all_again();
        }
    }

    /// The next frame gives full scenes.
    pub(super) fn draw_all_again(&mut self) {
        self.previous = None;
        if let Some(view) = self.second.as_mut() {
            view.draw_again();
        }
    }

    #[must_use]
    pub const fn skin(&self) -> Skin {
        self.skin
    }

    fn follow_skin(&mut self, play: &Play) {
        let skin = Skin::of(play.game_kind());
        da_i18n::set_words(skin.words());
        if skin != self.skin {
            self.skin = skin;
            // The list of the saves can come before the first frame: its marks of the game in
            // play are then those of the default game.
            self.modal.dialogs.set_game_in_play(play.game_kind());
            self.requests.push(HostRequest::ListSaves);
            self.lay_out();
            self.draw_all_again();
            self.upload = true;
        }
    }

    fn lay_out(&mut self) {
        let Some(viewport) = self.viewport else {
            return;
        };
        let device = self.device_window(viewport);
        let external = self.external_window();
        let pad_plays = self.input() == InputKind::Gamepad && !self.tracker.touch();
        self.on_external = pad_plays
            && external
                .as_ref()
                .is_some_and(|window| window.layout.is_supported());
        let (window, second) = match external {
            Some(external) if self.on_external => (external, Some(device)),
            external => (device, external),
        };
        if self.window.as_ref() != Some(&window) {
            self.window = Some(window);
            self.upload = true;
            self.pointers.forget();
        }
        if self.second.as_ref().map(|view| &view.window) != second.as_ref() {
            self.second = second.map(second_screen::SecondView::new);
            self.upload = true;
        }
    }

    /// The layout of the screen of the device.
    fn device_window(&self, viewport: Viewport) -> WindowLayout {
        let touch = self.tracker.touch();
        let tv = self.platform == Platform::TvOs || self.tv_stand_in.is_some();
        let mut viewport = viewport.with_touch(touch).with_tv(tv).with_skin(self.skin);
        if self.tv_stand_in.is_some() {
            // The TV debug switch keeps the tvOS safe area free, as an Apple TV (answer D13).
            let safe = viewport.safe_area;
            viewport = viewport.with_safe_area(crate::layout::Insets {
                top: safe.top.max(TV_SAFE_AREA.top),
                right: safe.right.max(TV_SAFE_AREA.right),
                bottom: safe.bottom.max(TV_SAFE_AREA.bottom),
                left: safe.left.max(TV_SAFE_AREA.left),
            });
        }
        let mut window = window_layout(viewport, self.continue_smaller);
        let pad_on_touch_screen = self.tracker.touch_screen() && !touch;
        if pad_on_touch_screen {
            let phone = crate::layout::phone_pad_layout(viewport);
            if phone.is_supported() {
                window = crate::layout::WindowLayout {
                    layout: phone,
                    scale: 1.0,
                    too_small: false,
                };
            }
        }
        if window.too_small && pad_on_touch_screen {
            // A gamepad or a key on a phone: the touch layout, with no touch controls.
            window = window_layout(viewport.with_touch(true), self.continue_smaller);
            window
                .layout
                .hide_touch_controls(self.input() == InputKind::Keyboard);
        }
        window
    }

    fn dpr(&self) -> f64 {
        self.layout().map_or(1.0, |layout| layout.viewport.dpr)
    }

    #[expect(clippy::cast_possible_truncation, reason = "a DPR is small")]
    fn dpr_f32(&self) -> f32 {
        self.dpr() as f32
    }

    fn scale(&self) -> f64 {
        self.window.as_ref().map_or(1.0, |window| window.scale)
    }

    #[expect(clippy::cast_possible_truncation, reason = "a scale is small")]
    fn scale_f32(&self) -> f32 {
        self.scale() as f32
    }

    /// The clear view on the surface, in device px, or `None` without a play area.
    #[must_use]
    pub fn view_rect(&self) -> Option<crate::IntRect> {
        let layout = self.layout()?;
        if !layout.is_supported() || self.window.as_ref().is_some_and(|w| w.too_small) {
            return None;
        }
        Some(layout.rects.view?.to_device(layout.viewport.dpr))
    }

    fn hover_at(&mut self, point: Option<PointF>) {
        self.hover_point = point;
        self.hover.update(&self.hits, point);
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the fields of one key event and the core"
    )]
    fn key(
        &mut self,
        play: &mut Play,
        code: &str,
        key: &str,
        down: bool,
        repeat: bool,
        mods: Mods,
        time: Duration,
    ) {
        let (key_code, _) = w3c_key(code, key);
        let screen_key = ScreenKey {
            code: key_code,
            down,
            repeat,
            modifiers: da_frontend::KeyModifiers {
                ctrl: mods.ctrl,
                alt: mods.alt,
                shift: mods.shift,
            },
        };
        if self.cheat_key(play, screen_key, key, time) || self.screen_key(play, screen_key, time) {
            return;
        }
        if down {
            if self.stack.top().is_some() {
                let route = self.stack.key_down(play, time, &screen_key, |_, _| false);
                if route != KeyRoute::Game {
                    return;
                }
            }
        } else if let Some(key_code) = key_code {
            let screen_used = self.release_screen_key(key_code);
            if self.stack.key_up(key_code) || screen_used {
                return;
            }
        }
        self.core_input.key(play, code, key, down, time);
    }

    fn wheel(&mut self, play: &mut Play, point: PointF, lines: f32, time: Duration) {
        match self.hits.hit_test(point).and_then(hud::target) {
            Some(HudTarget::Item(_)) => self.scroll_inventory(lines * WHEEL_LINE),
            Some(HudTarget::BubbleContinue) if lines != 0.0 => {
                let action = if lines < 0.0 {
                    UiAction::ScrollUp
                } else {
                    UiAction::ScrollDown
                };
                press(play, action, time);
            }
            _ => {
                let inventory = self.hits.region(hud::widget_id::INVENTORY).map(|r| r.shape);
                if inventory.is_some_and(|shape| shape.contains(point)) {
                    self.scroll_inventory(lines * WHEEL_LINE);
                }
            }
        }
    }

    fn scroll_inventory(&mut self, delta: f32) {
        self.inventory_scroll = (self.inventory_scroll + delta).max(0.0);
    }

    /// A click on a HUD element (pointer or accessibility layer).
    fn activate(&mut self, play: &mut Play, target: HudTarget, time: Duration) {
        match target {
            HudTarget::Item(index) => {
                play.select_item(index);
                self.tooltip = Some((index, time + TOOLTIP_TIME));
            }
            HudTarget::Sound => {
                play.set_muted(!play.muted());
            }
            HudTarget::BubbleContinue => press(play, UiAction::Interact, time),
            HudTarget::Attack => {
                let action = if play.ui_context() == UiContext::Text {
                    UiAction::Interact
                } else {
                    UiAction::Attack
                };
                press(play, action, time);
            }
            HudTarget::ContinueSmaller => {
                self.continue_smaller = true;
                self.lay_out();
            }
            HudTarget::Options => self.open_screen(play, ScreenId::Options, time),
            HudTarget::Paused => play.set_paused(false, time),
            HudTarget::MapButton => self.open_map(play, time),
            HudTarget::JournalButton => self.open_screen(play, ScreenId::Journal, time),
            HudTarget::View | HudTarget::Weapon | HudTarget::WalkPad => {}
        }
    }

    fn a11y_do(&mut self, play: &mut Play, action: A11yAction, time: Duration) {
        if self.page_a11y(play, &action, time) {
            return;
        }
        match action {
            A11yAction::Activate(id) => {
                if self.press_screen(play, id, time) {
                    return;
                }
                if let Some(target) = hud::target(id) {
                    self.activate(play, target, time);
                }
            }
            A11yAction::Focus(id) => self.focus = Some(id),
            A11yAction::Scroll { id, direction, .. } => {
                let down = matches!(direction, ScrollDirection::Down | ScrollDirection::Right);
                match hud::target(id) {
                    Some(HudTarget::BubbleContinue) => {
                        let action = if down {
                            UiAction::ScrollDown
                        } else {
                            UiAction::ScrollUp
                        };
                        press(play, action, time);
                    }
                    _ if id == hud::widget_id::INVENTORY => {
                        self.scroll_inventory(if down { WHEEL_LINE } else { -WHEEL_LINE });
                    }
                    _ => {}
                }
            }
            A11yAction::Increment(_)
            | A11yAction::Decrement(_)
            | A11yAction::SetValue { .. }
            | A11yAction::ScrollIntoView(_) => {}
        }
    }

    fn a11y_update(&mut self, out: &HudOut, layout: &Layout) -> Option<TreeUpdate> {
        let root = root_node(out, layout);
        if self.focus.is_some_and(|id| !contains(&root, id)) {
            self.focus = None;
        }
        let update = self
            .a11y_updates
            .then(|| self.a11y.update(&root, self.focus).ok().flatten())
            .flatten();
        self.last_root = Some(root);
        update
    }

    /// The control `id` is disabled in the last accessibility tree.
    fn is_disabled(&self, id: WidgetId) -> bool {
        self.last_root
            .as_ref()
            .and_then(|root| find(root, id))
            .is_some_and(|node| node.disabled)
    }

    /// The next part of the glides of scrolls after a finger lifted (`input::fling`).
    fn glide(&mut self, play: &mut Play, time: Duration) {
        self.glide_screen(play, time);
        let (view, dpr) = (self.view_rect(), self.dpr());
        let mut ctx = pointer::Ctx {
            play,
            core_input: &mut self.core_input,
            hits: &self.hits,
            view,
            dpr,
            bubble_step: self.bubble_step,
        };
        self.pointers.glide_bubble(&mut ctx, time);
    }

    fn hovers_item_in_view(&self, play: &Play) -> bool {
        let (Some(point), Some(view)) = (self.hover_point, self.view_rect()) else {
            return false;
        };
        if !view.contains(point) {
            return false;
        }
        let (x, y) = crate::input::play_point::play_area_pixel(point.x, point.y, view);
        play.item_at(x, y)
    }

    fn cursor(&self, play: &Play) -> Cursor {
        if play.hides_cursor() {
            return Cursor::Hidden;
        }
        if self.hover.current().is_some_and(|id| self.is_disabled(id)) {
            return Cursor::NotAllowed;
        }
        if !self.stack.screens().is_empty() {
            return if self.hovers_screen_control() {
                Cursor::Hand
            } else {
                Cursor::Arrow
            };
        }
        let map_available = play.has_map();
        match self.hover.current().and_then(hud::target) {
            Some(HudTarget::View) | None if self.hovers_item_in_view(play) => Cursor::Grab,
            Some(HudTarget::View | HudTarget::Weapon) | None => Cursor::Arrow,
            Some(HudTarget::MapButton) if !map_available => Cursor::NotAllowed,
            Some(_) => Cursor::Hand,
        }
    }
}

/// Starts and ends `action` at once, as a button of the UI.
fn press(play: &mut Play, action: UiAction, time: Duration) {
    for change in [Change::Down, Change::Up] {
        play.input(Transition {
            device: BUTTON_DEVICE,
            action: action.play_action(),
            change,
            time,
        });
    }
}

fn device_size(viewport: &Viewport) -> (u32, u32) {
    let size = |points: f64| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a screen size is small and not negative"
        )]
        let px = (points * viewport.dpr).round().max(0.0) as u32;
        px
    };
    (size(viewport.width), size(viewport.height))
}

/// The root of the accessibility tree: the window, with the HUD nodes.
fn root_node(out: &HudOut, layout: &Layout) -> A11yNode {
    let (width, height) = device_size(&layout.viewport);
    let mut root = A11yNode::new(WidgetId::ROOT, A11yRole::Window)
        .with_name("Desktop Stories")
        .with_children(out.a11y.iter().cloned());
    root.bounds = Some(crate::IntRect::new(0, 0, width, height));
    root
}

fn contains(node: &A11yNode, id: WidgetId) -> bool {
    node.id == id || node.children.iter().any(|child| contains(child, id))
}

fn find(node: &A11yNode, id: WidgetId) -> Option<&A11yNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}

/// The item tiles that the HUD of `state` shows, sorted: the inventory, the weapon and the
/// map tile of the map button.
/// The picture of `tile` and the place of its top left corner in [`Ui::tile_atlas`].
fn tile_part(play: &Play, tile: u16) -> Option<((u32, u32), GamePicture)> {
    let picture = play.item_picture(tile).ok()?;
    let at = hud::tile_source(tile);
    Some((
        (at.x.unsigned_abs(), at.y.unsigned_abs()),
        GamePicture {
            texture: TextureId::Tiles,
            width: u32::try_from(picture.width).ok()?,
            height: u32::try_from(picture.height).ok()?,
            rgba: picture.rgba,
        },
    ))
}

fn atlas_tiles(state: &HudState) -> Vec<u16> {
    let mut tiles: Vec<u16> = state
        .items
        .iter()
        .chain(&state.weapon)
        .map(|item| item.tile)
        .chain([state.map_tile])
        .chain(
            state
                .bubble
                .iter()
                .flat_map(|bubble| crate::mention::marked(&bubble.text))
                .filter_map(|(_, mention)| mention.tile),
        )
        .collect();
    tiles.sort_unstable();
    tiles.dedup();
    tiles
}

/// The parts of the blurs of the screens: [`BACKDROP_PART`] and the count of the blurs under
/// it. All screens at one place have the same blur, so a change of the screen keeps it.
const BACKDROP_PART: u32 = 10_000;

/// Puts the blur at the start of a screen part (`sheet::backdrop`) in a part of its own,
/// before it: the GPU then keeps the blurred picture, and a move of the focus in the
/// screen draws only the screen over it (on the Apple TV HD the blur took most of the
/// time of a frame).
fn split_backdrops(parts: &mut Vec<crate::Part>) {
    let mut index = 0;
    let mut blurs = 0;
    while index < parts.len() {
        let part = &mut parts[index];
        blurs += u32::from(part.id.0 >= BACKDROP_PART);
        if part.items.len() > 1
            && let Some(crate::DrawItem::Backdrop(backdrop)) = part.items.first()
        {
            let bounds = backdrop.rect;
            let blur = crate::Part {
                id: crate::PartId(BACKDROP_PART + blurs),
                bounds,
                items: vec![part.items.remove(0)],
            };
            parts.insert(index, blur);
            blurs += 1;
            index += 1;
        }
        index += 1;
    }
}

/// The index of the first item over the blurs of a screen.
fn over_backdrop(items: &[crate::DrawItem]) -> usize {
    items
        .iter()
        .rposition(|item| matches!(item, crate::DrawItem::Backdrop(_)))
        .map_or(0, |backdrop| backdrop + 1)
}
