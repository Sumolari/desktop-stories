//! Model tests of Options: capture (rule R2), conflicts, focus in the popup, tabs, sliders,
//! links and accessibility names, with a fake core and a fake painter.

use std::time::Duration;

use da_frontend::{
    BindingTable, Chord, Language, LanguageChoice, Synthesizer, Toggle, Toggles, UiAction, Volume,
};
use da_input::{Control, ControlKind, KeyCode};

use super::*;
use crate::hud::{HudPainter, Symbol};
use crate::layout::{Layout, Viewport, compute_layout};
use crate::options::{BindingCore, OptionsTab, PadControl, PadState};
use crate::{DrawItem, RectF, TextMeasure, TextStyle};

/// The world seed that the Game tab shows.
const SEED: i32 = 123_456_789;

/// Text widths of half an em for each letter; symbols are 20 × 20 CSS px.
struct FakePainter;

impl TextMeasure for FakePainter {
    #[expect(clippy::cast_precision_loss, reason = "short test texts")]
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        text.chars().count() as f32 * style.size_px * 0.5
    }
}

impl HudPainter for FakePainter {
    fn symbol_size(&self, _symbol: &Symbol, scale: f32) -> (f32, f32) {
        (20.0 * scale, 20.0 * scale)
    }

    fn symbol(&self, _symbol: &Symbol, _rect: RectF, _scale: f32) -> Vec<DrawItem> {
        Vec::new()
    }
}

struct FakeCore {
    table: BindingTable,
    volumes: [u8; 3],
    difficulty: u16,
    tick: Duration,
    toggles: Toggles,
    debug: bool,
    synthesizer: Synthesizer,
    language: LanguageChoice,
    invincible: Option<bool>,
}

impl Default for FakeCore {
    fn default() -> Self {
        Self {
            table: BindingTable::default(),
            volumes: [100; 3],
            difficulty: 50,
            tick: Duration::from_millis(140),
            toggles: Toggles::default(),
            debug: false,
            synthesizer: Synthesizer::Modern,
            language: LanguageChoice::Automatic,
            invincible: None,
        }
    }
}

impl BindingCore for FakeCore {
    fn binding_table(&self) -> &BindingTable {
        &self.table
    }

    fn set_ui_binding(&mut self, action: UiAction, chords: &[Chord]) {
        self.table.set(action, chords);
    }

    fn reset_ui_binding(&mut self, action: UiAction) {
        self.table.reset(action);
    }

    fn reset_ui_bindings(&mut self) {
        self.table.reset_all();
    }
}

impl OptionsCore for FakeCore {
    fn volume(&self, control: Volume) -> u8 {
        let at = Volume::CONTROLS
            .iter()
            .position(|&c| c == control)
            .unwrap_or(0);
        self.volumes[at]
    }

    fn set_volume(&mut self, control: Volume, percent: u8) {
        let at = Volume::CONTROLS
            .iter()
            .position(|&c| c == control)
            .unwrap_or(0);
        self.volumes[at] = percent;
    }

    fn difficulty(&self) -> u16 {
        self.difficulty
    }

    fn set_difficulty(&mut self, difficulty: u16) {
        self.difficulty = difficulty;
    }

    fn tick_length(&self) -> Duration {
        self.tick
    }

    fn set_tick_length(&mut self, length: Duration) {
        self.tick = length;
    }

    fn toggles(&self) -> Toggles {
        self.toggles
    }

    fn set_toggle(&mut self, toggle: Toggle, on: bool) {
        self.toggles.set(toggle, on);
    }

    fn debug_mode(&self) -> bool {
        self.debug
    }

    fn synthesizer(&self) -> Synthesizer {
        self.synthesizer
    }

    /// No driver files: the Windows synthesizers cannot play.
    fn synthesizers(&self) -> Vec<Synthesizer> {
        vec![Synthesizer::Modern, Synthesizer::Simple]
    }

    fn set_synthesizer(&mut self, synthesizer: Synthesizer) {
        self.synthesizer = synthesizer;
    }

    fn language_choice(&self) -> LanguageChoice {
        self.language
    }

    fn set_language_choice(&mut self, choice: LanguageChoice) {
        self.language = choice;
    }

    fn invincible(&self) -> Option<bool> {
        self.invincible
    }
}

fn layout(width: f64, height: f64) -> Layout {
    compute_layout(Viewport::new(width, height, 1.0))
}

fn build_at(page: &mut OptionsPage, core: &FakeCore, layout: &Layout) -> PageOut {
    build_with(page, core, layout, true)
}

/// [`build_at`]; `files`: the player can give the game files.
fn build_with(page: &mut OptionsPage, core: &FakeCore, layout: &Layout, files: bool) -> PageOut {
    build_connected(page, core, layout, files, None)
}

/// [`build_with`] with the gamepad `connected`.
fn build_connected(
    page: &mut OptionsPage,
    core: &FakeCore,
    layout: &Layout,
    files: bool,
    connected: Option<PadFamily>,
) -> PageOut {
    let placement = crate::dialogs::dialog_placement(Some(layout.options_popup));
    let ctx = SheetCtx {
        layout,
        painter: &FakePainter,
        placement,
        focus: None,
        hover: None,
        continue_prompt: None,
        back_prompt: None,
        second_prompt: None,
        focus_look: None,
        hologram: false,
    };
    let values = OptionsValues::read(core);
    page.build(&OptionsView {
        sheet: &ctx,
        values: &values,
        table: &core.table,
        key_style: KeyStyle::Names,
        input: InputKind::Mouse,
        connected,
        sound_font_note: None,
        automatic_language: Language::English,
        seed: Some(SEED),
        jedi_items: "Blaster, Mine × 5",
        copy: true,
        copied: false,
        files,
        share: false,
        app_icon: true,
        quit: true,
        minimize: true,
        opener: None,
    })
}

fn build(page: &mut OptionsPage, core: &FakeCore) -> PageOut {
    build_at(page, core, &layout(1440.0, 900.0))
}

fn open(core: &FakeCore) -> (OptionsPage, PageOut) {
    let mut page = OptionsPage::new();
    page.reset();
    let out = build(&mut page, core);
    (page, out)
}

fn find(node: &A11yNode, id: WidgetId) -> Option<&A11yNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}

fn find_role<'a>(node: &'a A11yNode, role: A11yRole, out: &mut Vec<&'a A11yNode>) {
    if node.role == role {
        out.push(node);
    }
    for child in &node.children {
        find_role(child, role, out);
    }
}

fn go_to_tab(page: &mut OptionsPage, core: &mut FakeCore, tab: OptionsTab) -> PageOut {
    let index = tabs(core.debug)
        .iter()
        .position(|&t| t == tab)
        .expect("the tab");
    let id = WidgetId(ids::TAB_FIRST + index as u64);
    assert_eq!(
        page.click(core, id, PointF::new(0.0, 0.0)),
        OptionsInput::Used
    );
    build(page, core)
}

#[test]
fn the_focus_starts_on_the_selected_tab_and_tab_goes_around_in_the_popup() {
    let core = FakeCore::default();
    let (mut page, out) = open(&core);
    let sound = WidgetId(ids::TAB_FIRST);
    assert_eq!(out.focus, Some(sound));
    let order = page.focus_order().to_vec();
    assert_eq!(order.first(), Some(&ids::CLOSE));
    assert_eq!(order.get(1), Some(&sound));
    let mut core = core;
    for _ in 0..order.len() {
        page.key(&mut core, &ScreenKey::down(KeyCode::Tab));
    }
    assert_eq!(page.focus(), Some(sound), "Tab goes around");
    page.key(&mut core, &ScreenKey::down(KeyCode::Tab).with_shift());
    assert_eq!(page.focus(), Some(ids::CLOSE), "Shift+Tab goes back");
    page.key(&mut core, &ScreenKey::down(KeyCode::Tab).with_shift());
    assert_eq!(
        page.focus(),
        order.last().copied(),
        "and around to the last link"
    );
}

#[test]
fn arrows_on_the_tabs_change_the_tab_and_the_debug_tab_shows_only_in_debug_mode() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    page.key(&mut core, &ScreenKey::down(KeyCode::ArrowRight));
    assert_eq!(page.logic().tab, OptionsTab::Game);
    page.key(&mut core, &ScreenKey::down(KeyCode::ArrowLeft));
    page.key(&mut core, &ScreenKey::down(KeyCode::ArrowLeft));
    assert_eq!(
        page.logic().tab,
        OptionsTab::Controls,
        "around, no Debug tab"
    );
    let out = build(&mut page, &core);
    let mut tabs_found = Vec::new();
    find_role(&out.node, A11yRole::Tab, &mut tabs_found);
    let names: Vec<_> = tabs_found.iter().filter_map(|t| t.name.clone()).collect();
    assert_eq!(names, ["Sound", "Game", "Controls"]);
    let selected: Vec<_> = tabs_found.iter().map(|t| t.selected).collect();
    assert_eq!(selected, [Some(false), Some(false), Some(true)]);

    core.debug = true;
    let out = build(&mut page, &core);
    let mut tabs_found = Vec::new();
    find_role(&out.node, A11yRole::Tab, &mut tabs_found);
    assert_eq!(tabs_found.len(), 4);
    assert_eq!(tabs_found[3].name.as_deref(), Some("Debug"));
}

#[test]
fn the_accessibility_tree_names_the_sliders_and_switches() {
    let mut core = FakeCore::default();
    let (mut page, out) = open(&core);
    let dialog = &out.node;
    assert_eq!(dialog.role, A11yRole::Dialog);
    assert_eq!(dialog.name.as_deref(), Some("Settings"));
    let panel = find(dialog, ids::PANEL).expect("the tab panel");
    assert_eq!(panel.role, A11yRole::TabPanel);
    assert!(panel.scrollable);
    let mut sliders = Vec::new();
    find_role(dialog, A11yRole::Slider, &mut sliders);
    let names: Vec<_> = sliders.iter().filter_map(|s| s.name.clone()).collect();
    assert_eq!(names, ["Overall volume", "Music", "Effects"]);
    assert!(matches!(
        sliders[0].value,
        Some(A11yValue::Number { value, max, .. }) if (value - 100.0).abs() < 1e-9 && (max - 100.0).abs() < 1e-9
    ));
    let close = find(dialog, ids::CLOSE).expect("the close button");
    assert_eq!(close.name.as_deref(), Some("Close settings"));

    let out = go_to_tab(&mut page, &mut core, OptionsTab::Game);
    let mut switches = Vec::new();
    find_role(&out.node, A11yRole::Switch, &mut switches);
    let names: Vec<_> = switches.iter().filter_map(|s| s.name.clone()).collect();
    assert_eq!(names, ["Smooth movement", "Complete animations"]);
    assert_eq!(switches[1].toggled, Some(false));
    let speed = find(&out.node, ids::SPEED).expect("the speed slider");
    assert!(matches!(
        speed.value,
        Some(A11yValue::Number { max, step, .. }) if (max - 100.0).abs() < 1e-9 && (step - 10.0).abs() < 1e-9
    ));
}

#[test]
fn sliders_switches_and_choices_write_to_the_core() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    let overall = WidgetId(ids::VOLUME_FIRST);
    page.a11y_action(&mut core, &A11yAction::Focus(overall));
    page.key(&mut core, &ScreenKey::down(KeyCode::ArrowLeft));
    assert_eq!(core.volumes[0], 99);
    page.a11y_action(
        &mut core,
        &A11yAction::SetValue {
            id: overall,
            value: 40.0,
        },
    );
    assert_eq!(core.volumes[0], 40);

    let out = go_to_tab(&mut page, &mut core, OptionsTab::Game);
    let before = core.tick;
    page.a11y_action(&mut core, &A11yAction::Increment(ids::SPEED));
    assert!(core.tick < before, "faster is a shorter tick");
    page.a11y_action(&mut core, &A11yAction::Increment(ids::DIFFICULTY));
    assert_eq!(core.difficulty, 51);
    let smooth = TOGGLES
        .iter()
        .position(|info| info.toggle == Toggle::SmoothMovement)
        .expect("smooth movement");
    page.a11y_action(
        &mut core,
        &A11yAction::Activate(WidgetId(ids::TOGGLE_FIRST + smooth as u64)),
    );
    assert!(core.toggles.is_on(Toggle::SmoothMovement));
    // A click on the slider track sets the value under the pointer.
    let track = out
        .hits
        .iter()
        .find(|region| region.id == ids::DIFFICULTY)
        .map(|region| region.shape)
        .expect("the difficulty track");
    let crate::hit::HitShape::Rect(rect) = track else {
        panic!("a rect");
    };
    #[expect(clippy::cast_precision_loss, reason = "screen sizes")]
    let right = PointF::new((rect.x + rect.width.cast_signed()) as f32, rect.y as f32);
    page.click(&mut core, ids::DIFFICULTY, right);
    assert_eq!(core.difficulty, *DIFFICULTY.end());
}

#[test]
fn the_link_to_the_game_files_shows_where_the_player_gives_them() {
    let core = FakeCore::default();
    let (mut page, _) = open(&core);
    let link = WidgetId(ids::LINK_FIRST + 5);
    for files in [true, false] {
        let out = build_with(&mut page, &core, &layout(1440.0, 900.0), files);
        assert_eq!(find(&out.node, link).is_some(), files);
    }
}

#[test]
fn the_links_open_the_dialogs_and_close_closes() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    let help = WidgetId(ids::LINK_FIRST + 3);
    assert_eq!(
        page.click(&mut core, help, PointF::new(0.0, 0.0)),
        OptionsInput::Open(DialogId::Help)
    );
    assert_eq!(
        page.click(&mut core, ids::CLOSE, PointF::new(0.0, 0.0)),
        OptionsInput::Close
    );
    assert_eq!(
        page.key(&mut core, &ScreenKey::down(KeyCode::Escape)),
        OptionsInput::Close
    );
}

const NOWHERE: PointF = PointF::new(0.0, 0.0);

/// The page of `action`, after a click on its row.
fn page_of(action: UiAction) -> (FakeCore, OptionsPage) {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    go_to_tab(&mut page, &mut core, OptionsTab::Controls);
    page.click(&mut core, editor::row_id(action), NOWHERE);
    assert_eq!(page.logic().editing(), Some(action));
    build(&mut page, &core);
    (core, page)
}

fn tap(page: &mut OptionsPage, core: &mut FakeCore, key: KeyCode) -> OptionsInput {
    let input = page.key(core, &ScreenKey::down(key));
    page.key(core, &ScreenKey::up(key));
    build(page, core);
    input
}

fn key_chord(code: KeyCode) -> Chord {
    Chord::new(Control::Key(code))
}

#[test]
fn a_key_capture_eats_its_press_down_repeat_and_up() {
    let (mut core, mut page) = page_of(UiAction::Interact);
    assert_eq!(page.focus(), Some(ids::ADD_KEY));
    page.click(&mut core, ids::ADD_KEY, NOWHERE);
    assert_eq!(page.context(), ScreenContext::Capture);
    let out = build(&mut page, &core);
    assert_eq!(out.focus, None, "the next key is not for a button");
    assert!(find(&out.node, ids::CANCEL_WAIT).is_some());
    assert!(find(&out.node, ids::ADD_PAD).is_none());
    page.key(&mut core, &ScreenKey::down(KeyCode::KeyK));
    let k = key_chord(KeyCode::KeyK);
    assert!(core.table.chords(UiAction::Interact).contains(&k));
    assert_eq!(page.context(), ScreenContext::Options);
    assert_eq!(page.focus(), Some(ids::DONE));
    // The repeat and the release go nowhere, also after Options closed.
    let repeat = ScreenKey {
        repeat: true,
        ..ScreenKey::down(KeyCode::KeyK)
    };
    assert_eq!(page.key(&mut core, &repeat), OptionsInput::Used);
    page.hidden();
    assert!(page.eats_key(&mut core, &repeat));
    assert!(page.eats_key(&mut core, &ScreenKey::up(KeyCode::KeyK)));
    assert!(!page.eats_key(&mut core, &ScreenKey::down(KeyCode::KeyK)));
}

#[test]
fn enter_that_starts_a_capture_does_not_end_it() {
    let (mut core, mut page) = page_of(UiAction::Attack);
    page.key(&mut core, &ScreenKey::down(KeyCode::Enter));
    assert!(page.logic().capture.is_capturing());
    page.key(&mut core, &ScreenKey::up(KeyCode::Enter));
    assert!(
        page.logic().capture.is_capturing(),
        "the release of Enter is not a chord"
    );
    tap(&mut page, &mut core, KeyCode::Escape);
    assert!(!page.logic().capture.is_capturing());
    assert_eq!(page.logic().editing(), Some(UiAction::Attack));
    assert_eq!(page.focus(), Some(ids::ADD_KEY));
}

#[test]
fn a_gamepad_capture_eats_its_button_until_the_release() {
    let (mut core, mut page) = page_of(UiAction::Help);
    let rest = PadState {
        buttons: vec![false; 17],
        axes: vec![0.0; 4],
    };
    assert_eq!(page.gamepad(&mut core, 0, &rest, false), []);
    page.click(&mut core, ids::ADD_PAD, NOWHERE);
    assert!(page.capturing_gamepad());
    let mut pressed = rest.clone();
    pressed.buttons[8] = true;
    let eaten = [PadControl::Button(8)];
    assert_eq!(page.gamepad(&mut core, 0, &pressed, false), eaten);
    assert!(!page.capturing_gamepad());
    let out = build(&mut page, &core);
    assert_eq!(out.node.id, ids::QUESTION);
    assert_eq!(page.gamepad(&mut core, 0, &pressed, false), eaten, "held");
    assert_eq!(page.gamepad(&mut core, 0, &rest, false), []);
}

/// The question is the only thing that the player can use while it shows.
#[test]
fn a_key_with_another_use_asks_and_undo_is_beside_the_rows() {
    let (mut core, mut page) = page_of(UiAction::Attack);
    let first = core.table.clone();
    page.click(&mut core, ids::ADD_KEY, NOWHERE);
    tap(&mut page, &mut core, KeyCode::KeyF);
    let out = build(&mut page, &core);
    assert!(out.question.is_some());
    assert_eq!(out.focus, Some(ids::QUESTION_CANCEL));
    let answers = [ids::QUESTION_RED, ids::QUESTION_OTHER, ids::QUESTION_CANCEL];
    assert_eq!(page.focus_order(), answers);
    assert!(
        out.hits
            .iter()
            .all(|hit| hit.id == ids::QUESTION || answers.contains(&hit.id))
    );
    page.next_tab(&mut core, true);
    assert_eq!(page.logic().tab, OptionsTab::Controls);
    tap(&mut page, &mut core, KeyCode::ArrowUp);
    assert_eq!(page.focus(), Some(ids::QUESTION_OTHER));
    page.activate_focus(&mut core);
    assert!(page.logic().capture.is_capturing(), "another key");
    tap(&mut page, &mut core, KeyCode::KeyF);
    tap(&mut page, &mut core, KeyCode::Escape);
    assert_eq!(page.focus(), Some(ids::ADD_KEY));
    assert_eq!(core.table, first);

    page.click(&mut core, ids::ADD_KEY, NOWHERE);
    tap(&mut page, &mut core, KeyCode::KeyF);
    page.click(&mut core, ids::QUESTION_RED, NOWHERE);
    build(&mut page, &core);
    assert_eq!(page.focus(), Some(ids::DONE));
    page.activate_focus(&mut core);
    let out = build(&mut page, &core);
    let row = editor::row_id(UiAction::Attack);
    assert_eq!(out.focus, Some(row));
    let shown = page.places.iter().find(|place| place.id == row);
    let shown = shown.expect("the row");
    assert!(shown.top >= page.scroll.offset());
    assert!(shown.bottom <= page.scroll.offset() + page.area.height);
    let lost = find(&out.node, editor::row_id(UiAction::UseItem)).expect("the other row");
    assert_eq!(
        lost.description.as_deref(),
        Some("No key. Choose one here.")
    );
    tap(&mut page, &mut core, KeyCode::ArrowRight);
    assert_eq!(page.focus(), Some(ids::UNDO));
    page.activate_focus(&mut core);
    let out = build(&mut page, &core);
    assert_eq!((out.focus, &core.table), (Some(row), &first));
    assert!(find(&out.node, ids::UNDO).is_none());
}

#[test]
fn the_page_of_an_action_goes_up_and_down_over_all_its_buttons() {
    let (mut core, mut page) = page_of(UiAction::Attack);
    page.click(&mut core, ids::ADD_KEY, NOWHERE);
    tap(&mut page, &mut core, KeyCode::KeyK);
    let mut down = Vec::new();
    page.focus = Some(ids::BACK);
    for _ in 0..4 {
        down.push(page.focus().expect("a focus").0);
        tap(&mut page, &mut core, KeyCode::ArrowDown);
    }
    let kinds = [
        ids::BACK.0,
        ids::KEY_CHIP_FIRST,
        ids::PAD_CHIP_FIRST,
        ids::RESET_ONE.0,
    ];
    assert_eq!(down, kinds);
    for _ in 0..5 {
        tap(&mut page, &mut core, KeyCode::ArrowUp);
    }
    assert_eq!(page.focus(), Some(ids::BACK));
    assert_eq!(page.back(&core), OptionsInput::Used);
    assert_eq!(page.focus(), Some(editor::row_id(UiAction::Attack)));
    assert_eq!(page.back(&core), OptionsInput::Close);
}

#[test]
fn the_last_key_can_go_and_a_reset_brings_the_first_ones() {
    let (mut core, mut page) = page_of(UiAction::Attack);
    let keys = core
        .table
        .chords_of_kind(UiAction::Attack, ControlKind::Keyboard)
        .count();
    for _ in 0..keys {
        page.click(&mut core, WidgetId(ids::KEY_CHIP_FIRST), NOWHERE);
        build(&mut page, &core);
    }
    assert_eq!(page.focus(), Some(ids::ADD_KEY));
    let out = build(&mut page, &core);
    let mut labels = Vec::new();
    find_role(&out.node, A11yRole::Label, &mut labels);
    let texts: Vec<_> = labels.iter().filter_map(|l| l.name.as_deref()).collect();
    assert!(texts.contains(&"No key"), "{texts:?}");
    assert!(texts.contains(&"You can still attack with the gamepad."));
    page.click(&mut core, ids::RESET_ONE, NOWHERE);
    build(&mut page, &core);
    page.click(&mut core, ids::QUESTION_RED, NOWHERE);
    let out = build(&mut page, &core);
    assert_eq!(out.focus, Some(ids::DONE));
    assert!(core.table.is_default(UiAction::Attack));
    let reset = find(&out.node, ids::RESET_ONE).expect("the button");
    assert!(reset.disabled, "nothing to reset");
}

/// Esc and the Menu button open Settings, whatever the player changes.
#[test]
fn the_fixed_controls_of_settings_have_no_cross() {
    let (mut core, mut page) = page_of(UiAction::Options);
    let escape = WidgetId(ids::KEY_CHIP_FIRST);
    let out = build(&mut page, &core);
    assert!(find(&out.node, escape).is_none());
    page.click(&mut core, escape, NOWHERE);
    let chords = core.table.chords(UiAction::Options);
    assert!(chords.contains(&key_chord(KeyCode::Escape)));
}

#[test]
fn close_asks_when_an_action_lost_all_its_controls() {
    let (mut core, mut page) = page_of(UiAction::Help);
    while !core.table.chords(UiAction::Help).is_empty() {
        page.click(&mut core, WidgetId(ids::KEY_CHIP_FIRST), NOWHERE);
        page.click(&mut core, WidgetId(ids::PAD_CHIP_FIRST), NOWHERE);
    }
    tap(&mut page, &mut core, KeyCode::Escape);
    let close = page.click(&mut core, ids::CLOSE, NOWHERE);
    assert_eq!(close, OptionsInput::Used);
    let out = build(&mut page, &core);
    assert_eq!(out.focus, Some(ids::QUESTION_CANCEL));
    let escape = tap(&mut page, &mut core, KeyCode::Escape);
    assert_eq!(escape, OptionsInput::Used, "back to the list");
    page.click(&mut core, ids::CLOSE, NOWHERE);
    let keep = page.click(&mut core, ids::QUESTION_CANCEL, NOWHERE);
    assert_eq!(keep, OptionsInput::Close);
    assert_eq!(core.table.chords(UiAction::Help), []);
}

#[test]
fn a_conflict_shows_in_the_row_and_reset_all_clears_it_after_a_question() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    let mut interact = core.table.chords(UiAction::Interact).to_vec();
    interact.push(key_chord(KeyCode::Space));
    core.table.set(UiAction::Interact, &interact);
    let out = go_to_tab(&mut page, &mut core, OptionsTab::Controls);
    let row = editor::row_id(UiAction::Interact);
    let node = find(&out.node, row).expect("the row");
    let description = node.description.clone().expect("a conflict");
    assert!(
        description.starts_with("Same control as: "),
        "{description}"
    );
    page.click(&mut core, ids::RESET_ALL, NOWHERE);
    build(&mut page, &core);
    assert!(!core.table.is_default(UiAction::Interact));
    page.click(&mut core, ids::QUESTION_RED, NOWHERE);
    let out = build(&mut page, &core);
    let node = find(&out.node, row).expect("the row");
    assert_eq!(node.description, None);
    assert!(core.table.is_default(UiAction::Interact));
}

/// The user (2026-12-22): Controls named a Siri Remote "unknown controller".
#[test]
fn the_controls_tab_names_a_siri_remote() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    go_to_tab(&mut page, &mut core, OptionsTab::Controls);
    for remote in [PadFamily::SiriRemote, PadFamily::SiriRemoteTouch] {
        let out = build_connected(&mut page, &core, &layout(1440.0, 900.0), true, Some(remote));
        let named = out.part.items.iter().any(|item| {
            matches!(item, DrawItem::Text(line)
                if line.spans.iter().any(|span| span.text.contains("Siri Remote")))
        });
        assert!(named, "{remote:?}");
    }
}

/// The user (2026-12-22): all buttons of Options have one size, the size of a dialog
/// button, and on a TV they grow with the sheet, to read from a sofa.
#[test]
fn all_buttons_have_one_size_that_grows_on_a_tv() {
    fn heights(node: &A11yNode, out: &mut Vec<u32>) {
        // The rows of the table of controls are as high as their content.
        let cell = editor::is_row(node.id);
        if matches!(node.role, A11yRole::Button | A11yRole::Radio)
            && !cell
            && let Some(bounds) = node.bounds
        {
            out.push(bounds.height);
        }
        for child in &node.children {
            heights(child, out);
        }
    }
    let mut core = FakeCore {
        debug: true,
        ..FakeCore::default()
    };
    let mut sizes = Vec::new();
    for tv in [false, true] {
        let layout = compute_layout(Viewport::new(1920.0, 1080.0, 1.0).with_tv(tv));
        let mut all = Vec::new();
        for tab in tabs(true) {
            let (mut page, _) = open(&core);
            go_to_tab(&mut page, &mut core, *tab);
            let out = build_at(&mut page, &core, &layout);
            let panel = find(&out.node, ids::PANEL).expect("the tab panel");
            heights(panel, &mut all);
        }
        all.sort_unstable();
        all.dedup();
        // One size, with 1 px for the rounding of the edges to whole pixels.
        assert!(
            all[all.len() - 1] - all[0] <= 1,
            "tv {tv}: button heights {all:?}"
        );
        sizes.push(all[0]);
    }
    assert!(
        sizes[1] * 10 >= sizes[0] * 15,
        "a TV button ({}) is larger than a desk button ({})",
        sizes[1],
        sizes[0]
    );
}

/// The user (2026-12-22): on a TV the panel was taller than its content. The sheet
/// counts its height in TV units, so the room under the content grew by the TV scale.
#[test]
fn on_a_tv_the_panel_ends_under_its_content() {
    fn lowest(node: &A11yNode) -> i32 {
        node.children
            .iter()
            .map(lowest)
            .chain(
                node.bounds
                    .map(|b| b.y + i32::try_from(b.height).expect("a height")),
            )
            .max()
            .unwrap_or(0)
    }
    let core = FakeCore::default();
    let mut page = OptionsPage::new();
    page.reset();
    let tv = compute_layout(Viewport::new(1920.0, 1080.0, 1.0).with_tv(true));
    let out = build_at(&mut page, &core, &tv);
    let dialog = out.node.bounds.expect("the dialog bounds");
    let bottom = dialog.y + i32::try_from(dialog.height).expect("a height");
    let panel = find(&out.node, ids::PANEL).expect("the tab panel");
    let content = panel.children.iter().map(lowest).max().expect("rows");
    assert!(
        content < bottom && bottom - content < 80,
        "room under the content: {}",
        bottom - content
    );
}

#[test]
fn a_small_viewport_gets_the_bottom_sheet() {
    let core = FakeCore::default();
    let mut page = OptionsPage::new();
    page.reset();
    let small = layout(390.0, 844.0);
    let out = build_at(&mut page, &core, &small);
    let bounds = out.node.bounds.expect("the panel bounds");
    assert_eq!(
        bounds.y + i32::try_from(bounds.height).expect("a height"),
        844
    );
    // The round top corners are in the screen.
    assert_eq!((bounds.x, bounds.width), (0, 390));
}

/// The user (2026-12-22): up and down go to the control above or below, as the screen
/// shows them, not to the next control of the same row.
#[test]
fn up_and_down_go_to_the_control_above_or_below() {
    let mut core = FakeCore {
        debug: true,
        ..FakeCore::default()
    };
    let (mut page, _) = open(&core);
    let mut grid = 0;
    for tab in tabs(true) {
        go_to_tab(&mut page, &mut core, *tab);
        let places = page.places.clone();
        for (direction, down) in [(FocusDirection::Down, true), (FocusDirection::Up, false)] {
            for place in &places {
                page.focus = Some(place.id);
                page.pad(&mut core, direction);
                let Some(next) = places
                    .iter()
                    .find(|p| Some(p.id) == page.focus && p.id != place.id)
                else {
                    continue;
                };
                let center = |p: &Focusable| f32::midpoint(p.left, p.right);
                let moved = if down {
                    next.top >= place.bottom - 1.0
                } else {
                    next.bottom <= place.top + 1.0
                };
                assert!(
                    moved || (down && next.top < place.top) || (!down && next.top > place.top),
                    "{tab:?} {direction:?} from {:?} went to {:?} in the same row",
                    place.id,
                    next.id
                );
                // In a grid, the move stays in the column.
                if moved
                    && (center(next) - center(place)).abs() < 1.0
                    && next.right - next.left < place.right - place.left + 1.0
                    && place.right - place.left < 400.0
                {
                    grid += 1;
                }
            }
        }
    }
    assert!(grid > 0, "some moves stay in a column of a grid");
}

#[test]
fn the_debug_tab_has_the_debug_panel_switches_and_tools() {
    let mut core = FakeCore {
        debug: true,
        ..FakeCore::default()
    };
    let (mut page, _) = open(&core);
    let out = go_to_tab(&mut page, &mut core, OptionsTab::Debug);
    let mut switches = Vec::new();
    find_role(&out.node, A11yRole::Switch, &mut switches);
    let names: Vec<_> = switches.iter().filter_map(|s| s.name.clone()).collect();
    assert_eq!(
        names,
        ["Frame statistics", "Windows 95 music", "Zone border lines",]
    );
    assert_eq!(
        page.click(
            &mut core,
            WidgetId(ids::EXAMPLE_FIRST),
            PointF::new(0.0, 0.0)
        ),
        OptionsInput::DebugTool {
            name: "debug-world".to_owned(),
            close: true
        }
    );
    let example = find(&out.node, WidgetId(ids::EXAMPLE_FIRST + 1)).expect("an example");
    assert!(example.disabled, "no core function yet");
    let tool = find(&out.node, WidgetId(ids::TOOL_FIRST)).expect("a debug tool");
    assert_eq!(tool.name.as_deref(), Some("next-weapon"));
    assert!(
        find(&out.node, WidgetId(ids::SYNTH_FIRST)).is_none(),
        "Windows 3.11 needs its driver file"
    );
}

/// The synthesizer choice is a debug tool: a radio group of the synthesizers that can play,
/// in the Debug tab, and not in the Sound tab.
#[test]
fn the_debug_tab_has_the_choice_of_the_synthesizers_that_can_play() {
    let mut core = FakeCore {
        debug: true,
        ..FakeCore::default()
    };
    let (mut page, _) = open(&core);
    let synth_group = |node: &A11yNode| {
        let mut groups = Vec::new();
        find_role(node, A11yRole::RadioGroup, &mut groups);
        groups
            .iter()
            .any(|group| group.name.as_deref() == Some("Music synthesizer"))
    };
    let out = go_to_tab(&mut page, &mut core, OptionsTab::Sound);
    assert!(!synth_group(&out.node));
    let out = go_to_tab(&mut page, &mut core, OptionsTab::Debug);
    assert!(synth_group(&out.node));
    let index = |synthesizer| {
        Synthesizer::ALL
            .iter()
            .position(|&s| s == synthesizer)
            .unwrap()
    };
    for (synthesizer, shown) in [
        (Synthesizer::Windows3, false),
        (Synthesizer::Windows95, false),
        (Synthesizer::Modern, true),
        (Synthesizer::Simple, true),
    ] {
        let id = WidgetId(ids::SYNTH_FIRST + index(synthesizer) as u64);
        assert_eq!(find(&out.node, id).is_some(), shown, "{synthesizer:?}");
    }
    let simple = WidgetId(ids::SYNTH_FIRST + index(Synthesizer::Simple) as u64);
    page.click(&mut core, simple, PointF::new(0.0, 0.0));
    assert_eq!(core.synthesizer, Synthesizer::Simple);
}

/// A27: the button symbols are a radio group; each family is a radio, and the shown family
/// is the checked one.
#[test]
fn the_button_symbols_are_a_radio_group() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    let out = go_to_tab(&mut page, &mut core, OptionsTab::Controls);
    let mut groups = Vec::new();
    find_role(&out.node, A11yRole::RadioGroup, &mut groups);
    let group = groups
        .iter()
        .find(|group| group.name.as_deref() == Some("Button symbols"))
        .expect("the radio group");
    assert_ne!(group.children.len(), 0);
    assert!(
        group
            .children
            .iter()
            .all(|radio| radio.role == A11yRole::Radio && radio.toggled.is_some())
    );
    let checked = group
        .children
        .iter()
        .filter(|radio| radio.toggled == Some(true))
        .count();
    assert_eq!(checked, 1);
}

/// The Game tab shows the world seed with all 10 digits (leading zeros too) and a Copy
/// button, which asks the host to copy the same digits.
#[test]
fn the_game_tab_shows_the_world_seed_with_a_copy_button() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    let out = go_to_tab(&mut page, &mut core, OptionsTab::Game);
    let copy = find(&out.node, ids::COPY_SEED).expect("the Copy button");
    assert_eq!(copy.name.as_deref(), Some("Copy seed"));
    let mut labels = Vec::new();
    find_role(&out.node, A11yRole::Label, &mut labels);
    assert!(
        labels
            .iter()
            .filter_map(|label| label.name.as_deref())
            .any(|name| name.contains("0123456789")),
        "the seed shows"
    );
    assert_eq!(
        page.click(&mut core, ids::COPY_SEED, PointF::new(0.0, 0.0)),
        OptionsInput::Copy("0123456789".to_owned())
    );
}

/// The Game tab has the Language choices: the language of the system (with its name), and
/// each language with its own name. A click saves the choice.
#[test]
fn the_game_tab_chooses_the_language() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    let out = go_to_tab(&mut page, &mut core, OptionsTab::Game);
    let mut groups = Vec::new();
    find_role(&out.node, A11yRole::RadioGroup, &mut groups);
    let group = groups
        .iter()
        .find(|group| group.name.as_deref() == Some("Language"))
        .expect("the Language radio group");
    let names: Vec<_> = group
        .children
        .iter()
        .map(|choice| (choice.name.as_deref(), choice.toggled))
        .collect();
    assert_eq!(
        names,
        [
            (Some("Automatic (English)"), Some(true)),
            (Some("English"), Some(false)),
            (Some("Español"), Some(false)),
        ]
    );
    let spanish = WidgetId(ids::LANGUAGE_FIRST + 2);
    page.click(&mut core, spanish, PointF::new(0.0, 0.0));
    assert_eq!(core.language, LanguageChoice::Fixed(Language::Spanish));
}

/// The Game tab shows the cheats only in a game that has them.
#[test]
fn the_cheats_show_only_in_yoda_stories() {
    let layout = layout(1440.0, 900.0);
    let mut core = FakeCore::default();
    let mut page = OptionsPage::new();
    page.set_tab(OptionsTab::Game);
    let _ = build_at(&mut page, &core, &layout);
    assert!(!page.focus_order().contains(&ids::INVINCIBLE));
    assert_eq!(
        page.activate(&mut core, ids::INVINCIBLE),
        OptionsInput::Unused
    );

    core.invincible = Some(false);
    let _ = build_at(&mut page, &core, &layout);
    let order = page.focus_order();
    assert!(order.contains(&ids::INVINCIBLE) && order.contains(&ids::JEDI_ITEMS));
    assert_eq!(
        page.activate(&mut core, ids::INVINCIBLE),
        OptionsInput::Cheat(Cheat::Invincible(true))
    );
    core.invincible = Some(true);
    assert_eq!(
        page.activate(&mut core, ids::INVINCIBLE),
        OptionsInput::Cheat(Cheat::Invincible(false))
    );
    assert_eq!(
        page.activate(&mut core, ids::JEDI_ITEMS),
        OptionsInput::Cheat(Cheat::JediItems)
    );
}
