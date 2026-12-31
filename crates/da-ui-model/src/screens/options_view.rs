//! The Options screen ("Settings"): the tabs Sound, Game, Controls and, in debug mode only,
//! Debug, as a popup near the top, or as a sheet from the bottom when the viewport is
//! smaller than [`crate::layout::OPTIONS_POPUP_FITS`]. A port of the deleted
//! `web/ui/screens/options/options.js` and `options.css` and of the debug panel
//! `web/ui/debug-panel.js` (read them with `git show 43f7f98:<file>`). The state logic
//! (tabs, speed steps, capture of a control, conflicts, keys) is in [`crate::options`].
//!
//! # State
//!
//! [`OptionsPage`] keeps the logic state ([`OptionsScreen`]: the tab and the capture), the
//! keyboard focus, the scroll of the tab, the chosen button symbols, the last poll of each
//! gamepad and the geometry of the last build. The values (volumes, speed, difficulty,
//! toggles, debug mode, synthesizer, bindings) are not kept here: each build reads them
//! ([`OptionsValues::read`], [`Play::binding_table`]) and each change writes them at once
//! through [`OptionsCore`] (the calls of [`Play`]).
//!
//! # API (for the step that wires Options into `Ui`)
//!
//! - Options opens: [`OptionsPage::reset`] (the focus goes to the selected tab). Options
//!   closes: [`OptionsPage::hidden`] (the capture stops).
//! - Each frame: [`OptionsPage::build`] with an [`OptionsView`] gives a [`PageOut`]: one
//!   [`Part`](crate::Part) ([`PART`]), the hit regions, the dialog node and the focused
//!   widget. Give [`SheetCtx::placement`] from
//!   [`crate::dialogs::dialog_placement`]`(Some(layout.options_popup))`.
//! - A key event (down, repeat and up) while Options is on top: [`OptionsPage::key`]. It
//!   uses all keys, so that the game gets none (rule R3). While Options is not on top,
//!   give each key event to [`OptionsPage::eats_key`] first and drop the key when it gives
//!   true: the key that a capture took stays out of the game until its release (rule R2).
//! - Each gamepad poll, while Options is open, before the gamepad actions go anywhere:
//!   [`OptionsPage::gamepad`] for each pad. Drop the actions of the controls that it gives
//!   (rule R2: the control that a capture took does nothing until its release). While
//!   [`OptionsPage::capturing_gamepad`] is true, give no gamepad action to the screen.
//! - A gamepad direction: [`OptionsPage::pad`]. Gamepad A: [`OptionsPage::activate_focus`].
//!   Gamepad B: [`OptionsPage::back`]. The Options action: [`OptionsPage::toggle`]. LB and
//!   RB: [`OptionsPage::next_tab`].
//! - The time of each frame: [`OptionsPage::tick`] (the wait for a gamepad button has an
//!   end).
//! - A pointer press on a hit region: [`OptionsPage::click`] with the point; a move with
//!   the pointer down on a slider: [`OptionsPage::drag`].
//! - A wheel turn: [`OptionsPage::wheel`]. An action of the accessibility layer:
//!   [`OptionsPage::a11y_action`].
//! - [`OptionsPage::context`] is the [`ScreenContext`] while Options is on top.
//!
//! Each input gives an [`OptionsInput`]: `Used` needs only a new frame; `Close` closes
//! Options; `Open` opens a dialog on top of Options ([`crate::ui::Ui::open_dialog`]);
//! `DebugTool` asks for [`Play::debug_action`] (and closes Options when `close` is true).
//!
//! # Ids
//!
//! Options uses the widget ids 7000 to 7999 ([`ids`]) and the part ids [`PART`] (280) and
//! [`QUESTION_PART`] (281).

mod body;
mod editor;
#[cfg(test)]
mod tests;

use std::time::Duration;

use da_engine::Cheat;
use da_frontend::{
    BindingTable, Chord, DebugTool, KeyStyle, Language, LanguageChoice, MAX_VOLUME, Play,
    Synthesizer, TOGGLES, Toggle, Toggles, UiAction, Volume,
};
use da_input::{ControlKind, GamepadStyle, KeyCode};

use crate::a11y::{A11yAction, A11yNode, A11yRole, A11yValue, ScrollDirection};
use crate::dialogs::{DialogId, DialogPlacement, PageScroll, SEED_DIGITS};
use crate::hit::FocusDirection;
use crate::hud::Symbol;
use crate::hud::draw::{Ctx, PAD_SYMBOL, Text, focus_ring, hit, round_rect};
use crate::input::WheelUnit;
use crate::input::detect::InputKind;
use crate::input::gamepad_ids::PadFamily;
use crate::input::symbols::{KeyCap, gamepad_glyph};
use crate::options::{
    BindingCore, ConflictMap, DIFFICULTY, OptionsKey, OptionsScreen, OptionsTab, PadControl,
    PadState, SPEED_STEPS, action_label, changed_actions, speed_shown, speed_step, speed_tick,
    tabs,
};
use crate::screens::ScreenContext;
use crate::screens::ScreenKey;
use crate::screens::help::{PageOut, ScrollBox, dark_bar_colors, window_bounds};
use crate::screens::sheet::{self, Block, Close, Sheet, SheetCtx};
use crate::theme::{FontRole, ink, panel, text as text_color};
use crate::{DrawItem, Paint, PartId, PointF, RectF, Shape, WidgetId};

use body::{
    Body, ButtonSpec, CHOICE, CellSpec, Columns, FAMILY, Focusable, Piece, RowSpec, SliderSpec,
    TOOL, count, intersect, track_fraction,
};

/// The scene part of Options.
pub const PART: PartId = PartId(280);
/// The scene part of a question over Options.
pub const QUESTION_PART: PartId = PartId(281);

/// The CSS px of the focus ring outside its element (see [`focus_ring`]), and 1 more.
const FOCUS_RING_ROOM: f32 = 4.0;

/// The widget ids of Options.
pub mod ids {
    use crate::WidgetId;
    pub const DIALOG: WidgetId = WidgetId(7000);
    pub const CLOSE: WidgetId = WidgetId(7001);
    pub const TAB_LIST: WidgetId = WidgetId(7002);
    /// The tab panel: the scroll area.
    pub const PANEL: WidgetId = WidgetId(7003);
    pub const RESET_ALL: WidgetId = WidgetId(7004);
    pub const DIFFICULTY: WidgetId = WidgetId(7007);
    pub const SPEED: WidgetId = WidgetId(7008);
    /// The Copy button of the world seed (Game tab).
    pub const COPY_SEED: WidgetId = WidgetId(7009);
    /// The cheats of Yoda Stories (Game tab).
    pub const INVINCIBLE: WidgetId = WidgetId(7010);
    pub const JEDI_ITEMS: WidgetId = WidgetId(7011);
    /// `TAB_FIRST + index` in the order of [`crate::options::tabs`].
    pub const TAB_FIRST: u64 = 7020;
    /// In the order of `Volume::CONTROLS`.
    pub const VOLUME_FIRST: u64 = 7030;
    /// In the order of `TOGGLES`.
    pub const TOGGLE_FIRST: u64 = 7040;
    pub const FAMILY_FIRST: u64 = 7050;
    /// In the order of `Synthesizer::ALL`.
    pub const SYNTH_FIRST: u64 = 7060;
    pub const EXAMPLE_FIRST: u64 = 7070;
    pub const LINK_FIRST: u64 = 7080;
    /// In the order of `LanguageChoice::ALL`.
    pub const LANGUAGE_FIRST: u64 = 7090;
    /// The debug tools that are not toggles, in the order of `DebugTool::all`.
    pub const TOOL_FIRST: u64 = 7100;
    /// The binding rows: `+ index` in `UiAction::ALL`.
    pub const ROW_FIRST: u64 = 7500;
    /// The static texts.
    pub const TEXT_FIRST: u64 = 7600;
    /// The page of an action.
    pub const BACK: WidgetId = WidgetId(7700);
    pub const ADD_KEY: WidgetId = WidgetId(7701);
    pub const ADD_PAD: WidgetId = WidgetId(7702);
    pub const RESET_ONE: WidgetId = WidgetId(7703);
    pub const DONE: WidgetId = WidgetId(7704);
    pub const CANCEL_WAIT: WidgetId = WidgetId(7705);
    /// Takes back the last move of a control (Controls tab).
    pub const UNDO: WidgetId = WidgetId(7706);
    /// The controls of the action, in their order.
    pub const KEY_CHIP_FIRST: u64 = 7710;
    pub const PAD_CHIP_FIRST: u64 = 7740;
    pub const QUESTION_FIRST: u64 = 7770;
    pub const QUESTION: WidgetId = WidgetId(QUESTION_FIRST);
    pub const QUESTION_RED: WidgetId = WidgetId(QUESTION_FIRST + 1);
    pub const QUESTION_OTHER: WidgetId = WidgetId(QUESTION_FIRST + 2);
    pub const QUESTION_CANCEL: WidgetId = WidgetId(QUESTION_FIRST + 3);
}

const TABS_SLOT: u32 = 1;
const BODY_SLOT: u32 = 2;
const HEAD_SLOT: u32 = 3;
const FOOT_SLOT: u32 = 4;
/// The least height of the window of the page of an action (CSS px): it keeps its size from
/// one step to the next.
const EDITOR_LEAST: f32 = 480.0;
/// The height of the fade at a scroll edge of a tab (CSS px).
const EDGE_FADE: f32 = 24.0;
/// The least space at the sides of the name of a tab (CSS px).
const TAB_NAME_SIDE: f32 = 5.0;
/// The least space at the sides of the name of a tab of a hologram (CSS px).
const PLATE_NAME_SIDE: f32 = 8.0;

/// The button symbols of the Controls tab, with their names (a brand, or a text id).
const FAMILIES: [(PadFamily, &str); 8] = [
    (PadFamily::Xbox, "Xbox"),
    (PadFamily::DualSense, "PlayStation 5"),
    (PadFamily::DualShock, "PlayStation 4"),
    (PadFamily::Nintendo, "Nintendo"),
    (PadFamily::SteamDeck, "Steam Deck"),
    (PadFamily::SteamController, "Steam Controller"),
    (PadFamily::SteamController2015, "Steam Controller (2015)"),
    (PadFamily::Generic, "options-generic-gamepad"),
];

/// The dialogs that Options links to, with the text ids of the links. Quit is last: it shows
/// only on a desktop system ([`OptionsView::quit`]).
const LINKS: [(DialogId, &str); 9] = [
    (DialogId::NewGame, "dialog-new-game"),
    (DialogId::SaveGame, "options-link-save"),
    (DialogId::OpenGame, "options-link-open"),
    (DialogId::Help, "dialog-help"),
    (DialogId::About, "dialog-about"),
    (DialogId::GameFiles, "dialog-game-files"),
    (DialogId::ShareFiles, "options-link-share-files"),
    (DialogId::AppIcon, "app-icon-title"),
    (DialogId::Quit, "options-link-quit"),
];

/// The example worlds of the board `DialogsDebug`: name, note and the debug tool that starts
/// the world. The core has no function yet for the worlds without a tool.
const EXAMPLE_WORLDS: [(&str, &str, Option<&str>); 6] = [
    (
        "Goal next door",
        "The goal zone is next to the start zone.",
        Some("debug-world"),
    ),
    (
        "Puzzles not solved",
        "Every puzzle of the story is still open. Not in the core yet.",
        None,
    ),
    (
        "No puzzles",
        "A world with the goal and no puzzle before it. Not in the core yet.",
        None,
    ),
    (
        "All puzzles solved",
        "Every puzzle is done: only the goal is left. Not in the core yet.",
        None,
    ),
    (
        "Hero almost dead",
        "The hero starts with very little health, next to an enemy. Not in the core yet.",
        None,
    ),
    (
        "Full inventory",
        "The hero carries every item that the world uses. Not in the core yet.",
        None,
    ),
];

const DEBUG_NOTE: &str = "Debug mode is on. Players never see this tab: only a debug build, or \
                          the page of the development server with ?debug in its address, is in \
                          debug mode.";

/// The calls of Options to the core: read and write the settings.
pub trait OptionsCore: BindingCore {
    fn volume(&self, control: Volume) -> u8;
    fn set_volume(&mut self, control: Volume, percent: u8);
    fn difficulty(&self) -> u16;
    fn set_difficulty(&mut self, difficulty: u16);
    fn tick_length(&self) -> Duration;
    fn set_tick_length(&mut self, length: Duration);
    fn toggles(&self) -> Toggles;
    fn set_toggle(&mut self, toggle: Toggle, on: bool);
    fn debug_mode(&self) -> bool;
    fn synthesizer(&self) -> Synthesizer;
    /// The synthesizers that can play (the FM ones need their driver files).
    fn synthesizers(&self) -> Vec<Synthesizer>;
    fn set_synthesizer(&mut self, synthesizer: Synthesizer);
    fn language_choice(&self) -> LanguageChoice;
    fn set_language_choice(&mut self, choice: LanguageChoice);
    /// See [`Play::invincible`].
    fn invincible(&self) -> Option<bool>;
}

impl OptionsCore for Play {
    fn volume(&self, control: Volume) -> u8 {
        Self::volume(self, control)
    }

    fn set_volume(&mut self, control: Volume, percent: u8) {
        Self::set_volume(self, control, percent);
    }

    fn difficulty(&self) -> u16 {
        Self::difficulty(self)
    }

    fn set_difficulty(&mut self, difficulty: u16) {
        Self::set_difficulty(self, difficulty);
    }

    fn tick_length(&self) -> Duration {
        Self::tick_length(self)
    }

    fn set_tick_length(&mut self, length: Duration) {
        Self::set_tick_length(self, length);
    }

    fn toggles(&self) -> Toggles {
        Self::toggles(self)
    }

    fn set_toggle(&mut self, toggle: Toggle, on: bool) {
        Self::set_toggle(self, toggle, on);
    }

    fn debug_mode(&self) -> bool {
        Self::debug_mode(self)
    }

    fn synthesizer(&self) -> Synthesizer {
        Self::synthesizer(self)
    }

    fn synthesizers(&self) -> Vec<Synthesizer> {
        Self::synthesizers(self)
    }

    fn set_synthesizer(&mut self, synthesizer: Synthesizer) {
        Self::set_synthesizer(self, synthesizer);
    }

    fn language_choice(&self) -> LanguageChoice {
        Self::language_choice(self)
    }

    fn set_language_choice(&mut self, choice: LanguageChoice) {
        Self::set_language_choice(self, choice);
    }

    fn invincible(&self) -> Option<bool> {
        Self::invincible(self)
    }
}

/// The settings that a build shows, read from the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptionsValues {
    /// In the order of `Volume::CONTROLS`.
    pub volumes: [u8; 3],
    pub difficulty: u16,
    /// 0 to `SPEED_STEPS - 1`.
    pub speed_step: usize,
    pub toggles: Toggles,
    pub debug: bool,
    pub synthesizer: Synthesizer,
    /// Whether each synthesizer of `Synthesizer::ALL` can play.
    pub synthesizers: [bool; Synthesizer::ALL.len()],
    pub language: LanguageChoice,
    /// The cheat against damage; `None` in a game without cheats.
    pub invincible: Option<bool>,
}

impl OptionsValues {
    #[must_use]
    pub fn read<C: OptionsCore + ?Sized>(core: &C) -> Self {
        Self {
            volumes: Volume::CONTROLS.map(|control| core.volume(control)),
            difficulty: core.difficulty(),
            speed_step: speed_step(core.tick_length()),
            toggles: core.toggles(),
            debug: core.debug_mode(),
            synthesizer: core.synthesizer(),
            synthesizers: {
                let available = core.synthesizers();
                Synthesizer::ALL.map(|synthesizer| available.contains(&synthesizer))
            },
            language: core.language_choice(),
            invincible: core.invincible(),
        }
    }
}

/// What [`OptionsPage::build`] needs.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag shows one separate part of Options"
)]
pub struct OptionsView<'a> {
    /// The frame context. Its `focus` is not used: the page has its own focus.
    pub sheet: &'a SheetCtx<'a>,
    pub values: &'a OptionsValues,
    pub table: &'a BindingTable,
    pub key_style: KeyStyle,
    /// The device in the hands of the player.
    pub input: InputKind,
    /// The family of the connected standard gamepad, if any.
    pub connected: Option<PadFamily>,
    /// The state of the SoundFont of the modern synthesizer, for the Sound tab.
    pub sound_font_note: Option<&'a str>,
    /// The language of the Automatic choice of the Game tab.
    pub automatic_language: Language,
    /// The seed of the world now (`Play::world_seed`), for the Game tab.
    pub seed: Option<i32>,
    /// The items of the cheat `gojedi` ([`Play::jedi_items`]), for the Game tab.
    pub jedi_items: &'a str,
    /// The host has a clipboard (not tvOS): the Game tab shows the Copy button of the seed.
    pub copy: bool,
    /// The seed was copied a short time ago: the Copy button says so.
    pub copied: bool,
    /// The player can give the game files: the link to [`DialogId::GameFiles`] shows.
    pub files: bool,
    /// The app has a file server (`Platform::has_file_server`): the link to
    /// [`DialogId::ShareFiles`] shows.
    pub share: bool,
    /// The player can choose the app icon (`Platform::app_icons`): the link shows.
    pub app_icon: bool,
    /// The app can quit (`Platform::can_quit`): the Quit link and the row of
    /// `UiAction::Quit` show.
    pub quit: bool,
    /// The app can minimize its window: the row of `UiAction::Minimize` shows.
    pub minimize: bool,
    /// The Options button of the HUD (device px) and its picture: the popup is a popover
    /// under it when it fits there ([`Sheet::anchor`]).
    pub opener: Option<(RectF, &'a [DrawItem])>,
}

/// What an input did in Options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionsInput {
    /// Options did not use the input.
    Unused,
    /// Options used the input: draw a new frame.
    Used,
    /// Close Options.
    Close,
    /// Open this dialog on top of Options.
    Open(DialogId),
    /// Do the debug tool `name` ([`Play::debug_action`]); then close Options if `close`.
    DebugTool { name: String, close: bool },
    /// Do this cheat ([`Play::cheat`]).
    Cheat(Cheat),
    /// Put this text on the clipboard of the system (the Copy button of the seed).
    Copy(String),
}

impl From<OptionsKey> for OptionsInput {
    fn from(key: OptionsKey) -> Self {
        match key {
            OptionsKey::Close => Self::Close,
            OptionsKey::Used | OptionsKey::FocusNext | OptionsKey::FocusPrevious => Self::Used,
        }
    }
}

/// A slider of Options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SliderKind {
    Volume(usize),
    Difficulty,
    Speed,
}

/// The value of a slider for the core and for the accessibility layer.
#[derive(Clone, Copy, Debug)]
struct Range {
    value: f64,
    min: f64,
    max: f64,
    step: f64,
}

/// The view state of Options.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OptionsPage {
    logic: OptionsScreen,
    focus: Option<WidgetId>,
    scroll: ScrollBox,
    family: Option<PadFamily>,
    pads: Vec<(u32, PadState)>,
    /// Device px for each CSS px at the last build.
    k: f32,
    /// The scroll area in device px at the last build.
    area: RectF,
    order: Vec<WidgetId>,
    places: Vec<Focusable>,
    tracks: Vec<(WidgetId, RectF)>,
    /// The world seed at the last build, for the Copy button.
    seed: Option<i32>,
    /// The scroll of the tab while the page of an action shows.
    list_scroll: ScrollBox,
    /// The controls over and under the scroll area, in the coordinates of its content.
    pinned: Vec<Focusable>,
    /// The next build scrolls to the focused control.
    reveal: bool,
    /// The player used a gamepad at the last build.
    with_pad: bool,
    /// The page of an action shows the gamepad first.
    pad_first: bool,
}

/// What Options shows under the question, if any.
#[derive(Clone, Copy)]
enum Page {
    Tab(OptionsTab),
    Action(UiAction),
}

impl OptionsPage {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Options opens: the focus goes to the selected tab and the tab scrolls to the top.
    /// The tab and the chosen button symbols stay from the last time.
    pub fn reset(&mut self) {
        self.focus = Some(tab_id(self.logic.tab, true));
        self.scroll = ScrollBox::default();
        self.list_scroll = ScrollBox::default();
        self.order.clear();
    }

    /// Selects `tab` (for example the tab of a link from another screen); the focus goes to
    /// it. The Debug tab shows only in debug mode.
    pub fn set_tab(&mut self, tab: OptionsTab) {
        let index = tabs(true).iter().position(|&t| t == tab).unwrap_or(0);
        self.select_tab(tab, index);
    }

    /// Selects `tab` with the focus on its control `id` (the keys of the difficulty and the
    /// speed open Options at their slider).
    pub fn focus_on(&mut self, tab: OptionsTab, id: WidgetId) {
        self.set_tab(tab);
        self.focus = Some(id);
    }

    /// Options closes: the capture stops. The keys and controls that it took stay out of the
    /// game until their release.
    pub fn hidden(&mut self) {
        self.change(OptionsScreen::hidden);
    }

    /// The logic state: the tab and the capture.
    #[must_use]
    pub const fn logic(&self) -> &OptionsScreen {
        &self.logic
    }

    #[must_use]
    pub const fn focus(&self) -> Option<WidgetId> {
        self.focus
    }

    /// The controls in the order of the Tab key, at the last build.
    #[must_use]
    pub fn focus_order(&self) -> &[WidgetId] {
        &self.order
    }

    #[must_use]
    pub const fn scroll(&self) -> &ScrollBox {
        &self.scroll
    }

    /// The button symbols that the player chose, if any.
    #[must_use]
    pub const fn chosen_family(&self) -> Option<PadFamily> {
        self.family
    }

    #[must_use]
    pub fn capturing_gamepad(&self) -> bool {
        self.logic
            .capture
            .waiting()
            .is_some_and(|(_, kind)| kind == ControlKind::Gamepad)
    }

    /// The context of the UI while Options is on top.
    #[must_use]
    pub fn context(&self) -> ScreenContext {
        if self.logic.capture.is_capturing() {
            ScreenContext::Capture
        } else {
            ScreenContext::Options
        }
    }

    /// The time goes on. True when Options needs a new frame.
    pub fn tick(&mut self, time: Duration) -> bool {
        self.change(|logic| logic.capture.tick(time))
    }

    /// Gamepad B: one step back ([`OptionsScreen::back`]).
    pub fn back<C: OptionsCore + ?Sized>(&mut self, core: &C) -> OptionsInput {
        self.change(|logic| logic.back(core)).into()
    }

    /// A gamepad control of [`UiAction::Options`] ([`OptionsScreen::toggle`]).
    pub fn toggle<C: OptionsCore + ?Sized>(&mut self, core: &C) -> OptionsInput {
        self.change(|logic| logic.toggle(core)).into()
    }

    /// The popup or the sheet, the tabs, the selected tab and the accessibility nodes.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one pass over the parts of the popup keeps the order of the items clear"
    )]
    pub fn build(&mut self, view: &OptionsView<'_>) -> PageOut {
        let layout = view.sheet.layout;
        // The scale of the sheet: larger on a TV, so the text reads from a sofa.
        let k = view.sheet.draw().s;
        self.k = k;
        self.seed = view.seed;
        self.with_pad = view.input == InputKind::Gamepad;
        let tab = self.logic.shown_tab(view.values.debug);
        let page = self.logic.editing().map_or(Page::Tab(tab), Page::Action);
        let undo = matches!(page, Page::Tab(OptionsTab::Controls)) && self.logic.moved().is_some();
        // Under a question, nothing has the focus or the look of a control under the mouse.
        let asks = self.logic.question().is_some();
        let focus = self.focus.filter(|_| !asks);
        let in_sheet = view.sheet.placement == DialogPlacement::Sheet;
        let short = in_sheet && layout.viewport.height <= 480.0;
        let ctx = SheetCtx {
            layout,
            painter: view.sheet.painter,
            placement: view.sheet.placement,
            focus,
            hover: view.sheet.hover,
            continue_prompt: None,
            back_prompt: view.sheet.back_prompt.clone(),
            second_prompt: view.sheet.second_prompt.clone(),
            focus_look: view.sheet.focus_look,
            hologram: view.sheet.hologram,
        };
        let tab_h = if short { 34.0 } else { 40.0 };
        let frame = |height: f32| Sheet {
            width: if in_sheet { 640.0 } else { 520.0 },
            height: Some(height),
            padding: if in_sheet { 16.0 } else { 28.0 },
            gap: if in_sheet { 14.0 } else { 22.0 },
            close: matches!(page, Page::Tab(_)).then(|| Close {
                id: ids::CLOSE,
                label: da_i18n::text("options-close"),
            }),
            anchor: view.opener.map(|(rect, _)| rect),
            above_backdrop: view.opener.map_or(&[], |(_, items)| items),
            ..Sheet::new(ids::DIALOG, da_i18n::text("options-title"))
        };
        let draw = Ctx {
            layout,
            dpr: layout.viewport.dpr,
            s: k,
            painter: view.sheet.painter,
        };
        // The parts over and under the scroll area have the height of their content, which
        // needs their width.
        let blocks = |head: f32, foot: f32| -> Vec<Block<'_>> {
            let mut blocks = match page {
                Page::Tab(_) => vec![
                    Block::Title {
                        text: da_i18n::text("options-title"),
                        size: if short { 19.0 } else { 23.0 },
                        color: text_color::LIGHT,
                    },
                    Block::Slot {
                        key: TABS_SLOT,
                        height: tab_h + 8.0,
                    },
                ],
                Page::Action(_) => vec![Block::Slot {
                    key: HEAD_SLOT,
                    height: head,
                }],
            };
            blocks.push(Block::Fill { key: BODY_SLOT });
            if foot > 0.0 {
                blocks.push(Block::Slot {
                    key: FOOT_SLOT,
                    height: foot,
                });
            }
            blocks
        };
        let head = |body: &mut Body<'_>| {
            if let Page::Action(action) = page {
                editor::head(body, action);
            }
        };
        let foot = |this: &Self, body: &mut Body<'_>| match page {
            Page::Action(action) => this.editor_foot(body, view, action),
            Page::Tab(_) if undo => this.undo_bar(body, view),
            Page::Tab(_) => {}
        };
        let mut blocks_now = blocks(0.0, 0.0);
        let mut first = sheet::build(&ctx, &frame(10_000.0), &blocks_now);
        if undo || matches!(page, Page::Action(_)) {
            let room = first.slot(BODY_SLOT).unwrap_or_default();
            let mut over = Body::new(draw_ctx(&draw), room, 0.0, RectF::default());
            head(&mut over);
            let mut under = Body::new(draw_ctx(&draw), room, 0.0, RectF::default());
            foot(self, &mut under);
            blocks_now = blocks(over.y / k, under.y / k);
            first = sheet::build(&ctx, &frame(10_000.0), &blocks_now);
        }
        let room = first.slot(BODY_SLOT).unwrap_or_default();
        let mut measure = Body::new(draw_ctx(&draw), room, 0.0, RectF::default());
        self.fill(&mut measure, view, page, in_sheet);
        let content = measure.y;
        let mut out = if content < room.height {
            let least = match page {
                Page::Tab(_) => 0.0,
                Page::Action(_) => EDITOR_LEAST * k,
            };
            let height = (first.panel.height - (room.height - content)).max(least);
            sheet::build(
                &ctx,
                &frame(height.min(first.panel.height) / k),
                &blocks_now,
            )
        } else {
            first
        };
        let area = out.slot(BODY_SLOT).unwrap_or_default();
        self.area = area;
        self.scroll.set_sizes(area.height, content);
        if std::mem::take(&mut self.reveal) {
            self.places = std::mem::take(&mut measure.order);
            self.show_focus();
        }
        let mut dialog = out
            .node
            .take()
            .unwrap_or_else(|| A11yNode::new(ids::DIALOG, A11yRole::Dialog));
        let mut items = std::mem::take(&mut out.items);
        let mut hits = std::mem::take(&mut out.hits);
        let mut order = std::mem::take(&mut out.focus_order);

        let mut pinned = Vec::new();
        let window = window_bounds(layout);
        #[expect(clippy::cast_precision_loss, reason = "the size of a window")]
        let window = RectF::new(0.0, 0.0, window.width as f32, window.height as f32);
        let pin = |this: &Self, slot: RectF, order: &[WidgetId]| {
            let mut body = Body::new(draw_ctx(&draw), slot, slot.y, window);
            this.look(&mut body, view);
            body.focus = focus;
            body.focus_base = u32::try_from(order.len()).unwrap_or(0);
            body
        };
        if let Some(strip) = out.slot(TABS_SLOT) {
            let (tab_items, tab_hits, tab_node) = self.tabs(&draw, strip, tab, view);
            items.extend(tab_items);
            hits.extend(tab_hits);
            dialog.children.push(tab_node);
            order.push(tab_id(tab, view.values.debug));
        }
        if let Some(slot) = out.slot(HEAD_SLOT) {
            let mut body = pin(self, slot, &order);
            head(&mut body);
            pinned.extend(editor::placed(&body, slot.y - area.y));
            order.extend(body.order.iter().map(|place| place.id));
            items.append(&mut body.items);
            hits.append(&mut body.hits);
            dialog.children.append(&mut body.nodes);
        }

        let room = view.sheet.focus_look.map_or(8.0 * k, |_| {
            crate::focus_look::room(RectF::new(0.0, 0.0, area.width, 0.0), k)
        });
        let clip = RectF::new(area.x - room, area.y, area.width + 2.0 * room, area.height);
        let mut body = Body::new(draw_ctx(&draw), area, area.y - self.scroll.offset(), clip);
        self.look(&mut body, view);
        body.focus = focus;
        body.focus_base = u32::try_from(order.len()).unwrap_or(0);
        self.fill(&mut body, view, page, in_sheet);
        items.push(DrawItem::PushClip(Shape::Rect(clip)));
        items.append(&mut body.items);
        let fade = (EDGE_FADE * k).min(area.height / 4.0);
        let faded = intersect(clip, out.panel).unwrap_or(clip);
        if self.scroll.offset() > 0.0 {
            let top = RectF::new(faded.x, clip.y, faded.width, fade);
            items.push(sheet::edge_fade(top, true));
        }
        if self.scroll.offset() < self.scroll.max() {
            let bottom = RectF::new(faded.x, clip.y + clip.height - fade, faded.width, fade);
            items.push(sheet::edge_fade(bottom, false));
        }
        items.push(DrawItem::PopClip);
        if content > area.height {
            // The bar is in the middle of the gap between the content and the panel edge.
            let bar_w = 4.0 * k;
            let gap = out.panel.x + out.panel.width - (area.x + area.width);
            let bar_x = area.x + area.width + ((gap - bar_w) / 2.0).max(2.0 * k);
            self.scroll.bar(
                &mut items,
                RectF::new(bar_x, area.y, bar_w, area.height),
                dark_bar_colors(),
            );
        }
        hits.append(&mut body.hits);
        order.extend(body.order.iter().map(|place| place.id));
        self.places = std::mem::take(&mut body.order);
        self.tracks = std::mem::take(&mut body.tracks);
        let mut panel_node = A11yNode::new(ids::PANEL, A11yRole::TabPanel)
            .with_name(match page {
                Page::Tab(tab) => tab.label().to_owned(),
                Page::Action(action) => action_label(&action.description()),
            })
            .with_bounds(area.round_out())
            .with_children(std::mem::take(&mut body.nodes));
        panel_node.scrollable = true;
        dialog.children.push(panel_node);
        if let Some(slot) = out.slot(FOOT_SLOT) {
            let mut body = pin(self, slot, &order);
            foot(self, &mut body);
            // Under the last control of the content, also when the content is taller.
            let shift = content.max(area.height) + slot.y - (area.y + area.height);
            pinned.extend(editor::placed(&body, shift));
            order.extend(body.order.iter().map(|place| place.id));
            items.append(&mut body.items);
            hits.append(&mut body.hits);
            dialog.children.append(&mut body.nodes);
        }
        self.pinned = pinned;
        let mut question = None;
        if let Some(asked) = self.question(view, &draw) {
            question = Some(asked.part);
            hits = asked.hits;
            dialog = asked.node;
            order = asked.order;
        }
        self.keep_focus(&order, tab_id(tab, view.values.debug));
        self.order = order;
        PageOut {
            part: crate::Part {
                id: PART,
                bounds: window_bounds(layout),
                items,
            },
            hits,
            node: dialog,
            focus: self.focus,
            pictures: Vec::new(),
            focus_mark: None,
            question,
        }
    }

    /// The tab strip (`.options-tabs`): its items, hit regions and tab list node. With the
    /// focus look, the focused tab lifts on a background of its own.
    fn tabs(
        &self,
        draw: &Ctx<'_>,
        strip: RectF,
        tab: OptionsTab,
        view: &OptionsView<'_>,
    ) -> (Vec<DrawItem>, Vec<crate::hit::HitRegion>, A11yNode) {
        let debug = view.values.debug;
        let k = draw.s;
        let mut items = Vec::new();
        let mut hits = Vec::new();
        // The open tab of a hologram is a plate, and the tabs have no box round them.
        let hologram = view.sheet.hologram;
        if !hologram {
            items.push(DrawItem::Fill {
                shape: round_rect(strip, 12.0 * k),
                paint: Paint::Solid(panel::P0),
            });
        }
        let names = tabs(debug);
        let pad = if hologram { 0.0 } else { 4.0 * k };
        let equal = (strip.width - 2.0 * pad - pad * count(names.len() - 1)) / count(names.len());
        let label = |name: OptionsTab, color| {
            let mut text = Text::new(draw, name.label(), FontRole::Button, 15.0, color);
            text.style.weight = 700;
            text
        };
        // All names get smaller for a long one, as on a narrow phone.
        let name_widths: Vec<f32> = names
            .iter()
            .map(|&name| draw.text_width(&label(name, text_color::LIGHT)))
            .collect();
        // In a hologram each tab gets the width of its name and an equal part of the spare.
        let all_sides = 2.0 * PLATE_NAME_SIDE * k * count(names.len());
        let all_names = name_widths.iter().sum::<f32>().max(1.0);
        let fit = if hologram {
            (strip.width - all_sides) / all_names
        } else {
            (equal - 2.0 * TAB_NAME_SIDE * k) / name_widths.iter().copied().fold(1.0, f32::max)
        }
        .min(1.0);
        let spare = (strip.width - all_sides - all_names * fit) / count(names.len());
        let mut x = strip.x + pad;
        let mut list = A11yNode::new(ids::TAB_LIST, A11yRole::TabList)
            .with_name(da_i18n::text("options-title"))
            .with_bounds(strip.round_out());
        for (index, (&name, name_width)) in names.iter().zip(name_widths).enumerate() {
            let id = WidgetId(ids::TAB_FIRST + index as u64);
            let width = if hologram {
                name_width * fit + 2.0 * PLATE_NAME_SIDE * k + spare
            } else {
                equal
            };
            let rect = RectF::new(x, strip.y + pad, width, strip.height - 2.0 * pad);
            x += width + pad;
            let plate = crate::hologram::plate_rect(rect, k);
            let selected = name == tab;
            let focused = self.focus == Some(id);
            let look = view.sheet.focus_look.filter(|_| focused);
            let start = items.len();
            if hologram && focused && look.is_none() {
                items.extend(crate::hologram::plate_ring(plate, k));
            }
            if hologram && selected {
                items.extend(crate::hologram::plate(plate, k));
            } else if selected || look.is_some() {
                items.push(DrawItem::Fill {
                    shape: round_rect(rect, 9.0 * k),
                    paint: Paint::Solid(if selected { panel::LINE } else { panel::P3 }),
                });
            }
            let color = match (selected, hologram) {
                (true, true) => crate::hologram::DARK,
                (true, false) => text_color::LIGHT,
                (false, _) => text_color::MUTED,
            };
            let mut text = label(name, color);
            text.style.size_px *= fit;
            let text_w = draw.text_width(&text);
            items.push(draw.text(rect.x + (rect.width - text_w) / 2.0, rect.center().y, text));
            if look.is_some() {
                let lifted = if hologram { plate } else { rect };
                crate::focus_look::mark(&mut items, start, lifted, 9.0 * k, look, k);
            } else if focused && !hologram {
                items.push(focus_ring(draw, rect, 9.0 * k));
            } else if view.sheet.hover == Some(id) && !focused {
                items.extend(if hologram {
                    crate::hologram::plate_hover(plate, k)
                } else {
                    crate::focus_look::hover(rect, 9.0 * k, k)
                });
            }
            hits.push(hit(id, rect, 1002, selected.then_some(1)));
            let mut node = A11yNode::new(id, A11yRole::Tab)
                .with_name(name.label())
                .with_bounds(rect.round_out());
            node.selected = Some(selected);
            node.focusable = selected;
            node.clickable = true;
            list.children.push(node);
        }
        (items, hits, list)
    }

    /// The rows of the selected tab and the links, into `body`. The content has room for
    /// the focus ring at its top and bottom: the body clip does not cut the ring of the
    /// first row or of the links.
    fn fill(&self, body: &mut Body<'_>, view: &OptionsView<'_>, page: Page, in_sheet: bool) {
        let tab = match page {
            Page::Tab(tab) => tab,
            Page::Action(action) => return self.editor(body, view, action),
        };
        body.space(FOCUS_RING_ROOM);
        match tab {
            OptionsTab::Sound => sound_tab(body, view),
            OptionsTab::Game => game_tab(body, view),
            OptionsTab::Controls => self.controls_tab(body, view, in_sheet),
            OptionsTab::Debug => debug_tab(body, view),
        }
        let links: Vec<ButtonSpec<'_>> = LINKS
            .iter()
            .enumerate()
            .filter(|&(_, &(dialog, _))| match dialog {
                DialogId::GameFiles => view.files,
                DialogId::ShareFiles => view.share,
                DialogId::AppIcon => view.app_icon,
                DialogId::Quit => view.quit,
                _ => true,
            })
            .map(|(index, &(_, label))| {
                ButtonSpec::new(
                    WidgetId(ids::LINK_FIRST + index as u64),
                    da_i18n::text(label),
                )
            })
            .collect();
        body.links(&links);
        body.space(FOCUS_RING_ROOM);
    }

    fn shown_family(&self, view: &OptionsView<'_>) -> PadFamily {
        self.family.or(view.connected).unwrap_or(PadFamily::Xbox)
    }

    /// The Controls tab: the button symbols, the binding grid and its foot.
    #[expect(
        clippy::too_many_lines,
        reason = "the parts of the tab in their order on the screen"
    )]
    fn controls_tab(&self, body: &mut Body<'_>, view: &OptionsView<'_>, in_sheet: bool) {
        body.list(12.0);
        let family = self.shown_family(view);
        if view
            .connected
            .is_some_and(|connected| connected.remote().is_some())
        {
            body.boxed_text(da_i18n::text("options-remote-note"));
        }
        let note = view.connected.map_or_else(
            || da_i18n::text("options-no-gamepad").to_owned(),
            |connected| {
                // The Siri Remote has no button symbols to choose, so it is not in FAMILIES;
                // its name is the same in all languages.
                let remote = connected.remote().map(|_| "Siri Remote");
                let name = remote.unwrap_or_else(|| {
                    FAMILIES
                        .iter()
                        .find(|(value, _)| *value == connected)
                        .map_or(da_i18n::text("options-unknown-gamepad"), |&(_, name)| {
                            family_name(name)
                        })
                });
                da_i18n::text_with("options-connected", &[("name", name.into())])
            },
        );
        body.group_with_note(da_i18n::text("options-button-symbols"), &note);
        let families: Vec<ButtonSpec<'_>> = FAMILIES
            .iter()
            .enumerate()
            .map(|(index, &(value, label))| ButtonSpec {
                pressed: Some(value == family),
                icon: Some(value),
                ..ButtonSpec::new(
                    WidgetId(ids::FAMILY_FIRST + index as u64),
                    family_name(label),
                )
            })
            .collect();
        let columns = body.icon_columns(&families, FAMILY);
        body.choices(
            da_i18n::text("options-button-symbols"),
            &families,
            FAMILY,
            Some(columns),
        );
        let columns = if in_sheet {
            Columns {
                keyboard: 120.0,
                gamepad: 76.0,
                gap: 6.0,
            }
        } else {
            Columns {
                keyboard: 150.0,
                gamepad: 96.0,
                gap: 8.0,
            }
        };
        body.grid_head(columns);
        let conflicts = ConflictMap::new(&view.table.conflicts());
        let narrow = body.is_narrow(columns);
        for (action, _) in view.table.entries() {
            let shown = match action {
                UiAction::Quit => view.quit,
                UiAction::Minimize => view.minimize,
                _ => true,
            };
            if !shown {
                continue;
            }
            let name = action_label(&action.description());
            let others = conflicts.others(action);
            let same = (!others.is_empty()).then(|| {
                let labels: Vec<String> = others
                    .iter()
                    .map(|other| action_label(&other.description()))
                    .collect();
                da_i18n::text_with(
                    "options-same-control",
                    &[("actions", labels.join(", ").as_str().into())],
                )
            });
            let cell = |kind: ControlKind| {
                let chords: Vec<Chord> = view.table.chords_of_kind(action, kind).collect();
                let pieces = if editor::lost(view.table, action, kind) {
                    let word = da_i18n::text("options-binding-none");
                    vec![Piece::Word(word.to_owned(), ink::NO_ENTRY)]
                } else {
                    binding_pieces(&chords, view.key_style, family)
                };
                CellSpec {
                    pieces,
                    conflict: chords.iter().any(|&chord| conflicts.has_chord(chord)),
                }
            };
            // In a narrow row, the word "none" is enough.
            let lost = || {
                let note = editor::lost_note(view.table, action).filter(|_| !narrow);
                note.map(str::to_owned)
            };
            let row = RowSpec {
                id: editor::row_id(action),
                warning: same.or_else(lost),
                cells: [cell(ControlKind::Keyboard), cell(ControlKind::Gamepad)],
                name,
            };
            body.binding_row(&row, columns);
        }
        body.wide_button(&ButtonSpec {
            disabled: changed_actions(view.table) == 0,
            ..ButtonSpec::new(ids::RESET_ALL, da_i18n::text("options-reset-all"))
        });
    }

    /// A key event while Options is on top. See the module doc.
    pub fn key<C: OptionsCore + ?Sized>(&mut self, core: &mut C, key: &ScreenKey) -> OptionsInput {
        if self.change(|logic| logic.capture_key(core, key))
            || !key.down
            || self.logic.capture.is_capturing()
        {
            return OptionsInput::Used;
        }
        let used = match key.code {
            Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space | KeyCode::KeyE)
                if self.focus.is_some() && !key.repeat =>
            {
                Some(self.activate_focus(core))
            }
            Some(KeyCode::ArrowLeft) => Some(self.pad(core, FocusDirection::Left)),
            Some(KeyCode::ArrowRight) => Some(self.pad(core, FocusDirection::Right)),
            Some(KeyCode::ArrowUp) => Some(self.pad(core, FocusDirection::Up)),
            Some(KeyCode::ArrowDown) => Some(self.pad(core, FocusDirection::Down)),
            Some(KeyCode::PageUp) => Some(self.page(PageScroll::PageUp)),
            Some(KeyCode::Space | KeyCode::PageDown) => Some(self.page(PageScroll::PageDown)),
            _ => None,
        };
        if let Some(used) = used {
            return used;
        }
        match self.change(|logic| logic.key(core, key)) {
            OptionsKey::Used => OptionsInput::Used,
            OptionsKey::Close => OptionsInput::Close,
            OptionsKey::FocusNext => {
                self.move_focus(false);
                OptionsInput::Used
            }
            OptionsKey::FocusPrevious => {
                self.move_focus(true);
                OptionsInput::Used
            }
        }
    }

    /// A key event while Options is not on top: true when a capture took this key, so the
    /// game must not get it (rule R2).
    pub fn eats_key<C: OptionsCore + ?Sized>(&mut self, core: &mut C, key: &ScreenKey) -> bool {
        self.change(|logic| logic.capture_key(core, key))
    }

    /// One poll of the gamepad `index`; `remote`: it is a Siri Remote. Gives the controls that
    /// the game and the screens must not get in this poll (rule R2).
    pub fn gamepad<C: OptionsCore + ?Sized>(
        &mut self,
        core: &mut C,
        index: u32,
        state: &PadState,
        remote: bool,
    ) -> Vec<PadControl> {
        match self.pads.iter_mut().find(|(pad, _)| *pad == index) {
            Some((_, last)) => last.clone_from(state),
            None => self.pads.push((index, state.clone())),
        }
        self.change(|logic| logic.capture_pad(core, index, state, remote))
    }

    /// A direction of the arrow keys or the gamepad: on a slider, left and right change the
    /// value; on the tabs, they select the previous or the next tab. In the tab, up and down
    /// go to the control above or below (the user, 2026-12-22); else the directions move
    /// the focus in the focus order.
    pub fn pad<C: OptionsCore + ?Sized>(
        &mut self,
        core: &mut C,
        direction: FocusDirection,
    ) -> OptionsInput {
        if self.pad_answers(direction) {
            return OptionsInput::Used;
        }
        let forward = matches!(direction, FocusDirection::Right | FocusDirection::Down);
        let sideways = matches!(direction, FocusDirection::Left | FocusDirection::Right);
        if let Some(focus) = self.focus_of_undo(direction) {
            self.focus = Some(focus);
            self.show_focus();
            return OptionsInput::Used;
        }
        if sideways && let Some(id) = self.focus {
            if let Some(kind) = slider_kind(id) {
                step_slider(core, kind, if forward { 1.0 } else { -1.0 });
                return OptionsInput::Used;
            }
            if tab_index(id).is_some() {
                return self.next_tab(core, forward);
            }
        }
        let in_tab = self.all_places().any(|p| Some(p.id) == self.focus);
        if !sideways && in_tab {
            // Over the first row are the tabs; under the last row there is nothing.
            let tab = WidgetId(ids::TAB_FIRST + self.shown_tab_index(core) as u64);
            let end = if forward || self.logic.editing().is_some() {
                self.focus
            } else {
                Some(tab)
            };
            self.focus = self.control_beside(forward).or(end);
            self.show_focus();
            return OptionsInput::Used;
        }
        self.move_focus(!forward);
        OptionsInput::Used
    }

    /// The controls of the scroll area, and those over and under it.
    fn all_places(&self) -> impl Iterator<Item = &Focusable> {
        self.places.iter().chain(&self.pinned)
    }

    /// The control in the nearest row under (`down`) or over the focused control of the tab,
    /// the one with the nearest center from left to right.
    fn control_beside(&self, down: bool) -> Option<WidgetId> {
        let center = |place: &Focusable| f32::midpoint(place.left, place.right);
        let here = self.all_places().find(|p| Some(p.id) == self.focus)?;
        let half = (here.bottom - here.top) / 2.0;
        let gap = |place: &Focusable| {
            if down {
                place.top - here.bottom
            } else {
                here.top - place.bottom
            }
        };
        let others = || self.all_places().filter(|p| gap(p) > -half);
        let row = others().map(gap).fold(f32::INFINITY, f32::min);
        others()
            .filter(|p| gap(p) < row + half)
            .min_by(|a, b| {
                (center(a) - center(here))
                    .abs()
                    .total_cmp(&(center(b) - center(here)).abs())
            })
            .map(|place| place.id)
    }

    fn shown_tab_index<C: OptionsCore + ?Sized>(&self, core: &C) -> usize {
        let debug = core.debug_mode();
        tabs(debug)
            .iter()
            .position(|&tab| tab == self.logic.shown_tab(debug))
            .unwrap_or(0)
    }

    /// Selects the next (or the previous) tab, around; the focus goes to it.
    pub fn next_tab<C: OptionsCore + ?Sized>(
        &mut self,
        core: &mut C,
        forward: bool,
    ) -> OptionsInput {
        if self.covers_tabs() {
            return OptionsInput::Used;
        }
        let names = tabs(core.debug_mode());
        let debug = core.debug_mode();
        let at = names
            .iter()
            .position(|&tab| tab == self.logic.shown_tab(debug))
            .unwrap_or(0);
        let next = if forward {
            (at + 1) % names.len()
        } else {
            (at + names.len() - 1) % names.len()
        };
        self.select_tab(names[next], next);
        OptionsInput::Used
    }

    fn select_tab(&mut self, tab: OptionsTab, index: usize) {
        let other = self.logic.tab != tab;
        self.change(|logic| logic.set_tab(tab));
        if other {
            self.scroll.scroll_to(0.0);
        }
        self.focus = Some(WidgetId(ids::TAB_FIRST + index as u64));
    }

    /// Presses the focused widget (Enter, Space, E, gamepad A).
    pub fn activate_focus<C: OptionsCore + ?Sized>(&mut self, core: &mut C) -> OptionsInput {
        if self.logic.capture.is_capturing() {
            return self.back(core);
        }
        match self.focus {
            Some(id) => self.activate(core, id),
            None => OptionsInput::Unused,
        }
    }

    /// A pointer press on the hit region `id` at `point` (device px). The focus does not
    /// move, except to a tab.
    pub fn click<C: OptionsCore + ?Sized>(
        &mut self,
        core: &mut C,
        id: WidgetId,
        point: PointF,
    ) -> OptionsInput {
        if slider_kind(id).is_some() {
            return self.drag(core, id, point);
        }
        self.activate(core, id)
    }

    /// A pointer move with the button down that started on the slider `id`.
    pub fn drag<C: OptionsCore + ?Sized>(
        &mut self,
        core: &mut C,
        id: WidgetId,
        point: PointF,
    ) -> OptionsInput {
        let (Some(kind), Some(&(_, track))) = (
            slider_kind(id),
            self.tracks.iter().find(|(track, _)| *track == id),
        ) else {
            return OptionsInput::Unused;
        };
        let range = slider_range(core, kind);
        let fraction = f64::from(track_fraction(track, point, 16.0 * self.k_or_one()));
        set_slider(core, kind, range.min + fraction * (range.max - range.min));
        OptionsInput::Used
    }

    /// A finger goes down at `point` (device px) on the control `id`, if any: the scroll
    /// offset of the tab now when a drag there can scroll it. Not on a slider, which the
    /// finger moves.
    #[must_use]
    pub fn drag_start(&self, point: PointF, id: Option<WidgetId>) -> Option<f32> {
        let in_area = intersect(self.area, RectF::new(point.x, point.y, 1.0, 1.0)).is_some();
        (in_area && self.logic.question().is_none() && id.and_then(slider_kind).is_none())
            .then_some(self.scroll.offset())
    }

    /// A finger drag of the tab: the finger moved `moved` device px down since the drag
    /// started at the offset `start`.
    pub fn drag_scroll(&mut self, start: f32, moved: f32) -> OptionsInput {
        if self.scroll.scroll_to(start - moved) {
            OptionsInput::Used
        } else {
            OptionsInput::Unused
        }
    }

    /// The scroll of the tab, in device px.
    #[must_use]
    pub const fn scroll_offset(&self) -> f32 {
        self.scroll.offset()
    }

    /// Device px for each CSS px at the last build.
    #[must_use]
    pub fn scale(&self) -> f32 {
        self.k_or_one()
    }

    /// A press at `point` (device px) on the scroll bar of the tab: the grab for
    /// [`OptionsPage::bar_drag`].
    pub fn bar_press(&mut self, point: PointF) -> Option<f32> {
        if self.logic.question().is_some() {
            return None;
        }
        let grip = super::help::BAR_GRIP * self.k_or_one();
        self.scroll.bar_press(point, grip)
    }

    /// A drag of the thumb that [`OptionsPage::bar_press`] grabbed; true if it moved.
    pub fn bar_drag(&mut self, y: f32, grab: f32) -> bool {
        self.scroll.bar_drag(y, grab)
    }

    /// A wheel turn at `point` (device px): it scrolls the tab when the point is over it.
    pub fn wheel(&mut self, point: PointF, dy: f32, unit: WheelUnit) -> OptionsInput {
        let k = self.k_or_one();
        if self.logic.question().is_none()
            && intersect(self.area, RectF::new(point.x, point.y, 1.0, 1.0)).is_some()
            && self.scroll.wheel(dy, unit, k)
        {
            OptionsInput::Used
        } else {
            OptionsInput::Unused
        }
    }

    /// An action of the accessibility layer.
    pub fn a11y_action<C: OptionsCore + ?Sized>(
        &mut self,
        core: &mut C,
        action: &A11yAction,
    ) -> OptionsInput {
        match *action {
            A11yAction::Activate(id) => self.activate(core, id),
            A11yAction::Focus(id) => {
                if !self.order.contains(&id) {
                    return OptionsInput::Unused;
                }
                self.focus = Some(id);
                self.show_focus();
                OptionsInput::Used
            }
            A11yAction::Increment(id) | A11yAction::Decrement(id) => {
                let Some(kind) = slider_kind(id) else {
                    return OptionsInput::Unused;
                };
                let up = matches!(action, A11yAction::Increment(_));
                step_slider(core, kind, if up { 1.0 } else { -1.0 });
                OptionsInput::Used
            }
            A11yAction::SetValue { id, value } => {
                let Some(kind) = slider_kind(id) else {
                    return OptionsInput::Unused;
                };
                let value = if kind == SliderKind::Speed {
                    value / 100.0 * f64::from(count(SPEED_STEPS - 1))
                } else {
                    value
                };
                set_slider(core, kind, value);
                OptionsInput::Used
            }
            A11yAction::Scroll {
                id: ids::PANEL,
                direction,
                page,
            } => {
                let step = match (direction, page) {
                    (ScrollDirection::Up, false) => PageScroll::LineUp,
                    (ScrollDirection::Down, false) => PageScroll::LineDown,
                    (ScrollDirection::Up, true) => PageScroll::PageUp,
                    (ScrollDirection::Down, true) => PageScroll::PageDown,
                    (ScrollDirection::Left | ScrollDirection::Right, _) => {
                        return OptionsInput::Unused;
                    }
                };
                self.page(step)
            }
            A11yAction::ScrollIntoView(id) => match self.places.iter().find(|p| p.id == id) {
                Some(&place) => {
                    self.scroll.show(place.top, place.bottom);
                    OptionsInput::Used
                }
                None => OptionsInput::Unused,
            },
            A11yAction::Scroll { .. } => OptionsInput::Unused,
        }
    }

    fn activate<C: OptionsCore + ?Sized>(&mut self, core: &mut C, id: WidgetId) -> OptionsInput {
        if id == ids::CLOSE {
            return if self.change(|logic| logic.close(core)) {
                OptionsInput::Close
            } else {
                OptionsInput::Used
            };
        }
        if let Some(input) = self.press_control(core, id) {
            return input;
        }
        if id == ids::COPY_SEED {
            return self.seed.map_or(OptionsInput::Used, |seed| {
                OptionsInput::Copy(seed_digits(seed))
            });
        }
        if id == ids::INVINCIBLE {
            return core.invincible().map_or(OptionsInput::Unused, |on| {
                OptionsInput::Cheat(Cheat::Invincible(!on))
            });
        }
        if id == ids::JEDI_ITEMS {
            return OptionsInput::Cheat(Cheat::JediItems);
        }
        if let Some(index) = tab_index(id) {
            let names = tabs(core.debug_mode());
            if let Some(&tab) = names.get(index) {
                self.select_tab(tab, index);
                return OptionsInput::Used;
            }
            return OptionsInput::Unused;
        }
        if slider_kind(id).is_some() {
            return OptionsInput::Used;
        }
        let in_range = |first: u64, len: usize| {
            id.0.checked_sub(first)
                .and_then(|at| usize::try_from(at).ok())
                .filter(|&at| at < len)
        };
        if let Some(at) = in_range(ids::TOGGLE_FIRST, TOGGLES.len()) {
            let toggle = TOGGLES[at].toggle;
            core.set_toggle(toggle, !core.toggles().is_on(toggle));
        } else if let Some(at) = in_range(ids::FAMILY_FIRST, FAMILIES.len()) {
            self.family = Some(FAMILIES[at].0);
        } else if let Some(at) = in_range(ids::SYNTH_FIRST, Synthesizer::ALL.len()) {
            core.set_synthesizer(Synthesizer::ALL[at]);
        } else if let Some(at) = in_range(ids::LANGUAGE_FIRST, LanguageChoice::ALL.len()) {
            core.set_language_choice(LanguageChoice::ALL[at]);
        } else if let Some(at) = in_range(ids::EXAMPLE_FIRST, EXAMPLE_WORLDS.len()) {
            return match EXAMPLE_WORLDS[at].2 {
                Some(name) if DebugTool::from_name(name).is_some() => OptionsInput::DebugTool {
                    name: name.to_owned(),
                    close: true,
                },
                _ => OptionsInput::Used,
            };
        } else if let Some(at) = in_range(ids::TOOL_FIRST, 100) {
            // The end of the game shows at once, behind no Options.
            return debug_tools().get(at).map_or(OptionsInput::Unused, |tool| {
                OptionsInput::DebugTool {
                    name: tool.name(),
                    close: matches!(tool, DebugTool::EndGame(_)),
                }
            });
        } else if let Some(at) = in_range(ids::LINK_FIRST, LINKS.len()) {
            return OptionsInput::Open(LINKS[at].0);
        } else {
            return OptionsInput::Unused;
        }
        OptionsInput::Used
    }

    fn page(&mut self, step: PageScroll) -> OptionsInput {
        if self.logic.question().is_some() {
            return OptionsInput::Used;
        }
        let k = self.k_or_one();
        self.scroll.step(step, k);
        OptionsInput::Used
    }

    /// Tab and Shift+Tab: the focus goes around inside Options.
    fn move_focus(&mut self, backward: bool) {
        let order = &self.order;
        if order.is_empty() {
            return;
        }
        let position = self
            .focus
            .and_then(|id| order.iter().position(|&o| o == id));
        let index = match (position, backward) {
            (None, false) => 0,
            (None, true) => order.len() - 1,
            (Some(at), false) => (at + 1) % order.len(),
            (Some(at), true) => (at + order.len() - 1) % order.len(),
        };
        self.focus = Some(order[index]);
        self.show_focus();
    }

    fn show_focus(&mut self) {
        // Not under the fade at an edge of the scroll area.
        let ring = EDGE_FADE * self.k_or_one();
        if let Some(place) = self.places.iter().find(|p| Some(p.id) == self.focus) {
            self.scroll.show(place.top - ring, place.bottom + ring);
        }
    }

    fn k_or_one(&self) -> f32 {
        if self.k > 0.0 { self.k } else { 1.0 }
    }
}

/// A copy of the drawing context (it holds only references and numbers).
fn draw_ctx<'a>(draw: &Ctx<'a>) -> Ctx<'a> {
    Ctx {
        layout: draw.layout,
        dpr: draw.dpr,
        s: draw.s,
        painter: draw.painter,
    }
}

/// The id of the tab `tab` (Sound when it does not show).
fn tab_id(tab: OptionsTab, debug: bool) -> WidgetId {
    let index = tabs(debug).iter().position(|&t| t == tab).unwrap_or(0);
    WidgetId(ids::TAB_FIRST + index as u64)
}

fn tab_index(id: WidgetId) -> Option<usize> {
    id.0.checked_sub(ids::TAB_FIRST)
        .and_then(|at| usize::try_from(at).ok())
        .filter(|&at| at < 4)
}

fn slider_kind(id: WidgetId) -> Option<SliderKind> {
    match id {
        ids::DIFFICULTY => Some(SliderKind::Difficulty),
        ids::SPEED => Some(SliderKind::Speed),
        _ => {
            id.0.checked_sub(ids::VOLUME_FIRST)
                .and_then(|at| usize::try_from(at).ok())
                .filter(|&at| at < Volume::CONTROLS.len())
                .map(SliderKind::Volume)
        }
    }
}

fn slider_range<C: OptionsCore + ?Sized>(core: &C, kind: SliderKind) -> Range {
    match kind {
        SliderKind::Volume(index) => Range {
            value: f64::from(core.volume(Volume::CONTROLS[index])),
            min: 0.0,
            max: f64::from(MAX_VOLUME),
            step: 1.0,
        },
        SliderKind::Difficulty => Range {
            value: f64::from(core.difficulty()),
            min: f64::from(*DIFFICULTY.start()),
            max: f64::from(*DIFFICULTY.end()),
            step: 1.0,
        },
        SliderKind::Speed => Range {
            value: f64::from(count(speed_step(core.tick_length()))),
            min: 0.0,
            max: f64::from(count(SPEED_STEPS - 1)),
            step: 1.0,
        },
    }
}

/// Sets a slider to `value` (rounded and kept in its range).
fn set_slider<C: OptionsCore + ?Sized>(core: &mut C, kind: SliderKind, value: f64) {
    let range = slider_range(core, kind);
    let value = value.round().clamp(range.min, range.max);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value is rounded and kept in a small range that is not negative"
    )]
    match kind {
        SliderKind::Volume(index) => core.set_volume(Volume::CONTROLS[index], value as u8),
        SliderKind::Difficulty => core.set_difficulty(value as u16),
        SliderKind::Speed => core.set_tick_length(speed_tick(value as i64)),
    }
}

fn step_slider<C: OptionsCore + ?Sized>(core: &mut C, kind: SliderKind, by: f64) {
    let range = slider_range(core, kind);
    set_slider(core, kind, range.value + by * range.step);
}

/// The debug tools that are not toggles (the toggles show as switches).
fn debug_tools() -> Vec<DebugTool> {
    DebugTool::all()
        .into_iter()
        .filter(|tool| !tool.name().starts_with("toggle-"))
        .collect()
}

fn sound_tab(body: &mut Body<'_>, view: &OptionsView<'_>) {
    let values = view.values;
    body.list(18.0);
    for (index, control) in Volume::CONTROLS.into_iter().enumerate() {
        let value = values.volumes[index];
        let label = da_i18n::text(match control {
            Volume::Overall => "options-volume-overall",
            Volume::Music => "options-volume-music",
            Volume::Effects => "options-volume-effects",
        });
        body.slider(&SliderSpec {
            id: WidgetId(ids::VOLUME_FIRST + index as u64),
            label,
            fraction: f32::from(value) / f32::from(MAX_VOLUME),
            shown: value.to_string(),
            ends: None,
            marks: 0,
            value: A11yValue::Number {
                value: f64::from(value),
                min: 0.0,
                max: f64::from(MAX_VOLUME),
                step: 1.0,
            },
        });
    }
    if let Some(note) = view.sound_font_note {
        body.muted(note);
    }
}

/// The seed with all the digits of the New game field, leading zeros too (11 is
/// 0000000011), as the Game tab shows and copies it.
fn seed_digits(seed: i32) -> String {
    format!("{seed:0SEED_DIGITS$}")
}

fn game_tab(body: &mut Body<'_>, view: &OptionsView<'_>) {
    let values = view.values;
    body.list(18.0);
    language_choices(body, view);
    let (low, high) = (*DIFFICULTY.start(), *DIFFICULTY.end());
    body.slider(&SliderSpec {
        id: ids::DIFFICULTY,
        label: da_i18n::text("options-difficulty"),
        fraction: f32::from(values.difficulty.saturating_sub(low))
            / f32::from(high.saturating_sub(low).max(1)),
        shown: values.difficulty.to_string(),
        ends: Some((
            da_i18n::text("options-difficulty-easy"),
            da_i18n::text("options-difficulty-hard"),
        )),
        marks: 0,
        value: A11yValue::Number {
            value: f64::from(values.difficulty),
            min: f64::from(low),
            max: f64::from(high),
            step: 1.0,
        },
    });
    let shown = speed_shown(values.speed_step);
    let step_shown = speed_shown(1);
    body.slider(&SliderSpec {
        id: ids::SPEED,
        label: da_i18n::text("options-speed"),
        fraction: count(values.speed_step) / count(SPEED_STEPS - 1),
        shown: shown.to_string(),
        ends: Some((
            da_i18n::text("options-speed-slow"),
            da_i18n::text("options-speed-fast"),
        )),
        marks: SPEED_STEPS,
        value: A11yValue::Number {
            value: f64::from(count(shown)),
            min: 0.0,
            max: 100.0,
            step: f64::from(count(step_shown)),
        },
    });
    body.group(da_i18n::text("options-world"));
    match view.seed {
        Some(seed) => {
            let copy = ButtonSpec::new(ids::COPY_SEED, da_i18n::text("options-copy-seed"));
            body.seed_field(&seed_digits(seed), view.copy.then_some(&copy), view.copied);
        }
        None => body.muted(da_i18n::text("options-no-seed")),
    }
    body.group(da_i18n::text("options-changes"));
    for (index, info) in TOGGLES.iter().enumerate() {
        let (label, note) = match info.toggle {
            Toggle::SmoothMovement => ("options-smooth-movement", "options-smooth-movement-note"),
            Toggle::CompleteAnimations => (
                "options-complete-animations",
                "options-complete-animations-note",
            ),
            Toggle::FrameStats | Toggle::Windows95Music | Toggle::ZoneBorderLines => continue,
        };
        body.switch(
            WidgetId(ids::TOGGLE_FIRST + index as u64),
            da_i18n::text(label),
            values.toggles.is_on(info.toggle),
            Some(da_i18n::text(note)),
        );
    }
    if let Some(invincible) = values.invincible {
        cheats(body, invincible, view.jedi_items);
    }
}

/// The cheats of Yoda Stories, with the words that the player can also type on the map.
fn cheats(body: &mut Body<'_>, invincible: bool, items: &str) {
    let [(_, goyoda), (_, gojedi)] = Cheat::WORDS;
    body.group(da_i18n::text("options-cheats"));
    body.muted(da_i18n::text("options-cheats-note"));
    let note = da_i18n::text("options-cheat-goyoda-note");
    body.switch(ids::INVINCIBLE, goyoda, invincible, Some(note));
    body.explain(note);
    let note = da_i18n::text_with("options-cheat-gojedi-note", &[("items", items.into())]);
    body.action_row(
        gojedi,
        &ButtonSpec {
            description: Some(&note),
            ..ButtonSpec::new(ids::JEDI_ITEMS, da_i18n::text("options-cheat-gojedi-use"))
        },
    );
    body.explain(&note);
}

fn debug_tab(body: &mut Body<'_>, view: &OptionsView<'_>) {
    let values = view.values;
    body.list(18.0);
    body.note(DEBUG_NOTE);
    for (index, info) in TOGGLES.iter().enumerate() {
        let label = match info.toggle {
            Toggle::SmoothMovement | Toggle::CompleteAnimations => continue,
            Toggle::FrameStats => "Frame statistics",
            Toggle::Windows95Music => "Windows 95 music",
            Toggle::ZoneBorderLines => "Zone border lines",
        };
        body.switch(
            WidgetId(ids::TOGGLE_FIRST + index as u64),
            label,
            values.toggles.is_on(info.toggle),
            Some(info.description),
        );
    }
    body.group("Music synthesizer");
    // The Windows synthesizers show only with their driver files (msadlib.drv, sb16.vxd).
    let synths: Vec<ButtonSpec<'_>> = Synthesizer::ALL
        .iter()
        .enumerate()
        .filter(|&(index, _)| values.synthesizers[index])
        .map(|(index, &synth)| ButtonSpec {
            pressed: Some(synth == values.synthesizer),
            ..ButtonSpec::new(WidgetId(ids::SYNTH_FIRST + index as u64), synth.name())
        })
        .collect();
    body.choices("Music synthesizer", &synths, CHOICE, Some(2));
    body.group("Example worlds");
    let examples: Vec<ButtonSpec<'_>> = EXAMPLE_WORLDS
        .iter()
        .enumerate()
        .map(|(index, &(label, note, tool))| ButtonSpec {
            disabled: tool.and_then(DebugTool::from_name).is_none(),
            description: Some(note),
            ..ButtonSpec::new(WidgetId(ids::EXAMPLE_FIRST + index as u64), label)
        })
        .collect();
    body.buttons(&examples, CHOICE, Some(2));
    body.group("Debug tools");
    let tools = debug_tools();
    let names: Vec<(String, String)> = tools
        .iter()
        .map(|tool| (tool.name(), tool.description()))
        .collect();
    let buttons: Vec<ButtonSpec<'_>> = names
        .iter()
        .enumerate()
        .map(|(index, (name, description))| ButtonSpec {
            description: Some(description),
            ..ButtonSpec::new(WidgetId(ids::TOOL_FIRST + index as u64), name)
        })
        .collect();
    body.buttons(&buttons, TOOL, None);
}

/// The name of a gamepad family: a brand as it is, or the text of a text id.
fn family_name(name: &'static str) -> &'static str {
    if name.starts_with("options-") {
        da_i18n::text(name)
    } else {
        name
    }
}

/// The name of a language, in that language.
fn language_name(language: Language) -> &'static str {
    da_i18n::text(match language {
        Language::English => "language-name-en",
        Language::Spanish => "language-name-es",
    })
}

/// The Language choices of the Game tab: automatic, or a fixed language. A
/// choice changes the language of the UI at once.
fn language_choices(body: &mut Body<'_>, view: &OptionsView<'_>) {
    let automatic = da_i18n::text_with(
        "language-automatic",
        &[("language", language_name(view.automatic_language).into())],
    );
    let choices: Vec<ButtonSpec<'_>> = LanguageChoice::ALL
        .iter()
        .enumerate()
        .map(|(index, &choice)| ButtonSpec {
            pressed: Some(choice == view.values.language),
            ..ButtonSpec::new(
                WidgetId(ids::LANGUAGE_FIRST + index as u64),
                match choice {
                    LanguageChoice::Automatic => automatic.as_str(),
                    LanguageChoice::Fixed(language) => language_name(language),
                },
            )
        })
        .collect();
    let words = da_i18n::text("options-language");
    body.group(words);
    body.choices(words, &choices, CHOICE, None);
}

/// The key caps or the gamepad symbols of `chords` with "/" between them, "—" for none.
fn binding_pieces(chords: &[Chord], key_style: KeyStyle, family: PadFamily) -> Vec<Piece> {
    if chords.is_empty() {
        return vec![Piece::Word("—".to_owned(), text_color::MUTED)];
    }
    let mut pieces = Vec::new();
    for (index, &chord) in chords.iter().enumerate() {
        if index > 0 {
            pieces.push(Piece::Word("/".to_owned(), text_color::MUTED));
        }
        pieces.extend(editor::chord_mark(chord, key_style, family).pieces);
    }
    pieces
}
