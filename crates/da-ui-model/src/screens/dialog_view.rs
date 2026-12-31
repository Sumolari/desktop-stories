//! The look of the dialogs: New game, Save this game, Open a game file, the no-journal note,
//! Story complete, Game over, the dialogs of the core, the pause menu and the Items list of
//! the Siri Remote, and the questions before Quit and Replay story. Each one is a [`sheet`]
//! with the
//! texts of [`crate::dialogs::text`]. Port of the builders of the deleted
//! `web/ui/screens/dialogs/dialogs.js` (read it with
//! `git show 43f7f98:web/ui/screens/dialogs/dialogs.js`).
//!
//! Only the top dialog takes input: [`build`] gives the hit regions and the accessibility
//! node, and [`button`] turns the id of a hit or an accessibility action into a
//! [`DialogButton`] for [`crate::dialogs::Dialogs::press`]. Help and About are not here
//! (their own screen code draws them).

use super::sheet::{
    self, Block, Button, Choice, Close, Field, GameButton, Link, ListScroll, Number, NumberGroup,
    PadKey, Sheet, SheetCtx, SheetOut,
};
use crate::a11y::{A11yNode, A11yRole};
use crate::dialogs::{
    DialogButton, DialogId, Dialogs, GameChoice, ShareForm, WORLD_SIZES, game_name, text,
};
use crate::hud::draw::{PAD_SYMBOL, hit};
use crate::hud::inventory::{
    GLOW_ROOM, LIST_BAR_ROOM, ListPlan, item_box, list_clip, named_item, scroll_marks,
};
use crate::hud::{HudItem, Symbol};
use crate::input::gamepad_ids::PadFamily;
use crate::input::prompts::PromptSymbol;
use crate::input::symbols::{KeyCap, gamepad_glyph};
use crate::screens::files::{self, Given};
use crate::screens::sheet::ButtonIcon;
use crate::theme::{ink, size, text as text_color};
use crate::{DrawItem, RectF, Shape, WidgetId};
use da_formats::GameKind;
use da_frontend::Statistics;
use da_input::{Control, GamepadButton};

/// The ids of the dialog controls and nodes. The dialogs use 3000 to 3199. The ids are the
/// same in all dialogs, because only the top dialog has hit regions and nodes.
pub mod widget_id {
    use crate::WidgetId;
    /// Continue: the primary button of each dialog.
    pub const CONTINUE: WidgetId = WidgetId(3000);
    /// Close: Cancel and ✕.
    pub const CLOSE: WidgetId = WidgetId(3001);
    /// The secondary button "New game" of Story complete and Game over.
    pub const NEW_GAME: WidgetId = WidgetId(3002);
    /// The secondary button "Replay story" of Story complete.
    pub const REPLAY_STORY: WidgetId = WidgetId(3003);
    pub const SAVE_LINK: WidgetId = WidgetId(3004);
    pub const OPEN_LINK: WidgetId = WidgetId(3005);
    /// New game: the seed field.
    pub const SEED: WidgetId = WidgetId(3006);
    /// World size `n` (1 to 3) is `WORLD_SIZE_FIRST + n`.
    pub const WORLD_SIZE_FIRST: WidgetId = WidgetId(3010);
    /// New game: the choice of the game.
    pub const GAME_INDY: WidgetId = WidgetId(3014);
    pub const GAME_YODA: WidgetId = WidgetId(3015);
    /// The rows of the pause menu after Resume (Resume is [`CONTINUE`]).
    pub const PAUSE_ITEMS: WidgetId = WidgetId(3020);
    pub const PAUSE_MAP: WidgetId = WidgetId(3021);
    pub const PAUSE_JOURNAL: WidgetId = WidgetId(3022);
    pub const PAUSE_OPTIONS: WidgetId = WidgetId(3023);
    /// The item at index `n` of the Items list is `ITEM_FIRST + n`, for at most
    /// [`super::MAX_LISTED_ITEMS`] items.
    pub const ITEM_FIRST: WidgetId = WidgetId(3030);
    /// The dialog node of the dialog with the index `n` in [`super::DIALOG_ORDER`] is
    /// `DIALOG_FIRST + n`.
    pub const DIALOG_FIRST: WidgetId = WidgetId(3100);
    /// App icon: the icon `n` of `da_app_icon::AppIcon::all`, and the node of the group `n`.
    pub const APP_ICON_FIRST: WidgetId = WidgetId(3120);
    pub const APP_ICON_GROUP_FIRST: WidgetId = WidgetId(3145);
    /// New game: the key of digit `n` of the seed pad is `SEED_DIGIT_FIRST + n`.
    pub const SEED_DIGIT_FIRST: WidgetId = WidgetId(3150);
    /// New game: ⌫ and Done of the seed pad.
    pub const SEED_DELETE: WidgetId = WidgetId(3160);
    pub const SEED_DONE: WidgetId = WidgetId(3161);
    /// New game: the window under the dark layer of the seed field.
    pub const SEED_OUTSIDE: WidgetId = WidgetId(3162);
    /// New game: the node of the seed pad.
    pub const SEED_PAD: WidgetId = WidgetId(3163);
    /// Game files: the node of the row `n`.
    pub const FILE_ROW_FIRST: WidgetId = WidgetId(3170);
    /// The footer buttons of the save picker, and Share files.
    pub const SAVE_DELETE: WidgetId = WidgetId(3180);
    pub const SAVE_EXPORT: WidgetId = WidgetId(3181);
    pub const SAVE_OTHER: WidgetId = WidgetId(3182);
    pub const SAVE_UNUSABLE: WidgetId = WidgetId(3183);
    pub const SHARE_FILES: WidgetId = WidgetId(3184);
    /// The address and the code of Share files (text, not controls).
    pub const SHARE_ADDRESS: WidgetId = WidgetId(3185);
    pub const SHARE_CODE: WidgetId = WidgetId(3186);
    /// The small QR code of Share files, which opens the large one.
    pub const SHARE_QR: WidgetId = WidgetId(3187);
    /// The row `n` of the save picker is `SAVE_ROW_FIRST + n` (at most
    /// `saves::MAX_SAVES + 1` rows).
    pub const SAVE_ROW_FIRST: WidgetId = WidgetId(3200);
}

pub mod icon_choice;
pub mod save_list;
mod seed_pad;
pub mod share;
pub use seed_pad::key_id as seed_key_id;

/// The most items that the Items list shows (the ids up to the dialog nodes).
pub const MAX_LISTED_ITEMS: usize = 70;

/// The rows of the Items list: the named rows of the HUD inventory (CSS px).
const ITEM_ROW_HEIGHT: f32 = 52.0;
const ITEM_ROW_GAP: f32 = 6.0;
/// The slot key of the Items list in its sheet.
const ITEMS_SLOT: u32 = 1;
/// The room under the row in view for the fade of the inventory list (36 px) and the focus
/// ring, and the height of the fade at the top of a list that has scrolled (CSS px).
const ITEMS_FADE_ROOM: f32 = 40.0;
const ITEMS_TOP_FADE: f32 = 24.0;

/// The slot key of the checklist of Game files.
const FILES_SLOT: u32 = 2;

/// The dialogs, for their node ids.
pub const DIALOG_ORDER: [DialogId; 18] = [
    DialogId::NewGame,
    DialogId::SaveGame,
    DialogId::OpenGame,
    DialogId::Help,
    DialogId::About,
    DialogId::StoryComplete,
    DialogId::GameOver,
    DialogId::NoJournal,
    DialogId::GameMessage,
    DialogId::Pause,
    DialogId::Items,
    DialogId::Quit,
    DialogId::Replay,
    DialogId::GameFiles,
    DialogId::ShareFiles,
    DialogId::DeleteSave,
    DialogId::ShareCode,
    DialogId::AppIcon,
];

/// The id of the node of `dialog`.
#[must_use]
pub fn dialog_widget(dialog: DialogId) -> WidgetId {
    let index = DIALOG_ORDER
        .iter()
        .position(|&other| other == dialog)
        .unwrap_or(0);
    WidgetId(widget_id::DIALOG_FIRST.0 + u64::try_from(index).unwrap_or(0))
}

/// The button of the control `id` of the top dialog.
#[must_use]
pub fn button(id: WidgetId) -> Option<DialogButton> {
    use widget_id as w;
    Some(match id {
        w::CONTINUE => DialogButton::Continue,
        w::CLOSE => DialogButton::Close,
        w::NEW_GAME => DialogButton::NewGame,
        w::REPLAY_STORY => DialogButton::ReplayStory,
        w::SAVE_LINK => DialogButton::SaveLink,
        w::OPEN_LINK => DialogButton::OpenLink,
        w::GAME_INDY => DialogButton::Game(GameKind::Indy),
        w::GAME_YODA => DialogButton::Game(GameKind::Yoda),
        w::SEED => DialogButton::Seed,
        w::SEED_OUTSIDE => DialogButton::SeedOutside,
        w::PAUSE_ITEMS => DialogButton::PauseItems,
        w::PAUSE_MAP => DialogButton::PauseMap,
        w::PAUSE_JOURNAL => DialogButton::PauseJournal,
        w::PAUSE_OPTIONS => DialogButton::PauseOptions,
        w::SAVE_DELETE => DialogButton::SaveDelete,
        w::SAVE_EXPORT => DialogButton::SaveExport,
        w::SAVE_OTHER => DialogButton::SaveOtherFile,
        w::SAVE_UNUSABLE => DialogButton::UnusableSaves,
        w::SHARE_FILES => DialogButton::ShareFiles,
        w::SHARE_QR => DialogButton::ShareCode,
        id if let Some(icon) = icon_choice::icon_of(id) => DialogButton::Icon(icon),
        id if let Some(row) = save_list::row_of(id) => DialogButton::SaveRow(row),
        WidgetId(n)
            if (w::ITEM_FIRST.0..w::ITEM_FIRST.0 + MAX_LISTED_ITEMS as u64).contains(&n) =>
        {
            DialogButton::Item(usize::try_from(n - w::ITEM_FIRST.0).ok()?)
        }
        WidgetId(n) if (w::WORLD_SIZE_FIRST.0 + 1..=w::WORLD_SIZE_FIRST.0 + 3).contains(&n) => {
            DialogButton::WorldSize(u16::try_from(n - w::WORLD_SIZE_FIRST.0).ok()?)
        }
        id => DialogButton::SeedKey(seed_pad::key_of(id)?),
    })
}

/// What the dialogs show beyond the state of [`Dialogs`].
#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag turns on one separate part of a dialog"
)]
pub struct DialogExtras {
    pub icon_choice: icon_choice::IconChoice,
    /// The game can save now (`Play::can_save_world`): the Save link of New game is on.
    pub can_save: bool,
    /// The menu keys of the links show (keyboard and mouse input).
    pub menu_keys: bool,
    /// The gamepad (not a Siri Remote) whose buttons of the links show: X saves and Y
    /// opens a game file in New game ([`SAVE_PAD`], [`OPEN_PAD`]).
    pub link_pads: Option<PadFamily>,
    /// The key caps of the Save and Open links: the first keyboard chord of
    /// `UiAction::SaveGame` and `UiAction::OpenGame` (empty: no key).
    pub save_keys: Vec<String>,
    pub open_keys: Vec<String>,
    /// The ✕ of the dialogs with a Continue button shows (mouse and touch input). With the
    /// keyboard and the gamepad, the Continue prompt is enough (answer A55).
    pub close_button: bool,
    /// The pause menu: the player has the map item, so Map is on.
    pub has_map: bool,
    /// The Items list: the inventory items, and the index of the selected one.
    pub items: Vec<HudItem>,
    pub selected: Option<usize>,
    /// The scroll of the Items list in CSS px, after a wheel turn or a drag (answer D4);
    /// `None`: the list shows the focused row, else the selected row.
    pub items_scroll: Option<f32>,
    /// New game: the seed field is in the spotlight (it has the focus of the keyboard, or
    /// its pad shows).
    pub seed_spotlight: bool,
    /// In New game those of the picked game, and at the end of a game those of that game.
    pub statistics: Statistics,
    /// Game files: the files that the game uses.
    pub files: Given,
    /// The save picker: the button that gives a save to the player (`Platform::save_export`),
    /// and Share files.
    pub save_export: Option<SaveExport>,
    pub file_server: bool,
}

/// The button of the save picker that gives a save to the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveExport {
    pub label: &'static str,
    pub icon: ButtonIcon,
}

/// The width of the forms of New game with one column, in CSS px.
const NEW_GAME_COLUMN: f32 = 480.0;
/// The width of New game in two columns, in CSS px.
const NEW_GAME_WIDE: f32 = 960.0;
/// The panel width under which the two columns would be too narrow.
const NEW_GAME_TWO_COLUMNS_MIN: f32 = 760.0;
/// The panel width under which the low form is of no use.
const NEW_GAME_LOW_MIN: f32 = 600.0;

/// The texts of New game that the state of the dialog changes.
#[derive(Default)]
struct NewGameWords {
    picked: NewGameText,
    /// The texts after a pick of the other game. `None`: there is no choice.
    other: Option<NewGameText>,
    /// The label of Start with the name of the picked game.
    named_start: String,
}

#[derive(Default)]
struct NewGameText {
    body: String,
    /// The label of Start.
    start: String,
}

impl NewGameWords {
    fn new(dialogs: &Dialogs) -> Self {
        let stays = NewGameText {
            body: text::new_game_body().to_owned(),
            start: text::start_new_game().to_owned(),
        };
        let Some(choice) = dialogs.game_choice() else {
            return Self {
                picked: stays,
                ..Self::default()
            };
        };
        let other = match choice.in_play {
            GameKind::Indy => GameKind::Yoda,
            GameKind::Yoda => GameKind::Indy,
        };
        let changes = NewGameText {
            body: da_i18n::text_with(
                "dialog-new-game-change",
                &[
                    ("new", game_name(other).into()),
                    ("old", game_name(choice.in_play).into()),
                ],
            ),
            start: start_game(other),
        };
        let (picked, other) = if choice.changes() {
            (changes, stays)
        } else {
            (stays, changes)
        };
        Self {
            picked,
            other: Some(other),
            named_start: start_game(choice.picked),
        }
    }
}

fn start_game(game: GameKind) -> String {
    da_i18n::text_with("dialog-start-game", &[("game", game_name(game).into())])
}

fn game_buttons(choice: GameChoice<'_>) -> [GameButton<'_>; 2] {
    let button = |id, game| GameButton {
        id,
        game,
        name: game_name(game),
        note: if game == choice.in_play {
            text::game_in_play()
        } else {
            choice.last_played
        },
        checked: game == choice.picked,
        has_files: true,
    };
    [
        button(widget_id::GAME_INDY, GameKind::Indy),
        button(widget_id::GAME_YODA, GameKind::Yoda),
    ]
}

/// The forms of New game, from the tallest one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NewGameForm {
    /// One column, with the cards of the games.
    Column,
    /// Two columns, with the cards of the games.
    TwoColumns,
    /// Two columns with no cards, and the sizes in one row.
    LowTwoColumns,
    /// One column, with the switch of the games.
    Switch,
    /// [`Self::Switch`] with no note under the seed.
    ShortSwitch,
    /// The switch beside the title, the sizes beside the seed, and all buttons in one row.
    Low,
}

impl NewGameForm {
    const fn width(self) -> f32 {
        match self {
            Self::Column | Self::Switch | Self::ShortSwitch => NEW_GAME_COLUMN,
            Self::TwoColumns | Self::LowTwoColumns | Self::Low => NEW_GAME_WIDE,
        }
    }

    /// The panel width under which the form is of no use.
    const fn least_width(self) -> f32 {
        match self {
            Self::Column | Self::Switch | Self::ShortSwitch => 0.0,
            Self::TwoColumns | Self::LowTwoColumns => NEW_GAME_TWO_COLUMNS_MIN,
            Self::Low => NEW_GAME_LOW_MIN,
        }
    }
}

/// The parts of New game, which its forms put in place.
struct NewGameParts<'a> {
    games: Option<[GameButton<'a>; 2]>,
    words: &'a NewGameWords,
    /// `None`: there is no room for them.
    statistics: Option<Statistics>,
    sizes: Vec<Choice<'a>>,
    seed: Field<'a>,
    links: Vec<Link<'a>>,
    /// The low form has no room for the long labels of Save and Load.
    short_links: bool,
    /// The low form has no room for the names of the games on Start.
    unnamed: bool,
}

impl<'a> NewGameParts<'a> {
    fn new(dialogs: &'a Dialogs, extras: &DialogExtras, words: &'a NewGameWords) -> Self {
        let choice = dialogs.game_choice();
        Self {
            games: choice.map(game_buttons),
            words,
            statistics: Some(extras.statistics),
            sizes: WORLD_SIZES
                .iter()
                .map(|size| Choice {
                    id: WidgetId(widget_id::WORLD_SIZE_FIRST.0 + u64::from(size.size)),
                    name: size.name(),
                    note: size.note(),
                    checked: size.size == dialogs.world_size(),
                })
                .collect(),
            seed: Field {
                id: widget_id::SEED,
                legend: text::seed(),
                value: dialogs.seed_text(),
                empty: text::seed_empty(),
                note: text::seed_note(),
                cursor: extras.seed_spotlight && dialogs.seed_text().len() < sheet::SEED_SLOTS,
                spotlight: extras.seed_spotlight,
                warning: dialogs.seed_too_large(),
            },
            links: vec![
                Link {
                    id: widget_id::SAVE_LINK,
                    label: text::save_link(),
                    keys: link_keys(extras, &extras.save_keys, SAVE_PAD),
                    disabled: !extras.can_save,
                },
                Link {
                    id: widget_id::OPEN_LINK,
                    label: text::open_link(),
                    keys: link_keys(extras, &extras.open_keys, OPEN_PAD),
                    disabled: false,
                },
            ],
            short_links: false,
            unnamed: false,
        }
    }

    const fn forms(&self) -> &'static [NewGameForm] {
        use NewGameForm::{Column, Low, LowTwoColumns, ShortSwitch, Switch, TwoColumns};
        if self.games.is_some() {
            &[Column, TwoColumns, Switch, ShortSwitch, Low]
        } else {
            &[Column, TwoColumns, LowTwoColumns]
        }
    }

    /// Start and Cancel.
    fn buttons(start: &'a str) -> Vec<Button<'a>> {
        vec![
            Button::primary(widget_id::CONTINUE, start),
            Button::secondary(widget_id::CLOSE, text::cancel()).pad(PadKey::Back),
        ]
    }

    fn blocks(&self, form: NewGameForm, words: &'a NewGameText) -> Vec<Block<'a>> {
        let title = Block::Title {
            text: text::new_game_title(),
            size: 23.0,
            color: text_color::LIGHT,
        };
        let sizes = |row| Block::Choices {
            legend: text::world_size(),
            choices: self.sizes.clone(),
            row,
        };
        let cards = self.games.map(|games| Block::GameCards {
            legend: text::game(),
            games,
        });
        let buttons = Block::Buttons(Self::buttons(&words.start));
        let mut seed = self.seed;
        if form == NewGameForm::ShortSwitch {
            seed.note = "";
        }
        let end = [
            Block::Field(seed),
            buttons,
            Block::Links(self.links.clone()),
        ];
        let body = sheet::text(&words.body);
        let numbers = self.statistics.map(statistics_block);
        match (form, self.games) {
            (NewGameForm::Switch | NewGameForm::ShortSwitch, Some(games)) => {
                let legend = text::game();
                let switch = Block::GameSwitch { legend, games };
                [title, switch, body]
                    .into_iter()
                    .chain(numbers)
                    .chain([sizes(true)])
                    .chain(end)
                    .collect()
            }
            (NewGameForm::Low, Some(games)) => self.low_blocks(games, body, numbers, sizes(true)),
            (NewGameForm::TwoColumns | NewGameForm::LowTwoColumns, _) => {
                let row = cards.is_some() || form == NewGameForm::LowTwoColumns;
                let left = [title, body]
                    .into_iter()
                    .chain(numbers)
                    .chain(cards)
                    .chain([sizes(row)]);
                vec![Block::Columns(left.collect(), end.into())]
            }
            _ => [title, body]
                .into_iter()
                .chain(numbers)
                .chain(cards)
                .chain([sizes(true)])
                .chain(end)
                .collect(),
        }
    }

    /// All buttons of the low form, in one row.
    fn low_buttons(&self, start: &'a str) -> Vec<Button<'a>> {
        let mut buttons = Self::buttons(start);
        buttons.extend(self.links.iter().map(|link| {
            let short = short_link(link.id).filter(|_| self.short_links);
            let label = short.unwrap_or(link.label);
            Button::secondary(link.id, label).disabled(link.disabled)
        }));
        buttons
    }

    /// Whether the buttons of the low form need more than one row with the name of a game.
    fn low_row_is_too_wide(&self, ctx: &SheetCtx<'_>, spec: &Sheet<'_>) -> bool {
        let room = sheet::panel_width(ctx, spec) - 2.0 * spec.padding;
        [GameKind::Indy, GameKind::Yoda].into_iter().any(|game| {
            let start = start_game(game);
            sheet::buttons_width(ctx, spec, &self.low_buttons(&start)) > room
        })
    }

    fn low_blocks(
        &self,
        games: [GameButton<'a>; 2],
        body: Block<'a>,
        numbers: Option<Block<'a>>,
        sizes: Block<'a>,
    ) -> Vec<Block<'a>> {
        let start = if self.unnamed {
            text::start_new_game()
        } else {
            &self.words.named_start
        };
        let buttons = self.low_buttons(start);
        let seed = Field {
            note: "",
            ..self.seed
        };
        let title = Block::TitleSwitch {
            text: text::new_game_title(),
            size: 20.0,
            legend: text::game(),
            games,
        };
        [title, body]
            .into_iter()
            .chain(numbers)
            .chain([
                Block::Columns(vec![sizes], vec![Block::Field(seed)]),
                Block::Buttons(buttons),
            ])
            .collect()
    }
}

/// The blocks of New game in the first of its forms that fits the window with no scroll. A
/// window with no room for the statistics in any form gets a form with no statistics. With
/// no fit, the last form that is not too narrow (its end is cut). One column is wide enough for
/// Start and Cancel in one row. The fit is measured with the menu keys under the links, gamepad
/// glyphs on the buttons (the tallest form of each input) and the texts of both games, so that a
/// change of the input or of the game does not change the form.
fn new_game_blocks<'a>(
    ctx: &SheetCtx<'_>,
    spec: &mut Sheet<'_>,
    parts: &mut NewGameParts<'a>,
) -> Vec<Block<'a>> {
    let glyph =
        |button| gamepad_glyph(Control::Gamepad(button), PadFamily::Xbox).map(PromptSymbol::Pad);
    let tallest = SheetCtx {
        layout: ctx.layout,
        painter: ctx.painter,
        placement: ctx.placement,
        focus: None,
        hover: None,
        continue_prompt: ctx
            .continue_prompt
            .clone()
            .or_else(|| glyph(GamepadButton::South)),
        back_prompt: ctx
            .back_prompt
            .clone()
            .or_else(|| glyph(GamepadButton::East)),
        second_prompt: ctx.second_prompt.clone(),
        focus_look: ctx.focus_look,
        hologram: ctx.hologram,
    };
    let words = parts.words;
    let states = || std::iter::once(&words.picked).chain(&words.other);
    let mut last = (NewGameForm::Column, NEW_GAME_COLUMN);
    let statistics = parts.statistics;
    let forms = parts.forms();
    let tries = [statistics, None]
        .into_iter()
        .flat_map(|statistics| forms.iter().map(move |&form| (statistics, form)));
    for (statistics, form) in tries {
        parts.statistics = statistics;
        spec.width = form.width();
        if form.width() == NEW_GAME_COLUMN {
            // Start and Cancel stay in one row, with the prompts of each input.
            let row = states()
                .map(|words| NewGameParts::buttons(&words.start))
                .map(|buttons| {
                    sheet::buttons_width(ctx, spec, &buttons)
                        .max(sheet::buttons_width(&tallest, spec, &buttons))
                })
                .fold(0.0, f32::max);
            // Rounded up to 8 px: the prompts of the inputs differ by a few px.
            let needed = ((row + 2.0 * spec.padding) / 8.0).ceil() * 8.0;
            spec.width = spec.width.max(needed);
        }
        if sheet::panel_width(ctx, spec) < form.least_width() {
            continue;
        }
        last = (form, spec.width);
        let fits = states().all(|words| {
            let blocks = parts.blocks(form, words);
            let with_keys: Vec<Block<'_>> = blocks.iter().map(with_menu_keys).collect();
            sheet::fits(&tallest, spec, &with_keys)
        });
        if fits {
            break;
        }
    }
    let (form, width) = last;
    spec.width = width;
    if form == NewGameForm::Low {
        parts.short_links = parts.low_row_is_too_wide(ctx, spec);
        parts.unnamed = parts.low_row_is_too_wide(ctx, spec);
    } else {
        let content = sheet::panel_width(ctx, spec) - 2.0 * spec.padding;
        let two_columns = matches!(form, NewGameForm::TwoColumns | NewGameForm::LowTwoColumns);
        let width = if two_columns {
            (content - sheet::COLUMN_GAP) / 2.0
        } else {
            content
        };
        if !sheet::links_fit(ctx, &parts.links, width) {
            for link in &mut parts.links {
                link.label = short_link(link.id).unwrap_or(link.label);
            }
        }
    }
    parts.blocks(form, &words.picked)
}

/// The short name of a link of New game.
fn short_link(id: WidgetId) -> Option<&'static str> {
    match id {
        widget_id::SAVE_LINK => Some(da_i18n::text("options-link-save")),
        widget_id::OPEN_LINK => Some(da_i18n::text("options-link-open")),
        _ => None,
    }
}

/// Makes `spec` wide enough for its row of buttons, so that the two buttons of the end
/// cards stay in one row with labels of the usual size in all languages. The screen width
/// still limits the sheet.
fn widen_for_buttons(ctx: &SheetCtx<'_>, spec: &mut Sheet<'_>, blocks: &[Block<'_>]) {
    for block in blocks {
        if let Block::Buttons(buttons) = block {
            let row = sheet::buttons_width(ctx, spec, buttons);
            // Rounded up to 8 px, as New game.
            let needed = ((row + 2.0 * spec.padding) / 8.0).ceil() * 8.0;
            spec.width = spec.width.max(needed);
        }
    }
}

fn statistics_block(statistics: Statistics) -> Block<'static> {
    let number = |value, name| Number { value, name };
    Block::Numbers([
        NumberGroup {
            legend: text::your_games(),
            numbers: [
                number(statistics.games_won, text::games_won()),
                number(statistics.games_lost, text::games_lost()),
            ],
        },
        NumberGroup {
            legend: text::score(),
            numbers: [
                number(statistics.high_score, text::high_score()),
                number(statistics.last_score, text::last_score()),
            ],
        },
    ])
}

/// The sheet of `dialog`, or `None` for Help and About.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "one arm for each dialog, as dialogs.js"
)]
pub fn build(
    ctx: &SheetCtx<'_>,
    dialogs: &Dialogs,
    dialog: DialogId,
    extras: &DialogExtras,
) -> Option<SheetOut> {
    let mut spec = Sheet::new(dialog_widget(dialog), dialog.label());
    let title = title_block;
    let close = Close {
        id: widget_id::CLOSE,
        label: text::close(),
    };
    let cancel = Button::secondary(widget_id::CLOSE, text::cancel()).pad(PadKey::Back);
    let score = dialogs.score().map(|score| score.to_string());
    let statistics = statistics_block(extras.statistics);
    let new_game_words = if dialog == DialogId::NewGame {
        NewGameWords::new(dialogs)
    } else {
        NewGameWords::default()
    };
    let message = dialogs.message_paragraphs();
    let blocks = match dialog {
        DialogId::NewGame => {
            let mut parts = NewGameParts::new(dialogs, extras, &new_game_words);
            new_game_blocks(ctx, &mut spec, &mut parts)
        }
        DialogId::SaveGame | DialogId::OpenGame => {
            let saving = dialog == DialogId::SaveGame;
            return Some(save_list::picker(ctx, dialogs, extras, &mut spec, saving));
        }
        DialogId::ShareFiles => {
            return Some(if dialogs.share_form() == ShareForm::Link {
                share::link(ctx, dialogs, &mut spec)
            } else {
                share::on_tv(ctx, dialogs, extras, &mut spec)
            });
        }
        DialogId::AppIcon => return Some(icon_choice::dialog(ctx, extras, &mut spec)),
        DialogId::ShareCode => return Some(share::large_code(ctx, dialogs, &mut spec)),
        DialogId::DeleteSave => return Some(save_list::delete_question(ctx, dialogs, &mut spec)),
        DialogId::NoJournal => {
            if extras.close_button {
                spec.close = Some(close);
            }
            vec![
                title(text::no_journal_title()),
                sheet::text(text::no_journal_body()),
                Block::Buttons(vec![Button::primary(
                    widget_id::CONTINUE,
                    text::continue_(),
                )]),
            ]
        }
        DialogId::StoryComplete => {
            spec.gold_border = true;
            spec.centered = true;
            spec.gap = 18.0;
            let mut blocks = vec![
                Block::Kicker(text::story_complete_kicker()),
                Block::Title {
                    text: text::story_complete_title(),
                    size: 28.0,
                    color: text_color::LIGHT,
                },
            ];
            if let Some(score) = &score {
                blocks.push(Block::Score {
                    value: score,
                    note: text::score_note(),
                });
            }
            blocks.push(statistics);
            blocks.push(Block::Buttons(vec![
                Button::primary(widget_id::CONTINUE, text::new_game()),
                Button::secondary(widget_id::REPLAY_STORY, text::replay_story())
                    .grow()
                    .pad(PadKey::Second),
            ]));
            blocks
        }
        DialogId::GameOver => {
            spec.warning = true;
            let mut blocks = vec![
                Block::Title {
                    text: text::game_over_title(),
                    size: 22.0,
                    color: ink::NO_ENTRY,
                },
                sheet::text(text::game_over_body()),
            ];
            blocks.push(statistics);
            blocks.push(Block::Buttons(vec![
                Button::primary(widget_id::CONTINUE, text::replay_story()),
                Button::secondary(widget_id::NEW_GAME, text::new_game())
                    .grow()
                    .pad(PadKey::Second),
            ]));
            blocks
        }
        DialogId::GameMessage => {
            spec.width = 460.0;
            if extras.close_button {
                spec.close = Some(close);
            }
            vec![
                Block::Lines {
                    lines: &message,
                    gap: 2.0,
                },
                Block::Buttons(vec![Button::primary(
                    widget_id::CONTINUE,
                    text::continue_(),
                )]),
            ]
        }
        DialogId::Pause => {
            spec.width = 360.0;
            let row = |id, label, disabled| {
                Block::Buttons(vec![Button::secondary(id, label).grow().disabled(disabled)])
            };
            vec![
                title(text::paused()),
                Block::Buttons(vec![Button::primary(widget_id::CONTINUE, text::resume())]),
                row(widget_id::PAUSE_ITEMS, text::items(), false),
                row(widget_id::PAUSE_MAP, text::map(), !extras.has_map),
                row(widget_id::PAUSE_JOURNAL, text::journal(), false),
                row(widget_id::PAUSE_OPTIONS, text::options(), false),
            ]
        }
        DialogId::Items => {
            spec.width = 420.0;
            if extras.items.is_empty() {
                vec![
                    title(text::items()),
                    sheet::text(text::no_items()),
                    Block::Buttons(vec![Button::primary(
                        widget_id::CLOSE,
                        text::back_to_menu(),
                    )]),
                ]
            } else {
                let rows = extras.items.len().min(MAX_LISTED_ITEMS);
                #[expect(clippy::cast_precision_loss, reason = "at most 70 rows")]
                let list = rows as f32 * ITEM_ROW_HEIGHT + (rows - 1) as f32 * ITEM_ROW_GAP;
                spec.height = Some(2.0 * spec.padding + 23.0 * 1.2 + spec.gap + list);
                vec![title(text::items()), Block::Fill { key: ITEMS_SLOT }]
            }
        }
        DialogId::Quit | DialogId::Replay => {
            let (title_text, body, ok) = if dialog == DialogId::Quit {
                (text::quit_title(), text::quit_body(), text::quit())
            } else {
                (
                    text::replay_title(),
                    text::replay_body(),
                    text::replay_story(),
                )
            };
            vec![
                title(title_text),
                sheet::text(body),
                Block::Buttons(vec![Button::primary(widget_id::CONTINUE, ok), cancel]),
                Block::Links(vec![Link {
                    id: widget_id::SAVE_LINK,
                    label: text::save_link(),
                    keys: link_keys(extras, &extras.save_keys, SAVE_PAD),
                    disabled: !extras.can_save,
                }]),
            ]
        }
        DialogId::GameFiles => vec![
            title(text::game_files()),
            Block::Slot {
                key: FILES_SLOT,
                height: files::CHECKLIST_HEIGHT,
            },
            sheet::text(da_i18n::text("apple-files-optional-note")),
            Block::Buttons(vec![
                Button::primary(widget_id::CONTINUE, text::change_files()),
                Button::secondary(widget_id::CLOSE, text::close()).pad(PadKey::Back),
            ]),
        ],
        DialogId::Help | DialogId::About => return None,
    };
    if matches!(
        dialog,
        DialogId::StoryComplete
            | DialogId::GameOver
            | DialogId::Quit
            | DialogId::Replay
            | DialogId::GameFiles
    ) {
        widen_for_buttons(ctx, &mut spec, &blocks);
    }
    let mut out = sheet::build(ctx, &spec, &blocks);
    if dialog == DialogId::Items {
        items_list(ctx, &mut out, extras, spec.z + 1);
    }
    if dialog == DialogId::GameFiles {
        file_rows(ctx, &mut out, &extras.files);
    }
    if let Some(spotlight) = out.spotlight {
        let draw = ctx.draw();
        let pad = dialogs.seed_pad();
        seed_pad::spotlight(
            &draw,
            &mut out,
            &spotlight,
            pad,
            dialogs.seed_complete(),
            spec.z + 100,
        );
    }
    Some(out)
}

const fn title_block(words: &str) -> Block<'_> {
    Block::Title {
        text: words,
        size: 23.0,
        color: text_color::LIGHT,
    }
}

/// The rows of Game files: the checklist of the files screen.
fn file_rows(ctx: &SheetCtx<'_>, out: &mut SheetOut, given: &Given) {
    if let Some(slot) = out.slot(FILES_SLOT) {
        checklist_in(ctx, out, given, slot);
    }
}

/// The checklist of the game files at the top of `slot` (device px), as wide as `slot`.
fn checklist_in(ctx: &SheetCtx<'_>, out: &mut SheetOut, given: &Given, slot: RectF) {
    let draw = ctx.draw();
    let area = RectF::new(slot.x / draw.s, slot.y / draw.s, slot.width / draw.s, 0.0);
    let (mut items, rows) = files::checklist(&draw, given, area);
    out.items.append(&mut items);
    let nodes = (widget_id::FILE_ROW_FIRST.0..).zip(rows).map(|(id, row)| {
        A11yNode::new(WidgetId(id), A11yRole::Label)
            .with_name(row.name)
            .with_bounds(row.bounds.round_out())
    });
    if let Some(dialog) = out.node.as_mut() {
        // After the title, before the buttons.
        let at = dialog.children.len().min(1);
        dialog.children.splice(at..at, nodes);
    }
}

/// The id of the row of item `index` in the Items list.
fn item_row_id(index: usize) -> WidgetId {
    WidgetId(widget_id::ITEM_FIRST.0 + u64::try_from(index).unwrap_or(u64::MAX))
}

/// The rows of the Items list in its slot: the look of the named rows of the HUD inventory
/// (picture, name in the item font, gold selection), clipped to the slot, with the fade and
/// the scroll bar of the inventory when the list is taller than the slot. The scroll keeps the
/// focused row (else the selected row) in view.
/// The fade and scroll bar of the list of `plan`, and the bar place for a press.
pub(super) fn sheet_bar(out: &mut SheetOut, draw: &crate::hud::draw::Ctx<'_>, plan: &ListPlan) {
    let bar = scroll_marks(&mut out.items, draw, plan, out.panel);
    if let Some(list) = &mut out.list {
        list.bar = bar;
    }
}

fn items_list(ctx: &SheetCtx<'_>, out: &mut SheetOut, extras: &DialogExtras, z: i32) {
    let Some(slot) = out.slot(ITEMS_SLOT) else {
        return;
    };
    let draw = ctx.draw();
    let count = extras.items.len().min(MAX_LISTED_ITEMS);
    let row_h = draw.px(ITEM_ROW_HEIGHT);
    let gap = draw.px(ITEM_ROW_GAP);
    let width = slot.width - draw.px(LIST_BAR_ROOM);
    #[expect(clippy::cast_precision_loss, reason = "at most 70 rows")]
    let content = count as f32 * row_h + count.saturating_sub(1) as f32 * gap;
    let max_scroll = (content - slot.height).max(0.0);
    let focused = ctx
        .focus
        .and_then(|id| (0..count).find(|&index| item_row_id(index) == id));
    let shown = focused
        .or(extras.selected)
        .unwrap_or(0)
        .min(count.saturating_sub(1));
    #[expect(clippy::cast_precision_loss, reason = "at most 70 rows")]
    let shown_bottom = shown as f32 * (row_h + gap) + row_h + draw.px(ITEMS_FADE_ROOM);
    let scroll = extras.items_scroll.map_or_else(
        || (shown_bottom - slot.height).clamp(0.0, max_scroll),
        |css| draw.px(css).clamp(0.0, max_scroll),
    );
    let px = draw.px(1.0);
    out.list = Some(ListScroll {
        view: slot,
        offset: scroll / px,
        max: max_scroll / px,
        px,
        bar: None,
    });
    #[expect(clippy::cast_precision_loss, reason = "at most 70 rows")]
    let rows: Vec<RectF> = (0..count)
        .map(|index| {
            RectF::new(
                slot.x,
                slot.y + index as f32 * (row_h + gap) - scroll,
                width,
                row_h,
            )
        })
        .collect();
    let room = match (ctx.focus_look, rows.first()) {
        (Some(_), Some(&row)) => crate::focus_look::room(row, px),
        _ => draw.px(GLOW_ROOM),
    };
    let clip = list_clip(slot, scroll, max_scroll, false, room);
    out.items.push(DrawItem::PushClip(Shape::Rect(clip)));
    let mut children = Vec::with_capacity(count);
    for (index, (item, &row)) in extras.items.iter().zip(&rows).enumerate() {
        let id = item_row_id(index);
        let selected = extras.selected == Some(index);
        let visible = row.y + row.height > slot.y && row.y < slot.y + slot.height;
        if visible {
            let start = out.items.len();
            item_box(&mut out.items, &draw, row, selected, false);
            named_item(&mut out.items, &draw, item, row, None, false);
            if focused == Some(index) {
                let radius = draw.px(size::RADIUS_ROW);
                crate::focus_look::mark(&mut out.items, start, row, radius, ctx.focus_look, px);
            } else if ctx.hover == Some(id) {
                let radius = draw.px(size::RADIUS_ROW);
                out.items.extend(crate::focus_look::hover(row, radius, px));
            }
            let top = row.y.max(slot.y);
            let bottom = (row.y + row.height).min(slot.y + slot.height);
            let place = RectF::new(row.x, top, row.width, bottom - top);
            out.hits.push(hit(id, place, z, u32::try_from(index).ok()));
        }
        out.focus_order.push(id);
        let mut node = A11yNode::new(id, A11yRole::Button)
            .with_name(&item.name)
            .with_bounds(row.round_out());
        node.focusable = true;
        node.toggled = Some(selected);
        children.push(node);
    }
    out.items.push(DrawItem::PopClip);
    let plan = ListPlan {
        view: slot,
        items: rows,
        scroll,
        max_scroll,
        content,
        row: false,
    };
    sheet_bar(out, &draw, &plan);
    if scroll > 0.0 {
        out.items.push(sheet::edge_fade(
            RectF::new(slot.x, slot.y, width, draw.px(ITEMS_TOP_FADE)),
            true,
        ));
    }
    if out.primary.is_none() && count > 0 {
        out.primary = Some(item_row_id(extras.selected.unwrap_or(0).min(count - 1)));
    }
    if let Some(dialog) = out.node.as_mut() {
        dialog.children.extend(children);
    }
}

/// Ctrl and `letter` as key caps, when the menu keys show.
/// `block` with a key cap after each link that has none (the widest form of the links).
fn with_menu_keys<'a>(block: &Block<'a>) -> Block<'a> {
    match block {
        Block::Links(links) => Block::Links(
            links
                .iter()
                .map(|link| Link {
                    keys: if link.keys.is_empty() {
                        vec![Symbol::KeyCap(KeyCap::of("⌃"))]
                    } else {
                        link.keys.clone()
                    },
                    ..link.clone()
                })
                .collect(),
        ),
        Block::Columns(left, right) => Block::Columns(
            left.iter().map(with_menu_keys).collect(),
            right.iter().map(with_menu_keys).collect(),
        ),
        other => other.clone(),
    }
}

/// The gamepad button of the Save link of New game.
pub const SAVE_PAD: GamepadButton = GamepadButton::West;
/// The gamepad button of the Open link of New game.
pub const OPEN_PAD: GamepadButton = GamepadButton::North;

/// The keys of a link: the key caps `caps` when the menu keys show, or the glyph of the
/// gamepad button `pad`.
fn link_keys(extras: &DialogExtras, caps: &[String], pad: GamepadButton) -> Vec<Symbol> {
    if extras.menu_keys {
        return caps
            .iter()
            .map(|cap| Symbol::KeyCap(KeyCap::of(cap)))
            .collect();
    }
    extras
        .link_pads
        .and_then(|family| gamepad_glyph(Control::Gamepad(pad), family))
        .map(|glyph| Symbol::Pad {
            glyph,
            size: PAD_SYMBOL,
        })
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{DIALOG_ORDER, button, dialog_widget, widget_id};
    use crate::dialogs::DialogButton;

    #[test]
    fn control_ids_give_their_buttons() {
        assert_eq!(button(widget_id::CONTINUE), Some(DialogButton::Continue));
        assert_eq!(button(widget_id::CLOSE), Some(DialogButton::Close));
        assert_eq!(
            button(crate::WidgetId(widget_id::WORLD_SIZE_FIRST.0 + 3)),
            Some(DialogButton::WorldSize(3))
        );
        assert_eq!(button(widget_id::WORLD_SIZE_FIRST), None);
        assert_eq!(button(widget_id::DIALOG_FIRST), None);
        assert_eq!(button(widget_id::PAUSE_MAP), Some(DialogButton::PauseMap));
        assert_eq!(
            button(crate::WidgetId(widget_id::ITEM_FIRST.0 + 4)),
            Some(DialogButton::Item(4))
        );
        assert!(
            widget_id::ITEM_FIRST.0 + super::MAX_LISTED_ITEMS as u64 <= widget_id::DIALOG_FIRST.0
        );
    }

    #[test]
    fn each_dialog_has_its_own_node_id() {
        let mut ids: Vec<_> = DIALOG_ORDER.iter().map(|&d| dialog_widget(d)).collect();
        ids.dedup();
        assert_eq!(ids.len(), DIALOG_ORDER.len());
    }
}
