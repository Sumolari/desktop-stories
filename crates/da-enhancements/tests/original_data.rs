//! Checks of the data files against the original game data. These tests need the original
//! game files, so they are ignored by default. Put the files in `binary/` and run
//! `cargo test -- --ignored`.

use std::path::Path;

use da_enhancements::{DeskSpeaker, original};
use da_formats::GameData;

fn load() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).expect("game data")
}

/// Kind 1 of a puzzle (the low half of its kind): a lock puzzle.
const LOCK: u32 = 1;

#[test]
#[ignore = "needs the original game files in binary/"]
fn every_tile_character_and_puzzle_of_the_files_exists() {
    let game = load();
    let data = original();
    let tile = |number: u16| usize::from(number) < game.tiles.len();
    let speakers = &data.speakers;
    assert!(speakers.hero_tiles.iter().all(|&number| tile(number)));
    assert!(speakers.tile_names.iter().all(|named| tile(named.tile)));
    assert!(
        speakers
            .speaks_as
            .iter()
            .all(|alias| tile(alias.tile) && tile(alias.speaks_as))
    );
    for character in &speakers.character_speaks_as {
        assert!(tile(character.speaks_as));
        assert!(
            game.characters
                .values()
                .any(|data| data.name == character.character)
        );
    }
    for desk in &speakers.goal_desk {
        assert!(game.puzzles.contains_key(&desk.puzzle));
        for speaker in [desk.extra, desk.offer] {
            if let DeskSpeaker::Tile(number) = speaker {
                assert!(tile(number));
            }
        }
    }
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn every_lock_puzzle_has_texts_and_only_lock_puzzles_have_them() {
    let game = load();
    let data = original();
    let locks: Vec<u16> = game
        .puzzles
        .iter()
        .filter(|(_, puzzle)| puzzle.kind == LOCK)
        .map(|(&number, _)| number)
        .collect();
    assert_eq!(locks.len(), 49);
    for number in &locks {
        let texts = data.lock(*number).expect("texts for each lock puzzle");
        let puzzle = &game.puzzles[number];
        assert!(puzzle.request.is_empty() && puzzle.thanks.is_empty());
        assert!(!texts.request.is_empty() && !texts.thanks.is_empty());
    }
    assert_eq!(data.locks.len(), locks.len());
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn every_other_item_name_is_of_an_item_and_is_not_its_tile_name() {
    let game = load();
    for item in &original().item_names {
        let tile = &game.tiles[usize::from(item.tile)];
        assert_ne!(
            tile.flags & da_formats::tile::flags::ITEM,
            0,
            "{}",
            item.name
        );
        let tile_name = game.tile_names[&item.tile].to_uppercase();
        assert_ne!(tile_name, item.name);
    }
}
