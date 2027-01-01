use std::time::Duration;

use accesskit::{Action, ActionRequest, TreeId};
use da_engine::test_game;
use da_frontend::{Action as PlayAction, Play, Volume};
use da_input::{Change, Device, Transition};

use super::*;
use crate::hit::HitShape;
use crate::hud::{Symbol, widget_id};
use crate::input::{PointerButton, PointerButtons, PointerKind, PointerPhase};
use crate::{DrawItem, Image, RectF, TextStyle};

mod pointers;
mod screen_input;
mod second_screen;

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

/// The game picture has one pixel for each game pixel: the scene scales it up to the canvas,
/// and the host gets the ring picture of the upload once.
#[test]
fn the_play_area_scales_up_one_pixel_for_each_game_pixel() {
    let (mut ui, play, first) = desktop();
    let canvas = ui.play_canvas().expect("a play canvas");
    let grid = crate::fog::block_grid(&canvas);
    let images: Vec<Image> = first
        .scene
        .expect("the first frame draws")
        .parts
        .iter()
        .filter(|part| part.id == hud::part_id::PLAY)
        .flat_map(|part| part.items.iter())
        .filter_map(|item| match item {
            DrawItem::Image(image) => Some(*image),
            _ => None,
        })
        .collect();
    let view = images
        .iter()
        .find(|image| matches!(image.texture, TextureId::GameView { .. }))
        .expect("the game picture");
    assert_eq!(
        (view.source.width, view.source.height),
        (grid.columns.cast_unsigned(), grid.rows.cast_unsigned())
    );
    assert_eq!(view.integer_scale(), Some(canvas.block.cast_unsigned()));
    assert_eq!(
        ui.take_game_ring().is_some(),
        play.play_area_ring(false).is_ok()
    );
    assert!(ui.take_game_ring().is_none(), "only once");
}

#[test]
fn a_new_viewport_gives_a_full_scene_again() {
    let (mut ui, mut play, _) = desktop();
    ui.set_viewport(Viewport::new(1280.0, 800.0, 1.0));
    let out = ui.frame(&mut play, Duration::ZERO);
    assert_eq!(out.damage, Damage::full(1280, 800));
    assert!(out.requests.contains(&HostRequest::UploadGamePicture));
}

/// A new renderer has no pixels from before: it needs all again, also when nothing changed.
#[test]
fn a_new_renderer_gets_a_full_scene_with_no_change() {
    let (mut ui, mut play, _) = desktop();
    assert!(ui.frame(&mut play, Duration::ZERO).scene.is_none());
    ui.textures_lost();
    let out = ui.frame(&mut play, Duration::ZERO);
    assert!(out.scene.is_some());
    assert_eq!(out.damage, Damage::full(1440, 900));
    assert!(out.requests.contains(&HostRequest::UploadGamePicture));
}

/// With no accessibility updates the frames send none, the full tree stays, and the first
/// update after they come back is the full tree.
#[test]
fn a_host_with_no_screen_reader_gets_no_accessibility_updates() {
    let (mut ui, mut play, _) = desktop();
    ui.set_a11y_updates(false);
    assert!(ui.frame(&mut play, ms(1)).a11y.is_none());
    let full = ui.a11y_full_tree().expect("the tree");
    ui.set_a11y_updates(true);
    ui.set_viewport(Viewport::new(1280.0, 800.0, 1.0));
    let update = ui.frame(&mut play, ms(2)).a11y.expect("an update");
    assert!(update.tree.is_some(), "a full update");
    assert_eq!(update.nodes.len(), full.nodes.len());
}

/// The language follows the system while the player chose it, else the choice of the
/// player; a change draws all again.
#[test]
fn a_language_change_draws_all_again() {
    use da_i18n::{Language, LanguageChoice, current};
    let (mut ui, mut play, _) = desktop();
    let full = Damage::full(1440, 900);
    ui.frame(&mut play, ms(1));
    assert!(
        ui.frame(&mut play, ms(2)).scene.is_none(),
        "nothing changed"
    );
    assert_eq!(current(), Language::English);
    ui.set_system_languages(&["es-ES", "en-US"]);
    let out = ui.frame(&mut play, ms(3));
    assert_eq!(current(), Language::Spanish);
    assert_eq!(out.damage, full);
    let names = |ui: &mut Ui| -> Vec<String> {
        let tree = ui.a11y_full_tree().expect("the tree");
        tree.nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(str::to_owned))
            .collect()
    };
    assert!(names(&mut ui).iter().any(|name| name == "Opciones"));
    play.set_language_choice(LanguageChoice::Fixed(Language::English));
    assert_eq!(ui.frame(&mut play, ms(4)).damage, full);
    assert_eq!(current(), Language::English);
    assert!(names(&mut ui).iter().any(|name| name == "Options"));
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
fn a_ctrl_click_in_the_view_is_a_right_click_until_its_release() {
    let (mut ui, _, _) = desktop();
    let view = center(&ui, widget_id::VIEW);
    let item = center(&ui, widget_id::ITEM_FIRST);
    let sample = |phase, at: PointF| {
        crate::input::to_core::PointerSample::of(&pointer(PointerKind::Mouse, phase, at), ms(1))
            .expect("a pointer")
    };
    let button = |ui: &mut Ui, phase, at| ui.ctrl_click(sample(phase, at), at).button;
    assert_eq!(
        button(&mut ui, PointerPhase::Down, view),
        PointerButton::Primary
    );
    button(&mut ui, PointerPhase::Up, view);
    ui.mods.ctrl = true;
    assert_eq!(
        button(&mut ui, PointerPhase::Down, item),
        PointerButton::Primary,
        "not on a part of the HUD"
    );
    button(&mut ui, PointerPhase::Up, item);
    assert_eq!(
        button(&mut ui, PointerPhase::Down, view),
        PointerButton::Secondary
    );
    ui.mods.ctrl = false;
    assert_eq!(
        button(&mut ui, PointerPhase::Move, view),
        PointerButton::Secondary
    );
    assert_eq!(
        button(&mut ui, PointerPhase::Up, view),
        PointerButton::Secondary
    );
    assert_eq!(
        button(&mut ui, PointerPhase::Down, view),
        PointerButton::Primary
    );
}

/// The game picture stays still behind the journal; the newest picture comes when the
/// journal closes.
#[test]
fn the_game_picture_stays_still_behind_the_journal() {
    let (mut ui, mut play, _) = desktop();
    ui.event(&mut play, key("KeyJ", true), ms(5));
    ui.event(&mut play, key("KeyJ", false), ms(6));
    ui.frame(&mut play, ms(7));
    assert_eq!(ui.screens(), [ScreenId::Journal]);
    let frame = ui.game_frame;
    let uploads = (0..300)
        .map(|step| ui.frame(&mut play, ms(8 + step * 16)))
        .filter(|out| out.requests.contains(&HostRequest::UploadGamePicture))
        .count();
    assert_eq!((ui.game_frame, uploads), (frame, 0));
    assert!(ui.held_picture, "the picture changed behind the journal");
    ui.event(&mut play, key("Escape", true), ms(5000));
    ui.event(&mut play, key("Escape", false), ms(5000));
    let out = ui.frame(&mut play, ms(5001));
    assert_eq!(ui.screens(), []);
    assert!(out.requests.contains(&HostRequest::UploadGamePicture));
    assert_eq!(ui.game_frame, frame + 1);
}

/// Under any screen the game picture stays still, also when input reaches the game: a new
/// picture makes the GPU blur all the window again (on the Apple TV HD, Options went down
/// to 34 fps). A toggle of Options can change the look of the game: it gives a new
/// picture.
#[test]
fn the_game_picture_stays_still_behind_options_until_a_toggle_changes() {
    let (mut ui, mut play, _) = desktop();
    ui.open_options(&mut play, ms(5));
    ui.frame(&mut play, ms(6));
    assert_eq!(ui.screens(), [ScreenId::Options]);
    let frame = ui.game_frame;
    let uploads = (0..100)
        .map(|step| {
            for change in [Change::Down, Change::Up] {
                play.input(Transition {
                    device: Device::program(9),
                    action: PlayAction::TestItems,
                    change,
                    time: ms(8 + step * 16),
                });
            }
            ui.frame(&mut play, ms(8 + step * 16))
        })
        .filter(|out| out.requests.contains(&HostRequest::UploadGamePicture))
        .count();
    assert_eq!((ui.game_frame, uploads), (frame, 0));
    let on = play.toggles().is_on(da_frontend::Toggle::SmoothMovement);
    play.set_toggle(da_frontend::Toggle::SmoothMovement, !on);
    let out = ui.frame(&mut play, ms(3000));
    assert!(out.requests.contains(&HostRequest::UploadGamePicture));
    assert_eq!(ui.game_frame, frame + 1);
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

/// The center circle of the walk pad is a stick (the user, 2026-12-13): it follows a finger
/// that pressed it, at most to the edge of the pad, and the walk follows its direction. A
/// press on an arrow does not move it.
#[test]
fn the_center_of_the_walk_pad_is_a_stick() {
    let mut play = play();
    let mut ui = ui(Viewport::new(844.0, 390.0, 3.0));
    ui.tracker.use_input(InputKind::Touch, None);
    ui.lay_out();
    ui.frame(&mut play, ms(1));
    let Some(HitShape::Circle { center, radius }) = ui
        .hits
        .region(widget_id::WALK_PAD)
        .map(|region| region.shape)
    else {
        panic!("the touch layout has a round walk pad");
    };
    let touch = |ui: &mut Ui, play: &mut Play, phase, x: f32, y: f32, time| {
        let at = PointF {
            x: center.x + x * radius,
            y: center.y + y * radius,
        };
        ui.event(play, pointer(PointerKind::Touch, phase, at), ms(time));
    };
    touch(&mut ui, &mut play, PointerPhase::Down, 0.0, 0.0, 2);
    assert_eq!(ui.pointers.knob(), [0, 0]);
    assert_eq!(ui.pointers.walk_held(), crate::hud::WalkHeld::default());
    // Half the radius right: a quarter of the pad size.
    touch(&mut ui, &mut play, PointerPhase::Move, 0.5, 0.0, 3);
    assert_eq!(ui.pointers.knob(), [250, 0]);
    assert!(ui.pointers.walk_held().right);
    // Far out down: the stick stops at the edge of the pad, 0.5 − 0.17 of its size.
    touch(&mut ui, &mut play, PointerPhase::Move, 0.0, 3.0, 4);
    assert_eq!(ui.pointers.knob(), [0, 330]);
    assert!(ui.pointers.walk_held().down && !ui.pointers.walk_held().right);
    touch(&mut ui, &mut play, PointerPhase::Up, 0.0, 3.0, 5);
    assert_eq!(ui.pointers.knob(), [0, 0]);
    assert_eq!(ui.pointers.walk_held(), crate::hud::WalkHeld::default());
    // A press on an arrow walks with no stick.
    touch(&mut ui, &mut play, PointerPhase::Down, 0.0, -0.8, 6);
    assert!(ui.pointers.walk_held().up);
    assert_eq!(ui.pointers.knob(), [0, 0]);
}

/// A turn of the phone can lose the release of a finger: a new finger on the walk pad then
/// takes it, and its direction counts.
#[test]
fn a_new_finger_takes_the_walk_pad_from_a_lost_one() {
    let mut play = play();
    let mut ui = ui(Viewport::new(844.0, 390.0, 3.0));
    ui.tracker.use_input(InputKind::Touch, None);
    ui.lay_out();
    ui.frame(&mut play, ms(1));
    let Some(HitShape::Circle { center, radius }) = ui
        .hits
        .region(widget_id::WALK_PAD)
        .map(|region| region.shape)
    else {
        panic!("the touch layout has a round walk pad");
    };
    let press = |id, y: f32| InputEvent::Pointer {
        id,
        kind: PointerKind::Touch,
        phase: PointerPhase::Down,
        x: center.x,
        y: center.y + y * radius,
        button: PointerButton::Primary,
        buttons: PointerButtons {
            primary: true,
            ..PointerButtons::default()
        },
    };
    ui.event(&mut play, press(1, -0.8), ms(2));
    assert!(ui.pointers.walk_held().up);
    // Finger 1 has no release; finger 2 presses the lower part.
    ui.event(&mut play, press(2, 0.8), ms(3));
    assert!(ui.pointers.walk_held().down && !ui.pointers.walk_held().up);
}

#[test]
fn a_loss_of_the_focus_ends_the_held_controls() {
    let mut play = play();
    let mut ui = ui(Viewport::new(844.0, 390.0, 3.0));
    ui.tracker.use_input(InputKind::Touch, None);
    ui.lay_out();
    ui.frame(&mut play, ms(1));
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
        ms(2),
    );
    assert!(ui.pointers.walk_held().up);
    ui.event(&mut play, InputEvent::Focus { active: false }, ms(3));
    assert_eq!(ui.pointers.walk_held(), crate::hud::WalkHeld::default());
}

/// With no weapon the Attack button is dimmed and a press holds nothing: the engine
/// attacks only with a weapon (the user, 2026-12-13).
#[test]
fn with_no_weapon_the_attack_button_is_dimmed_and_does_nothing() {
    let mut play = play();
    let mut ui = ui(Viewport::new(844.0, 390.0, 3.0));
    ui.tracker.use_input(InputKind::Touch, None);
    ui.lay_out();
    ui.frame(&mut play, ms(1));
    assert!(play.hud().weapon.is_none());
    assert_eq!(
        super::state::hud_state(&play, &ui).touch.attack,
        crate::hud::AttackMode::Off
    );
    let attack = center(&ui, widget_id::ATTACK);
    ui.event(
        &mut play,
        pointer(PointerKind::Touch, PointerPhase::Down, attack),
        ms(2),
    );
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
fn the_cursor_is_not_allowed_over_a_disabled_control() {
    let mut play = play();
    assert!(!play.has_map());
    let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
    ui.frame(&mut play, Duration::ZERO);
    let map = center(&ui, widget_id::MAP_BUTTON);
    ui.event(
        &mut play,
        pointer(PointerKind::Mouse, PointerPhase::Move, map),
        ms(1),
    );
    assert_eq!(ui.frame(&mut play, ms(2)).cursor, Cursor::NotAllowed);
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

/// The device point of the play-area pixel (`x`, `y`).
fn point_of_pixel(ui: &Ui, (x, y): (i32, i32)) -> PointF {
    let view = ui.view_rect().unwrap();
    #[expect(clippy::cast_precision_loss, reason = "small numbers")]
    let at = |pixel: i32, start: i32, size: u32| {
        start as f32 + (pixel as f32 + 0.5) * size as f32 / 288.0
    };
    PointF::new(at(x, view.x, view.width), at(y, view.y, view.height))
}

/// The mouse over the item that Marcus gives after his speech (it blinks on its cell until
/// a click takes it) shows the grab cursor, and the arrow on the hero cell (user,
/// 2026-12-15). Up from the start walks into his office and into his desk.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_cursor_grabs_over_the_item_that_marcus_gives() {
    use da_input::{Change, Device, KeyCode};
    let root = da_test_data::INDY_SPANISH.folder();
    let read = |name: &str| std::fs::read(root.join(name)).unwrap();
    let game =
        da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
    let mut play = Play::new(game, 0);
    play.start_world().unwrap();
    let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
    let mut time = Duration::ZERO;
    let run = |ui: &mut Ui, play: &mut Play, time: &mut Duration, millis: u64| {
        let end = *time + ms(millis);
        while *time < end {
            *time += ms(10);
            ui.frame(play, *time);
        }
    };
    run(&mut ui, &mut play, &mut time, 500);
    // A held Up key, with the repeats of the system, until Marcus speaks.
    for _ in 0..600 {
        play.key(
            Device::KEYBOARD,
            Some(KeyCode::ArrowUp),
            None,
            Change::Down,
            time,
        );
        run(&mut ui, &mut play, &mut time, 33);
        if play.hud().text.is_some() {
            break;
        }
    }
    play.key(
        Device::KEYBOARD,
        Some(KeyCode::ArrowUp),
        None,
        Change::Up,
        time,
    );
    assert!(play.hud().text.is_some(), "{}", play.status());
    for change in [Change::Down, Change::Up] {
        play.key(Device::KEYBOARD, Some(KeyCode::Enter), None, change, time);
        run(&mut ui, &mut play, &mut time, 100);
    }
    assert!(play.hud().found_item.is_some(), "{}", play.status());
    let pixel = (0..288)
        .step_by(32)
        .flat_map(|y| (0..288).step_by(32).map(move |x| (x + 16, y + 16)))
        .find(|&(x, y)| play.item_at(x, y))
        .expect("the found item in the view");
    let mut cursor_at = |pixel| {
        let point = point_of_pixel(&ui, pixel);
        ui.event(
            &mut play,
            pointer(PointerKind::Mouse, PointerPhase::Move, point),
            time,
        );
        time += ms(10);
        ui.frame(&mut play, time).cursor
    };
    assert_eq!(
        cursor_at(pixel),
        Cursor::Grab,
        "{} at {pixel:?}",
        play.status()
    );
    assert_eq!(cursor_at((pixel.0, pixel.1 + 64)), Cursor::Arrow);
}

/// A phone with a long speech open (`Play::debug_show_text`), and the center of its text.
fn phone_with_a_long_speech() -> (Ui, Play, PointF) {
    let mut play = play();
    play.set_debug_mode(true);
    let mut ui = ui(Viewport::new(390.0, 844.0, 1.0));
    ui.frame(&mut play, ms(0));
    play.debug_show_text(&"Hola, Dr. Jones. Soy un autor americano. ".repeat(30));
    ui.frame(&mut play, ms(1));
    let text = play.hud().text.expect("the speech");
    assert!(text.last_scroll > 10, "a long speech: {}", text.last_scroll);
    let center = center(&ui, widget_id::BUBBLE);
    (ui, play, center)
}

/// A finger that moves up from `start`, `step` px each 16 ms for 5 moves, and lifts at
/// `end_ms` (the last move is at 90 ms).
fn swipe_up(ui: &mut Ui, play: &mut Play, start: PointF, step: f32, end_ms: u64) {
    let touch = PointerKind::Touch;
    ui.event(play, pointer(touch, PointerPhase::Down, start), ms(10));
    let mut point = start;
    for index in 1..=5_u8 {
        point = PointF::new(start.x, start.y - f32::from(index) * step);
        ui.event(
            play,
            pointer(touch, PointerPhase::Move, point),
            ms(10 + u64::from(index) * 16),
        );
    }
    ui.event(play, pointer(touch, PointerPhase::Up, point), ms(end_ms));
}

fn bubble_scroll(play: &Play) -> usize {
    play.hud().text.map_or(0, |text| text.scroll)
}

/// A quick finger swipe on the speech bubble goes on after the finger lifts and stops
/// (`input::fling`); a touch stops it at once.
#[test]
fn a_finger_swipe_on_the_speech_glides_after_the_finger_lifts() {
    let (mut ui, mut play, center) = phone_with_a_long_speech();
    swipe_up(&mut ui, &mut play, center, 16.0, 91);
    let lifted = bubble_scroll(&play);
    assert!(lifted > 0, "the text follows the finger");
    ui.frame(&mut play, ms(300));
    let gliding = bubble_scroll(&play);
    assert!(gliding > lifted, "it goes on: {lifted} then {gliding}");
    let touch = pointer(PointerKind::Touch, PointerPhase::Down, center);
    ui.event(&mut play, touch, ms(301));
    ui.frame(&mut play, ms(800));
    assert_eq!(bubble_scroll(&play), gliding, "a touch stops it");
    let up = pointer(PointerKind::Touch, PointerPhase::Up, center);
    ui.event(&mut play, up, ms(802));
    assert!(
        play.hud().text.is_some(),
        "the end of the touch that stopped it is no tap"
    );
}

/// A slow drag, or a finger that stops before it lifts, gives no glide.
#[test]
fn a_slow_drag_on_the_speech_does_not_glide() {
    for (step, end_ms) in [(3.0, 91), (16.0, 400)] {
        let (mut ui, mut play, center) = phone_with_a_long_speech();
        swipe_up(&mut ui, &mut play, center, step, end_ms);
        let lifted = bubble_scroll(&play);
        ui.frame(&mut play, ms(end_ms + 500));
        assert_eq!(
            bubble_scroll(&play),
            lifted,
            "step {step}, lift at {end_ms} ms"
        );
    }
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
fn the_atlas_takes_each_tile_in_once_and_keeps_it() {
    let (mut ui, play, out) = desktop();
    assert!(out.requests.contains(&HostRequest::UploadTiles));
    let places: Vec<(u32, u32)> = ui
        .take_new_tiles(&play)
        .into_iter()
        .map(|(origin, tile)| {
            assert_eq!(
                (tile.texture, tile.width, tile.height),
                (TextureId::Tiles, 32, 32)
            );
            origin
        })
        .collect();
    let expected: Vec<(u32, u32)> = ui
        .atlas_tiles
        .iter()
        .filter(|&&tile| play.item_picture(tile).is_ok())
        .map(|&tile| {
            let at = hud::tile_source(tile);
            (at.x.unsigned_abs(), at.y.unsigned_abs())
        })
        .collect();
    assert_eq!(places, expected);
    assert!(
        ui.take_new_tiles(&play).is_empty(),
        "each tile goes to the host once"
    );

    let mut state = ui.hud_state(&play, Duration::ZERO);
    let shown = state.items.clone();
    state.items.clear();
    state.weapon = None;
    assert!(
        !ui.take_in_tiles(&state),
        "a tile that leaves the HUD stays in the atlas"
    );
    state.items.clone_from(&shown);
    assert!(
        !ui.take_in_tiles(&state),
        "a tile that shows again needs no upload"
    );

    let new = (0..u16::try_from(play.game().tiles.len()).unwrap())
        .find(|tile| !ui.atlas_tiles.contains(tile) && play.item_picture(*tile).is_ok())
        .expect("a tile that the atlas does not have");
    let mut item = shown[0].clone();
    item.tile = new;
    state.items.push(item);
    assert!(ui.take_in_tiles(&state));
    let at = hud::tile_source(new);
    let parts = ui.take_new_tiles(&play);
    assert_eq!(parts.len(), 1, "only the new tile");
    assert_eq!(parts[0].0, (at.x.unsigned_abs(), at.y.unsigned_abs()));
    assert_eq!(parts[0].1.rgba, play.item_picture(new).unwrap().rgba);
}

#[test]
fn the_tile_atlas_has_the_tiles_of_the_hud_at_their_places() {
    let (ui, play, _) = desktop();
    let atlas = ui
        .tile_atlas(&play)
        .expect("the first frame names the tiles");
    assert_eq!(atlas.texture, TextureId::Tiles);
    assert!(ui.atlas_tiles.contains(&play.map_item().unwrap_or(0)));
    assert_eq!(atlas.width, 64 * 32);
    let tiles = u32::try_from(play.game().tiles.len()).unwrap();
    assert_eq!(
        atlas.height,
        tiles.div_ceil(64) * 32,
        "a place for each tile of the game"
    );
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
    use crate::dialogs::DialogId;
    use crate::dialogs::{SeedKey, SeedPad};
    use crate::screens::ScreenId;
    use crate::screens::dialog_view::{dialog_widget, seed_key_id as key_id, widget_id as dialog};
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

    /// New game with a keyboard: the seed field with the focus is in the spotlight with no
    /// pad; the digit keys type, Backspace and Delete remove, and a paste (also with no
    /// focus on the field: it is the only text field) puts the digits of its text in it. Tab takes the focus and the spotlight away.
    #[test]
    fn the_keyboard_types_and_pastes_in_the_seed_field() {
        let (mut ui, mut play) = opened(DialogId::NewGame);
        let (seed, pad) = ui.seed_field();
        let seed = seed.to_owned();
        assert_eq!(
            seed.len(),
            10,
            "the prefilled seed has all the digits: {seed}"
        );
        assert!(seed.bytes().all(|byte| byte.is_ascii_digit()));
        assert_eq!(pad, None);
        ui.text_entered("5");
        assert_eq!(
            ui.seed_field().0,
            "5",
            "New game takes a paste without the focus"
        );
        assert!(!ui.seed_spotlight());
        tap_key(&mut ui, &mut play, "ShiftLeft", ms(3));
        ui.focus = Some(dialog::SEED);
        assert!(ui.seed_spotlight());
        for code in ["Delete", "Digit4", "Numpad2", "Digit7", "Backspace"] {
            tap_key(&mut ui, &mut play, code, ms(4));
        }
        assert_eq!(ui.seed_field(), ("42", None), "no pad for the keyboard");
        ui.text_entered(" 7 a 8 ");
        assert_eq!(ui.seed_field().0, "78");
        tap_key(&mut ui, &mut play, "Tab", ms(5));
        assert!(!ui.seed_spotlight());
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::NewGame)]);
    }

    /// New game with a mouse or a finger: a press of the seed field shows the pad with no
    /// focus on a key; its keys type, and a press outside the field and the pad hides
    /// them and takes the focus away.
    #[test]
    fn a_press_of_the_seed_field_shows_the_digit_pad() {
        let (mut ui, mut play) = opened(DialogId::NewGame);
        ui.text_entered("1");
        let field = center(&ui, dialog::SEED);
        click(&mut ui, &mut play, field, ms(3));
        ui.frame(&mut play, ms(3));
        assert_eq!(ui.focus, Some(dialog::SEED));
        assert_eq!(ui.seed_field().1, Some(SeedPad { focus: None }));
        assert!(ui.seed_spotlight());
        ui.text_entered("123");
        ui.frame(&mut play, ms(3));
        let at = center(&ui, key_id(SeedKey::Digit(5)));
        click(&mut ui, &mut play, at, ms(4));
        let at = center(&ui, key_id(SeedKey::Digit(0)));
        click(&mut ui, &mut play, at, ms(5));
        let at = center(&ui, key_id(SeedKey::Delete));
        click(&mut ui, &mut play, at, ms(6));
        assert_eq!(ui.seed_field().0, "1235");
        let at = center(&ui, key_id(SeedKey::Done));
        click(&mut ui, &mut play, at, ms(7));
        assert!(
            ui.seed_field().1.is_some(),
            "Done is off until the field is complete"
        );
        ui.text_entered("1234567890");
        ui.frame(&mut play, ms(8));
        let at = center(&ui, key_id(SeedKey::Done));
        click(&mut ui, &mut play, at, ms(8));
        assert_eq!(ui.seed_field().1, None, "Done hides the complete field");
        assert_eq!(ui.focus, None, "and the field leaves the spotlight");
        let field = center(&ui, dialog::SEED);
        click(&mut ui, &mut play, field, ms(8));
        ui.frame(&mut play, ms(8));
        ui.text_entered("1235");
        click(&mut ui, &mut play, PointF::new(2.0, 2.0), ms(8));
        ui.frame(&mut play, ms(8));
        assert_eq!(ui.seed_field(), ("1235", None));
        assert_eq!(ui.focus, None);
        assert!(!ui.seed_spotlight());
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::NewGame)]);

        let field = center(&ui, dialog::SEED);
        ui.event(
            &mut play,
            pointer(PointerKind::Touch, PointerPhase::Down, field),
            ms(9),
        );
        ui.event(
            &mut play,
            pointer(PointerKind::Touch, PointerPhase::Up, field),
            ms(9),
        );
        assert_eq!(
            ui.seed_field().1,
            Some(SeedPad { focus: None }),
            "a tap too"
        );
    }

    /// New game with a gamepad: A on the seed field shows the pad with the focus on 1. The
    /// directions move over the keys, A presses one, Done hides the pad when the field is
    /// complete, and B hides it but keeps the dialog.
    #[test]
    fn a_gamepad_types_the_seed_with_the_digit_pad() {
        let mut play = play();
        let mut ui = Ui::new(Platform::Linux, Box::new(FakePainter));
        ui.set_viewport(Viewport::new(1440.0, 900.0, 1.0));
        ui.frame(&mut play, ms(0));
        ui.open_dialog(&mut play, DialogId::NewGame, ms(1));
        ui.frame(&mut play, ms(2));
        ui.focus = Some(dialog::SEED);
        ui.text_entered("12345678");
        let press = |ui: &mut Ui, play: &mut Play, button: usize, at: u64| {
            ui.event(play, pad(&[button]), ms(at));
            ui.event(play, pad(&[]), ms(at + 1));
        };
        let focus = |ui: &Ui| ui.seed_field().1.and_then(|pad| pad.focus);
        press(&mut ui, &mut play, 0, 3);
        assert_eq!(focus(&ui), Some(SeedKey::Digit(1)));
        press(&mut ui, &mut play, 0, 5);
        assert_eq!(ui.seed_field().0, "123456781");
        press(&mut ui, &mut play, 13, 7);
        for at in [9, 11, 13, 15] {
            press(&mut ui, &mut play, 15, at);
        }
        assert_eq!(focus(&ui), Some(SeedKey::Digit(0)));
        press(&mut ui, &mut play, 0, 17);
        assert_eq!(ui.seed_field().0, "1234567810");
        press(&mut ui, &mut play, 13, 19);
        assert_eq!(focus(&ui), Some(SeedKey::Done));
        press(&mut ui, &mut play, 0, 21);
        assert_eq!(ui.seed_field(), ("1234567810", None), "Done hides the pad");
        press(&mut ui, &mut play, 0, 23);
        assert!(ui.seed_field().1.is_some());
        press(&mut ui, &mut play, 1, 25);
        assert_eq!(ui.seed_field().1, None, "B hides the pad");
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::NewGame)]);
    }

    /// The dialogs of *Yoda Stories* are holograms. The journal draws its own window.
    #[test]
    fn the_dialogs_of_yoda_stories_are_holograms() {
        let (mut ui, _) = opened(DialogId::Quit);
        let quit = ScreenId::Dialog(DialogId::Quit);
        assert!(!ui.is_hologram(quit));
        ui.skin = crate::skin::Skin::DeepSpace;
        assert!(ui.is_hologram(quit));
        assert!(ui.is_hologram(ScreenId::Options));
        assert!(!ui.is_hologram(ScreenId::Journal));
    }

    /// New game with the files of both games: the window takes the colors of the picked game,
    /// and Start asks the host for it. The game in play does not change.
    #[test]
    fn new_game_asks_the_host_for_the_other_game() {
        use crate::screens::dialog_view::widget_id::GAME_YODA;
        use crate::skin::Skin;
        use crate::{Paint, PartId, TextureId};
        let (mut ui, mut play) = opened(DialogId::NewGame);
        ui.set_both_games(true);
        ui.frame(&mut play, ms(3));
        let sheet = |ui: &mut Ui, play: &mut Play, time| {
            ui.previous = None;
            let scene = ui.frame(play, time).scene.expect("a scene");
            let part = scene.parts.iter().find(|part| part.id == PartId(200));
            let tints = scene.parts.iter().flat_map(|part| &part.items);
            let tints: Vec<_> = tints
                .filter_map(|item| match item {
                    DrawItem::Backdrop(layer) => Some(layer.tint),
                    _ => None,
                })
                .collect();
            (part.expect("the window").items.clone(), tints)
        };
        let before = sheet(&mut ui, &mut play, ms(4));
        ui.a11y_action(&mut play, request(GAME_YODA, Action::Click), ms(5));
        let after = sheet(&mut ui, &mut play, ms(6));
        let panel = crate::theme::panel::P2;
        let has = |items: &[DrawItem], color| {
            items.iter().any(|item| {
                matches!(item, DrawItem::Fill { paint: Paint::Solid(fill), .. } if *fill == color)
            })
        };
        assert!(has(&before.0, panel) && !has(&after.0, panel));
        let holocron = |items: &[DrawItem]| {
            items.iter().any(|item| {
                matches!(item, DrawItem::Image(image) if image.texture == TextureId::Holocron)
            })
        };
        assert!(holocron(&after.0) && !holocron(&before.0));
        assert_eq!(before.1.len(), 1);
        assert_eq!(before.1, after.1, "the layer over the game");
        assert_eq!(ui.skin(), Skin::Expedition);

        ui.modal.dialogs.set_seed_text("77");
        tap_key(&mut ui, &mut play, "Enter", ms(7));
        let out = ui.frame(&mut play, ms(8));
        let world = crate::dialogs::NewWorld {
            game: da_formats::GameKind::Yoda,
            size: 2,
            seed: Some(77),
        };
        assert!(out.requests.contains(&HostRequest::PlayGame(world)));
        assert_eq!(ui.screens(), []);
        assert_eq!(play.game_kind(), da_formats::GameKind::Indy);
    }

    /// Share files: Restart asks the host to start again, only when both needed game files
    /// are there.
    #[test]
    fn share_files_restarts_only_with_the_needed_files() {
        let (mut ui, mut play) = opened(DialogId::ShareFiles);
        let mut files = crate::screens::files::Given {
            game: Some(da_formats::GameKind::Indy),
            data: Some("desktop.daw".to_owned()),
            ..Default::default()
        };
        ui.set_game_files(files.clone());
        tap_key(&mut ui, &mut play, "Enter", ms(3));
        let out = ui.frame(&mut play, ms(4));
        assert!(!out.requests.contains(&HostRequest::RestartGame));
        files.program = Some("deskadv.exe".to_owned());
        ui.set_game_files(files);
        tap_key(&mut ui, &mut play, "Enter", ms(5));
        let out = ui.frame(&mut play, ms(6));
        assert!(out.requests.contains(&HostRequest::RestartGame));
    }

    /// Share files of iOS: the button gives the link with the code. A tap on the QR code shows
    /// it large over the window, and a tap outside goes back; the server runs all the time.
    #[test]
    fn share_files_of_ios_sends_the_link_and_shows_the_large_code() {
        use crate::screens::dialog_view::widget_id as w;
        let mut play = play();
        let mut ui = Ui::new(Platform::Ios, Box::new(FakePainter));
        ui.set_viewport(Viewport::new(390.0, 844.0, 1.0));
        ui.frame(&mut play, ms(0));
        ui.open_dialog(&mut play, DialogId::ShareFiles, ms(1));
        let shares = |out: &FrameOut| -> Vec<bool> {
            let share = |request: &HostRequest| match request {
                HostRequest::ShareFiles(on) => Some(*on),
                _ => None,
            };
            out.requests.iter().filter_map(share).collect()
        };
        assert_eq!(shares(&ui.frame(&mut play, ms(2))), [true]);
        ui.set_share_state(crate::dialogs::ShareState::Running {
            url: "http://192.168.1.20:8080".to_owned(),
            code: "925372".to_owned(),
        });
        ui.frame(&mut play, ms(3));
        let send = center(&ui, w::CONTINUE);
        click(&mut ui, &mut play, send, ms(400));
        let out = ui.frame(&mut play, ms(401));
        let link = "http://192.168.1.20:8080/?code=925372".to_owned();
        assert!(out.requests.contains(&HostRequest::SendLink(link)));

        let code = center(&ui, w::SHARE_QR);
        click(&mut ui, &mut play, code, ms(800));
        assert_eq!(shares(&ui.frame(&mut play, ms(801))), []);
        let share = ScreenId::Dialog(DialogId::ShareFiles);
        let large = ScreenId::Dialog(DialogId::ShareCode);
        assert_eq!(ui.screens(), [share, large]);
        click(&mut ui, &mut play, PointF::new(4.0, 4.0), ms(1200));
        assert_eq!(shares(&ui.frame(&mut play, ms(1201))), []);
        assert_eq!(ui.screens(), [share]);
        click(&mut ui, &mut play, PointF::new(4.0, 4.0), ms(1600));
        assert_eq!(shares(&ui.frame(&mut play, ms(1601))), [false]);
        assert_eq!(ui.screens(), []);
    }

    /// The pictures of the icons come a few in each frame, each one once. A press takes the
    /// icon and the dialog stays open; the next start tells the icon to the host.
    #[test]
    fn a_press_takes_the_app_icon_and_the_next_start_has_it() {
        use crate::screens::dialog_view::{icon_choice::icon_id, widget_id};
        use da_app_icon::AppIcon;
        let mut play = play();
        let mut ui = Ui::new(Platform::MacOs, Box::new(FakePainter));
        ui.set_viewport(Viewport::new(1440.0, 900.0, 1.0));
        ui.frame(&mut play, ms(0));
        ui.open_dialog(&mut play, DialogId::AppIcon, ms(1));
        let mut uploads = 0;
        for time in 2..20 {
            let out = ui.frame(&mut play, ms(time));
            let icon = |request: &&HostRequest| matches!(request, HostRequest::UploadIcon(_));
            uploads += out.requests.iter().filter(icon).count();
        }
        assert_eq!(uploads, AppIcon::all().count());
        assert_eq!(ui.focus, Some(icon_id(AppIcon::default())));

        tap_key(&mut ui, &mut play, "ArrowDown", ms(30));
        ui.frame(&mut play, ms(31));
        let icon = AppIcon::from_name("indy-leather").expect("an icon");
        assert_eq!(ui.focus, Some(icon_id(icon)));
        tap_key(&mut ui, &mut play, "Enter", ms(32));
        let out = ui.frame(&mut play, ms(33));
        assert!(out.requests.contains(&HostRequest::SetAppIcon(icon)));
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::AppIcon)]);
        assert_eq!(play.app_icon(), icon);
        for time in [40, 50] {
            tap_key(&mut ui, &mut play, "ArrowDown", ms(time));
            ui.frame(&mut play, ms(time + 1));
        }
        assert_eq!(ui.focus, Some(widget_id::CLOSE));

        let mut next = Ui::new(Platform::MacOs, Box::new(FakePainter));
        next.set_viewport(Viewport::new(1440.0, 900.0, 1.0));
        let first = next.frame(&mut play, ms(60)).requests;
        assert!(first.contains(&HostRequest::SetAppIcon(icon)));
        let second = next.frame(&mut play, ms(61)).requests;
        assert!(!second.contains(&HostRequest::SetAppIcon(icon)));
    }

    #[test]
    fn gamepad_a_continues_and_gamepad_b_closes() {
        // Rule R1.
        let (mut ui, mut play) = opened(DialogId::GameFiles);
        ui.event(&mut play, pad(&[0]), ms(3));
        ui.event(&mut play, pad(&[]), ms(4));
        let out = ui.frame(&mut play, ms(5));
        assert!(out.requests.contains(&HostRequest::ChangeFiles));
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::GameFiles)]);

        ui.event(&mut play, pad(&[1]), ms(6));
        ui.event(&mut play, pad(&[]), ms(7));
        assert_eq!(ui.screens(), []);
    }

    #[test]
    fn gamepad_b_does_nothing_in_a_dialog_with_no_cancel() {
        // Answer D3. (The end dialogs close in a test: no game ended.)
        let (mut ui, mut play) = opened(DialogId::NoJournal);
        ui.event(&mut play, pad(&[1]), ms(3));
        ui.event(&mut play, pad(&[]), ms(4));
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::NoJournal)]);
        ui.event(&mut play, pad(&[0]), ms(5));
        assert_eq!(ui.screens(), []);
    }

    #[test]
    fn in_new_game_the_d_pad_moves_the_focus_and_a_presses_it() {
        // Answer D3: more than two controls.
        let (mut ui, mut play) = opened(DialogId::NewGame);
        assert_eq!(ui.focus, Some(dialog::CONTINUE));
        ui.event(&mut play, pad(&[13]), ms(3));
        ui.event(&mut play, pad(&[]), ms(4));
        assert_eq!(ui.focus, Some(dialog::CLOSE));
        ui.event(&mut play, pad(&[0]), ms(5));
        assert_eq!(ui.screens(), [], "A pressed Cancel");
    }

    /// The user (2026-12-22): Cancel takes the focus in a dialog with two buttons too.
    #[test]
    fn in_a_dialog_with_two_buttons_the_d_pad_reaches_cancel() {
        let (mut ui, mut play) = opened(DialogId::Replay);
        assert_eq!(ui.focus, Some(dialog::CONTINUE));
        ui.event(&mut play, pad(&[15]), ms(3));
        ui.event(&mut play, pad(&[]), ms(4));
        assert_eq!(ui.focus, Some(dialog::CLOSE));
        ui.event(&mut play, pad(&[0]), ms(5));
        ui.event(&mut play, pad(&[]), ms(6));
        assert_eq!(ui.screens(), [], "A pressed Cancel");
    }

    #[test]
    fn in_new_game_y_opens_a_game_file_and_x_saves_only_when_it_can() {
        // The gamepad buttons of the two links of New game (X: West, Y: North).
        let (mut ui, mut play) = opened(DialogId::NewGame);
        let press = |ui: &mut Ui, play: &mut Play, button: usize, time: u64| {
            ui.event(play, pad(&[button]), ms(time));
            ui.event(play, pad(&[]), ms(time + 1));
            ui.frame(play, ms(time + 2));
        };
        press(&mut ui, &mut play, 3, 3);
        assert_eq!(
            ui.screens(),
            [
                ScreenId::Dialog(DialogId::NewGame),
                ScreenId::Dialog(DialogId::OpenGame)
            ],
            "Y opens a game file"
        );
        let (mut ui, mut play) = opened(DialogId::NewGame);
        press(&mut ui, &mut play, 2, 3);
        // The test game cannot save: the Save link is off, so X does nothing. Y above
        // takes the same press path as an X on a Save link that is on.
        assert!(!play.can_save_world());
        assert_eq!(
            ui.screens(),
            [ScreenId::Dialog(DialogId::NewGame)],
            "X does nothing while the game cannot save"
        );
    }

    #[test]
    fn the_wheel_and_a_drag_scroll_the_items_list() {
        // Answer D4. The test inventory is short: the list gets a made-up height.
        let (mut ui, mut play) = opened(DialogId::Items);
        let view = crate::RectF::new(400.0, 300.0, 400.0, 300.0);
        ui.modal.items_list = Some(crate::screens::sheet::ListScroll {
            view,
            offset: 0.0,
            max: 100.0,
            px: 1.0,
            bar: None,
        });
        let wheel = |dy| InputEvent::Wheel {
            x: 500.0,
            y: 400.0,
            dx: 0.0,
            dy,
            unit: crate::input::WheelUnit::Lines,
        };
        ui.event(&mut play, wheel(1.0), ms(3));
        assert_eq!(ui.modal.items_scroll, Some(crate::ui::WHEEL_LINE));
        ui.event(&mut play, wheel(9.0), ms(4));
        assert_eq!(
            ui.modal.items_scroll,
            Some(100.0),
            "no further than the end"
        );

        let at = |y| PointF::new(500.0, y);
        ui.event(
            &mut play,
            pointer(PointerKind::Touch, PointerPhase::Down, at(400.0)),
            ms(5),
        );
        ui.event(
            &mut play,
            pointer(PointerKind::Touch, PointerPhase::Move, at(430.0)),
            ms(6),
        );
        assert_eq!(
            ui.modal.items_scroll,
            Some(70.0),
            "the list follows the finger"
        );
        ui.event(
            &mut play,
            pointer(PointerKind::Touch, PointerPhase::Up, at(430.0)),
            ms(7),
        );
        assert_eq!(
            ui.screens(),
            [ScreenId::Dialog(DialogId::Items)],
            "no item chosen"
        );
    }

    #[test]
    /// Start makes a world, so the test needs the original data: the test game makes no
    /// world, and the generator would try each seed up to `i32::MAX`.
    #[ignore = "needs the original game files in binary/"]
    fn a_click_on_a_world_size_then_on_start_sets_the_size() {
        let root = da_test_data::INDY_SPANISH.folder();
        let read = |name: &str| std::fs::read(root.join(name)).unwrap();
        let game =
            da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        let mut play = Play::new(game, 0);
        play.start_world().unwrap();
        let before = play.world_seed();
        let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
        ui.frame(&mut play, ms(0));
        ui.open_dialog(&mut play, DialogId::NewGame, ms(1));
        ui.frame(&mut play, ms(2));
        let large = center(&ui, WidgetId(dialog::WORLD_SIZE_FIRST.0 + 3));
        click(&mut ui, &mut play, large, ms(3));
        ui.frame(&mut play, ms(4));
        let start = center(&ui, dialog::CONTINUE);
        click(&mut ui, &mut play, start, ms(5));
        assert_eq!(play.world_size(), 3);
        assert_eq!(ui.screens(), []);
        assert_ne!(
            play.world_seed(),
            before,
            "a new world, also with the first speech open"
        );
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
        let (mut ui, mut play) = opened(DialogId::Replay);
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
        let (mut ui, mut play) = opened(DialogId::Replay);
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
    fn save_gives_the_world_file_to_the_host_in_a_new_save() {
        let (mut ui, mut play) = opened(DialogId::SaveGame);
        if !play.can_save_world() {
            // The test game cannot save now: the note shows and Save is off.
            assert!(ui.modal.dialogs.cannot_save());
            return;
        }
        tap_key(&mut ui, &mut play, "Enter", ms(3));
        let out = ui.frame(&mut play, ms(4));
        let written = out.requests.iter().position(|request| {
            matches!(request, HostRequest::WriteSave { name, picture: Some(_), .. } if name == "Desktop Adventures 1970-01-01 00.00.00.WLD")
        });
        let listed = out
            .requests
            .iter()
            .rposition(|request| *request == HostRequest::ListSaves);
        assert!(written.is_some() && listed > written, "{:?}", out.requests);
        assert_eq!(ui.screens(), []);
    }

    /// A save shows the banner "Game saved" for a short time. (The test game has no world,
    /// so it cannot save: the banner starts as a written save starts it.)
    #[test]
    fn a_save_shows_the_game_saved_banner_for_a_short_time() {
        let (mut ui, mut play, _) = desktop();
        ui.open_options(&mut play, ms(1));
        // Over Options too: the banner is the last part.
        let shows = |out: &FrameOut| {
            out.scene.as_ref().is_some_and(|scene| {
                scene
                    .parts
                    .last()
                    .is_some_and(|part| part.id == crate::hud::part_id::SAVED)
            })
        };
        ui.banner = Some((ms(4), "hud-saved"));
        let out = ui.frame(&mut play, ms(4));
        assert!(shows(&out), "the banner after the save");
        let out = ui.frame(&mut play, ms(4) + super::SAVED_TIME);
        assert!(!shows(&out), "the banner ends");
    }

    /// The banner slides in with an ease out, stays, then fades out.
    #[test]
    fn the_game_saved_banner_slides_in_and_fades_out() {
        let look = |time| crate::hud::paused::saved_look("hud-saved", ms(time), super::SAVED_TIME);
        let total = u64::try_from(super::SAVED_TIME.as_millis()).unwrap_or(u64::MAX);
        assert!(look(0).slide.abs() < 1e-6 && (look(0).opacity - 1.0).abs() < 1e-6);
        assert!(
            look(100).slide > 100.0 / 350.0,
            "ease out: fast at the start"
        );
        let middle = look(total / 2);
        assert!((middle.slide - 1.0).abs() < 1e-6 && (middle.opacity - 1.0).abs() < 1e-6);
        let near_end = look(total - 100);
        assert!(
            near_end.opacity > 0.0 && near_end.opacity < 0.5,
            "fades out at the end"
        );
        assert!((near_end.slide - 1.0).abs() < 1e-6, "no slide out");
    }

    /// The picker of Save with `count` saves, newest first.
    fn save_picker(count: usize) -> (Ui, Play) {
        let (mut ui, mut play) = opened(DialogId::SaveGame);
        let files = (0..count)
            .map(|n| crate::saves::SaveFile {
                name: format!("SAVE{:04}.WLD", n + 1),
                modified_ms: 1_000 * i64::try_from(n).unwrap_or(0),
                bytes: Vec::new(),
                picture: None,
            })
            .collect();
        ui.set_saves(files, 0);
        ui.frame(&mut play, ms(3));
        (ui, play)
    }

    #[test]
    fn save_does_not_list_the_saves_of_the_other_game_and_keeps_their_names() {
        let (mut ui, _) = opened(DialogId::SaveGame);
        let file = |name: &str, bytes: &[u8]| crate::saves::SaveFile {
            name: name.to_owned(),
            modified_ms: 0,
            bytes: bytes.to_vec(),
            picture: None,
        };
        let files = vec![
            file("SAVE0001.WLD", b""),
            file("SAVE0002.WLD", b"YODASAV44"),
        ];
        ui.set_saves(files, 0);
        let saves = ui.modal.dialogs.saves();
        let listed = saves.shown_row(0).map(|(_, row)| row.name.as_str());
        assert_eq!(listed, Some("SAVE0001.WLD"));
        assert_eq!(saves.row_count(true), 2, "New save and one save");
        assert_eq!(
            saves.new_name(),
            "Desktop Adventures 1970-01-01 00.00.00.WLD"
        );
    }

    /// Two saves of the game in play and two of Yoda Stories.
    fn saves_of_two_games() -> Vec<crate::saves::SaveFile> {
        let saves = [
            ("SAVE0001.WLD", "INDYSAV44"),
            ("SAVE0002.WLD", "INDYSAV44"),
            ("SAVE0003.WLD", "YODASAV44"),
            ("SAVE0004.WLD", "YODASAV44"),
        ];
        let file = |(name, bytes): (&str, &str)| crate::saves::SaveFile {
            name: name.to_owned(),
            modified_ms: 0,
            bytes: bytes.as_bytes().to_vec(),
            picture: None,
        };
        saves.map(file).into()
    }

    fn open_with_two_games(both_files: bool) -> (Ui, Play) {
        let (mut ui, mut play, _) = desktop();
        ui.set_both_games(both_files);
        ui.set_saves(saves_of_two_games(), 0);
        ui.open_dialog(&mut play, DialogId::OpenGame, ms(1));
        (ui, play)
    }

    #[test]
    fn the_arrows_go_over_the_tabs_the_saves_the_switch_and_the_buttons() {
        use crate::screens::dialog_view::save_list::row_id;
        let (mut ui, mut play) = open_with_two_games(true);
        ui.frame(&mut play, ms(3));
        let mut time = 10;
        let mut press = |ui: &mut Ui, code: &str| {
            tap_key(ui, &mut play, code, ms(time));
            ui.frame(&mut play, ms(time + 1));
            time += 3;
            ui.focus
        };
        assert_eq!(press(&mut ui, "ArrowUp"), Some(dialog::GAME_INDY));
        assert_eq!(press(&mut ui, "ArrowRight"), Some(dialog::GAME_YODA));
        press(&mut ui, "Enter");
        let saves = ui.modal.dialogs.saves();
        assert_eq!(saves.shown_game(), da_formats::GameKind::Yoda);
        assert_eq!(press(&mut ui, "ArrowDown"), Some(row_id(0)));
        assert_eq!(press(&mut ui, "ArrowDown"), Some(row_id(1)));
        assert_eq!(press(&mut ui, "ArrowDown"), Some(dialog::CONTINUE));
        assert_eq!(press(&mut ui, "ArrowUp"), Some(row_id(1)));

        let (mut ui, mut play) = open_with_two_games(false);
        ui.frame(&mut play, ms(3));
        for (time, id) in [
            (10, row_id(1)),
            (20, dialog::SAVE_UNUSABLE),
            // The saves of the test are no worlds: Open is off.
            (30, dialog::SAVE_EXPORT),
        ] {
            tap_key(&mut ui, &mut play, "ArrowDown", ms(time));
            ui.frame(&mut play, ms(time + 1));
            assert_eq!(ui.focus, Some(id));
        }
    }

    #[test]
    fn a_save_of_the_other_game_asks_the_host_to_change_the_game() {
        let (mut ui, mut play) = open_with_two_games(true);
        let asked = ui.frame(&mut play, ms(3)).requests;
        assert!(asked.contains(&HostRequest::ListSaves), "{asked:?}");
        ui.set_saves(saves_of_two_games(), 0);
        let asked = ui.frame(&mut play, ms(4)).requests;
        assert!(asked.contains(&HostRequest::ReadOtherSaves), "{asked:?}");
        let unread = ui.unread_saves();
        assert_eq!(unread.len(), 2);
        let summary = da_frontend::WorldSummary {
            world_size: Some(1),
            puzzles: 5,
            solved: 2,
        };
        for save in unread {
            ui.set_save_read(save.name, save.modified_ms, Some(&summary), None);
        }
        assert_eq!(ui.unread_saves(), []);
        let at = center(&ui, dialog::GAME_YODA);
        click(&mut ui, &mut play, at, ms(10));
        ui.frame(&mut play, ms(11));
        let at = center(&ui, dialog::CONTINUE);
        click(&mut ui, &mut play, at, ms(20));
        let asked = ui.frame(&mut play, ms(21)).requests;
        let save = asked.iter().find_map(|request| match request {
            HostRequest::PlaySave(save) => Some((save.game, save.name.as_str())),
            _ => None,
        });
        assert_eq!(save, Some((da_formats::GameKind::Yoda, "SAVE0003.WLD")));
    }

    #[test]
    fn a_list_before_the_first_frame_waits_for_the_game_in_play() {
        let mut game = da_engine::test_game::game();
        game.kind = da_formats::GameKind::Yoda;
        let mut play = Play::new(game, 1);
        let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
        ui.set_saves(saves_of_two_games(), 0);
        let asked = ui.frame(&mut play, ms(1)).requests;
        assert!(asked.contains(&HostRequest::ListSaves), "{asked:?}");
        ui.frame(&mut play, ms(2));
        let saves = ui.modal.dialogs.saves();
        assert_eq!(saves.in_play(), da_formats::GameKind::Yoda);
        let broken = saves.rows().iter().filter(|row| row.broken);
        assert!(
            broken.clone().all(|row| row.game == saves.in_play()),
            "the game reads only its own saves"
        );
    }

    fn selected_row(ui: &Ui) -> usize {
        ui.modal.dialogs.saves().selected
    }

    /// A click selects a row, and the row keeps the selection: before, the focus of
    /// "New save" took it back at the next frame.
    #[test]
    fn a_click_selects_a_save_row_and_the_row_stays_selected() {
        let (mut ui, mut play) = save_picker(3);
        let row = crate::screens::dialog_view::save_list::row_id(2);
        let at = center(&ui, row);
        click(&mut ui, &mut play, at, ms(10));
        ui.frame(&mut play, ms(11));
        ui.frame(&mut play, ms(12));
        assert_eq!(selected_row(&ui), 2);
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::SaveGame)]);
        assert!(
            !ui.is_disabled(dialog::SAVE_DELETE),
            "Delete works on a save"
        );
    }

    /// The walk keys and the arrows go from row to row, as the hero walks.
    #[test]
    fn the_walk_keys_and_the_arrows_move_between_save_rows() {
        let (mut ui, mut play) = save_picker(3);
        for (step, (code, row)) in [("KeyS", 1), ("ArrowDown", 2), ("KeyW", 1), ("ArrowUp", 0)]
            .into_iter()
            .enumerate()
        {
            let time = 10 + 3 * u64::try_from(step).unwrap_or(0);
            tap_key(&mut ui, &mut play, code, ms(time));
            ui.frame(&mut play, ms(time + 1));
            assert_eq!(selected_row(&ui), row, "after {code}");
        }
    }

    /// The wheel over the list scrolls it.
    #[test]
    fn the_wheel_scrolls_the_save_list() {
        let (mut ui, mut play) = save_picker(12);
        // The picker reads one save each frame: with all read, only the wheel can change
        // what the screens show (before, it did not build them again).
        for step in 0..20 {
            ui.frame(&mut play, ms(4 + step));
        }
        assert_eq!(ui.modal.dialogs.saves().next_missing(), None);
        let list = ui.modal.items_list.expect("the list of the picker");
        assert!(list.max > 0.0, "more rows than the list shows");
        let at = list.view.center();
        ui.event(
            &mut play,
            InputEvent::Wheel {
                x: at.x,
                y: at.y,
                dx: 0.0,
                dy: 3.0,
                unit: crate::input::WheelUnit::Lines,
            },
            ms(30),
        );
        assert!(ui.modal.items_scroll.is_some_and(|scroll| scroll > 0.0));
        let row = crate::screens::dialog_view::save_list::row_id(3);
        let before = center(&ui, row).y;
        ui.frame(&mut play, ms(31));
        assert!(center(&ui, row).y < before, "the rows move up");
    }

    /// A press on the scroll bar of the save list moves the thumb there, and a drag moves it
    /// with the pointer.
    #[test]
    fn the_scroll_bar_of_the_save_list_takes_presses_and_drags() {
        let (mut ui, mut play) = save_picker(12);
        for step in 0..20 {
            ui.frame(&mut play, ms(4 + step));
        }
        let list = ui.modal.items_list.expect("the list of the picker");
        let bar = list.bar.expect("a bar: more rows than the list shows");
        let bottom = PointF::new(
            bar.track.x + bar.track.width / 2.0,
            bar.track.y + bar.track.height - 1.0,
        );
        ui.event(
            &mut play,
            pointer(PointerKind::Mouse, PointerPhase::Down, bottom),
            ms(30),
        );
        let scroll = ui.modal.items_scroll.expect("a press on the track scrolls");
        assert!((scroll - list.max).abs() < 0.5, "the end of the list");
        let middle = PointF::new(bottom.x, bar.track.y + bar.track.height / 2.0);
        ui.event(
            &mut play,
            pointer(PointerKind::Mouse, PointerPhase::Move, middle),
            ms(31),
        );
        let scroll = ui.modal.items_scroll.expect("a scroll");
        assert!(
            scroll > 0.0 && scroll < list.max,
            "the thumb follows the pointer"
        );
        ui.event(
            &mut play,
            pointer(PointerKind::Mouse, PointerPhase::Up, middle),
            ms(32),
        );
        assert_eq!(
            ui.screens(),
            [ScreenId::Dialog(DialogId::SaveGame)],
            "nothing else"
        );
    }

    /// Delete (the button, or the Delete key) asks in a dialog with the save; Cancel goes
    /// back to the picker, and its Continue deletes the save.
    #[test]
    fn delete_asks_before_it_deletes_the_selected_save() {
        let (mut ui, mut play) = save_picker(2);
        tap_key(&mut ui, &mut play, "ArrowDown", ms(10));
        ui.frame(&mut play, ms(11));
        tap_key(&mut ui, &mut play, "Delete", ms(12));
        ui.frame(&mut play, ms(13));
        assert_eq!(
            ui.screens(),
            [
                ScreenId::Dialog(DialogId::SaveGame),
                ScreenId::Dialog(DialogId::DeleteSave)
            ]
        );
        tap_key(&mut ui, &mut play, "Escape", ms(14));
        ui.frame(&mut play, ms(15));
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::SaveGame)]);
        let at = center(&ui, dialog::SAVE_DELETE);
        click(&mut ui, &mut play, at, ms(16));
        ui.frame(&mut play, ms(17));
        let at = center(&ui, dialog::CONTINUE);
        click(&mut ui, &mut play, at, ms(18));
        let out = ui.frame(&mut play, ms(19));
        assert!(
            out.requests.contains(&HostRequest::DeleteSave {
                name: "SAVE0002.WLD".to_owned()
            }),
            "{:?}",
            out.requests
        );
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::SaveGame)]);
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

    /// Esc opens Options again after Esc closed it, with frames while the key is down: the up
    /// of the Esc that opened Options reaches the game, which else took the next Esc for no
    /// press.
    #[test]
    fn esc_opens_options_again_after_esc_closed_it() {
        let (mut ui, mut play, _) = desktop();
        let mut now = 10;
        let press = |ui: &mut Ui, play: &mut Play, now: &mut u64| {
            ui.event(play, key("Escape", true), ms(*now));
            for _ in 0..6 {
                *now += 16;
                ui.frame(play, ms(*now));
            }
            ui.event(play, key("Escape", false), ms(*now));
            for _ in 0..120 {
                *now += 16;
                ui.frame(play, ms(*now));
            }
            ui.screens().to_vec()
        };
        assert_eq!(
            press(&mut ui, &mut play, &mut now),
            [ScreenId::Options],
            "first open"
        );
        assert_eq!(press(&mut ui, &mut play, &mut now), [], "close");
        assert_eq!(
            press(&mut ui, &mut play, &mut now),
            [ScreenId::Options],
            "open again"
        );
    }

    /// The page around the canvas takes the color of an open bottom sheet (phones), and
    /// keeps the page color with a popup or no screen.
    #[test]
    fn the_page_takes_the_color_of_an_open_bottom_sheet() {
        let (mut ui, mut play, _) = desktop();
        assert_eq!(ui.page_color(), crate::theme::PAGE);
        tap_key(&mut ui, &mut play, "Escape", ms(1));
        ui.frame(&mut play, ms(2));
        assert_eq!(ui.screens(), [ScreenId::Options]);
        assert_eq!(ui.page_color(), crate::theme::PAGE, "a popup");
        ui.set_viewport(Viewport::new(390.0, 844.0, 3.0).with_touch(true));
        ui.frame(&mut play, ms(3));
        assert_eq!(ui.page_color(), crate::theme::panel::P2, "a bottom sheet");
        tap_key(&mut ui, &mut play, "Escape", ms(4));
        ui.frame(&mut play, ms(5));
        assert_eq!(ui.page_color(), crate::theme::PAGE);
    }

    /// Where it fits, Settings is a popover under the Options button; a click on the
    /// button closes it (outside the panel).
    #[test]
    fn settings_is_a_popover_under_the_options_button_where_it_fits() {
        let (mut ui, mut play, _) = desktop();
        let crate::hit::HitShape::Rect(button) = ui
            .hits
            .region(widget_id::OPTIONS)
            .expect("the Options button")
            .shape
        else {
            panic!("a rectangle")
        };
        let options = center(&ui, widget_id::OPTIONS);
        click(&mut ui, &mut play, options, ms(1));
        ui.frame(&mut play, ms(2));
        assert_eq!(ui.screens(), [ScreenId::Options]);
        let panel = ui.last_root.as_ref().expect("a tree").children[0]
            .bounds
            .expect("the panel bounds");
        assert!(
            (panel.x + panel.width.cast_signed() - button.x - button.width.cast_signed()).abs()
                <= 1,
            "right sides: {panel:?} {button:?}"
        );
        let below = panel.y - (button.y + button.height.cast_signed());
        assert!(
            (9..=11).contains(&below),
            "10 px under the button: {panel:?} {button:?}"
        );
        click(&mut ui, &mut play, options, ms(3));
        ui.frame(&mut play, ms(4));
        assert_eq!(ui.screens(), []);
    }

    /// A click outside the panel of a screen closes it, as its close button does; a click
    /// in the panel off the controls does not.
    #[test]
    fn a_click_outside_the_panel_closes_the_screen() {
        let (mut ui, mut play, _) = desktop();
        tap_key(&mut ui, &mut play, "Escape", ms(1));
        ui.frame(&mut play, ms(2));
        assert_eq!(ui.screens(), [ScreenId::Options]);
        let panel = ui.last_root.as_ref().expect("a tree").children[0]
            .bounds
            .expect("the panel bounds");
        #[expect(clippy::cast_precision_loss, reason = "screen sizes are small")]
        let inside = PointF::new(panel.x as f32 + 3.0, panel.y as f32 + 3.0);
        click(&mut ui, &mut play, inside, ms(3));
        ui.frame(&mut play, ms(4));
        assert_eq!(ui.screens(), [ScreenId::Options], "a click in the panel");
        click(&mut ui, &mut play, PointF::new(2.0, 2.0), ms(5));
        ui.frame(&mut play, ms(6));
        assert_eq!(ui.screens(), [], "a click outside the panel");
    }

    /// Copy seed puts the seed on the clipboard and says "Seed copied" for 1.5 s. (The test
    /// game makes no world from a seed, so it has no Copy button: the input comes direct.)
    #[test]
    fn copy_seed_says_seed_copied_for_a_short_time() {
        use crate::screens::options_view::OptionsInput;
        let (mut ui, mut play, _) = desktop();
        tap_key(&mut ui, &mut play, "Escape", ms(1));
        ui.frame(&mut play, ms(2));
        ui.take_requests();
        let copy = OptionsInput::Copy("0000000005".to_owned());
        assert!(ui.options_input(&mut play, copy, ms(10)));
        assert_eq!(
            ui.take_requests(),
            [HostRequest::CopyText("0000000005".to_owned())]
        );
        ui.frame(&mut play, ms(11));
        assert!(ui.seed_copied());
        ui.frame(&mut play, ms(1509));
        assert!(ui.seed_copied(), "not yet");
        ui.frame(&mut play, ms(1510));
        assert!(!ui.seed_copied(), "the label comes back after 1.5 s");
    }

    /// A finger drag scrolls the text of a page (here the notices of About); a mouse drag
    /// does not.
    #[test]
    fn a_finger_drag_scrolls_a_page() {
        let (mut ui, mut play) = opened(DialogId::About);
        let rect = ui.modal.about.notices_rect();
        let start = PointF::new(rect.x + rect.width / 2.0, rect.y + rect.height - 20.0);
        let drag = |ui: &mut Ui, play: &mut Play, kind, time| {
            let end = PointF::new(start.x, start.y - 150.0);
            ui.event(play, pointer(kind, PointerPhase::Down, start), ms(time));
            let near = PointF::new(start.x, start.y - 5.0);
            ui.event(play, pointer(kind, PointerPhase::Move, near), ms(time + 1));
            ui.event(play, pointer(kind, PointerPhase::Move, end), ms(time + 2));
            ui.event(play, pointer(kind, PointerPhase::Up, end), ms(time + 3));
            ui.frame(play, ms(time + 4));
        };
        drag(&mut ui, &mut play, PointerKind::Mouse, 3);
        assert!(
            ui.modal.about.scroll().offset() < f32::EPSILON,
            "a mouse drag"
        );
        drag(&mut ui, &mut play, PointerKind::Touch, 10);
        let offset = ui.modal.about.scroll().offset();
        assert!(
            (offset - 150.0).abs() < 1.0,
            "the text follows the finger: {offset}"
        );
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::About)]);
    }

    /// A quick swipe of a finger goes on after the finger lifts and slows down to a stop
    /// (`input::fling`); a touch stops it.
    #[test]
    fn a_finger_swipe_on_a_page_glides_after_the_finger_lifts() {
        let swipe = |ui: &mut Ui, play: &mut Play| {
            let rect = ui.modal.about.notices_rect();
            let at = |y: f32| PointF::new(rect.x + rect.width / 2.0, rect.y + rect.height - y);
            let touch = PointerKind::Touch;
            ui.event(play, pointer(touch, PointerPhase::Down, at(20.0)), ms(10));
            for step in 1..=5_u16 {
                let point = at(20.0 + f32::from(step) * 16.0);
                ui.event(
                    play,
                    pointer(touch, PointerPhase::Move, point),
                    ms(10 + u64::from(step) * 16),
                );
            }
            ui.event(play, pointer(touch, PointerPhase::Up, at(100.0)), ms(91));
            ui.modal.about.scroll().offset()
        };
        let (mut ui, mut play) = opened(DialogId::About);
        let lifted = swipe(&mut ui, &mut play);
        ui.frame(&mut play, ms(107));
        let next = ui.modal.about.scroll().offset();
        assert!(next > lifted + 10.0, "it goes on: {lifted} then {next}");
        ui.frame(&mut play, ms(400));
        let later = ui.modal.about.scroll().offset();
        assert!(later > next, "{later}");
        let rect = ui.modal.about.notices_rect();
        let center = PointF::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        ui.event(
            &mut play,
            pointer(PointerKind::Touch, PointerPhase::Down, center),
            ms(401),
        );
        ui.frame(&mut play, ms(600));
        assert!(
            (ui.modal.about.scroll().offset() - later).abs() < f32::EPSILON,
            "a touch stops it"
        );
    }

    /// A finger drag scrolls the tab of Options and presses nothing; a tap still presses.
    #[test]
    fn a_finger_drag_scrolls_the_options_tab() {
        use crate::options::OptionsTab;
        use crate::screens::options_view::ids;
        let mut play = play();
        let mut ui = ui(Viewport::new(390.0, 844.0, 1.0));
        ui.frame(&mut play, ms(0));
        tap_key(&mut ui, &mut play, "Escape", ms(1));
        ui.modal.options.set_tab(OptionsTab::Controls);
        ui.frame(&mut play, ms(2));
        let editing = |ui: &Ui| ui.modal.options.logic().editing().is_some();
        let cell = center(&ui, WidgetId(ids::ROW_FIRST));
        let touch = |ui: &mut Ui, play: &mut Play, phase, at: PointF, time| {
            ui.event(play, pointer(PointerKind::Touch, phase, at), ms(time));
        };
        touch(&mut ui, &mut play, PointerPhase::Down, cell, 3);
        assert!(!editing(&ui), "the press waits for the release");
        let up = PointF::new(cell.x, cell.y - 5.0);
        touch(&mut ui, &mut play, PointerPhase::Move, up, 4);
        assert!(
            ui.modal.options.scroll_offset() < f32::EPSILON,
            "in the tap distance"
        );
        let up = PointF::new(cell.x, cell.y - 200.0);
        touch(&mut ui, &mut play, PointerPhase::Move, up, 5);
        touch(&mut ui, &mut play, PointerPhase::Up, up, 6);
        ui.frame(&mut play, ms(7));
        let offset = ui.modal.options.scroll_offset();
        assert!(
            (offset - 200.0).abs() < 1.0,
            "the tab follows the finger: {offset}"
        );
        assert!(!editing(&ui), "a drag presses nothing");

        let cell = center(&ui, WidgetId(ids::ROW_FIRST + 2));
        touch(&mut ui, &mut play, PointerPhase::Down, cell, 8);
        touch(&mut ui, &mut play, PointerPhase::Up, cell, 9);
        assert!(editing(&ui), "a tap opens the page of the action");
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
        for id in [WidgetId(ids::ROW_FIRST), ids::ADD_KEY] {
            let button = center(&ui, id);
            click(&mut ui, &mut play, button, ms(4));
            ui.frame(&mut play, ms(5));
        }
        assert!(ui.capturing(), "the page waits for a key");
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

    /// The journal of a game of `kind` on its map, and a player who types.
    fn on_the_map(kind: da_formats::GameKind) -> (Ui, Play) {
        let mut game = test_game::game();
        game.kind = kind;
        let mut play = Play::new(game, 0);
        play.start(0).unwrap();
        assert!(play.debug_action("give-map", ms(1)));
        let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
        ui.frame(&mut play, ms(1));
        tap_key(&mut ui, &mut play, "KeyM", ms(2));
        ui.frame(&mut play, ms(3));
        assert_eq!(ui.journal_section(), Section::Map);
        (ui, play)
    }

    fn type_word(ui: &mut Ui, play: &mut Play, word: &str) {
        for letter in word.chars() {
            for down in [true, false] {
                let event = InputEvent::Key {
                    code: format!("Key{}", letter.to_ascii_uppercase()),
                    key: letter.to_string(),
                    down,
                    repeat: false,
                    mods: Mods::default(),
                };
                ui.event(play, event, ms(4));
            }
            ui.frame(play, ms(4));
        }
    }

    #[test]
    fn the_cheat_words_of_yoda_stories_work_on_the_map() {
        let (mut ui, mut play) = on_the_map(da_formats::GameKind::Yoda);
        assert_eq!(play.invincible(), Some(false));
        type_word(&mut ui, &mut play, "goyoda");
        assert_eq!(play.invincible(), Some(true));
        let items = |play: &Play| play.game_state().unwrap().world.inventory.len();
        let before = items(&play);
        type_word(&mut ui, &mut play, "gojedi");
        let given = da_engine::yoda::weapon::JEDI_ITEMS.len();
        assert_eq!(items(&play), before + given);
        assert_eq!(ui.screens(), [ScreenId::Journal]);
        assert_eq!(ui.journal_section(), Section::Map);

        play.start(0).unwrap();
        let yoda = play.game_state().unwrap().world.yoda.as_ref().unwrap();
        assert!(yoda.invincible, "also in the next game");
    }

    #[test]
    fn indiana_jones_has_no_cheat_words() {
        let (mut ui, mut play) = on_the_map(da_formats::GameKind::Indy);
        let world = play.game_state().unwrap().world.clone();
        type_word(&mut ui, &mut play, "goyodagojedi");
        assert_eq!(play.invincible(), None);
        assert_eq!(play.game_state().unwrap().world, world);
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

/// F1 and Ctrl+U open the Help page over the game; Ctrl+U needs Ctrl.
#[test]
fn f1_and_ctrl_u_open_the_help() {
    let help = ScreenId::Dialog(DialogId::Help);
    for (code, ctrl) in [("F1", false), ("KeyU", true)] {
        let mut play = play();
        let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
        for step in 0..=250 {
            ui.frame(&mut play, ms(step * 20));
        }
        let mods = Mods {
            ctrl,
            ..Mods::default()
        };
        let press = |ui: &mut Ui, play: &mut Play, mods: Mods, at: u64| {
            for down in [true, false] {
                let event = InputEvent::Key {
                    code: code.to_owned(),
                    key: String::new(),
                    down,
                    repeat: false,
                    mods,
                };
                ui.event(play, event, ms(at));
            }
            ui.frame(play, ms(at + 10));
        };
        if ctrl {
            press(&mut ui, &mut play, Mods::default(), 5010);
            assert_eq!(ui.stack.top(), None, "U without Ctrl");
            let control = InputEvent::Key {
                code: "ControlLeft".to_owned(),
                key: String::new(),
                down: true,
                repeat: false,
                mods,
            };
            ui.event(&mut play, control, ms(5020));
        }
        press(&mut ui, &mut play, mods, 5030);
        assert_eq!(ui.stack.top(), Some(help), "{code}");
    }
}

/// A UI on `platform` and a game that runs, 5 s after the start.
fn running_on(platform: Platform) -> (Ui, Play) {
    let mut play = play();
    let mut ui = Ui::new(platform, Box::new(FakePainter));
    ui.set_viewport(Viewport::new(1440.0, 900.0, 1.0));
    for step in 0..=250 {
        ui.frame(&mut play, ms(step * 20));
    }
    (ui, play)
}

/// Ctrl and the key `code`, then a frame. The requests of the frame.
fn ctrl_key(ui: &mut Ui, play: &mut Play, code: &str, at: u64) -> Vec<HostRequest> {
    let mods = Mods {
        ctrl: true,
        ..Mods::default()
    };
    let event = |code: &str, down| InputEvent::Key {
        code: code.to_owned(),
        key: String::new(),
        down,
        repeat: false,
        mods,
    };
    for (code, down) in [
        ("ControlLeft", true),
        (code, true),
        (code, false),
        ("ControlLeft", false),
    ] {
        ui.event(play, event(code, down), ms(at));
    }
    ui.frame(play, ms(at + 10)).requests
}

/// The keys of the menus of the original open the screens of their commands, while no
/// screen shows.
#[test]
fn the_ctrl_keys_of_the_menus_open_their_screens() {
    let (mut ui, mut play) = running_on(Platform::Web {
        name: "Linux".to_owned(),
    });
    let dialog = |id| Some(ScreenId::Dialog(id));
    let mut at = 6000;
    for (code, screen) in [
        ("KeyN", dialog(DialogId::NewGame)),
        ("KeyO", dialog(DialogId::NewGame)),
        ("KeyR", dialog(DialogId::Replay)),
        ("KeyG", dialog(DialogId::SaveGame)),
        ("KeyA", dialog(DialogId::OpenGame)),
        ("KeyC", dialog(DialogId::About)),
        ("KeyD", Some(ScreenId::Options)),
        ("KeyV", Some(ScreenId::Options)),
        // Not on the web.
        ("KeyL", None),
        ("KeyE", None),
    ] {
        let requests = ctrl_key(&mut ui, &mut play, code, at);
        assert_eq!(ui.stack.top(), screen, "Ctrl+{code}");
        assert!(
            !requests
                .iter()
                .any(|r| matches!(r, HostRequest::Quit | HostRequest::Minimize)),
            "Ctrl+{code}"
        );
        if code == "KeyD" || code == "KeyV" {
            let slider = if code == "KeyD" {
                crate::screens::options_view::ids::DIFFICULTY
            } else {
                crate::screens::options_view::ids::SPEED
            };
            assert_eq!(ui.modal.options.focus(), Some(slider), "Ctrl+{code}");
            assert_eq!(
                ui.modal.options.logic().tab,
                crate::options::OptionsTab::Game
            );
        }
        ui.stack.close_all(&mut play, ms(at + 20));
        ui.frame(&mut play, ms(at + 30));
        at += 100;
    }
}

/// The key of Open presses the Open link of New game. (The test game cannot save: its Save
/// link is off.)
#[test]
fn ctrl_a_in_new_game_presses_its_open_link() {
    let (mut ui, mut play) = running_on(Platform::Web {
        name: "Linux".to_owned(),
    });
    ctrl_key(&mut ui, &mut play, "KeyN", 6000);
    ctrl_key(&mut ui, &mut play, "KeyA", 6100);
    assert_eq!(
        ui.stack.screens(),
        [
            ScreenId::Dialog(DialogId::NewGame),
            ScreenId::Dialog(DialogId::OpenGame)
        ]
    );
}

#[test]
fn ctrl_s_turns_the_sound_off_and_ctrl_m_the_music() {
    let (mut ui, mut play) = running_on(Platform::Web {
        name: "Linux".to_owned(),
    });
    play.set_volume(Volume::Music, 70);
    let requests = ctrl_key(&mut ui, &mut play, "KeyS", 6000);
    assert!(play.muted());
    assert!(requests.contains(&HostRequest::Mute(true)));
    ctrl_key(&mut ui, &mut play, "KeyS", 6100);
    assert!(!play.muted());
    ctrl_key(&mut ui, &mut play, "KeyM", 6200);
    assert_eq!(play.volume(Volume::Music), 0);
    ctrl_key(&mut ui, &mut play, "KeyM", 6300);
    assert_eq!(play.volume(Volume::Music), 70, "the volume from before");
    assert_eq!(ui.stack.top(), None);
}

#[test]
fn quit_asks_first_and_minimize_tells_the_host_on_a_desktop() {
    let (mut ui, mut play) = running_on(Platform::MacOs);
    let quit = Some(ScreenId::Dialog(DialogId::Quit));
    let requests = ctrl_key(&mut ui, &mut play, "KeyL", 6000);
    assert_eq!(ui.stack.top(), quit);
    assert!(!requests.contains(&HostRequest::Quit));
    ui.event(&mut play, key("Escape", true), ms(6100));
    ui.event(&mut play, key("Escape", false), ms(6110));
    let requests = ui.frame(&mut play, ms(6120)).requests;
    assert_eq!(ui.stack.top(), None, "Esc is Cancel");
    assert!(!requests.contains(&HostRequest::Quit));
    ctrl_key(&mut ui, &mut play, "KeyL", 6200);
    ui.event(&mut play, key("Enter", true), ms(6300));
    let requests = ui.frame(&mut play, ms(6310)).requests;
    assert!(requests.contains(&HostRequest::Quit), "{requests:?}");
    ui.event(&mut play, key("Enter", false), ms(6320));
    let requests = ctrl_key(&mut ui, &mut play, "KeyE", 6400);
    assert!(requests.contains(&HostRequest::Minimize), "{requests:?}");
}

#[test]
fn the_game_files_window_opens_over_options_and_asks_the_host_for_files() {
    let (mut ui, mut play) = running_on(Platform::Windows);
    ui.set_game_files(Given::default());
    ui.open_options(&mut play, ms(6000));
    ui.open_dialog(&mut play, DialogId::GameFiles, ms(6010));
    ui.frame(&mut play, ms(6020));
    ui.event(&mut play, key("Enter", true), ms(6100));
    let requests = ui.frame(&mut play, ms(6110)).requests;
    assert!(requests.contains(&HostRequest::ChangeFiles), "{requests:?}");
    ui.event(&mut play, key("Enter", false), ms(6120));
    ui.event(&mut play, key("Escape", true), ms(6200));
    assert_eq!(ui.stack.top(), Some(ScreenId::Options));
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

/// The frames with no screen work out the terrains of the world map a few at a time, so the
/// journal has all of them before it opens.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_terrains_of_the_world_map_are_ready_before_the_journal_opens() {
    let root = da_test_data::INDY_SPANISH.folder();
    let read = |name: &str| std::fs::read(root.join(name)).unwrap();
    let game =
        da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
    let mut play = Play::new(game, 0);
    play.start_world().unwrap();
    let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
    let zones: Vec<u16> = play
        .world_map()
        .expect("a world map")
        .cells
        .iter()
        .filter_map(|cell| cell.zone)
        .collect();
    ui.frame(&mut play, ms(16));
    let waiting = ui
        .modal
        .journal
        .missing_terrains(zones.iter().copied())
        .len();
    assert!(
        waiting > 0,
        "one frame does not do all {} zones",
        zones.len()
    );
    let frames = waiting.div_ceil(super::modal::TERRAINS_PER_FRAME) as u64;
    for frame in 2..frames + 2 {
        ui.frame(&mut play, ms(16 * frame));
    }
    assert_eq!(ui.modal.journal.missing_terrains(zones), Vec::<u16>::new());
}

/// Whether a text line of `scene` reads `words` (in any case).
fn shows_text(scene: &crate::Scene, words: &str) -> bool {
    scene.parts.iter().flat_map(|part| &part.items).any(|item| {
        matches!(item, crate::DrawItem::Text(line)
            if line.spans.iter().any(|span| span.text.to_lowercase() == words.to_lowercase()))
    })
}

/// A frame with no screen gives the pause menu for a warm-up once: its first frames then
/// make no glyph pictures or shadow masks. A new scene size gives it again. No frame gives
/// it in the first `WARM_AFTER` of the world.
#[test]
fn the_pause_menu_warms_up_once_for_each_size() {
    let mut play = play();
    let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
    let resume = da_i18n::text("dialog-resume");
    let pauses = |ui: &mut Ui, play: &mut Play, from: u64| {
        (from..from + 30)
            .filter_map(|frame| ui.frame(play, ms(16 * frame)).warm)
            .filter(|scene| shows_text(scene, resume))
            .count()
    };
    assert_eq!(pauses(&mut ui, &mut play, 1), 0, "frames before 496 ms");
    assert_eq!(pauses(&mut ui, &mut play, 31), 1);
    assert!(ui.screens().is_empty(), "the warm-up opens no screen");
    assert_eq!(pauses(&mut ui, &mut play, 61), 0);
    ui.set_viewport(Viewport::new(1280.0, 800.0, 1.0));
    assert_eq!(pauses(&mut ui, &mut play, 91), 1);
}

/// A painter that prepares each text (`TextMeasure::prepare`), whose shapes are ready
/// after a few frames.
struct PreparingPainter {
    texts: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    busy: std::cell::Cell<u32>,
}

impl crate::TextMeasure for PreparingPainter {
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        FakePainter.width(text, style)
    }

    fn prepare(&self, text: &str, _style: &TextStyle) -> bool {
        self.texts.borrow_mut().push(text.to_owned());
        self.busy.set(3);
        true
    }

    fn preparing(&self) -> bool {
        let busy = self.busy.get();
        self.busy.set(busy.saturating_sub(1));
        busy > 0
    }
}

impl HudPainter for PreparingPainter {
    fn symbol_size(&self, symbol: &Symbol, scale: f32) -> (f32, f32) {
        FakePainter.symbol_size(symbol, scale)
    }

    fn symbol(&self, symbol: &Symbol, rect: RectF, scale: f32) -> Vec<DrawItem> {
        FakePainter.symbol(symbol, rect, scale)
    }
}

/// When the terrains are ready, one frame for each section gives the journal part for a
/// warm-up, before the journal opens, first the section that opens; no frame gives it again
/// while the journal does not change or shows. The warm-ups do not change the journal state.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_journal_warms_up_once_before_its_first_open() {
    let _ = journal_warms_up_once_before_its_first_open(Box::new(FakePainter), "");
}

/// As `the_journal_warms_up_once_before_its_first_open`, with a painter that shapes the
/// texts away from the thread of the UI: the text warm-up gives it each journal line.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_journal_warms_up_once_with_texts_shaped_away() {
    let texts = std::rc::Rc::default();
    let play = journal_warms_up_once_before_its_first_open(
        Box::new(PreparingPainter {
            texts: std::rc::Rc::clone(&texts),
            busy: std::cell::Cell::new(0),
        }),
        "DA-JOURNAL 2\n1\t1\t1\t\thero\t0\t\t\tAh, my home far from home...\n2\t2\t1\t\thero\t0\t\t\tThe WHIP is here.\\nAnd a second line.\n",
    );
    let texts = texts.borrow();
    assert!(!play.journal().is_empty(), "the journal has lines");
    for line in play.journal() {
        assert!(
            texts
                .iter()
                .any(|text| !text.is_empty() && line.text.starts_with(text.as_str())),
            "{:?} is prepared",
            line.text
        );
    }
}

/// With `journal`, the journal text (`Play::load_journal`) of the world.
fn journal_warms_up_once_before_its_first_open(
    painter: Box<dyn HudPainter>,
    journal: &str,
) -> Play {
    use crate::screens::journal_view::Section;
    let root = da_test_data::INDY_SPANISH.folder();
    let read = |name: &str| std::fs::read(root.join(name)).unwrap();
    let game =
        da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
    let mut play = Play::new(game, 0);
    play.start_world().unwrap();
    if !journal.is_empty() {
        play.load_journal(journal).unwrap();
    }
    let mut ui = Ui::new(
        Platform::Web {
            name: "Linux".to_owned(),
        },
        painter,
    );
    ui.set_viewport(Viewport::new(1440.0, 900.0, 1.0));
    let mut warms = Vec::new();
    for frame in 1..200 {
        if let Some(scene) = ui.frame(&mut play, ms(16 * frame)).warm {
            warms.push((frame, play.journal().len(), scene));
        }
    }
    let is_journal = |scene: &crate::Scene| {
        let part = crate::screens::journal_view::PART;
        scene.parts.iter().any(|one| one.id == part)
    };
    let last = warms.iter().rposition(|(_, _, scene)| is_journal(scene));
    let dialogs = warms.split_off(last.expect("the journal warms") + 1);
    assert_eq!(dialogs.len(), 4, "the dialogs warm after the journal");
    let (_, _, pause) = warms.remove(0);
    assert!(
        shows_text(&pause, da_i18n::text("dialog-resume")),
        "the pause menu warms first"
    );
    let (_, _, options) = warms.remove(0);
    assert!(
        shows_text(&options, da_i18n::text("options-title")),
        "then Options warms"
    );
    let lengths: Vec<usize> = warms.iter().map(|(_, length, _)| *length).collect();
    let mut unique = lengths.clone();
    unique.dedup();
    assert!(!warms.is_empty(), "no warm-up");
    let sections = Section::ALL.len();
    assert_eq!(
        lengths,
        unique
            .iter()
            .flat_map(|&length| std::iter::repeat_n(length, sections))
            .collect::<Vec<_>>(),
        "one warm-up for each section and journal length"
    );
    let frames: Vec<u64> = warms.iter().map(|(frame, ..)| *frame).collect();
    assert!(
        frames
            .windows(sections)
            .step_by(sections)
            .all(|group| group.windows(2).all(|pair| pair[1] == pair[0] + 1)),
        "the sections warm in frames one after the other: {frames:?}"
    );
    assert_eq!(ui.journal_section(), Section::People);
    let keys = |parts: &[crate::Part]| -> Vec<(crate::PartId, Option<crate::CacheKey>)> {
        parts
            .iter()
            .filter_map(|part| {
                part.items.iter().find_map(|item| match item {
                    crate::DrawItem::PushLayer(layer) if layer.cache.is_some() => {
                        Some((part.id, layer.cache))
                    }
                    _ => None,
                })
            })
            .collect()
    };
    let first = &warms[warms.len() - sections].2;
    assert_eq!(
        keys(&first.parts).len(),
        2,
        "the cover and the section have keys"
    );
    ui.event(&mut play, key("KeyJ", true), ms(3300));
    ui.event(&mut play, key("KeyJ", false), ms(3301));
    let open = ui
        .frame(&mut play, ms(3302))
        .scene
        .expect("the journal draws");
    assert_eq!(
        keys(&open.parts),
        keys(&first.parts),
        "the open journal has the pictures of the warm-up"
    );
    for frame in 0..100 {
        assert!(ui.frame(&mut play, ms(3400 + 16 * frame)).warm.is_none());
    }
    play
}

/// The tiles of a warm-up section (the faces of People) come into the atlas in the frame
/// of the warm-up: else the GPU keeps a picture with empty faces (the user, 2026-12-22:
/// the face of Indy was empty when the focus left the tabs).
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_tiles_of_a_warm_up_are_in_the_atlas() {
    let root = da_test_data::INDY_SPANISH.folder();
    let read = |name: &str| std::fs::read(root.join(name)).unwrap();
    let game =
        da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
    let mut play = Play::new(game, 0);
    play.start_world().unwrap();
    play.load_journal("DA-JOURNAL 2\n1\t1\t1\t\thero\t0\t\t\tAh, my home far from home...\n")
        .unwrap();
    let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
    let mut checked = 0;
    for frame in 1..200 {
        let Some(scene) = ui.frame(&mut play, ms(16 * frame)).warm else {
            continue;
        };
        let places: Vec<_> = ui
            .atlas_tiles
            .iter()
            .map(|&tile| hud::tile_source(tile))
            .collect();
        for part in &scene.parts {
            for item in &part.items {
                if let DrawItem::Image(image) = item
                    && image.texture == crate::TextureId::Tiles
                {
                    checked += 1;
                    assert!(
                        places.contains(&image.source),
                        "frame {frame}: the atlas lacks the tile at {:?}",
                        image.source
                    );
                }
            }
        }
    }
    assert!(checked > 0, "the warm-ups show tiles");
}

/// W11: a held S key (with the repeats of the system) walks on, as a held Down arrow does.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_held_walk_letter_walks_on_as_a_held_arrow() {
    let root = da_test_data::INDY_SPANISH.folder();
    let read = |name: &str| std::fs::read(root.join(name)).unwrap();
    let game =
        da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
    for (code, ch) in [("ArrowDown", "ArrowDown"), ("KeyS", "s")] {
        let mut play = Play::new(game.clone(), 0);
        play.start_world().unwrap();
        let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
        let mut time = Duration::ZERO;
        for _ in 0..100 {
            time += ms(30);
            ui.frame(&mut play, time);
        }
        let hero_row = |play: &Play| {
            let status = play.status();
            let cell = status
                .split(" · ")
                .find_map(|part| part.strip_prefix("hero at "))
                .unwrap();
            cell.split_once(", ").unwrap().1.parse::<usize>().unwrap()
        };
        let before = hero_row(&play);
        for index in 0..30 {
            let event = InputEvent::Key {
                code: code.to_owned(),
                key: ch.to_owned(),
                down: true,
                repeat: index > 0,
                mods: Mods::default(),
            };
            ui.event(&mut play, event, time);
            time += ms(33);
            ui.frame(&mut play, time);
        }
        assert!(hero_row(&play) >= before + 4, "{code}: {}", play.status());
    }
}

/// The user saw that the touch walk pad did not walk (2026-12-13): a held finger on the
/// lower part of the pad walks the hero down, as a held Down arrow does.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_held_finger_on_the_walk_pad_walks_the_hero() {
    let root = da_test_data::INDY_SPANISH.folder();
    let read = |name: &str| std::fs::read(root.join(name)).unwrap();
    let game =
        da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
    let mut play = Play::new(game, 0);
    play.start_world().unwrap();
    let mut ui = ui(Viewport::new(844.0, 390.0, 3.0).with_touch(true));
    ui.set_fine_pointer(false);
    let mut time = Duration::ZERO;
    for _ in 0..100 {
        time += ms(30);
        ui.frame(&mut play, time);
    }
    let hero_row = |play: &Play| {
        let status = play.status();
        let cell = status
            .split(" · ")
            .find_map(|part| part.strip_prefix("hero at "))
            .unwrap();
        cell.split_once(", ").unwrap().1.parse::<usize>().unwrap()
    };
    let before = hero_row(&play);
    let Some(HitShape::Circle { center, radius }) = ui
        .hits
        .region(widget_id::WALK_PAD)
        .map(|region| region.shape)
    else {
        panic!("the touch layout has a round walk pad");
    };
    let down = PointF {
        x: center.x,
        y: center.y + radius * 0.8,
    };
    ui.event(
        &mut play,
        pointer(PointerKind::Touch, PointerPhase::Down, down),
        time,
    );
    for _ in 0..30 {
        time += ms(33);
        ui.event(
            &mut play,
            pointer(PointerKind::Touch, PointerPhase::Move, down),
            time,
        );
        ui.frame(&mut play, time);
    }
    assert!(ui.pointers.walk_held().down);
    assert!(hero_row(&play) >= before + 4, "{}", play.status());
}

mod siri_remote {
    use super::*;
    use crate::dialogs::DialogId;
    use crate::input::gamepad_ids::SIRI_REMOTE_ID;
    use crate::screens::ScreenId;
    use crate::screens::dialog_view::widget_id as dialog;

    /// W3C standard slots of the remote: the press, Play/Pause, Back, D-pad down.
    const PRESS: usize = 0;
    const PLAY_PAUSE: usize = 2;
    const BACK: usize = 9;
    const DOWN: usize = 13;

    fn remote(buttons: &[usize]) -> InputEvent {
        let mut pressed = vec![0.0; 17];
        for &button in buttons {
            pressed[button] = 1.0;
        }
        InputEvent::Gamepad {
            index: 0,
            id: SIRI_REMOTE_ID.to_owned(),
            buttons: pressed,
            axes: vec![0.0; 4],
        }
    }

    fn press(ui: &mut Ui, play: &mut Play, button: usize, time: u64) {
        ui.event(play, remote(&[button]), ms(time));
        ui.event(play, remote(&[]), ms(time + 1));
        ui.frame(play, ms(time + 2));
    }

    #[test]
    fn back_opens_the_pause_menu_and_back_again_resumes() {
        let (mut ui, mut play, _) = desktop();
        press(&mut ui, &mut play, BACK, 10);
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::Pause)]);
        assert_eq!(
            ui.focus,
            Some(dialog::CONTINUE),
            "Resume has the focus first"
        );
        press(&mut ui, &mut play, BACK, 20);
        assert_eq!(ui.screens(), []);
    }

    #[test]
    fn the_items_list_of_the_pause_menu_selects_an_item() {
        let (mut ui, mut play, _) = desktop();
        assert_eq!(play.selected_item(), None);
        press(&mut ui, &mut play, BACK, 10);
        press(&mut ui, &mut play, DOWN, 20);
        assert_eq!(ui.focus, Some(dialog::PAUSE_ITEMS));
        press(&mut ui, &mut play, PRESS, 30);
        assert_eq!(
            ui.screens(),
            [
                ScreenId::Dialog(DialogId::Pause),
                ScreenId::Dialog(DialogId::Items)
            ]
        );
        assert_eq!(
            ui.focus,
            Some(dialog::ITEM_FIRST),
            "with no item selected, the first item has the focus first"
        );
        press(&mut ui, &mut play, DOWN, 40);
        assert_eq!(ui.focus, Some(WidgetId(dialog::ITEM_FIRST.0 + 1)));
        press(&mut ui, &mut play, PRESS, 50);
        assert_eq!(ui.screens(), [], "the menus close");
        assert_eq!(play.selected_item().map(|item| item.index), Some(1));
    }

    /// The pause menu has the focus in its first frame: the next frame changes only the
    /// lift of the focused button, not the whole menu.
    #[test]
    fn the_frame_after_the_pause_menu_opens_changes_only_the_lift() {
        use crate::input::gamepad_ids::RemoteKind;
        let (mut ui, mut play, _) = desktop();
        ui.set_tv_stand_in(Some(RemoteKind::Clickpad));
        ui.frame(&mut play, ms(5));
        ui.event(&mut play, remote(&[BACK]), ms(10));
        ui.event(&mut play, remote(&[]), ms(11));
        let first = ui.frame(&mut play, ms(12));
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::Pause)]);
        let scene = first.scene.expect("the pause menu");
        let next = ui.frame(&mut play, ms(32));
        let area: u64 = next
            .damage
            .rects()
            .iter()
            .map(|rect| u64::from(rect.width) * u64::from(rect.height))
            .sum();
        let whole = u64::from(scene.width) * u64::from(scene.height);
        assert!(next.scene.is_some(), "the lift rises");
        assert!(area * 4 < whole, "damage {:?}", next.damage.rects());
    }

    /// The web debug switch `?tv`: tvOS layout, and an Xbox pad acts as the remote.
    #[test]
    fn a_gamepad_stands_in_for_the_remote_in_tv_debug_mode() {
        use crate::input::gamepad_ids::RemoteKind;
        use crate::layout::LayoutKind;
        let (mut ui, mut play, _) = desktop();
        assert_ne!(
            ui.layout().map(|layout| layout.kind),
            Some(LayoutKind::TvRails)
        );
        ui.set_tv_stand_in(Some(RemoteKind::Clickpad));
        assert_eq!(
            ui.layout().map(|layout| layout.kind),
            Some(LayoutKind::TvRails)
        );
        let xbox = |buttons: &[usize]| {
            let InputEvent::Gamepad {
                index,
                buttons,
                axes,
                ..
            } = remote(buttons)
            else {
                unreachable!()
            };
            InputEvent::Gamepad {
                index,
                id: "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)"
                    .to_owned(),
                buttons,
                axes,
            }
        };
        ui.event(&mut play, xbox(&[BACK]), ms(10));
        ui.event(&mut play, xbox(&[]), ms(11));
        ui.frame(&mut play, ms(12));
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::Pause)]);
    }

    /// The journal with the focus on a lifted tab, on the tvOS layout with a remote.
    fn journal_on_a_lifted_tab(frame_graph: bool) -> (Ui, Play) {
        let (ui, play, _) = desktop();
        lift_a_journal_tab(ui, play, frame_graph)
    }

    /// [`journal_on_a_lifted_tab`] in a world of the original game (`binary/`).
    fn journal_of_a_world_on_a_lifted_tab() -> (Ui, Play) {
        let root = da_test_data::INDY_SPANISH.folder();
        let read = |name: &str| std::fs::read(root.join(name)).unwrap();
        let game =
            da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        let mut play = Play::new(game, 0);
        play.start_world().unwrap();
        let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
        // The terrains of the world map are made in frames with no screen.
        for _ in 0..1000 {
            let _ = ui.frame(&mut play, Duration::ZERO);
        }
        lift_a_journal_tab(ui, play, false)
    }

    /// A painter that shapes away from the thread of the UI (as `PreparingPainter`), and
    /// keeps the texts that it prepares and the texts that it measures. The prepared texts
    /// have their shapes when no shaping is left (`TextMeasure::shaped_width`).
    struct RecordingPainter {
        prepared: std::rc::Rc<std::cell::RefCell<std::collections::HashSet<String>>>,
        measured: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
        busy: std::cell::Cell<u32>,
        shaped: std::cell::RefCell<std::collections::HashSet<String>>,
    }

    impl RecordingPainter {
        fn new(
            prepared: &std::rc::Rc<std::cell::RefCell<std::collections::HashSet<String>>>,
            measured: &std::rc::Rc<std::cell::RefCell<Vec<String>>>,
        ) -> Self {
            Self {
                prepared: std::rc::Rc::clone(prepared),
                measured: std::rc::Rc::clone(measured),
                busy: std::cell::Cell::new(0),
                shaped: std::cell::RefCell::default(),
            }
        }
    }

    impl crate::TextMeasure for RecordingPainter {
        fn width(&self, text: &str, style: &TextStyle) -> f32 {
            self.measured.borrow_mut().push(text.to_owned());
            FakePainter.width(text, style)
        }

        fn widths(
            &self,
            text: &str,
            ranges: &[std::ops::Range<usize>],
            style: &TextStyle,
        ) -> Vec<f32> {
            self.measured.borrow_mut().push(text.to_owned());
            FakePainter.widths(text, ranges, style)
        }

        fn prepare(&self, text: &str, _style: &TextStyle) -> bool {
            self.prepared.borrow_mut().insert(text.to_owned());
            self.busy.set(3);
            true
        }

        fn preparing(&self) -> bool {
            let busy = self.busy.get();
            self.busy.set(busy.saturating_sub(1));
            if busy <= 1 {
                let prepared = self.prepared.borrow();
                self.shaped.borrow_mut().extend(prepared.iter().cloned());
            }
            busy > 0
        }

        fn shaped_width(&self, text: &str, style: &TextStyle) -> Option<f32> {
            self.shaped
                .borrow()
                .contains(text)
                .then(|| FakePainter.width(text, style))
        }

        fn shaped_widths(
            &self,
            text: &str,
            ranges: &[std::ops::Range<usize>],
            style: &TextStyle,
        ) -> Option<Vec<f32>> {
            self.shaped
                .borrow()
                .contains(text)
                .then(|| FakePainter.widths(text, ranges, style))
        }
    }

    impl HudPainter for RecordingPainter {
        fn symbol_size(&self, symbol: &Symbol, scale: f32) -> (f32, f32) {
            FakePainter.symbol_size(symbol, scale)
        }

        fn symbol(&self, symbol: &Symbol, rect: RectF, scale: f32) -> Vec<DrawItem> {
            FakePainter.symbol(symbol, rect, scale)
        }
    }

    /// The warm-up builds of the closed journal measure only texts that went to the shaping
    /// thread as they are, the parts of the wrapped lines too: on the Apple TV HD the
    /// shapes of the parts were the most of a People warm-up build.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_closed_journal_warm_up_measures_only_prepared_texts() {
        let prepared = std::rc::Rc::default();
        let measured = std::rc::Rc::default();
        let root = da_test_data::INDY_SPANISH.folder();
        let read = |name: &str| std::fs::read(root.join(name)).unwrap();
        let game =
            da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        let mut play = Play::new(game, 0);
        play.start_world().unwrap();
        // Long lines wrap, and the words in capitals are runs of their own.
        let long = "For example, to open a door you must DRAG the right KEY from the list of items with the mouse and drop it on the door. Stand next to the door, because the actions do not work from afar.";
        play.load_journal(&format!(
            "DA-JOURNAL 2\n1\t1\t1\t\thero\t0\t\t\t{long}\n2\t2\t1\t\thero\t0\t\t\t{long} The WHIP is here.\n"
        ))
        .unwrap();
        let mut ui = Ui::new(
            Platform::Web {
                name: "Linux".to_owned(),
            },
            Box::new(RecordingPainter::new(&prepared, &measured)),
        );
        ui.set_viewport(Viewport::new(1440.0, 900.0, 1.0));
        for _ in 0..1000 {
            let _ = ui.frame(&mut play, Duration::ZERO);
        }
        assert!(!play.journal().is_empty(), "the journal has lines");
        // The warm-up of the pause menu comes first.
        let hud: std::collections::HashSet<String> = measured.borrow().iter().cloned().collect();
        assert!(ui.frame(&mut play, ms(520)).warm.is_some());
        let mut warm = 0;
        for time in (600..4000).step_by(16) {
            measured.borrow_mut().clear();
            let out = ui.frame(&mut play, ms(time));
            if out.warm.is_none() {
                continue;
            }
            warm += 1;
            let shaped = prepared.borrow();
            let new: Vec<String> = measured
                .borrow()
                .iter()
                .filter(|text| !shaped.contains(text.as_str()) && !hud.contains(*text))
                .cloned()
                .collect();
            assert!(
                new.is_empty(),
                "measured at {time} ms, not prepared: {new:?}"
            );
        }
        assert!(warm > 2, "warm-up builds: {warm}");
    }

    /// The warm-up builds of the open journal (its previews: tabs, and taps that move the
    /// cursor of the map sheet to new places) measure only texts that went to the shaping
    /// thread first: on the Apple TV HD the shaping of new names took 10 ms of a frame.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_journal_previews_measure_only_prepared_texts() {
        const UP: usize = 12;
        let prepared = std::rc::Rc::default();
        let measured = std::rc::Rc::default();
        let root = da_test_data::INDY_SPANISH.folder();
        let read = |name: &str| std::fs::read(root.join(name)).unwrap();
        let game =
            da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        let mut play = Play::new(game, 0);
        play.start_world().unwrap();
        // The map sheet shows the places, each with its own name in the details bubble.
        play.set_debug_mode(true);
        assert!(play.debug_action("give-map", Duration::ZERO));
        assert!(play.debug_action("reveal-map", Duration::ZERO));
        let mut ui = Ui::new(
            Platform::Web {
                name: "Linux".to_owned(),
            },
            Box::new(RecordingPainter::new(&prepared, &measured)),
        );
        ui.set_viewport(Viewport::new(1440.0, 900.0, 1.0));
        for _ in 0..1000 {
            let _ = ui.frame(&mut play, Duration::ZERO);
        }
        let (mut ui, mut play) = lift_a_journal_tab(ui, play, false);
        let map = crate::screens::journal_view::Section::Map;
        for at in (100..400).step_by(40) {
            if ui.modal.journal.section() == map {
                break;
            }
            press(&mut ui, &mut play, DOWN, at);
        }
        for at in (400..700).step_by(40) {
            if ui.modal.journal.on_tabs() {
                break;
            }
            press(&mut ui, &mut play, UP, at);
        }
        assert_eq!(ui.modal.journal.section(), map);
        assert!(
            ui.modal.journal.on_tabs(),
            "the focus is on the tab of the map sheet"
        );
        press(&mut ui, &mut play, PRESS, 720);
        assert!(
            !ui.modal.journal.on_tabs(),
            "the focus is on the places of the map sheet"
        );
        measured.borrow_mut().clear();
        let mut warm = 0;
        for time in (900..4000).step_by(16) {
            ui.event(&mut play, remote(&[]), ms(time));
            let out = ui.frame(&mut play, ms(time));
            assert!(
                out.scene.is_none() || out.warm.is_none(),
                "frame at {time} ms"
            );
            warm += usize::from(out.warm.is_some());
        }
        assert!(warm > 2, "warm-up builds: {warm}");
        let (prepared, measured) = (prepared.borrow(), measured.borrow());
        // A line of a wrapped text has its own measure.
        let new: Vec<&String> = measured
            .iter()
            .filter(|text| !prepared.iter().any(|whole| whole.contains(text.as_str())))
            .collect();
        assert!(new.is_empty(), "measured, not prepared: {new:?}");
    }

    /// Over the pause menu, the warm-up scenes of the journal have the paused game under a
    /// part of the blur of the journal, as the journal that opens: the renderer draws them
    /// before it opens (`GpuRenderer::next_level`).
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_journal_warm_up_over_the_pause_menu_has_the_game_and_its_blur() {
        use crate::input::gamepad_ids::RemoteKind;
        let root = da_test_data::INDY_SPANISH.folder();
        let read = |name: &str| std::fs::read(root.join(name)).unwrap();
        let game =
            da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        let mut play = Play::new(game, 0);
        play.start_world().unwrap();
        let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
        // The terrains of the world map are made in frames with no screen.
        for _ in 0..1000 {
            let _ = ui.frame(&mut play, Duration::ZERO);
        }
        ui.set_tv_stand_in(Some(RemoteKind::Clickpad));
        let lone_blur =
            |part: &crate::Part| matches!(part.items.as_slice(), [DrawItem::Backdrop(_)]);
        press(&mut ui, &mut play, BACK, 10);
        press(&mut ui, &mut play, DOWN, 710);
        press(&mut ui, &mut play, DOWN, 730);
        let mut under_blur = None;
        for time in (740..2000).step_by(16) {
            ui.event(&mut play, remote(&[]), ms(time));
            if let Some(warm) = ui.frame(&mut play, ms(time)).warm
                && let Some(blur) = warm.parts.iter().position(lone_blur)
            {
                under_blur = Some(warm.parts[..=blur].to_vec());
            }
        }
        let under_blur = under_blur.expect("a warm-up scene with the game under a blur");
        assert!(under_blur.len() > 1, "the game parts");
        press(&mut ui, &mut play, PRESS, 2010);
        assert_eq!(ui.screens(), [ScreenId::Journal]);
        let opened = Arc::clone(&ui.previous.as_ref().expect("a scene").0);
        assert_eq!(opened.parts[..under_blur.len()], under_blur[..]);
    }

    /// After Options rests, its warm-up scene has the parts that each dialog blurs when it opens
    /// over Options, for each place of the focus.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn options_at_rest_warm_up_the_picture_under_a_dialog() {
        use crate::input::gamepad_ids::RemoteKind;
        let mut play = first_world();
        let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
        ui.set_tv_stand_in(Some(RemoteKind::Clickpad));
        press(&mut ui, &mut play, DOWN, 0);
        press(&mut ui, &mut play, BACK, 100);
        press(&mut ui, &mut play, BACK, 200);
        let mut time = 1000;
        for dialog in [DialogId::NewGame, DialogId::SaveGame, DialogId::About] {
            ui.open_options(&mut play, ms(time));
            press(&mut ui, &mut play, DOWN, time);
            let mut warms = Vec::new();
            for _ in 0..60 {
                time += 16;
                ui.event(&mut play, remote(&[]), ms(time));
                warms.extend(ui.frame(&mut play, ms(time)).warm);
            }
            let blurs = |scene: &&crate::Scene| {
                scene
                    .parts
                    .iter()
                    .filter(|part| part.id.0 >= super::super::BACKDROP_PART)
                    .count()
                    == 2
            };
            let unders: Vec<_> = warms.iter().filter(blurs).collect();
            let [warm] = unders.as_slice() else {
                panic!("{dialog:?}: {} warm-up scenes", unders.len());
            };
            ui.open_dialog(&mut play, dialog, ms(time));
            let opened = ui.frame(&mut play, ms(time)).scene.expect("a scene");
            assert!(warm.parts.len() > 3, "{dialog:?}");
            assert_eq!(
                opened.parts[..warm.parts.len()],
                warm.parts[..],
                "{dialog:?}"
            );
            while !ui.screens().is_empty() {
                time += 100;
                press(&mut ui, &mut play, BACK, time);
            }
        }
    }

    /// The panel of the pause menu is a kept picture with the key of its warm-up, also when
    /// the warm-up comes before the first input of the remote: the frame that opens the
    /// menu draws the picture that the renderer drew in the warm-up.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_pause_menu_panel_has_the_picture_key_of_its_warm_up() {
        use crate::input::gamepad_ids::RemoteKind;
        let root = da_test_data::INDY_SPANISH.folder();
        let read = |name: &str| std::fs::read(root.join(name)).unwrap();
        let game =
            da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        let mut play = Play::new(game, 0);
        play.start_world().unwrap();
        let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
        ui.set_tv_stand_in(Some(RemoteKind::Clickpad));
        let panel_key = |parts: &[crate::Part]| {
            parts
                .iter()
                .filter(|part| part.id == modal::PAUSE_PART)
                .flat_map(|part| &part.items)
                .find_map(|item| match item {
                    DrawItem::PushLayer(layer) => layer.cache,
                    _ => None,
                })
        };
        let mut warmed = None;
        for time in (0..1000).step_by(16) {
            if let Some(warm) = ui.frame(&mut play, ms(time)).warm {
                warmed = warmed.or(panel_key(&warm.parts));
            }
        }
        assert!(ui.focus_look.is_none(), "no input of the remote yet");
        let warmed = warmed.expect("a warm-up of the pause menu with the picture of its panel");
        press(&mut ui, &mut play, BACK, 1010);
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::Pause)]);
        let opened = Arc::clone(&ui.previous.as_ref().expect("a scene").0);
        assert_eq!(panel_key(&opened.parts), Some(warmed));
    }

    /// Options opens with the picture that its warm-up drew, as a popover and on tvOS; a
    /// change of its state draws it with no picture.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn options_open_with_the_picture_of_their_warm_up() {
        use crate::input::gamepad_ids::RemoteKind;
        use crate::screens::options_view::PART;
        for remote in [None, Some(RemoteKind::Clickpad)] {
            let mut play = first_world();
            let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
            ui.set_tv_stand_in(remote);
            if remote.is_some() {
                // The first input of the remote changes the prompts of a dialog.
                press(&mut ui, &mut play, DOWN, 0);
            }
            let warmed = (20..1000)
                .step_by(16)
                .filter_map(|time| ui.frame(&mut play, ms(time)).warm)
                .find_map(|warm| picture(&warm.parts, PART));
            assert!(warmed.is_some(), "{remote:?}: a warm-up of Options");
            if remote.is_some() {
                press(&mut ui, &mut play, BACK, 1010);
            }
            ui.open_options(&mut play, ms(1100));
            let opened = ui.frame(&mut play, ms(1100)).scene.expect("a scene");
            assert_eq!(picture(&opened.parts, PART), warmed, "{remote:?}");
            press(&mut ui, &mut play, DOWN, 1200);
            let moved = Arc::clone(&ui.previous.as_ref().expect("a scene").0);
            assert_eq!(
                picture(&moved.parts, PART),
                None,
                "{remote:?}: the focus moved"
            );
        }
    }

    fn first_world() -> Play {
        let root = da_test_data::INDY_SPANISH.folder();
        let read = |name: &str| std::fs::read(root.join(name)).unwrap();
        let game =
            da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        let mut play = Play::new(game, 0);
        play.start_world().unwrap();
        play
    }

    /// The key of the kept picture of the part `id`.
    fn picture(parts: &[crate::Part], id: crate::PartId) -> Option<crate::CacheKey> {
        parts
            .iter()
            .filter(|part| part.id == id)
            .flat_map(|part| &part.items)
            .find_map(|item| match item {
                DrawItem::PushLayer(layer) => layer.cache,
                _ => None,
            })
    }

    /// On the TV, New game, Load game, Save and About open with the picture of their warm-up,
    /// over the game and over Options, and New game has another seed at each opening.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_dialogs_open_with_the_pictures_of_their_warm_up() {
        use crate::input::gamepad_ids::RemoteKind;
        use crate::screens::about;
        let mut play = first_world();
        let save = crate::saves::SaveFile {
            name: "SAVE0001.WLD".to_owned(),
            modified_ms: 0,
            bytes: b"INDYSAV44".to_vec(),
            picture: None,
        };
        let mut ui = Ui::new(Platform::TvOs, Box::new(FakePainter));
        ui.set_viewport(Viewport::new(1920.0, 1080.0, 1.0));
        ui.set_tv_stand_in(Some(RemoteKind::Clickpad));
        let mut saves = vec![save.clone()];
        ui.set_saves(saves.clone(), 0);
        press(&mut ui, &mut play, DOWN, 0);
        let mut time = 20;
        let mut keys = Vec::new();
        let mut seeds = std::collections::HashSet::new();
        for over_options in [false, true] {
            for dialog in [
                DialogId::NewGame,
                DialogId::OpenGame,
                DialogId::SaveGame,
                DialogId::About,
            ] {
                for _ in 0..200 {
                    time += 16;
                    let _ = ui.frame(&mut play, ms(time));
                }
                if over_options {
                    ui.open_options(&mut play, ms(time));
                    let _ = ui.frame(&mut play, ms(time));
                    // The pause writes an autosave: the list changes over Options.
                    let mut newer = save.clone();
                    newer.modified_ms = i64::try_from(time).unwrap();
                    saves = vec![newer];
                    ui.set_saves(saves.clone(), 0);
                    for _ in 0..60 {
                        time += 16;
                        ui.event(&mut play, remote(&[]), ms(time));
                        let _ = ui.frame(&mut play, ms(time));
                    }
                }
                ui.open_dialog(&mut play, dialog, ms(time));
                let opened = ui.frame(&mut play, ms(time)).scene.expect("a scene");
                let part = match dialog {
                    DialogId::About => about::PART,
                    _ => crate::PartId(200 + u32::from(over_options)),
                };
                let shown = picture(&opened.parts, part);
                // Only a warm dialog has a picture.
                assert!(shown.is_some(), "{dialog:?}, over Options: {over_options}");
                keys.push(shown);
                if dialog == DialogId::NewGame {
                    seeds.insert(ui.modal.dialogs.chosen_seed());
                }
                // The list that comes after the opening is the same, and changes nothing.
                ui.set_saves(saves.clone(), 0);
                time += 16;
                if let Some(scene) = ui.frame(&mut play, ms(time)).scene {
                    assert_eq!(picture(&scene.parts, part), shown, "{dialog:?}: the list");
                }
                while !ui.screens().is_empty() {
                    time += 100;
                    press(&mut ui, &mut play, BACK, time);
                }
            }
        }
        assert_eq!(seeds.len(), 2, "{seeds:?}");
        assert_eq!(keys[3], keys[7], "the same picture of About at each place");
    }

    fn lift_a_journal_tab(mut ui: Ui, mut play: Play, frame_graph: bool) -> (Ui, Play) {
        use crate::input::gamepad_ids::RemoteKind;
        play.set_debug_mode(frame_graph);
        play.set_toggle(da_frontend::Toggle::FrameStats, frame_graph);
        ui.set_tv_stand_in(Some(RemoteKind::Clickpad));
        press(&mut ui, &mut play, BACK, 10);
        press(&mut ui, &mut play, DOWN, 20);
        press(&mut ui, &mut play, DOWN, 30);
        press(&mut ui, &mut play, PRESS, 50);
        assert_eq!(ui.screens(), [ScreenId::Journal]);
        assert!(ui.focus_look.is_some(), "the focus look is on");
        (ui, play)
    }

    /// A frame of the rise of a lift changes only the lifted part (`Ui::lift_only`), and the
    /// frame after a move of the journal focus builds nothing (`Ui::frame`): the scene that
    /// each frame shows is the scene that a full build of the same frame makes.
    #[test]
    fn a_rise_frame_equals_a_full_build() {
        const DOWN_ON_TABS: usize = 13;
        let (mut ui, mut play) = journal_on_a_lifted_tab(true);
        press(&mut ui, &mut play, DOWN_ON_TABS, 400);
        let mut lifted = 0;
        for time in (404..600).step_by(16) {
            ui.event(&mut play, remote(&[]), ms(time));
            let shown = ui.previous.as_ref().map(|(scene, ..)| Arc::clone(scene));
            let rise = match ui.frame(&mut play, ms(time)).scene {
                Some(rise) => {
                    lifted += 1;
                    rise
                }
                None => shown.expect("a shown scene"),
            };
            ui.previous = None;
            let full = ui.frame(&mut play, ms(time)).scene.expect("a full build");
            assert_eq!(rise.parts, full.parts, "frame at {time} ms");
        }
        assert!(lifted > 2, "rise frames: {lifted}");
    }

    /// A move of the focus over the tabs takes the journal build of its preview, which the
    /// warm-up made in the quiet frames before it (`Ui::journal_out_of`): the scene of the
    /// move is the scene of a build with no kept builds.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn a_tab_move_takes_the_kept_build_of_its_preview() {
        const DOWN_ON_TABS: usize = 13;
        const UP_ON_TABS: usize = 12;
        let (mut ui, mut play) = journal_of_a_world_on_a_lifted_tab();
        let mut time = 100;
        for button in [DOWN_ON_TABS, DOWN_ON_TABS, UP_ON_TABS, UP_ON_TABS] {
            for _ in 0..200 {
                time += 16;
                ui.event(&mut play, remote(&[]), ms(time));
                let _ = ui.frame(&mut play, ms(time));
            }
            assert!(ui.modal.kept_builds.len() > 1, "the previews are kept");
            let before = ui.modal.journal.clone();
            time += 16;
            ui.event(&mut play, remote(&[button]), ms(time));
            ui.event(&mut play, remote(&[]), ms(time + 1));
            let start = ui.modal.journal.clone();
            let hit = ui.modal.kept_builds.iter().any(|kept| kept.before == start);
            assert!(hit, "a kept build of the state after the move");
            assert_ne!(start, before, "the move changed the journal");
            let moved = ui.frame(&mut play, ms(time + 2)).scene.expect("a scene");
            let after = ui.modal.journal.clone();
            ui.modal.journal = start;
            ui.modal.kept_builds.clear();
            ui.previous = None;
            let built = ui
                .frame(&mut play, ms(time + 2))
                .scene
                .expect("a full build");
            assert_eq!(moved.parts, built.parts, "the move at {time} ms");
            assert_eq!(
                after, ui.modal.journal,
                "the state after the move at {time} ms"
            );
        }
    }

    /// The Journal button of the pause menu opens the journal with the build that the
    /// warm-up made over the pause menu (its prompts, its focus look): the first journal
    /// frame on the Apple TV HD built the journal (6 ms) with kept builds of the game only.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn the_journal_opens_from_the_pause_menu_with_a_kept_build() {
        journal_opens_from_the_pause_menu_with_a_kept_build(false);
        journal_opens_from_the_pause_menu_with_a_kept_build(true);
    }

    /// With the map, the item under Items is Map: the journal opens on its Map section.
    fn journal_opens_from_the_pause_menu_with_a_kept_build(with_map: bool) {
        let root = da_test_data::INDY_SPANISH.folder();
        let read = |name: &str| std::fs::read(root.join(name)).unwrap();
        let game =
            da_formats::GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        let mut play = Play::new(game, 0);
        play.start_world().unwrap();
        if with_map {
            play.set_debug_mode(true);
            assert!(play.debug_action("give-map", Duration::ZERO));
        }
        let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
        for _ in 0..1000 {
            let _ = ui.frame(&mut play, Duration::ZERO);
        }
        ui.set_tv_stand_in(Some(crate::input::gamepad_ids::RemoteKind::Clickpad));
        press(&mut ui, &mut play, BACK, 10);
        press(&mut ui, &mut play, DOWN, 20);
        press(&mut ui, &mut play, DOWN, 30);
        assert_eq!(ui.screens(), [ScreenId::Dialog(DialogId::Pause)]);
        for time in (100..3000).step_by(16) {
            ui.event(&mut play, remote(&[]), ms(time));
            let _ = ui.frame(&mut play, ms(time));
        }
        ui.event(&mut play, remote(&[PRESS]), ms(3000));
        ui.event(&mut play, remote(&[]), ms(3001));
        assert_eq!(ui.screens(), [ScreenId::Journal]);
        let kept = ui.modal.kept_builds.len();
        assert!(kept < 16, "room for one more kept build");
        let opened = ui.frame(&mut play, ms(3002)).scene.expect("a scene");
        assert_eq!(
            ui.modal.kept_builds.len(),
            kept,
            "the open took a kept build"
        );
        let section = if with_map {
            crate::screens::journal_view::Section::Map
        } else {
            crate::screens::journal_view::Section::People
        };
        assert_eq!(ui.journal_section(), section);
        assert_eq!(
            ui.focus,
            Some(crate::screens::journal_view::tab_id(section)),
            "the journal opens with the focus on its open tab"
        );
        let start = ui
            .modal
            .kept_builds
            .last()
            .expect("the build of the open")
            .before
            .clone();
        let after = ui.modal.journal.clone();
        ui.modal.journal = start.clone();
        ui.modal.kept_builds.clear();
        ui.previous = None;
        let built = ui.frame(&mut play, ms(3002)).scene.expect("a full build");
        assert_eq!(opened.parts, built.parts);
        assert_eq!(after, ui.modal.journal);
    }

    /// The user measured 5 fps in the journal on the Apple TV (2026-12-22). With no input,
    /// after the rise of the lifted tab, a frame draws nothing, also with slow frames.
    #[test]
    fn a_still_journal_with_a_lifted_tab_draws_no_frames() {
        let (mut ui, mut play) = journal_on_a_lifted_tab(false);
        let drawn: Vec<u64> = (400..3400)
            .step_by(200)
            .filter(|&time| {
                ui.event(&mut play, remote(&[]), ms(time));
                ui.frame(&mut play, ms(time)).scene.is_some()
            })
            .collect();
        assert!(
            drawn.iter().all(|&time| time < 800),
            "frames after the rise that drew a scene: {drawn:?}"
        );
    }

    /// A swipe gives its next focus step about 80 ms after the last: the warm-up of the new
    /// state takes the tap of the last direction first, and the others in their order.
    #[test]
    fn the_open_journal_warms_up_the_last_direction_first() {
        use super::modal::Preview;
        use da_input::{Control, GamepadButton};
        const LEFT: usize = 14;
        let (mut ui, mut play) = journal_on_a_lifted_tab(false);
        let tap = |button| Preview::Tap(Control::Gamepad(button));
        let first = |ui: &Ui| ui.open_previews(true)[..5].to_vec();
        assert_eq!(first(&ui)[0], tap(GamepadButton::DPadUp));
        press(&mut ui, &mut play, LEFT, 400);
        assert_eq!(
            first(&ui),
            [
                tap(GamepadButton::DPadLeft),
                tap(GamepadButton::DPadUp),
                tap(GamepadButton::DPadDown),
                tap(GamepadButton::DPadRight),
                tap(GamepadButton::South),
            ]
        );
    }

    /// The cache keys of the kept layers of `parts`.
    fn picture_keys(parts: &[crate::Part]) -> Vec<crate::CacheKey> {
        parts
            .iter()
            .flat_map(|part| &part.items)
            .filter_map(|item| match item {
                crate::DrawItem::PushLayer(layer) => layer.cache,
                _ => None,
            })
            .collect()
    }

    /// The user (2026-12-22): a new section must take one frame. With the journal open on
    /// the tabs, the warm-up makes the other sections as a move on the tabs shows them, and
    /// the next section then shows a picture of the warm-up.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn an_open_journal_warms_up_the_sections_of_the_tabs() {
        const DOWN_ON_TABS: usize = 13;
        let (mut ui, mut play) = journal_of_a_world_on_a_lifted_tab();
        let mut warmed = Vec::new();
        for time in (400..2400).step_by(20) {
            ui.event(&mut play, remote(&[]), ms(time));
            if let Some(scene) = ui.frame(&mut play, ms(time)).warm {
                warmed.extend(picture_keys(&scene.parts));
            }
        }
        assert!(
            warmed.len() >= 4,
            "two sections, each with two keys: {warmed:?}"
        );
        press(&mut ui, &mut play, DOWN_ON_TABS, 2500);
        let scene = ui
            .frame(&mut play, ms(2600))
            .scene
            .or_else(|| ui.previous.as_ref().map(|previous| previous.0.clone()))
            .expect("a scene");
        let shown = picture_keys(&scene.parts);
        assert_eq!(shown.len(), 2, "{shown:?}");
        assert!(
            shown.iter().all(|key| warmed.contains(key)),
            "the new section shows warm pictures: {shown:?} of {warmed:?}"
        );
    }

    /// With the focus on the page, the warm-up also makes the section as the tabs show it:
    /// the move back to the tabs takes the tab out of the section picture, and the
    /// Apple TV HD took 83 ms to draw that frame.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn an_open_journal_warms_up_its_section_for_the_move_to_the_tabs() {
        const LEFT: usize = 14;
        const RIGHT: usize = 15;
        let (mut ui, mut play) = journal_of_a_world_on_a_lifted_tab();
        press(&mut ui, &mut play, DOWN, 400);
        press(&mut ui, &mut play, RIGHT, 410);
        assert!(!ui.modal.journal.on_tabs(), "the focus is on the page");
        let mut warmed = Vec::new();
        for time in (420..2400).step_by(20) {
            ui.event(&mut play, remote(&[]), ms(time));
            if let Some(scene) = ui.frame(&mut play, ms(time)).warm {
                warmed.extend(picture_keys(&scene.parts));
            }
        }
        press(&mut ui, &mut play, LEFT, 2500);
        assert!(ui.modal.journal.on_tabs(), "the focus is on the tabs");
        let scene = ui
            .previous
            .as_ref()
            .map(|previous| previous.0.clone())
            .expect("a scene");
        let shown = picture_keys(&scene.parts);
        assert_eq!(shown.len(), 2, "{shown:?}");
        assert!(
            shown.iter().all(|key| warmed.contains(key)),
            "the tabs show warm pictures: {shown:?} of {warmed:?}"
        );
    }

    /// The user (2026-12-22): in debug mode the frame graph shows over the journal. It is the
    /// top part, over the lifted tab, and it changes with the frames.
    #[test]
    fn the_frame_graph_shows_over_the_journal() {
        let (mut ui, mut play) = journal_on_a_lifted_tab(true);
        let mut drawn = 0;
        let mut last: Option<Vec<crate::Part>> = None;
        for time in (400..1400).step_by(200) {
            ui.event(&mut play, remote(&[]), ms(time));
            if let Some(scene) = ui.frame(&mut play, ms(time)).scene {
                drawn += 1;
                let ids: Vec<_> = scene.parts.iter().map(|part| part.id).collect();
                assert_eq!(
                    ids.last(),
                    Some(&crate::hud::part_id::FRAME_GRAPH),
                    "{ids:?}"
                );
                assert!(ids.contains(&crate::focus_look::PART), "{ids:?}");
                // A change under the lifted tab (the HUD under the blur, the journal) draws
                // all of it again.
                if let Some(old) = &last {
                    let changed: Vec<_> = scene
                        .parts
                        .iter()
                        .filter(|part| !old.contains(part))
                        .map(|part| part.id)
                        .filter(|&id| {
                            id != crate::hud::part_id::FRAME_GRAPH && id != crate::focus_look::PART
                        })
                        .collect();
                    assert_eq!(changed, [], "only the graph and the lifted tab change");
                }
                last = Some(scene.parts.clone());
            }
        }
        assert!(drawn >= 4, "the graph changes: {drawn} scenes");
    }

    #[test]
    fn a_held_play_pause_turns_push_mode_on() {
        let (mut ui, mut play, _) = desktop();
        ui.event(&mut play, remote(&[PLAY_PAUSE]), ms(10));
        ui.frame(&mut play, ms(300));
        assert!(!ui.remote_push_mode());
        ui.frame(&mut play, ms(520));
        assert!(ui.remote_push_mode());
    }
}

/// The user saw "the screen is too small" at each gamepad press on a phone (2026-12-13): the
/// desktop layout does not fit there, so the phone keeps its touch layout, with no touch
/// controls, and the next touch shows them again.
/// The start input from the pointers of the device: a phone whose Safari also says that it
/// has a fine pointer (after a focused text input, on the next page load) starts with
/// touch and its touch layout; a computer with a mouse starts with the keyboard.
#[test]
fn a_touch_screen_starts_with_touch_also_when_it_reports_a_fine_pointer() {
    let mut play = play();
    let mut start = |primary_coarse: bool, any_fine: bool, viewport: Viewport| {
        let mut ui = ui(viewport);
        ui.set_pointers(primary_coarse, any_fine);
        ui.frame(&mut play, ms(1));
        let window = ui.window.as_ref().unwrap();
        (
            ui.input(),
            window.too_small,
            window.layout.rects.walk_pad.is_some(),
        )
    };
    let phone = Viewport::new(440.0, 796.0, 3.0);
    assert_eq!(
        start(true, true, phone),
        (InputKind::Touch, false, true),
        "a phone that says it has a fine pointer"
    );
    assert_eq!(start(true, false, phone), (InputKind::Touch, false, true));
    let desk = Viewport::new(1440.0, 900.0, 1.0);
    assert_eq!(
        start(false, true, desk),
        (InputKind::Keyboard, false, false)
    );
}

#[test]
fn a_gamepad_on_a_phone_keeps_the_touch_layout_without_its_controls() {
    let mut play = play();
    let mut ui = ui(Viewport::new(844.0, 360.0, 3.0));
    ui.set_fine_pointer(false);
    ui.frame(&mut play, ms(1));
    let shown = |ui: &Ui| {
        let window = ui.window.as_ref().unwrap();
        (window.too_small, window.layout.rects.walk_pad.is_some())
    };
    assert_eq!(shown(&ui), (false, true), "the touch layout at the start");
    let pad = |pressed: f32| InputEvent::Gamepad {
        index: 0,
        id: "Xbox Wireless Controller".to_owned(),
        buttons: vec![pressed; 17],
        axes: vec![0.0; 4],
    };
    ui.event(&mut play, pad(0.0), ms(2));
    ui.event(&mut play, pad(1.0), ms(3));
    ui.frame(&mut play, ms(4));
    assert_eq!(
        shown(&ui),
        (false, false),
        "no warning and no touch controls"
    );
    assert!(
        crate::layout::window_layout(Viewport::new(844.0, 360.0, 3.0), false).too_small,
        "the desktop layout does not fit"
    );
    assert_eq!(
        ui.layout().unwrap().kind,
        crate::layout::LayoutKind::PhoneLandscape
    );
    assert!(ui.layout().unwrap().rects.map_button.is_some());
    let at = center(&ui, widget_id::INVENTORY);
    ui.event(
        &mut play,
        pointer(PointerKind::Touch, PointerPhase::Down, at),
        ms(5),
    );
    ui.frame(&mut play, ms(6));
    assert_eq!(
        shown(&ui),
        (false, true),
        "a touch shows the controls again"
    );
}

/// An iPad with a keyboard case starts with the keyboard prompts and no touch controls, at
/// full size and in a small window, where it keeps the touch layout (2026-12-17).
#[test]
fn a_touch_screen_with_a_keyboard_starts_with_the_keyboard() {
    let mut play = play();
    let mut start = |viewport: Viewport| {
        let mut ui = ui(viewport);
        ui.set_keyboard_on_touch_screen();
        ui.frame(&mut play, ms(1));
        let window = ui.window.as_ref().unwrap();
        (
            ui.input(),
            window.too_small,
            window.layout.rects.walk_pad.is_some(),
        )
    };
    let ipad = Viewport::new(1180.0, 820.0, 2.0);
    assert_eq!(start(ipad), (InputKind::Keyboard, false, false));
    let small_window = Viewport::new(400.0, 700.0, 2.0);
    assert!(crate::layout::window_layout(small_window, false).too_small);
    assert_eq!(
        start(small_window),
        (InputKind::Keyboard, false, false),
        "the touch layout, with no warning and no touch controls"
    );
}

/// A click on the "Paused" label of the title ends the pause (the user, 2026-12-17).
#[test]
fn a_click_on_the_paused_label_resumes_the_game() {
    let mut play = play();
    let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
    let mut time = Duration::ZERO;
    // After the start frames of the zone: the game cannot pause during them.
    while time < Duration::from_secs(5) {
        time += Duration::from_millis(20);
        ui.frame(&mut play, time);
    }
    play.set_paused(true, time);
    time += Duration::from_millis(20);
    ui.frame(&mut play, time);
    assert!(play.paused());
    let at = center(&ui, widget_id::PAUSED);
    click(&mut ui, &mut play, at, time);
    time += Duration::from_millis(20);
    ui.frame(&mut play, time);
    assert!(!play.paused());
    assert!(ui.hits.region(widget_id::PAUSED).is_none(), "no label");
}

/// Help, About and Options pause the game while they show; their close ends only that
/// pause (the user, 2026-12-17).
#[test]
fn help_about_and_options_pause_the_game_until_they_close() {
    let mut play = play();
    let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
    let mut time = Duration::ZERO;
    let mut frames = |ui: &mut Ui, play: &mut Play, ms: u64| {
        let end = time + Duration::from_millis(ms);
        while time < end {
            time += Duration::from_millis(20);
            ui.frame(play, time);
        }
        time
    };
    // After the start frames of the zone: the game cannot pause during them.
    frames(&mut ui, &mut play, 5000);
    for page in [
        ScreenId::Dialog(DialogId::Help),
        ScreenId::Dialog(DialogId::About),
        ScreenId::Options,
    ] {
        let at = frames(&mut ui, &mut play, 0);
        match page {
            ScreenId::Dialog(dialog) => ui.open_dialog(&mut play, dialog, at),
            _ => ui.open_options(&mut play, at),
        }
        frames(&mut ui, &mut play, 100);
        assert!(play.paused(), "{page:?}");
        let at = frames(&mut ui, &mut play, 0);
        ui.stack.close(&mut play, page, at);
        frames(&mut ui, &mut play, 100);
        assert!(!play.paused(), "{page:?}");
    }
    let at = frames(&mut ui, &mut play, 0);
    play.set_paused(true, at);
    ui.open_dialog(&mut play, DialogId::Help, at);
    frames(&mut ui, &mut play, 100);
    let at = frames(&mut ui, &mut play, 0);
    ui.stack
        .close(&mut play, ScreenId::Dialog(DialogId::Help), at);
    frames(&mut ui, &mut play, 100);
    assert!(play.paused(), "the pause of the player stays");
}

/// The frame graph shows only in debug mode with the frame statistics toggle, and it takes
/// a new snapshot at most each `FRAME_GRAPH_STEP`, so that it does not draw the HUD again
/// in each frame.
#[test]
fn the_frame_graph_needs_debug_mode_and_changes_at_most_each_step() {
    let (mut ui, mut play, _) = desktop();
    play.set_toggle(da_frontend::Toggle::FrameStats, true);
    ui.frame(&mut play, ms(10));
    assert_eq!(
        ui.hud_state(&play, ms(10)).frame_graph,
        None,
        "no debug mode"
    );
    play.set_debug_mode(true);
    for time in (20..=200).step_by(10) {
        ui.frame(&mut play, ms(time));
    }
    let before = ui.hud_state(&play, ms(205)).frame_graph.unwrap();
    assert!(before.place.is_some(), "a game runs");
    // Snapshots at 20 and 120 ms: the next is due at 220 ms.
    ui.frame(&mut play, ms(220));
    let after = ui.hud_state(&play, ms(220)).frame_graph.unwrap();
    assert!(
        after.frame_ms.len() > before.frame_ms.len(),
        "a new snapshot after the step"
    );
    let again = ui.hud_state(&play, ms(250)).frame_graph.unwrap();
    assert_eq!(again, after, "no new snapshot inside the step");
    play.set_toggle(da_frontend::Toggle::FrameStats, false);
    assert_eq!(ui.hud_state(&play, ms(400)).frame_graph, None, "toggle off");
}

/// The first switch in the accessibility tree.
fn first_switch(node: &crate::a11y::A11yNode) -> Option<WidgetId> {
    if node.role == crate::a11y::A11yRole::Switch {
        return Some(node.id);
    }
    node.children.iter().find_map(first_switch)
}

/// A slider and a switch row of Options show no hover look; a tab of Options does.
#[test]
fn a_slider_and_a_switch_get_no_hover_look() {
    let (mut ui, mut play, _) = desktop();
    ui.open_options(&mut play, ms(1));
    ui.frame(&mut play, ms(2));
    let hover_borders = |out: &FrameOut| {
        out.scene
            .as_ref()
            .expect("a new scene")
            .parts
            .iter()
            .flat_map(|part| &part.items)
            .filter(|item| {
                matches!(item, crate::DrawItem::Stroke { stroke, .. }
                    if stroke.paint == crate::Paint::Solid(crate::focus_look::HOVER_LINE))
            })
            .count()
    };
    let slider = center(
        &ui,
        WidgetId(crate::screens::options_view::ids::VOLUME_FIRST),
    );
    ui.event(
        &mut play,
        pointer(PointerKind::Mouse, PointerPhase::Move, slider),
        ms(10),
    );
    let out = ui.frame(&mut play, ms(11));
    assert_eq!(hover_borders(&out), 0, "no hover on the slider");
    let game_tab = center(
        &ui,
        WidgetId(crate::screens::options_view::ids::TAB_FIRST + 1),
    );
    click(&mut ui, &mut play, game_tab, ms(12));
    ui.frame(&mut play, ms(13));
    let switch = ui
        .last_root
        .as_ref()
        .and_then(first_switch)
        .expect("a switch row in the Game tab");
    let at = center(&ui, switch);
    ui.event(
        &mut play,
        pointer(PointerKind::Mouse, PointerPhase::Move, at),
        ms(14),
    );
    let out = ui.frame(&mut play, ms(15));
    assert_eq!(hover_borders(&out), 0, "no hover on the switch row");
    let button = center(&ui, WidgetId(crate::screens::options_view::ids::TAB_FIRST));
    ui.event(
        &mut play,
        pointer(PointerKind::Mouse, PointerPhase::Move, button),
        ms(20),
    );
    let out = ui.frame(&mut play, ms(21));
    assert_eq!(hover_borders(&out), 1, "a hover on a tab");
}

/// The hover look of the journal tabs and buttons is in the focus mark, over the pictures
/// that a GPU keeps of the pages, and the cursor is a hand over them.
#[test]
fn the_journal_control_under_the_mouse_gets_the_hover_look_and_a_hand() {
    let (mut ui, mut play, _) = desktop();
    ui.event(&mut play, key("KeyJ", true), ms(1));
    ui.event(&mut play, key("KeyJ", false), ms(2));
    ui.frame(&mut play, ms(3));
    assert_eq!(ui.screens(), [ScreenId::Journal]);
    let hover_borders = |out: &FrameOut| {
        out.scene
            .as_ref()
            .expect("a new scene")
            .parts
            .iter()
            .flat_map(|part| &part.items)
            .filter(|item| {
                matches!(item, crate::DrawItem::Stroke { stroke, .. }
                    if stroke.paint == crate::Paint::Solid(crate::focus_look::HOVER_LINE))
            })
            .count()
    };
    let tab = crate::screens::journal_view::tab_id(crate::journal::Section::Hints);
    let at = center(&ui, tab);
    ui.event(
        &mut play,
        pointer(PointerKind::Mouse, PointerPhase::Move, at),
        ms(10),
    );
    let out = ui.frame(&mut play, ms(11));
    assert_eq!((hover_borders(&out), out.cursor), (1, Cursor::Hand));
    let away = PointF::new(at.x + 400.0, at.y);
    ui.event(
        &mut play,
        pointer(PointerKind::Mouse, PointerPhase::Move, away),
        ms(20),
    );
    let out = ui.frame(&mut play, ms(21));
    assert_eq!(hover_borders(&out), 0);
}
