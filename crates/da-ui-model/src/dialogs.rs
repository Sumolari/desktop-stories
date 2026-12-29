//! The dialogs and pages of the new UI: New game, Save this game, Open a game file, the
//! no-journal note (answer 39), Story complete, Game over, the dialogs of the core
//! (`Hud::dialog`), Help (answer 19), About (answer 23), and the pause menu and the Items
//! list of the Siri Remote (decisions/input-siri-remote.md, layout A), and the questions
//! before Quit and Replay story. Each one is a screen of the
//! [`ScreenStack`], so the game pauses while it shows.
//!
//! Continue (E, Enter, gamepad A) is OK; Close (Q, Esc, gamepad B) is cancel (answers 8,
//! 9). The dialogs take the gamepad themselves (rule R1): see
//! [`dialog_answer_for_chord`].
//!
//! Port of `web/ui/screens/dialogs/model.js` and of the state parts of `dialogs.js` and
//! `pages.js` (commit `43f7f98`).

use std::sync::Arc;
use std::time::Duration;

use da_engine::GameEnd;
use da_formats::GameKind;
use da_formats::help::{Help as HelpFile, Span, Topic};
use da_frontend::{BindingTable, Chord, Play, UiAction};
use da_input::KeyCode;

use crate::hit::FocusDirection;
use crate::layout::OptionsPopup;
use crate::saves::Saves;
use crate::screens::{ScreenCore, ScreenId, ScreenKey, ScreenStack};

/// The dialogs and pages. Options links to the first five.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DialogId {
    NewGame,
    SaveGame,
    OpenGame,
    Help,
    About,
    StoryComplete,
    GameOver,
    NoJournal,
    /// A dialog of the core (`Hud::dialog`).
    GameMessage,
    /// The pause menu of the Siri Remote: Resume, Items, Map, Journal, Options.
    Pause,
    /// The item list of the pause menu: a press selects the item and goes back to the game.
    Items,
    /// The question before Quit ([`DialogEffect::Quit`]).
    Quit,
    /// The question before Replay story during a game.
    Replay,
    /// The files that the game uses, and the button that changes them
    /// ([`DialogEffect::ChangeFiles`]).
    GameFiles,
    /// The address, the QR code and the code of the file server of the app (tvOS): other
    /// devices download, add and delete saves and game files while it shows.
    ShareFiles,
    /// The question before the picker deletes the selected save, with that save
    /// ([`DialogEffect::DeleteSave`]).
    DeleteSave,
    /// The QR code of Share files, as large as the window lets it.
    ShareCode,
}

impl DialogId {
    /// The name for the accessibility tree (the `aria-label` of the JS UI).
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::NewGame => text::new_game(),
            Self::SaveGame => text::save_title(),
            Self::OpenGame => text::open_title(),
            Self::Help => text::help(),
            Self::About => text::about(),
            Self::StoryComplete => text::story_complete_kicker(),
            Self::GameOver => text::game_over(),
            Self::NoJournal => text::no_journal_title(),
            Self::GameMessage => text::game_message(),
            Self::Pause => text::paused(),
            Self::Items => text::items(),
            Self::Quit => text::quit_title(),
            Self::Replay => text::replay_title(),
            Self::GameFiles => text::game_files(),
            Self::ShareFiles => da_i18n::text("share-files-title"),
            Self::DeleteSave => da_i18n::text("saves-delete-title"),
            Self::ShareCode => da_i18n::text("share-code-title"),
        }
    }

    const fn screen(self) -> ScreenId {
        ScreenId::Dialog(self)
    }
}

/// The texts of the dialogs in the language of the UI (see `da_i18n`).
pub mod text {
    macro_rules! texts {
        ($($name:ident = $id:literal,)*) => {
            $(
                #[must_use]
                pub fn $name() -> &'static str {
                    da_i18n::text($id)
                }
            )*
        };
    }

    texts! {
        new_game_title = "dialog-new-game-title",
        new_game_body = "dialog-new-game-body",
        world_size = "dialog-world-size",
        seed = "dialog-seed",
        seed_note = "dialog-seed-note",
        seed_empty = "dialog-seed-empty",
        start_new_game = "dialog-start-new-game",
        game = "dialog-game",
        game_indy = "apple-files-game-indy",
        game_yoda = "apple-files-game-yoda",
        game_in_play = "dialog-game-in-play",
        cancel = "dialog-cancel",
        close = "dialog-close",
        save_link = "dialog-save-link",
        open_link = "dialog-open-link",
        save_title = "dialog-save-title",
        save = "dialog-save",
        cannot_save = "dialog-cannot-save",
        open_title = "dialog-open-title",
        no_journal_title = "dialog-no-journal-title",
        no_journal_body = "dialog-no-journal-body",
        continue_ = "dialog-continue",
        story_complete_kicker = "dialog-story-complete-kicker",
        story_complete_title = "dialog-story-complete-title",
        score_note = "dialog-score-note",
        new_game = "dialog-new-game",
        replay_story = "dialog-replay-story",
        game_over = "dialog-game-over",
        game_over_title = "dialog-game-over-title",
        game_over_body = "dialog-game-over-body",
        help = "dialog-help",
        about = "dialog-about",
        game_message = "dialog-game-message",
        paused = "dialog-paused",
        resume = "dialog-resume",
        items = "dialog-items",
        map = "dialog-map",
        journal = "dialog-journal",
        options = "dialog-options",
        no_items = "dialog-no-items",
        back_to_menu = "dialog-back-to-menu",
        quit_title = "dialog-quit-title",
        quit_body = "dialog-quit-body",
        quit = "dialog-quit",
        replay_title = "dialog-replay-title",
        replay_body = "dialog-replay-body",
        game_files = "dialog-game-files",
        change_files = "dialog-change-files",
    }
}

/// The name of `game` in the UI.
#[must_use]
pub fn game_name(game: GameKind) -> &'static str {
    match game {
        GameKind::Indy => text::game_indy(),
        GameKind::Yoda => text::game_yoda(),
    }
}

/// The choice of the game in New game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameChoice<'a> {
    pub in_play: GameKind,
    pub picked: GameKind,
    /// The note of the game that is not in play: when the player played it last. Empty: never.
    pub last_played: &'a str,
}

impl GameChoice<'_> {
    /// The player picked the game that is not in play.
    #[must_use]
    pub fn changes(self) -> bool {
        self.picked != self.in_play
    }
}

/// One world size of the New game dialog; the core takes 1 (smallest) to 3 (largest).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldSize {
    pub size: u16,
    name_id: &'static str,
    note_id: &'static str,
}

impl WorldSize {
    #[must_use]
    pub fn name(&self) -> &'static str {
        da_i18n::text(self.name_id)
    }

    #[must_use]
    pub fn note(&self) -> &'static str {
        da_i18n::text(self.note_id)
    }
}

pub const WORLD_SIZES: [WorldSize; 3] = [
    WorldSize {
        size: 1,
        name_id: "world-size-small",
        note_id: "world-size-small-note",
    },
    WorldSize {
        size: 2,
        name_id: "world-size-middle",
        note_id: "world-size-middle-note",
    },
    WorldSize {
        size: 3,
        name_id: "world-size-large",
        note_id: "world-size-large-note",
    },
];

/// The world size to show as chosen: the profile can hold a size out of 1 to 3, and 0
/// shows the default.
#[must_use]
pub fn shown_world_size(size: u16) -> u16 {
    if size == 0 { 2 } else { size.min(3) }
}

/// The most digits of the seed field of New game (`i32::MAX` has 10).
pub const SEED_DIGITS: usize = 10;

/// The largest seed that New game makes: 9 digits, easy to read and to type.
const LARGEST_RANDOM_SEED: u64 = 999_999_999;

/// A seed for New game from the clock of the host and a count (`SplitMix64`), from 1 to
/// [`LARGEST_RANDOM_SEED`].
fn random_seed(time: Duration, count: u64) -> u64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the low 64 bits of the nanoseconds are enough"
    )]
    let nanos = time.as_nanos() as u64;
    let mut z = (nanos ^ count.rotate_left(32)).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    1 + z % LARGEST_RANDOM_SEED
}

/// The random seeds that [`Dialogs::prefill_seed`] tries before it keeps one that makes
/// no world of its own (the generator then moves to a later seed).
const PREFILL_TRIES: u64 = 64;

/// The digit of a digit key of the top row or of the number pad.
const fn key_digit(code: KeyCode) -> Option<char> {
    Some(match code {
        KeyCode::Digit0 | KeyCode::Numpad0 => '0',
        KeyCode::Digit1 | KeyCode::Numpad1 => '1',
        KeyCode::Digit2 | KeyCode::Numpad2 => '2',
        KeyCode::Digit3 | KeyCode::Numpad3 => '3',
        KeyCode::Digit4 | KeyCode::Numpad4 => '4',
        KeyCode::Digit5 | KeyCode::Numpad5 => '5',
        KeyCode::Digit6 | KeyCode::Numpad6 => '6',
        KeyCode::Digit7 | KeyCode::Numpad7 => '7',
        KeyCode::Digit8 | KeyCode::Numpad8 => '8',
        KeyCode::Digit9 | KeyCode::Numpad9 => '9',
        _ => return None,
    })
}

/// The last line of a dialog of the core gives its keys. The UI shows its own prompts.
fn is_key_line(line: &str) -> bool {
    [da_frontend::INFORMATION_KEYS, da_frontend::QUESTION_KEYS].contains(&line)
}

/// The lines of a dialog of the core without its line of keys.
#[must_use]
pub fn message_lines(lines: &[String]) -> Vec<String> {
    let mut list = lines.to_vec();
    if list.last().is_some_and(|line| is_key_line(line)) {
        list.pop();
    }
    list
}

/// The longest line of a dialog of the core (`DIALOG_LINE_LENGTH` in `da-frontend`).
const CORE_LINE_LENGTH: usize = 44;

/// The paragraphs of a dialog of the core: the lines that the core wrapped at
/// [`CORE_LINE_LENGTH`] join again, so that the text wraps to the width of the dialog. A
/// line that the core did not wrap (the next word fits on it) ends its paragraph.
#[must_use]
pub fn message_paragraphs(lines: &[String]) -> Vec<String> {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut previous = String::new();
    for line in message_lines(lines) {
        let first_word = line.split_whitespace().next().unwrap_or("");
        let wrapped = !previous.trim().is_empty()
            && !first_word.is_empty()
            && previous.chars().count() + 1 + first_word.chars().count() > CORE_LINE_LENGTH;
        match paragraphs.last_mut() {
            Some(last) if wrapped => {
                last.push(' ');
                last.push_str(line.trim());
            }
            _ => paragraphs.push(line.clone()),
        }
        previous = line;
    }
    paragraphs
}

/// The end screen for the end of a game.
#[must_use]
pub const fn end_screen(ended: Option<GameEnd>) -> Option<DialogId> {
    match ended {
        Some(GameEnd::Won) => Some(DialogId::StoryComplete),
        Some(GameEnd::Lost) => Some(DialogId::GameOver),
        None => None,
    }
}

/// The parts of the state of the game that the dialogs follow.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameView {
    /// The lines of the open dialog of the core (`Hud::dialog`); empty when none is open.
    pub dialog: Vec<String>,
    /// A text of the game shows (`Hud::text`).
    pub text_open: bool,
    pub ended: Option<GameEnd>,
    pub score: Option<u16>,
}

/// Tells once for each end of a game which end screen to open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EndWatch {
    told: bool,
    score: Option<u16>,
}

impl EndWatch {
    /// The end screen on the first update where the game ended and no text or dialog of
    /// the game shows; else `None`. A new game (no end) makes it ready for the next end.
    pub fn update(&mut self, view: &GameView) -> Option<DialogId> {
        let Some(screen) = end_screen(view.ended) else {
            self.told = false;
            self.score = None;
            return None;
        };
        if view.score.is_some() {
            self.score = view.score;
        }
        if self.told || view.text_open || !view.dialog.is_empty() {
            return None;
        }
        self.told = true;
        Some(screen)
    }

    /// The last score that the game showed after its end.
    #[must_use]
    pub const fn score(&self) -> Option<u16> {
        self.score
    }
}

/// A part of a help paragraph, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpPart {
    Text(String),
    /// A jump to a topic, or with `popup`, a note over the page. `topic` is `None` when
    /// the help file has no topic for it: it shows as plain text.
    Link {
        text: String,
        topic: Option<usize>,
        popup: bool,
    },
    Picture(u16),
    LineBreak,
}

impl HelpPart {
    fn is_blank(&self) -> bool {
        match self {
            Self::Text(text) => text.trim().is_empty(),
            Self::LineBreak => true,
            Self::Link { .. } | Self::Picture(_) => false,
        }
    }
}

/// The paragraphs of a help topic: tabs become a space, the text parts next to each other
/// join, empty paragraphs go away, and a first paragraph that only repeats the title goes
/// away (the page shows the title already).
#[must_use]
pub fn help_paragraphs(topic: Option<&Topic>) -> Vec<Vec<HelpPart>> {
    let Some(topic) = topic else {
        return Vec::new();
    };
    let mut result: Vec<Vec<HelpPart>> = Vec::new();
    for spans in &topic.paragraphs {
        let mut parts: Vec<HelpPart> = Vec::new();
        for span in spans {
            let text = match span {
                Span::Text(text) => text.as_str(),
                Span::Tab => " ",
                Span::Link { text, topic, popup } => {
                    parts.push(HelpPart::Link {
                        text: text.clone(),
                        topic: *topic,
                        popup: *popup,
                    });
                    continue;
                }
                Span::Picture(number) => {
                    parts.push(HelpPart::Picture(*number));
                    continue;
                }
                Span::LineBreak => {
                    parts.push(HelpPart::LineBreak);
                    continue;
                }
            };
            match parts.last_mut() {
                Some(HelpPart::Text(last)) => last.push_str(text),
                _ => parts.push(HelpPart::Text(text.to_owned())),
            }
        }
        if !parts.iter().all(HelpPart::is_blank) {
            result.push(parts);
        }
    }
    let title = topic.title.trim();
    let repeats_title = matches!(
        result.first().map(Vec::as_slice),
        Some([HelpPart::Text(text)]) if !title.is_empty() && text.trim() == title
    );
    if repeats_title {
        result.remove(0);
    }
    result
}

/// The moves in the help: a link goes to a topic (Back comes back), and the previous and
/// next topics of the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HelpNavigation {
    topic: usize,
    history: Vec<usize>,
    count: usize,
}

impl HelpNavigation {
    /// The navigation in a file with `count` topics; it shows topic 0, the contents.
    #[must_use]
    pub const fn new(count: usize) -> Self {
        Self {
            topic: 0,
            history: Vec::new(),
            count,
        }
    }

    /// The topic that shows.
    #[must_use]
    pub const fn topic(&self) -> usize {
        self.topic
    }

    #[must_use]
    pub const fn count(&self) -> usize {
        self.count
    }

    #[must_use]
    pub fn can_back(&self) -> bool {
        !self.history.is_empty()
    }

    /// Goes to the topic `index`. False, and no move, for the topic that shows or a topic
    /// that is not in the file.
    pub fn go(&mut self, index: usize) -> bool {
        if index >= self.count || index == self.topic {
            return false;
        }
        self.history.push(self.topic);
        self.topic = index;
        true
    }

    pub fn back(&mut self) -> bool {
        let Some(topic) = self.history.pop() else {
            return false;
        };
        self.topic = topic;
        true
    }

    /// Goes to the previous (`-1`) or the next (`1`) topic of the file.
    pub fn step(&mut self, delta: isize) -> bool {
        self.topic
            .checked_add_signed(delta)
            .is_some_and(|index| self.go(index))
    }

    pub fn reset(&mut self) {
        self.topic = 0;
        self.history.clear();
    }
}

/// What a Continue or Close press does in a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAnswer {
    /// Continue: OK.
    Ok,
    /// Close: cancel.
    Close,
}

/// An input that a dialog can take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogInput {
    /// A key down, by its code.
    Key(KeyCode),
    /// An action of a control, for example from a gamepad.
    Action(UiAction),
}

/// What an input does in a dialog: Continue is [`UiAction::Interact`] or E, Enter and
/// Num Enter; Close is [`UiAction::CloseDialog`] or Esc and Q.
#[must_use]
pub const fn dialog_key(input: DialogInput) -> Option<DialogAnswer> {
    match input {
        DialogInput::Action(UiAction::Interact)
        | DialogInput::Key(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::KeyE) => {
            Some(DialogAnswer::Ok)
        }
        DialogInput::Action(UiAction::CloseDialog)
        | DialogInput::Key(KeyCode::Escape | KeyCode::KeyQ) => Some(DialogAnswer::Close),
        DialogInput::Key(_) | DialogInput::Action(_) => None,
    }
}

/// What a press of a gamepad control (or of any chord) does in a dialog, through the
/// actions that the player gave to it (rule R1): gamepad A is Continue and gamepad B is
/// Close with the default bindings. Continue wins when the chord has both actions.
#[must_use]
pub fn dialog_answer_for_chord(table: &BindingTable, chord: Chord) -> Option<DialogAnswer> {
    let answers: Vec<DialogAnswer> = table
        .actions(chord)
        .filter_map(|action| dialog_key(DialogInput::Action(action)))
        .collect();
    if answers.contains(&DialogAnswer::Ok) {
        Some(DialogAnswer::Ok)
    } else {
        answers.first().copied()
    }
}

/// The notices with the line ends of the license files removed inside a paragraph, so
/// that the text wraps to the width of the page. A line that starts with a space, a list
/// mark or a number with a point stays on its own line, as a rule line (only `-` or `=`)
/// and the line after it.
#[must_use]
pub fn reflow_notices(text: &str) -> String {
    let rule = |line: &str| {
        let line = line.trim();
        line.len() >= 3 && line.chars().all(|letter| matches!(letter, '-' | '='))
    };
    let own_line = |line: &str| {
        let numbered = line
            .find(|letter: char| !letter.is_ascii_digit())
            .filter(|&end| end > 0)
            .is_some_and(|end| {
                let mut rest = line[end..].chars();
                rest.next() == Some('.') && rest.next().is_some_and(char::is_whitespace)
            });
        let mut letters = line.chars();
        let first = letters.next();
        let marked = matches!(first, Some('*' | '•' | '-'))
            && letters.next().is_some_and(char::is_whitespace);
        line.trim().is_empty()
            || first.is_some_and(char::is_whitespace)
            || marked
            || numbered
            || rule(line)
    };
    let mut result: Vec<String> = Vec::new();
    for line in text.split('\n') {
        match result.last_mut() {
            Some(last) if !last.trim().is_empty() && !rule(last) && !own_line(line) => {
                let joined = format!("{} {}", last.trim_end(), line.trim());
                *last = joined;
            }
            _ => result.push(line.to_owned()),
        }
    }
    result.join("\n")
}

/// The About text of the notices: [`da_frontend::notices`] holds the font notices too, so
/// About shows only these notices, each one time.
#[must_use]
pub fn about_notices() -> String {
    reflow_notices(&da_frontend::notices())
}

/// Where a dialog shows: from the bottom (a sheet) or near the top (a popup), as the
/// Options popup of the layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogPlacement {
    Sheet,
    Popup,
}

/// The placement of the dialogs for the layout now (`None` before the first layout).
#[must_use]
pub fn dialog_placement(options_popup: Option<OptionsPopup>) -> DialogPlacement {
    match options_popup {
        Some(OptionsPopup::Sheet) => DialogPlacement::Sheet,
        Some(OptionsPopup::Centered) | None => DialogPlacement::Popup,
    }
}

/// The calls of the dialogs to the core.
pub trait DialogCore: ScreenCore {
    fn game_kind(&self) -> GameKind;
    fn game_view(&self) -> GameView;
    fn answer_dialog(&mut self, ok: bool, time: Duration);
    fn new_world_command(&mut self, time: Duration);
    /// A new world from `seed` alone ([`Play::new_world_from_seed_command`]).
    fn new_world_from_seed_command(&mut self, seed: i32, time: Duration);
    /// Whether `seed` makes its own world at `world_size` ([`Play::seed_makes_world`]).
    fn seed_makes_world(&self, seed: i32, world_size: u16) -> bool;
    fn replay_story_command(&mut self, time: Duration);
    fn world_size(&self) -> u16;
    fn set_world_size(&mut self, size: u16);
    fn can_save_world(&self) -> bool;
    /// The file comes to the host as `da_frontend::Request::SaveWorld`.
    fn save_world_command(&mut self, time: Duration);
    fn open_world(&mut self, bytes: &[u8], time: Duration);
    fn opened_without_journal(&self) -> bool;
    fn help_file(&self) -> Option<&HelpFile>;
}

impl DialogCore for Play {
    fn game_kind(&self) -> GameKind {
        Self::game_kind(self)
    }

    fn game_view(&self) -> GameView {
        let hud = self.hud();
        GameView {
            dialog: hud.dialog.unwrap_or_default(),
            text_open: hud.text.is_some(),
            ended: hud.ended,
            score: hud.score,
        }
    }

    fn answer_dialog(&mut self, ok: bool, time: Duration) {
        Self::answer_dialog(self, ok, time);
    }

    fn new_world_command(&mut self, time: Duration) {
        Self::new_world_command(self, time);
    }

    fn new_world_from_seed_command(&mut self, seed: i32, time: Duration) {
        Self::new_world_from_seed_command(self, seed, time);
    }

    fn seed_makes_world(&self, seed: i32, world_size: u16) -> bool {
        Self::seed_makes_world(self, seed, world_size)
    }

    fn replay_story_command(&mut self, time: Duration) {
        Self::replay_story_command(self, time);
    }

    fn world_size(&self) -> u16 {
        Self::world_size(self)
    }

    fn set_world_size(&mut self, size: u16) {
        Self::set_world_size(self, size);
    }

    fn can_save_world(&self) -> bool {
        Self::can_save_world(self)
    }

    fn save_world_command(&mut self, time: Duration) {
        Self::save_world_command(self, time);
    }

    fn open_world(&mut self, bytes: &[u8], time: Duration) {
        Self::open_world(self, bytes, time);
    }

    fn opened_without_journal(&self) -> bool {
        Self::opened_without_journal(self)
    }

    fn help_file(&self) -> Option<&HelpFile> {
        Self::help_file(self)
    }
}

/// A button of a dialog or a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogButton {
    /// The primary button of the top dialog, as Continue.
    Continue,
    /// Cancel or ✕ of the top dialog, as Close.
    Close,
    /// New game: the game to start.
    Game(GameKind),
    /// New game: one of [`WORLD_SIZES`].
    WorldSize(u16),
    /// New game: the seed field.
    Seed,
    /// New game: a key of the digit pad of the seed field.
    SeedKey(SeedKey),
    /// New game: a press outside the seed field and its pad, while they are over the
    /// dark layer.
    SeedOutside,
    /// New game: the link to Save. Story complete and Game over: "New game".
    NewGame,
    ReplayStory,
    SaveLink,
    OpenLink,
    HelpBack,
    HelpContents,
    HelpPrevious,
    HelpNext,
    /// A link of the help text (`HelpPart::Link`).
    HelpLink {
        topic: usize,
        popup: bool,
    },
    /// ✕ of the note of a popup link.
    CloseHelpNote,
    /// The pause menu: opens the Items list over it.
    PauseItems,
    /// The pause menu: closes and opens the journal on its Map section.
    PauseMap,
    PauseJournal,
    PauseOptions,
    /// The Items list: selects the item at this index of the inventory.
    Item(usize),
    /// The save picker: row `n` (in Save, row 0 is "New save"). A press selects it; a
    /// press on the selected row saves or opens.
    SaveRow(usize),
    SaveDelete,
    SaveExport,
    /// The file box of the system (or of the browser) for a file that is not in the list.
    SaveOtherFile,
    /// Shows or hides the saves that cannot open.
    UnusableSaves,
    /// Opens Share files over the picker or Options.
    ShareFiles,
    ShareCode,
}

/// A scroll of the page that shows (Help).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageScroll {
    LineUp,
    LineDown,
    PageUp,
    PageDown,
}

/// What the host or the drawing must do after an input of a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogEffect {
    /// Show the file box of the host for a world file (`*.wld`); give its bytes to
    /// [`Dialogs::world_file_chosen`].
    ChooseWorldFile,
    Scroll(PageScroll),
    /// The pause menu closed: open the journal on its Map section.
    OpenMap,
    /// The pause menu closed: open this screen (the journal or Options).
    OpenScreen(ScreenId),
    /// The Items list and the pause menu closed: select the item at this index.
    SelectItem(usize),
    /// New game: the player pressed the seed field. The UI shows the digit pad, or only
    /// gives the field the focus for a keyboard.
    EditSeed,
    /// New game: the player pressed outside the seed field and its pad: the field loses
    /// the focus.
    LeaveSeed,
    /// The player answered Quit: the host ends the program.
    Quit,
    /// Game files: the host shows its files screen.
    ChangeFiles,
    /// The save picker: delete the selected save (the second press of Delete).
    DeleteSave,
    /// The save picker: give the selected save to the player
    /// ([`crate::ui::Platform::save_export`]).
    ExportSave,
    /// The save picker: open the selected save, whose game is not in play.
    PlaySave,
    /// New game with the game that is not in play: the host changes the game.
    PlayGame(NewWorld),
    /// Share files: Restart.
    RestartGame,
    /// Give the link of Share files to the player ([`Dialogs::share`]).
    SendLink,
}

/// A new world of a game that is not in play yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewWorld {
    pub game: GameKind,
    /// One of [`WORLD_SIZES`].
    pub size: u16,
    /// `None`: a world as the original makes it.
    pub seed: Option<i32>,
}

/// The result of a key in a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialogKeyResult {
    /// The dialog used the key: the game does not get it.
    pub used: bool,
    pub effect: Option<DialogEffect>,
}

impl DialogKeyResult {
    const UNUSED: Self = Self {
        used: false,
        effect: None,
    };
}

/// A key of the digit pad of the seed field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedKey {
    /// A digit, 0 to 9.
    Digit(u8),
    /// ⌫: takes the last digit away.
    Delete,
    /// Hides the pad; on only when the field is complete.
    Done,
}

impl SeedKey {
    /// The keys in the order of the pad: 1 to 5, 6 to 0, then ⌫ and Done.
    pub const ALL: [Self; 12] = [
        Self::Digit(1),
        Self::Digit(2),
        Self::Digit(3),
        Self::Digit(4),
        Self::Digit(5),
        Self::Digit(6),
        Self::Digit(7),
        Self::Digit(8),
        Self::Digit(9),
        Self::Digit(0),
        Self::Delete,
        Self::Done,
    ];

    /// The row and column of the key: two rows of five digits, then ⌫ under the first
    /// two columns and Done under the last three.
    const fn place(self) -> (u8, u8) {
        match self {
            Self::Digit(0) => (1, 4),
            Self::Digit(digit) => ((digit - 1) / 5, (digit - 1) % 5),
            Self::Delete => (2, 1),
            Self::Done => (2, 3),
        }
    }

    /// The key at a row and column of the pad.
    const fn at(row: u8, column: u8) -> Self {
        match row {
            0 => Self::Digit(column + 1),
            1 if column == 4 => Self::Digit(0),
            1 => Self::Digit(column + 6),
            _ if column < 2 => Self::Delete,
            _ => Self::Done,
        }
    }

    /// The key next to this one in `direction`; the same key at an edge.
    #[must_use]
    pub const fn moved(self, direction: FocusDirection) -> Self {
        let (row, column) = self.place();
        match direction {
            FocusDirection::Up if row > 0 => Self::at(row - 1, column),
            FocusDirection::Down if row < 2 => Self::at(row + 1, column),
            FocusDirection::Left if row == 2 => Self::Delete,
            FocusDirection::Right if row == 2 => Self::Done,
            FocusDirection::Left if column > 0 => Self::at(row, column - 1),
            FocusDirection::Right if column < 4 => Self::at(row, column + 1),
            _ => self,
        }
    }
}

/// The digit pad of the seed field of New game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeedPad {
    /// The key with the focus (a gamepad, a remote or the arrow keys); `None` for a mouse
    /// or a finger.
    pub focus: Option<SeedKey>,
}

/// The state of the dialogs and pages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dialogs {
    /// The files of both games are there ([`Self::set_both_games`]).
    both_games: bool,
    /// New game: the game in play, and the picked one.
    in_play: GameKind,
    picked: GameKind,
    /// The note of [`GameChoice::last_played`].
    last_played: String,
    /// The size that New game shows as chosen.
    world_size: u16,
    /// New game: the digits of the seed field (empty: a world as the original makes it).
    seed: String,
    /// New game: the digit pad of the seed field, while it shows.
    seed_pad: Option<SeedPad>,
    /// The count of seeds that New game made, so that two opens at the same time differ.
    seeds_made: u64,
    /// New game: the seed of [`Self::prefill_seed`].
    prefilled_seed: String,
    next_seed: NextSeed,
    /// Save this game: the game cannot save now.
    cannot_save: bool,
    end_watch: EndWatch,
    /// The lines of the dialog of the core that shows.
    message: Vec<String>,
    help: HelpNavigation,
    /// Help: the topic of the open popup note.
    help_note: Option<usize>,
    /// About: the notices, made one time (shared: the UI keeps a copy of the dialogs of the
    /// last frame).
    notices: Option<Arc<str>>,
    /// The host has a file box for a world file that is not in the list of saves (Other
    /// file… of the picker).
    file_boxes: bool,
    /// The saved games of the picker.
    saves: Saves,
    /// The state of the file server that Share files shows.
    share: ShareState,
    share_form: ShareForm,
}

/// New game: the seed that its next opening shows, found ahead of time
/// ([`Dialogs::prepare_seed`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct NextSeed {
    world_size: u16,
    tries: u64,
    seed: Option<u64>,
}

/// What Share files offers besides the address and the code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShareForm {
    /// The checklist of the game files, and Restart to use the new ones.
    #[default]
    Checklist,
    /// Send the link with the share sheet of the system.
    Link,
}

/// The state of the file server of the host ([`DialogId::ShareFiles`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ShareState {
    #[default]
    Starting,
    /// Other devices open `url`; the page asks for `code` (the QR code has it).
    Running {
        url: String,
        code: String,
    },
    Failed(String),
}

impl Dialogs {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The host has a file box for a world file (Other file… of the picker): not tvOS.
    pub const fn set_file_boxes(&mut self, on: bool) {
        self.file_boxes = on;
    }

    #[must_use]
    pub const fn file_boxes(&self) -> bool {
        self.file_boxes
    }

    #[must_use]
    pub const fn saves(&self) -> &Saves {
        &self.saves
    }

    pub const fn saves_mut(&mut self) -> &mut Saves {
        &mut self.saves
    }

    pub const fn set_share_form(&mut self, form: ShareForm) {
        self.share_form = form;
    }

    #[must_use]
    pub const fn share_form(&self) -> ShareForm {
        self.share_form
    }

    #[must_use]
    pub const fn share(&self) -> &ShareState {
        &self.share
    }

    pub fn set_share(&mut self, state: ShareState) {
        self.share = state;
    }

    /// The host has the needed files of both games: New game lets the player pick one.
    pub fn set_both_games(&mut self, on: bool) {
        self.both_games = on;
        self.saves.set_games(self.in_play, on);
    }

    /// The host tells it before it gives the saves.
    pub fn set_game_in_play(&mut self, game: GameKind) {
        if self.in_play != game {
            self.next_seed = NextSeed::default();
        }
        self.in_play = game;
        self.saves.set_games(game, self.both_games);
    }

    pub fn set_last_played(&mut self, note: String) {
        self.last_played = note;
    }

    /// The choice of the game in New game; `None` with the files of one game.
    #[must_use]
    pub fn game_choice(&self) -> Option<GameChoice<'_>> {
        self.both_games.then_some(GameChoice {
            in_play: self.in_play,
            picked: self.picked,
            last_played: &self.last_played,
        })
    }

    fn changes_game(&self) -> bool {
        self.game_choice().is_some_and(GameChoice::changes)
    }

    /// The world size that New game shows as chosen.
    #[must_use]
    pub const fn world_size(&self) -> u16 {
        self.world_size
    }

    /// New game: the digits of the seed field.
    #[must_use]
    pub fn seed_text(&self) -> &str {
        &self.seed
    }

    /// New game: the digit that the digit picker changes, if the picker is on.
    /// New game: the digit pad of the seed field, while it shows.
    #[must_use]
    pub const fn seed_pad(&self) -> Option<SeedPad> {
        self.seed_pad
    }

    /// New game: the seed field has all its digits, and the seed is not larger than the
    /// largest seed. Done of the pad is on only then.
    #[must_use]
    pub fn seed_complete(&self) -> bool {
        self.seed.len() == SEED_DIGITS && !self.seed_too_large()
    }

    /// New game: the digits make a number larger than the largest seed (`i32::MAX`).
    #[must_use]
    pub fn seed_too_large(&self) -> bool {
        self.seed
            .parse::<u64>()
            .is_ok_and(|value| i32::try_from(value).is_err())
    }

    /// New game: the seed of the field, or `None` when the field is empty. A value above
    /// `i32::MAX` counts as `i32::MAX`.
    #[must_use]
    pub fn chosen_seed(&self) -> Option<i32> {
        let value: u64 = self.seed.parse().ok()?;
        Some(i32::try_from(value).unwrap_or(i32::MAX))
    }

    /// New game: whether `seed` makes its own world at the chosen world size. Only the game in
    /// play can tell; the other one makes the world of a later seed when `seed` makes none.
    fn seed_is_good<C: DialogCore + ?Sized>(&self, core: &C, seed: i32) -> bool {
        self.changes_game() || core.seed_makes_world(seed, self.world_size)
    }

    /// New game: another random seed when the one of [`Self::prefill_seed`] is not good for
    /// the game and the size that the player chose. A seed of the player stays.
    fn check_prefilled_seed<C: DialogCore + ?Sized>(&mut self, core: &C, time: Duration) {
        let good = self
            .chosen_seed()
            .is_some_and(|seed| self.seed_is_good(core, seed));
        if self.seed == self.prefilled_seed && !good {
            self.prefill_seed(core, time);
        }
    }

    /// New game: a random seed in the seed field that makes its own world at the chosen
    /// world size, so the world of the game is the world of the seed that shows.
    fn prefill_seed<C: DialogCore + ?Sized>(&mut self, core: &C, time: Duration) {
        let next = std::mem::take(&mut self.next_seed);
        let seed = next
            .seed
            .filter(|_| next.world_size == self.world_size)
            .unwrap_or_else(|| self.find_seed(core, time));
        self.seed = format!("{seed:0SEED_DIGITS$}");
        self.seed_pad = None;
        self.prefilled_seed.clone_from(&self.seed);
    }

    fn find_seed<C: DialogCore + ?Sized>(&mut self, core: &C, time: Duration) -> u64 {
        let mut seed = 0;
        for _ in 0..PREFILL_TRIES {
            seed = self.make_seed(time);
            if i32::try_from(seed).is_ok_and(|seed| self.seed_is_good(core, seed)) {
                break;
            }
        }
        seed
    }

    fn make_seed(&mut self, time: Duration) -> u64 {
        self.seeds_made += 1;
        random_seed(time, self.seeds_made)
    }

    /// New game: the seed of its next opening. Each call makes one try, as each try makes a
    /// world (about 15 ms on the Apple TV HD); `None` when the try was not good.
    pub(crate) fn prepare_seed<C: DialogCore + ?Sized>(
        &mut self,
        core: &C,
        time: Duration,
    ) -> Option<u64> {
        let world_size = shown_world_size(core.world_size());
        if self.next_seed.world_size != world_size {
            self.next_seed = NextSeed {
                world_size,
                ..NextSeed::default()
            };
        }
        if self.next_seed.seed.is_none() {
            let seed = self.make_seed(time);
            self.next_seed.tries += 1;
            let good =
                i32::try_from(seed).is_ok_and(|seed| core.seed_makes_world(seed, world_size));
            if good || self.next_seed.tries >= PREFILL_TRIES {
                self.next_seed.seed = Some(seed);
            }
        }
        self.next_seed.seed
    }

    /// New game: puts the digits of `text` in the seed field (the text that the system
    /// keyboard of the host gave), at most [`SEED_DIGITS`].
    pub fn set_seed_text(&mut self, text: &str) {
        self.seed = text
            .chars()
            .filter(char::is_ascii_digit)
            .take(SEED_DIGITS)
            .collect();
    }

    /// New game: a key while the seed field has the focus. Digits go at the end, Backspace
    /// takes the last digit away, Delete clears the field. False for other keys.
    pub fn seed_key(&mut self, code: KeyCode) -> bool {
        if let Some(digit) = key_digit(code) {
            if self.seed.len() < SEED_DIGITS {
                self.seed.push(digit);
            }
        } else if code == KeyCode::Backspace {
            self.seed.pop();
        } else if code == KeyCode::Delete {
            self.seed.clear();
        } else {
            return false;
        }
        true
    }

    /// New game: shows the digit pad of the seed field. With `focus` (a gamepad or a
    /// remote), the focus is on its first key.
    pub fn open_seed_pad(&mut self, focus: bool) {
        self.seed_pad = Some(SeedPad {
            focus: focus.then_some(SeedKey::Digit(1)),
        });
    }

    /// New game: hides the digit pad of the seed field.
    pub fn close_seed_pad(&mut self) {
        self.seed_pad = None;
    }

    /// New game: a key of the digit pad. A digit goes at the end, ⌫ takes the last digit
    /// away, and Done hides the pad when the field is complete. False when the key did
    /// nothing.
    pub fn press_seed_key(&mut self, key: SeedKey) -> bool {
        match key {
            SeedKey::Digit(digit) if self.seed.len() < SEED_DIGITS => {
                self.seed.push(char::from(b'0' + digit % 10));
            }
            SeedKey::Delete if !self.seed.is_empty() => {
                self.seed.pop();
            }
            SeedKey::Done if self.seed_complete() => self.seed_pad = None,
            _ => return false,
        }
        true
    }

    /// New game: a direction on the digit pad moves its focus over the keys (the keys of
    /// the pad, not the digits of the field). A pad with no focus gets it on its first key.
    pub fn move_seed_pad(&mut self, direction: FocusDirection) {
        let Some(pad) = self.seed_pad.as_mut() else {
            return;
        };
        pad.focus = Some(
            pad.focus
                .map_or(SeedKey::Digit(1), |key| key.moved(direction)),
        );
    }

    /// Save this game shows the note "You cannot save now" and its Save button is off.
    #[must_use]
    pub const fn cannot_save(&self) -> bool {
        self.cannot_save
    }

    /// The score of Story complete.
    #[must_use]
    pub const fn score(&self) -> Option<u16> {
        self.end_watch.score()
    }

    /// The paragraphs of the dialog of the core that shows.
    #[must_use]
    pub fn message_paragraphs(&self) -> Vec<String> {
        message_paragraphs(&self.message)
    }

    #[must_use]
    pub const fn help(&self) -> &HelpNavigation {
        &self.help
    }

    /// The topic of the popup note of the help, if one shows.
    #[must_use]
    pub const fn help_note(&self) -> Option<usize> {
        self.help_note
    }

    /// The notices of About. Empty before About opened the first time.
    #[must_use]
    pub fn notices(&self) -> &str {
        self.notices.as_deref().unwrap_or_default()
    }

    /// Opens a dialog on top of the stack with the state of the game now. Options uses it
    /// for its links. Save and Open show the save picker; the Save dialog tells why when
    /// the game cannot save now.
    pub fn open<C: DialogCore + ?Sized>(
        &mut self,
        core: &mut C,
        stack: &mut ScreenStack,
        dialog: DialogId,
        time: Duration,
    ) -> Option<DialogEffect> {
        self.show(core, dialog, time);
        stack.open(core, dialog.screen(), time);
        None
    }

    /// The state of `dialog` as it opens with the state of the game now.
    pub(crate) fn show<C: DialogCore + ?Sized>(
        &mut self,
        core: &C,
        dialog: DialogId,
        time: Duration,
    ) {
        match dialog {
            DialogId::NewGame => {
                self.set_game_in_play(core.game_kind());
                self.picked = self.in_play;
                self.world_size = shown_world_size(core.world_size());
                self.prefill_seed(core, time);
            }
            DialogId::SaveGame => {
                self.cannot_save = !core.can_save_world();
                self.set_game_in_play(core.game_kind());
                self.saves.open(true);
            }
            DialogId::OpenGame => {
                self.set_game_in_play(core.game_kind());
                self.saves.open(false);
            }
            DialogId::ShareFiles => self.share = ShareState::Starting,
            DialogId::Help => {
                let count = core.help_file().map_or(0, |help| help.topics.len());
                self.help = HelpNavigation::new(count);
                self.help_note = None;
            }
            DialogId::About => {
                self.notices.get_or_insert_with(|| about_notices().into());
            }
            DialogId::StoryComplete
            | DialogId::GameOver
            | DialogId::NoJournal
            | DialogId::GameMessage
            | DialogId::Pause
            | DialogId::Items
            | DialogId::Quit
            | DialogId::Replay
            | DialogId::GameFiles
            | DialogId::DeleteSave
            | DialogId::ShareCode => {}
        }
    }

    /// Opens and closes the screens that follow the state of the game: the dialog of the
    /// core and the end screens. Call it at each frame.
    pub fn follow_game<C: DialogCore + ?Sized>(
        &mut self,
        core: &mut C,
        stack: &mut ScreenStack,
        time: Duration,
    ) {
        let view = core.game_view();
        let message = DialogId::GameMessage.screen();
        if view.dialog.is_empty() {
            self.message.clear();
            stack.close(core, message, time);
        } else {
            self.message.clone_from(&view.dialog);
            if !stack.is_open(message) {
                let _ = self.open(core, stack, DialogId::GameMessage, time);
            }
        }
        if let Some(end) = self.end_watch.update(&view)
            && !stack.is_open(end.screen())
        {
            let _ = self.open(core, stack, end, time);
        }
        if view.ended.is_none() {
            for end in [DialogId::StoryComplete, DialogId::GameOver] {
                stack.close(core, end.screen(), time);
            }
        }
        if stack.is_open(DialogId::SaveGame.screen()) {
            self.cannot_save = !core.can_save_world();
        }
    }

    /// A key down while the dialog `dialog` is on top.
    pub fn key<C: DialogCore + ?Sized>(
        &mut self,
        core: &mut C,
        stack: &mut ScreenStack,
        dialog: DialogId,
        key: &ScreenKey,
        time: Duration,
    ) -> DialogKeyResult {
        let Some(key_code) = key.code.filter(|_| key.down) else {
            return DialogKeyResult::UNUSED;
        };
        if dialog == DialogId::Help
            && let Some(result) = self.help_key(key_code)
        {
            return result;
        }
        match dialog_key(DialogInput::Key(key_code)) {
            Some(answer) => self.answer(core, stack, dialog, answer, time),
            None => DialogKeyResult::UNUSED,
        }
    }

    fn help_key(&mut self, code: KeyCode) -> Option<DialogKeyResult> {
        let scroll = |scroll| DialogKeyResult {
            used: true,
            effect: Some(DialogEffect::Scroll(scroll)),
        };
        let moved = |_| DialogKeyResult {
            used: true,
            effect: None,
        };
        Some(match code {
            KeyCode::ArrowLeft => moved(self.help_move(|help| help.step(-1))),
            KeyCode::ArrowRight => moved(self.help_move(|help| help.step(1))),
            KeyCode::Backspace => moved(self.help_move(HelpNavigation::back)),
            KeyCode::Home => moved(self.help_move(|help| help.go(0))),
            KeyCode::ArrowUp => scroll(PageScroll::LineUp),
            KeyCode::ArrowDown => scroll(PageScroll::LineDown),
            KeyCode::PageUp => scroll(PageScroll::PageUp),
            KeyCode::PageDown => scroll(PageScroll::PageDown),
            _ => return None,
        })
    }

    /// Help: goes to the topic `index`; the contents stay in the history, for Back.
    pub fn help_go(&mut self, index: usize) -> bool {
        self.help_move(|help| help.go(index))
    }

    /// A move in the help: the note closes when the topic changes.
    fn help_move(&mut self, step: impl FnOnce(&mut HelpNavigation) -> bool) -> bool {
        let moved = step(&mut self.help);
        if moved {
            self.help_note = None;
        }
        moved
    }

    /// Continue (OK) or Close (cancel) in the dialog `dialog`.
    pub fn answer<C: DialogCore + ?Sized>(
        &mut self,
        core: &mut C,
        stack: &mut ScreenStack,
        dialog: DialogId,
        answer: DialogAnswer,
        time: Duration,
    ) -> DialogKeyResult {
        let used = |effect| DialogKeyResult { used: true, effect };
        match answer {
            DialogAnswer::Ok => match dialog {
                DialogId::NewGame if self.changes_game() => {
                    self.seed_pad = None;
                    stack.close_all(core, time);
                    return used(Some(DialogEffect::PlayGame(NewWorld {
                        game: self.picked,
                        size: self.world_size,
                        seed: self.chosen_seed(),
                    })));
                }
                DialogId::NewGame => {
                    core.set_world_size(self.world_size);
                    self.seed_pad = None;
                    match self.chosen_seed() {
                        Some(seed) => {
                            stack.close_all(core, time);
                            core.new_world_from_seed_command(seed, time);
                            Self::confirm_core_question(core, time);
                        }
                        None => Self::start_new_game(core, stack, time),
                    }
                }
                DialogId::SaveGame => {
                    let target = self.saves.selected_save(true).map(|row| row.name.clone());
                    self.saves.set_target(target);
                    self.save(core, stack, time);
                }
                DialogId::OpenGame => {
                    let save = self.saves.selected_save(false);
                    let Some(save) = save.filter(|row| row.usable && !row.broken) else {
                        return used(None);
                    };
                    if save.game != self.in_play {
                        stack.close_all(core, time);
                        return used(Some(DialogEffect::PlaySave));
                    }
                    let bytes = save.bytes.clone();
                    self.saves.note_opened();
                    self.world_file_chosen(core, stack, &bytes, time);
                }
                DialogId::ShareFiles if self.share_form == ShareForm::Link => {
                    return used(Some(DialogEffect::SendLink));
                }
                DialogId::ShareFiles => return used(Some(DialogEffect::RestartGame)),
                DialogId::NoJournal | DialogId::Pause | DialogId::ShareCode => {
                    stack.close(core, dialog.screen(), time);
                }
                DialogId::StoryComplete => Self::start_new_game(core, stack, time),
                DialogId::GameOver | DialogId::Replay => Self::replay_story(core, stack, time),
                DialogId::Quit => {
                    stack.close_all(core, time);
                    return used(Some(DialogEffect::Quit));
                }
                DialogId::GameFiles => return used(Some(DialogEffect::ChangeFiles)),
                DialogId::DeleteSave => {
                    stack.close(core, dialog.screen(), time);
                    return used(Some(DialogEffect::DeleteSave));
                }
                DialogId::GameMessage => {
                    core.answer_dialog(true, time);
                    stack.close(core, dialog.screen(), time);
                }
                DialogId::Help | DialogId::About | DialogId::Items => {
                    return DialogKeyResult::UNUSED;
                }
            },
            DialogAnswer::Close => match dialog {
                DialogId::GameMessage => {
                    core.answer_dialog(false, time);
                    stack.close(core, dialog.screen(), time);
                }
                DialogId::Help if self.help_note.take().is_some() => {}
                _ => {
                    stack.close(core, dialog.screen(), time);
                }
            },
        }
        used(None)
    }

    /// A press of a button of the top dialog.
    #[expect(clippy::too_many_lines, reason = "one arm for each button")]
    pub fn press<C: DialogCore + ?Sized>(
        &mut self,
        core: &mut C,
        stack: &mut ScreenStack,
        button: DialogButton,
        time: Duration,
    ) -> Option<DialogEffect> {
        let Some(ScreenId::Dialog(dialog)) = stack.top() else {
            return None;
        };
        match button {
            DialogButton::Continue => {
                return self
                    .answer(core, stack, dialog, DialogAnswer::Ok, time)
                    .effect;
            }
            DialogButton::Close => {
                return self
                    .answer(core, stack, dialog, DialogAnswer::Close, time)
                    .effect;
            }
            DialogButton::Game(game) if dialog == DialogId::OpenGame => {
                if game != self.saves.shown_game() {
                    self.saves.show_tab(game);
                }
            }
            DialogButton::Game(game) => {
                self.picked = game;
                self.check_prefilled_seed(core, time);
            }
            DialogButton::WorldSize(size) => {
                self.world_size = shown_world_size(size);
                self.check_prefilled_seed(core, time);
            }
            DialogButton::Seed => return Some(DialogEffect::EditSeed),
            DialogButton::SeedKey(key) => {
                // Done of a click or a tap: the field is ready, so it leaves the spotlight.
                if self.press_seed_key(key) && key == SeedKey::Done {
                    return Some(DialogEffect::LeaveSeed);
                }
            }
            DialogButton::SeedOutside => {
                self.seed_pad = None;
                return Some(DialogEffect::LeaveSeed);
            }
            DialogButton::NewGame => Self::start_new_game(core, stack, time),
            DialogButton::ReplayStory => Self::replay_story(core, stack, time),
            DialogButton::SaveLink => return self.open(core, stack, DialogId::SaveGame, time),
            DialogButton::OpenLink => return self.open(core, stack, DialogId::OpenGame, time),
            DialogButton::HelpBack => {
                self.help_move(HelpNavigation::back);
            }
            DialogButton::HelpContents => {
                self.help_move(|help| help.go(0));
            }
            DialogButton::HelpPrevious => {
                self.help_move(|help| help.step(-1));
            }
            DialogButton::HelpNext => {
                self.help_move(|help| help.step(1));
            }
            DialogButton::HelpLink { topic, popup: true } => {
                if topic < self.help.count() {
                    self.help_note = Some(topic);
                }
            }
            DialogButton::HelpLink {
                topic,
                popup: false,
            } => {
                self.help_move(|help| help.go(topic));
            }
            DialogButton::CloseHelpNote => self.help_note = None,
            DialogButton::PauseItems => return self.open(core, stack, DialogId::Items, time),
            DialogButton::PauseMap => {
                stack.close(core, DialogId::Pause.screen(), time);
                return Some(DialogEffect::OpenMap);
            }
            DialogButton::PauseJournal => {
                stack.close(core, DialogId::Pause.screen(), time);
                return Some(DialogEffect::OpenScreen(ScreenId::Journal));
            }
            DialogButton::PauseOptions => {
                stack.close(core, DialogId::Pause.screen(), time);
                return Some(DialogEffect::OpenScreen(ScreenId::Options));
            }
            DialogButton::Item(index) => {
                stack.close(core, DialogId::Items.screen(), time);
                stack.close(core, DialogId::Pause.screen(), time);
                return Some(DialogEffect::SelectItem(index));
            }
            DialogButton::SaveRow(row) => {
                let saving = dialog == DialogId::SaveGame;
                if !self.saves.select(row, saving) {
                    return self
                        .answer(core, stack, dialog, DialogAnswer::Ok, time)
                        .effect;
                }
            }
            DialogButton::SaveDelete => {
                let saving = dialog == DialogId::SaveGame;
                if self.saves.selected_save(saving).is_some() {
                    return self.open(core, stack, DialogId::DeleteSave, time);
                }
            }
            DialogButton::SaveExport => return Some(DialogEffect::ExportSave),
            DialogButton::SaveOtherFile => return Some(DialogEffect::ChooseWorldFile),
            DialogButton::UnusableSaves => {
                self.saves.show_unusable(!self.saves.shows_unusable());
            }
            DialogButton::ShareFiles => return self.open(core, stack, DialogId::ShareFiles, time),
            DialogButton::ShareCode => return self.open(core, stack, DialogId::ShareCode, time),
        }
        None
    }

    /// Answers the question of the core that a menu command can ask during a game: the
    /// dialog of the new UI asked already.
    fn confirm_core_question<C: DialogCore + ?Sized>(core: &mut C, time: Duration) {
        if !core.game_view().dialog.is_empty() {
            core.answer_dialog(true, time);
        }
    }

    fn start_new_game<C: DialogCore + ?Sized>(
        core: &mut C,
        stack: &mut ScreenStack,
        time: Duration,
    ) {
        stack.close_all(core, time);
        core.new_world_command(time);
        Self::confirm_core_question(core, time);
    }

    fn replay_story<C: DialogCore + ?Sized>(core: &mut C, stack: &mut ScreenStack, time: Duration) {
        stack.close_all(core, time);
        core.replay_story_command(time);
        Self::confirm_core_question(core, time);
    }

    fn save<C: DialogCore + ?Sized>(
        &mut self,
        core: &mut C,
        stack: &mut ScreenStack,
        time: Duration,
    ) {
        self.cannot_save = !core.can_save_world();
        if self.cannot_save {
            return;
        }
        core.save_world_command(time);
        stack.close(core, DialogId::SaveGame.screen(), time);
    }

    /// The host read the world file that the player chose after
    /// [`DialogEffect::ChooseWorldFile`].
    pub fn world_file_chosen<C: DialogCore + ?Sized>(
        &mut self,
        core: &mut C,
        stack: &mut ScreenStack,
        bytes: &[u8],
        time: Duration,
    ) {
        stack.close_all(core, time);
        core.open_world(bytes, time);
        self.world_opened(core, stack, time);
    }

    /// After the core opened a world file (also through the key of "Abrir Mundo"): the
    /// note when the file has no journal. A file that is not a world gives a dialog of the
    /// core in place of the note.
    pub fn world_opened<C: DialogCore + ?Sized>(
        &mut self,
        core: &mut C,
        stack: &mut ScreenStack,
        time: Duration,
    ) {
        if core.game_view().dialog.is_empty() && core.opened_without_journal() {
            self.open(core, stack, DialogId::NoJournal, time);
        }
    }
}

#[cfg(test)]
mod tests {
    use da_formats::GameKind;
    use std::time::Duration;

    use da_engine::GameEnd;
    use da_formats::help::{Help as HelpFile, Span, Topic};
    use da_frontend::{BindingTable, Chord, UiAction};
    use da_input::{Control, GamepadButton, KeyCode};

    use super::{
        DialogAnswer, DialogButton, DialogCore, DialogEffect, DialogId, DialogInput,
        DialogPlacement, Dialogs, EndWatch, GameView, HelpNavigation, HelpPart,
        LARGEST_RANDOM_SEED, NewWorld, PageScroll, SEED_DIGITS, about_notices,
        dialog_answer_for_chord, dialog_key, dialog_placement, end_screen, help_paragraphs,
        message_lines, message_paragraphs, reflow_notices, shown_world_size,
    };
    use crate::layout::OptionsPopup;
    use crate::screens::{ScreenCore, ScreenId, ScreenKey, ScreenStack};

    fn lines(list: &[&str]) -> Vec<String> {
        list.iter().map(|&line| line.to_owned()).collect()
    }

    #[test]
    fn a_dialog_of_the_core_loses_its_line_of_keys_only() {
        assert_eq!(
            message_lines(&lines(&["No es un mundo.", da_frontend::INFORMATION_KEYS])),
            ["No es un mundo."]
        );
        assert_eq!(
            message_lines(&lines(&["¿Seguro?", da_frontend::QUESTION_KEYS])),
            ["¿Seguro?"]
        );
        assert_eq!(
            message_lines(&lines(&["Aceptar es un botón."])),
            ["Aceptar es un botón."]
        );
        assert_eq!(message_lines(&[]), Vec::<String>::new());
    }

    #[test]
    fn the_lines_that_the_core_wrapped_join_into_one_paragraph() {
        let question = lines(&[
            "Con este comando perderás el mundo en curso.",
            "¿Quieres que lo construya?",
            da_frontend::QUESTION_KEYS,
        ]);
        assert_eq!(
            message_paragraphs(&question),
            ["Con este comando perderás el mundo en curso. ¿Quieres que lo construya?"]
        );
        let list = lines(&[
            "Uso de la Ayuda",
            "F1 abre la ayuda.",
            "Esc cierra la ayuda.",
            da_frontend::INFORMATION_KEYS,
        ]);
        assert_eq!(
            message_paragraphs(&list),
            [
                "Uso de la Ayuda",
                "F1 abre la ayuda.",
                "Esc cierra la ayuda."
            ]
        );
    }

    fn view(
        ended: Option<GameEnd>,
        text_open: bool,
        dialog: &[&str],
        score: Option<u16>,
    ) -> GameView {
        GameView {
            dialog: lines(dialog),
            text_open,
            ended,
            score,
        }
    }

    #[test]
    fn the_end_screen_opens_once_for_each_end_after_the_last_text_of_the_game() {
        let won = Some(GameEnd::Won);
        let lost = Some(GameEnd::Lost);
        assert_eq!(end_screen(won), Some(DialogId::StoryComplete));
        assert_eq!(end_screen(lost), Some(DialogId::GameOver));
        assert_eq!(end_screen(None), None);
        let mut watch = EndWatch::default();
        assert_eq!(watch.update(&view(None, false, &[], None)), None);
        assert_eq!(watch.update(&view(won, true, &[], Some(183))), None);
        assert_eq!(watch.score(), Some(183));
        assert_eq!(
            watch.update(&view(won, false, &[], None)),
            Some(DialogId::StoryComplete)
        );
        assert_eq!(watch.update(&view(won, false, &[], None)), None);
        assert_eq!(watch.score(), Some(183));
        assert_eq!(watch.update(&view(None, false, &[], None)), None);
        assert_eq!(watch.score(), None);
        assert_eq!(watch.update(&view(lost, false, &["?"], None)), None);
        assert_eq!(
            watch.update(&view(lost, false, &[], None)),
            Some(DialogId::GameOver)
        );
    }

    fn text(value: &str) -> Span {
        Span::Text(value.to_owned())
    }

    #[test]
    fn help_paragraphs_join_text_turn_tabs_into_spaces_and_drop_empty_paragraphs() {
        let weapons = Span::Link {
            text: "Weapons".to_owned(),
            topic: Some(3),
            popup: false,
        };
        let topic = Topic {
            title: "Contents".to_owned(),
            paragraphs: vec![
                vec![text("Go"), Span::Tab, text("on "), weapons],
                vec![text("  "), Span::LineBreak],
                vec![Span::Picture(2)],
            ],
        };
        assert_eq!(
            help_paragraphs(Some(&topic)),
            [
                vec![
                    HelpPart::Text("Go on ".to_owned()),
                    HelpPart::Link {
                        text: "Weapons".to_owned(),
                        topic: Some(3),
                        popup: false
                    }
                ],
                vec![HelpPart::Picture(2)],
            ]
        );
        assert_eq!(help_paragraphs(None), Vec::<Vec<HelpPart>>::new());
        let repeated = Topic {
            title: "El mapa".to_owned(),
            paragraphs: vec![vec![text("El mapa ")], vec![text("Text")]],
        };
        assert_eq!(
            help_paragraphs(Some(&repeated)),
            [vec![HelpPart::Text("Text".to_owned())]]
        );
    }

    #[test]
    fn help_navigation_follows_links_back_previous_and_next_inside_the_file() {
        let mut nav = HelpNavigation::new(3);
        assert_eq!(nav.topic(), 0);
        assert!(!nav.can_back());
        assert!(!nav.step(-1));
        assert!(nav.go(2));
        assert!(!nav.step(1));
        assert!(nav.step(-1));
        assert_eq!(nav.topic(), 1);
        assert!(nav.back());
        assert_eq!(nav.topic(), 2);
        assert!(nav.back());
        assert_eq!(nav.topic(), 0);
        assert!(!nav.back());
        assert!(!nav.go(7));
        nav.go(1);
        nav.reset();
        assert_eq!(nav.topic(), 0);
        assert!(!nav.can_back());
    }

    #[test]
    fn dialog_keys_continue_is_ok_and_close_is_cancel() {
        let key = |code| dialog_key(DialogInput::Key(code));
        assert_eq!(key(KeyCode::Enter), Some(DialogAnswer::Ok));
        assert_eq!(key(KeyCode::KeyE), Some(DialogAnswer::Ok));
        assert_eq!(key(KeyCode::Escape), Some(DialogAnswer::Close));
        assert_eq!(key(KeyCode::KeyQ), Some(DialogAnswer::Close));
        assert_eq!(
            dialog_key(DialogInput::Action(UiAction::Interact)),
            Some(DialogAnswer::Ok)
        );
        assert_eq!(
            dialog_key(DialogInput::Action(UiAction::CloseDialog)),
            Some(DialogAnswer::Close)
        );
        assert_eq!(key(KeyCode::Space), None);
    }

    #[test]
    fn gamepad_a_is_continue_and_gamepad_b_is_close_through_the_bindings() {
        let mut table = BindingTable::default();
        let pad = |button| Chord::new(Control::Gamepad(button));
        let south = pad(GamepadButton::South);
        let east = pad(GamepadButton::East);
        assert_eq!(
            dialog_answer_for_chord(&table, south),
            Some(DialogAnswer::Ok)
        );
        assert_eq!(
            dialog_answer_for_chord(&table, east),
            Some(DialogAnswer::Close),
            "B is also Push, which does nothing in a dialog"
        );
        assert_eq!(
            dialog_answer_for_chord(&table, pad(GamepadButton::West)),
            None
        );
        table.set(UiAction::Interact, &[pad(GamepadButton::North)]);
        assert_eq!(dialog_answer_for_chord(&table, south), None);
        assert_eq!(
            dialog_answer_for_chord(&table, pad(GamepadButton::North)),
            Some(DialogAnswer::Ok)
        );
    }

    #[test]
    fn notices_wrap_inside_a_paragraph_and_keep_lists_and_paragraphs() {
        let text = "Copyright 2024\nContributors.\n\nRedistribution is\npermitted:\n\n  * Keep the\n    notice.\n1. First";
        assert_eq!(
            reflow_notices(text),
            "Copyright 2024 Contributors.\n\nRedistribution is permitted:\n\n  * Keep the\n    notice.\n1. First"
        );
        let ruled = "Intro\nline.\n-----\nTerms of Use\n=====\nText\nhere.";
        assert_eq!(
            reflow_notices(ruled),
            "Intro line.\n-----\nTerms of Use\n=====\nText here."
        );
    }

    #[test]
    fn about_shows_each_notice_one_time() {
        let notices = about_notices();
        for font in ["Josefin Sans", "Spectral", "Alegreya", "JetBrains Mono"] {
            let copyright = format!("The {font} Project Authors");
            assert_eq!(notices.matches(&copyright).count(), 1, "{font}");
        }
        for once in [
            "FluidR3Mono GM, version 2.315",
            "SIL OPEN FONT LICENSE Version 1.1",
            "Copyright 1984-1989, 1994 Adobe Systems Incorporated.",
            "The program uses these Rust crates, under their licenses.",
        ] {
            assert_eq!(notices.matches(once).count(), 1, "{once}");
        }
        assert!(
            !notices.contains("Freedoom"),
            "the program has no Freedoom bank"
        );
    }

    #[test]
    fn the_world_size_and_the_placement_of_a_dialog() {
        assert_eq!(shown_world_size(7), 3);
        assert_eq!(shown_world_size(0), 2);
        assert_eq!(shown_world_size(1), 1);
        let place = dialog_placement;
        assert_eq!(place(Some(OptionsPopup::Sheet)), DialogPlacement::Sheet);
        assert_eq!(place(Some(OptionsPopup::Centered)), DialogPlacement::Popup);
        assert_eq!(place(None), DialogPlacement::Popup);
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Call {
        Journal(bool),
        Overlay(bool),
        Answer(bool),
        NewWorld,
        ReplayStory,
        SeededWorld(i32),
        WorldSize(u16),
        Save,
        Open(Vec<u8>),
    }

    #[derive(Default)]
    struct FakeCore {
        calls: Vec<Call>,
        view: GameView,
        world_size: u16,
        game: GameKind,
        can_save: bool,
        without_journal: bool,
        help: Option<HelpFile>,
        /// The menu commands ask their question during a game.
        asks: bool,
        /// The seeds and world sizes that make no world of their own; `None`: all make one.
        no_world: Option<fn(i32, u16) -> bool>,
    }

    impl FakeCore {
        fn game_calls(&mut self) -> Vec<Call> {
            let calls = std::mem::take(&mut self.calls);
            calls
                .into_iter()
                .filter(|call| !matches!(call, Call::Journal(_) | Call::Overlay(_)))
                .collect()
        }
    }

    impl ScreenCore for FakeCore {
        fn set_journal_open(&mut self, open: bool) {
            self.calls.push(Call::Journal(open));
        }

        fn set_overlay_open(&mut self, open: bool, _time: Duration) {
            self.calls.push(Call::Overlay(open));
        }
    }

    impl DialogCore for FakeCore {
        fn game_kind(&self) -> GameKind {
            self.game
        }

        fn game_view(&self) -> GameView {
            self.view.clone()
        }

        fn answer_dialog(&mut self, ok: bool, _time: Duration) {
            self.view.dialog.clear();
            self.calls.push(Call::Answer(ok));
        }

        fn new_world_command(&mut self, _time: Duration) {
            if self.asks {
                self.view.dialog = lines(&["¿Seguro?", da_frontend::QUESTION_KEYS]);
            }
            self.calls.push(Call::NewWorld);
        }

        fn new_world_from_seed_command(&mut self, seed: i32, _time: Duration) {
            if self.asks {
                self.view.dialog = lines(&["¿Seguro?", da_frontend::QUESTION_KEYS]);
            }
            self.calls.push(Call::SeededWorld(seed));
        }

        fn seed_makes_world(&self, seed: i32, world_size: u16) -> bool {
            !self
                .no_world
                .is_some_and(|no_world| no_world(seed, world_size))
        }

        fn replay_story_command(&mut self, _time: Duration) {
            self.calls.push(Call::ReplayStory);
        }

        fn world_size(&self) -> u16 {
            self.world_size
        }

        fn set_world_size(&mut self, size: u16) {
            self.calls.push(Call::WorldSize(size));
        }

        fn can_save_world(&self) -> bool {
            self.can_save
        }

        fn save_world_command(&mut self, _time: Duration) {
            self.calls.push(Call::Save);
        }

        fn open_world(&mut self, bytes: &[u8], _time: Duration) {
            self.calls.push(Call::Open(bytes.to_vec()));
        }

        fn opened_without_journal(&self) -> bool {
            self.without_journal
        }

        fn help_file(&self) -> Option<&HelpFile> {
            self.help.as_ref()
        }
    }

    const T: Duration = Duration::ZERO;

    fn screen(dialog: DialogId) -> ScreenId {
        ScreenId::Dialog(dialog)
    }

    #[test]
    fn new_game_sets_the_chosen_size_closes_all_screens_and_answers_the_question_of_the_core() {
        let mut core = FakeCore {
            world_size: 9,
            asks: true,
            ..FakeCore::default()
        };
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        stack.open(&mut core, ScreenId::Options, T);
        dialogs.open(&mut core, &mut stack, DialogId::NewGame, T);
        assert_eq!(dialogs.world_size(), 3);
        dialogs.press(&mut core, &mut stack, DialogButton::WorldSize(1), T);
        assert!(dialogs.seed_key(KeyCode::Delete), "an empty seed field");
        let key = ScreenKey::down(KeyCode::Enter);
        let result = dialogs.key(&mut core, &mut stack, DialogId::NewGame, &key, T);
        assert!(result.used);
        assert_eq!(stack.top(), None);
        assert_eq!(
            core.game_calls(),
            [Call::WorldSize(1), Call::NewWorld, Call::Answer(true)]
        );
    }

    /// New game fills the seed field with a new random seed each time; a seed in the field
    /// starts a world from that seed alone, and an empty field a world of the original.
    #[test]
    fn new_game_starts_a_world_from_the_seed_of_its_field() {
        let mut core = FakeCore {
            asks: true,
            ..FakeCore::default()
        };
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        dialogs.open(&mut core, &mut stack, DialogId::NewGame, T);
        let first = dialogs.seed_text().to_owned();
        let seed: u64 = first.parse().expect("digits");
        assert!((1..=LARGEST_RANDOM_SEED).contains(&seed));
        stack.close_all(&mut core, T);
        dialogs.open(&mut core, &mut stack, DialogId::NewGame, T);
        assert_ne!(dialogs.seed_text(), first, "a new seed for each open");
        dialogs.set_seed_text("x12y3");
        assert_eq!(dialogs.chosen_seed(), Some(123));
        dialogs.set_seed_text("99999999999");
        assert_eq!(dialogs.seed_text().len(), SEED_DIGITS);
        assert_eq!(dialogs.chosen_seed(), Some(i32::MAX));
        dialogs.set_seed_text("123");
        dialogs.press(&mut core, &mut stack, DialogButton::Continue, T);
        assert_eq!(stack.top(), None);
        assert_eq!(
            core.game_calls(),
            [
                Call::WorldSize(2),
                Call::SeededWorld(123),
                Call::Answer(true)
            ]
        );
        assert_eq!(
            dialogs.press(&mut core, &mut stack, DialogButton::Seed, T),
            None,
            "no dialog is open"
        );
        dialogs.open(&mut core, &mut stack, DialogId::NewGame, T);
        assert_eq!(
            dialogs.press(&mut core, &mut stack, DialogButton::Seed, T),
            Some(DialogEffect::EditSeed)
        );
    }

    /// With the files of both games, New game starts the picked one: the game in play as
    /// always, and the other one through the host, with the size and the seed.
    #[test]
    fn new_game_starts_the_picked_game() {
        let mut core = FakeCore {
            game: GameKind::Yoda,
            ..FakeCore::default()
        };
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        dialogs.open(&mut core, &mut stack, DialogId::NewGame, T);
        assert_eq!(dialogs.game_choice(), None, "the files of one game");
        dialogs.set_both_games(true);
        let choice = dialogs.game_choice().expect("a choice");
        assert!(!choice.changes());
        dialogs.press(&mut core, &mut stack, DialogButton::Game(GameKind::Indy), T);
        dialogs.press(&mut core, &mut stack, DialogButton::WorldSize(3), T);
        dialogs.set_seed_text("123");
        let effect = dialogs.press(&mut core, &mut stack, DialogButton::Continue, T);
        let world = NewWorld {
            game: GameKind::Indy,
            size: 3,
            seed: Some(123),
        };
        assert_eq!(effect, Some(DialogEffect::PlayGame(world)));
        assert_eq!(stack.top(), None);
        assert_eq!(core.game_calls(), [], "the game in play does not change");

        dialogs.open(&mut core, &mut stack, DialogId::NewGame, T);
        let choice = dialogs.game_choice().expect("a choice");
        assert!(!choice.changes(), "each open starts with the game in play");
        dialogs.press(&mut core, &mut stack, DialogButton::Continue, T);
        assert!(core.game_calls().contains(&Call::WorldSize(2)));
    }

    /// The prefilled seed makes its own world at the chosen size; a change of the size
    /// gives a new one when it does not, but keeps a seed of the player.
    #[test]
    fn new_game_prefills_a_seed_that_makes_a_world() {
        let mut core = FakeCore {
            no_world: Some(|seed, size| (seed % 2 == 0) == (size == 3)),
            ..FakeCore::default()
        };
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        for open in 0..20 {
            dialogs.open(&mut core, &mut stack, DialogId::NewGame, T);
            let seed = dialogs.chosen_seed().expect("a seed");
            assert!(core.seed_makes_world(seed, 2), "open {open}: seed {seed}");
            dialogs.press(&mut core, &mut stack, DialogButton::WorldSize(3), T);
            let seed = dialogs.chosen_seed().expect("a seed");
            assert!(
                core.seed_makes_world(seed, 3),
                "open {open}: seed {seed} at size 3"
            );
            stack.close_all(&mut core, T);
        }
        dialogs.open(&mut core, &mut stack, DialogId::NewGame, T);
        dialogs.set_seed_text("5");
        dialogs.press(&mut core, &mut stack, DialogButton::WorldSize(3), T);
        assert_eq!(dialogs.seed_text(), "5", "the seed of the player stays");
    }

    #[test]
    fn save_works_only_when_the_game_can_save() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        dialogs.open(&mut core, &mut stack, DialogId::SaveGame, T);
        assert!(dialogs.cannot_save());
        dialogs.press(&mut core, &mut stack, DialogButton::Continue, T);
        assert_eq!(stack.top(), Some(screen(DialogId::SaveGame)));
        core.can_save = true;
        dialogs.follow_game(&mut core, &mut stack, T);
        assert!(!dialogs.cannot_save());
        dialogs.press(&mut core, &mut stack, DialogButton::Continue, T);
        assert_eq!(stack.top(), None);
        assert_eq!(core.game_calls(), [Call::Save]);
    }

    fn save(name: &str, modified_ms: i64) -> crate::saves::SaveFile {
        crate::saves::SaveFile {
            name: name.to_owned(),
            modified_ms,
            bytes: vec![1, 2],
            picture: None,
        }
    }

    /// Save shows the picker: "New save" saves into a new file, a save row replaces that
    /// save; a press selects a row and a press on the selected row saves.
    #[test]
    fn the_save_picker_saves_into_a_new_file_or_replaces_the_chosen_save() {
        let mut core = FakeCore {
            can_save: true,
            ..FakeCore::default()
        };
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        dialogs
            .saves_mut()
            .set(vec![save("SAVE0002.WLD", 20), save("SAVE0001.WLD", 10)], 0);
        assert_eq!(
            dialogs.open(&mut core, &mut stack, DialogId::SaveGame, T),
            None
        );
        assert_eq!(stack.top(), Some(screen(DialogId::SaveGame)));
        dialogs.press(&mut core, &mut stack, DialogButton::Continue, T);
        assert_eq!(core.game_calls(), [Call::Save]);
        assert_eq!(dialogs.saves_mut().take_target(), "SAVE0003.WLD");

        dialogs.open(&mut core, &mut stack, DialogId::SaveGame, T);
        dialogs.press(&mut core, &mut stack, DialogButton::SaveRow(2), T);
        assert_eq!(
            stack.top(),
            Some(screen(DialogId::SaveGame)),
            "selected only"
        );
        dialogs.press(&mut core, &mut stack, DialogButton::SaveRow(2), T);
        assert_eq!(stack.top(), None);
        assert_eq!(dialogs.saves_mut().take_target(), "SAVE0001.WLD");
    }

    /// Delete asks in a dialog with the save; its Continue deletes, its Close goes back.
    #[test]
    fn delete_asks_in_a_dialog_before_it_deletes() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        dialogs
            .saves_mut()
            .set(vec![save("A.WLD", 20), save("B.WLD", 10)], 0);
        dialogs.open(&mut core, &mut stack, DialogId::OpenGame, T);
        dialogs.press(&mut core, &mut stack, DialogButton::SaveRow(1), T);
        let delete = |dialogs: &mut Dialogs, core: &mut FakeCore, stack: &mut ScreenStack| {
            dialogs.press(core, stack, DialogButton::SaveDelete, T)
        };
        assert_eq!(delete(&mut dialogs, &mut core, &mut stack), None);
        assert_eq!(stack.top(), Some(screen(DialogId::DeleteSave)));
        dialogs.press(&mut core, &mut stack, DialogButton::Close, T);
        assert_eq!(stack.top(), Some(screen(DialogId::OpenGame)));
        delete(&mut dialogs, &mut core, &mut stack);
        assert_eq!(
            dialogs.press(&mut core, &mut stack, DialogButton::Continue, T),
            Some(DialogEffect::DeleteSave)
        );
        assert_eq!(stack.top(), Some(screen(DialogId::OpenGame)));
        assert_eq!(
            dialogs
                .saves()
                .selected_save(false)
                .map(|row| row.name.as_str()),
            Some("B.WLD")
        );
    }

    #[test]
    fn open_opens_the_chosen_save_and_a_file_without_journal_shows_the_note() {
        let mut core = FakeCore {
            without_journal: true,
            ..FakeCore::default()
        };
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        dialogs.saves_mut().set(vec![save("A.WLD", 20)], 0);
        dialogs.open(&mut core, &mut stack, DialogId::OpenGame, T);
        let effect = dialogs.press(&mut core, &mut stack, DialogButton::SaveOtherFile, T);
        assert_eq!(effect, Some(DialogEffect::ChooseWorldFile));
        dialogs.press(&mut core, &mut stack, DialogButton::Continue, T);
        assert_eq!(core.game_calls(), [Call::Open(vec![1, 2])]);
        assert_eq!(stack.screens(), [ScreenId::Dialog(DialogId::NoJournal)]);
        let b = Chord::new(Control::Gamepad(GamepadButton::East));
        let answer = dialog_answer_for_chord(&BindingTable::default(), b);
        assert_eq!(answer, Some(DialogAnswer::Close));
        dialogs.answer(
            &mut core,
            &mut stack,
            DialogId::NoJournal,
            DialogAnswer::Close,
            T,
        );
        assert_eq!(stack.top(), None);

        core.view.dialog = lines(&["No es un mundo.", da_frontend::INFORMATION_KEYS]);
        dialogs.world_opened(&mut core, &mut stack, T);
        assert_eq!(
            stack.top(),
            None,
            "a file that is not a world gives the dialog of the core"
        );
    }

    #[test]
    fn the_dialog_of_the_core_shows_while_the_core_has_it_and_close_answers_cancel() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        core.view.dialog = lines(&["¿Seguro?", da_frontend::QUESTION_KEYS]);
        dialogs.follow_game(&mut core, &mut stack, T);
        assert_eq!(stack.top(), Some(screen(DialogId::GameMessage)));
        assert_eq!(dialogs.message_paragraphs(), ["¿Seguro?"]);
        let key = ScreenKey::down(KeyCode::KeyQ);
        dialogs.key(&mut core, &mut stack, DialogId::GameMessage, &key, T);
        assert_eq!(core.game_calls(), [Call::Answer(false)]);
        assert_eq!(stack.top(), None);

        core.view.dialog = lines(&["Fin."]);
        dialogs.follow_game(&mut core, &mut stack, T);
        core.view.dialog.clear();
        dialogs.follow_game(&mut core, &mut stack, T);
        assert_eq!(
            stack.top(),
            None,
            "the screen closes when the core closes its dialog"
        );
    }

    #[test]
    fn the_end_screens_open_after_the_last_text_and_close_with_a_new_game() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        core.view = view(Some(GameEnd::Won), true, &[], Some(183));
        dialogs.follow_game(&mut core, &mut stack, T);
        assert_eq!(stack.top(), None);
        core.view.text_open = false;
        dialogs.follow_game(&mut core, &mut stack, T);
        assert_eq!(stack.top(), Some(screen(DialogId::StoryComplete)));
        assert_eq!(dialogs.score(), Some(183));
        dialogs.press(&mut core, &mut stack, DialogButton::ReplayStory, T);
        assert_eq!(core.game_calls(), [Call::ReplayStory]);
        assert_eq!(stack.top(), None);

        // The replayed story runs: no end.
        core.view = GameView::default();
        dialogs.follow_game(&mut core, &mut stack, T);
        core.view = view(Some(GameEnd::Lost), false, &[], None);
        dialogs.follow_game(&mut core, &mut stack, T);
        assert_eq!(stack.top(), Some(screen(DialogId::GameOver)));
        core.view = GameView::default();
        dialogs.follow_game(&mut core, &mut stack, T);
        assert_eq!(stack.top(), None);
    }

    #[test]
    fn quit_and_replay_ask_first() {
        let mut core = FakeCore {
            can_save: true,
            ..FakeCore::default()
        };
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        for dialog in [DialogId::Quit, DialogId::Replay] {
            dialogs.open(&mut core, &mut stack, dialog, T);
            let effect = dialogs.press(&mut core, &mut stack, DialogButton::Close, T);
            assert_eq!((effect, stack.top()), (None, None), "Cancel of {dialog:?}");
            assert_eq!(core.game_calls(), []);
            dialogs.open(&mut core, &mut stack, dialog, T);
            dialogs.press(&mut core, &mut stack, DialogButton::SaveLink, T);
            assert_eq!(stack.top(), Some(screen(DialogId::SaveGame)), "{dialog:?}");
            stack.close_all(&mut core, T);
        }
        dialogs.open(&mut core, &mut stack, DialogId::Replay, T);
        let effect = dialogs.press(&mut core, &mut stack, DialogButton::Continue, T);
        assert_eq!(core.game_calls(), [Call::ReplayStory]);
        assert_eq!((effect, stack.top()), (None, None));
        dialogs.open(&mut core, &mut stack, DialogId::Quit, T);
        let effect = dialogs.press(&mut core, &mut stack, DialogButton::Continue, T);
        assert_eq!((effect, stack.top()), (Some(DialogEffect::Quit), None));
    }

    /// The window stays open behind the files screen: Cancel there comes back to it.
    #[test]
    fn the_game_files_window_asks_the_host_for_other_files() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        dialogs.open(&mut core, &mut stack, DialogId::GameFiles, T);
        let effect = dialogs.press(&mut core, &mut stack, DialogButton::Continue, T);
        assert_eq!(effect, Some(DialogEffect::ChangeFiles));
        assert_eq!(stack.top(), Some(screen(DialogId::GameFiles)));
        let effect = dialogs.press(&mut core, &mut stack, DialogButton::Close, T);
        assert_eq!((effect, stack.top()), (None, None));
        assert_eq!(core.game_calls(), []);
    }

    fn help_file() -> HelpFile {
        let topic = |title: &str, spans| Topic {
            title: title.to_owned(),
            paragraphs: vec![spans],
        };
        let link = |topic, popup| Span::Link {
            text: "x".to_owned(),
            topic: Some(topic),
            popup,
        };
        HelpFile {
            title: "Help".to_owned(),
            topics: vec![
                topic("Contents", vec![link(2, false), link(1, true)]),
                topic("Note", vec![text("A note.")]),
                topic("Weapons", vec![text("Use them.")]),
            ],
            pictures: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn help_moves_with_links_keys_and_buttons_and_close_hides_the_note_first() {
        let mut core = FakeCore {
            help: Some(help_file()),
            ..FakeCore::default()
        };
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        dialogs.open(&mut core, &mut stack, DialogId::Help, T);
        assert_eq!(dialogs.help().count(), 3);
        let link = DialogButton::HelpLink {
            topic: 2,
            popup: false,
        };
        dialogs.press(&mut core, &mut stack, link, T);
        assert_eq!(dialogs.help().topic(), 2);
        let key = |dialogs: &mut Dialogs, core: &mut FakeCore, stack: &mut ScreenStack, code| {
            dialogs.key(core, stack, DialogId::Help, &ScreenKey::down(code), T)
        };
        key(&mut dialogs, &mut core, &mut stack, KeyCode::Backspace);
        assert_eq!(dialogs.help().topic(), 0);
        let down = key(&mut dialogs, &mut core, &mut stack, KeyCode::ArrowDown);
        assert_eq!(
            down.effect,
            Some(DialogEffect::Scroll(PageScroll::LineDown))
        );
        let enter = key(&mut dialogs, &mut core, &mut stack, KeyCode::Enter);
        assert!(!enter.used, "Continue does nothing in the help");

        let popup = DialogButton::HelpLink {
            topic: 1,
            popup: true,
        };
        dialogs.press(&mut core, &mut stack, popup, T);
        assert_eq!(dialogs.help_note(), Some(1));
        key(&mut dialogs, &mut core, &mut stack, KeyCode::Escape);
        assert_eq!(dialogs.help_note(), None);
        assert_eq!(stack.top(), Some(screen(DialogId::Help)));
        key(&mut dialogs, &mut core, &mut stack, KeyCode::Escape);
        assert_eq!(stack.top(), None);
    }

    #[test]
    fn about_makes_its_notices_once() {
        let mut core = FakeCore::default();
        let mut stack = ScreenStack::new();
        let mut dialogs = Dialogs::new();
        assert_eq!(dialogs.notices(), "");
        dialogs.open(&mut core, &mut stack, DialogId::About, T);
        let first = dialogs.notices().to_owned();
        dialogs.answer(
            &mut core,
            &mut stack,
            DialogId::About,
            DialogAnswer::Close,
            T,
        );
        dialogs.open(&mut core, &mut stack, DialogId::About, T);
        assert_eq!(dialogs.notices(), first);
        assert_eq!(first, about_notices());
    }
}
