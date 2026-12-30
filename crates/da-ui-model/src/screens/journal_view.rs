//! The journal screen (`docs/ui-rework/decisions/journal.md`; boards `JournalFull` and
//! `JournalSections`, option A): the leather book with two pages (book form) or one page
//! (page form), the section tabs with their fasteners, the decorations that a seed picks
//! once for each game, the People section with its pages, the prompts of the input, and the
//! frame for the Hints and Map sections. A port of
//! `web/ui/screens/journal/{journal.js,journal.css}` (read them with
//! `git show 43f7f98:<file>`). The logic without drawing is in [`crate::journal`].
//!
//! # Parts
//!
//! - [`book`]: the forms, the geometry, the leather, the pages, the tabs, the fasteners and
//!   the seeded decorations.
//! - [`people`]: the People section (entries, pages, mini maps, faces, page buttons).
//! - [`hints`] and [`map_sheet`]: the Hints section and the Map sheet. Each is a
//!   [`SectionBody`].
//! - [`chart`], [`bubble`] and [`map_input`]: the world map chart, the details bubble and
//!   the input helpers of the Map sheet (they came from the deleted world map screen).
//!
//! # Section API (for the Hints section and the Map sheet)
//!
//! A section body is a type that implements [`SectionBody`], `Default` and `Debug`.
//! [`JournalScreen`] keeps one [`hints::HintsSection`] and one [`map_sheet::MapSheet`].
//!
//! - [`SectionBody::build`] gets a [`SectionView`]: the data of the journal
//!   ([`JournalView`]), a drawing context with the scale of the book (`ctx.s` is device px
//!   for each journal px: give journal px to `ctx.px` and `ctx.style`), the form, the
//!   content rect of each page in device px (book form: left page, then right page; page
//!   form: one page) and the widget with the focus. It gives a [`SectionOut`]: the items
//!   (drawn over the paper, under the tabs), the hit regions, the accessibility nodes of
//!   each page (they go into the group of that page), the caption under the book, the item
//!   tiles, the focus, and `scrolls`
//!   (page form: the frame draws the fade and the Scroll prompt at the bottom).
//! - In the page form, the content rect of the page goes down to the bottom of the page
//!   (there is no footer); the body scrolls in it (JS `.jr-page-body.is-scroll`, with
//!   110 px free at the bottom under the fade).
//! - Input: the screen gives each input to the body of the open section first, and uses
//!   it only when the body gives [`JournalInput::Unused`]. Keys: [`SectionBody::key`] (the
//!   digits 1 to 3 select a section before the body sees them); Esc, the close key and
//!   the gamepad B: [`SectionBody::back`] (for example to close the details), then the
//!   screen closes; the scroll actions: [`SectionBody::scroll`]. The gamepad:
//!   [`SectionBody::pad_down`] and [`SectionBody::pad_up`]; the time:
//!   [`SectionBody::tick`]. The pointer: [`SectionBody::pointer_move`],
//!   [`SectionBody::click`] (all ids that are not ids of the frame) and
//!   [`SectionBody::wheel`]. Accessibility: [`SectionBody::a11y_action`].
//! - [`JournalInput::ReadInPeople`] from a body opens People at the talks of that zone
//!   ([`JournalScreen::open_at`]).
//! - Ids: the frame and People use the widget ids 9000 to 9499; Hints uses
//!   [`ids::HINTS_FIRST`] to 9699, the Map sheet [`ids::MAP_FIRST`] to 9999. All parts
//!   draw into the one scene part [`PART`] (290).
//! - Colors: [`crate::theme`] (`ink`, `paper`, `gold`). Paper texts: Alegreya
//!   ([`crate::theme::FontRole::Paper`]), at 19 px in the book form and 16 px in the page
//!   form ([`crate::journal::PeopleMetrics`]).
//!
//! # Wiring API (for `Ui`, a later step)
//!
//! - Open: push [`crate::screens::ScreenId::Journal`] (the stack pauses the game) and call
//!   [`JournalScreen::reset`]. The Map button and the map key open the journal on the Map
//!   section (A57): call [`JournalScreen::set_section`] with [`Section::Map`] after `reset`.
//! - New game or open file: [`JournalScreen::set_seed`] with the world seed (0 for a game
//!   with no world). Each page (a section and its first page that shows) has its own
//!   decorations, from [`book::page_seed`]: only the world seed, the section and the page
//!   decide them, so a saved game keeps nothing for them (the JS UI took a new random seed
//!   when the journal got shorter; this port does not). The screen picks them once, when
//!   the page shows first.
//! - Each frame, while the journal is the top screen: make the prompts with
//!   [`journal_prompts`] for the current input, and call [`JournalScreen::build`] with a
//!   [`JournalView`]: `lines` is `Play::journal`, `requests` is `Play::journal_requests`,
//!   `map` is `Play::world_map`, `has_map` is `Play::has_map`, `terrain` is
//!   `Play::zone_terrain`, `item_name` is `Play::item_name`, and `face` is
//!   [`speaker_tile`] with `Play::character_face` for a character. Give [`JournalScreen::tick`] the time
//!   of each frame.
//! - [`JournalOut`]: put `part` in the scene, `hits` in the hit regions, `node` as the
//!   only child of the window node, and `focus` as the AccessKit focus.
//! - Textures: [`JournalOut::tiles`] has the item tiles of the faces (and of the bodies):
//!   add them to the [`crate::TextureId::Tiles`] atlas.
//! - A key down: [`JournalScreen::key`] with the binding table (`Play::binding_table`).
//!   Tab and Shift+Tab move the focus over the controls (the frame, then the section body:
//!   the Map places, then the buttons of the bubble); the journal key only opens the
//!   journal (A53). On [`JournalInput::Unused`] give the key to the next step.
//! - Gamepad: [`JournalScreen::pad_down`] and [`JournalScreen::pad_up`] with the binding
//!   table. LB / RB (the page actions) turn the pages, LT / RT (the section actions) select
//!   a section (around), B closes.
//! - Pointer: [`JournalScreen::pointer_move`], [`JournalScreen::click`] with the hit
//!   region of a press and release, [`JournalScreen::wheel`].
//! - Accessibility: [`JournalScreen::a11y_action`].
//! - [`JournalInput::Close`]: close the journal screen.
//!
//! # Ids
//!
//! The journal uses the widget ids 9000 to 9999 ([`ids`]) and the part id [`PART`] (290).

pub mod book;
pub mod bubble;
pub mod chart;
pub mod decor;
pub mod hints;
pub mod holo;
mod holo_chart;
pub mod look;
pub mod map_input;
pub mod map_sheet;
pub mod people;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use da_frontend::{
    BindingTable, Chord, JournalEntry, JournalRequest, KeyModifiers, KeyStyle, MapOverview,
    Speaker, Terrain, UiAction,
};
use da_input::{Control, ControlKind, GamepadButton, GamepadStyle, KeyCode};

pub use crate::journal::{Form, Section};

use crate::a11y::{A11yAction, A11yLive, A11yNode, A11yRole};
use crate::hit::HitRegion;
use crate::hud::HudPainter;
use crate::hud::draw::Ctx;
use crate::input::WheelUnit;
use crate::input::detect::InputKind;
use crate::input::gamepad_ids::PadFamily;
use crate::input::prompts::PromptSymbol;
use crate::input::symbols::{KeyCap, gamepad_glyph};
use crate::layout::Layout;
use crate::map::Direction;
use crate::screens::ScreenKey;
use crate::{DrawItem, PartId, PointF, RectF, WidgetId};

/// The scene part of the journal screen.
pub const PART: PartId = PartId(290);

/// The scene part of the items of the journal that are the same in each section, under
/// [`PART`] (see [`JournalOut::chrome`]).
pub const CHROME_PART: PartId = PartId(289);

/// The scene part of the focus mark of a section, over [`PART`] (see
/// [`SectionOut::focus_mark`]).
pub const FOCUS_PART: PartId = PartId(291);

/// The widget ids of the journal screen.
pub mod ids {
    use crate::WidgetId;
    /// The screen: a modal dialog "Journal".
    pub const SCREEN: WidgetId = WidgetId(9000);
    pub const CLOSE: WidgetId = WidgetId(9001);
    pub const TITLE: WidgetId = WidgetId(9002);
    pub const PAUSED: WidgetId = WidgetId(9003);
    /// The tab list "Journal sections".
    pub const TABS: WidgetId = WidgetId(9004);
    /// The panel of the open section.
    pub const PANEL: WidgetId = WidgetId(9005);
    pub const NEWER: WidgetId = WidgetId(9006);
    pub const OLDER: WidgetId = WidgetId(9007);
    /// The page numbers under the book (a live status).
    pub const CAPTION: WidgetId = WidgetId(9008);
    /// The Scroll prompt of the page form.
    pub const SCROLL: WidgetId = WidgetId(9009);
    /// The tabs: `TAB_FIRST + index` in the order of [`crate::journal::Section::ALL`].
    pub const TAB_FIRST: u64 = 9010;
    /// The page groups: `PAGE_FIRST + index` (0: left or only page, 1: right page).
    pub const PAGE_FIRST: u64 = 9020;
    /// The People entry parts: `ENTRY_FIRST + 100 × page index + part index`.
    pub const ENTRY_FIRST: u64 = 9100;
    /// The first id of the Hints section (up to 9699).
    pub const HINTS_FIRST: u64 = 9500;
    /// The first id of the Map sheet (up to 9999).
    pub const MAP_FIRST: u64 = 9700;
}

/// The widget id of the tab of `section`.
#[must_use]
pub fn tab_id(section: Section) -> WidgetId {
    let index = Section::ALL
        .iter()
        .position(|&one| one == section)
        .unwrap_or(0);
    WidgetId(ids::TAB_FIRST + u64::try_from(index).unwrap_or(0))
}

/// The section of the tab id `id`, if it is a tab.
#[must_use]
pub fn tab_of(id: WidgetId) -> Option<Section> {
    let index = usize::try_from(id.0.checked_sub(ids::TAB_FIRST)?).ok()?;
    Section::ALL.get(index).copied()
}

/// The widget id of the page group `index`.
#[must_use]
pub fn page_id(index: usize) -> WidgetId {
    WidgetId(ids::PAGE_FIRST + u64::try_from(index).unwrap_or(0))
}

/// What an input did on the journal screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JournalInput {
    /// The screen did not use the input: give it to the next step.
    Unused,
    /// The screen used the input: draw a new frame.
    Used,
    /// Close the journal screen.
    Close,
    /// From a section body: open People at the talks of the people of `zone`. The screen
    /// does it itself; `Ui` never gets it.
    ReadInPeople { zone: u16 },
    /// From the Map section during a teleport choice: teleport the hero to the world cell
    /// `cell` and close the journal.
    Teleport { cell: usize },
}

/// The tile of the face of `speaker` (`face` of `journal.js`): `hero` for the hero
/// (`Play::hero_face`), the object tile for a tile speaker, and no tile ("?") for the
/// others. `Ui` gives a character its tile that faces down (`Play::character_face`).
#[must_use]
pub const fn speaker_tile(speaker: Speaker, hero: Option<u16>) -> Option<u16> {
    match speaker {
        Speaker::Hero => hero,
        Speaker::Tile(tile) => Some(tile),
        Speaker::Character(_) | Speaker::Unknown => None,
    }
}

/// The prompt symbols of the journal for one input, from [`journal_prompts`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JournalPrompts {
    pub input: Option<InputKind>,
    /// On the Back button (keyboard: the close key; gamepad: B).
    pub close: Option<PromptSymbol>,
    /// On "Newer" and "Older" (the page actions).
    pub newer: Option<PromptSymbol>,
    pub older: Option<PromptSymbol>,
    /// On the tabs next to the open one with a gamepad (the section actions: LT / RT).
    pub previous_section: Option<PromptSymbol>,
    pub next_section: Option<PromptSymbol>,
    /// "Scroll" in the page form (keyboard: the scroll keys; gamepad: the scroll down
    /// control).
    pub scroll: Option<PromptSymbol>,
    /// The tabs show the digit keys 1 to 3 (keyboard).
    pub tab_digits: bool,
    /// Prompts for the section bodies: "Select a place", "View details", "Read in People".
    pub select: Option<PromptSymbol>,
    pub details: Option<PromptSymbol>,
    pub read: Option<PromptSymbol>,
}

/// The prompts of the journal for `input`, from the bindings of the player.
#[must_use]
pub fn journal_prompts(
    input: InputKind,
    table: &BindingTable,
    family: PadFamily,
    key_style: KeyStyle,
) -> JournalPrompts {
    let caps = |action| {
        let chord = table.prompt_chord(action, ControlKind::Keyboard)?;
        Some(
            chord
                .key_caps(key_style, GamepadStyle::Generic)
                .iter()
                .map(|cap| KeyCap::of(cap))
                .collect::<Vec<_>>(),
        )
    };
    let keys = |action| caps(action).map(|chord| PromptSymbol::Keys(vec![chord]));
    let pad = |action| {
        table
            .prompt_chord(action, ControlKind::Gamepad)
            .and_then(|chord| gamepad_glyph(chord.control, family))
            .map(PromptSymbol::Pad)
    };
    let glyph = |button| gamepad_glyph(Control::Gamepad(button), family).map(PromptSymbol::Pad);
    let map = map_input::map_prompts(input, table, family, key_style);
    let base = JournalPrompts {
        input: Some(input),
        select: map.select,
        details: map.details,
        read: map.read,
        ..JournalPrompts::default()
    };
    match input {
        InputKind::Keyboard => {
            let scroll: Vec<_> = [UiAction::ScrollUp, UiAction::ScrollDown]
                .into_iter()
                .filter_map(caps)
                .collect();
            JournalPrompts {
                close: keys(UiAction::CloseDialog),
                newer: keys(UiAction::JournalPreviousPage),
                older: keys(UiAction::JournalNextPage),
                scroll: (!scroll.is_empty()).then_some(PromptSymbol::Keys(scroll)),
                tab_digits: true,
                ..base
            }
        }
        InputKind::Gamepad => JournalPrompts {
            // A Siri Remote closes with Back or MENU, in the Start slot (`input::remote`).
            close: glyph(if family.remote().is_some() {
                GamepadButton::Start
            } else {
                GamepadButton::East
            }),
            newer: pad(UiAction::JournalPreviousPage),
            older: pad(UiAction::JournalNextPage),
            previous_section: pad(UiAction::JournalPreviousSection),
            next_section: pad(UiAction::JournalNextSection),
            scroll: pad(UiAction::ScrollDown),
            ..base
        },
        InputKind::Mouse | InputKind::Touch => base,
    }
}

/// What [`JournalScreen::build`] needs.
pub struct JournalView<'a> {
    pub layout: &'a Layout,
    pub painter: &'a dyn HudPainter,
    pub input: InputKind,
    pub prompts: &'a JournalPrompts,
    /// `Play::journal`, oldest first.
    pub lines: &'a [JournalEntry],
    /// `Play::journal_requests`.
    pub requests: &'a [JournalRequest],
    /// `Play::world_map`.
    pub map: Option<&'a MapOverview>,
    /// `Play::has_map`: the hero found the map, so the mini maps show.
    pub has_map: bool,
    /// `Play::zone_terrain`. The screen keeps each result.
    pub terrain: &'a dyn Fn(u16) -> Option<Terrain>,
    /// The world cells that a teleport can reach now (`Play::can_teleport_to`); empty when
    /// no teleporter opened the map (`Play::teleport_choice`).
    pub teleports: &'a [usize],
    /// `Play::item_name`.
    pub item_name: &'a dyn Fn(u16) -> String,
    /// `Play::mention_named`: the tile of a name (an item or the face of a person), for the
    /// mentions.
    pub mention_named: &'a dyn Fn(&str) -> Option<u16>,
    /// `Play::written_names`: the names that the texts do not write in capitals.
    pub written_names: &'a [da_frontend::WrittenNames],
    /// The face tile of a speaker: [`speaker_tile`], with `Play::character_face` for a
    /// character.
    pub face: &'a dyn Fn(Speaker) -> Option<u16>,
    /// The focus look of tvOS: the focused tab lifts in place of the focus ring.
    pub focus_look: Option<crate::focus_look::FocusLook>,
}

/// What a [`SectionBody`] draws into.
pub struct SectionView<'a> {
    pub journal: &'a JournalView<'a>,
    /// The drawing context of the book: `ctx.s` is device px for each journal px.
    pub ctx: &'a Ctx<'a>,
    pub form: Form,
    /// The form of the sizes of the content: [`book::Frame::content_form`].
    pub content_form: Form,
    pub look: &'a look::Look,
    /// The row for the prompts across the two columns of the data holocron, in device px. The
    /// short data holocron has none, and shows no prompts.
    pub prompt_row: Option<RectF>,
    /// The form of the data holocron.
    pub hologram: Option<holo::Kind>,
    /// The content rect of each page, in device px: book form, the left page and the
    /// right page; page form, the one page (down to the bottom of the page).
    pub pages: &'a [RectF],
    /// The widget with the keyboard focus.
    pub focus: Option<WidgetId>,
    /// Siri Remote (J2): the tabs have the focus, so the section shows no focus of its own
    /// (one focus at a time, decision 74).
    pub tabs_focused: bool,
    /// The cached terrains of the zones (`Play::zone_terrain`).
    pub terrains: &'a BTreeMap<u16, Option<Terrain>>,
}

/// What a [`SectionBody`] gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionOut {
    pub items: Vec<DrawItem>,
    pub hits: Vec<HitRegion>,
    /// The accessibility nodes of each page, in the order of [`SectionView::pages`].
    pub pages: Vec<Vec<A11yNode>>,
    /// The words under the book (book form), for example "Hints".
    pub caption: String,
    /// The item tiles that the section shows.
    pub tiles: Vec<u16>,
    /// The AccessKit focus, if the focus is in the section.
    pub focus: Option<WidgetId>,
    /// Page form: the section scrolls, so the frame draws the fade and the Scroll prompt.
    pub scrolls: bool,
    /// Items on a level over the decorations of the spread (the details bubble of the map
    /// sheet): the decorations do not keep clear of them, and they cover the decorations.
    pub over: Vec<DrawItem>,
    /// Items that are not drawn, which the decorations keep clear of as of the content: the
    /// other text of a prompt that changes (the map sheet), so that the change of the text
    /// does not move the decorations.
    pub keep_clear: Vec<DrawItem>,
    /// The focus mark, if it is not in `items`: items over the whole journal, which do not
    /// change the picture that a GPU keeps of the section (`Ui::keep_pictures`).
    pub focus_mark: Vec<DrawItem>,
}

/// A section of the journal other than People: Hints and the Map sheet. See the module doc.
pub trait SectionBody {
    /// Forgets the view state; the journal opens.
    fn reset(&mut self);
    /// The items, hits and nodes of the section in its pages.
    fn build(&mut self, view: &SectionView<'_>) -> SectionOut;
    /// A key down (not the digits 1 to 3).
    fn key(&mut self, _key: &ScreenKey, _table: &BindingTable) -> JournalInput {
        JournalInput::Unused
    }
    /// Esc, the close key or the gamepad B: close an inner state (for example the details),
    /// or give [`JournalInput::Unused`] so that the journal closes.
    fn back(&mut self) -> JournalInput {
        JournalInput::Unused
    }
    /// A scroll action of `delta` journal px (positive: down).
    fn scroll(&mut self, _delta: f32) -> JournalInput {
        JournalInput::Unused
    }
    /// Siri Remote (J2): a step in `direction` leaves the content of the section, so the
    /// focus goes to the tabs.
    fn leaves_at(&self, _direction: Direction) -> bool {
        true
    }
    fn pad_down(&mut self, _control: Control, _now: Duration) -> JournalInput {
        JournalInput::Unused
    }
    fn pad_up(&mut self, _control: Control, _now: Duration) -> JournalInput {
        JournalInput::Unused
    }
    fn tick(&mut self, _now: Duration) -> JournalInput {
        JournalInput::Unused
    }
    /// Siri Remote: the focus can go from the tabs to the section.
    fn takes_focus(&self) -> bool {
        true
    }
    /// A mouse move to `point` (device px).
    fn pointer_move(&mut self, _point: PointF) -> JournalInput {
        JournalInput::Unused
    }
    /// A click on the hit region `id` (an id of the section, or [`ids::SCREEN`]).
    fn click(&mut self, _id: WidgetId) -> JournalInput {
        JournalInput::Unused
    }
    fn wheel(&mut self, _point: PointF, _dy: f32, _unit: WheelUnit) -> JournalInput {
        JournalInput::Unused
    }
    fn a11y_action(&mut self, _action: &A11yAction) -> JournalInput {
        JournalInput::Unused
    }
}

/// `mark` for [`SectionOut::focus_mark`]: in the clips and layers that are still open after
/// `items` (the section draws it there), and then closed.
fn in_open_wrappers(items: &[DrawItem], mark: impl FnOnce(&mut Vec<DrawItem>)) -> Vec<DrawItem> {
    let mut open: Vec<DrawItem> = Vec::new();
    for item in items {
        match item {
            DrawItem::PushClip(_) | DrawItem::PushLayer(_) => open.push(item.clone()),
            DrawItem::PopClip | DrawItem::PopLayer => {
                let _ = open.pop();
            }
            _ => {}
        }
    }
    let mut out = open.clone();
    mark(&mut out);
    out.extend(open.iter().rev().map(|item| match item {
        DrawItem::PushClip(_) => DrawItem::PopClip,
        _ => DrawItem::PopLayer,
    }));
    out
}

/// The result of [`JournalScreen::build`].
#[derive(Clone, Debug)]
pub struct JournalOut {
    pub part: crate::Part,
    /// The count of first items of `part` that are the same in each section: the blur, the
    /// top bar, the cover and its corners. The UI gives them their own part
    /// ([`CHROME_PART`]): a GPU then keeps their picture while the section changes, as
    /// they took about half of the 80 ms of the journal on the Apple TV HD.
    pub chrome: usize,
    pub hits: Vec<HitRegion>,
    pub node: A11yNode,
    pub focus: Option<WidgetId>,
    /// The item tiles that the screen shows (the faces), sorted.
    pub tiles: Vec<u16>,
    /// See [`SectionOut::focus_mark`].
    pub focus_mark: Vec<DrawItem>,
}

impl JournalOut {
    /// Takes the first items of `part` that are the same in each section into their own
    /// part ([`CHROME_PART`]), which goes under `part`.
    pub fn take_chrome(&mut self) -> crate::Part {
        let section = self
            .part
            .items
            .split_off(self.chrome.min(self.part.items.len()));
        self.chrome = 0;
        crate::Part {
            id: CHROME_PART,
            bounds: self.part.bounds,
            items: std::mem::replace(&mut self.part.items, section),
        }
    }

    /// Takes the focus mark of the section into its own part ([`FOCUS_PART`]), which goes
    /// over `part`; `None` when the section has none.
    pub fn take_focus_mark(&mut self) -> Option<crate::Part> {
        (!self.focus_mark.is_empty()).then(|| crate::Part {
            id: FOCUS_PART,
            bounds: self.part.bounds,
            items: std::mem::take(&mut self.focus_mark),
        })
    }
}

/// The step of one scroll action (`SCROLL_STEP` of `journal.js`), in journal px.
pub const SCROLL_STEP: f32 = 120.0;

/// A cache in the journal state. It changes no output, so two are always equal: the
/// journal build of a state is kept for an equal state (`Ui::journal_out_of`).
#[derive(Clone, Debug, Default)]
struct Cache<T>(T);

impl<T> PartialEq for Cache<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// The journal lines of a build, and the same lines with their mentions marked
/// ([`marked_lines`]).
type MarkedLines = Option<(Vec<JournalEntry>, Rc<Vec<JournalEntry>>)>;

/// The view state of the journal screen.
#[derive(Clone, Debug, PartialEq)]
pub struct JournalScreen {
    section: Section,
    /// The first People page that shows (book form: an even page).
    page: usize,
    /// The number of People pages at the last build.
    page_count: usize,
    form: Form,
    seed: u32,
    /// Shared by the clones of the screen: the previews of the warm-up build a clone.
    kept_decor: Cache<Rc<std::cell::RefCell<decor::Kept>>>,
    /// The mentions of the item names and the people come from the game data, so the
    /// marks change only with the lines.
    marked: Cache<MarkedLines>,
    /// The number of journal lines at the last build.
    last_len: Option<usize>,
    /// "Read in People": the zone to show at the next build.
    pending_zone: Option<u16>,
    focus: Option<WidgetId>,
    /// A click or a tap gave the focus: no focus ring until the next key or button
    /// (`:focus-visible` of the browsers; journal review 2).
    pointer_focus: bool,
    /// Siri Remote (J2): the focus is on the tabs.
    on_tabs: bool,
    /// The focusable widgets of the last build, in the order of Tab.
    focus_order: Vec<WidgetId>,
    terrains: BTreeMap<u16, Option<Terrain>>,
    hints: hints::HintsSection,
    map: map_sheet::MapSheet,
}

impl Default for JournalScreen {
    fn default() -> Self {
        Self {
            section: Section::People,
            page: 0,
            page_count: 0,
            form: Form::Book,
            seed: 0,
            kept_decor: Cache::default(),
            marked: Cache::default(),
            last_len: None,
            pending_zone: None,
            focus: None,
            pointer_focus: false,
            on_tabs: false,
            focus_order: Vec::new(),
            terrains: BTreeMap::new(),
            hints: hints::HintsSection::default(),
            map: map_sheet::MapSheet::default(),
        }
    }
}

impl JournalScreen {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// True when a build of this state makes what a build of `other` makes, with the same
    /// state after it: as `==`, but the fields that only hold what the last build gave
    /// (the People page count and the focus order) do not count. The kept builds of the
    /// warm-up then serve the states that differ only in them (`Ui::journal_out_of`): on
    /// the Apple TV HD a swipe over the tabs built each section again (5 ms), as their kept
    /// builds came from the closed journal, with no People page count yet.
    #[must_use]
    pub fn builds_as(&self, other: &Self) -> bool {
        let Self {
            section,
            page,
            page_count: _,
            form,
            seed,
            kept_decor,
            marked,
            last_len,
            pending_zone,
            focus,
            pointer_focus,
            on_tabs,
            focus_order: _,
            terrains,
            hints,
            map,
        } = self;
        *section == other.section
            && *page == other.page
            && *form == other.form
            && *seed == other.seed
            && *kept_decor == other.kept_decor
            && *marked == other.marked
            && *last_len == other.last_len
            && *pending_zone == other.pending_zone
            && *focus == other.focus
            && *pointer_focus == other.pointer_focus
            && *on_tabs == other.on_tabs
            && *terrains == other.terrains
            && *hints == other.hints
            && *map == other.map
    }

    /// The state that a build of this state leaves, from `after`: the state after a build
    /// of a state that [`Self::builds_as`] this one. Only a People build sets the page
    /// count; the other sections keep the page count of this state.
    #[must_use]
    pub fn after_kept_build(&self, after: &Self) -> Self {
        let page_count = if after.section == Section::People {
            after.page_count
        } else {
            self.page_count
        };
        Self {
            page_count,
            ..after.clone()
        }
    }

    /// The zones of `zones` whose terrain the screen does not keep yet, each once.
    pub fn missing_terrains(&self, zones: impl IntoIterator<Item = u16>) -> Vec<u16> {
        let missing: std::collections::BTreeSet<u16> = zones
            .into_iter()
            .filter(|zone| !self.terrains.contains_key(zone))
            .collect();
        missing.into_iter().collect()
    }

    /// Keeps the terrain of `zone` (`Play::zone_terrain`) before the screen needs it.
    pub fn keep_terrain(&mut self, zone: u16, terrain: Option<Terrain>) {
        self.terrains.entry(zone).or_insert(terrain);
    }

    /// Sets the seed of the decorations of a game; each page picks its own from it.
    pub fn set_seed(&mut self, seed: u32) {
        self.seed = seed;
    }

    /// The decorations of the page that shows now (only the seed, the section and the page
    /// decide them).
    fn page_decorations(&self) -> book::Decorations {
        let page = if self.section == Section::People {
            self.page
        } else {
            0
        };
        book::pick_decorations(book::page_seed(self.seed, self.section, page))
    }

    /// The seed of the decorations now.
    #[must_use]
    pub const fn seed(&self) -> u32 {
        self.seed
    }

    /// Forgets the view state; call it when the journal opens. The journal opens on People
    /// at the newest page; the seed and the terrains stay.
    pub fn reset(&mut self) {
        self.section = Section::People;
        self.page = 0;
        self.pending_zone = None;
        self.focus = None;
        self.on_tabs = false;
        self.hints.reset();
        self.map.reset();
    }

    /// Opens People at the first page with talks in `zone` ("Read in People").
    pub fn open_at(&mut self, zone: u16) {
        self.section = Section::People;
        self.pending_zone = Some(zone);
    }

    /// The open section.
    #[must_use]
    pub const fn section(&self) -> Section {
        self.section
    }

    /// The widget with the keyboard focus.
    #[must_use]
    pub const fn focus(&self) -> Option<WidgetId> {
        self.focus
    }

    /// The first People page that shows.
    #[must_use]
    pub const fn page(&self) -> usize {
        self.page
    }

    /// The number of People pages at the last build.
    #[must_use]
    pub const fn page_count(&self) -> usize {
        self.page_count
    }

    /// The form at the last build.
    #[must_use]
    pub const fn form(&self) -> Form {
        self.form
    }

    /// Opens `section` (the tabs, the digits, LT / RT).
    pub fn set_section(&mut self, section: Section) -> JournalInput {
        if section != self.section {
            self.section = section;
            self.pending_zone = None;
            self.hints.reset();
            self.map.reset();
        }
        JournalInput::Used
    }

    /// Turns the People pages: `delta` −1 is Newer, 1 is Older. The book form turns two
    /// pages.
    pub fn turn_page(&mut self, delta: i32) -> JournalInput {
        if self.section != Section::People || self.page_count == 0 {
            return JournalInput::Unused;
        }
        let step = if self.form == Form::Book { 2 } else { 1 };
        let next = if delta < 0 {
            self.page.checked_sub(step)
        } else {
            Some(self.page + step).filter(|&next| next < self.page_count)
        };
        if let Some(next) = next {
            self.page = next;
        }
        JournalInput::Used
    }

    fn body(&mut self) -> Option<&mut dyn SectionBody> {
        match self.section {
            Section::People => None,
            Section::Hints => Some(&mut self.hints),
            Section::Map => Some(&mut self.map),
        }
    }

    /// Gives a result of a body to the screen: "Read in People" opens People.
    fn take_body(&mut self, input: JournalInput) -> JournalInput {
        match input {
            JournalInput::ReadInPeople { zone } => {
                self.open_at(zone);
                JournalInput::Used
            }
            other => other,
        }
    }

    fn back(&mut self) -> JournalInput {
        let used = self.body().map_or(JournalInput::Unused, SectionBody::back);
        match self.take_body(used) {
            JournalInput::Unused => JournalInput::Close,
            other => other,
        }
    }

    fn scroll(&mut self, delta: f32) -> JournalInput {
        let used = self
            .body()
            .map_or(JournalInput::Unused, |body| body.scroll(delta));
        self.take_body(used)
    }

    /// The actions of the journal for `actions` (from the binding table).
    fn action(&mut self, actions: &[UiAction]) -> JournalInput {
        for action in actions {
            let result = match action {
                UiAction::CloseDialog => self.back(),
                UiAction::JournalNextPage => self.turn_page(1),
                UiAction::JournalPreviousPage => self.turn_page(-1),
                UiAction::JournalNextSection => self.set_section(self.section.step(1)),
                UiAction::JournalPreviousSection => self.set_section(self.section.step(-1)),
                UiAction::ScrollDown => self.scroll(SCROLL_STEP),
                UiAction::ScrollUp => self.scroll(-SCROLL_STEP),
                _ => JournalInput::Unused,
            };
            if result != JournalInput::Unused {
                return result;
            }
        }
        JournalInput::Unused
    }

    // Input.

    /// Tab and Shift+Tab (A53): the next or the previous control of the last build, around.
    /// The journal stays open.
    fn move_focus(&mut self, back: bool) -> JournalInput {
        let count = self.focus_order.len();
        if count == 0 {
            return JournalInput::Used;
        }
        let now = self
            .focus
            .and_then(|focus| self.focus_order.iter().position(|&id| id == focus));
        let next = match (now, back) {
            (None, false) => 0,
            (None, true) => count - 1,
            (Some(index), false) => (index + 1) % count,
            (Some(index), true) => (index + count - 1) % count,
        };
        let id = self.focus_order[next];
        self.focus = Some(id);
        if !is_frame_id(id) {
            let used = self.body().map_or(JournalInput::Unused, |body| {
                body.a11y_action(&A11yAction::Focus(id))
            });
            self.take_body(used);
        }
        JournalInput::Used
    }

    /// A key down. See the module doc.
    pub fn key(&mut self, key: &ScreenKey, table: &BindingTable) -> JournalInput {
        let Some(code) = key.code.filter(|_| key.down) else {
            return JournalInput::Unused;
        };
        self.pointer_focus = false;
        let modifiers = key.modifiers;
        if modifiers.ctrl {
            return JournalInput::Unused;
        }
        if code == KeyCode::Tab {
            return self.move_focus(modifiers.shift);
        }
        if !modifiers.shift
            && let Some(section) = digit(code)
        {
            return self.set_section(section);
        }
        if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space)
            && !key.repeat
            && let Some(id) = self.focus.filter(|&id| is_frame_id(id))
        {
            return self.activate(id);
        }
        let used = self
            .body()
            .map_or(JournalInput::Unused, |body| body.key(key, table));
        let used = self.take_body(used);
        if used != JournalInput::Unused {
            return used;
        }
        if code == KeyCode::Escape {
            return if key.repeat {
                JournalInput::Used
            } else {
                self.back()
            };
        }
        let actions: Vec<UiAction> = table
            .actions(Chord {
                modifiers,
                control: Control::Key(code),
            })
            .collect();
        if key.repeat && actions.contains(&UiAction::CloseDialog) {
            return JournalInput::Unused;
        }
        self.action(&actions)
    }

    /// A gamepad control went down at `now`.
    pub fn pad_down(
        &mut self,
        control: Control,
        table: &BindingTable,
        now: Duration,
    ) -> JournalInput {
        self.pointer_focus = false;
        let used = self
            .body()
            .map_or(JournalInput::Unused, |body| body.pad_down(control, now));
        let used = self.take_body(used);
        if used != JournalInput::Unused {
            return used;
        }
        if control == Control::Gamepad(GamepadButton::East) {
            return self.back();
        }
        let actions: Vec<UiAction> = table
            .actions(Chord {
                modifiers: KeyModifiers::NONE,
                control,
            })
            .collect();
        self.action(&actions)
    }

    /// A control of a Siri Remote went down at `now` (J2, decisions/input-siri-remote.md).
    /// Up from the top of the content, or left from its left side, moves the focus to the
    /// tabs. On the tabs, up and down choose a tab, and right or the press go to the page
    /// ([`Self::leave_tabs`]). In People, the other moves go over the page buttons and the press turns the
    /// page (a swipe turned it, and the user found a page change with no press odd,
    /// 2026-12-22). Other controls go to [`Self::pad_down`].
    pub fn remote_pad_down(
        &mut self,
        control: Control,
        table: &BindingTable,
        now: Duration,
    ) -> JournalInput {
        self.pointer_focus = false;
        let direction = map_input::pad_direction(control);
        if self.on_tabs {
            return match (direction, control) {
                (Some(Direction::Up), _) => self.choose_tab(-1),
                (Some(Direction::Down), _) => self.choose_tab(1),
                (Some(Direction::Right), _) | (_, Control::Gamepad(GamepadButton::South)) => {
                    self.leave_tabs();
                    JournalInput::Used
                }
                (Some(Direction::Left), _) => JournalInput::Used,
                _ => self.remote_button(control, table, now),
            };
        }
        if control == Control::Gamepad(GamepadButton::South)
            && let Some(id) = self
                .focus
                .filter(|id| [ids::NEWER, ids::OLDER].contains(id))
        {
            return self.press_page_button(id);
        }
        let Some(direction) = direction else {
            return self.remote_button(control, table, now);
        };
        match self.section {
            Section::People => return self.move_on_page_buttons(direction),
            // The list follows the thumb, as the game text (the user, 2026-12-22); left goes
            // to the tabs.
            Section::Hints => {
                return match direction {
                    Direction::Up => self.scroll(SCROLL_STEP),
                    Direction::Down => self.scroll(-SCROLL_STEP),
                    Direction::Left => {
                        self.focus_open_tab();
                        JournalInput::Used
                    }
                    Direction::Right => JournalInput::Used,
                };
            }
            Section::Map => {}
        }
        if matches!(direction, Direction::Up | Direction::Left) && self.leaves_at(direction) {
            self.focus_open_tab();
            return JournalInput::Used;
        }
        self.pad_down(control, table, now)
    }

    /// A button of a Siri Remote that is not a direction. "Read in People" opens another
    /// section: the focus goes to its tab.
    fn remote_button(
        &mut self,
        control: Control,
        table: &BindingTable,
        now: Duration,
    ) -> JournalInput {
        let section = self.section;
        let used = self.pad_down(control, table, now);
        if self.section != section {
            self.focus_open_tab();
        }
        used
    }

    /// Siri Remote (J2): the focus is on the tabs.
    #[must_use]
    pub const fn on_tabs(&self) -> bool {
        self.on_tabs
    }

    /// Siri Remote: the focus goes to the tab of the open section. The journal opens so,
    /// because on tvOS a screen always shows its focus (the user, 2026-12-30).
    pub fn focus_open_tab(&mut self) {
        self.on_tabs = true;
        self.focus = Some(tab_id(self.section));
    }

    /// Siri Remote: the focus goes from the tabs to the page. In People it goes to the first
    /// page button. It stays on the tab when nothing on the page takes it.
    fn leave_tabs(&mut self) {
        let button = self.page_buttons().first().copied();
        if button.is_some() || self.body().is_some_and(|body| body.takes_focus()) {
            self.on_tabs = false;
            self.focus = button;
        }
    }

    /// The page buttons of People that turn a page now, from left to right.
    #[must_use]
    pub fn page_buttons(&self) -> Vec<WidgetId> {
        if self.section != Section::People {
            return Vec::new();
        }
        let last = self.page_count.saturating_sub(1);
        let older = match self.form {
            Form::Book => self.page + 1 < last,
            Form::Page => self.page < last,
        };
        [(ids::NEWER, self.page > 0), (ids::OLDER, older)]
            .into_iter()
            .filter_map(|(id, enabled)| enabled.then_some(id))
            .collect()
    }

    /// Siri Remote in People: a move in `direction` over the page buttons. Up, or left from
    /// the left button, goes to the tabs; right or down from no button goes to the left one.
    fn move_on_page_buttons(&mut self, direction: Direction) -> JournalInput {
        let buttons = self.page_buttons();
        let at = self
            .focus
            .and_then(|focus| buttons.iter().position(|&id| id == focus));
        match (direction, at) {
            (Direction::Up, _) | (Direction::Left, None | Some(0)) => self.focus_open_tab(),
            (Direction::Left, Some(index)) => self.focus = Some(buttons[index - 1]),
            (Direction::Right | Direction::Down, None) => self.focus = buttons.first().copied(),
            (Direction::Right, Some(index)) => {
                if let Some(&next) = buttons.get(index + 1) {
                    self.focus = Some(next);
                }
            }
            (Direction::Down, Some(_)) => {}
        }
        JournalInput::Used
    }

    /// The press on the page button `id`: the page turns, and when `id` turns no page
    /// any more, the focus goes to the other button.
    fn press_page_button(&mut self, id: WidgetId) -> JournalInput {
        let used = self.activate(id);
        let buttons = self.page_buttons();
        if !buttons.contains(&id) {
            self.focus = buttons.first().copied();
        }
        used
    }

    /// The Map sheet (People and Hints have their own moves in [`Self::remote_pad_down`]).
    fn leaves_at(&mut self, direction: Direction) -> bool {
        self.body().is_none_or(|body| body.leaves_at(direction))
    }

    /// Shows `section` with the focus on its tab, as a move of the focus on the tabs does:
    /// for the warm-up of the sections of an open journal.
    pub fn preview_section(&mut self, section: Section) {
        let _ = self.set_section(section);
        self.focus_open_tab();
    }

    fn choose_tab(&mut self, delta: i32) -> JournalInput {
        let used = self.set_section(self.section.step(delta));
        self.focus = Some(tab_id(self.section));
        used
    }

    /// A gamepad control went up at `now`.
    pub fn pad_up(&mut self, control: Control, now: Duration) -> JournalInput {
        let used = self
            .body()
            .map_or(JournalInput::Unused, |body| body.pad_up(control, now));
        self.take_body(used)
    }

    /// The time of a frame (the repeat of a held gamepad direction in a body).
    pub fn tick(&mut self, now: Duration) -> JournalInput {
        let used = self
            .body()
            .map_or(JournalInput::Unused, |body| body.tick(now));
        self.take_body(used)
    }

    /// A mouse move to `point` (device px).
    pub fn pointer_move(&mut self, point: PointF) -> JournalInput {
        let used = self
            .body()
            .map_or(JournalInput::Unused, |body| body.pointer_move(point));
        self.take_body(used)
    }

    /// A click (or a tap) on the hit region `id`.
    pub fn click(&mut self, id: WidgetId) -> JournalInput {
        self.pointer_focus = true;
        self.activate(id)
    }

    /// Enter, Space or the accessibility layer on `id`, or a click.
    fn activate(&mut self, id: WidgetId) -> JournalInput {
        if let Some(section) = tab_of(id) {
            self.focus = Some(id);
            return self.set_section(section);
        }
        match id {
            ids::CLOSE => JournalInput::Close,
            ids::NEWER => self.turn_page(-1),
            ids::OLDER => self.turn_page(1),
            _ => {
                let used = self
                    .body()
                    .map_or(JournalInput::Unused, |body| body.click(id));
                self.take_body(used)
            }
        }
    }

    /// A wheel turn at `point` (device px).
    pub fn wheel(&mut self, point: PointF, dy: f32, unit: WheelUnit) -> JournalInput {
        let used = self
            .body()
            .map_or(JournalInput::Unused, |body| body.wheel(point, dy, unit));
        self.take_body(used)
    }

    /// An action of the accessibility layer.
    pub fn a11y_action(&mut self, action: &A11yAction) -> JournalInput {
        match *action {
            A11yAction::Activate(id) if is_frame_id(id) => self.activate(id),
            A11yAction::Focus(id) if is_frame_id(id) => {
                self.focus = Some(id);
                JournalInput::Used
            }
            _ => {
                let used = self
                    .body()
                    .map_or(JournalInput::Unused, |body| body.a11y_action(action));
                self.take_body(used)
            }
        }
    }

    /// The lines of `view` with their mentions marked: the kept ones while the lines stay.
    fn marked_lines(&mut self, view: &JournalView<'_>) -> Rc<Vec<JournalEntry>> {
        match &self.marked.0 {
            Some((lines, marked)) if lines.as_slice() == view.lines => Rc::clone(marked),
            _ => {
                let marked = Rc::new(marked_lines(view));
                self.marked.0 = Some((view.lines.to_vec(), Rc::clone(&marked)));
                marked
            }
        }
    }

    /// The screen, its hit regions and its accessibility nodes.
    #[must_use]
    pub fn build(&mut self, view: &JournalView<'_>) -> JournalOut {
        let marked = self.marked_lines(view);
        let mentioned: Vec<u16> = marked
            .iter()
            .flat_map(|line| crate::mention::marked(&line.text))
            .filter_map(|(_, mention)| mention.tile)
            .collect();
        let view = &JournalView {
            lines: &marked,
            ..*view
        };
        let length = view.lines.len();
        if self.last_len.is_some_and(|last| last != length) {
            self.page = 0;
        }
        self.last_len = Some(length);
        if let Some(map) = view.map {
            for zone in map.cells.iter().filter_map(|cell| cell.zone) {
                self.terrains
                    .entry(zone)
                    .or_insert_with(|| (view.terrain)(zone));
            }
        }
        let frame = book::Frame::new(view.layout);
        self.form = frame.form;
        let ring = self.focus.filter(|_| !self.pointer_focus);
        let decorations = self.page_decorations();
        let state = book::FrameState {
            section: self.section,
            input: view.input,
            prompts: view.prompts,
            focus: ring,
            decorations: &decorations,
            kept_decor: &self.kept_decor.0,
            focus_look: view.focus_look,
        };
        let mut built = book::begin(&frame, &state, view);

        let ctx = frame.ctx(view);
        let pages = frame.content_rects(self.section);
        let mut body = match self.section {
            Section::People => {
                let people = people::build(&people::PeopleView {
                    journal: view,
                    ctx: &ctx,
                    frame: &frame,
                    page: self.page,
                    pending_zone: self.pending_zone.take(),
                    focus: ring,
                    terrains: &self.terrains,
                });
                self.page = people.page;
                self.page_count = people.page_count;
                people.out
            }
            Section::Hints | Section::Map => {
                let section_view = SectionView {
                    journal: view,
                    ctx: &ctx,
                    form: frame.form,
                    content_form: frame.content_form(),
                    look: &look::Look::of(&frame),
                    prompt_row: frame.prompt_row(self.section),
                    hologram: frame.hologram,
                    pages: &pages,
                    focus: ring,
                    tabs_focused: self.on_tabs,
                    terrains: &self.terrains,
                };
                match self.section {
                    Section::Hints => self.hints.build(&section_view),
                    _ => self.map.build(&section_view),
                }
            }
        };
        let focus_mark = std::mem::take(&mut body.focus_mark);
        let out = book::finish(&frame, &state, view, &mut built, body);
        self.focus_order = out.focus_order;
        if self
            .focus
            .is_some_and(|focus| is_frame_id(focus) && !self.focus_order.contains(&focus))
        {
            self.focus = None;
        }
        JournalOut {
            part: crate::Part {
                id: PART,
                bounds: out.bounds,
                items: out.items,
            },
            chrome: out.chrome,
            hits: out.hits,
            node: out.node,
            focus: if self.on_tabs {
                self.focus
            } else {
                out.focus.or(self.focus)
            },
            tiles: out.tiles.into_iter().chain(mentioned).collect(),
            focus_mark,
        }
    }
}

/// The lines of `view` with their item mentions marked (see [`crate::mention::mark`]): the
/// item placeholder becomes the item of the line, and each item name in capitals its item.
fn marked_lines(view: &JournalView<'_>) -> Vec<JournalEntry> {
    let name_of = |tile| (view.item_name)(tile);
    view.lines
        .iter()
        .map(|line| {
            let placeholder = crate::mention::Mention::new(line.item, name_of);
            JournalEntry {
                text: crate::mention::mark(
                    &line.text,
                    Some(&placeholder),
                    view.mention_named,
                    view.written_names,
                ),
                ..line.clone()
            }
        })
        .collect()
}

/// The section of a digit key 1 to 3 (`DigitN` of `journal.js`).
fn digit(code: KeyCode) -> Option<Section> {
    let index = match code {
        KeyCode::Digit1 => 0,
        KeyCode::Digit2 => 1,
        KeyCode::Digit3 => 2,
        _ => return None,
    };
    Section::ALL.get(index).copied()
}

/// The id belongs to the frame or to People (not to a section body).
fn is_frame_id(id: WidgetId) -> bool {
    (ids::SCREEN.0..ids::HINTS_FIRST).contains(&id.0)
}

/// The accessibility node of the live page numbers.
fn caption_node(caption: &str) -> A11yNode {
    let mut node = A11yNode::new(ids::CAPTION, A11yRole::Status).with_name(caption);
    node.live = Some(A11yLive::Polite);
    node
}
