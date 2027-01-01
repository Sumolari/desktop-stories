use super::*;
use crate::layout::LayoutKind;

const TV: (u32, u32) = (1920, 1080);

fn phone() -> (Ui, Play) {
    let mut play = play();
    let mut ui = Ui::new(Platform::Ios, Box::new(FakePainter));
    ui.set_viewport(Viewport::new(844.0, 390.0, 3.0));
    ui.frame(&mut play, ms(1));
    (ui, play)
}

fn pad(pressed: bool) -> InputEvent {
    let mut buttons = vec![0.0; 17];
    buttons[3] = f32::from(u8::from(pressed));
    InputEvent::Gamepad {
        index: 0,
        id: "Xbox".to_owned(),
        buttons,
        axes: vec![0.0; 4],
    }
}

fn second_layout(ui: &Ui) -> &Layout {
    &ui.second.as_ref().expect("a second screen").window.layout
}

#[test]
fn with_touch_the_device_keeps_its_layout_and_the_display_shows_a_copy() {
    let (mut ui, mut play) = phone();
    let alone = ui.layout().cloned();
    assert!(ui.second_frame().is_none());
    ui.set_external_display(Some(TV));
    ui.frame(&mut play, ms(2));
    assert_eq!(ui.layout().cloned(), alone);
    assert!(!ui.is_on_external_display());
    let layout = second_layout(&ui);
    assert_eq!(layout.kind, LayoutKind::TvRails);
    assert!(layout.rects.legend.is_none() && layout.rects.walk_pad.is_none());
    let column = layout.rects.side_columns[0];
    let inventory = layout.rects.inventory.expect("an inventory");
    assert!((inventory.bottom() - column.bottom()).abs() < 0.01);
    let frame = ui.second_frame().expect("the first copy");
    assert_eq!((frame.scene.width, frame.scene.height), TV);
    assert!(ui.second_frame().is_none(), "nothing changed");
}

/// The size of a display is in device pixels: the layout is the same on each 16:9 display.
#[test]
fn a_display_of_4k_has_the_layout_of_a_display_of_1080p() {
    let (mut ui, _) = phone();
    ui.set_external_display(Some(TV));
    let small = second_layout(&ui).rects.health;
    ui.set_external_display(Some((3840, 2160)));
    assert_eq!(second_layout(&ui).rects.health, small);
    assert!((ui.second_dpr().expect("a second screen") - 2.0).abs() < f64::EPSILON);
}

#[test]
fn a_gamepad_takes_the_full_ui_to_the_display_and_a_touch_brings_it_back() {
    let (mut ui, mut play) = phone();
    ui.set_external_display(Some(TV));
    ui.event(&mut play, pad(false), ms(2));
    ui.frame(&mut play, ms(3));
    assert!(ui.is_on_external_display());
    let layout = ui.layout().expect("a layout");
    assert_eq!(layout.kind, LayoutKind::TvRails);
    assert!(layout.rects.legend.is_some(), "the buttons of the gamepad");
    assert!(second_layout(&ui).rects.view.is_some());
    assert!(second_layout(&ui).rects.walk_pad.is_none());
    assert!(ui.second_frame().is_some());

    // The touch is on the walk pad that comes back: it only brings the controls back.
    let at = PointF { x: 300.0, y: 900.0 };
    ui.event(
        &mut play,
        pointer(PointerKind::Touch, PointerPhase::Down, at),
        ms(4),
    );
    assert!(!ui.is_on_external_display());
    assert!(ui.pointers.captures_nothing());
    ui.frame(&mut play, ms(5));
    assert!(ui.hits.region(widget_id::WALK_PAD).is_some());
    assert!(second_layout(&ui).rects.legend.is_none());
    ui.second_frame();
    let (_, copy) = ui
        .second
        .as_ref()
        .and_then(|view| view.shown())
        .expect("a copy");
    assert_eq!(copy.input, InputKind::Touch);
}

#[test]
fn the_end_of_the_display_brings_the_full_ui_back() {
    let (mut ui, mut play) = phone();
    ui.set_external_display(Some(TV));
    ui.event(&mut play, pad(false), ms(2));
    ui.set_external_display(None);
    assert!(!ui.is_on_external_display());
    ui.frame(&mut play, ms(3));
    assert!(ui.second_frame().is_none());
    assert_eq!(ui.layout().map(|layout| layout.viewport.width), Some(844.0));
}

/// The screens of the UI (here the pause menu) show only on the screen with the full UI.
#[test]
fn a_menu_is_not_on_the_copy() {
    let (mut ui, mut play) = phone();
    ui.set_external_display(Some(TV));
    ui.frame(&mut play, ms(2));
    let game = ui.second_frame().expect("a copy").scene;
    ui.open_options(&mut play, ms(3));
    let menu = ui.frame(&mut play, ms(4)).scene.expect("a menu");
    assert_ne!(ui.screens(), []);
    let copy = ui.second_frame().map_or(game, |frame| frame.scene);
    let options = crate::screens::options_view::PART;
    assert!(menu.parts.iter().any(|part| part.id == options));
    assert!(copy.parts.iter().all(|part| part.id != options));
}

#[test]
fn a_gamepad_ends_the_walk_of_a_finger() {
    let (mut ui, mut play) = phone();
    ui.set_external_display(Some(TV));
    ui.frame(&mut play, ms(2));
    let Some(HitShape::Circle { center, radius }) = ui
        .hits
        .region(widget_id::WALK_PAD)
        .map(|region| region.shape)
    else {
        panic!("the touch layout has a round walk pad");
    };
    let at = PointF {
        x: center.x,
        y: center.y - 0.8 * radius,
    };
    let down = pointer(PointerKind::Touch, PointerPhase::Down, at);
    ui.event(&mut play, down, ms(3));
    assert!(ui.pointers.walk_held().up);
    ui.event(&mut play, pad(true), ms(4));
    assert!(ui.is_on_external_display());
    assert!(!ui.pointers.walk_held().up);
}
