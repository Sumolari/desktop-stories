//! The screen stack in the UI (plan sections 6.3 and 7, rules R1 to R4): Options, the
//! journal, the dialogs and the pages (Help, About) open over the HUD, the game pauses while one
//! shows, and the top screen gets the input first.
//!
//! - Keys: Options takes all key events while it is on top; under another screen, a
//!   capture of Options still eats its key (rule R2, `OptionsPage::eats_key`). The journal
//!   (`JournalScreen::key`), a page (`HelpScreen::key`, `AboutScreen::key`) or a dialog
//!   ([`Dialogs::key`]; Tab, Shift+Tab, Enter and Space move and click the focus) gets each key
//!   down first. A key that the top screen did not use goes through the bindings of the
//!   player in the context of the top screen ([`ScreenStack::ui_action`]): for example the
//!   journal key closes the journal. A key that a screen used does not go to the game: not its
//!   repeats and not its up.
//! - Gamepad: while Options is open, its capture sees each poll first and eats the control
//!   that it took (rule R2). Then the top screen: Options (directions, A, B, LB, RB), the
//!   journal (`JournalScreen::pad_down`, `pad_up`), a page (directions) and the dialogs (rule R1:
//!   Continue is gamepad A, Close is gamepad B, [`dialog_key`]). The core does
//!   not get a press that a screen used, nor its release.
//! - Pointer: while a screen is open, presses go to the top screen only.
//! - Actions of `Play::take_ui_actions` go through [`ScreenStack::ui_action`] (rules R3 and
//!   R4). The Map button and the map key open the journal on its Map section, only when
//!   the player has the map item (A57: the Map section is the only world map). "Read in
//!   People" of the Map section opens People at the talks of that zone.
//! - Requests of the core: "Guardar Mundo" gives [`HostRequest::WriteSave`] into the save that
//!   the picker chose (or a new one). A change of the
//!   synthesizer gives [`HostRequest::RetrySoundFont`]. [`UiAction::Help`] (F1, Ctrl+U)
//!   opens the Help page.
//! - The actions of the menus of the original ([`UiAction::MENU`], the Ctrl keys) work while
//!   no screen shows (see [`Ui::menu_action`]). In a dialog with a Save or Open link, the
//!   keys of `SaveGame` and `OpenGame` press the link.
//! - Pictures: [`HostRequest::UploadPicture`] for a help picture, the first time
//!   that the help shows it.
//!
//! [`ScreenStack::ui_action`]: crate::screens::ScreenStack::ui_action

use std::cell::Cell;
use std::time::Duration;

use da_engine::Cheat;
use da_engine::world_file::is_of;
use da_formats::GameKind;
use da_frontend::{
    BindingTable, Chord, JournalEntry, MAX_VOLUME, Play, Request, Speaker, Synthesizer, UiAction,
    Volume, WorldSummary,
};
use da_input::{
    Change, Control, ControlKind, Device, Direction8, GamepadButton, GamepadStyle, KeyCode, Stick,
};

use super::cheats::{TypedCheat, cheat_banner};
use super::{GamePicture, HostRequest, SoundFontNote, Ui};
use crate::dialogs::ShareState;
use crate::saves::{ChosenSave, SaveFile, SavePicture};
use crate::screens::dialog_view::icon_choice::{IconChoice, IconPicture, icon_id};
use crate::skin::Skin;
use da_app_icon::AppIcon;

/// The most rounds of builds of [`Ui::prepare_step`]: a text whose shape does not come
/// (a full cache that clears) must not hold the warm-up.
pub(super) const PREPARE_ROUNDS: usize = 4;

/// The time that the journal does not change before a warm-up (see `Ui::warm_journal`): a
/// new line comes with a speech bubble, whose first frames are slow already.
pub(super) const WARM_AFTER: Duration = Duration::from_millis(500);

/// The journal lines that each step of the text warm-up adds (see `Ui::warm_journal`). A
/// People build of a whole journal shapes all its text: 22 ms on the Apple TV HD; a step of
/// 6 lines took 8 to 13 ms there.
const MEASURE_LINES: usize = 2;

/// The zones whose terrain a frame with no screen works out (see `Ui::prepare_terrains`).
pub(super) const TERRAINS_PER_FRAME: usize = 2;

/// The world, the scene size and the journal length of a journal warm-up, and where it
/// runs; [`Modal::warmed_state`] has the state of an open journal.
type WarmKey = (i32, (u32, u32), usize, WarmOver);

/// What shows under the journal of a warm-up: its builds read the prompts and the focus
/// look of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WarmOver {
    /// The game: the closed journal.
    Game,
    /// The pause menu, with the focus look: the closed journal, as the Journal button of
    /// the menu opens it.
    Pause,
    /// The open journal, with the focus look.
    Open,
}
/// The world and the scene size of the text warm-up.
type MeasureKey = (i32, (u32, u32));

/// All that a journal build reads apart from the journal state: the language, the game
/// (its world, journal lines, requests, map and teleports; the names, faces and terrains
/// come from the world) and the screen (prompts, layout, input, focus look).
#[derive(Debug, PartialEq)]
struct BuildInputs {
    language: da_i18n::Language,
    seed: Option<i32>,
    /// The count of the lines and the last one: a journal only grows in a world.
    lines: (usize, Option<JournalEntry>),
    requests: Vec<da_frontend::JournalRequest>,
    /// A hash of the world map (`Play::world_map`): one compare for each kept build.
    map: u64,
    has_map: bool,
    teleports: Vec<usize>,
    prompts: JournalPrompts,
    layout: Layout,
    input: InputKind,
    focus_look: bool,
}

/// One journal build: the journal state before it and after it, what it read, and what it
/// made. The warm-up builds the states that one input can show next (`Ui::warm_journal`);
/// the build of the frame of that input then takes the kept one. On the Apple TV HD a
/// build of the journal took 2 to 5 ms of each move of the focus over the tabs.
#[derive(Debug)]
pub(super) struct KeptBuild {
    pub(super) before: JournalScreen,
    inputs: BuildInputs,
    after: JournalScreen,
    out: JournalOut,
}

/// The most builds that [`Modal::kept_builds`] keeps: the previews of one state
/// ([`Ui::open_previews`]) and some states before it.
const KEPT_BUILDS: usize = 16;

/// The focus that a screen with its own focus set in a build (`Modal::own_focus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OwnFocus(pub(super) Option<WidgetId>);

/// The text warm-up away from this thread (`Ui::prepare_step`).
#[derive(Clone, Copy, Debug, Default)]
enum Prepared {
    #[default]
    Nothing,
    /// The world, the scene size and the journal length, and in this round the number of
    /// sections that gave their texts, and whether one gave a text to shape.
    Sections {
        key: MeasureKey,
        length: usize,
        round: usize,
        done: usize,
        sent: bool,
    },
    /// The painter cannot shape away from this thread: the text warm-up is here.
    NoThread,
}

/// The scene size and the input that a dialog of the warm-up is for.
pub(super) type SceneKey = ((u32, u32), InputKind);

/// The painter of a build that gives the texts that its painter has no shape of to
/// [`TextMeasure::prepare`] (see `Ui::prepare_step`): their widths are 0, and the texts
/// with a shape have their widths.
pub(super) struct Preparer<'a> {
    pub(super) painter: &'a dyn HudPainter,
    pub(super) notes: &'a PrepareNotes,
}

/// What a build of a [`Preparer`] did.
pub(super) struct PrepareNotes {
    /// False when the painter could not prepare a text.
    pub(super) all: Cell<bool>,
    /// True when the build gave a text to prepare.
    pub(super) sent: Cell<bool>,
}

impl PrepareNotes {
    pub(super) const fn new() -> Self {
        Self {
            all: Cell::new(true),
            sent: Cell::new(false),
        }
    }
}

impl Preparer<'_> {
    fn note(&self, text: &str, style: &TextStyle) {
        self.notes.sent.set(true);
        if !self.painter.prepare(text, style) {
            self.notes.all.set(false);
        }
    }
}

impl TextMeasure for Preparer<'_> {
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        self.painter.shaped_width(text, style).unwrap_or_else(|| {
            self.note(text, style);
            0.0
        })
    }

    fn widths(&self, text: &str, ranges: &[std::ops::Range<usize>], style: &TextStyle) -> Vec<f32> {
        self.painter
            .shaped_widths(text, ranges, style)
            .unwrap_or_else(|| {
                self.note(text, style);
                vec![0.0; ranges.len()]
            })
    }

    fn baseline(&self, style: &TextStyle) -> f32 {
        self.painter.baseline(style)
    }

    fn cap_height(&self, style: &TextStyle) -> f32 {
        self.painter.cap_height(style)
    }

    fn real_widths(&self) -> bool {
        false
    }

    fn shaped_width(&self, text: &str, style: &TextStyle) -> Option<f32> {
        self.painter.shaped_width(text, style)
    }

    fn shaped_widths(
        &self,
        text: &str,
        ranges: &[std::ops::Range<usize>],
        style: &TextStyle,
    ) -> Option<Vec<f32>> {
        self.painter.shaped_widths(text, ranges, style)
    }

    /// The wraps of a build with shaped widths are the wraps of the painter
    /// (`journal::wrap_text` keeps only those).
    fn cache_id(&self) -> Option<u64> {
        self.painter.cache_id()
    }
}

impl HudPainter for Preparer<'_> {
    fn symbol_size(&self, symbol: &Symbol, scale: f32) -> (f32, f32) {
        self.painter.symbol_size(symbol, scale)
    }

    fn symbol(&self, symbol: &Symbol, rect: RectF, scale: f32) -> Vec<DrawItem> {
        self.painter.symbol(symbol, rect, scale)
    }
}

/// A journal state for the warm-up (`Ui::warm_journal`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Preview {
    /// A section of the closed journal, as it opens (`Ui::follow_screens`): People, or Map
    /// with the Map button.
    Closed(Section),
    /// The build again of the last `Closed` preview from the state that its build gave,
    /// when it gave a focus: the screen that opens builds again with its first focus
    /// (`Ui::build_screens`).
    Settle,
    /// A section with the focus on its tab.
    Tab(Section),
    /// A tap of a control of the Siri Remote (a press, or one focus step of a swipe), as
    /// `Ui::screen_pad_down` and the release after it give it to the journal.
    Tap(Control),
}

impl Preview {
    /// Puts `journal` in the state of the preview.
    fn apply(self, journal: &mut JournalScreen, play: &Play, remote: bool, time: Duration) {
        match self {
            Self::Closed(section) => {
                journal.reset();
                let _ = journal.set_section(section);
                if remote {
                    journal.focus_open_tab();
                }
            }
            Self::Settle => {}
            Self::Tab(section) => journal.preview_section(section),
            Self::Tap(control) => {
                let _ = journal.remote_pad_down(control, play.binding_table(), time);
                let _ = journal.pad_up(control, time);
            }
        }
    }
}
use crate::a11y::A11yAction;
use crate::dialogs::{
    DialogAnswer, DialogButton, DialogEffect, DialogId, Dialogs, dialog_key, dialog_placement,
};
use crate::hit::FocusDirection;
use crate::hud::{HudOut, HudPainter, HudState, Symbol};
use crate::input::detect::InputKind;
use crate::input::fling::{Fling, Glide};
use crate::input::gamepad::{BUTTON_DOWN, GamepadPoll};
use crate::input::gamepad_ids::PadFamily;
use crate::input::key_style::KeyStyle;
use crate::input::prompts::{PromptSymbol, menu_prompt};
use crate::input::to_core::PointerSample;
use crate::input::{PointerButton, PointerKind, PointerPhase, WheelUnit};
use crate::layout::Layout;
use crate::options::OptionsTab;
use crate::options::PadState;
use crate::screens::about::{self, AboutScreen, AboutView};
use crate::screens::dialog_view::{self, DialogExtras};
use crate::screens::help::{self, HelpScreen, HelpView, PageInput, picture_rgba, picture_texture};
use crate::screens::journal_view::{
    JournalInput, JournalOut, JournalPrompts, JournalScreen, JournalView, Section, journal_prompts,
    speaker_tile,
};
use crate::screens::options_view::{self, OptionsInput, OptionsPage, OptionsValues, OptionsView};
use crate::screens::sheet::{ListScroll, SheetCtx};
use crate::screens::{ActionOutcome, ScreenContext, ScreenId, ScreenKey};
use crate::{DrawItem, IntRect, Part, PartId, PointF, RectF, TextMeasure, TextStyle, WidgetId};

/// The scene parts of the dialogs: 200 + the index in the stack (Help, About, Options and
/// the journal have their own parts: 260, 261, 280 and 290).
const PART_FIRST: u32 = 200;

/// The part of the dialog at place `index` of the open screens.
fn dialog_part(index: usize) -> PartId {
    PartId(PART_FIRST + u32::try_from(index).unwrap_or(0))
}

/// The part that the key of a kept picture of `part` has: the same at each place of a dialog.
pub(super) fn picture_part(part: PartId) -> PartId {
    if (PART_FIRST..help::PART.0).contains(&part.0) {
        PAUSE_PART
    } else {
        part
    }
}

/// The part of `screen` at place `index` of the open screens.
fn screen_part(index: usize, screen: ScreenId) -> PartId {
    match screen {
        ScreenId::Options => options_view::PART,
        ScreenId::Dialog(DialogId::Help) => help::PART,
        ScreenId::Dialog(DialogId::About) => about::PART,
        ScreenId::Journal => crate::screens::journal_view::PART,
        ScreenId::Dialog(_) => dialog_part(index),
    }
}

/// The part of the pause menu, the first screen.
pub(super) const PAUSE_PART: PartId = PartId(PART_FIRST);

/// The widget ids of the controls of Options and of the journal (the first id of each range
/// is the screen node).
const OPTIONS_CONTROLS: std::ops::Range<u64> = 7001..8000;
const JOURNAL_CONTROLS: std::ops::Range<u64> = 9001..10000;

/// The device rect of the journal control `id` under the mouse, for its hover look: in
/// the focus mark, over the pictures that a GPU keeps of the pages.
fn journal_hover(id: WidgetId, hits: &[crate::hit::HitRegion]) -> Option<RectF> {
    if !JOURNAL_CONTROLS.contains(&id.0) {
        return None;
    }
    hits.iter()
        .find(|hit| hit.id == id)
        .and_then(|hit| match hit.shape {
            crate::hit::HitShape::Rect(rect) => Some(RectF::from(rect)),
            _ => None,
        })
}

/// What the screens show, to find a change from frame to frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ScreensView {
    screens: Vec<ScreenId>,
    dialogs: Dialogs,
    can_save: bool,
    /// Grows at each input that a screen with its own view state used.
    pages: u64,
    /// New game: the seed field is in the spotlight.
    seed_spotlight: bool,
    /// The focus look is on (its thumb and rise change only the lifted part).
    focus_look: bool,
}

/// A screen with its own view state, on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Top {
    Help,
    About,
    Options,
    Dialog(DialogId),
    Journal,
}

/// How many more app icons show in each frame: the host decodes their pictures then.
const ICONS_PER_FRAME: usize = 2;

/// The state of the choice of the app icon.
#[derive(Debug, Default)]
struct AppIcons {
    /// The host has the icon of the profile.
    told: bool,
    /// The number of icons whose picture shows.
    shown: usize,
    /// The pictures of the dialog in this frame, and those that the host has.
    pictures: Vec<IconPicture>,
    sent: Vec<IconPicture>,
    places: Vec<(WidgetId, RectF)>,
}

/// How long the Copy seed button says "Seed copied" after a copy.
const SEED_COPIED: Duration = Duration::from_millis(1500);

/// Whether Help, About or Options paused the game (see `Ui::pause_for_pages`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PagePause {
    #[default]
    None,
    Paused,
}

/// The state of the screens in the UI.
#[derive(Debug, Default)]
pub(super) struct Modal {
    pub dialogs: Dialogs,
    pub(super) help: HelpScreen,
    pub(super) about: AboutScreen,
    pub(super) options: OptionsPage,
    pub(super) journal: JournalScreen,
    /// The Map button or the map key opened the journal: it shows the Map section.
    open_map: bool,
    /// The seed of the world now (0 for a game with no world), which is also the seed of the
    /// decorations of the journal.
    world_seed: Option<u32>,
    /// The world whose map zones `terrain_queue` has.
    terrain_world: Option<i32>,
    /// The zones of the world map whose terrain the journal does not keep yet.
    terrain_queue: Vec<u16>,
    /// The world, the scene size and the journal length of the last journal warm-up
    /// (`Ui::warm_journal`), and the number of its sections that are warm.
    warmed: Option<(WarmKey, usize)>,
    /// The state of the open journal of [`Self::warmed`]: a new state starts the warm-up
    /// again.
    warmed_state: Option<JournalScreen>,
    /// The last control that the journal got (`Ui::screen_pad_down`): a swipe gives the
    /// next focus step the same way about 80 ms after (`input::remote::FOCUS_STEP`), so the
    /// warm-up of the new state takes that tap first.
    last_tap: Option<Control>,
    /// The preview of [`Self::warmed`] whose texts went to [`TextMeasure::prepare`] (a tap
    /// moves the cursor of the map sheet to a place with new names).
    tap_prepared: Option<(WarmKey, usize)>,
    /// The state that the build of the last [`Preview::Closed`] gave, when it gave a focus:
    /// the next preview, [`Preview::Settle`], builds it.
    settle: Option<JournalScreen>,
    /// The world and the scene size of the text warm-up, and the journal lines that it
    /// shaped (`Ui::warm_journal`).
    measured: (Option<MeasureKey>, usize),
    prepared: Prepared,
    /// The journal builds of the last states, most recent last (`Ui::journal_out_of`).
    pub(super) kept_builds: Vec<KeptBuild>,
    /// The focus of the top screen of the last build, when the screen keeps its own focus
    /// (`Ui::build_screens_once`); and that of the build before it (`Ui::frame`).
    pub(super) own_focus: Option<OwnFocus>,
    pub(super) last_own_focus: Option<OwnFocus>,
    /// The scene size and the input of the last warm-up of the pause menu
    /// (`Ui::warm_pause`).
    pause_warmed: Option<SceneKey>,
    /// The warm-ups of Options and the dialogs (`Ui::warm_dialog`).
    pub(super) warm_dialogs: super::warm_dialogs::WarmDialogs,
    pub(super) options_rest: super::warm_dialogs::OptionsRest,
    /// The world and the time of its first frame with no screen (`Ui::warm_scene`).
    pub(super) warm_from: Option<(Option<i32>, Duration)>,
    /// The journal length, and the time when it became this length.
    journal_since: (usize, Duration),
    /// The item tiles that the map and the journal show (for the tile atlas).
    pub(super) screen_tiles: Vec<u16>,
    /// The item tiles of the last journal warm-up: the atlas must have them before the
    /// GPU keeps the picture of the warm section.
    pub(super) warm_tiles: Vec<u16>,
    /// The help pictures that the host has.
    pictures: Vec<u16>,
    icons: AppIcons,
    /// The state of the SoundFont load, for a note.
    sound_font_note: Option<SoundFontNote>,
    /// The synthesizer at the last frame.
    synthesizer: Option<Synthesizer>,
    page_pause: PagePause,
    /// Grows at each input that a screen with its own view state used.
    pub(super) pages: u64,
    /// The keys whose down a screen used: their repeats and their up do not go to the game.
    keys: Vec<KeyCode>,
    cheats: TypedCheat,
    /// The gamepad controls whose press a screen used: their release does not go to the core.
    pads: Vec<(Device, Control)>,
    /// A pointer pressed this control of the top screen.
    press: Option<(u64, WidgetId)>,
    /// A pointer pressed outside the panel of the top screen: its release there closes the
    /// screen, as its close button does.
    outside_press: Option<u64>,
    /// The controls of the top dialog in Tab order, and its primary button.
    pub(super) focus_order: Vec<WidgetId>,
    primary: Option<WidgetId>,
    /// A screen opened or closed: the focus goes to the primary button of the new top.
    focus_first: bool,
    /// The scroll of the Items list after a wheel turn or a drag, in CSS px (answer D4).
    pub(super) items_scroll: Option<f32>,
    /// The scroll of the Items list at the last frame.
    pub(super) items_list: Option<ListScroll>,
    /// The Copy seed button says "Seed copied" until this time.
    seed_copied_until: Option<Duration>,
    /// A pointer (a mouse or a finger) pressed the control that is pressed now.
    pointer_press: bool,
    /// A drag on the Items list: the pointer, its start y in device px and the scroll then.
    items_drag: Option<(u64, f32, f32)>,
    /// A finger drag on the tab of Options: the pointer, its start y in device px and the
    /// scroll then. The press of a control under the finger waits for its release.
    options_drag: Option<(u64, f32, f32)>,
    /// A finger drag on the text of Help, About or the journal.
    page_drag: Option<PageDrag>,
    /// A press on a scroll bar of the top screen holds its thumb.
    bar_drag: Option<BarDrag>,
    /// The Music volume before `UiAction::Music` set it to 0.
    music_before: Option<u8>,
    /// The control of the Game tab that gets the focus when Options opens (the keys of
    /// `UiAction::Difficulty` and `UiAction::Speed`).
    options_focus: Option<WidgetId>,
    /// The moves of the drag that scrolls now, and the point where it started.
    fling: (Fling, PointF),
    /// The scroll that goes on after the finger of a drag lifted, at a point of the screen.
    glide: Option<(Glide, PointF)>,
}

/// A pointer that holds the thumb of a scroll bar: the bar of the top screen (Help has two)
/// and the distance from the top of the thumb to the pointer, in device px.
#[derive(Debug, Clone, Copy)]
struct BarDrag {
    pointer: u64,
    bar: usize,
    grab: f32,
}

/// A finger on a page that scrolls: past the tap distance, the text under the start of the
/// drag follows the finger, and the press of a control does nothing.
#[derive(Debug, Clone, Copy)]
struct PageDrag {
    pointer: u64,
    start: PointF,
    last_y: f32,
    moving: bool,
}

impl Modal {
    /// `part` is Options or a dialog as its warm-up drew it.
    pub(super) fn shows_warm_dialog(&self, part: &Part) -> bool {
        self.warm_dialogs
            .shows(&part.items[super::over_backdrop(&part.items)..])
    }
}

impl Ui {
    /// The screens that are open, from the bottom to the top.
    #[must_use]
    pub fn screens(&self) -> &[ScreenId] {
        self.stack.screens()
    }

    /// The color of the page around the scene: the color of a bottom sheet while one is open,
    /// else [`crate::theme::PAGE`]. A browser paints its own bars (the toolbar of iOS
    /// Safari) with the page color, so the sheet seems to go under them.
    #[must_use]
    pub fn page_color(&self) -> crate::Rgba {
        let sheet = self.layout().is_some_and(|layout| {
            dialog_placement(Some(layout.options_popup)) == crate::dialogs::DialogPlacement::Sheet
        });
        match self.stack.top() {
            Some(screen) if sheet && screen != ScreenId::Journal => {
                self.screen_skin(screen).color(crate::theme::panel::P2)
            }
            _ => self.skin.color(crate::theme::PAGE),
        }
    }

    /// The color of the page under the blur layer of a dialog, for a browser bar over an
    /// open bottom sheet.
    #[must_use]
    pub fn covered_page_color(&self) -> crate::Rgba {
        let page = self.skin.color(crate::theme::PAGE);
        let layer = self.skin.color(crate::screens::sheet::BACKDROP);
        let mix = |under: u8, over: u8| {
            let alpha = u32::from(layer.a);
            let sum = u32::from(under) * (255 - alpha) + u32::from(over) * alpha;
            u8::try_from(sum / 255).unwrap_or(u8::MAX)
        };
        crate::Rgba {
            r: mix(page.r, layer.r),
            g: mix(page.g, layer.g),
            b: mix(page.b, layer.b),
            a: 255,
        }
    }

    /// The text field on the screen now, in device px of the scene: the seed field of New
    /// game. A host with a system Paste menu (a long press on a phone) puts an editable
    /// element there, and gives the text of a paste to [`Self::text_entered`].
    #[must_use]
    pub fn text_field(&self) -> Option<IntRect> {
        if self.stack.top() != Some(ScreenId::Dialog(DialogId::NewGame)) {
            return None;
        }
        match self.hits.region(dialog_view::widget_id::SEED)?.shape {
            crate::hit::HitShape::Rect(rect) => Some(rect),
            _ => None,
        }
    }

    /// Help or an action of the menus of the original ([`UiAction::MENU`]), while no screen
    /// shows. Quit and Minimize work only on a desktop system ([`super::Platform::can_quit`],
    /// [`super::Platform::can_minimize`]).
    fn menu_action(&mut self, play: &mut Play, action: UiAction, time: Duration) {
        let dialog = match action {
            UiAction::Help => DialogId::Help,
            UiAction::NewGame | UiAction::WorldSize => DialogId::NewGame,
            UiAction::ReplayStory => DialogId::Replay,
            UiAction::SaveGame => DialogId::SaveGame,
            UiAction::OpenGame => DialogId::OpenGame,
            UiAction::About => DialogId::About,
            UiAction::Quit if self.platform.can_quit() => DialogId::Quit,
            UiAction::Minimize if self.platform.can_minimize() => {
                self.requests.push(HostRequest::Minimize);
                return;
            }
            UiAction::Sound => {
                play.set_muted(!play.muted());
                return;
            }
            UiAction::Music => {
                let volume = play.volume(Volume::Music);
                if volume > 0 {
                    self.modal.music_before = Some(volume);
                    play.set_volume(Volume::Music, 0);
                } else {
                    let before = self.modal.music_before.take().unwrap_or(MAX_VOLUME);
                    play.set_volume(Volume::Music, before);
                }
                return;
            }
            UiAction::Difficulty | UiAction::Speed => {
                self.modal.options_focus = Some(if action == UiAction::Difficulty {
                    options_view::ids::DIFFICULTY
                } else {
                    options_view::ids::SPEED
                });
                self.open_screen(play, ScreenId::Options, time);
                return;
            }
            _ => return,
        };
        self.open_dialog(play, dialog, time);
    }

    /// Opens a dialog or a page on top of the stack (the links of Options use it).
    pub fn open_dialog(&mut self, play: &mut Play, dialog: DialogId, time: Duration) {
        let effect = self.modal.dialogs.open(play, &mut self.stack, dialog, time);
        let top = self.top();
        self.dialog_effect(play, effect, top, time);
    }

    /// The Map button: opens the journal on its Map section when the player has the map
    /// item (A57: the Map section is the only world map).
    pub(super) fn open_map(&mut self, play: &mut Play, time: Duration) {
        if !play.has_map() {
            return;
        }
        if self.stack.is_open(ScreenId::Journal) {
            self.modal.journal.set_section(Section::Map);
        } else {
            self.modal.open_map = true;
            self.stack.open(play, ScreenId::Journal, time);
        }
    }

    /// The open section of the journal.
    #[cfg(test)]
    pub(super) const fn journal_section(&self) -> Section {
        self.modal.journal.section()
    }

    /// The widget with the focus in the journal.
    #[cfg(test)]
    pub(super) const fn journal_focus(&self) -> Option<WidgetId> {
        self.modal.journal.focus()
    }

    /// Opens the help on the topic `topic` of the help file (the help search of an app
    /// menu).
    pub fn open_help_topic(&mut self, play: &mut Play, topic: usize, time: Duration) {
        self.open_dialog(play, DialogId::Help, time);
        self.modal.dialogs.help_go(topic);
    }

    /// Help, About and Options pause the game while they show, as Pause does: the sound
    /// stops and the title shows "Paused" (any open screen only stops the ticks). Their
    /// close ends only that pause, not a pause of the player from before.
    fn pause_for_pages(&mut self, play: &mut Play, time: Duration) {
        let page_open = [
            ScreenId::Dialog(DialogId::Help),
            ScreenId::Dialog(DialogId::About),
            ScreenId::Options,
        ]
        .into_iter()
        .any(|page| self.stack.is_open(page));
        let paused_by_page = self.modal.page_pause == PagePause::Paused;
        if page_open && !paused_by_page && !play.paused() {
            play.set_paused(true, time);
            if play.paused() {
                self.modal.page_pause = PagePause::Paused;
            }
        } else if !page_open && paused_by_page {
            self.modal.page_pause = PagePause::None;
            play.set_paused(false, time);
        }
    }

    /// Help, About or Options made the pause ([`Self::pause_for_pages`]). Its blur of the
    /// window hides the blur of the play area and the badge "Paused", so the HUD leaves them
    /// out: the game under the page is then as the last frame shows it, and the renderer
    /// makes one blur in place of two (`GpuRenderer::prepare_backdrop`).
    pub(super) fn paused_by_page(&self) -> bool {
        self.modal.page_pause == PagePause::Paused
    }

    /// Opens Options (the Options item of an app menu).
    pub fn open_options(&mut self, play: &mut Play, time: Duration) {
        self.open_screen(play, ScreenId::Options, time);
    }

    /// Opens Options or the journal.
    pub(super) fn open_screen(&mut self, play: &mut Play, screen: ScreenId, time: Duration) {
        if !self.stack.is_open(screen) {
            self.stack.open(play, screen, time);
        }
    }

    /// The host read the world file that the player chose after [`HostRequest::OpenFile`]:
    /// the screens close, the game opens the file, and the no-journal note shows if the
    /// file has no journal.
    pub fn open_file(&mut self, play: &mut Play, bytes: &[u8], time: Duration) {
        self.modal
            .dialogs
            .world_file_chosen(play, &mut self.stack, bytes, time);
    }

    /// The requests that the input made since the last frame or the last call. A browser
    /// shows a file box only during a press: the web host calls this after each event, so
    /// that [`HostRequest::OpenFile`] comes in the event of its press. [`Ui::frame`] gives
    /// the others.
    pub fn take_requests(&mut self) -> Vec<HostRequest> {
        std::mem::take(&mut self.requests)
    }

    /// The pixels of the help picture `number` for [`HostRequest::UploadPicture`].
    #[must_use]
    pub fn help_picture(&self, play: &Play, number: u16) -> Option<GamePicture> {
        let (width, height, rgba) = picture_rgba(play.help_file()?, number)?;
        Some(GamePicture {
            texture: picture_texture(number),
            width,
            height,
            rgba,
        })
    }

    /// The state of the SoundFont load of the host, for the Sound tab (`None`: no note).
    pub fn set_sound_font_note(&mut self, note: Option<SoundFontNote>) {
        self.modal.sound_font_note = note;
        self.modal.pages += 1;
    }

    /// The saved games of the host, after [`HostRequest::ListSaves`] (or at any time):
    /// `utc_offset_minutes` is the time zone of the host, for the dates.
    pub fn set_saves(&mut self, files: Vec<SaveFile>, utc_offset_minutes: i32) {
        let other = self.skin.other_game();
        let last_played = files
            .iter()
            .filter(|file| other.is_some_and(|game| is_of(game, &file.bytes)))
            .map(|file| file.modified_ms)
            .max();
        let last_played = last_played.map_or_else(String::new, |ms| {
            crate::saves::last_played_text(ms, utc_offset_minutes)
        });
        let dialogs = &mut self.modal.dialogs;
        dialogs.set_last_played(last_played);
        if let Some(game) = self.skin.game() {
            dialogs.set_game_in_play(game);
        }
        dialogs.saves_mut().set(files, utc_offset_minutes);
        self.read_other_saves();
        // The row of a deleted save is gone: the focus goes to the row selected now.
        if self
            .focus
            .and_then(dialog_view::save_list::row_of)
            .is_some()
        {
            self.focus = Some(dialog_view::save_list::row_id(
                self.modal.dialogs.saves().selected,
            ));
        }
    }

    /// The files of both games are on this device: New game lets the player pick one, and
    /// [`HostRequest::PlayGame`] starts the one that is not in play.
    pub fn set_both_games(&mut self, on: bool) {
        self.modal.dialogs.set_both_games(on);
        self.read_other_saves();
        self.modal.pages += 1;
    }

    /// The skin of `screen`: New game has that of the picked game, and the window of the saves
    /// that of the game of its tab.
    fn screen_skin(&self, screen: ScreenId) -> Skin {
        let dialogs = &self.modal.dialogs;
        match screen {
            ScreenId::Dialog(DialogId::NewGame) => dialogs
                .game_choice()
                .map_or(self.skin, |choice| Skin::of(choice.picked)),
            ScreenId::Dialog(DialogId::OpenGame | DialogId::DeleteSave) => {
                Skin::of(dialogs.saves().shown_game())
            }
            _ => self.skin,
        }
    }

    /// Asks the host for the summaries of the saves of the other game, when Open shows them.
    fn read_other_saves(&mut self) {
        let open = self.stack.is_open(ScreenId::Dialog(DialogId::OpenGame));
        if open && !self.modal.dialogs.saves().unread_others().is_empty() {
            self.requests.push(HostRequest::ReadOtherSaves);
        }
    }

    /// The saves for [`HostRequest::ReadOtherSaves`].
    #[must_use]
    pub fn unread_saves(&self) -> Vec<SaveFile> {
        self.modal.dialogs.saves().unread_others()
    }

    /// A reader with the files of the other game read a save of [`Self::unread_saves`]. `summary`:
    /// `None` for a file that is no world.
    pub fn set_save_read(
        &mut self,
        name: String,
        modified_ms: i64,
        summary: Option<&WorldSummary>,
        picture: Option<SavePicture>,
    ) {
        let saves = self.modal.dialogs.saves_mut();
        let Some(index) = saves.place_of(&name, modified_ms) else {
            return;
        };
        if let Some(picture) = saves.read(index, summary, picture) {
            self.requests.push(HostRequest::CacheSavePicture {
                name,
                modified_ms,
                picture,
            });
        }
        self.modal.pages += 1;
    }

    /// Whether the window of `screen` is a hologram: the dialogs of *Yoda Stories*. The data
    /// holocron has its own window ([`crate::screens::journal_view::holo`]).
    pub(super) fn is_hologram(&self, screen: ScreenId) -> bool {
        screen != ScreenId::Journal && self.screen_skin(screen) == Skin::DeepSpace
    }

    /// Gives `parts` the colors of the game in play, or those of [`Self::screen_skin`].
    pub(super) fn paint(&self, parts: &mut [Part]) {
        let screens = self.stack.screens().iter().enumerate();
        let screens: Vec<(PartId, ScreenId)> = screens
            .map(|(index, &screen)| (screen_part(index, screen), screen))
            .collect();
        for part in parts {
            use crate::screens::journal_view;
            let id = match part.id {
                help::FOCUS_PART => help::PART,
                options_view::QUESTION_PART => options_view::PART,
                journal_view::CHROME_PART | journal_view::FOCUS_PART => journal_view::PART,
                id => id,
            };
            match (screens.iter().find(|(own, _)| *own == id), self.layout()) {
                (Some(&(_, ScreenId::Journal)), Some(layout)) => {
                    self.skin.paint_journal(&mut part.items, layout);
                }
                (Some(&(_, screen)), Some(layout)) => self.paint_screen(part, screen, layout),
                _ => self.skin.paint_items(&mut part.items),
            }
        }
    }

    /// Gives `part` the colors of `screen`. The dark layer under a dialog keeps the color of the
    /// game in play.
    pub(super) fn paint_screen(&self, part: &mut Part, screen: ScreenId, layout: &Layout) {
        let skin = self.screen_skin(screen);
        let layer = part
            .items
            .iter()
            .take_while(|item| matches!(item, DrawItem::Backdrop(_)))
            .count();
        let (layer, items) = part.items.split_at_mut(layer);
        self.skin.paint_items(layer);
        if self.is_hologram(screen) {
            crate::hologram::paint_dialog(items, crate::screens::sheet::unit(layout));
        } else {
            skin.paint_items(items);
        }
    }

    /// The state of the dialogs (the saves of the picker, the state of Share files).
    #[must_use]
    pub const fn dialogs(&self) -> &Dialogs {
        &self.modal.dialogs
    }

    /// The pixels of a save thumbnail for [`HostRequest::UploadSavePicture`].
    #[must_use]
    pub fn save_picture(&self, id: u32) -> Option<GamePicture> {
        self.modal.dialogs.saves().picture(id)
    }

    /// The state of the file server after [`HostRequest::ShareFiles`].
    pub fn set_share_state(&mut self, state: ShareState) {
        self.modal.dialogs.set_share(state);
        self.modal.pages += 1;
    }

    /// Reads one save that has no label yet: its label, and its thumbnail if the host had
    /// none in its cache (which then gets it).
    pub(super) fn read_one_save(&mut self, play: &Play) {
        let saves = self.modal.dialogs.saves();
        let Some(index) = saves.next_missing() else {
            return;
        };
        let row = &saves.rows()[index];
        let summary = play.world_file_summary(&row.bytes);
        let picture = row
            .picture
            .is_none()
            .then(|| play.world_file_picture(&row.bytes))
            .flatten()
            .map(|image| SavePicture::from_game_area(&image));
        let (name, modified_ms) = (row.name.clone(), row.modified_ms);
        let saves = self.modal.dialogs.saves_mut();
        if let Some(picture) = saves.read(index, summary.as_ref(), picture) {
            self.requests.push(HostRequest::CacheSavePicture {
                name,
                modified_ms,
                picture,
            });
        }
        self.modal.pages += 1;
    }

    /// The renderer lost its textures (a new renderer): the pictures come again, and the
    /// next frame gives a full scene.
    pub fn textures_lost(&mut self) {
        self.modal.pictures.clear();
        self.modal.icons.sent.clear();
        self.modal.dialogs.saves_mut().textures_lost();
        self.upload = true;
        self.draw_all_again();
    }

    /// The journal page of this frame (see `JournalScreen::build`).
    fn journal_out(
        &mut self,
        play: &Play,
        layout: &Layout,
        input: InputKind,
        family: PadFamily,
        key_style: KeyStyle,
    ) -> JournalOut {
        self.journal_out_of(
            play,
            play.journal(),
            layout,
            input,
            (family, key_style),
            None,
        )
    }

    /// [`Self::journal_out`] for the journal `lines`.
    fn journal_out_of(
        &mut self,
        play: &Play,
        lines: &[JournalEntry],
        layout: &Layout,
        input: InputKind,
        (family, key_style): (PadFamily, KeyStyle),
        prepare: Option<&PrepareNotes>,
    ) -> JournalOut {
        let map = play.world_map();
        let seed = play.world_seed().map_or(0, i32::cast_unsigned);
        if self.modal.world_seed != Some(seed) {
            self.modal.world_seed = Some(seed);
            self.modal.journal.set_seed(seed);
        }
        let prompts = journal_prompts(input, play.binding_table(), family, key_style);
        let requests = play.journal_requests();
        let cells = map.as_ref().map_or(0, |map| map.cells.len());
        let teleports: Vec<usize> = (0..cells)
            .filter(|&cell| play.can_teleport_to(cell))
            .collect();
        let inputs = prepare.is_none().then(|| BuildInputs {
            language: da_i18n::current(),
            seed: play.world_seed(),
            lines: (lines.len(), lines.last().cloned()),
            requests: requests.clone(),
            map: {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::hash::DefaultHasher::new();
                map.hash(&mut hasher);
                hasher.finish()
            },
            has_map: play.has_map(),
            teleports: teleports.clone(),
            prompts: prompts.clone(),
            layout: layout.clone(),
            input,
            focus_look: self.focus_look.is_some(),
        });
        let kept = inputs.as_ref().and_then(|inputs| {
            self.modal.kept_builds.iter().position(|kept| {
                kept.inputs == *inputs && kept.before.builds_as(&self.modal.journal)
            })
        });
        if let Some(at) = kept {
            // The build stays: a preview that changes nothing builds the same state again.
            let kept = self.modal.kept_builds.remove(at);
            self.modal.journal = self.modal.journal.after_kept_build(&kept.after);
            let out = kept.out.clone();
            self.modal.kept_builds.push(kept);
            return out;
        }
        let before = inputs.is_some().then(|| self.modal.journal.clone());
        let terrain = |zone| play.zone_terrain(zone);
        let item_name = |tile| play.item_name(tile).to_owned();
        let mention_named = |name: &str| play.mention_named(name);
        let face = |speaker| match speaker {
            Speaker::Character(character) => play.character_face(character),
            _ => speaker_tile(speaker, play.hero_face()),
        };
        let preparer = prepare.map(|notes| Preparer {
            painter: self.painter.as_ref(),
            notes,
        });
        let painter: &dyn HudPainter = match &preparer {
            Some(preparer) => preparer,
            None => self.painter.as_ref(),
        };
        let out = self.modal.journal.build(&JournalView {
            layout,
            painter,
            input,
            prompts: &prompts,
            lines,
            requests: &requests,
            map: map.as_ref(),
            has_map: play.has_map(),
            terrain: &terrain,
            item_name: &item_name,
            teleports: &teleports,
            mention_named: &mention_named,
            written_names: play.written_names(),
            face: &face,
            focus_look: self.focus_look,
        });
        if let (Some(before), Some(inputs)) = (before, inputs) {
            if self.modal.kept_builds.len() >= KEPT_BUILDS {
                self.modal.kept_builds.remove(0);
            }
            self.modal.kept_builds.push(KeptBuild {
                before,
                inputs,
                after: self.modal.journal.clone(),
                out: out.clone(),
            });
        }
        out
    }

    /// The journal parts for the renderer to warm up (`FrameOut::warm`): for each world,
    /// scene size and journal length, one section in each frame (the section that opens
    /// first, then the others), on a frame with no screen, after the terrains of the world
    /// map are ready (`Self::prepare_terrains`), and [`WARM_AFTER`] after the last change
    /// of the journal. New journal lines come with a speech bubble, while the game waits
    /// for the player. The first view of each section then makes no glyph pictures, shadow
    /// masks or meshes. Before, in steps of one frame, the text of the journal is shaped
    /// (`Self::measure_step`): no frame shapes all of it. The build of another section works
    /// on the journal state and then puts the state back as it was.
    ///
    /// With the focus look (tvOS), also while the journal is open, the states that one input
    /// can show next ([`Self::open_previews`]). The parts are as in the scene, with their GPU
    /// picture keys (`Self::keep_pictures`): the GPU draws their pictures in the
    /// warm-up, so that a new section, a page button and its page take one frame (the user,
    /// 2026-12-22).
    pub(super) fn warm_journal(
        &mut self,
        play: &Play,
        layout: &Layout,
        input: InputKind,
        size: (u32, u32),
        time: Duration,
    ) -> Option<Vec<Part>> {
        let length = play.journal().len();
        if self.modal.journal_since.0 != length {
            self.modal.journal_since = (length, time);
        }
        let over = match self.screens() {
            [] => WarmOver::Game,
            [ScreenId::Dialog(DialogId::Pause)] if self.focus_look.is_some() => WarmOver::Pause,
            [ScreenId::Journal] if self.focus_look.is_some() => WarmOver::Open,
            _ => return None,
        };
        let open = over == WarmOver::Open;
        let key = (play.world_seed()?, size, length, over);
        if open && self.modal.warmed_state.as_ref() != Some(&self.modal.journal) {
            self.modal.warmed_state = Some(self.modal.journal.clone());
            self.modal.warmed = None;
        }
        if time.saturating_sub(self.modal.journal_since.1) < WARM_AFTER
            || !self.modal.terrain_queue.is_empty()
            || self.modal.terrain_world != Some(key.0)
        {
            return None;
        }
        let done = match self.modal.warmed {
            Some((warmed, done)) if warmed == key => done,
            _ => 0,
        };
        if done == 0 && self.measure_step(play, layout, input, (key.0, size)) {
            return None;
        }
        let preview = self.open_previews(open).get(done).copied()?;
        let settle = if matches!(preview, Preview::Settle) {
            let Some(state) = self.modal.settle.take() else {
                self.modal.warmed = Some((key, done + 1));
                return self.warm_journal(play, layout, input, size, time);
            };
            Some(state)
        } else {
            None
        };
        if matches!(preview, Preview::Tap(_))
            && self.tap_prepare(play, layout, input, preview, (key, done), time)
        {
            return None;
        }
        self.modal.warmed = Some((key, done + 1));
        let remote = self.remote_in_use();
        let journal = &mut self.modal.journal;
        let saved = journal.clone();
        let view = |journal: &JournalScreen| {
            (
                journal.on_tabs(),
                journal.section(),
                journal.page(),
                journal.focus(),
            )
        };
        let shown = view(journal);
        match settle {
            Some(state) => *journal = state,
            None => preview.apply(journal, play, remote, time),
        }
        // A tap in a section body (a move over the places of the map sheet) shows the
        // pictures of the page: only its build is of use (`Self::journal_out_of`).
        let pictures = !matches!(preview, Preview::Tap(_)) || view(journal) != shown;
        let family = self.pad_family(self.tracker.gamepad_id());
        let key_style = self.platform.key_style();
        let mut out = self.journal_out(play, layout, input, family, key_style);
        if matches!(preview, Preview::Closed(_)) {
            self.modal.settle = out.focus.is_some().then(|| self.modal.journal.clone());
        }
        self.modal.journal = saved;

        if !pictures {
            return None;
        }
        self.modal.warm_tiles = std::mem::take(&mut out.tiles);
        let mark = out.take_focus_mark();
        let mut parts = vec![out.take_chrome(), out.part];
        parts.extend(mark);
        for part in &mut parts {
            self.skin.paint_journal(&mut part.items, layout);
        }
        crate::focus_look::resolve(&mut parts, self.focus_look);
        self.keep_pictures(&mut parts, false);
        Some(parts)
    }

    /// The text step of a tap preview of `Self::warm_journal` (as `Self::prepare_step`): first
    /// a build that gives its texts to [`TextMeasure::prepare`], then the frames wait for the
    /// shapes. False when they are ready (or the painter cannot shape away from this thread):
    /// the Apple TV HD shaped the new names of a tap on the map sheet in its build (10 ms).
    fn tap_prepare(
        &mut self,
        play: &Play,
        layout: &Layout,
        input: InputKind,
        preview: Preview,
        warm: (WarmKey, usize),
        time: Duration,
    ) -> bool {
        if matches!(self.modal.prepared, Prepared::NoThread) {
            return false;
        }
        if self.modal.tap_prepared == Some(warm) {
            return self.painter.preparing();
        }
        self.modal.tap_prepared = Some(warm);
        let saved = self.modal.journal.clone();
        let remote = self.remote_in_use();
        preview.apply(&mut self.modal.journal, play, remote, time);
        let keys = (
            self.pad_family(self.tracker.gamepad_id()),
            self.platform.key_style(),
        );
        let notes = PrepareNotes::new();
        let _ = self.journal_out_of(play, play.journal(), layout, input, keys, Some(&notes));
        self.modal.journal = saved;
        if !notes.all.get() {
            self.modal.prepared = Prepared::NoThread;
            return false;
        }
        true
    }

    /// One step of the text warm-up of `Self::warm_journal`: false when the text of the
    /// journal is shaped already. With a painter that can, the text is shaped away from this
    /// thread (`Self::prepare_step`); else People builds of a growing part of the journal
    /// shape it here, [`MEASURE_LINES`] more lines in each frame.
    fn measure_step(
        &mut self,
        play: &Play,
        layout: &Layout,
        input: InputKind,
        key: MeasureKey,
    ) -> bool {
        if !matches!(self.modal.prepared, Prepared::NoThread) {
            return self.prepare_step(play, layout, input, key);
        }
        let lines = play.journal();
        let measured = match self.modal.measured {
            (Some(measured_key), measured) if measured_key == key => measured.min(lines.len()),
            _ => 0,
        };
        let upto = (measured + MEASURE_LINES).min(lines.len());
        self.modal.measured = (Some(key), upto);
        if upto == lines.len() {
            return false;
        }
        let saved = self.modal.journal.clone();
        if self.modal.journal.section() != Section::People {
            let _ = self.modal.journal.set_section(Section::People);
        }
        let keys = (
            self.pad_family(self.tracker.gamepad_id()),
            self.platform.key_style(),
        );
        let _ = self.journal_out_of(play, &lines[..upto], layout, input, keys, None);
        self.modal.journal = saved;
        true
    }

    /// One step of the text warm-up away from this thread: in each frame a build of one
    /// section gives the texts with no shape to [`TextMeasure::prepare`], with no shaping
    /// (a build with no shaping, as the Apple TV HD measured: half of a People build was
    /// shaping); then the frames wait until the shapes are ready. A round that gave texts
    /// is followed by another, at most [`PREPARE_ROUNDS`]: with the widths of the shapes,
    /// the lines wrap, and the build measures their parts (the shapes of the parts were
    /// the most of a People warm-up build on the Apple TV HD). False when they are ready.
    fn prepare_step(
        &mut self,
        play: &Play,
        layout: &Layout,
        input: InputKind,
        key: MeasureKey,
    ) -> bool {
        let length = play.journal().len();
        let (round, done, sent) = match self.modal.prepared {
            Prepared::Sections {
                key: prepared,
                length: prepared_length,
                round,
                done,
                sent,
            } if (prepared, prepared_length) == (key, length) => (round, done, sent),
            _ => (0, 0, false),
        };
        let Some(&section) = Section::ALL.get(done) else {
            if self.painter.preparing() {
                return true;
            }
            if !sent || round + 1 >= PREPARE_ROUNDS {
                return false;
            }
            self.modal.prepared = Prepared::Sections {
                key,
                length,
                round: round + 1,
                done: 0,
                sent: false,
            };
            return true;
        };
        let saved = self.modal.journal.clone();
        if self.modal.journal.section() != section {
            let _ = self.modal.journal.set_section(section);
        }
        let keys = (
            self.pad_family(self.tracker.gamepad_id()),
            self.platform.key_style(),
        );
        let notes = PrepareNotes::new();
        let _ = self.journal_out_of(play, play.journal(), layout, input, keys, Some(&notes));
        self.modal.journal = saved;
        self.modal.prepared = if notes.all.get() {
            Prepared::Sections {
                key,
                length,
                round,
                done: done + 1,
                sent: sent || notes.sent.get(),
            }
        } else {
            Prepared::NoThread
        };
        true
    }

    /// The warm-up of the closed journal has no step left in this world.
    pub(super) fn journal_is_warm(&self, play: &Play, size: (u32, u32)) -> bool {
        play.world_seed().is_some_and(|seed| {
            let key = (seed, size, play.journal().len(), WarmOver::Game);
            self.modal.warmed.is_some_and(|(warmed, done)| {
                warmed == key && self.open_previews(false).len() <= done
            })
        })
    }

    /// The prompts of Close and of the second button with `input`, and the extras of the
    /// dialogs.
    pub(super) fn dialog_inputs(
        &self,
        play: &Play,
        input: InputKind,
    ) -> (Option<PromptSymbol>, Option<PromptSymbol>, DialogExtras) {
        let table = play.binding_table();
        let family = self.pad_family(self.tracker.gamepad_id());
        let key_style = self.platform.key_style();
        let prompt = |action| {
            (input == InputKind::Gamepad)
                .then(|| menu_prompt(action, input, family, key_style))
                .flatten()
        };
        let back_prompt = prompt(UiAction::CloseDialog);
        let second_prompt = prompt(SECOND_ACTION);
        let choosing = self.stack.is_open(ScreenId::Dialog(DialogId::NewGame));
        let choice = self.modal.dialogs.game_choice().filter(|_| choosing);
        let statistics_game = choice.map_or(play.game_kind(), |choice| choice.picked);
        // One HUD: each builds the scene of the game.
        let hud = play.hud();
        let extras = DialogExtras {
            icon_choice: IconChoice {
                icons: self.platform.app_icons(),
                chosen: play.app_icon(),
                shown: self.modal.icons.shown,
            },
            can_save: play.can_save_world(),
            menu_keys: matches!(input, InputKind::Keyboard | InputKind::Mouse),
            link_pads: (input == InputKind::Gamepad && family.remote().is_none()).then_some(family),
            close_button: matches!(input, InputKind::Mouse | InputKind::Touch),
            save_keys: link_caps(table, UiAction::SaveGame, key_style),
            open_keys: link_caps(table, UiAction::OpenGame, key_style),
            has_map: play.has_map(),
            items: hud
                .inventory
                .iter()
                .map(|&tile| crate::hud::HudItem {
                    tile,
                    name: play.item_name(tile).to_owned(),
                    kind: play.item_kind(tile),
                })
                .collect(),
            selected: hud.selected.map(|selected| selected.index),
            items_scroll: self.modal.items_scroll,
            seed_spotlight: self.seed_spotlight(),
            statistics: play.statistics(statistics_game),
            files: self.game_files.clone().unwrap_or_default(),
            save_export: self.platform.save_export(),
            file_server: self.platform.needs_file_server(),
        };
        (back_prompt, second_prompt, extras)
    }

    /// The parts of the pause menu for the renderer to warm up (`FrameOut::warm`), once for
    /// each scene size and input, on a frame with no screen: its first frames shaped its
    /// texts and made its glyph pictures and shadow masks (22 ms on the Apple TV HD).
    pub(super) fn warm_pause(
        &mut self,
        play: &Play,
        layout: &Layout,
        input: InputKind,
        size: (u32, u32),
    ) -> Option<Vec<Part>> {
        let key = (size, input);
        if !self.screens().is_empty() || self.modal.pause_warmed == Some(key) {
            return None;
        }
        self.modal.pause_warmed = Some(key);
        let (back_prompt, second_prompt, extras) = self.dialog_inputs(play, input);
        let look = self.look_to_warm(layout);
        let ctx = SheetCtx {
            layout,
            painter: self.painter.as_ref(),
            placement: dialog_placement(Some(layout.options_popup)),
            focus: Some(dialog_view::widget_id::CONTINUE),
            hover: None,
            continue_prompt: None,
            back_prompt,
            second_prompt,
            focus_look: look,
            hologram: self.is_hologram(ScreenId::Dialog(DialogId::Pause)),
        };
        let sheet = dialog_view::build(&ctx, &self.modal.dialogs, DialogId::Pause, &extras)?;
        let mut parts = vec![Part {
            id: PAUSE_PART,
            bounds: IntRect::new(0, 0, size.0, size.1),
            items: sheet.items,
        }];
        self.paint_screen(&mut parts[0], ScreenId::Dialog(DialogId::Pause), layout);
        crate::focus_look::resolve(&mut parts, look);
        self.keep_pictures(&mut parts, true);
        Some(parts)
    }

    /// The focus look of a screen that opens. On the TV layout the screens open with the Siri
    /// Remote, so with the focus look, also before an input of the remote turns it on: the
    /// panel picture of the warm-up then has the key of the menu that opens
    /// (`Self::keep_pictures`).
    pub(super) fn look_to_warm(&self, layout: &Layout) -> Option<crate::focus_look::FocusLook> {
        self.focus_look.or_else(|| {
            (layout.kind == crate::layout::LayoutKind::TvRails)
                .then(crate::focus_look::FocusLook::default)
        })
    }

    /// The states of the journal for the warm-up, the likely first. Closed: each section, the
    /// one that opens first. Open: what one tap of the remote shows (each focus step and the
    /// press, with the code of the real tap, so that its build is kept for the frame of the
    /// tap: `Self::journal_out_of`), then each section with the focus on its tab (on the
    /// tabs, the other sections; the move to the tabs takes the tab out of the section
    /// picture).
    pub(super) fn open_previews(&self, open: bool) -> Vec<Preview> {
        let journal = &self.modal.journal;
        let current = journal.section();
        let sections =
            std::iter::once(current).chain(Section::ALL.into_iter().filter(|&one| one != current));
        if !open {
            return sections
                .flat_map(|section| [Preview::Closed(section), Preview::Settle])
                .collect();
        }
        let pad = |button| Preview::Tap(Control::Gamepad(button));
        let mut taps = [
            GamepadButton::DPadUp,
            GamepadButton::DPadDown,
            GamepadButton::DPadLeft,
            GamepadButton::DPadRight,
            GamepadButton::South,
        ];
        if let Some(last) = taps
            .iter()
            .position(|&button| self.modal.last_tap == Some(Control::Gamepad(button)))
        {
            taps[..=last].rotate_right(1);
        }
        let sections: Vec<Preview> = if journal.on_tabs() {
            sections.skip(1).map(Preview::Tab).collect()
        } else {
            sections.map(Preview::Tab).collect()
        };
        taps.into_iter().map(pad).chain(sections).collect()
    }

    /// At each frame with no screen: the terrains of a few zones of the world map, so that
    /// the journal has them when it opens (`Play::zone_terrain` reads each pixel of a zone).
    pub(super) fn prepare_terrains(&mut self, play: &Play) {
        if !self.screens().is_empty() {
            return;
        }
        let world = play.world_seed();
        if world != self.modal.terrain_world {
            self.modal.terrain_world = world;
            self.modal.terrain_queue = play.world_map().map_or_default(|map| {
                self.modal
                    .journal
                    .missing_terrains(map.cells.iter().filter_map(|cell| cell.zone))
            });
            // The first frame of a world is slow already.
            return;
        }
        let count = self.modal.terrain_queue.len().min(TERRAINS_PER_FRAME);
        for zone in self.modal.terrain_queue.drain(..count) {
            self.modal
                .journal
                .keep_terrain(zone, play.zone_terrain(zone));
        }
    }

    /// At each frame, after the game ticks: the screens follow the game, then the actions
    /// and the requests of the core.
    pub(super) fn follow_screens(&mut self, play: &mut Play, time: Duration) {
        self.modal.dialogs.follow_game(play, &mut self.stack, time);
        for action in play.take_ui_actions() {
            if self.stack.top().is_none() && action == UiAction::Map && !play.has_map() {
                continue;
            }
            if action == UiAction::Help || UiAction::MENU.contains(&action) {
                if self.stack.top().is_none() {
                    self.menu_action(play, action, time);
                }
                continue;
            }
            let context = play.ui_context();
            let capturing = self.capturing();
            let outcome = self.stack.ui_action(play, time, context, capturing, action);
            if action == UiAction::Map && outcome == ActionOutcome::Opened(ScreenId::Journal) {
                self.modal.open_map = true;
            }
        }
        // A teleport choice lasts while the journal shows (`Play::offer_teleport`).
        if play.teleport_choice() && self.stack.top() != Some(ScreenId::Journal) {
            play.cancel_teleport(time);
        }
        for request in play.take_requests() {
            match request {
                Request::SaveWorld { bytes, .. } => {
                    let name = self.modal.dialogs.saves_mut().take_target();
                    let picture = play
                        .game_area_picture()
                        .map(|image| SavePicture::from_game_area(&image));
                    self.requests.push(HostRequest::WriteSave {
                        name,
                        bytes,
                        picture,
                    });
                    self.requests.push(HostRequest::ListSaves);
                    self.banner = Some((time, "hud-saved"));
                }
            }
        }
        if self.host_muted != play.muted() {
            self.host_muted = play.muted();
            self.requests.push(HostRequest::Mute(self.host_muted));
        }
        self.follow_app_icon(play);
        let synthesizer = play.synthesizer();
        if self
            .modal
            .synthesizer
            .replace(synthesizer)
            .is_some_and(|old| old != synthesizer)
        {
            self.requests.push(HostRequest::RetrySoundFont);
        }
        if self.stack.top() == Some(ScreenId::Journal) {
            let input = self.modal.journal.tick(time);
            self.journal_input(play, input, time);
        }
        let changes = self.stack.take_changes();
        for change in &changes {
            match (change.screen, change.shown) {
                (ScreenId::Dialog(DialogId::Help), true) => self.modal.help.reset(),
                (ScreenId::Dialog(DialogId::About), true) => self.modal.about.reset(),
                (ScreenId::Options, true) => {
                    self.modal.options.reset();
                    if let Some(id) = self.modal.options_focus.take() {
                        self.modal.options.focus_on(OptionsTab::Game, id);
                    }
                }
                (ScreenId::Options, false) => self.modal.options.hidden(),
                (ScreenId::Dialog(DialogId::SaveGame | DialogId::OpenGame), true) => {
                    self.requests.push(HostRequest::ListSaves);
                }
                (ScreenId::Dialog(DialogId::ShareFiles), shown) => {
                    self.requests.push(HostRequest::ShareFiles(shown));
                }
                (ScreenId::Journal, true) => {
                    self.modal.journal.reset();
                    if std::mem::take(&mut self.modal.open_map) {
                        self.modal.journal.set_section(Section::Map);
                    }
                    // A teleporter asks for a place: the focus is on the places of the map.
                    if self.remote_in_use() && !play.teleport_choice() {
                        self.modal.journal.focus_open_tab();
                    }
                }
                _ => {}
            }
        }
        self.pause_for_pages(play, time);
        if !changes.is_empty() {
            self.modal.focus_first = true;
            self.modal.press = None;
            self.modal.items_scroll = None;
            self.modal.items_drag = None;
            self.modal.options_drag = None;
            self.modal.page_drag = None;
            self.modal.bar_drag = None;
            self.modal.glide = None;
            self.focus = None;
        }
    }

    pub(super) fn capturing(&self) -> bool {
        self.stack.is_open(ScreenId::Options)
            && self.modal.options.context() == ScreenContext::Capture
    }

    /// What the screens show now.
    pub(super) fn screens_view(&self, play: &Play) -> ScreensView {
        ScreensView {
            screens: self.stack.screens().to_vec(),
            dialogs: self.modal.dialogs.clone(),
            can_save: play.can_save_world(),
            pages: self.modal.pages,
            seed_spotlight: self.seed_spotlight(),
            focus_look: self.focus_look.is_some(),
        }
    }

    /// The Copy seed button says "Seed copied" now (tests).
    #[cfg(test)]
    pub(super) const fn seed_copied(&self) -> bool {
        self.modal.seed_copied_until.is_some()
    }

    /// The Copy seed button goes back to its label at the end of its "Seed copied" time.
    /// The next part of the glide of a scroll after a finger lifted (`input::fling`).
    pub(super) fn glide_screen(&mut self, play: &mut Play, time: Duration) {
        let Some((mut glide, point)) = self.modal.glide.take() else {
            return;
        };
        if let Some(delta) = glide.step(time)
            && self.screen_wheel(play, point, delta, WheelUnit::Pixels, time)
        {
            self.modal.glide = Some((glide, point));
        }
    }

    /// The wait for a gamepad button in Options ends at its time.
    pub(super) fn tick_options(&mut self, time: Duration) {
        if self.modal.options.tick(time) {
            self.modal.pages += 1;
        }
    }

    pub(super) fn end_seed_copied(&mut self, time: Duration) {
        if self.modal.seed_copied_until.is_some_and(|end| time >= end) {
            self.modal.seed_copied_until = None;
            self.modal.pages += 1;
        }
    }

    /// New game: the seed field is in the spotlight (a dark layer covers the rest): its pad
    /// shows, or it has the focus of the keyboard.
    pub(super) fn seed_spotlight(&self) -> bool {
        self.stack.top() == Some(ScreenId::Dialog(DialogId::NewGame))
            && (self.modal.dialogs.seed_pad().is_some()
                || (self.focus == Some(dialog_view::widget_id::SEED)
                    && self.tracker.kind() == InputKind::Keyboard))
    }

    fn top(&self) -> Option<Top> {
        Some(match self.stack.top()? {
            ScreenId::Dialog(DialogId::Help) => Top::Help,
            ScreenId::Dialog(DialogId::About) => Top::About,
            ScreenId::Dialog(dialog) => Top::Dialog(dialog),
            ScreenId::Options => Top::Options,
            ScreenId::Journal => Top::Journal,
        })
    }

    /// Adds the open screens to `out`. Only the top one gets hit regions and an
    /// accessibility node, and it is the only child of the root then (a modal screen).
    /// A screen that just opened gets its first focus from its build: then it builds again
    /// with that focus, so that the next frame does not change all of it (on the Apple TV
    /// HD, the pause menu drew all the screen again in its second frame).
    pub(super) fn build_screens(
        &mut self,
        out: &mut HudOut,
        play: &Play,
        layout: &Layout,
        state: &HudState,
    ) {
        let first = self.modal.focus_first;
        let before = (
            self.focus,
            out.parts.len(),
            out.hits.len(),
            self.requests.len(),
        );
        self.build_screens_once(out, play, layout, state);
        if first && self.focus != before.0 {
            out.parts.truncate(before.1);
            out.hits.truncate(before.2);
            self.requests.truncate(before.3);
            self.build_screens_once(out, play, layout, state);
        }
        self.upload_icons();
    }

    /// Tells the icon of the profile to the host at the start, and shows more pictures of the
    /// icons while their dialog is open.
    fn follow_app_icon(&mut self, play: &Play) {
        let icon = play.app_icon();
        if !std::mem::replace(&mut self.modal.icons.told, true) && icon != AppIcon::default() {
            self.requests.push(HostRequest::SetAppIcon(icon));
        }
        let icons = &mut self.modal.icons;
        if self.stack.top() == Some(ScreenId::Dialog(DialogId::AppIcon))
            && icons.shown < AppIcon::all().count()
        {
            icons.shown += ICONS_PER_FRAME;
            self.modal.pages += 1;
        }
    }

    fn upload_icons(&mut self) {
        for picture in std::mem::take(&mut self.modal.icons.pictures) {
            let sent = &mut self.modal.icons.sent;
            if !sent.contains(&picture) {
                sent.retain(|other| other.icon != picture.icon);
                sent.push(picture);
                self.requests.push(HostRequest::UploadIcon(picture));
            }
        }
    }

    /// A build of Options from the state of `page`.
    pub(super) fn options_out(
        &self,
        play: &Play,
        page: &mut OptionsPage,
        ctx: &SheetCtx<'_>,
        state: Option<&HudState>,
    ) -> help::PageOut {
        let values = OptionsValues::read(play);
        let sound_font_note = self.modal.sound_font_note.as_ref().map(SoundFontNote::text);
        // A popover under the Options button, except on tvOS (no pointer).
        let popover = ctx.layout.kind != crate::layout::LayoutKind::TvRails
            && ctx.placement == crate::dialogs::DialogPlacement::Popup;
        let opener = state
            .filter(|_| popover)
            .and_then(|state| crate::hud::title::options_opener(state, &ctx.draw()));
        let pad_id = self.tracker.gamepad_id();
        page.build(&OptionsView {
            sheet: ctx,
            values: &values,
            table: play.binding_table(),
            key_style: self.platform.key_style(),
            input: state.map_or_else(|| self.input(), |state| state.input),
            connected: (!pad_id.is_empty()).then(|| self.pad_family(pad_id)),
            sound_font_note: sound_font_note.as_deref(),
            automatic_language: self.automatic_language(play),
            seed: play.world_seed(),
            jedi_items: &play.jedi_items(),
            copy: self.platform != super::Platform::TvOs,
            // On tvOS, Share files shows the game files.
            files: self.game_files.is_some() && !self.platform.needs_file_server(),
            share: self.platform.has_file_server(),
            app_icon: !self.platform.app_icons().is_empty(),
            quit: self.platform.can_quit(),
            minimize: self.platform.can_minimize(),
            copied: self.modal.seed_copied_until.is_some(),
            opener: opener
                .as_ref()
                .map(|(rect, items)| (*rect, items.as_slice())),
        })
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each kind of screen")]
    fn build_screens_once(
        &mut self,
        out: &mut HudOut,
        play: &Play,
        layout: &Layout,
        state: &HudState,
    ) {
        let screens = self.stack.screens().to_vec();
        self.modal.focus_order.clear();
        self.modal.primary = None;
        self.modal.screen_tiles.clear();
        let Some(top_index) = screens.len().checked_sub(1) else {
            return;
        };
        let input = state.input;
        let family = self.pad_family(self.tracker.gamepad_id());
        let key_style = self.platform.key_style();
        let (back_prompt, second_prompt, extras) = self.dialog_inputs(play, input);
        self.follow_save_focus();
        let (width, height) = super::device_size(&layout.viewport);
        let window = IntRect::new(0, 0, width, height);
        let mut nodes = Vec::new();
        let mut own_focus = None;
        let mut focus_mark = None;
        let mut question = None;
        for (index, &screen) in screens.iter().enumerate() {
            let top = index == top_index;
            let ctx = SheetCtx {
                layout,
                painter: self.painter.as_ref(),
                placement: dialog_placement(Some(layout.options_popup)),
                focus: if top { self.focus } else { None },
                hover: if top { state.hover } else { None },
                // With the focus look, the lift shows what a press does.
                continue_prompt: if self.focus_look.is_some() {
                    None
                } else {
                    menu_prompt(UiAction::Interact, input, family, key_style)
                },
                back_prompt: back_prompt.clone(),
                second_prompt: second_prompt.clone(),
                focus_look: if top { self.focus_look } else { None },
                hologram: self.is_hologram(screen),
            };
            let page = match screen {
                ScreenId::Journal => {
                    let px = ctx.draw().px(1.0);
                    let mut built = self.journal_out(play, layout, input, family, key_style);
                    self.modal.screen_tiles.extend(&built.tiles);
                    out.parts.push(built.take_chrome());
                    if top
                        && let Some(rect) =
                            state.hover.and_then(|id| journal_hover(id, &built.hits))
                    {
                        // The back button is a pill; the tabs and the page buttons have
                        // small corners.
                        let radius = if self.skin == Skin::DeepSpace {
                            crate::hologram::RADIUS * px
                        } else if state.hover == Some(crate::screens::journal_view::ids::CLOSE) {
                            rect.height / 2.0
                        } else {
                            8.0 * px
                        };
                        let look = crate::focus_look::hover(rect, radius, px);
                        built.focus_mark.extend(look);
                    }
                    focus_mark = built.take_focus_mark();
                    (built.part, built.hits, built.node, built.focus)
                }
                ScreenId::Options => {
                    let mut page = std::mem::take(&mut self.modal.options);
                    let built = self.options_out(play, &mut page, &ctx, Some(state));
                    self.modal.options = page;
                    question = built.question;
                    (built.part, built.hits, built.node, built.focus)
                }
                ScreenId::Dialog(DialogId::Help) => {
                    let mut built = self.modal.help.build(&HelpView {
                        sheet: &ctx,
                        help: play.help_file(),
                        navigation: self.modal.dialogs.help(),
                        note: self.modal.dialogs.help_note(),
                    });
                    self.upload_pictures(&built.pictures);
                    focus_mark = built.focus_mark.take();
                    (built.part, built.hits, built.node, built.focus)
                }
                ScreenId::Dialog(DialogId::About) => {
                    let built = self.modal.about.build(&AboutView {
                        sheet: &ctx,
                        notices: self.modal.dialogs.notices(),
                    });
                    (built.part, built.hits, built.node, built.focus)
                }
                ScreenId::Dialog(dialog) => {
                    let Some(sheet) =
                        dialog_view::build(&ctx, &self.modal.dialogs, dialog, &extras)
                    else {
                        continue;
                    };
                    out.parts.push(Part {
                        id: dialog_part(index),
                        bounds: window,
                        items: sheet.items,
                    });
                    for &id in &sheet.pictures {
                        if self.modal.dialogs.saves_mut().needs_upload_id(id) {
                            self.requests.push(HostRequest::UploadSavePicture(id));
                        }
                    }
                    if top {
                        self.modal.icons.pictures = sheet.icons;
                        self.modal.icons.places = sheet.icon_places;
                        out.hits.extend(sheet.hits);
                        nodes.extend(sheet.node);
                        self.modal.focus_order = sheet.focus_order;
                        self.modal.primary = sheet.primary;
                        self.modal.items_list = sheet.list;
                    }
                    continue;
                }
            };
            let (part, hits, node, focus) = page;
            out.parts.push(part);
            out.parts.extend(focus_mark.take());
            out.parts.extend(question.take());
            if top {
                out.hits.extend(hits);
                nodes = vec![node];
                own_focus = Some(focus);
                self.modal.focus_order = match screen {
                    ScreenId::Dialog(DialogId::Help) => self.modal.help.focus_order().to_vec(),
                    ScreenId::Dialog(DialogId::About) => self.modal.about.focus_order().to_vec(),
                    _ => Vec::new(),
                };
            }
        }
        out.a11y = nodes;
        let focus_first = std::mem::take(&mut self.modal.focus_first);
        self.modal.own_focus = own_focus.map(OwnFocus);
        if let Some(focus) = own_focus {
            // These screens keep their own focus.
            self.focus = focus;
        } else if focus_first && matches!(input, InputKind::Keyboard | InputKind::Gamepad) {
            self.focus = self.modal.primary;
        }
    }

    /// The save picker: the row with the focus of the keyboard or the gamepad is the
    /// selected row, which the footer buttons use.
    fn follow_save_focus(&mut self) {
        let Some(saving) = self.picker_saving() else {
            return;
        };
        if let Some(row) = self.focus.and_then(dialog_view::save_list::row_of) {
            self.modal.dialogs.saves_mut().select(row, saving);
        }
    }

    /// A direction of the gamepad in a dialog: the focus moves (in the save picker, from
    /// row to row).
    fn dialog_direction(&mut self, focused: Option<WidgetId>, direction: FocusDirection) {
        if !self.picker_move(direction) && !self.icon_move(direction) {
            let backward = matches!(direction, FocusDirection::Up | FocusDirection::Left);
            self.move_focus(focused, backward);
            // The list shows the focused row again.
            self.modal.items_scroll = None;
        }
    }

    /// The save picker is on top: Save (`true`) or Open (`false`).
    fn picker_saving(&self) -> Option<bool> {
        match self.stack.top() {
            Some(ScreenId::Dialog(DialogId::SaveGame)) => Some(true),
            Some(ScreenId::Dialog(DialogId::OpenGame)) => Some(false),
            _ => None,
        }
    }

    /// A direction (arrows, walk keys, gamepad) in the save picker. From top to bottom: the tabs,
    /// the rows, the toggle, the buttons; left and right go along the tabs and the buttons. False
    /// when the picker is not on top.
    fn picker_move(&mut self, direction: FocusDirection) -> bool {
        use dialog_view::save_list::{row_id, row_of};
        use dialog_view::widget_id::{GAME_INDY, GAME_YODA, SAVE_UNUSABLE};
        let Some(saving) = self.picker_saving() else {
            return false;
        };
        let saves = self.modal.dialogs.saves();
        let count = saves.row_count(saving);
        let order = &self.modal.focus_order;
        let there = |id: WidgetId| order.contains(&id).then_some(id);
        let row = (count > 0).then(|| row_id(saves.selected.min(count - 1)));
        let tab = there(match saves.shown_game() {
            GameKind::Indy => GAME_INDY,
            GameKind::Yoda => GAME_YODA,
        });
        let toggle = there(SAVE_UNUSABLE);
        let is_tab = |id: WidgetId| id == GAME_INDY || id == GAME_YODA;
        let buttons: Vec<WidgetId> = order
            .iter()
            .copied()
            .filter(|&id| row_of(id).is_none() && !is_tab(id) && id != SAVE_UNUSABLE)
            .collect();
        let button = buttons.first().copied();
        let beside = |ids: &[WidgetId], id: WidgetId| {
            let at = ids.iter().position(|&other| other == id)?;
            let next = if direction == FocusDirection::Left {
                at.checked_sub(1)?
            } else {
                at + 1
            };
            ids.get(next).copied()
        };
        let next = match (self.focus.and_then(there), direction) {
            (None, _) => row.or(tab).or(toggle).or(button),
            (Some(id), _) if let Some(at) = row_of(id) => match direction {
                FocusDirection::Up if at > 0 => Some(row_id(at - 1)),
                FocusDirection::Up => tab,
                FocusDirection::Down if at + 1 < count => Some(row_id(at + 1)),
                FocusDirection::Down => toggle.or(button),
                FocusDirection::Left | FocusDirection::Right => None,
            },
            (Some(id), FocusDirection::Left | FocusDirection::Right) if is_tab(id) => {
                beside(&[GAME_INDY, GAME_YODA], id)
            }
            (Some(id), FocusDirection::Left | FocusDirection::Right) => beside(&buttons, id),
            (Some(id), FocusDirection::Down) if is_tab(id) => row.or(toggle).or(button),
            (Some(SAVE_UNUSABLE), FocusDirection::Down) => button,
            (Some(SAVE_UNUSABLE), FocusDirection::Up) => row.or(tab),
            (Some(id), FocusDirection::Up) if !is_tab(id) => toggle.or(row).or(tab),
            (Some(_), FocusDirection::Up | FocusDirection::Down) => None,
        };
        if let Some(next) = next {
            self.focus = Some(next);
            // The list shows the focused row again.
            self.modal.items_scroll = None;
        }
        true
    }

    /// A direction in App icon: the nearest icon in it; from the lowest ones to the button, and
    /// back. False when App icon is not on top.
    fn icon_move(&mut self, direction: FocusDirection) -> bool {
        if self.stack.top() != Some(ScreenId::Dialog(DialogId::AppIcon)) {
            return false;
        }
        let places = &self.modal.icons.places;
        let place = |id| places.iter().find(|&&(other, _)| other == id);
        let Some(&(_, from)) = self.focus.and_then(place) else {
            if direction == FocusDirection::Up || self.focus.is_none() {
                self.focus = self.modal.primary;
            }
            return true;
        };
        let next = places
            .iter()
            .filter_map(|&(id, to)| {
                let (dx, dy) = (to.x - from.x, to.y - from.y);
                let (along, across) = match direction {
                    FocusDirection::Up => (-dy, dx.abs()),
                    FocusDirection::Down => (dy, dx.abs()),
                    FocusDirection::Left => (-dx, dy.abs()),
                    FocusDirection::Right => (dx, dy.abs()),
                };
                let same_row =
                    matches!(direction, FocusDirection::Up | FocusDirection::Down) || across < 1.0;
                (along > 1.0 && same_row).then_some((along, across, id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        if let Some((_, _, id)) = next {
            self.focus = Some(id);
        } else if direction == FocusDirection::Down
            && let Some(&last) = self.modal.focus_order.last()
        {
            self.focus = Some(last);
        }
        true
    }

    fn upload_pictures(&mut self, pictures: &[u16]) {
        for &number in pictures {
            if !self.modal.pictures.contains(&number) {
                self.modal.pictures.push(number);
                self.requests.push(HostRequest::UploadPicture(number));
            }
        }
    }

    /// A key event (down, repeat or up). True when a screen used it: the game does not get
    /// it, nor its repeats and its up, also when the screen closed since.
    pub(super) fn screen_key(&mut self, play: &mut Play, key: ScreenKey, time: Duration) -> bool {
        let Some(top) = self.top() else {
            return key.repeat && key.code.is_some_and(|code| self.modal.keys.contains(&code));
        };
        if top != Top::Options
            && self.stack.is_open(ScreenId::Options)
            && self.modal.options.eats_key(play, &key)
        {
            return true;
        }
        let unseen_up = !key.down
            && key
                .code
                .is_some_and(|code| !self.modal.keys.contains(&code));
        if top == Top::Options && unseen_up {
            // The up of a press that the game got, for example of the Esc that opened Options:
            // without it, the game took the next press of that key for no press.
            return false;
        }
        if top == Top::Options {
            let input = self.modal.options.key(play, &key);
            self.options_input(play, input, time);
            self.remember_key(key);
            return true;
        }
        let Some(code) = key.code else {
            return false;
        };
        if !key.down {
            let before = self.modal.keys.len();
            self.modal.keys.retain(|&other| other != code);
            return self.modal.keys.len() != before;
        }
        if key.repeat && self.modal.keys.contains(&code) {
            return true;
        }
        let used = match top {
            Top::Help | Top::About | Top::Dialog(_) => self.top_dialog_key(play, key, time),
            Top::Journal => {
                let input = self.modal.journal.key(&key, play.binding_table());
                self.journal_input(play, input, time)
            }
            Top::Options => false,
        };
        let chord = Chord {
            modifiers: key.modifiers,
            control: Control::Key(code),
        };
        let used = used || (!key.repeat && self.screen_action(play, chord, time));
        if used {
            self.remember_key(key);
        }
        used
    }

    /// A letter of a cheat word while the map shows, as in the original. From its second
    /// letter on, the word gets the key, and not the map: A and D select places there.
    pub(super) fn cheat_key(
        &mut self,
        play: &mut Play,
        key: ScreenKey,
        text: &str,
        time: Duration,
    ) -> bool {
        let on_map = self.stack.top() == Some(ScreenId::Journal)
            && self.modal.journal.section() == Section::Map
            && play.has_map()
            && play.invincible().is_some();
        if !on_map || !key.down || key.repeat || key.modifiers.ctrl {
            return false;
        }
        let (used, cheat) = self.modal.cheats.key(text);
        if let Some(cheat) = cheat {
            play.cheat(cheat, time);
            self.banner = Some((time, cheat_banner(cheat)));
            self.modal.pages += 1;
        }
        if used {
            self.remember_key(key);
        }
        used
    }

    fn remember_key(&mut self, key: ScreenKey) {
        let Some(code) = key.code else {
            return;
        };
        if key.down {
            if !self.modal.keys.contains(&code) {
                self.modal.keys.push(code);
            }
        } else {
            self.modal.keys.retain(|&other| other != code);
        }
    }

    /// The actions of the player for `chord`, in the context of the top screen (section
    /// 6.3): for example the map key closes the map. True when one had an effect.
    fn screen_action(&mut self, play: &mut Play, chord: Chord, time: Duration) -> bool {
        let actions: Vec<UiAction> = play.binding_table().actions(chord).collect();
        if let Some(ScreenId::Dialog(dialog)) = self.stack.top() {
            let link = actions.iter().find_map(|&action| match (action, dialog) {
                (UiAction::SaveGame, DialogId::NewGame | DialogId::Quit | DialogId::Replay) => {
                    Some(dialog_view::widget_id::SAVE_LINK)
                }
                (UiAction::OpenGame, DialogId::NewGame) => Some(dialog_view::widget_id::OPEN_LINK),
                _ => None,
            });
            if let Some(id) = link {
                if !self.is_disabled(id) {
                    self.press_screen(play, id, time);
                }
                return true;
            }
        }
        let mut used = false;
        for action in actions {
            let context = play.ui_context();
            let capturing = self.capturing();
            let outcome = self.stack.ui_action(play, time, context, capturing, action);
            used |= outcome != crate::screens::ActionOutcome::Dropped;
        }
        used
    }

    fn top_dialog_key(&mut self, play: &mut Play, key: ScreenKey, time: Duration) -> bool {
        let Some(ScreenId::Dialog(dialog)) = self.stack.top() else {
            return false;
        };
        let top = self.top();
        match top {
            Some(Top::Help) => {
                let input = self.modal.help.key(&key);
                if self.page_input(play, input, time) {
                    return true;
                }
            }
            Some(Top::About) => {
                let input = self.modal.about.key(&key);
                if self.page_input(play, input, time) {
                    return true;
                }
            }
            _ => {
                let focused = self.focus.filter(|id| self.modal.focus_order.contains(id));
                if focused == Some(dialog_view::widget_id::SEED) && key.down {
                    if let Some(code) = key.code
                        && (self.modal.dialogs.seed_key(code) || self.seed_pad_key(code))
                    {
                        self.modal.pages += 1;
                        return true;
                    }
                    if matches!(key.code, Some(KeyCode::Enter | KeyCode::NumpadEnter)) {
                        // Enter in the field starts the game, as in a form.
                        let result =
                            self.modal
                                .dialogs
                                .key(play, &mut self.stack, dialog, &key, time);
                        return result.used;
                    }
                }
                if let Some(direction) = key_direction(play, key)
                    && (self.picker_move(direction) || self.icon_move(direction))
                {
                    return true;
                }
                if matches!(key.code, Some(KeyCode::Delete | KeyCode::Backspace))
                    && self.picker_saving().is_some()
                {
                    let delete = dialog_view::widget_id::SAVE_DELETE;
                    if !self.is_disabled(delete) {
                        self.press_screen(play, delete, time);
                    }
                    return true;
                }
                match key.code {
                    Some(KeyCode::Tab) => {
                        self.move_focus(focused, key.modifiers.shift);
                        return true;
                    }
                    Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) => {
                        if let Some(id) = focused {
                            self.press_screen(play, id, time);
                            return true;
                        }
                    }
                    _ => {}
                }
            }
        }
        let result = self
            .modal
            .dialogs
            .key(play, &mut self.stack, dialog, &key, time);
        self.dialog_effect(play, result.effect, top, time);
        result.used
    }

    /// Does what a page asks. False for [`PageInput::Unused`].
    fn page_input(&mut self, play: &mut Play, input: PageInput, time: Duration) -> bool {
        match input {
            PageInput::Unused => return false,
            PageInput::Used => {}
            PageInput::Press(button) => {
                let top = self.top();
                let effect = self
                    .modal
                    .dialogs
                    .press(play, &mut self.stack, button, time);
                self.dialog_effect(play, effect, top, time);
            }
            PageInput::Request(request) => self.requests.push(request),
        }
        self.modal.pages += 1;
        true
    }

    /// Does what Options asks. False for [`OptionsInput::Unused`].
    pub(super) fn options_input(
        &mut self,
        play: &mut Play,
        input: OptionsInput,
        time: Duration,
    ) -> bool {
        match input {
            OptionsInput::Unused => return false,
            OptionsInput::Used => {}
            OptionsInput::Close => {
                self.stack.close(play, ScreenId::Options, time);
            }
            OptionsInput::Open(dialog) => {
                let effect = self.modal.dialogs.open(play, &mut self.stack, dialog, time);
                let top = self.top();
                self.dialog_effect(play, effect, top, time);
            }
            OptionsInput::DebugTool { name, close } => {
                play.debug_action(&name, time);
                if close {
                    self.stack.close(play, ScreenId::Options, time);
                }
            }
            OptionsInput::Cheat(cheat) => {
                play.cheat(cheat, time);
                // The switch of the other cheat shows its state.
                if cheat == Cheat::JediItems {
                    self.banner = Some((time, cheat_banner(cheat)));
                }
            }
            OptionsInput::Copy(text) => {
                self.requests.push(HostRequest::CopyText(text));
                self.modal.seed_copied_until = Some(time + SEED_COPIED);
            }
        }
        self.modal.pages += 1;
        true
    }

    /// Does what the journal asks. False for [`JournalInput::Unused`].
    fn journal_input(&mut self, play: &mut Play, input: JournalInput, time: Duration) -> bool {
        match input {
            JournalInput::Unused => return false,
            JournalInput::Close => {
                self.stack.close(play, ScreenId::Journal, time);
            }
            JournalInput::ReadInPeople { zone } => self.modal.journal.open_at(zone),
            JournalInput::Teleport { cell } => {
                play.teleport_to(cell, time);
                self.stack.close(play, ScreenId::Journal, time);
            }
            JournalInput::Used => {}
        }
        self.modal.pages += 1;
        true
    }

    /// A press of the seed field of New game: it takes the focus. A tap, a click, a gamepad
    /// and a remote show its digit pad (with the focus on a key for a gamepad or a remote);
    /// a keyboard types in it with no pad.
    fn edit_seed(&mut self) {
        self.focus = Some(dialog_view::widget_id::SEED);
        if self.modal.pointer_press || self.tracker.touch() {
            // A click or a tap; the kind of input does not change at a click after keys.
            self.modal.dialogs.open_seed_pad(false);
            return;
        }
        match self.tracker.kind() {
            InputKind::Touch | InputKind::Mouse => self.modal.dialogs.open_seed_pad(false),
            InputKind::Gamepad => self.modal.dialogs.open_seed_pad(true),
            InputKind::Keyboard => {}
        }
    }

    /// A key while the digit pad of the seed shows: the arrows move over its keys, Enter
    /// and Space press the key with the focus, Escape hides the pad. False for other keys,
    /// and when the pad does not show.
    fn seed_pad_key(&mut self, code: KeyCode) -> bool {
        let dialogs = &mut self.modal.dialogs;
        let Some(pad) = dialogs.seed_pad() else {
            return false;
        };
        let direction = match code {
            KeyCode::ArrowUp => Some(FocusDirection::Up),
            KeyCode::ArrowDown => Some(FocusDirection::Down),
            KeyCode::ArrowLeft => Some(FocusDirection::Left),
            KeyCode::ArrowRight => Some(FocusDirection::Right),
            _ => None,
        };
        if let Some(direction) = direction {
            dialogs.move_seed_pad(direction);
            return true;
        }
        match (code, pad.focus) {
            (KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space, Some(key)) => {
                dialogs.press_seed_key(key);
                true
            }
            (KeyCode::Escape, _) => {
                dialogs.close_seed_pad();
                true
            }
            _ => false,
        }
    }

    /// The host gave the text of a paste (Ctrl V, ⌘ V, or the Paste menu of a long press on
    /// the field): the seed field, the only text field of New game, takes its digits.
    pub fn text_entered(&mut self, text: &str) {
        if self.stack.top() == Some(ScreenId::Dialog(DialogId::NewGame)) {
            self.modal.dialogs.set_seed_text(text);
            self.modal.pages += 1;
        }
    }

    /// New game: the digits of the seed field and its digit pad (tests).
    #[cfg(test)]
    pub(super) fn seed_field(&self) -> (&str, Option<crate::dialogs::SeedPad>) {
        (
            self.modal.dialogs.seed_text(),
            self.modal.dialogs.seed_pad(),
        )
    }

    /// Tab and Shift+Tab: the next or previous control of the top dialog, round.
    fn move_focus(&mut self, focused: Option<WidgetId>, backward: bool) {
        let order = &self.modal.focus_order;
        if order.is_empty() {
            return;
        }
        let len = order.len();
        let next = match focused.and_then(|id| order.iter().position(|&other| other == id)) {
            Some(index) if backward => (index + len - 1) % len,
            Some(index) => (index + 1) % len,
            None if backward => len - 1,
            None => 0,
        };
        self.focus = Some(order[next]);
    }

    /// A click on the control `id` of the top screen (pointer on a dialog or a page, Enter,
    /// the accessibility layer). False when `id` is no control of it.
    pub(super) fn press_screen(&mut self, play: &mut Play, id: WidgetId, time: Duration) -> bool {
        match self.top() {
            Some(Top::Help) => {
                let input = self.modal.help.click(id);
                self.page_input(play, input, time)
            }
            Some(Top::About) => {
                let input = self.modal.about.click(id);
                self.page_input(play, input, time)
            }
            Some(Top::Dialog(_)) => {
                let Some(button) = dialog_view::button(id) else {
                    return false;
                };
                let effect = self
                    .modal
                    .dialogs
                    .press(play, &mut self.stack, button, time);
                self.dialog_effect(play, effect, None, time);
                if matches!(button, DialogButton::Game(_) | DialogButton::UnusableSaves) {
                    // The picker shows other rows, from the first one.
                    self.modal.items_scroll = None;
                    self.read_other_saves();
                }
                // A pressed row of the picker takes the focus: the focused row is the
                // selected row (`Self::follow_save_focus`).
                if let DialogButton::SaveRow(row) = button
                    && self.picker_saving().is_some()
                {
                    self.focus = Some(dialog_view::save_list::row_id(row));
                }
                true
            }
            Some(Top::Options | Top::Journal) | None => false,
        }
    }

    /// An action of the accessibility layer while a screen with its own state is on top.
    /// True when the screen used it.
    pub(super) fn page_a11y(
        &mut self,
        play: &mut Play,
        action: &A11yAction,
        time: Duration,
    ) -> bool {
        match self.top() {
            Some(Top::Help) => {
                let input = self.modal.help.a11y_action(action);
                self.page_input(play, input, time)
            }
            Some(Top::About) => {
                let input = self.modal.about.a11y_action(action);
                self.page_input(play, input, time)
            }
            Some(Top::Options) => {
                let input = self.modal.options.a11y_action(play, action);
                self.options_input(play, input, time)
            }
            Some(Top::Journal) => {
                let input = self.modal.journal.a11y_action(action);
                self.journal_input(play, input, time)
            }
            Some(Top::Dialog(_)) | None => false,
        }
    }

    /// A wheel turn while a screen is open. True when a screen is open (the HUD then does
    /// not get the wheel).
    pub(super) fn screen_wheel(
        &mut self,
        play: &mut Play,
        point: PointF,
        dy: f32,
        unit: WheelUnit,
        time: Duration,
    ) -> bool {
        match self.top() {
            Some(Top::Help) => {
                let input = self.modal.help.wheel(point, dy, unit);
                self.page_input(play, input, time);
            }
            Some(Top::About) => {
                let input = self.modal.about.wheel(point, dy, unit);
                self.page_input(play, input, time);
            }
            Some(Top::Options) => {
                let input = self.modal.options.wheel(point, dy, unit);
                self.options_input(play, input, time);
            }
            Some(Top::Journal) => {
                let input = self.modal.journal.wheel(point, dy, unit);
                self.journal_input(play, input, time);
            }
            Some(Top::Dialog(DialogId::Items | DialogId::SaveGame | DialogId::OpenGame)) => {
                let delta = match unit {
                    WheelUnit::Lines => dy * crate::ui::WHEEL_LINE,
                    WheelUnit::Pixels => dy / self.modal.items_list.map_or(1.0, |list| list.px),
                };
                self.scroll_items(point, delta);
            }
            Some(Top::Dialog(_)) => {}
            None => return false,
        }
        true
    }

    /// Scrolls the Items list by `delta` CSS px when `point` is over it.
    fn scroll_items(&mut self, point: PointF, delta: f32) {
        if let Some(list) = self.modal.items_list
            && list.view.contains(point)
        {
            let offset = self.modal.items_scroll.unwrap_or(list.offset);
            self.set_items_scroll((offset + delta).clamp(0.0, list.max));
        }
    }

    /// The list of a dialog (Items, the save picker) scrolls to `offset` CSS px. The list
    /// is not in the view of the screens, so a change counts as an input of a page: the
    /// screens are built again.
    fn set_items_scroll(&mut self, offset: f32) {
        if self.modal.items_scroll != Some(offset) {
            self.modal.items_scroll = Some(offset);
            self.modal.pages += 1;
        }
    }

    fn dialog_effect(
        &mut self,
        play: &mut Play,
        effect: Option<DialogEffect>,
        top: Option<Top>,
        time: Duration,
    ) {
        match effect {
            Some(DialogEffect::OpenMap) => self.open_map(play, time),
            Some(DialogEffect::OpenScreen(screen)) => self.open_screen(play, screen, time),
            Some(DialogEffect::SelectItem(index)) => play.select_item(index),
            Some(DialogEffect::UseIcon(icon)) => {
                play.set_app_icon(icon);
                // A click or a tap: the focus does not stay on another icon.
                self.focus = self.focus.map(|_| icon_id(icon));
                self.modal.pages += 1;
                self.requests.push(HostRequest::SetAppIcon(icon));
            }
            Some(DialogEffect::ChooseWorldFile) => self.requests.push(HostRequest::OpenFile),
            Some(DialogEffect::EditSeed) => self.edit_seed(),
            Some(DialogEffect::LeaveSeed) => self.focus = None,
            Some(DialogEffect::PlayGame(world)) => {
                self.requests.push(HostRequest::PlayGame(world));
            }
            Some(DialogEffect::Quit) => self.requests.push(HostRequest::Quit),
            Some(DialogEffect::ChangeFiles) => self.requests.push(HostRequest::ChangeFiles),
            Some(DialogEffect::SendLink) => {
                if let ShareState::Running { url, code } = self.modal.dialogs.share() {
                    let link = dialog_view::share::link_with_code(url, code);
                    self.requests.push(HostRequest::SendLink(link));
                }
            }
            Some(DialogEffect::RestartGame) => {
                if self
                    .game_files
                    .as_ref()
                    .is_some_and(crate::screens::files::Given::ready)
                {
                    self.requests.push(HostRequest::RestartGame);
                }
            }
            Some(effect @ (DialogEffect::DeleteSave | DialogEffect::ExportSave)) => {
                // Delete comes from its question over the picker.
                let saving = self.modal.dialogs.saves().saving();
                if let Some(row) = self.modal.dialogs.saves().selected_save(saving) {
                    let name = row.name.clone();
                    if effect == DialogEffect::DeleteSave {
                        // Delete turns off on "New save": the focus stays on the list.
                        self.focus = Some(dialog_view::save_list::row_id(
                            self.modal.dialogs.saves().selected,
                        ));
                        self.requests.push(HostRequest::DeleteSave { name });
                        self.requests.push(HostRequest::ListSaves);
                    } else {
                        let bytes = row.bytes.clone();
                        self.requests.push(HostRequest::ExportSave { name, bytes });
                    }
                }
            }
            Some(DialogEffect::PlaySave) => {
                if let Some(save) = self.modal.dialogs.saves().selected_save(false) {
                    self.requests.push(HostRequest::PlaySave(ChosenSave {
                        game: save.game,
                        name: save.name.clone(),
                        modified_ms: save.modified_ms,
                        bytes: save.bytes.clone(),
                    }));
                }
            }
            Some(DialogEffect::Scroll(scroll)) => {
                match top {
                    Some(Top::Help) => {
                        self.modal.help.scroll(scroll);
                    }
                    Some(Top::About) => {
                        self.modal.about.step(scroll);
                    }
                    _ => {}
                }
                self.modal.pages += 1;
            }
            None => {}
        }
    }

    /// The gamepad poll while a screen is open: the capture of Options first (rule R2),
    /// then the top screen. Gives the rest of the poll for the core.
    pub(super) fn screen_pad(
        &mut self,
        play: &mut Play,
        mut poll: GamepadPoll,
        buttons: &[f32],
        axes: &[f32],
        remote: bool,
        time: Duration,
    ) -> GamepadPoll {
        if self.stack.is_open(ScreenId::Options) {
            let state = PadState {
                buttons: buttons.iter().map(|&value| value >= BUTTON_DOWN).collect(),
                axes: axes.to_vec(),
            };
            let waited = self.modal.options.capturing_gamepad();
            let eaten: Vec<Control> = self
                .modal
                .options
                .gamepad(play, poll.index, &state, remote)
                .into_iter()
                .filter_map(|control| control.chord().map(|chord| chord.control))
                .collect();
            poll.events.retain(|event| !eaten.contains(&event.control));
            if self.modal.options.capturing_gamepad() {
                return poll;
            }
            if waited {
                self.modal.pages += 1;
            }
        }
        let mut rest = Vec::with_capacity(poll.events.len());
        for event in std::mem::take(&mut poll.events) {
            let held = (event.device, event.control);
            match event.change {
                Change::Down => {
                    if self.screen_pad_down(play, event.control, time) {
                        self.modal.pads.push(held);
                        continue;
                    }
                }
                Change::Up => {
                    if self.top() == Some(Top::Journal) {
                        let input = self.modal.journal.pad_up(event.control, time);
                        self.journal_input(play, input, time);
                    }
                    if let Some(index) = self.modal.pads.iter().position(|&pad| pad == held) {
                        self.modal.pads.remove(index);
                        continue;
                    }
                }
            }
            rest.push(event);
        }
        poll.events = rest;
        poll
    }

    /// The link of New game, Quit or Replay that the gamepad button `control` presses (X
    /// saves; Y opens a game file, in New game only). None on a Siri Remote, whose
    /// Play/Pause is X.
    fn link_of(&self, dialog: DialogId, control: Control) -> Option<WidgetId> {
        let links = matches!(
            dialog,
            DialogId::NewGame | DialogId::Quit | DialogId::Replay
        );
        if !links
            || self
                .pad_family(self.tracker.gamepad_id())
                .remote()
                .is_some()
        {
            return None;
        }
        match control {
            Control::Gamepad(button) if button == dialog_view::SAVE_PAD => {
                Some(dialog_view::widget_id::SAVE_LINK)
            }
            Control::Gamepad(button)
                if button == dialog_view::OPEN_PAD && dialog == DialogId::NewGame =>
            {
                Some(dialog_view::widget_id::OPEN_LINK)
            }
            _ => None,
        }
    }

    /// A gamepad press while the digit pad of the seed shows: the directions move over its
    /// keys, A presses the key with the focus, and B hides the pad.
    fn seed_pad_button(&mut self, control: Control, answer: Option<DialogAnswer>) {
        let dialogs = &mut self.modal.dialogs;
        if let Some(direction) = pad_direction(control) {
            dialogs.move_seed_pad(direction);
        } else if answer == Some(DialogAnswer::Ok) {
            match dialogs.seed_pad().and_then(|pad| pad.focus) {
                Some(key) => {
                    dialogs.press_seed_key(key);
                }
                None => dialogs.open_seed_pad(true),
            }
        } else if answer == Some(DialogAnswer::Close) {
            dialogs.close_seed_pad();
        }
        self.modal.pages += 1;
    }

    /// A direction for a page that scrolls: with a Siri Remote the page follows the thumb,
    /// as the game text (the user, 2026-12-22), so a swipe up is a move down the page. Help
    /// with links takes the moves as they are, as all focus moves: a swipe down goes to the
    /// next link (the user, 2026-12-22: flipped, the focus did not get past the first
    /// link). So do the buttons over the Help page: the page is under them.
    fn follow_thumb(&self, top: Top, direction: FocusDirection) -> FocusDirection {
        let remote = self
            .pad_family(self.tracker.gamepad_id())
            .remote()
            .is_some()
            && !(top == Top::Help && (self.modal.help.on_buttons() || self.modal.help.has_links()));
        match direction {
            FocusDirection::Up if remote => FocusDirection::Down,
            FocusDirection::Down if remote => FocusDirection::Up,
            other => other,
        }
    }

    /// One gamepad press while a screen is open. True when the screen used it.
    fn screen_pad_down(&mut self, play: &mut Play, control: Control, time: Duration) -> bool {
        let Some(top) = self.top() else {
            return false;
        };
        let answer = dialog_key(control);
        match top {
            Top::Options => {
                let input = if let Some(direction) = pad_direction(control) {
                    self.modal.options.pad(play, direction)
                } else if let Some(forward) = shoulder(control) {
                    self.modal.options.next_tab(play, forward)
                } else if answer == Some(DialogAnswer::Ok) {
                    self.modal.options.activate_focus(play)
                } else if answer == Some(DialogAnswer::Close) {
                    self.modal.options.back(play)
                } else if play
                    .binding_table()
                    .chords(UiAction::Options)
                    .contains(&Chord::new(control))
                {
                    self.modal.options.toggle(play)
                } else {
                    OptionsInput::Unused
                };
                self.options_input(play, input, time)
            }
            Top::Help | Top::About => {
                if let Some(direction) = pad_direction(control).map(|d| self.follow_thumb(top, d)) {
                    let input = if top == Top::Help {
                        self.modal.help.pad(direction)
                    } else {
                        self.modal.about.pad(direction)
                    };
                    if self.page_input(play, input, time) {
                        return true;
                    }
                }
                if answer == Some(DialogAnswer::Ok)
                    && top == Top::Help
                    && self.modal.help.focus().is_some()
                {
                    let input = self.modal.help.activate_focus();
                    if self.page_input(play, input, time) {
                        return true;
                    }
                }
                self.answer_top_dialog(play, answer, time)
            }
            Top::Dialog(DialogId::NoJournal | DialogId::GameMessage)
                if answer == Some(DialogAnswer::Close) =>
            {
                // Answer D3: one button, only A answers; B does nothing.
                true
            }
            Top::Dialog(dialog @ (DialogId::StoryComplete | DialogId::GameOver)) => {
                // Answer D3: two buttons and no Cancel. A is the first, X (Play/Pause on
                // the Siri Remote) the second; B does nothing.
                if control == Control::Gamepad(GamepadButton::West) {
                    let id = if dialog == DialogId::StoryComplete {
                        dialog_view::widget_id::REPLAY_STORY
                    } else {
                        dialog_view::widget_id::NEW_GAME
                    };
                    return self.press_screen(play, id, time);
                }
                answer == Some(DialogAnswer::Close) || self.answer_top_dialog(play, answer, time)
            }
            Top::Dialog(DialogId::NewGame) if self.modal.dialogs.seed_pad().is_some() => {
                self.seed_pad_button(control, answer);
                true
            }
            Top::Dialog(dialog) if let Some(id) = self.link_of(dialog, control) => {
                if !self.is_disabled(id) {
                    self.press_screen(play, id, time);
                }
                true
            }
            Top::Dialog(_) => {
                // The directions move the focus, and A uses the focused control: also to
                // Cancel (the user, 2026-12-22; before, only dialogs with more than two
                // controls, answer D3).
                let focused = self.focus.filter(|id| self.modal.focus_order.contains(id));
                if let Some(direction) = pad_direction(control) {
                    self.dialog_direction(focused, direction);
                    return true;
                }
                if answer == Some(DialogAnswer::Ok)
                    && let Some(id) = focused
                {
                    return self.press_screen(play, id, time);
                }
                self.answer_top_dialog(play, answer, time)
            }
            Top::Journal => {
                self.modal.last_tap = Some(control);
                let remote = self.pad_family(self.tracker.gamepad_id()).remote();
                let journal = &mut self.modal.journal;
                let input = if remote.is_some() {
                    journal.remote_pad_down(control, play.binding_table(), time)
                } else {
                    journal.pad_down(control, play.binding_table(), time)
                };
                self.journal_input(play, input, time)
                    || self.screen_action(play, Chord::new(control), time)
            }
        }
    }

    /// Continue or Close in the top dialog (rule R1).
    fn answer_top_dialog(
        &mut self,
        play: &mut Play,
        answer: Option<DialogAnswer>,
        time: Duration,
    ) -> bool {
        let (Some(answer), Some(ScreenId::Dialog(dialog))) = (answer, self.stack.top()) else {
            return false;
        };
        let top = self.top();
        let result = self
            .modal
            .dialogs
            .answer(play, &mut self.stack, dialog, answer, time);
        self.dialog_effect(play, result.effect, top, time);
        result.used
    }

    /// A pointer event while a screen is open. Options acts on the press (and drags its
    /// sliders); the map selects under a moving pointer; elsewhere a press and a release
    /// on the same control click it. Presses out of the controls do nothing (a stray tap
    /// does not cancel a question).
    pub(super) fn screen_pointer(
        &mut self,
        play: &mut Play,
        sample: PointerSample,
        time: Duration,
    ) {
        let point = PointF {
            x: sample.x,
            y: sample.y,
        };
        let under = self
            .hits
            .hit_test(point)
            .filter(|&id| self.is_screen_control(id) && !self.is_disabled(id));
        let pressed = self
            .modal
            .press
            .filter(|&(pointer, _)| pointer == sample.id)
            .map(|(_, id)| id);
        let top = self.top();
        match sample.phase {
            PointerPhase::Down if sample.button == PointerButton::Primary => {
                // A touch stops a glide, as on iOS.
                self.modal.glide = None;
                self.modal.fling = (Fling::default(), point);
                if self.press_bar(top, sample.id, point) {
                    return;
                }
                self.modal.press = under.map(|id| (sample.id, id));
                // A control outside the panel (the layer of the seed pad) takes the press.
                self.modal.outside_press = under
                    .is_none()
                    .then(|| self.outside_close(point))
                    .flatten()
                    .map(|_| sample.id);
                self.start_drags(top, &sample, point, under);
                if let (Some(Top::Options), Some(id), None) = (top, under, self.modal.options_drag)
                {
                    let input = self.modal.options.click(play, id, point);
                    self.options_input(play, input, time);
                }
            }
            PointerPhase::Move if self.drag_bar(sample.id, point) => {}
            PointerPhase::Move if self.items_drag(sample.id, point, time) => {}
            PointerPhase::Move if self.options_drag(play, sample.id, point, time) => {}
            PointerPhase::Move if self.page_drag(play, sample.id, point, time) => {}
            PointerPhase::Move => match (top, pressed) {
                (Some(Top::Options), Some(id)) => {
                    let input = self.modal.options.drag(play, id, point);
                    self.options_input(play, input, time);
                }
                (Some(Top::Journal), _) => {
                    let input = self.modal.journal.pointer_move(point);
                    self.journal_input(play, input, time);
                }
                _ => {}
            },
            PointerPhase::Up
                if self
                    .modal
                    .bar_drag
                    .is_some_and(|drag| drag.pointer == sample.id) =>
            {
                self.modal.bar_drag = None;
            }
            PointerPhase::Up => {
                self.start_glide(time);
                self.modal.items_drag = None;
                self.modal.page_drag = None;
                if self.modal.outside_press.take() == Some(sample.id)
                    && let Some(close) = self.outside_close(point)
                {
                    self.modal.options_drag = None;
                    self.press_close(play, top, close, point, time);
                    return;
                }
                let options_tap = self.modal.options_drag.take().is_some();
                if let Some(id) = pressed {
                    self.modal.press = None;
                    if under == Some(id) {
                        match top {
                            Some(Top::Journal) => {
                                let input = self.modal.journal.click(id);
                                self.journal_input(play, input, time);
                            }
                            Some(Top::Options) => {
                                if options_tap {
                                    let input = self.modal.options.click(play, id, point);
                                    self.options_input(play, input, time);
                                }
                            }
                            _ => {
                                self.modal.pointer_press = true;
                                self.press_screen(play, id, time);
                                self.modal.pointer_press = false;
                            }
                        }
                    }
                }
            }
            PointerPhase::Cancel => self.cancel_pointer(),
            PointerPhase::Down | PointerPhase::Leave => {}
        }
    }

    /// The close button of the top screen, when `point` is outside the panel of the screen
    /// and the close button can be pressed now. A screen with no close button (a dialog
    /// with no Cancel) or with no panel bounds gives `None`.
    fn outside_close(&self, point: PointF) -> Option<WidgetId> {
        let close = match self.top()? {
            Top::Help => crate::screens::help::ids::CLOSE,
            Top::About => crate::screens::about::ids::CLOSE,
            Top::Options => crate::screens::options_view::ids::CLOSE,
            Top::Dialog(_) => dialog_view::widget_id::CLOSE,
            Top::Journal => crate::screens::journal_view::ids::CLOSE,
        };
        let panel = panel_bounds(self.last_root.as_ref()?, close)?;
        (!panel.contains(point) && !self.is_disabled(close)).then_some(close)
    }

    /// A click on the close button `close` of the top screen `top`.
    fn press_close(
        &mut self,
        play: &mut Play,
        top: Option<Top>,
        close: WidgetId,
        point: PointF,
        time: Duration,
    ) {
        match top {
            Some(Top::Journal) => {
                let input = self.modal.journal.click(close);
                self.journal_input(play, input, time);
            }
            Some(Top::Options) => {
                let input = self.modal.options.click(play, close, point);
                self.options_input(play, input, time);
            }
            _ => {
                self.modal.pointer_press = true;
                self.press_screen(play, close, time);
                self.modal.pointer_press = false;
            }
        }
    }

    /// The system took the pointer: no press and no drag goes on.
    fn cancel_pointer(&mut self) {
        self.modal.press = None;
        self.modal.outside_press = None;
        self.modal.items_drag = None;
        self.modal.options_drag = None;
        self.modal.page_drag = None;
        self.modal.bar_drag = None;
        self.modal.glide = None;
    }

    /// A drag ends: the scroll goes on with the speed of the last moves.
    fn start_glide(&mut self, time: Duration) {
        let dragged = self.modal.items_drag.is_some()
            || self.modal.options_drag.is_some()
            || self.modal.page_drag.is_some();
        if dragged {
            let (fling, start) = std::mem::take(&mut self.modal.fling);
            let k = self.dpr_f32() / self.scale_f32();
            self.modal.glide = fling.release(time, k).map(|glide| (glide, start));
        }
    }

    /// A press at `point` on a scroll bar of the top screen: the thumb goes under the
    /// pointer and follows it until the release. True when the press is on a bar.
    fn press_bar(&mut self, top: Option<Top>, pointer: u64, point: PointF) -> bool {
        let grabbed = match top {
            Some(Top::Dialog(DialogId::Items | DialogId::SaveGame | DialogId::OpenGame)) => {
                self.modal.items_list.and_then(|list| {
                    let grip = crate::screens::help::BAR_GRIP * list.px;
                    list.bar?.press(point, grip).map(|grab| (0, grab))
                })
            }
            Some(Top::Help) => self.modal.help.bar_press(point),
            Some(Top::About) => self.modal.about.bar_press(point).map(|grab| (0, grab)),
            Some(Top::Options) => self.modal.options.bar_press(point).map(|grab| (0, grab)),
            Some(Top::Dialog(_) | Top::Journal) | None => None,
        };
        let Some((bar, grab)) = grabbed else {
            return false;
        };
        self.modal.bar_drag = Some(BarDrag { pointer, bar, grab });
        self.move_bar(bar, point.y, grab);
        true
    }

    /// A move of the pointer that holds a thumb. True when it holds one.
    fn drag_bar(&mut self, pointer: u64, point: PointF) -> bool {
        let Some(drag) = self.modal.bar_drag.filter(|drag| drag.pointer == pointer) else {
            return false;
        };
        self.move_bar(drag.bar, point.y, drag.grab);
        true
    }

    /// The thumb of the bar `bar` of the top screen goes to the pointer at `y`.
    fn move_bar(&mut self, bar: usize, y: f32, grab: f32) {
        let moved = match self.top() {
            Some(Top::Help) => self.modal.help.bar_drag(bar, y, grab),
            Some(Top::About) => self.modal.about.bar_drag(y, grab),
            Some(Top::Options) => self.modal.options.bar_drag(y, grab),
            Some(Top::Dialog(_)) => {
                if let Some(list) = self.modal.items_list
                    && let Some(place) = list.bar
                {
                    // The list scroll is in CSS px of the sheet.
                    self.set_items_scroll(list.max * place.part(y, grab));
                }
                false
            }
            Some(Top::Journal) | None => false,
        };
        if moved {
            self.modal.pages += 1;
        }
    }

    /// A move of the pointer that drags the Items list (answer D4). Past the tap distance
    /// the list follows the pointer, and the press selects no item. True when it drags.
    fn items_drag(&mut self, pointer: u64, point: PointF, time: Duration) -> bool {
        let (Some((id, start_y, start)), Some(list)) =
            (self.modal.items_drag, self.modal.items_list)
        else {
            return false;
        };
        if id != pointer {
            return false;
        }
        let moved = point.y - start_y;
        // A press on a row is still a click in the tap distance; the drag ends it.
        if self.modal.press.is_some()
            && moved.abs() <= crate::input::tap::TAP_MAX_DISTANCE * list.px
        {
            return true;
        }
        self.modal.press = None;
        self.set_items_scroll((start - moved / list.px).clamp(0.0, list.max));
        self.modal.fling.0.track(time, point.y);
        true
    }

    /// A move of a finger that drags the tab of Options. Past the tap distance the tab
    /// follows the finger, and the press does nothing. True when it drags.
    fn options_drag(
        &mut self,
        play: &mut Play,
        pointer: u64,
        point: PointF,
        time: Duration,
    ) -> bool {
        let Some((id, start_y, start)) = self.modal.options_drag else {
            return false;
        };
        if id != pointer {
            return false;
        }
        let moved = point.y - start_y;
        let k = self.modal.options.scale();
        if self.modal.press.is_some() && moved.abs() <= crate::input::tap::TAP_MAX_DISTANCE * k {
            return true;
        }
        self.modal.press = None;
        self.modal.fling.0.track(time, point.y);
        let input = self.modal.options.drag_scroll(start, moved);
        self.options_input(play, input, time);
        true
    }

    /// A press can start a drag: on the Items list, or of a finger on the tab of Options or
    /// on a page.
    fn start_drags(
        &mut self,
        top: Option<Top>,
        sample: &PointerSample,
        point: PointF,
        under: Option<WidgetId>,
    ) {
        self.modal.items_drag = self
            .modal
            .items_list
            .filter(|list| {
                matches!(
                    top,
                    Some(Top::Dialog(
                        DialogId::Items | DialogId::SaveGame | DialogId::OpenGame
                    ))
                ) && list.view.contains(point)
            })
            .map(|list| {
                let offset = self.modal.items_scroll.unwrap_or(list.offset);
                (sample.id, point.y, offset)
            });
        let finger = sample.kind != PointerKind::Mouse;
        // A finger can scroll the tab of Options: a press there waits for the release.
        self.modal.options_drag = (top == Some(Top::Options) && finger)
            .then(|| self.modal.options.drag_start(point, under))
            .flatten()
            .map(|offset| (sample.id, point.y, offset));
        self.modal.page_drag = (matches!(top, Some(Top::Help | Top::About | Top::Journal))
            && finger)
            .then_some(PageDrag {
                pointer: sample.id,
                start: point,
                last_y: point.y,
                moving: false,
            });
    }

    /// A move of a finger on Help, About or the journal: see [`PageDrag`]. True when it
    /// drags.
    fn page_drag(&mut self, play: &mut Play, pointer: u64, point: PointF, time: Duration) -> bool {
        let Some(mut drag) = self.modal.page_drag.filter(|drag| drag.pointer == pointer) else {
            return false;
        };
        let k = self.dpr_f32() / self.scale_f32();
        if !drag.moving && (point.y - drag.start.y).abs() <= crate::input::tap::TAP_MAX_DISTANCE * k
        {
            return false;
        }
        if !drag.moving {
            drag.moving = true;
            self.modal.press = None;
        }
        let dy = drag.last_y - point.y;
        drag.last_y = point.y;
        self.modal.fling.0.track(time, point.y);
        self.modal.page_drag = Some(drag);
        self.screen_wheel(play, drag.start, dy, WheelUnit::Pixels, time);
        true
    }

    fn is_screen_control(&self, id: WidgetId) -> bool {
        match self.top() {
            Some(Top::Options) => OPTIONS_CONTROLS.contains(&id.0),
            Some(Top::Help | Top::About) => self.modal.focus_order.contains(&id),
            Some(Top::Dialog(_)) => dialog_view::button(id).is_some(),
            Some(Top::Journal) => JOURNAL_CONTROLS.contains(&id.0),
            None => false,
        }
    }

    /// The element under the pointer is a control of a screen.
    pub(super) fn hovers_screen_control(&self) -> bool {
        self.hover
            .current()
            .is_some_and(|id| self.is_screen_control(id))
    }
}

/// The action whose gamepad button presses the second button of a dialog with no Cancel:
/// X, or Play/Pause on the Siri Remote, with the default bindings (answer D3).
const SECOND_ACTION: UiAction = UiAction::Attack;

/// The focus direction of a D-pad button or a left stick direction.
/// The direction of a key in a list: an arrow, or a key of a walk direction (WASD by
/// default), as the hero walks.
fn key_direction(play: &Play, key: ScreenKey) -> Option<FocusDirection> {
    let code = key.code?;
    let arrow = match code {
        KeyCode::ArrowUp => Some(FocusDirection::Up),
        KeyCode::ArrowDown => Some(FocusDirection::Down),
        KeyCode::ArrowLeft => Some(FocusDirection::Left),
        KeyCode::ArrowRight => Some(FocusDirection::Right),
        _ => None,
    };
    let chord = Chord {
        modifiers: key.modifiers,
        control: Control::Key(code),
    };
    arrow.or_else(|| {
        play.binding_table()
            .actions(chord)
            .find_map(|action| match action {
                UiAction::Walk(Direction8::Up) => Some(FocusDirection::Up),
                UiAction::Walk(Direction8::Down) => Some(FocusDirection::Down),
                UiAction::Walk(Direction8::Left) => Some(FocusDirection::Left),
                UiAction::Walk(Direction8::Right) => Some(FocusDirection::Right),
                _ => None,
            })
    })
}

const fn pad_direction(control: Control) -> Option<FocusDirection> {
    Some(match control {
        Control::Gamepad(GamepadButton::DPadUp) | Control::Stick(Stick::Left, Direction8::Up) => {
            FocusDirection::Up
        }
        Control::Gamepad(GamepadButton::DPadDown)
        | Control::Stick(Stick::Left, Direction8::Down) => FocusDirection::Down,
        Control::Gamepad(GamepadButton::DPadLeft)
        | Control::Stick(Stick::Left, Direction8::Left) => FocusDirection::Left,
        Control::Gamepad(GamepadButton::DPadRight)
        | Control::Stick(Stick::Left, Direction8::Right) => FocusDirection::Right,
        _ => return None,
    })
}

/// LB (`false`) and RB (`true`): the previous and the next tab.
const fn shoulder(control: Control) -> Option<bool> {
    match control {
        Control::Gamepad(GamepadButton::LeftShoulder) => Some(false),
        Control::Gamepad(GamepadButton::RightShoulder) => Some(true),
        _ => None,
    }
}

impl Ui {
    /// A key went up. True when a screen used its down (also when the screen closed
    /// since).
    pub(super) fn release_screen_key(&mut self, code: KeyCode) -> bool {
        let before = self.modal.keys.len();
        self.modal.keys.retain(|&other| other != code);
        self.modal.keys.len() != before
    }
}

/// The bounds of the nearest dialog node around the node `id` in `node`.
fn panel_bounds(node: &crate::a11y::A11yNode, id: WidgetId) -> Option<crate::IntRect> {
    use crate::a11y::A11yRole;
    if node.id == id {
        return None;
    }
    let inside = node.children.iter().find(|child| contains_id(child, id))?;
    panel_bounds(inside, id).or_else(|| {
        matches!(node.role, A11yRole::Dialog | A11yRole::AlertDialog)
            .then_some(node.bounds)
            .flatten()
    })
}

fn contains_id(node: &crate::a11y::A11yNode, id: WidgetId) -> bool {
    node.id == id || node.children.iter().any(|child| contains_id(child, id))
}

/// The key caps of the first keyboard chord of `action`, for a link of a dialog (empty: no
/// key).
fn link_caps(table: &BindingTable, action: UiAction, key_style: KeyStyle) -> Vec<String> {
    table
        .prompt_chord(action, ControlKind::Keyboard)
        .map_or_else(Vec::new, |chord| {
            chord.key_caps(key_style, GamepadStyle::Generic)
        })
}
