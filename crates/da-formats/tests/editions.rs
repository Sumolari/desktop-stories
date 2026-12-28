//! Checks of all editions of the two games. They need the original game files, so they are
//! ignored by default (see `da-test-data`).

use da_formats::language::TextLanguage;
use da_formats::opcode::instructions as i;
use da_formats::puzzle::Puzzle;
use da_formats::zone::Zone;
use da_formats::zone_extras::ZoneExtras;
use da_formats::{GameData, GameKind, LoadError};
use da_test_data::{
    Edition, INDY_ENGLISH, INDY_SPANISH, YODA_DUTCH, YODA_ENGLISH, YODA_FRENCH, YODA_GERMAN,
    YODA_JAPANESE, YODA_PORTUGUESE, YODA_SPANISH,
};

fn load(edition: &Edition) -> GameData {
    GameData::from_bytes(&edition.read(edition.data), &edition.read(edition.program)).unwrap()
}

#[test]
#[ignore = "needs the original game files"]
fn the_program_of_the_first_game_has_the_bananas_text() {
    for edition in [INDY_ENGLISH, INDY_SPANISH] {
        let text = load(&edition).bananas_text.unwrap();
        assert!(text.starts_with("Ugh."), "{text}");
    }
}

#[test]
#[ignore = "needs the original game files"]
fn the_program_tells_the_game_and_the_language() {
    for (edition, kind, language) in [
        (INDY_ENGLISH, GameKind::Indy, TextLanguage::English),
        (INDY_SPANISH, GameKind::Indy, TextLanguage::Spanish),
        (YODA_SPANISH, GameKind::Yoda, TextLanguage::Spanish),
        (YODA_JAPANESE, GameKind::Yoda, TextLanguage::Japanese),
        (YODA_ENGLISH, GameKind::Yoda, TextLanguage::English),
        (YODA_GERMAN, GameKind::Yoda, TextLanguage::German),
        (YODA_FRENCH, GameKind::Yoda, TextLanguage::French),
        // The files for the Netherlands have English texts.
        (YODA_DUTCH, GameKind::Yoda, TextLanguage::English),
        (YODA_PORTUGUESE, GameKind::Yoda, TextLanguage::Portuguese),
    ] {
        let game = load(&edition);
        assert_eq!(game.kind, kind);
        assert_eq!(game.language, Some(language));
        assert_eq!(
            GameData::check_data(&edition.read(edition.data)).unwrap(),
            kind
        );
        assert_eq!(
            GameData::check_program(&edition.read(edition.program)).unwrap(),
            kind
        );
        assert!((0xE000..=0xE01C).all(|number| game.strings.contains_key(&number)));
    }
}

#[test]
#[ignore = "needs the original game files"]
fn files_of_different_games_do_not_load() {
    let data = INDY_SPANISH.read(INDY_SPANISH.data);
    let program = YODA_SPANISH.read(YODA_SPANISH.program);
    assert!(matches!(
        GameData::from_bytes(&data, &program),
        Err(LoadError::Mixed)
    ));
}

/// The editions of one game have the same world and different texts. Some editions of Yoda
/// Stories have small corrections: two moved hotspots, two characters fewer, some script steps.
#[test]
#[ignore = "needs the original game files"]
fn the_editions_of_a_game_have_the_same_world() {
    let shape = |zone: &Zone| (zone.width, zone.height, zone.kind);
    let without_places = |game: &GameData| {
        let mut hotspots = game.hotspots.clone();
        for hotspot in hotspots.values_mut().flatten() {
            (hotspot.x, hotspot.y) = (0, 0);
        }
        hotspots
    };
    let without_characters = |game: &GameData| -> Vec<ZoneExtras> {
        let mut extras = game.zone_extras.clone();
        for zone in &mut extras {
            zone.characters.clear();
            zone.zax4_value = 1;
        }
        extras
    };
    let without_texts = |puzzle: &Puzzle| (puzzle.kind, puzzle.item_class, puzzle.item);
    for [one, other] in [
        [INDY_ENGLISH, INDY_SPANISH],
        [YODA_SPANISH, YODA_JAPANESE],
        [YODA_SPANISH, YODA_ENGLISH],
        [YODA_SPANISH, YODA_GERMAN],
        [YODA_SPANISH, YODA_FRENCH],
        [YODA_SPANISH, YODA_DUTCH],
        [YODA_SPANISH, YODA_PORTUGUESE],
    ] {
        let (one, other) = (load(&one), load(&other));
        // Some tiles are pictures of texts, so the tiles of some cells differ.
        assert!(
            one.zones
                .iter()
                .map(shape)
                .eq(other.zones.iter().map(shape))
        );
        assert_eq!(without_places(&one), without_places(&other));
        assert_eq!(without_characters(&one), without_characters(&other));
        assert_eq!(one.characters, other.characters);
        assert!(one.tile_names.keys().eq(other.tile_names.keys()));
        assert!(
            one.puzzles
                .values()
                .map(without_texts)
                .eq(other.puzzles.values().map(without_texts))
        );
        assert_ne!(one.puzzles, other.puzzles);
    }
}

#[test]
#[ignore = "needs the original game files"]
fn the_arguments_of_the_yoda_scripts_are_in_the_shared_order() {
    let game = load(&YODA_SPANISH);
    assert_eq!(game.zones.len(), 658);
    let tiles = i16::try_from(game.tiles.len()).unwrap();
    for (&zone, actions) in &game.actions {
        let map = &game.zones[usize::from(zone)];
        let inside = |x: i16, y: i16| {
            usize::try_from(x).is_ok_and(|x| x < map.width)
                && usize::try_from(y).is_ok_and(|y| y < map.height)
        };
        for command in actions.iter().flat_map(|action| &action.instructions) {
            let [a0, a1, a2, a3, _] = command.arguments;
            let plausible = match command.opcode {
                i::PLACE_TILE => {
                    inside(a0, a1) && (0..3).contains(&a2) && (-1..tiles).contains(&a3)
                }
                i::REMOVE_TILE => inside(a0, a1) && (0..3).contains(&a2),
                i::DRAW_TILE_OVER => inside(a0, a1) && (-1..tiles).contains(&a2),
                i::PLAY_SOUND => usize::try_from(a0).is_ok_and(|a0| a0 < game.sounds.len()),
                i::TAKE_ITEM_AT => (-1..tiles).contains(&a0) && inside(a1, a2),
                i::CHANGE_ZONE => usize::try_from(a0).is_ok_and(|a0| a0 < game.zones.len()),
                i::HERO_SAYS | i::CHARACTER_SAYS => !command.text.is_empty(),
                _ => true,
            };
            assert!(plausible, "zone {zone}: {command:?}");
        }
    }
}
