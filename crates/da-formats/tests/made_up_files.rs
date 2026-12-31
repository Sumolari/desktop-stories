//! Reads the made-up game files, and checks their writer with the original files.

use da_formats::GameData;
use da_formats::daw::{Container, Tag};
use da_formats::szdd;
use da_test_files::{indy, write};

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
fn the_reader_gives_the_made_up_game() {
    let game = indy::game();
    let read = GameData::from_bytes(&indy::data_file(), &indy::program_file()).unwrap();
    assert_eq!(read.kind, game.kind);
    assert_eq!(read.language, game.language);
    assert_eq!(read.palette, game.palette);
    assert_eq!(read.startup_image, game.startup_image);
    assert_eq!(read.tiles, game.tiles);
    assert_eq!(read.zones, game.zones);
    assert_eq!(read.tile_names, game.tile_names);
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
    let sections = write::sections(&indy::game());
    GameData::check_data(&write::container(&sections)).unwrap();
    for (index, (tag, data)) in sections.iter().enumerate() {
        for len in [0, 1, data.len() / 2, data.len() - 1] {
            // The tiles are records of one size: half of them is a correct section.
            if *tag == Tag::TILES && len != data.len() - 1 {
                continue;
            }
            let mut damaged = sections.clone();
            damaged[index].1.truncate(len);
            let read = GameData::check_data(&write::container(&damaged));
            assert!(read.is_err(), "{tag} with {len} bytes");
        }
    }
}

#[test]
fn a_file_without_one_of_its_sections_is_an_error() {
    let sections = write::sections(&indy::game());
    for index in 0..sections.len() {
        let mut others = sections.clone();
        let (tag, _) = others.remove(index);
        let read = GameData::check_data(&write::container(&others));
        assert!(read.is_err(), "no {tag}");
    }
}

/// The writer gives the bytes of the original files, so a file that it makes for the
/// made-up game has the same form. The Spanish file has also `TGEN`, which the reader does not
/// use for this game.
#[test]
#[ignore = "needs the original game files"]
fn the_writer_gives_the_bytes_of_the_original_files() {
    for edition in da_test_data::INDY {
        let packed = edition.read(edition.data);
        let file = szdd::expand_if_packed(&packed).unwrap();
        let original = Container::parse(&file).unwrap();
        let game = GameData::from_bytes(&packed, &edition.read(edition.program)).unwrap();
        let written = write::sections(&game);
        let read_sections = original
            .sections
            .iter()
            .filter(|section| section.tag != Tag::TILE_GENDERS);
        assert!(
            read_sections
                .clone()
                .map(|section| section.tag)
                .eq(written.iter().map(|(tag, _)| *tag)),
            "the tags of {}",
            edition.folder().display()
        );
        for ((tag, data), section) in written.iter().zip(read_sections) {
            let what = format!("{tag} of {}", edition.folder().display());
            assert_eq!(data.len(), section.data.len(), "the length of {what}");
            let difference = (0..data.len()).find(|&at| {
                let is_after_a_name = SECTIONS_WITH_NAMES.contains(tag)
                    && data[at] == 0
                    && at > 0
                    && data[at - 1] == 0;
                data[at] != section.data[at] && !is_after_a_name
            });
            assert_eq!(difference, None, "the first different byte of {what}");
        }
        let empty = write::container(&[]);
        let (start, end) = empty.split_at(8);
        assert!(file.starts_with(start) && file.ends_with(end));
    }
}
