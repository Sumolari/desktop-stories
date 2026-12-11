use std::time::Duration;

use accesskit::{Action, ActionRequest, TreeId};
use da_engine::test_game;
use da_frontend::{Action as PlayAction, Play};
use da_input::{Change, Device, Transition};

use super::*;
use crate::hit::HitShape;
use crate::hud::{Symbol, widget_id};
use crate::input::{PointerButton, PointerButtons, PointerKind, PointerPhase};
use crate::{DrawItem, RectF, TextStyle};

/// Text and symbols of a fixed size, with no drawing.
struct FakePainter;

impl crate::TextMeasure for FakePainter {
    #[expect(clippy::cast_precision_loss, reason = "test texts are short")]
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        text.chars().count() as f32 * style.size_px * 0.5
    }
}

impl HudPainter for FakePainter {
    fn symbol_size(&self, _symbol: &Symbol, scale: f32) -> (f32, f32) {
        (16.0 * scale, 16.0 * scale)
    }

    fn symbol(&self, _symbol: &Symbol, _rect: RectF, _scale: f32) -> Vec<DrawItem> {
        Vec::new()
    }
}

const fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn play() -> Play {
    let mut play = Play::new(test_game::game(), 0);
    play.start(0).unwrap();
    play
}

fn ui(viewport: Viewport) -> Ui {
    let mut ui = Ui::new(
        Platform::Web {
            name: "Linux".to_owned(),
        },
        Box::new(FakePainter),
    );
    ui.set_viewport(viewport);
    ui
}

/// A desktop window and a game with the test items, after the first frame.
fn desktop() -> (Ui, Play, FrameOut) {
    let mut play = play();
    for change in [Change::Down, Change::Up] {
        play.input(Transition {
            device: Device::program(9),
            action: PlayAction::TestItems,
            change,
            time: Duration::ZERO,
        });
    }
    let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
    let out = ui.frame(&mut play, Duration::ZERO);
    (ui, play, out)
}

fn pointer(kind: PointerKind, phase: PointerPhase, at: PointF) -> InputEvent {
    let down = matches!(phase, PointerPhase::Down | PointerPhase::Move);
    InputEvent::Pointer {
        id: 1,
        kind,
        phase,
        x: at.x,
        y: at.y,
        button: PointerButton::Primary,
        buttons: PointerButtons {
            primary: down,
            ..PointerButtons::default()
        },
    }
}

fn click(ui: &mut Ui, play: &mut Play, at: PointF, time: Duration) {
    ui.event(
        play,
        pointer(PointerKind::Mouse, PointerPhase::Down, at),
        time,
    );
    ui.event(
        play,
        pointer(PointerKind::Mouse, PointerPhase::Up, at),
        time,
    );
}

fn center(ui: &Ui, id: WidgetId) -> PointF {
    ui.hits
        .region(id)
        .unwrap_or_else(|| panic!("no hit region {id:?}"))
        .shape
        .center()
}

fn key(code: &str, down: bool) -> InputEvent {
    InputEvent::Key {
        code: code.to_owned(),
        key: String::new(),
        down,
        repeat: false,
        mods: Mods::default(),
    }
}

fn shift_tab(down: bool) -> InputEvent {
    InputEvent::Key {
        code: "Tab".to_owned(),
        key: String::new(),
        down,
        repeat: false,
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    }
}

#[test]
fn a_frame_with_no_change_gives_no_scene() {
    let (mut ui, mut play, first) = desktop();
    let scene = first.scene.expect("the first frame draws");
    assert_eq!((scene.width, scene.height), (1440, 900));
    assert_eq!(first.damage, Damage::full(1440, 900));
    assert!(first.requests.contains(&HostRequest::UploadGamePicture));
    assert!(first.a11y.is_some());

    let second = ui.frame(&mut play, Duration::ZERO);
    assert!(second.scene.is_none());
    assert!(second.a11y.is_none());
    assert_eq!(second.requests, []);
}

#[test]
fn a_new_viewport_gives_a_full_scene_again() {
    let (mut ui, mut play, _) = desktop();
    ui.set_viewport(Viewport::new(1280.0, 800.0, 1.0));
    let out = ui.frame(&mut play, Duration::ZERO);
    assert_eq!(out.damage, Damage::full(1280, 800));
    assert!(out.requests.contains(&HostRequest::UploadGamePicture));
}

#[test]
fn a_click_on_an_item_selects_it_and_a_click_in_the_view_uses_it() {
    let (mut ui, mut play, _) = desktop();
    assert!(play.inventory().len() >= 2);
    let item = center(&ui, WidgetId(widget_id::ITEM_FIRST.0 + 1));
    click(&mut ui, &mut play, item, ms(10));
    assert_eq!(play.selected_item().map(|selected| selected.index), Some(1));
    assert!(ui.frame(&mut play, ms(20)).scene.is_some());

    // Answer 11: after a use the selection goes away.
    let view = center(&ui, widget_id::VIEW);
    click(&mut ui, &mut play, view, ms(30));
    assert_eq!(play.selected_item(), None);
}

#[test]
fn a_right_click_in_the_view_puts_the_selected_item_back() {
    let (mut ui, mut play, _) = desktop();
    play.select_item(0);
    let view = center(&ui, widget_id::VIEW);
    let mut event = pointer(PointerKind::Mouse, PointerPhase::Down, view);
    if let InputEvent::Pointer { button, .. } = &mut event {
        *button = PointerButton::Secondary;
    }
    ui.event(&mut play, event, ms(5));
    assert_eq!(play.selected_item(), None);
}

#[test]
fn the_journal_opens_the_game_gets_no_action_and_esc_closes_it() {
    let (mut ui, mut play, _) = desktop();
    ui.event(&mut play, key("KeyJ", true), ms(5));
    ui.event(&mut play, key("KeyJ", false), ms(6));
    ui.frame(&mut play, ms(7));
    assert_eq!(ui.screens(), [ScreenId::Journal]);
    // Rule R4: the core knows.
    assert_eq!(play.ui_context(), UiContext::Journal);
    ui.event(&mut play, key("KeyX", true), ms(8));
    ui.event(&mut play, key("KeyX", false), ms(9));
    assert_eq!(play.selected_item(), None);
    let root = ui.last_root.as_ref().expect("a tree");
    assert_eq!(
        root.children[0].id,
        crate::screens::journal_view::ids::SCREEN
    );
    ui.event(&mut play, key("Escape", true), ms(10));
    ui.event(&mut play, key("Escape", false), ms(11));
    ui.frame(&mut play, ms(12));
    assert_eq!(ui.screens(), []);
    assert_eq!(play.ui_context(), UiContext::Game);

    let journal = center(&ui, widget_id::JOURNAL_BUTTON);
    click(&mut ui, &mut play, journal, ms(13));
    assert_eq!(ui.screens(), [ScreenId::Journal]);
}

#[test]
fn the_walk_pad_holds_a_walk_until_the_finger_goes_up() {
    let mut play = play();
    let mut ui = ui(Viewport::new(844.0, 390.0, 3.0).with_touch(true));
    // A touch makes touch the current input, so the layout gets the touch controls.
    ui.event(
        &mut play,
        pointer(
            PointerKind::Touch,
            PointerPhase::Down,
            PointF { x: 1.0, y: 1.0 },
        ),
        ms(1),
    );
    ui.event(
        &mut play,
        pointer(
            PointerKind::Touch,
            PointerPhase::Up,
            PointF { x: 1.0, y: 1.0 },
        ),
        ms(2),
    );
    ui.frame(&mut play, ms(3));
    let Some(HitShape::Circle { center, radius }) = ui
        .hits
        .region(widget_id::WALK_PAD)
        .map(|region| region.shape)
    else {
        panic!("the touch layout has a round walk pad");
    };
    let up = PointF {
        x: center.x,
        y: center.y - radius * 0.8,
    };
    ui.event(
        &mut play,
        pointer(PointerKind::Touch, PointerPhase::Down, up),
        ms(10),
    );
    assert!(ui.pointers.walk_held().up);
    assert!(!ui.pointers.walk_held().down);
    ui.event(
        &mut play,
        pointer(PointerKind::Touch, PointerPhase::Up, up),
        ms(20),
    );
    assert_eq!(ui.pointers.walk_held(), crate::hud::WalkHeld::default());
}

#[test]
fn a_loss_of_the_focus_ends_the_held_controls() {
    let mut play = play();
    let mut ui = ui(Viewport::new(844.0, 390.0, 3.0));
    ui.tracker.use_input(InputKind::Touch, None);
    ui.lay_out();
    ui.frame(&mut play, ms(1));
    let attack = center(&ui, widget_id::ATTACK);
    ui.event(
        &mut play,
        pointer(PointerKind::Touch, PointerPhase::Down, attack),
        ms(2),
    );
    assert!(ui.pointers.attack_held());
    ui.event(&mut play, InputEvent::Focus { active: false }, ms(3));
    assert!(!ui.pointers.attack_held());
}

fn request(id: WidgetId, action: Action) -> ActionRequest {
    ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: accesskit::NodeId(id.0),
        data: None,
    }
}

#[test]
fn accessibility_actions_click_and_focus_the_hud() {
    let (mut ui, mut play, _) = desktop();
    let item = WidgetId(widget_id::ITEM_FIRST.0);
    ui.a11y_action(&mut play, request(item, Action::Click), ms(5));
    assert_eq!(play.selected_item().map(|selected| selected.index), Some(0));

    ui.a11y_action(&mut play, request(item, Action::Focus), ms(6));
    let out = ui.frame(&mut play, ms(7));
    let update = out.a11y.expect("the focus changed");
    assert_eq!(update.focus, accesskit::NodeId(item.0));
}

#[test]
fn the_accessibility_tree_names_each_action_has_one_focus_and_stays_in_the_viewport() {
    let (_, play, out) = desktop();
    let update = out.a11y.expect("the first frame gives the tree");
    assert!(update.tree.is_some());
    let ids: Vec<_> = update.nodes.iter().map(|(id, _)| *id).collect();
    assert!(ids.contains(&update.focus));
    let mut clickable = 0;
    for (id, node) in &update.nodes {
        if node.supports_action(Action::Click) {
            clickable += 1;
            let name = node.label().unwrap_or_default();
            // The tiles of the test game have no names, so their item nodes have none.
            let unnamed_item = hud::target(WidgetId(id.0)).is_some_and(|target| {
                matches!(target, HudTarget::Item(index)
                    if play.item_name(play.inventory()[index]).is_empty())
            });
            assert!(
                unnamed_item || !name.trim().is_empty(),
                "node {id:?} has no name"
            );
        }
        if let Some(bounds) = node.bounds() {
            assert!(
                bounds.x0 >= 0.0 && bounds.y0 >= 0.0 && bounds.x1 <= 1440.0 && bounds.y1 <= 900.0,
                "node {id:?} is outside the viewport: {bounds:?}"
            );
        }
    }
    assert!(clickable > 0);
}

#[test]
fn the_cursor_is_a_hand_over_an_item_and_an_arrow_over_the_view() {
    let (mut ui, mut play, _) = desktop();
    let item = center(&ui, widget_id::ITEM_FIRST);
    ui.event(
        &mut play,
        pointer(PointerKind::Mouse, PointerPhase::Move, item),
        ms(1),
    );
    assert_eq!(ui.frame(&mut play, ms(2)).cursor, Cursor::Hand);
    let view = center(&ui, widget_id::VIEW);
    ui.event(
        &mut play,
        pointer(PointerKind::Mouse, PointerPhase::Move, view),
        ms(3),
    );
    assert_eq!(ui.frame(&mut play, ms(4)).cursor, Cursor::Arrow);
}

#[test]
fn the_game_picture_is_the_play_area_with_the_frame_number_of_the_scene() {
    let (ui, play, _) = desktop();
    match ui.game_picture(&play) {
        Some(picture) => {
            assert_eq!((picture.width, picture.height), (288, 288));
            assert_eq!(picture.rgba.len(), 288 * 288 * 4);
            assert_eq!(
                picture.texture,
                TextureId::GameView {
                    frame: ui.game_frame
                }
            );
        }
        // The test game lacks some tiles of the zone.
        None => assert!(play.play_area(false).is_err()),
    }
}

#[test]
fn the_tile_atlas_has_the_tiles_of_the_hud_at_their_places() {
    let (ui, play, _) = desktop();
    let atlas = ui
        .tile_atlas(&play)
        .expect("the first frame names the tiles");
    assert_eq!(atlas.texture, TextureId::Tiles);
    let last = *ui.atlas_tiles.iter().max().unwrap();
    assert!(ui.atlas_tiles.contains(&hud::MAP_TILE));
    assert_eq!(atlas.width, 64 * 32);
    assert_eq!(atlas.height, (u32::from(last) / 64 + 1) * 32);
    assert_eq!(atlas.rgba.len(), (atlas.width * atlas.height * 4) as usize);
    for &tile in &ui.atlas_tiles {
        let Ok(picture) = play.item_picture(tile) else {
            continue;
        };
        let at = hud::tile_source(tile);
        let (x, y) = (at.x.unsigned_abs() as usize, at.y.unsigned_abs() as usize);
        let start = (y * atlas.width as usize + x) * 4;
        assert_eq!(atlas.rgba[start..start + 32 * 4], picture.rgba[..32 * 4]);
    }
}

mod screens {
    use super::*;
    use crate::dialogs::{DialogId, Dialogs};
    use crate::screens::ScreenId;
    use crate::screens::dialog_view::{dialog_widget, widget_id as dialog};
    use crate::screens::journal_view::Section;

    fn pad(buttons: &[usize]) -> InputEvent {
        let mut pressed = vec![0.0; 17];
        for &button in buttons {
            pressed[button] = 1.0;
        }
        InputEvent::Gamepad {
            index: 0,
            id: String::new(),
            buttons: pressed,
            axes: vec![0.0; 4],
        }
    }

    fn tap_key(ui: &mut Ui, play: &mut Play, code: &str, time: Duration) {
        ui.event(play, key(code, true), time);
        ui.event(play, key(code, false), time);
    }

    fn opened(dialog: DialogId) -> (Ui, Play) {
        let (mut ui, mut play, _) = desktop();
        ui.open_dialog(&mut play, dialog, ms(1));
        ui.frame(&mut play, ms(2));
        (ui, play)
    }

    #[test]
    fn the_game_gets_no_action_while_a_dialog_is_open() {
        // Rules R3 and R4: the stack tells the core, and the core drops the game actions.
        let (mut ui, mut play, _) = desktop();
        tap_key(&mut ui, &mut play, "KeyX", ms(1));
        assert!(play.selected_item().is_some(), "X chooses an item");

        let (mut ui, mut play) = opened(DialogId::OpenGame);
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::OpenGame)]);
        tap_key(&mut ui, &mut play, "KeyX", ms(3));
        assert_eq!(play.selected_item(), None);

        tap_key(&mut ui, &mut play, "Escape", ms(4));
        assert_eq!(ui.screens(), []);
        tap_key(&mut ui, &mut play, "KeyX", ms(5));
        assert!(play.selected_item().is_some());
    }

    #[test]
    fn gamepad_a_continues_and_gamepad_b_closes() {
        // Rule R1.
        let (mut ui, mut play) = opened(DialogId::OpenGame);
        ui.event(&mut play, pad(&[0]), ms(3));
        ui.event(&mut play, pad(&[]), ms(4));
        let out = ui.frame(&mut play, ms(5));
        assert!(out.requests.contains(&HostRequest::OpenFile));
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::OpenGame)]);

        ui.event(&mut play, pad(&[1]), ms(6));
        ui.event(&mut play, pad(&[]), ms(7));
        assert_eq!(ui.screens(), []);
    }

    #[test]
    fn a_click_on_a_world_size_then_on_start_sets_the_size() {
        let (mut ui, mut play) = opened(DialogId::NewGame);
        let large = center(&ui, WidgetId(dialog::WORLD_SIZE_FIRST.0 + 3));
        click(&mut ui, &mut play, large, ms(3));
        ui.frame(&mut play, ms(4));
        let start = center(&ui, dialog::CONTINUE);
        click(&mut ui, &mut play, start, ms(5));
        assert_eq!(play.world_size(), 3);
        assert_eq!(ui.screens(), []);
    }

    #[test]
    fn a_click_out_of_the_panel_does_nothing() {
        let (mut ui, mut play) = opened(DialogId::NoJournal);
        let view = PointF { x: 5.0, y: 5.0 };
        click(&mut ui, &mut play, view, ms(3));
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::NoJournal)]);
    }

    #[test]
    fn tab_moves_the_focus_and_enter_clicks_the_focused_button() {
        let (mut ui, mut play) = opened(DialogId::OpenGame);
        assert_eq!(
            ui.focus,
            Some(dialog::CONTINUE),
            "keyboard: the primary first"
        );
        tap_key(&mut ui, &mut play, "Tab", ms(3));
        assert_eq!(ui.focus, Some(dialog::CLOSE));
        ui.frame(&mut play, ms(4));
        tap_key(&mut ui, &mut play, "Enter", ms(5));
        assert_eq!(ui.screens(), []);
    }

    /// A28: Space clicks the focused control of a dialog, as Enter.
    #[test]
    fn space_clicks_the_focused_button() {
        let (mut ui, mut play) = opened(DialogId::OpenGame);
        tap_key(&mut ui, &mut play, "Tab", ms(3));
        assert_eq!(ui.focus, Some(dialog::CLOSE));
        ui.frame(&mut play, ms(4));
        tap_key(&mut ui, &mut play, "Space", ms(5));
        assert_eq!(ui.screens(), []);
    }

    #[test]
    fn the_open_dialog_is_the_only_accessibility_child() {
        let (ui, _) = opened(DialogId::OpenGame);
        let root = ui.last_root.as_ref().expect("a tree");
        let children: Vec<_> = root.children.iter().map(|node| node.id).collect();
        assert_eq!(children, [dialog_widget(DialogId::OpenGame)]);
        assert!(root.children[0].modal);
        assert!(contains(root, dialog::CONTINUE));
    }

    #[test]
    fn save_gives_the_world_file_to_the_host() {
        let (mut ui, mut play) = opened(DialogId::SaveGame);
        if !play.can_save_world() {
            // The test game cannot save now: the note shows and Save is off.
            assert!(ui.modal.dialogs.cannot_save());
            return;
        }
        tap_key(&mut ui, &mut play, "Enter", ms(3));
        let out = ui.frame(&mut play, ms(4));
        assert!(
            out.requests
                .iter()
                .any(|request| matches!(request, HostRequest::SaveFile { name, .. } if name == Dialogs::world_file_name()))
        );
        assert_eq!(ui.screens(), []);
    }

    #[test]
    fn help_and_about_show_as_pages_and_close_with_esc_and_gamepad_b() {
        let (mut ui, mut play) = opened(DialogId::About);
        let root = ui.last_root.as_ref().expect("a tree");
        let children: Vec<_> = root.children.iter().map(|node| node.id).collect();
        assert_eq!(children, [crate::screens::about::ids::DIALOG]);
        tap_key(&mut ui, &mut play, "Escape", ms(3));
        assert_eq!(ui.screens(), []);

        ui.open_dialog(&mut play, DialogId::Help, ms(4));
        ui.frame(&mut play, ms(5));
        let root = ui.last_root.as_ref().expect("a tree");
        assert_eq!(root.children[0].id, crate::screens::help::ids::DIALOG);
        ui.event(&mut play, pad(&[1]), ms(6));
        ui.event(&mut play, pad(&[]), ms(7));
        assert_eq!(ui.screens(), []);
    }

    #[test]
    fn a_wheel_turn_over_a_page_does_not_reach_the_hud() {
        let (mut ui, mut play) = opened(DialogId::About);
        let before = ui.inventory_scroll;
        ui.event(
            &mut play,
            InputEvent::Wheel {
                x: 720.0,
                y: 450.0,
                dx: 0.0,
                dy: 3.0,
                unit: crate::input::WheelUnit::Lines,
            },
            ms(3),
        );
        assert!((ui.inventory_scroll - before).abs() < f32::EPSILON);
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::About)]);
    }

    #[test]
    fn esc_and_the_options_button_open_options_and_the_game_gets_no_action() {
        let (mut ui, mut play, _) = desktop();
        tap_key(&mut ui, &mut play, "Escape", ms(1));
        ui.frame(&mut play, ms(2));
        assert_eq!(ui.screens(), [ScreenId::Options]);
        // Rule R4: the core knows, so it drops the game actions.
        tap_key(&mut ui, &mut play, "KeyX", ms(3));
        assert_eq!(play.selected_item(), None);
        tap_key(&mut ui, &mut play, "Escape", ms(4));
        ui.frame(&mut play, ms(5));
        assert_eq!(ui.screens(), []);

        let options = center(&ui, widget_id::OPTIONS);
        click(&mut ui, &mut play, options, ms(6));
        ui.frame(&mut play, ms(7));
        assert_eq!(ui.screens(), [ScreenId::Options]);
        let root = ui.last_root.as_ref().expect("a tree");
        assert_eq!(
            root.children[0].id,
            crate::screens::options_view::ids::DIALOG
        );
    }

    #[test]
    fn a_capture_in_options_eats_its_press() {
        // Rule R2.
        use crate::options::OptionsTab;
        use crate::screens::options_view::ids;
        use da_frontend::{Chord, UiAction};
        use da_input::{Control, KeyCode};
        let (mut ui, mut play, _) = desktop();
        tap_key(&mut ui, &mut play, "Escape", ms(1));
        ui.frame(&mut play, ms(2));
        ui.modal.options.set_tab(OptionsTab::Controls);
        ui.frame(&mut play, ms(3));
        let cell = center(&ui, WidgetId(ids::KEY_CELL_FIRST));
        click(&mut ui, &mut play, cell, ms(4));
        ui.frame(&mut play, ms(5));
        assert!(ui.capturing(), "the cell waits for a key");
        ui.event(&mut play, key("KeyK", true), ms(6));
        ui.event(&mut play, key("KeyK", false), ms(7));
        ui.frame(&mut play, ms(8));
        let actions: Vec<_> = play
            .binding_table()
            .actions(Chord::new(Control::Key(KeyCode::KeyK)))
            .collect();
        assert!(actions.contains(&UiAction::ALL[0]), "{actions:?}");
        assert!(!ui.capturing());
        assert_eq!(ui.screens(), [ScreenId::Options], "K did nothing more");
        assert_eq!(play.take_ui_actions(), []);
    }

    #[test]
    fn the_map_opens_the_journal_on_its_map_section_only_with_the_map_item() {
        let mut play = play();
        let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
        ui.frame(&mut play, ms(0));
        assert!(!play.has_map());
        tap_key(&mut ui, &mut play, "KeyM", ms(1));
        let button = center(&ui, widget_id::MAP_BUTTON);
        click(&mut ui, &mut play, button, ms(2));
        ui.frame(&mut play, ms(3));
        assert_eq!(ui.screens(), []);

        let (mut ui, mut play, _) = desktop();
        assert!(play.debug_action("give-map", ms(1)));
        assert!(play.has_map());
        ui.frame(&mut play, ms(1));
        let button = center(&ui, widget_id::MAP_BUTTON);
        click(&mut ui, &mut play, button, ms(2));
        ui.frame(&mut play, ms(3));
        assert_eq!(ui.screens(), [ScreenId::Journal]);
        assert_eq!(ui.journal_section(), Section::Map);
        tap_key(&mut ui, &mut play, "Escape", ms(4));
        ui.frame(&mut play, ms(5));
        assert_eq!(ui.screens(), []);

        // The map key does the same.
        tap_key(&mut ui, &mut play, "KeyM", ms(6));
        ui.frame(&mut play, ms(7));
        assert_eq!(ui.screens(), [ScreenId::Journal]);
        assert_eq!(ui.journal_section(), Section::Map);
    }
}

/// A53: Tab opens the journal; in the journal, Tab and Shift+Tab move the focus and do not
/// close it; Esc closes it.
#[test]
fn tab_opens_the_journal_and_moves_the_focus_in_it() {
    let (mut ui, mut play, _) = desktop();
    ui.event(&mut play, key("Tab", true), ms(5));
    ui.event(&mut play, key("Tab", false), ms(6));
    ui.frame(&mut play, ms(7));
    assert_eq!(ui.screens(), [ScreenId::Journal]);
    let focus = Ui::journal_focus;
    let mut seen = Vec::new();
    for step in 0..4_u64 {
        ui.event(&mut play, key("Tab", true), ms(8 + 2 * step));
        ui.event(&mut play, key("Tab", false), ms(9 + 2 * step));
        ui.frame(&mut play, ms(9 + 2 * step));
        assert_eq!(
            ui.screens(),
            [ScreenId::Journal],
            "Tab keeps the journal open"
        );
        seen.push(focus(&ui).expect("a focus"));
    }
    assert_eq!(seen[0], crate::screens::journal_view::ids::CLOSE);
    seen.dedup();
    assert_eq!(seen.len(), 4, "each Tab moves the focus: {seen:?}");
    ui.event(&mut play, shift_tab(true), ms(20));
    ui.event(&mut play, shift_tab(false), ms(21));
    assert_eq!(focus(&ui), Some(seen[2]), "Shift+Tab goes back");
    ui.event(&mut play, key("Escape", true), ms(22));
    ui.event(&mut play, key("Escape", false), ms(23));
    ui.frame(&mut play, ms(24));
    assert_eq!(ui.screens(), []);
}

/// A8: a Steam Deck starts with the gamepad input and the Steam Deck symbols; a gamepad id
/// gives the family of that gamepad.
#[test]
fn a_steam_deck_starts_with_its_own_gamepad_symbols() {
    use crate::input::gamepad_ids::PadFamily;
    let deck = Platform::SteamDeck;
    assert_eq!(deck.first_input(), crate::input::detect::InputKind::Gamepad);
    assert_eq!(deck.pad_family(""), PadFamily::SteamDeck);
    assert_eq!(
        deck.pad_family("Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)"),
        PadFamily::Xbox
    );
    assert_eq!(Platform::Linux.pad_family(""), PadFamily::Generic);
}

/// A21: a page cannot end itself, so on the web the menu key Ctrl+L does not ask to quit.
/// Other platforms keep the question of the original.
#[test]
fn ctrl_l_asks_to_quit_only_out_of_the_web() {
    for (platform, asks) in [
        (
            Platform::Web {
                name: "Linux".to_owned(),
            },
            false,
        ),
        (Platform::Linux, true),
    ] {
        let mut play = play();
        let mut ui = Ui::new(platform, Box::new(FakePainter));
        ui.set_viewport(Viewport::new(1440.0, 900.0, 1.0));
        for step in 0..=500 {
            ui.frame(&mut play, ms(step * 20));
        }
        for (code, down) in [
            ("ControlLeft", true),
            ("KeyL", true),
            ("KeyL", false),
            ("ControlLeft", false),
        ] {
            let event = InputEvent::Key {
                code: code.to_owned(),
                key: String::new(),
                down,
                repeat: false,
                mods: Mods {
                    ctrl: true,
                    ..Mods::default()
                },
            };
            ui.event(&mut play, event, ms(10_010));
        }
        ui.frame(&mut play, ms(10_020));
        assert_eq!(play.hud().dialog.is_some(), asks);
    }
}

/// A4: the sound button changes the mute of `Play`, and the next frame tells the host.
#[test]
fn the_sound_button_mutes_the_core_and_tells_the_host() {
    let (mut ui, mut play, _) = desktop();
    let at = center(&ui, widget_id::SOUND);
    click(&mut ui, &mut play, at, ms(100));
    assert!(play.muted());
    let out = ui.frame(&mut play, ms(120));
    assert!(out.requests.contains(&HostRequest::Mute(true)));
    let out = ui.frame(&mut play, ms(140));
    assert!(
        !out.requests
            .iter()
            .any(|r| matches!(r, HostRequest::Mute(_)))
    );
}
