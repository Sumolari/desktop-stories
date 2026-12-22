//! Model tests of Options: capture (rule R2), conflicts, focus in the popup, tabs, sliders,
//! links and accessibility names, with a fake core and a fake painter.

use std::time::Duration;

use da_frontend::{
    BindingTable, Chord, Language, LanguageChoice, Synthesizer, Toggle, Toggles, UiAction, Volume,
};
use da_input::{Control, ControlKind, GamepadButton, KeyCode};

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
            language: LanguageChoice::System,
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
}

fn layout(width: f64, height: f64) -> Layout {
    compute_layout(Viewport::new(width, height, 1.0))
}

fn build_at(page: &mut OptionsPage, core: &FakeCore, layout: &Layout) -> PageOut {
    build_with(page, core, layout, true)
}

/// [`build_at`]; `files`: the player can give the game files.
fn build_with(page: &mut OptionsPage, core: &FakeCore, layout: &Layout, files: bool) -> PageOut {
    let placement = crate::dialogs::dialog_placement(Some(layout.options_popup));
    let ctx = SheetCtx {
        layout,
        painter: &FakePainter,
        placement,
        focus: None,
        continue_prompt: None,
        back_prompt: None,
        second_prompt: None,
        focus_look: None,
    };
    let values = OptionsValues::read(core);
    page.build(&OptionsView {
        sheet: &ctx,
        values: &values,
        table: &core.table,
        key_style: KeyStyle::Names,
        connected: None,
        sound_font_note: None,
        system_language: Language::English,
        seed: Some(SEED),
        copy: true,
        copied: false,
        files,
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

fn action_index(action: UiAction) -> u64 {
    UiAction::ALL
        .iter()
        .position(|&a| a == action)
        .expect("an action") as u64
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

#[test]
fn a_key_capture_eats_its_press_down_repeat_and_up() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    go_to_tab(&mut page, &mut core, OptionsTab::Controls);
    let cell = WidgetId(ids::KEY_CELL_FIRST + action_index(UiAction::Interact));
    page.click(&mut core, cell, PointF::new(0.0, 0.0));
    assert_eq!(page.context(), ScreenContext::Capture);
    let out = build(&mut page, &core);
    assert_eq!(
        find(&out.node, cell).and_then(|node| node.toggled),
        Some(true),
        "the cell waits"
    );
    // Esc while Options is on top would close it; during the capture it is a key like
    // the others, so use Q.
    assert_eq!(
        page.key(&mut core, &ScreenKey::down(KeyCode::KeyQ)),
        OptionsInput::Used
    );
    let q = Chord::new(Control::Key(KeyCode::KeyQ));
    assert_eq!(
        core.table
            .chords_of_kind(UiAction::Interact, ControlKind::Keyboard)
            .next(),
        Some(q)
    );
    assert_eq!(page.context(), ScreenContext::Options);
    // The repeat and the release go nowhere, also after Options closed.
    let repeat = ScreenKey {
        repeat: true,
        ..ScreenKey::down(KeyCode::KeyQ)
    };
    assert_eq!(page.key(&mut core, &repeat), OptionsInput::Used);
    page.hidden();
    assert!(page.eats_key(&mut core, &repeat));
    assert!(page.eats_key(&mut core, &ScreenKey::up(KeyCode::KeyQ)));
    assert!(!page.eats_key(&mut core, &ScreenKey::down(KeyCode::KeyQ)));
}

#[test]
fn enter_that_starts_a_capture_does_not_end_it() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    go_to_tab(&mut page, &mut core, OptionsTab::Controls);
    let cell = WidgetId(ids::KEY_CELL_FIRST + action_index(UiAction::Attack));
    page.a11y_action(&mut core, &A11yAction::Focus(cell));
    page.key(&mut core, &ScreenKey::down(KeyCode::Enter));
    assert!(page.logic().capture.is_capturing());
    page.key(&mut core, &ScreenKey::up(KeyCode::Enter));
    assert!(
        page.logic().capture.is_capturing(),
        "the release of Enter is not a chord"
    );
    page.key(&mut core, &ScreenKey::down(KeyCode::KeyJ));
    assert!(!page.logic().capture.is_capturing());
    assert!(
        core.table
            .chords(UiAction::Attack)
            .contains(&Chord::new(Control::Key(KeyCode::KeyJ)))
    );
}

#[test]
fn a_gamepad_capture_eats_its_button_until_the_release() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    go_to_tab(&mut page, &mut core, OptionsTab::Controls);
    let rest = PadState {
        buttons: vec![false; 17],
        axes: vec![0.0; 4],
    };
    assert_eq!(page.gamepad(&mut core, 0, &rest), Vec::<PadControl>::new());
    let cell = WidgetId(ids::PAD_CELL_FIRST + action_index(UiAction::Attack));
    page.click(&mut core, cell, PointF::new(0.0, 0.0));
    assert!(page.capturing_gamepad());
    let mut pressed = rest.clone();
    pressed.buttons[3] = true;
    assert_eq!(
        page.gamepad(&mut core, 0, &pressed),
        [PadControl::Button(3)]
    );
    assert!(!page.capturing_gamepad());
    let north = Chord::new(Control::Gamepad(GamepadButton::North));
    assert!(core.table.chords(UiAction::Attack).contains(&north));
    assert_eq!(
        page.gamepad(&mut core, 0, &pressed),
        [PadControl::Button(3)],
        "held"
    );
    assert_eq!(
        page.gamepad(&mut core, 0, &rest),
        Vec::<PadControl>::new(),
        "released"
    );
}

#[test]
fn a_conflict_shows_in_the_row_and_reset_clears_it() {
    let mut core = FakeCore::default();
    let (mut page, _) = open(&core);
    let attack = core.table.chords(UiAction::Attack).to_vec();
    let space = attack
        .iter()
        .copied()
        .find(|chord| matches!(chord.control, Control::Key(_)))
        .expect("a key of Attack");
    let mut interact = core.table.chords(UiAction::Interact).to_vec();
    interact.push(space);
    core.table.set(UiAction::Interact, &interact);
    let out = go_to_tab(&mut page, &mut core, OptionsTab::Controls);
    let row = WidgetId(ids::ROW_FIRST + action_index(UiAction::Interact));
    let node = find(&out.node, row).expect("the row");
    let description = node.description.clone().expect("a conflict");
    assert!(
        description.starts_with("Same control as: "),
        "{description}"
    );
    let reset = WidgetId(ids::RESET_FIRST + action_index(UiAction::Interact));
    assert!(
        find(&out.node, reset).is_some(),
        "a changed row has its reset button"
    );
    page.click(&mut core, reset, PointF::new(0.0, 0.0));
    let out = build(&mut page, &core);
    assert!(
        find(&out.node, row)
            .and_then(|n| n.description.clone())
            .is_none()
    );
    assert!(find(&out.node, reset).is_none());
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
    // The side borders are just out of the screen.
    assert!(bounds.x < 0 && bounds.x + i32::try_from(bounds.width).expect("a width") > 390);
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
            (Some("System (English)"), Some(true)),
            (Some("English"), Some(false)),
            (Some("Español"), Some(false)),
        ]
    );
    let spanish = WidgetId(ids::LANGUAGE_FIRST + 2);
    page.click(&mut core, spanish, PointF::new(0.0, 0.0));
    assert_eq!(core.language, LanguageChoice::Fixed(Language::Spanish));
}
