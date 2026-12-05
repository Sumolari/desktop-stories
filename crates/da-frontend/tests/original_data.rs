//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::path::Path;

use da_formats::GameData;
use da_frontend::Play;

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
