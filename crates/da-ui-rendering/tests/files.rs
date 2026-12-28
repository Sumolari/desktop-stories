//! The files screen (`da_ui_model::screens::files`), drawn on the CPU, compared with golden
//! pictures.

mod common;

use std::rc::Rc;

use da_ui_model::Damage;
use da_ui_model::screens::files::{FilesScreen, Given};
use da_ui_rendering::hud::Painter;
use da_ui_rendering::{CpuRenderer, Renderer, Text};

use common::check_golden;

fn check(name: &str, screen: &mut FilesScreen, dpr: f64) {
    let text = Rc::new(Text::new());
    let scene = screen.build(dpr, &Painter::new(Rc::clone(&text)));
    let mut renderer = CpuRenderer::new();
    renderer.set_text(text);
    renderer
        .render(&scene, &Damage::full(scene.width, scene.height))
        .expect("a frame");
    check_golden(name, renderer.frame().expect("the frame"));
}

#[test]
fn the_screen_without_files_and_with_files() {
    check("files-empty", &mut FilesScreen::new(), 2.0);
    let mut screen = FilesScreen::new();
    screen.given = Given {
        game: Some(da_formats::GameKind::Indy),
        data: Some("desktop.da_".to_owned()),
        program: Some("deskadv.ex_".to_owned()),
        sounds: 15,
        music: 6,
        help: None,
    };
    screen.error = Some(
        "The game files cannot be read: desktop.da_ is not a complete file of the game".to_owned(),
    );
    screen.dragging = true;
    check("files-ready-1x", &mut screen, 1.0);
}

#[test]
fn the_screen_that_changes_the_files() {
    let mut screen = FilesScreen::new();
    screen.change = true;
    check("files-change-1x", &mut screen, 1.0);
}

#[test]
fn the_screens_for_files_of_two_games() {
    use da_formats::GameKind;
    let names = |names: &[&str]| -> Vec<String> { names.iter().map(|&n| n.to_owned()).collect() };
    let mut screen = FilesScreen::new();
    screen.given = Given::of(&names(&["desktop.daw", "yodesk.exe"]));
    check("files-mixed", &mut screen, 2.0);

    let mut screen = FilesScreen::new();
    screen.given = Given {
        sounds: 66,
        ..Given::of(&names(&["yodesk.dta", "yodesk.exe", "yodesk.hlp"]))
    };
    screen.not_used = Some("deskadv.exe".to_owned());
    check("files-not-used", &mut screen, 2.0);

    let mut screen = FilesScreen::new();
    screen.choice = vec![
        Given {
            game: Some(GameKind::Indy),
            sounds: 15,
            music: 6,
            ..Given::of(&names(&["desktop.daw", "deskadv.exe", "deskadv.hlp"]))
        },
        Given {
            sounds: 66,
            ..Given::of(&names(&["yodesk.dta", "yodesk.exe", "yodesk.hlp"]))
        },
    ];
    check("files-two-games", &mut screen, 2.0);
}
