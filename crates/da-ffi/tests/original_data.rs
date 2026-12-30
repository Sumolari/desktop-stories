//! The bridge with the original game files, as an app uses it. The files are not in the
//! repository, so these tests are ignored by default. Put the files in `binary/` and run
//! `cargo test -- --ignored`.

use da_ffi::{Game, ShareFolders, UiMenuCommand, UiPlatform};

fn file(name: &str) -> Vec<u8> {
    let root = da_test_data::INDY_SPANISH.folder();
    std::fs::read(root.join(name)).expect("original game file")
}

fn game() -> Game {
    Game::new(&file("desktop.da_"), &file("deskadv.ex_"), 0).expect("the game")
}

/// The UI on macOS with the CPU back end, and a game that runs for 5 s.
fn start_ui(game: &Game) {
    game.ui_start(UiPlatform::MacOs, false, true, false);
    game.ui_use_cpu("test");
    game.ui_set_viewport(800.0, 600.0, 1.0, 0.0, 0.0, 0.0, 0.0, false);
    run(game, 0, 5000);
}

fn run(game: &Game, from_ms: u32, to_ms: u32) {
    for time in (from_ms..=to_ms).step_by(20) {
        game.ui_frame(f64::from(time));
    }
}

/// "Guardar Mundo" from the menu of the app writes a new save into the saves folder (the
/// UI frame takes the file, not the shell), and the file opens the same place in a new game.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_game_saves_from_the_app_menu_and_opens_in_a_new_game() {
    let game = game();
    game.start_world().expect("a world");
    start_ui(&game);
    let root = std::env::temp_dir().join(format!("da-ffi-saves-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let folder = |name: &str| root.join(name).to_string_lossy().into_owned();
    game.ui_set_save_folders(
        ShareFolders {
            saves: folder("Saves"),
            thumbnails: folder("Thumbnails"),
            game: folder("GameFiles"),
            bundled_game: None,
        },
        0,
    )
    .expect("the folders");
    game.take_requests();
    game.ui_menu(UiMenuCommand::Save, 5010.0);
    run(&game, 5020, 5040);
    for down in [true, false] {
        game.ui_key(
            "Enter", "Enter", down, false, false, false, false, false, 5050.0,
        );
    }
    run(&game, 5060, 5100);
    game.ui_take_requests();
    game.ui_leave(5110.0);
    assert_eq!(game.take_requests(), []);
    let mut saves = std::fs::read_dir(root.join("Saves")).expect("the saves");
    let save = saves.next().expect("a save").expect("its entry");
    let name = save.file_name().into_string().expect("a name");
    assert!(name.starts_with("Desktop Adventures 20"), "{name}");
    let bytes = std::fs::read(save.path()).expect("the new save");
    assert!(bytes.starts_with(b"INDYSAV44"));
    let thumbnails = std::fs::read_dir(root.join("Thumbnails")).expect("the thumbnails");
    assert_eq!(thumbnails.count(), 1);

    let again = self::game();
    start_ui(&again);
    again.ui_open_file(&bytes, 5010.0);
    run(&again, 5020, 9000);
    let place = |game: &Game| {
        let status = game.status();
        status.split(',').next().unwrap_or_default().to_owned()
    };
    assert!(place(&game).contains("zone"), "{}", game.status());
    assert_eq!(place(&again), place(&game));
    std::fs::remove_dir_all(&root).expect("the test folder");
}

/// The game that the player leaves goes on at the next start, in the same autosave.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_autosave_goes_on_at_the_next_start() {
    let root = std::env::temp_dir().join(format!("da-ffi-autosave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let folder = |name: &str| root.join(name).to_string_lossy().into_owned();
    let start = |goes_on: bool| {
        let game = game();
        start_ui(&game);
        game.ui_set_save_folders(
            ShareFolders {
                saves: folder("Saves"),
                thumbnails: folder("Thumbnails"),
                game: folder("GameFiles"),
                bundled_game: None,
            },
            0,
        )
        .expect("the folders");
        game.ui_start_game(goes_on, 5000.0);
        run(&game, 5010, 14_000);
        game
    };
    let files = || {
        let names = std::fs::read_dir(root.join("Saves")).expect("the saves");
        names.count()
    };
    let first = start(true);
    let place = first.status();
    first.ui_leave(14_010.0);
    assert_eq!(files(), 1);
    let second = start(true);
    second.ui_leave(14_010.0);
    assert_eq!(files(), 1, "the same file");
    let place_of = |status: &str| status.split(',').next().unwrap_or_default().to_owned();
    assert_eq!(place_of(&second.status()), place_of(&place));
    start(false).ui_leave(14_010.0);
    assert_eq!(files(), 2, "a new world has its own file");
    std::fs::remove_dir_all(&root).expect("the test folder");
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_help_topics_have_titles_and_words_for_the_help_search() {
    let game = game();
    assert_eq!(game.ui_help_topics(), []);
    game.add_help_file(&file("deskadv.hl_"))
        .expect("the help file");
    let topics = game.ui_help_topics();
    assert_ne!(topics.len(), 0);
    for (index, topic) in topics.iter().enumerate() {
        assert_eq!(usize::try_from(topic.index), Ok(index));
    }
    assert!(topics.iter().any(|topic| !topic.title.is_empty()));
    assert!(
        topics
            .iter()
            .any(|topic| topic.text.split_whitespace().count() > 20)
    );
}

/// The app gives each sound file that it finds; the music then sounds.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_music_sounds_after_the_app_gives_the_sound_files() {
    let game = game();
    for name in game.sound_files() {
        let packed = format!("{}_", &name[..name.len() - 1]);
        let path = da_test_data::INDY_SPANISH.folder().join(&packed);
        if let Ok(bytes) = std::fs::read(path) {
            game.add_sound_file(&name, &bytes).expect("a sound file");
        }
    }
    game.start_world().expect("a world");
    game.frame(0.0);
    let bytes = game.mix_audio(game.audio_rate());
    assert!(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|sample| f32::from_le_bytes(*sample).abs() > 0.01)
    );
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_scripted_player_plays_its_seed_and_counts_what_it_does() {
    let game = game();
    let seed = game.bench_start(0).expect("the first seed");
    assert!(game.take_log().contains(&format!("new world: seed {seed}")));
    start_ui(&game);
    let stats = game.bench_stats();
    assert!(stats.starts_with("{\"texts\":"), "{stats}");
    assert!(
        stats.contains("\"zones\":1") || stats.contains("\"zones\":2"),
        "{stats}"
    );
    game.bench_stop();
    assert_eq!(game.bench_stats(), "");
}
