//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::path::Path;
use std::time::Duration;

use da_formats::GameData;
use da_frontend::Play;
use da_input::{Change, Device, KeyCode, PointerAction, PointerEvent};

fn load() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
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

/// A game in the first new world (seed 1), and the front-end clock.
struct Run {
    play: Play,
    time: Duration,
    texts: Vec<String>,
}

impl Run {
    fn new() -> Self {
        let mut play = Play::new(load(), 0);
        play.start_world().unwrap();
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
