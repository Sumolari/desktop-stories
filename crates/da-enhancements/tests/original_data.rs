//! Checks of the data files against the original game data. These tests need the original
//! game files, so they are ignored by default. Put the files in `binary/` and run
//! `cargo test -- --ignored`.

use da_enhancements::{DeskSpeaker, of};
use da_formats::GameData;

/// The game in each language that has data files.
fn games() -> [GameData; 2] {
    da_test_data::INDY.map(|edition| {
        GameData::from_bytes(&edition.read(edition.data), &edition.read(edition.program))
            .expect("game data")
    })
}

/// Kind 1 of a puzzle (the low half of its kind): a lock puzzle.
const LOCK: u32 = 1;

fn yoda_games() -> impl Iterator<Item = GameData> {
    da_test_data::YODA.into_iter().map(|edition| {
        GameData::from_bytes(&edition.read(edition.data), &edition.read(edition.program))
            .expect("game data")
    })
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn every_tile_character_and_puzzle_of_the_files_exists() {
    for game in games().into_iter().chain(yoda_games()) {
        let data = of(&game);
        let tile = |number: u16| usize::from(number) < game.tiles.len();
        let speakers = &data.speakers;
        assert!(speakers.hero_tiles.iter().all(|&number| tile(number)));
        assert!(data.tile_names.iter().all(|named| tile(named.tile)));
        assert!(
            speakers
                .speaks_as
                .iter()
                .all(|alias| tile(alias.tile) && tile(alias.speaks_as))
        );
        assert!(speakers.invisible_tiles.iter().all(|&number| tile(number)));
        for cell in &speakers.cell_speakers {
            assert!(tile(cell.speaks_as));
            assert!(
                game.zones[usize::from(cell.zone)]
                    .cell(cell.x, cell.y)
                    .is_some()
            );
        }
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
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn every_lock_puzzle_has_texts_and_only_lock_puzzles_have_them() {
    for game in games() {
        let data = of(&game);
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
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn every_other_item_name_is_of_an_item_and_is_not_its_tile_name() {
    for game in games().into_iter().chain(yoda_games()) {
        for item in &of(&game).item_names.others {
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
}

/// Each edition writes the names of the people in its own way: the name of the tile is one of the
/// written names.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_written_names_of_yoda_stories_have_the_data_name_of_their_tile() {
    for game in yoda_games() {
        for person in &of(&game).speakers.written_names {
            let name = &game.tile_names[&person.tile];
            assert!(person.names.contains(name), "{:?}: {name}", game.language);
        }
    }
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn each_text_correction_changes_its_text_and_no_other() {
    for mut game in yoda_games() {
        let original = game.clone();
        da_enhancements::correct_texts(&mut game);
        let mut changed = Vec::new();
        for (&zone, actions) in &game.actions {
            for (number, action) in actions.iter().enumerate() {
                if *action != original.actions[&zone][number] {
                    changed.push((zone, number));
                }
            }
        }
        let corrections = &of(&game).text_corrections;
        let expected: Vec<(u16, usize)> = corrections
            .iter()
            .map(|correction| (correction.zone, correction.action))
            .collect();
        assert_eq!(changed, expected, "{:?}", game.language);
        for correction in corrections {
            let action = &game.actions[&correction.zone][correction.action];
            let has = |words: &str| action.instructions.iter().any(|c| c.text.contains(words));
            assert!(has(&correction.to) && !has(&correction.from));
        }
    }
}
