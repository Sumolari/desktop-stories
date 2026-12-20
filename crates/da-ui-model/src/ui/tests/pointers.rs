//! The presses of the pointers on the HUD and the play area (`ui/pointer.rs`).

use da_formats::character::{Character, CharacterKind, FRAME_COUNT};
use da_formats::tile::{TILE_PIXELS, Tile, flags};
use da_frontend::UiAction;

use super::*;

/// The first item of the debug tool `test-items`.
const WEAPON_ITEM: u16 = 696;

/// The test game where the first of the test items is a weapon.
fn game_with_a_weapon() -> da_formats::GameData {
    let mut game = test_game::game();
    game.tiles.resize_with(2000, || Tile {
        flags: 0,
        pixels: Box::new([5; TILE_PIXELS]),
    });
    game.tiles[usize::from(WEAPON_ITEM)].flags = flags::WEAPON;
    let weapon = Character {
        name: "WHIP".into(),
        kind: CharacterKind::Weapon,
        movement: 0,
        frames: [Some(WEAPON_ITEM); FRAME_COUNT],
        reference: None,
        health: 0,
        damage: 1,
    };
    game.characters.insert(1, weapon);
    game
}

/// A desktop window and a game with the test items that runs for 5 s.
fn desktop_with_a_weapon() -> (Ui, Play) {
    let mut play = Play::new(game_with_a_weapon(), 0);
    play.start(0).unwrap();
    assert!(play.debug_action("test-items", Duration::ZERO));
    let mut ui = ui(Viewport::new(1440.0, 900.0, 1.0));
    run(&mut ui, &mut play, 0, 5000);
    play.take_log();
    (ui, play)
}

fn run(ui: &mut Ui, play: &mut Play, from: u64, to: u64) {
    for time in (from..=to).step_by(20) {
        ui.frame(play, ms(time));
    }
}

/// A press at `from`, a move to `to` and the end of the press there with `end`.
fn drag(ui: &mut Ui, play: &mut Play, [from, to]: [PointF; 2], end: PointerPhase) {
    let mouse = PointerKind::Mouse;
    ui.event(play, pointer(mouse, PointerPhase::Down, from), ms(5010));
    ui.event(play, pointer(mouse, PointerPhase::Move, to), ms(5020));
    ui.frame(play, ms(5020));
    assert!(ui.pointers.drag().is_some(), "the item follows the pointer");
    ui.event(play, pointer(mouse, end, to), ms(5030));
    assert_eq!(ui.pointers.drag(), None);
}

#[test]
fn a_weapon_dropped_on_the_weapon_box_is_equipped() {
    let (mut ui, mut play) = desktop_with_a_weapon();
    assert_eq!(play.hud().weapon, None);
    let item = center(&ui, widget_id::ITEM_FIRST);
    let weapon = center(&ui, widget_id::WEAPON);
    let mouse = PointerKind::Mouse;
    ui.event(
        &mut play,
        pointer(mouse, PointerPhase::Down, item),
        ms(5010),
    );
    ui.event(
        &mut play,
        pointer(mouse, PointerPhase::Move, weapon),
        ms(5020),
    );
    assert!(ui.pointers.drag().expect("a drag").over_weapon);
    ui.event(
        &mut play,
        pointer(mouse, PointerPhase::Up, weapon),
        ms(5030),
    );
    run(&mut ui, &mut play, 5040, 5600);
    assert_eq!(play.hud().weapon, Some(WEAPON_ITEM));
}

#[test]
fn an_item_dropped_on_the_view_is_used_there_and_elsewhere_it_goes_back() {
    let (mut ui, mut play) = desktop_with_a_weapon();
    let second = WidgetId(widget_id::ITEM_FIRST.0 + 1);
    let item = center(&ui, second);
    let view = center(&ui, widget_id::VIEW);
    let weapon = center(&ui, widget_id::WEAPON);
    let before = play.inventory();
    drag(&mut ui, &mut play, [item, weapon], PointerPhase::Up);
    assert_eq!(
        play.take_log(),
        Vec::<String>::new(),
        "only a weapon goes there"
    );
    drag(&mut ui, &mut play, [item, view], PointerPhase::Cancel);
    assert_eq!(
        play.take_log(),
        Vec::<String>::new(),
        "a cancelled drag uses nothing"
    );
    drag(&mut ui, &mut play, [item, view], PointerPhase::Up);
    let log = play.take_log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(log[0].contains(&format!("use {}", before[1])), "{log:?}");
}

/// A move of less than 6 CSS px is still a click.
#[test]
fn a_small_move_on_an_item_is_a_click() {
    let (mut ui, mut play) = desktop_with_a_weapon();
    let item = center(&ui, widget_id::ITEM_FIRST);
    let near = PointF::new(item.x + 4.0, item.y);
    let mouse = PointerKind::Mouse;
    for (phase, at) in [
        (PointerPhase::Down, item),
        (PointerPhase::Move, near),
        (PointerPhase::Up, near),
    ] {
        ui.event(&mut play, pointer(mouse, phase, at), ms(5010));
        assert_eq!(ui.pointers.drag(), None);
    }
    assert_eq!(play.selected_item().map(|item| item.index), Some(0));
}

#[test]
fn a_press_that_ends_on_another_button_does_nothing() {
    let (mut ui, mut play) = desktop_with_a_weapon();
    let options = center(&ui, widget_id::OPTIONS);
    let sound = center(&ui, widget_id::SOUND);
    let mouse = PointerKind::Mouse;
    ui.event(
        &mut play,
        pointer(mouse, PointerPhase::Down, sound),
        ms(5010),
    );
    ui.event(
        &mut play,
        pointer(mouse, PointerPhase::Up, options),
        ms(5020),
    );
    ui.frame(&mut play, ms(5030));
    assert!(!play.muted());
    assert_eq!(ui.screens(), []);
}

/// The mouse in the play area, then out of it: the game gets the end of the hover.
#[test]
fn a_mouse_that_leaves_the_play_area_is_no_longer_in_it() {
    let (mut ui, mut play) = desktop_with_a_weapon();
    let view = center(&ui, widget_id::VIEW);
    let options = center(&ui, widget_id::OPTIONS);
    let mouse = PointerKind::Mouse;
    for (phase, at) in [
        (PointerPhase::Move, options),
        (PointerPhase::Leave, options),
    ] {
        ui.event(
            &mut play,
            pointer(mouse, PointerPhase::Move, view),
            ms(5010),
        );
        assert_eq!(ui.pointers.in_view.len(), 1);
        ui.event(&mut play, pointer(mouse, phase, at), ms(5020));
        assert!(ui.pointers.in_view.is_empty(), "{phase:?}");
    }
}

/// A phone with the touch controls and a game with `game` that runs for 5 s.
fn phone(game: da_formats::GameData) -> (Ui, Play) {
    let mut play = Play::new(game, 0);
    play.start(0).unwrap();
    let mut ui = ui(Viewport::new(844.0, 390.0, 3.0));
    ui.tracker.use_input(InputKind::Touch, None);
    ui.lay_out();
    run(&mut ui, &mut play, 0, 5000);
    (ui, play)
}

fn finger(id: u64, phase: PointerPhase, at: PointF) -> InputEvent {
    let mut event = pointer(PointerKind::Touch, phase, at);
    if let InputEvent::Pointer { id: event_id, .. } = &mut event {
        *event_id = id;
    }
    event
}

/// The action that a finger on the Attack button holds; none after it lifts.
fn attack_of(ui: &mut Ui, play: &mut Play) -> Option<UiAction> {
    let at = center(ui, widget_id::ATTACK);
    ui.event(play, finger(1, PointerPhase::Down, at), ms(6000));
    let held = ui.pointers.attack_action();
    ui.event(play, finger(1, PointerPhase::Up, at), ms(6010));
    assert_eq!(ui.pointers.attack_action(), None);
    held
}

#[test]
fn the_attack_button_attacks_with_a_weapon() {
    let (mut ui, mut play) = phone(game_with_a_weapon());
    assert_eq!(attack_of(&mut ui, &mut play), None, "no weapon");
    assert!(play.debug_action("test-items", ms(5010)));
    play.use_item_on_hero(0, ms(5010));
    run(&mut ui, &mut play, 5020, 5600);
    assert_eq!(attack_of(&mut ui, &mut play), Some(UiAction::Attack));

    // A finger whose release the browser lost gives the button to the next finger.
    let at = center(&ui, widget_id::ATTACK);
    ui.event(&mut play, finger(1, PointerPhase::Down, at), ms(6100));
    ui.event(&mut play, finger(2, PointerPhase::Down, at), ms(6200));
    ui.event(&mut play, finger(2, PointerPhase::Up, at), ms(6300));
    assert_eq!(ui.pointers.attack_action(), None);
}

/// Answer E2: in front of a block the Attack button holds Push.
#[test]
fn the_attack_button_pushes_in_front_of_a_block() {
    let mut game = game_with_a_weapon();
    let rock = usize::from(test_game::ROCK);
    assert!(game.tiles[rock].has(flags::PUSHABLE));
    for cell in &mut game.zones[0].cells[3..] {
        cell[1] = Some(test_game::ROCK);
    }
    let (mut ui, mut play) = phone(game);
    let Some(HitShape::Circle { center, radius }) = ui
        .hits
        .region(widget_id::WALK_PAD)
        .map(|region| region.shape)
    else {
        panic!("the touch layout has a round walk pad");
    };
    let down = PointF::new(center.x, center.y + radius * 0.8);
    ui.event(&mut play, finger(1, PointerPhase::Down, down), ms(5010));
    run(&mut ui, &mut play, 5020, 5500);
    ui.event(&mut play, finger(1, PointerPhase::Up, down), ms(5510));
    run(&mut ui, &mut play, 5520, 5900);
    assert!(play.hero_faces_pushable(), "{}", play.status());
    assert_eq!(attack_of(&mut ui, &mut play), Some(UiAction::Push));
}

#[test]
fn the_attack_button_continues_an_open_speech() {
    let (mut ui, mut play) = phone(test_game::game());
    play.set_debug_mode(true);
    play.debug_show_text("Hola");
    ui.frame(&mut play, ms(5020));
    assert_eq!(attack_of(&mut ui, &mut play), Some(UiAction::Interact));
}

#[test]
fn a_press_between_two_arrows_of_the_walk_pad_holds_both() {
    let (mut ui, mut play) = phone(test_game::game());
    let Some(HitShape::Circle { center, radius }) = ui
        .hits
        .region(widget_id::WALK_PAD)
        .map(|region| region.shape)
    else {
        panic!("the touch layout has a round walk pad");
    };
    let part = radius * 0.6;
    let at = PointF::new(center.x - part, center.y - part);
    ui.event(&mut play, finger(1, PointerPhase::Down, at), ms(5010));
    let held = ui.pointers.walk_held();
    assert!(held.up && held.left && !held.down && !held.right);
    let at = PointF::new(center.x - radius * 0.8, center.y);
    ui.event(&mut play, finger(1, PointerPhase::Move, at), ms(5020));
    let held = ui.pointers.walk_held();
    assert!(held.left && !held.up);
    ui.event(&mut play, finger(1, PointerPhase::Cancel, at), ms(5030));
    assert_eq!(ui.pointers.walk_held(), crate::hud::WalkHeld::default());
}

/// A finger that moves down shows the lines before, and its glide goes on up.
#[test]
fn a_swipe_down_on_the_speech_scrolls_back() {
    let (mut ui, mut play, center) = phone_with_a_long_speech();
    swipe_up(&mut ui, &mut play, center, 30.0, 400);
    let low = bubble_scroll(&play);
    assert!(low > 5, "{low}");
    ui.event(&mut play, finger(1, PointerPhase::Down, center), ms(1000));
    for step in 1..=5_u8 {
        let at = PointF::new(center.x, center.y + f32::from(step) * 14.0);
        let time = ms(1000 + u64::from(step) * 16);
        ui.event(&mut play, finger(1, PointerPhase::Move, at), time);
    }
    let lifted = bubble_scroll(&play);
    assert!(lifted < low, "the text follows the finger: {low}, {lifted}");
    let at = PointF::new(center.x, center.y + 70.0);
    ui.event(&mut play, finger(1, PointerPhase::Up, at), ms(1081));
    ui.frame(&mut play, ms(1400));
    let gliding = bubble_scroll(&play);
    assert!(gliding < lifted, "it goes on: {lifted} then {gliding}");
}

#[test]
fn a_tap_on_the_speech_closes_it_and_a_cancelled_one_does_not() {
    let (mut ui, mut play) = phone(test_game::game());
    play.set_debug_mode(true);
    play.debug_show_text("Hola");
    ui.frame(&mut play, ms(5020));
    let at = center(&ui, widget_id::BUBBLE);
    for (time, end, open) in [
        (6000, PointerPhase::Cancel, true),
        (7000, PointerPhase::Up, false),
    ] {
        ui.event(&mut play, finger(1, PointerPhase::Down, at), ms(time));
        ui.event(&mut play, finger(1, end, at), ms(time + 10));
        run(&mut ui, &mut play, time + 20, time + 500);
        assert_eq!(play.hud().text.is_some(), open, "{end:?}");
    }
}
