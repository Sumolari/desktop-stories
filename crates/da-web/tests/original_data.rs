//! The game of the page with the original game files. The files are not in the repository,
//! so this test is ignored by default. Put the files in `binary/` and run
//! `cargo test -- --ignored`.

use std::path::PathBuf;

use da_web::WebGame;

fn file(name: &str) -> Vec<u8> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    std::fs::read(root.join(name)).expect("original game file")
}

fn game() -> WebGame {
    let game = WebGame::new(&file("desktop.da_"), &file("deskadv.ex_"), 0)
        .unwrap_or_else(|_| panic!("the game"));
    // `WebGame::new` gives the panics to the page; a test has no page.
    drop(std::panic::take_hook());
    game
}

fn start_ui(game: &mut WebGame) {
    game.ui_start("Linux", false, true, false);
    game.ui_use_cpu("test");
    game.ui_set_viewport(800.0, 600.0, 1.0, 0.0, 0.0, 0.0, 0.0, false);
}

/// The page keeps the world file of now for a reload, and opens it in a new game. The
/// scripted player of the benchmark plays the first game.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_page_keeps_the_game_for_a_reload() {
    let mut game = game();
    for name in game.sound_files() {
        let packed = format!("{}_", &name[..name.len() - 1]);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../binary")
            .join(packed);
        if let Ok(bytes) = std::fs::read(path) {
            assert!(game.add_sound_file(&name, &bytes).is_ok(), "{name}");
        }
    }
    assert!(game.add_help_file(&file("deskadv.hl_")).is_ok());
    let seed = game.bench_start(0).unwrap_or_else(|_| panic!("a world"));
    assert!(game.take_log().contains(&format!("new world: seed {seed}")));
    start_ui(&mut game);
    let mut kept = None;
    for step in 0..500 {
        game.ui_frame(f64::from(step) * 20.0);
        kept = game.world_file_now().or(kept);
    }
    assert!(game.bench_stats().contains("\"zones\":"));
    let kept = kept.expect("a moment when the game can be saved");
    assert!(kept.starts_with(b"INDYSAV44"));

    let mut reload = self::game();
    reload.ui_open_file(&kept, 0.0);
    let log = reload.take_log();
    assert!(log[0].starts_with("Abrir Mundo: zone "), "{log:?}");
    start_ui(&mut reload);
    let mut kept = None;
    for step in 0..500 {
        reload.ui_frame(f64::from(step) * 20.0);
        kept = reload.world_file_now().or(kept);
    }
    assert!(kept.is_some(), "the opened game can be saved again");
}
