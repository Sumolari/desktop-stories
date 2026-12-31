//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::time::Duration;

use da_engine::Position;
use da_engine::controls::view_origin;
use da_formats::GameData;
use da_frontend::{Play, Speaker, speaker_name};
use da_input::{Change, Device, KeyCode, PointerAction, PointerEvent};

fn load() -> GameData {
    let root = da_test_data::INDY_SPANISH.folder();
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).expect("game data")
}

/// Each new world starts in the center zone, which is always zone 120, and takes a seed
/// after the seed of the last world.
#[test]
#[ignore = "needs the original game files in binary/"]
fn new_worlds_start_in_the_center_zone_with_new_seeds() {
    let mut play = Play::new(load(), 0);
    let mut seeds = Vec::new();
    for _ in 0..2 {
        play.start_world().unwrap();
        assert_eq!(play.zone(), 120);
        let log = play.take_log();
        let seed: i32 = log
            .iter()
            .find_map(|line| line.strip_prefix("new world: seed "))
            .expect("a log line with the seed")
            .parse()
            .unwrap();
        seeds.push(seed);
    }
    assert_eq!(seeds[0], 1);
    assert!(seeds[1] > seeds[0], "seeds {seeds:?}");
}

/// The seed of the last new world, from the log of `play`.
fn logged_seed(play: &mut Play) -> i32 {
    play.take_log()
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix("new world: seed "))
        .expect("a log line with the seed")
        .parse()
        .unwrap()
}

/// The first seed of a fresh program, from `first` on, that gives no world.
fn first_failed_seed(first: i32) -> i32 {
    (first..first + 1_000)
        .find(|&seed| {
            let mut play = Play::new(load(), 0);
            play.set_world_seed(seed);
            play.start_world().unwrap();
            logged_seed(&mut play) != seed
        })
        .expect("a seed that gives no world")
}

thread_local! {
    static SOURCE: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn next_source_value() -> u64 {
    SOURCE.with_borrow_mut(|values| values.remove(0))
}

/// As the clock seeds of the original, each new world takes a seed from the seed source of
/// the host, and a failed seed a new one; a seed of `Play::set_world_seed` counts once.
#[test]
#[ignore = "needs the original game files in binary/"]
fn new_worlds_take_their_seeds_from_the_seed_source() {
    let failed = first_failed_seed(1);
    // `random_world_seed` gives value + 1.
    let seed_of = |value: u64| i32::try_from(value + 1).unwrap();
    // A seed fails or not by the history of the generator too: `failed` fails only first.
    let values = [u64::try_from(failed - 1).unwrap(), 1_000, 2_000, 3_000];
    SOURCE.set(values.to_vec());
    let mut play = Play::new(load(), 0);
    play.set_seed_source(next_source_value);
    play.start_world().unwrap();
    assert_eq!(logged_seed(&mut play), seed_of(1_000), "{failed} failed");
    play.start_world().unwrap();
    assert_eq!(logged_seed(&mut play), seed_of(2_000));
    play.set_world_seed(77);
    play.start_world().unwrap();
    assert!(logged_seed(&mut play) >= 77, "the pinned seed");
    play.start_world().unwrap();
    assert_eq!(logged_seed(&mut play), seed_of(3_000), "the source again");
    assert!(SOURCE.with_borrow(Vec::is_empty));
}

/// A world from a chosen seed is the same after other worlds (a history of the generator)
/// as in a fresh program, and a "No" to the question forgets the seed.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_chosen_seed_alone_decides_the_world() {
    const SEED: i32 = 424_242;
    let time = Duration::ZERO;
    let mut fresh = Play::new(load(), 0);
    fresh.new_world_from_seed_command(SEED, time);
    let seed = fresh.world_seed().expect("a world from the seed");
    assert!(seed >= SEED, "seed {seed}");
    let mut used = Play::new(load(), 0);
    for _ in 0..3 {
        used.start_world().unwrap();
    }
    used.new_world_from_seed_command(SEED, time);
    used.answer_dialog(false, time);
    assert_ne!(used.world_seed(), Some(seed), "a No keeps the game");
    used.start_world().unwrap();
    assert_ne!(used.world_seed(), Some(seed), "a No forgets the seed");
    used.new_world_from_seed_command(SEED, time);
    used.answer_dialog(true, time);
    assert_eq!(used.world_seed(), Some(seed));
    assert_eq!(used.world_map(), fresh.world_map());
}

/// The menu of the original has "Nuevo Mundo" off while a speech is open. The New game dialog of the new UI starts the world also then.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_new_ui_starts_a_chosen_world_while_a_speech_is_open() {
    const SEED: i32 = 424_242;
    let mut play = Play::new(load(), 0);
    play.start_world().unwrap();
    play.set_debug_mode(true);
    play.debug_show_text("Hola, Dr. Jones.");
    assert!(play.hud().text.is_some());
    let before = play.world_seed();
    play.new_world_from_seed_command(SEED, Duration::ZERO);
    play.answer_dialog(true, Duration::ZERO);
    assert_ne!(play.world_seed(), before);
}

/// `Play::seed_makes_world` tells the truth: a seed that makes its own world gives a game
/// in that world, and a seed that does not gives a later seed.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_seed_makes_its_own_world_when_the_check_says_so() {
    let time = Duration::ZERO;
    let check = Play::new(load(), 0);
    let started = std::time::Instant::now();
    let mut without = [0; 3];
    for size in 1..=3_u16 {
        for seed in 1..=3_000 {
            let makes = check.seed_makes_world(seed, size);
            if !makes {
                without[usize::from(size - 1)] += 1;
            }
            if makes && seed % 300 != 0 {
                continue;
            }
            let mut play = Play::new(load(), 0);
            play.set_world_size(size);
            play.new_world_from_seed_command(seed, time);
            let made = play.world_seed().expect("a world");
            assert_eq!(
                made == seed,
                makes,
                "size {size} seed {seed}: world of {made}"
            );
        }
    }
    println!(
        "9000 checks in {:?}; seeds without a world of their own by size: {without:?}",
        started.elapsed()
    );
    assert!(
        without.iter().any(|&count| count > 0),
        "a seed without a world"
    );
}

/// A game, and the front-end clock.
struct Run {
    play: Play,
    time: Duration,
    texts: Vec<String>,
}

impl Run {
    /// The first new world (seed 1).
    fn new() -> Self {
        Self::start(Play::start_world)
    }

    /// The first debug world (seed 1): its goal zone 57 is right of the start.
    fn debug() -> Self {
        Self::start(Play::start_debug_world)
    }

    fn start(start: fn(&mut Play) -> Result<(), String>) -> Self {
        let mut play = Play::new(load(), 0);
        start(&mut play).unwrap();
        play.take_log();
        Self {
            play,
            time: Duration::ZERO,
            texts: Vec::new(),
        }
    }

    /// Runs the game for `millis`, and keeps the texts of the game that open.
    fn wait(&mut self, millis: u64) {
        let end = self.time + Duration::from_millis(millis);
        while self.time < end {
            self.time += Duration::from_millis(10);
            self.play.advance_to(self.time);
            self.texts.extend(
                self.play
                    .take_log()
                    .into_iter()
                    .filter(|line| line.ends_with("(press Enter)")),
            );
        }
    }

    fn key(&mut self, code: KeyCode, change: Change) {
        self.play
            .key(Device::KEYBOARD, Some(code), None, change, self.time);
    }

    fn tap_key(&mut self, code: KeyCode) {
        self.key(code, Change::Down);
        self.wait(100);
        self.key(code, Change::Up);
        self.wait(100);
    }

    /// The pointer at a pixel of the picture: the play area starts at 12, 12.
    fn pointer(&mut self, action: PointerAction, x: i32, y: i32) {
        self.play.pointer(PointerEvent {
            device: Device::MOUSE,
            action,
            x,
            y,
            time: self.time,
        });
    }

    /// Holds a walk key, with the repeats of the system, until a text opens.
    fn walk_until_a_text(&mut self, code: KeyCode) {
        let before = self.texts.len();
        for _ in 0..400 {
            self.key(code, Change::Down);
            self.wait(33);
            if self.texts.len() > before {
                return;
            }
        }
        panic!("no text; {}", self.play.status());
    }

    /// Into the office of Marcus (zone 108), with no key held and no text.
    fn walk_into_the_office(&mut self) {
        for _ in 0..200 {
            self.key(KeyCode::ArrowUp, Change::Down);
            self.wait(33);
            if self.play.status().starts_with("zone 108 ") {
                break;
            }
        }
        self.key(KeyCode::ArrowUp, Change::Up);
        // The zone change and the entry checks of the zone.
        self.wait(3000);
        assert_eq!(self.texts, Vec::<String>::new());
    }
}

/// Picture pixel above the desk of Marcus: cell (4, 0) of zone 108.
const ABOVE_THE_DESK: (i32, i32) = (12 + 4 * 32 + 16, 12 + 16);

/// Esc closes the mission of Marcus (cancel: no item, so the next bump says it again).
/// As in the original, the system repeats only the last key that went down, so the held
/// Up key does not walk on into Marcus after the text: the text does not open again.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_walk_key_held_through_a_text_does_not_open_it_again() {
    let mut run = Run::new();
    run.walk_until_a_text(KeyCode::ArrowUp);
    run.tap_key(KeyCode::Escape);
    run.wait(3000);
    assert_eq!(run.texts.len(), 1, "{:?}", run.texts);
    run.key(KeyCode::ArrowUp, Change::Up);
    run.wait(100);
    run.walk_until_a_text(KeyCode::ArrowUp);
    assert_eq!(run.texts.len(), 2, "a new press bumps into Marcus again");
}

/// The left button walks the hero into Marcus and goes up while the text is open; the
/// main window of the original does not get that release. After the text, a move of the
/// pointer does not walk again: the original reads the button from each move message
/// (`MK_LBUTTON`, `seg4:0x6A18`).
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_pointer_released_during_a_text_does_not_walk_after_it() {
    let mut run = Run::new();
    run.walk_into_the_office();
    let (x, y) = ABOVE_THE_DESK;
    run.pointer(PointerAction::Move, x, y);
    // A press in the walking mode only ends it (`seg4:0x4F2E`).
    run.pointer(PointerAction::PrimaryDown, x, y);
    run.wait(100);
    run.pointer(PointerAction::PrimaryUp, x, y);
    run.wait(100);
    run.pointer(PointerAction::PrimaryDown, x, y);
    for _ in 0..300 {
        run.wait(20);
        if !run.texts.is_empty() {
            break;
        }
    }
    assert_eq!(run.texts.len(), 1, "{}", run.play.status());
    run.pointer(PointerAction::PrimaryUp, x, y);
    run.wait(200);
    run.tap_key(KeyCode::Escape);
    for step in 0..30 {
        run.pointer(PointerAction::Move, x, y + step % 2);
        run.wait(100);
    }
    assert_eq!(run.texts.len(), 1, "{:?}", run.texts);
}

/// Clicks walk the hero into Marcus: the left button goes down, the hero bumps into the
/// desk, and the button goes up while the text is open. After the text, the hero stands.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_click_into_a_character_does_not_walk_on_after_the_text() {
    let mut run = Run::new();
    run.walk_into_the_office();
    let (x, y) = ABOVE_THE_DESK;
    run.pointer(PointerAction::Move, x, y);
    for _ in 0..40 {
        run.pointer(PointerAction::PrimaryDown, x, y);
        run.wait(100);
        run.pointer(PointerAction::PrimaryUp, x, y);
        run.wait(200);
        if !run.texts.is_empty() {
            break;
        }
    }
    assert_eq!(run.texts.len(), 1, "{}", run.play.status());
    run.tap_key(KeyCode::Escape);
    run.wait(3000);
    assert_eq!(run.texts.len(), 1, "{:?}", run.texts);
}

/// Bubble buttons of the mission text of Marcus (12 lines, anchor (144, 48)), as picture
/// pixels: the bubble window is at (43, 66) of the play area.
const SCROLL_DOWN_BUTTON: (i32, i32) = (12 + 43 + 179 + 8, 12 + 66 + 50 + 8);
const CLOSE_BUTTON: (i32, i32) = (12 + 43 + 179 + 8, 12 + 66 + 66 + 8);

impl Run {
    fn click(&mut self, (x, y): (i32, i32)) {
        self.pointer(PointerAction::Move, x, y);
        self.pointer(PointerAction::PrimaryDown, x, y);
        self.wait(100);
        self.pointer(PointerAction::PrimaryUp, x, y);
        self.wait(200);
    }
}

/// Only the mouse: clicks walk the hero into Marcus, clicks on the bubble scroll the text
/// and close it, a click takes the item, and clicks below the hero walk away.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_mouse_alone_closes_a_text_and_walks_away() {
    let mut run = Run::new();
    run.walk_into_the_office();
    for _ in 0..40 {
        run.click(ABOVE_THE_DESK);
        if !run.texts.is_empty() {
            break;
        }
    }
    assert_eq!(run.texts.len(), 1, "{}", run.play.status());
    for _ in 0..10 {
        run.click(SCROLL_DOWN_BUTTON);
    }
    run.click(CLOSE_BUTTON);
    run.wait(500);
    eprintln!(
        "after close: {} texts {}",
        run.play.status(),
        run.texts.len()
    );
    // The item of Marcus blinks on the desk (cell 4, 2).
    run.click((12 + 4 * 32 + 16, 12 + 2 * 32 + 16));
    run.wait(500);
    eprintln!(
        "after take: {} inventory {:?}",
        run.play.status(),
        run.play.inventory()
    );
    for _ in 0..10 {
        run.click((12 + 4 * 32 + 16, 12 + 8 * 32 + 16));
    }
    eprintln!(
        "after walk: {} texts {}",
        run.play.status(),
        run.texts.len()
    );
    assert_eq!(run.texts.len(), 1, "{:?}", run.texts);
    assert!(
        !run.play.status().contains("hero at 4, 3"),
        "{}",
        run.play.status()
    );
}

impl Run {
    /// The hero cell, from the status line.
    fn hero(&self) -> Position {
        let status = self.play.status();
        let cell = status
            .split(" · ")
            .find_map(|part| part.strip_prefix("hero at "))
            .expect("the hero cell in the status");
        let (x, y) = cell.split_once(", ").unwrap();
        Position {
            x: x.parse().unwrap(),
            y: y.parse().unwrap(),
        }
    }

    /// The picture pixel at the center of `cell` of a zone 18 cells wide.
    fn pixel_of(&self, cell: Position) -> (i32, i32) {
        let origin = view_origin(18, self.hero());
        let center =
            |cell: usize, origin: i32| 12 + 32 * i32::try_from(cell).unwrap() + 16 - origin;
        (center(cell.x, origin.x), center(cell.y, origin.y))
    }
}

/// Clicks walk the hero into a cell whose script says a text, and the button goes up
/// while the text is open: the game does not get that release. Enter closes the text with
/// no move of the pointer. Windows then sends the game a mouse move with the button up,
/// which ends the walk, so the hero does not bump into the cell again. The script text
/// does not end the walk itself (`seg3:0x30F9`), as a text of Marcus does.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_click_walk_into_a_script_text_ends_with_the_text() {
    let mut run = Run::debug();
    // To the right edge of the start zone, up to row 0, and right into zone 57.
    for (code, ticks) in [
        (KeyCode::ArrowRight, 150),
        (KeyCode::ArrowUp, 40),
        (KeyCode::ArrowRight, 60),
    ] {
        for _ in 0..ticks {
            run.key(code, Change::Down);
            run.wait(33);
            if run.play.status().starts_with("zone 57 ") {
                break;
            }
        }
        run.key(code, Change::Up);
        run.wait(300);
    }
    run.wait(3000);
    assert!(
        run.play.status().starts_with("zone 57 "),
        "{}",
        run.play.status()
    );
    // Action 4 of zone 57: a bump into (8, 8) makes the hero say a text, at each bump.
    let wall = Position { x: 8, y: 8 };
    for _ in 0..60 {
        let (x, y) = run.pixel_of(wall);
        run.pointer(PointerAction::Move, x, y);
        run.pointer(PointerAction::PrimaryDown, x, y);
        run.wait(200);
        run.pointer(PointerAction::PrimaryUp, x, y);
        if !run.texts.is_empty() {
            break;
        }
        run.wait(100);
    }
    assert_eq!(run.texts.len(), 1, "{}", run.play.status());
    assert!(run.texts[0].starts_with("¿Qué...?"), "{:?}", run.texts);
    run.wait(300);
    run.tap_key(KeyCode::Enter);
    run.wait(3000);
    assert_eq!(run.texts.len(), 1, "{:?}", run.texts);
}

/// The release of any key ends the walk in the original (`seg4:0x8D78`), also of a letter
/// that the front ends use for their own actions (`i` writes the inventory to the log).
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_key_of_a_front_end_action_ends_a_key_walk() {
    let mut run = Run::new();
    run.wait(3000);
    let start = run.hero();
    for _ in 0..20 {
        run.key(KeyCode::ArrowLeft, Change::Down);
        run.wait(33);
    }
    let character = |run: &mut Run, change| {
        let time = run.time;
        run.play.key(
            Device::KEYBOARD,
            Some(KeyCode::KeyI),
            Some('i'),
            change,
            time,
        );
    };
    assert_ne!(run.hero(), start, "the hero walks");
    character(&mut run, Change::Down);
    run.wait(50);
    character(&mut run, Change::Up);
    run.wait(300);
    let stopped = run.hero();
    run.wait(1000);
    assert_eq!(run.hero(), stopped);
}

/// The state information (Ctrl+F8 of the original, a debug tool here) writes what dialog
/// 191 of the original shows (QEMU: zone 120, X 11, Y 5 and the goal puzzle at the start of
/// a world).
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_state_information_tells_the_zone_the_hero_cell_and_the_goal() {
    let mut run = Run::new();
    run.wait(3000);
    let hero = run.hero();
    run.play.set_debug_mode(true);
    assert!(run.play.debug_action("state-information", run.time));
    let log = run.play.take_log();
    run.key(KeyCode::Enter, Change::Down);
    run.key(KeyCode::Enter, Change::Up);
    run.key(KeyCode::F8, Change::Down);
    assert_eq!(run.play.take_log(), Vec::<String>::new(), "F8 alone");
    let expected = format!(
        "Información de Estado: La Zona Actual es la: 120 · X: {} · Y: {} · E: 105",
        hero.x, hero.y
    );
    assert_eq!(log, [expected]);
}

/// All sound and music files decode, and the theme plays at the end of the start of the
/// first world.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_sound_files_load_and_the_theme_plays_after_the_start_of_the_first_world() {
    let root = da_test_data::INDY_SPANISH.folder();
    let mut play = Play::new(load(), 0);
    for name in play.sound_files() {
        let packed = if name == "deskadv.exe" {
            "deskadv.ex_".to_owned()
        } else {
            format!("{}_", &name[..name.len() - 1])
        };
        let bytes = std::fs::read(root.join(&packed)).expect(&packed);
        play.add_sound_file(&name, &bytes).expect(&name);
    }
    let mut samples = vec![0.0; 2205];
    play.mix_audio(&mut samples);
    assert!(samples.iter().all(|sample| *sample == 0.0));
    play.start_world().unwrap();
    for tenth in 0..50 {
        play.advance_to(Duration::from_millis(tenth * 100));
    }
    // The theme file starts with 1.8 seconds of rest.
    let mut samples = vec![0.0; 22050 * 3];
    play.mix_audio(&mut samples);
    assert!(
        samples.iter().any(|sample| *sample != 0.0),
        "the theme plays"
    );
}

/// Ctrl+N, Ctrl+R and Ctrl+L ask first while a game runs: N keeps the world, S makes the
/// new one.
/// A replay keeps the goal of the world (105 in the first world).
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_new_world_and_a_replay_ask_before_they_change_the_world() {
    let mut run = Run::new();
    run.wait(3000);
    run.play.new_world_command(run.time);
    run.tap_key(KeyCode::Escape);
    run.key(KeyCode::KeyN, Change::Down);
    assert_eq!(run.play.take_log(), Vec::<String>::new(), "no new world");
    run.key(KeyCode::KeyN, Change::Up);
    run.play.new_world_command(run.time);
    run.key(KeyCode::KeyS, Change::Down);
    let log = run.play.take_log();
    assert!(log[0].starts_with("new world: seed"), "{log:?}");
    run.key(KeyCode::KeyS, Change::Up);
    run.wait(3000);
    run.play.replay_story_command(run.time);
    run.key(KeyCode::KeyS, Change::Down);
    let log = run.play.take_log();
    assert!(log[0].starts_with("replay: goal puzzle"), "{log:?}");
    assert!(log[1].starts_with("new world: seed"), "{log:?}");
    run.key(KeyCode::KeyS, Change::Up);
}

/// The thumbnail of a save (decision 76): the game area now, and the same game area from
/// the world file.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_world_file_gives_the_picture_of_its_game_area() {
    let mut run = Run::new();
    run.wait(3000);
    let now = run.play.game_area_picture().expect("a game area");
    assert_eq!((now.width, now.height), (288, 288));
    let bytes = run.play.world_file_now().expect("a world file");
    let saved = run
        .play
        .world_file_picture(&bytes)
        .expect("the picture of the file");
    // The animated colors and the sprites can differ from the live game.
    let same = saved
        .pixels
        .chunks(3)
        .zip(now.pixels.chunks(3))
        .filter(|(a, b)| a == b)
        .count();
    assert!(
        same * 10 > 288 * 288 * 9,
        "the file shows the game area that it saved: {same} same pixels"
    );
    assert_eq!(run.play.world_file_picture(b"not a world"), None);
}

/// The save picker labels a save with the size and the solved puzzles of its world.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_world_file_gives_its_size_and_puzzles() {
    let mut run = Run::new();
    run.wait(3000);
    let bytes = run.play.world_file_now().expect("a world file");
    let summary = run.play.world_file_summary(&bytes).expect("a summary");
    assert!(matches!(summary.world_size, Some(1..=3)), "{summary:?}");
    assert!(
        summary.puzzles > 0 && summary.solved <= summary.puzzles,
        "{summary:?}"
    );
    assert_eq!(run.play.world_file_summary(b"not a world"), None);
}

/// Yoda Stories starts on Dagobah, which has no puzzles: a reader counts those of the planet.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_reader_counts_the_puzzles_of_the_planet_from_dagobah() {
    let files = da_test_data::YODA_ENGLISH;
    let [data, program] = [files.data, files.program].map(|name| files.read(name));
    let game = || GameData::from_bytes(&data, &program).expect("game data");
    let mut play = Play::new(game(), 0);
    play.start_world().expect("a world");
    let saved = (1..2000).find_map(|step| {
        play.advance_to(Duration::from_millis(step * 20));
        play.world_file_now()
    });
    let saved = saved.expect("a world file");
    let reader = da_frontend::SaveReader::new(game());
    let summary = reader.summary(&saved).expect("a summary");
    assert!(summary.puzzles > 0 && summary.solved == 0, "{summary:?}");
    assert!(matches!(summary.world_size, Some(1..=3)), "{summary:?}");
    assert!(reader.picture(&saved).is_some());
}

/// "Guardar Mundo" asks the front end to save the world file. A world file opens the game
/// again, another file shows string `0xE008`.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_world_saves_and_opens_again() {
    let mut run = Run::new();
    run.wait(3000);
    let hero = run.hero();
    run.play.save_world_command(run.time);
    let requests = run.play.take_requests();
    let [da_frontend::Request::SaveWorld { name, bytes }] = requests.as_slice() else {
        panic!("one save request: {requests:?}");
    };
    assert_eq!(*name, "SAVEGAME.WLD");
    assert!(bytes.starts_with(b"INDYSAV44"));
    // The file that a page keeps for a reload opens the game in a new program.
    let kept = run.play.world_file_now().expect("a file now");
    let mut reload = Run {
        play: Play::new(load(), 0),
        time: Duration::ZERO,
        texts: Vec::new(),
    };
    reload.play.open_world(&kept, reload.time);
    reload.wait(100);
    assert_eq!(reload.hero(), hero);
    run.play.take_log();

    run.tap_key(KeyCode::ArrowRight);
    run.wait(1000);
    run.play.open_world(b"not a world", run.time);
    let log = run.play.take_log();
    assert_eq!(log, ["Abrir Mundo: the file is not a world file"]);
    run.tap_key(KeyCode::Enter);

    run.play.open_world(bytes, run.time);
    let log = run.play.take_log();
    assert!(log[0].starts_with("Abrir Mundo: zone "), "{log:?}");
    run.wait(3000);
    assert_eq!(run.hero(), hero, "the hero is back where the file has it");
}

/// The world file of "Guardar Mundo" is the world file of the original, then an extension block
/// with the journal. "Abrir Mundo" puts the journal back. The world file of the original
/// (the file without the block) opens with an empty journal. A damaged block opens the
/// world from the original data, and the log tells why.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_world_file_keeps_the_journal() {
    use da_formats::save_extension::{self, ChunkId, ExtensionError};
    let mut run = Run::new();
    run.wait(3000);
    let journal = "DA-JOURNAL 2\n0\t0\t120\t\thero\t0\t\t\tHola\n";
    run.play.load_journal(journal).unwrap();
    assert!(!run.play.opened_without_journal(), "a new game");
    run.play.save_world_command(run.time);
    let requests = run.play.take_requests();
    let [da_frontend::Request::SaveWorld { name, bytes }] = requests.as_slice() else {
        panic!("one save request: {requests:?}");
    };
    assert_eq!(*name, "SAVEGAME.WLD");
    let file = save_extension::split(bytes);
    assert!(file.original.starts_with(b"INDYSAV44"));
    let extension = file.extension.clone().unwrap().unwrap();
    assert_eq!(extension.get(ChunkId::JOURNAL), Some(journal.as_bytes()));

    let open = |run: &mut Run, bytes: &[u8]| {
        run.play.take_log();
        run.play.open_world(bytes, run.time);
        let log = run.play.take_log();
        assert!(log[0].starts_with("Abrir Mundo: zone "), "{log:?}");
        run.wait(3000);
        (
            log,
            run.play.journal_text(),
            run.play.opened_without_journal(),
        )
    };
    let (log, text, no_journal) = open(&mut run, bytes);
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(text, journal);
    assert!(!no_journal);

    let (log, text, no_journal) = open(&mut run, file.original);
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(text, "DA-JOURNAL 2\n", "a new world clears the journal");
    assert!(no_journal, "a file of the original has no journal");

    let mut damaged = bytes.clone();
    let last_payload_byte = damaged.len() - 17;
    damaged[last_payload_byte] ^= 0xFF;
    let (log, text, no_journal) = open(&mut run, &damaged);
    assert!(no_journal, "a damaged block gives no journal");
    let error = ExtensionError::BadChecksum;
    assert_eq!(
        log[1..],
        [format!(
            "Abrir Mundo: only the original data loads: {error}"
        )]
    );
    assert_eq!(text, "DA-JOURNAL 2\n");
}

/// A new world over a game: the rings close the play area in 5 passes of 100 ms, the game
/// waits, then the new world starts.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_new_world_closes_the_view_first() {
    let mut run = Run::new();
    run.wait(3000);
    run.play.new_world_command(run.time);
    run.key(KeyCode::KeyS, Change::Down);
    let start = run.time;
    run.play.advance_to(start);
    assert_eq!(run.play.status(), "world start");
    let center = |run: &Run| {
        let picture = run.play.play_area(false).unwrap();
        let at = (144 * picture.width + 144) * 4;
        picture.rgba[at..at + 3].to_vec()
    };
    let corner = |run: &Run| {
        let picture = run.play.play_area(false).unwrap();
        let at = (2 * picture.width + 2) * 4;
        picture.rgba[at..at + 3].to_vec()
    };
    assert_eq!(corner(&run), [0, 0, 0], "pass 0 covers the edge ring");
    assert_ne!(center(&run), [0, 0, 0], "pass 0 leaves the center");
    run.play.advance_to(start + Duration::from_millis(450));
    assert_eq!(run.play.status(), "world start");
    assert_eq!(center(&run), [0, 0, 0], "pass 4 covers the center");
    run.play.advance_to(start + Duration::from_millis(500));
    assert!(
        run.play.status().starts_with("zone "),
        "{}",
        run.play.status()
    );
}

/// Each speaker of the speaker list of answer A50 (the tiles and characters that say a
/// text of a zone script or of a gate puzzle) has a name in the journal.
#[test]
#[ignore = "needs the original game files in binary/"]
fn every_speaker_has_a_name() {
    const TILES: [u16; 50] = [
        154, 180, 229, 447, 458, 459, 460, 461, 462, 484, 485, 486, 487, 488, 489, 490, 491, 492,
        493, 495, 533, 534, 535, 536, 537, 539, 540, 541, 542, 543, 562, 585, 688, 689, 691, 758,
        791, 893, 898, 900, 1005, 1026, 1046, 1050, 1062, 1101, 1102, 1103, 1105, 1120,
    ];
    const CHARACTERS: [(u16, &str); 2] = [(12, "Bandido"), (25, "Oficial")];
    let game = load();
    let unnamed: Vec<u16> = TILES
        .into_iter()
        .filter(|&tile| speaker_name(&game, Speaker::Tile(tile)).is_none())
        .collect();
    assert_eq!(unnamed, [], "tiles with no name");
    for (tile, name) in [
        (495, "Bandido"),
        (758, "Gabriela"),
        (585, "José"),
        (462, "Marcus Brody"),
        (791, "Marcus Brody"),
        (794, "Marcus Brody"),
        (689, "Soldado"),
        (691, "Soldado"),
        (898, "Forajido"),
        (1050, "Forajido"),
        (1103, "Oficial"),
        (1105, "Oficial"),
    ] {
        assert_eq!(
            speaker_name(&game, Speaker::Tile(tile)).as_deref(),
            Some(name),
            "tile {tile}"
        );
    }
    for (character, name) in CHARACTERS {
        assert_eq!(
            speaker_name(&game, Speaker::Character(character)).as_deref(),
            Some(name),
            "character {character}"
        );
    }
}

/// Puzzle 111 is `MarcusGO`: in the journal the hero says its "extra" text and Schlossberg its
/// "offer" text (answer A50).
#[test]
#[ignore = "needs the original game files in binary/"]
fn puzzle_111_has_the_desk_texts_of_marcusgo() {
    let game = load();
    let puzzle = &game.puzzles[&111];
    assert!(puzzle.extra.starts_with("Oh-oh"), "{}", puzzle.extra);
    assert!(
        puzzle.offer.starts_with("Marcus no está aquí"),
        "{}",
        puzzle.offer
    );
    assert_eq!(game.tile_names[&484], "Schlossberg");
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_check_takes_the_original_files_and_refuses_damaged_ones() {
    let root = da_test_data::INDY_SPANISH.folder();
    let mut checked = 0;
    for entry in std::fs::read_dir(root).expect("the folder").flatten() {
        let name = entry.file_name().into_string().expect("a name");
        let bytes = std::fs::read(entry.path()).expect("original game file");
        if let Some(valid) = da_frontend::check_game_file(&name, &bytes) {
            assert!(valid, "{name}");
            let half = &bytes[..bytes.len() / 2];
            assert_eq!(
                da_frontend::check_game_file(&name, half),
                Some(false),
                "{name}"
            );
            checked += 1;
        }
    }
    assert_eq!(
        checked, 24,
        "the data, the program, the help, 15 sounds and 6 tunes"
    );
}

/// The speakers of Yoda Stories have a name in each language, and a person from the back speaks
/// as the person from the front.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_speakers_of_yoda_stories_have_a_name() {
    const TILES: [u16; 40] = [
        1054, 1059, 1060, 1065, 1066, 1068, 1070, 1169, 1211, 1213, 1214, 1218, 1601, 1604, 1605,
        1606, 1615, 1723, 1730, 1767, 1768, 1770, 1771, 1785, 1786, 1803, 1819, 1837, 1839, 1840,
        1841, 1886, 1916, 1981, 1982, 1993, 780, 792, 793, 796,
    ];
    for edition in da_test_data::YODA {
        let game =
            GameData::from_bytes(&edition.read(edition.data), &edition.read(edition.program))
                .expect("game data");
        for tile in TILES {
            let name = speaker_name(&game, Speaker::Tile(tile)).unwrap_or_default();
            assert!(!name.is_empty(), "{edition:?}: tile {tile}");
        }
        for (side, front) in [(1604, 1213), (1767, 1353), (1916, 788), (1993, 780)] {
            assert_eq!(
                speaker_name(&game, Speaker::Tile(side)),
                speaker_name(&game, Speaker::Tile(front))
            );
        }
        let play = Play::new(game, 0);
        for word in ["DROID", "ANDROIDE", "DROIDE", "DROÏDE", "ANDRÓIDE"] {
            assert_eq!(play.mention_named(word), None, "{edition:?}: {word}");
        }
    }
}

/// The names that the user approved for the Spanish edition.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_droids_of_the_spanish_yoda_stories_have_their_corrected_names() {
    let edition = da_test_data::YODA_SPANISH;
    let game = GameData::from_bytes(&edition.read(edition.data), &edition.read(edition.program))
        .expect("game data");
    for (tile, name) in [
        (792, "Droide Sonda de las nieves"),
        (793, "Droide Sonda del desierto"),
        (796, "Droide mina"),
        (1280, "Droide IP-8"),
        (1281, "Androide camarero"),
        (1768, "Droide herramienta"),
        (1785, "Androide"),
        (1786, "Droide"),
    ] {
        assert_eq!(
            speaker_name(&game, Speaker::Tile(tile)).as_deref(),
            Some(name)
        );
    }
}

/// The texts write an item as the inventory does ("Thanks for the Beamdrill."), but a usual
/// word of the language is not an item.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_texts_name_items_as_the_inventory_does() {
    let tile = |edition: da_test_data::Edition, name: &str| {
        let game =
            GameData::from_bytes(&edition.read(edition.data), &edition.read(edition.program))
                .expect("game data");
        let play = Play::new(game, 0);
        let mut written = play.written_names().iter();
        written
            .find(|item| item.names.iter().any(|other| other == name))
            .map(|item| item.tile)
    };
    for (edition, name, expected) in [
        (da_test_data::INDY_ENGLISH, "Aztec Sword", Some(457)),
        (da_test_data::INDY_SPANISH, "Calendario de Roca", Some(439)),
        (da_test_data::INDY_SPANISH, "Cráneo de Cristal", Some(451)),
        (da_test_data::YODA_ENGLISH, "Beamdrill", Some(457)),
        (da_test_data::YODA_GERMAN, "Strahlenbohrer", Some(457)),
        (da_test_data::YODA_GERMAN, "Schlüssel", None),
        (da_test_data::YODA_FRENCH, "Passe", None),
        (da_test_data::YODA_PORTUGUESE, "Chave Magnética", Some(1231)),
        (da_test_data::YODA_JAPANESE, "コムリンク", Some(503)),
        (da_test_data::YODA_JAPANESE, "鍵", None),
    ] {
        assert_eq!(tile(edition, name), expected, "{edition:?}: {name}");
    }
}
