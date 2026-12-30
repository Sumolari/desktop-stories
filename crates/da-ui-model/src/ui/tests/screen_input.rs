//! The input of the open screens (`ui/modal.rs`): gamepad, keyboard, pointer, wheel and
//! accessibility actions.

use super::*;
use crate::dialogs::{DialogId, SeedKey, SeedPad};
use crate::input::WheelUnit;
use crate::options::OptionsTab;
use crate::screens::ScreenId;
use crate::screens::dialog_view::widget_id as dialog;
use crate::screens::{about, help, journal_view, options_view};

/// W3C standard slots: A, B, X, LB, RB, then the D-pad.
const A: usize = 0;
const B: usize = 1;
const X: usize = 2;
const LEFT_SHOULDER: usize = 4;
const RIGHT_SHOULDER: usize = 5;
const LEFT_TRIGGER: usize = 6;
const RIGHT_TRIGGER: usize = 7;
const PAD_UP: usize = 12;
const PAD_DOWN: usize = 13;
const PAD_LEFT: usize = 14;
const PAD_RIGHT: usize = 15;

/// A press and a release of a gamepad button, then a frame.
fn pad(ui: &mut Ui, play: &mut Play, button: usize, time: u64) {
    let event = |pressed: f32| {
        let mut buttons = vec![0.0; 17];
        buttons[button] = pressed;
        InputEvent::Gamepad {
            index: 0,
            id: String::new(),
            buttons,
            axes: vec![0.0; 4],
        }
    };
    ui.event(play, event(1.0), ms(time));
    ui.event(play, event(0.0), ms(time + 1));
    ui.frame(play, ms(time + 2));
}

fn tap(ui: &mut Ui, play: &mut Play, code: &str, time: u64) {
    ui.event(play, key(code, true), ms(time));
    ui.event(play, key(code, false), ms(time + 1));
    ui.frame(play, ms(time + 2));
}

fn wheel(ui: &mut Ui, play: &mut Play, lines: f32, time: u64) {
    let event = InputEvent::Wheel {
        x: 720.0,
        y: 450.0,
        dx: 0.0,
        dy: lines,
        unit: WheelUnit::Lines,
    };
    ui.event(play, event, ms(time));
    ui.frame(play, ms(time + 1));
}

fn a11y(ui: &mut Ui, play: &mut Play, id: WidgetId, action: Action, time: u64) {
    ui.a11y_action(play, request(id, action), ms(time));
    ui.frame(play, ms(time + 1));
}

fn opened(dialog: DialogId) -> (Ui, Play) {
    let (mut ui, mut play, _) = desktop();
    ui.open_dialog(&mut play, dialog, ms(1));
    ui.frame(&mut play, ms(2));
    (ui, play)
}

fn options(tab: OptionsTab) -> (Ui, Play) {
    let (mut ui, mut play, _) = desktop();
    ui.open_options(&mut play, ms(1));
    ui.frame(&mut play, ms(2));
    ui.modal.options.set_tab(tab);
    ui.frame(&mut play, ms(3));
    (ui, play)
}

fn original(name: &str) -> Vec<u8> {
    let root = da_test_data::INDY_SPANISH.folder();
    std::fs::read(root.join(name)).expect("original game file")
}

/// The help of the original in a page on a desktop.
fn opened_help() -> (Ui, Play, FrameOut) {
    let (mut ui, mut play, _) = desktop();
    play.add_help_file(&original("deskadv.hl_")).unwrap();
    ui.open_dialog(&mut play, DialogId::Help, ms(1));
    let out = ui.frame(&mut play, ms(2));
    (ui, play, out)
}

/// A new world of the original with the UI, 5 s after its start.
fn original_world() -> (Ui, Play) {
    let game = da_formats::GameData::from_bytes(&original("desktop.da_"), &original("deskadv.ex_"))
        .unwrap();
    let mut play = Play::new(game, 0);
    play.start_world().unwrap();
    let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
    for step in 0..=250 {
        ui.frame(&mut play, ms(step * 20));
    }
    (ui, play)
}

fn topic(ui: &Ui) -> usize {
    ui.modal.dialogs.help().topic()
}

#[test]
fn the_shoulders_change_the_tab_of_options_and_b_closes_it() {
    let (mut ui, mut play) = options(OptionsTab::Controls);
    let tab = |ui: &Ui| ui.modal.options.logic().tab;
    let first = tab(&ui);
    pad(&mut ui, &mut play, RIGHT_SHOULDER, 10);
    assert_ne!(tab(&ui), first);
    pad(&mut ui, &mut play, LEFT_SHOULDER, 20);
    assert_eq!(tab(&ui), first);
    pad(&mut ui, &mut play, B, 30);
    assert_eq!(ui.screens(), []);
}

#[test]
fn the_d_pad_and_a_use_a_slider_and_a_link_of_options() {
    let (mut ui, mut play) = options(OptionsTab::Game);
    ui.modal
        .options
        .focus_on(OptionsTab::Game, options_view::ids::DIFFICULTY);
    ui.frame(&mut play, ms(5));
    let before = play.difficulty();
    pad(&mut ui, &mut play, PAD_RIGHT, 10);
    let more = play.difficulty();
    assert!(more > before);
    pad(&mut ui, &mut play, PAD_LEFT, 20);
    assert_eq!(play.difficulty(), before);
    pad(&mut ui, &mut play, PAD_DOWN, 30);
    assert_ne!(
        ui.modal.options.focus(),
        Some(options_view::ids::DIFFICULTY)
    );
    ui.modal
        .options
        .focus_on(OptionsTab::Game, WidgetId(options_view::ids::LINK_FIRST));
    ui.frame(&mut play, ms(40));
    pad(&mut ui, &mut play, A, 50);
    assert_eq!(ui.screens().len(), 2, "{:?}", ui.screens());
    assert_eq!(ui.screens()[0], ScreenId::Options);
}

#[test]
fn a_wheel_turn_and_an_accessibility_scroll_move_the_options_tab() {
    let (mut ui, mut play) = options(OptionsTab::Controls);
    let panel = ui
        .last_root
        .as_ref()
        .and_then(|root| find(root, options_view::ids::PANEL))
        .and_then(|node| node.bounds)
        .expect("the tab panel");
    let px = |pixel: i32| f32::from(i16::try_from(pixel).unwrap());
    let turn = |x: i32| InputEvent::Wheel {
        x: px(x),
        y: px(panel.y + 10),
        dx: 0.0,
        dy: 3.0,
        unit: WheelUnit::Lines,
    };
    ui.event(&mut play, turn(panel.x - 100), ms(10));
    assert!(
        ui.modal.options.scroll_offset() < f32::EPSILON,
        "not over it"
    );
    ui.event(&mut play, turn(panel.x + 10), ms(11));
    ui.frame(&mut play, ms(12));
    let offset = ui.modal.options.scroll_offset();
    assert!(offset > 0.0);
    a11y(
        &mut ui,
        &mut play,
        options_view::ids::PANEL,
        Action::ScrollDown,
        20,
    );
    assert!(ui.modal.options.scroll_offset() > offset);
    let close = options_view::ids::CLOSE;
    a11y(&mut ui, &mut play, close, Action::Click, 30);
    assert_eq!(ui.screens(), []);
}

#[test]
fn a_mouse_drags_a_slider_of_options() {
    let (mut ui, mut play) = options(OptionsTab::Sound);
    let id = WidgetId(options_view::ids::VOLUME_FIRST);
    let at = center(&ui, id);
    let mouse = PointerKind::Mouse;
    ui.event(&mut play, pointer(mouse, PointerPhase::Down, at), ms(10));
    let middle = play.volume(Volume::Overall);
    assert!((1..100).contains(&middle), "{middle}");
    let left = PointF::new(0.0, at.y);
    ui.event(&mut play, pointer(mouse, PointerPhase::Move, left), ms(20));
    assert_eq!(play.volume(Volume::Overall), 0);
    ui.event(
        &mut play,
        pointer(mouse, PointerPhase::Cancel, left),
        ms(30),
    );
    ui.event(&mut play, pointer(mouse, PointerPhase::Move, at), ms(40));
    assert_eq!(play.volume(Volume::Overall), 0, "the press ended");
}

#[test]
fn a_debug_tool_of_options_acts_and_can_close_options() {
    use options_view::OptionsInput;
    let (mut ui, mut play) = options(OptionsTab::Game);
    for (name, close) in [("give-map", false), ("give-map", true)] {
        assert_eq!(ui.screens(), [ScreenId::Options]);
        let name = name.to_owned();
        ui.options_input(&mut play, OptionsInput::DebugTool { name, close }, ms(10));
        assert!(play.has_map());
    }
    assert_eq!(ui.screens(), []);
    assert!(!ui.options_input(&mut play, OptionsInput::Unused, ms(10)));
}

/// The page of the first action, which waits for a gamepad button.
fn waits_for_a_button() -> (Ui, Play) {
    let (mut ui, mut play) = options(OptionsTab::Controls);
    for id in [
        WidgetId(options_view::ids::ROW_FIRST),
        options_view::ids::ADD_PAD,
    ] {
        let button = center(&ui, id);
        click(&mut ui, &mut play, button, ms(10));
        ui.frame(&mut play, ms(11));
    }
    assert!(ui.capturing());
    (ui, play)
}

/// A capture that waits for a gamepad button takes it: the shoulder changes no tab, and the
/// question about its other use does not close Options.
#[test]
fn a_gamepad_capture_of_options_takes_the_button() {
    let (mut ui, mut play) = waits_for_a_button();
    pad(&mut ui, &mut play, RIGHT_SHOULDER, 20);
    assert!(!ui.capturing());
    assert_eq!(ui.screens(), [ScreenId::Options]);
    assert_eq!(ui.modal.options.logic().tab, OptionsTab::Controls);
    assert!(ui.modal.options.logic().question().is_some());
    ui.frame(&mut play, ms(30));
    tap(&mut ui, &mut play, "Escape", 40);
    assert!(ui.modal.options.logic().question().is_none());
    assert_eq!(ui.screens(), [ScreenId::Options]);
}

/// With no other way out, the wait for a gamepad button ends after a time.
#[test]
fn the_wait_for_a_gamepad_button_ends() {
    let (mut ui, mut play) = waits_for_a_button();
    ui.frame(&mut play, ms(4000));
    assert!(ui.capturing());
    ui.frame(&mut play, ms(5100));
    assert!(!ui.capturing());
    assert!(ui.modal.options.logic().editing().is_some());
}

#[test]
fn the_keys_the_wheel_and_the_gamepad_scroll_about() {
    let (mut ui, mut play) = opened(DialogId::About);
    let offset = |ui: &Ui| ui.modal.about.scroll().offset();
    let mut last = offset(&ui);
    tap(&mut ui, &mut play, "ArrowDown", 10);
    assert!(offset(&ui) > last, "the Down key");
    last = offset(&ui);
    pad(&mut ui, &mut play, PAD_DOWN, 20);
    assert!(offset(&ui) > last, "the D-pad");
    last = offset(&ui);
    wheel(&mut ui, &mut play, 2.0, 30);
    assert!(offset(&ui) > last, "the wheel");
    last = offset(&ui);
    a11y(
        &mut ui,
        &mut play,
        about::ids::NOTICES,
        Action::ScrollDown,
        40,
    );
    assert!(offset(&ui) > last, "an accessibility action");
    a11y(&mut ui, &mut play, about::ids::CLOSE, Action::Click, 50);
    assert_eq!(ui.screens(), []);
}

#[test]
fn the_license_link_and_the_close_button_of_about_take_a_click() {
    let (mut ui, mut play) = opened(DialogId::About);
    ui.take_requests();
    let license = center(&ui, about::ids::LICENSE);
    click(&mut ui, &mut play, license, ms(10));
    assert_eq!(
        ui.take_requests(),
        [HostRequest::OpenUrl(about::LICENSE_URL.to_owned())]
    );
    let close = center(&ui, about::ids::CLOSE);
    click(&mut ui, &mut play, close, ms(20));
    assert_eq!(ui.screens(), []);
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_help_follows_its_buttons_keys_and_links() {
    let (mut ui, mut play, _) = opened_help();
    assert_eq!(topic(&ui), 0);
    let next = center(&ui, help::ids::NEXT);
    click(&mut ui, &mut play, next, ms(10));
    ui.frame(&mut play, ms(11));
    assert_eq!(topic(&ui), 1);
    tap(&mut ui, &mut play, "ArrowRight", 20);
    assert_eq!(topic(&ui), 2);
    tap(&mut ui, &mut play, "ArrowLeft", 30);
    assert_eq!(topic(&ui), 1);
    a11y(&mut ui, &mut play, help::ids::CONTENTS, Action::Click, 40);
    assert_eq!(topic(&ui), 0);
    let link = center(&ui, WidgetId(help::ids::LINK_FIRST));
    click(&mut ui, &mut play, link, ms(50));
    ui.frame(&mut play, ms(51));
    assert!(topic(&ui) != 0 || ui.modal.dialogs.help_note().is_some());
    tap(&mut ui, &mut play, "Escape", 60);
    if !ui.screens().is_empty() {
        tap(&mut ui, &mut play, "Escape", 70);
    }
    assert_eq!(ui.screens(), []);
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_gamepad_opens_a_link_of_the_help() {
    let (mut ui, mut play, _) = opened_help();
    let mut time = 10;
    while ui.modal.help.focus() != Some(WidgetId(help::ids::LINK_FIRST)) {
        pad(&mut ui, &mut play, PAD_DOWN, time);
        time += 10;
        assert!(time < 500, "the focus: {:?}", ui.modal.help.focus());
    }
    pad(&mut ui, &mut play, A, time);
    assert!(topic(&ui) != 0 || ui.modal.dialogs.help_note().is_some());
    assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::Help)]);
}

/// Each help picture goes to the host once, with its pixels; a new renderer gets it again.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_help_pictures_go_to_the_host_once() {
    let (mut ui, mut play, first) = opened_help();
    let pictures = |out: &FrameOut| -> Vec<u16> {
        out.requests
            .iter()
            .filter_map(|request| match request {
                HostRequest::UploadPicture(number) => Some(*number),
                _ => None,
            })
            .collect()
    };
    let mut seen = pictures(&first);
    let topics = play.help_file().unwrap().topics.len();
    for index in 0..topics {
        let time = 10 + u64::try_from(index).unwrap();
        ui.open_help_topic(&mut play, index, ms(time));
        assert_eq!(topic(&ui), index);
        seen.extend(pictures(&ui.frame(&mut play, ms(time))));
    }
    assert_ne!(seen, [], "the help has pictures");
    let count = seen.len();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), count, "no picture comes two times");
    for number in seen {
        let picture = ui.help_picture(&play, number).expect("the pixels");
        let size = usize::try_from(picture.width * picture.height * 4).unwrap();
        assert_eq!(picture.rgba.len(), size);
    }
    assert!(ui.help_picture(&play, u16::MAX).is_none());
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_wheel_and_the_keys_scroll_the_help() {
    let (mut ui, mut play, _) = opened_help();
    let scene = |ui: &Ui| ui.previous.as_ref().map(|(scene, ..)| scene.clone());
    let mut last = scene(&ui);
    let topics = play.help_file().unwrap().topics.clone();
    let long = (0..topics.len())
        .max_by_key(|&index| topics[index].paragraphs.len())
        .unwrap();
    ui.open_help_topic(&mut play, long, ms(10));
    ui.frame(&mut play, ms(11));
    for step in 0..3_u64 {
        let time = 20 + step * 10;
        match step {
            0 => wheel(&mut ui, &mut play, 2.0, time),
            1 => tap(&mut ui, &mut play, "PageUp", time),
            _ => a11y(
                &mut ui,
                &mut play,
                help::ids::PAPER,
                Action::ScrollDown,
                time,
            ),
        }
        let now = scene(&ui);
        assert_ne!(now, last, "step {step}");
        last = now;
    }
}

#[test]
fn the_gamepad_uses_the_tabs_of_the_journal_and_closes_it() {
    let (mut ui, mut play, _) = desktop();
    tap(&mut ui, &mut play, "KeyJ", 10);
    assert_eq!(ui.screens(), [ScreenId::Journal]);
    let first = ui.journal_section();
    pad(&mut ui, &mut play, RIGHT_TRIGGER, 20);
    assert_ne!(ui.journal_section(), first);
    pad(&mut ui, &mut play, LEFT_TRIGGER, 30);
    assert_eq!(ui.journal_section(), first);
    pad(&mut ui, &mut play, B, 40);
    assert_eq!(ui.screens(), []);
}

#[test]
fn a_click_and_an_accessibility_click_choose_a_tab_of_the_journal() {
    let (mut ui, mut play, _) = desktop();
    tap(&mut ui, &mut play, "KeyJ", 10);
    let first = ui.journal_section();
    let tab = |index| WidgetId(journal_view::ids::TAB_FIRST + index);
    let second = center(&ui, tab(1));
    click(&mut ui, &mut play, second, ms(20));
    ui.frame(&mut play, ms(21));
    assert_ne!(ui.journal_section(), first);
    a11y(&mut ui, &mut play, tab(0), Action::Click, 30);
    assert_eq!(ui.journal_section(), first);
    // A wheel turn goes to the journal, not to the HUD under it.
    let before = ui.inventory_scroll;
    wheel(&mut ui, &mut play, 2.0, 40);
    assert!((ui.inventory_scroll - before).abs() < f32::EPSILON);
    let close = center(&ui, journal_view::ids::CLOSE);
    click(&mut ui, &mut play, close, ms(50));
    ui.frame(&mut play, ms(51));
    assert_eq!(ui.screens(), []);
}

/// Answer D3: Story complete and Game over have no Cancel. B does nothing, X presses the
/// second button, and each button starts a new world.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_end_dialogs_take_a_and_x_but_not_b() {
    for (tool, screen, button) in [
        ("win-game", DialogId::StoryComplete, A),
        ("win-game", DialogId::StoryComplete, X),
        ("lose-game", DialogId::GameOver, A),
        ("lose-game", DialogId::GameOver, X),
    ] {
        let (mut ui, mut play) = original_world();
        let seed = play.world_seed();
        assert!(play.debug_action(tool, ms(5010)));
        let mut time = 5020;
        while ui.screens().is_empty() {
            ui.frame(&mut play, ms(time));
            time += 20;
            assert!(time < 60_000, "{tool}: no end screen");
        }
        assert_eq!(ui.screens(), [ScreenId::Dialog(screen)]);
        let statistics = play.statistics(play.game_kind());
        let won = screen == DialogId::StoryComplete;
        let ended = (statistics.games_won, statistics.games_lost);
        assert_eq!(ended, (u16::from(won), u16::from(!won)));
        assert_eq!(
            statistics.last_score > 0,
            won,
            "only a won game has a score"
        );
        assert_eq!(statistics.high_score, statistics.last_score);
        pad(&mut ui, &mut play, B, time);
        assert_eq!(ui.screens(), [ScreenId::Dialog(screen)], "B does nothing");
        pad(&mut ui, &mut play, button, time + 20);
        assert_eq!(ui.screens(), [], "{tool}, button {button}");
        assert_ne!(play.world_seed(), seed, "{tool}, button {button}");
    }
}

#[test]
fn the_arrows_move_over_the_seed_pad_and_enter_presses_its_key() {
    let (mut ui, mut play) = opened(DialogId::NewGame);
    ui.focus = Some(dialog::SEED);
    ui.text_entered("12");
    ui.modal.dialogs.open_seed_pad(true);
    ui.frame(&mut play, ms(5));
    let focus = |ui: &Ui| ui.seed_field().1.and_then(|pad| pad.focus);
    assert_eq!(focus(&ui), Some(SeedKey::Digit(1)));
    for (code, digit) in [
        ("ArrowRight", 2),
        ("ArrowDown", 7),
        ("ArrowLeft", 6),
        ("ArrowUp", 1),
    ] {
        tap(&mut ui, &mut play, code, 10);
        assert_eq!(focus(&ui), Some(SeedKey::Digit(digit)), "{code}");
    }
    tap(&mut ui, &mut play, "Enter", 20);
    assert_eq!(ui.seed_field().0, "121");
    tap(&mut ui, &mut play, "Escape", 30);
    assert_eq!(ui.seed_field(), ("121", None), "Escape hides the pad only");
    assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::NewGame)]);
}

/// A pad that a click opened has no focus: the first A of a gamepad gives it one.
#[test]
fn a_gamepad_takes_over_a_seed_pad_of_a_click() {
    let (mut ui, mut play) = opened(DialogId::NewGame);
    let field = center(&ui, dialog::SEED);
    click(&mut ui, &mut play, field, ms(10));
    ui.frame(&mut play, ms(11));
    assert_eq!(ui.seed_field().1, Some(SeedPad { focus: None }));
    pad(&mut ui, &mut play, A, 20);
    assert!(ui.seed_field().1.is_some_and(|pad| pad.focus.is_some()));
}

#[test]
fn a_held_key_of_a_screen_gives_no_repeat_to_the_game() {
    let (mut ui, mut play) = opened(DialogId::OpenGame);
    let repeat = |code: &str| InputEvent::Key {
        code: code.to_owned(),
        key: String::new(),
        down: true,
        repeat: true,
        mods: Mods::default(),
    };
    ui.event(&mut play, key("Escape", true), ms(10));
    assert_eq!(ui.screens(), []);
    ui.event(&mut play, repeat("Escape"), ms(20));
    ui.event(&mut play, key("Escape", false), ms(30));
    ui.frame(&mut play, ms(40));
    assert_eq!(ui.screens(), [], "the repeat did not open Options");
    ui.open_dialog(&mut play, DialogId::OpenGame, ms(50));
    ui.event(&mut play, key("Tab", true), ms(60));
    let focus = ui.focus;
    ui.event(&mut play, repeat("Tab"), ms(70));
    assert_eq!(ui.focus, focus, "a repeat moves no focus");
}

#[test]
fn shift_tab_goes_back_round_the_controls_of_a_dialog() {
    let (mut ui, mut play) = opened(DialogId::Replay);
    let mut order = vec![ui.focus];
    tap(&mut ui, &mut play, "Tab", 10);
    order.push(ui.focus);
    ui.event(&mut play, shift_tab(true), ms(20));
    ui.event(&mut play, shift_tab(false), ms(21));
    assert_eq!(ui.focus, order[0]);
    ui.focus = None;
    ui.event(&mut play, shift_tab(true), ms(30));
    assert_eq!(
        ui.focus,
        ui.modal.focus_order.last().copied(),
        "with no focus, the last control"
    );
}

#[test]
fn the_rows_of_the_pause_menu_open_their_screens() {
    for (row, screen) in [
        (dialog::PAUSE_JOURNAL, ScreenId::Journal),
        (dialog::PAUSE_MAP, ScreenId::Journal),
        (dialog::PAUSE_OPTIONS, ScreenId::Options),
    ] {
        let (mut ui, mut play, _) = desktop();
        assert!(play.debug_action("give-map", ms(1)));
        ui.open_dialog(&mut play, DialogId::Pause, ms(2));
        ui.frame(&mut play, ms(3));
        let at = center(&ui, row);
        click(&mut ui, &mut play, at, ms(10));
        ui.frame(&mut play, ms(11));
        assert_eq!(ui.screens(), [screen], "{row:?}");
    }
}

/// The core asks nothing here: a file that is no world opens its message, and A closes it.
#[test]
fn a_file_that_is_no_world_shows_a_message_that_only_a_closes() {
    let (mut ui, mut play) = opened(DialogId::OpenGame);
    ui.open_file(&mut play, b"not a world", ms(10));
    ui.frame(&mut play, ms(11));
    let message = [ScreenId::Dialog(DialogId::GameMessage)];
    assert_eq!(ui.screens(), message);
    pad(&mut ui, &mut play, B, 20);
    assert_eq!(ui.screens(), message, "B does nothing");
    pad(&mut ui, &mut play, A, 30);
    assert_eq!(ui.screens(), []);
}

#[test]
fn another_synthesizer_asks_the_host_for_the_sound_font_again() {
    let (mut ui, mut play, _) = desktop();
    play.set_debug_mode(true);
    ui.frame(&mut play, ms(10));
    play.set_synthesizer(da_frontend::Synthesizer::Simple);
    let out = ui.frame(&mut play, ms(20));
    assert!(out.requests.contains(&HostRequest::RetrySoundFont));
    let out = ui.frame(&mut play, ms(30));
    assert!(!out.requests.contains(&HostRequest::RetrySoundFont));
}

#[test]
fn the_text_field_is_the_seed_field_of_new_game() {
    let (mut ui, mut play) = opened(DialogId::OpenGame);
    assert_eq!(ui.text_field(), None);
    ui.open_dialog(&mut play, DialogId::NewGame, ms(10));
    ui.frame(&mut play, ms(11));
    let field = ui.text_field().expect("the seed field");
    assert!(field.contains(center(&ui, dialog::SEED)));
}

/// The D-pad up and the stick give directions too.
#[test]
fn the_d_pad_moves_the_focus_back_in_new_game() {
    let (mut ui, mut play) = opened(DialogId::NewGame);
    let first = ui.focus;
    pad(&mut ui, &mut play, PAD_DOWN, 10);
    assert_ne!(ui.focus, first);
    pad(&mut ui, &mut play, PAD_UP, 20);
    assert_eq!(ui.focus, first);
    let stick = |y: f32| InputEvent::Gamepad {
        index: 0,
        id: String::new(),
        buttons: vec![0.0; 17],
        axes: vec![0.0, y, 0.0, 0.0],
    };
    ui.event(&mut play, stick(1.0), ms(30));
    ui.event(&mut play, stick(0.0), ms(31));
    assert_ne!(ui.focus, first, "the left stick");
}
