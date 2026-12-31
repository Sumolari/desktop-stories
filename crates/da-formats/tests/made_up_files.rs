//! Reads the made-up game files, and checks their writer with the original files.

use std::ops::Range;

use da_formats::daw::{Container, Tag};

use da_formats::szdd;
use da_formats::{GameData, GameKind, LoadError};
use da_test_files::{indy, write, yoda};

/// The sections with names. The original has bytes that nothing uses after the end of each
/// name.
const SECTIONS_WITH_NAMES: [Tag; 5] = [
    Tag::CHARACTERS,
    Tag::TILE_NAMES,
    Tag::ZONE_NAMES,
    Tag::PUZZLE_NAMES,
    Tag::ACTION_NAMES,
];

#[test]
fn the_reader_gives_the_made_up_games() {
    same_game(&indy::game(), &indy::data_file(), &indy::program_file());
    same_game(&yoda::game(), &yoda::data_file(), &yoda::program_file());
}

#[test]
fn files_of_different_games_are_an_error() {
    let read = GameData::from_bytes(&yoda::data_file(), &indy::program_file());
    assert!(matches!(read, Err(LoadError::Mixed)));
}

fn same_game(game: &GameData, data_file: &[u8], program_file: &[u8]) {
    let read = GameData::from_bytes(data_file, program_file).unwrap();
    assert_eq!(read.kind, game.kind);
    assert_eq!(read.language, game.language);
    assert_eq!(read.palette, game.palette);
    assert_eq!(read.startup_image, game.startup_image);
    assert_eq!(read.tiles, game.tiles);
    assert_eq!(read.zones, game.zones);
    assert_eq!(read.tile_names, game.tile_names);
    assert_eq!(read.name_forms, game.name_forms);
    assert_eq!(read.zone_names, game.zone_names);
    assert_eq!(read.puzzle_names, game.puzzle_names);
    assert_eq!(read.action_names, game.action_names);
    assert_eq!(read.hotspots, game.hotspots);
    assert_eq!(read.zone_extras, game.zone_extras);
    assert_eq!(read.characters, game.characters);
    assert_eq!(read.sounds, game.sounds);
    assert_eq!(read.puzzles, game.puzzles);
    assert_eq!(read.actions, game.actions);
    assert_eq!(read.strings, game.strings);
    assert_eq!(read.bananas_text, game.bananas_text);
}

/// A section that ends too early gives an error, not a panic or a wrong game.
#[test]
fn a_section_that_ends_too_early_is_an_error() {
    for game in [indy::game(), yoda::game()] {
        sections_that_end_too_early(&game);
    }
}

fn sections_that_end_too_early(game: &GameData) {
    let sections = write::sections(game);
    GameData::check_data(&write::container(game.kind, &sections)).unwrap();
    for (index, (tag, data)) in sections.iter().enumerate() {
        // Each part of the name forms is a correct section.
        if *tag == Tag::TILE_GENDERS {
            continue;
        }
        for len in [0, 1, data.len() / 2, data.len() - 1] {
            // The tiles are records of one size: half of them is a correct section.
            if *tag == Tag::TILES && len != data.len() - 1 {
                continue;
            }
            let mut damaged = sections.clone();
            damaged[index].1.truncate(len);
            let read = GameData::check_data(&write::container(game.kind, &damaged));
            assert!(read.is_err(), "{tag} with {len} bytes");
        }
    }
}

#[test]
fn a_file_without_one_of_its_sections_is_an_error() {
    for game in [indy::game(), yoda::game()] {
        let sections = write::sections(&game);
        for index in 0..sections.len() {
            let mut others = sections.clone();
            let (tag, _) = others.remove(index);
            let read = GameData::check_data(&write::container(game.kind, &others));
            // The English and Dutch files of Yoda Stories have no name forms.
            assert_eq!(read.is_ok(), tag == Tag::TILE_GENDERS, "no {tag}");
        }
    }
}

/// The writer gives the bytes of the original files, so a file that it makes for the
/// made-up game has the same form. The writer leaves out `TGEN` when the reader found no name
/// forms in it: the Japanese file has none, and the reader does not use it for Indiana Jones.
#[test]
#[ignore = "needs the original game files"]
fn the_writer_gives_the_bytes_of_the_original_files() {
    std::thread::scope(|scope| {
        for edition in da_test_data::INDY.into_iter().chain(da_test_data::YODA) {
            scope.spawn(move || compare_with_the_original(&edition));
        }
    });
}

fn compare_with_the_original(edition: &da_test_data::Edition) {
    let packed = edition.read(edition.data);
    let program = edition.read(edition.program);
    let file = szdd::expand_if_packed(&packed).unwrap();
    let original = Container::parse(&file).unwrap();
    let game = GameData::from_bytes(&packed, &program).unwrap();
    let written = write::sections(&game);
    let folder = edition.folder();
    let folder = folder.display();
    let read_sections = original
        .sections
        .iter()
        .filter(|section| section.tag != Tag::TILE_GENDERS || !game.name_forms.is_empty());
    assert!(
        read_sections
            .clone()
            .map(|section| section.tag)
            .eq(written.iter().map(|(tag, _)| *tag)),
        "the tags of {folder}"
    );
    for ((tag, data), section) in written.iter().zip(read_sections) {
        let what = format!("{tag} of {folder}");
        assert_eq!(data.len(), section.data.len(), "the length of {what}");
        let not_read = bytes_not_read(game.kind, *tag, data);
        let difference = (0..data.len()).find(|&at| {
            data[at] != section.data[at]
                && !not_read.iter().any(|range| range.contains(&at))
                && !is_after_a_name(*tag, data, at)
                && !is_other_form(game.kind, *tag, data[at], section.data[at])
        });
        assert_eq!(difference, None, "the first different byte of {what}");
    }
    let empty = write::container(game.kind, &[]);
    let (start, end) = empty.split_at(8);
    assert!(file.starts_with(start) && file.ends_with(end));

    let again = GameData::from_bytes(&write::data_file(&game), &program).unwrap();
    assert_eq!(again.actions, game.actions, "the scripts of {folder}");
    assert_eq!(again.name_forms, game.name_forms, "the names of {folder}");
}

fn is_after_a_name(tag: Tag, data: &[u8], at: usize) -> bool {
    SECTIONS_WITH_NAMES.contains(&tag) && data[at] == 0 && at > 0 && data[at - 1] == 0
}

/// Values of Yoda Stories that the reader treats as one: two pairs of script commands, and the
/// name form of two tiles that is not a form.
fn is_other_form(kind: GameKind, tag: Tag, written: u8, original: u8) -> bool {
    kind == GameKind::Yoda
        && match tag {
            Tag::ZONES => matches!((written, original), (10, 34) | (0, 15)),
            Tag::TILE_GENDERS => written == 0 && original > 2,
            _ => false,
        }
}

/// The fields of Yoda Stories that the reader does not keep: in a puzzle, the class of the
/// second item, and the second item when the puzzle is not a goal; in a character, a tile and a
/// number.
fn bytes_not_read(kind: GameKind, tag: Tag, data: &[u8]) -> Vec<Range<usize>> {
    const GOAL: u8 = 3;
    let mut ranges = Vec::new();
    if kind != GameKind::Yoda || ![Tag::PUZZLES, Tag::CHARACTERS].contains(&tag) {
        return ranges;
    }
    let mut at = 0;
    while data[at..at + 2] != [0xFF, 0xFF] {
        let content = at + 10;
        let len = u32::from_le_bytes(*data[at + 6..].first_chunk().unwrap());
        at = content + usize::try_from(len).unwrap();
        if tag == Tag::CHARACTERS {
            ranges.push(content + 20..content + 26);
        } else {
            ranges.push(content + 8..content + 12);
            if data[content] != GOAL {
                ranges.push(at - 2..at);
            }
        }
    }
    ranges
}
