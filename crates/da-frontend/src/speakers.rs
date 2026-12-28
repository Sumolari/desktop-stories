//! The names of the speakers of the journal and its bubbles (answer A50). The game data
//! has a name for some tiles only, and some of those names are of a place or a thing. The
//! tables are additions to the original data: see `speakers.toml` in `da-enhancements`.

use da_engine::{Position, World};
use da_enhancements::DeskSpeaker;
use da_formats::GameData;

use crate::Speaker;

/// The speaker of `text` when it is a desk text of a goal puzzle of the `goal_desk` table.
#[must_use]
pub(crate) fn goal_speaker(game: &GameData, world: &World, text: &str) -> Option<Speaker> {
    let goal = world.map.as_ref()?.gate_puzzles.last().copied().flatten()?;
    desk_speaker(game, goal, text)
}

fn desk_speaker(game: &GameData, goal: u16, text: &str) -> Option<Speaker> {
    let desk = da_enhancements::of(game)
        .speakers
        .goal_desk
        .iter()
        .find(|desk| desk.puzzle == goal)?;
    let speaker = |who: DeskSpeaker| match who {
        DeskSpeaker::Tile(tile) => Speaker::Tile(tile),
        DeskSpeaker::Hero(_) => Speaker::Hero,
    };
    let puzzle = game.puzzles.get(&goal)?;
    if text == puzzle.extra {
        Some(speaker(desk.extra))
    } else {
        (text == puzzle.offer).then(|| speaker(desk.offer))
    }
}

/// The speaker of the texts that the scripts of `zone` show at `cell`, from the
/// `cell_speakers` table.
#[must_use]
pub(crate) fn cell_speaker(game: &GameData, zone: u16, cell: Position) -> Option<Speaker> {
    da_enhancements::of(game)
        .speakers
        .cell_speakers
        .iter()
        .find(|speaker| (speaker.zone, speaker.x, speaker.y) == (zone, cell.x, cell.y))
        .map(|speaker| Speaker::Tile(speaker.speaks_as))
}

/// Whether `tile` only stops the hero, so that it cannot speak.
#[must_use]
pub(crate) fn is_invisible(game: &GameData, tile: u16) -> bool {
    let tables = &da_enhancements::of(game).speakers;
    tables.invisible_tiles.contains(&tile)
}

/// The speaker that the journal shows for a text that `speaker` says.
#[must_use]
pub(crate) fn shown_speaker(game: &GameData, speaker: Speaker) -> Speaker {
    let tables = &da_enhancements::of(game).speakers;
    let tile = match speaker {
        Speaker::Tile(tile) => tile,
        Speaker::Character(character) => {
            let Some(data) = game.characters.get(&character) else {
                return speaker;
            };
            return tables
                .character_speaks_as
                .iter()
                .find(|alias| alias.character == data.name)
                .map_or(speaker, |alias| Speaker::Tile(alias.speaks_as));
        }
        Speaker::Hero | Speaker::Unknown => return speaker,
    };
    if tables.hero_tiles.contains(&tile) {
        return Speaker::Hero;
    }
    tables
        .speaks_as
        .iter()
        .find(|alias| alias.tile == tile)
        .map_or(speaker, |alias| Speaker::Tile(alias.speaks_as))
}

/// The name of `speaker` as the journal shows it (see [`shown_speaker`]), if the table or the
/// data has one.
#[must_use]
pub fn speaker_name(game: &GameData, speaker: Speaker) -> Option<String> {
    let name = match shown_speaker(game, speaker) {
        Speaker::Tile(tile) => da_enhancements::of(game)
            .tile_names
            .iter()
            .find(|named| named.tile == tile)
            .map(|named| named.name.as_str())
            .or_else(|| game.tile_names.get(&tile).map(String::as_str)),
        Speaker::Hero => Some(da_enhancements::of(game).speakers.hero_name.as_str()),
        Speaker::Character(_) | Speaker::Unknown => None,
    };
    name.filter(|name| !name.is_empty()).map(str::to_owned)
}

/// The people that a text can name, for the mentions: each name with the tile of the face
/// of that person ([`shown_speaker`]). The names are the names of the `tile_names` table,
/// then the data names of the character tiles that speak as themselves (not "Bar de
/// Gabriela", which speaks as Gabriela). The hero and the `not_mentioned` tiles are not in the
/// list.
pub(crate) fn people(game: &GameData) -> Vec<(String, u16)> {
    let face = |tile: u16| match shown_speaker(game, Speaker::Tile(tile)) {
        Speaker::Tile(face) => Some(face),
        _ => None,
    };
    let table = da_enhancements::of(game)
        .tile_names
        .iter()
        .filter_map(|named| Some((named.name.clone(), face(named.tile)?)));
    let mut data: Vec<(String, u16)> = game
        .tile_names
        .iter()
        .filter(|&(&tile, _)| {
            game.tiles
                .get(usize::from(tile))
                .is_some_and(|data| data.flags & da_formats::tile::flags::CHARACTER != 0)
                && face(tile) == Some(tile)
        })
        .map(|(&tile, name)| (name.clone(), tile))
        .collect();
    data.sort_by_key(|&(_, tile)| tile);
    let not_mentioned = &da_enhancements::of(game).speakers.not_mentioned;
    table
        .chain(data)
        .filter(|(name, tile)| !name.is_empty() && !not_mentioned.contains(tile))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spanish_game() -> GameData {
        let mut game = da_engine::test_game::game();
        game.language = Some(da_formats::language::TextLanguage::Spanish);
        game
    }

    #[test]
    fn hero_tiles_and_the_desk_speak_as_others() {
        let mut game = da_engine::test_game::game();
        game.characters.get_mut(&0).unwrap().name = "BanditoHard".to_owned();
        assert_eq!(
            shown_speaker(&game, Speaker::Character(0)),
            Speaker::Tile(493)
        );
        assert_eq!(shown_speaker(&game, Speaker::Tile(495)), Speaker::Tile(493));
        assert_eq!(shown_speaker(&game, Speaker::Tile(758)), Speaker::Tile(485));
        assert_eq!(shown_speaker(&game, Speaker::Tile(691)), Speaker::Tile(688));
        assert_eq!(
            shown_speaker(&game, Speaker::Tile(1050)),
            Speaker::Tile(900)
        );
        assert_eq!(
            shown_speaker(&game, Speaker::Tile(1105)),
            Speaker::Tile(1102)
        );
        assert_eq!(shown_speaker(&game, Speaker::Tile(537)), Speaker::Tile(537));
        assert_eq!(shown_speaker(&game, Speaker::Tile(226)), Speaker::Hero);
        assert_eq!(shown_speaker(&game, Speaker::Tile(794)), Speaker::Tile(462));
        assert_eq!(shown_speaker(&game, Speaker::Tile(585)), Speaker::Tile(585));
        assert_eq!(
            shown_speaker(&game, Speaker::Character(3)),
            Speaker::Character(3)
        );
    }

    #[test]
    fn the_hero_and_schlossberg_say_the_desk_texts_of_marcusgo() {
        let mut game = spanish_game();
        let mut goal = da_formats::puzzle::Puzzle {
            kind: 0,
            item_class: 0,
            unknown_mask: 0,
            request: String::new(),
            thanks: String::new(),
            offer: "offer".to_owned(),
            extra: "extra".to_owned(),
            fifth_text: String::new(),
            item: 0,
            second_item: None,
        };
        game.puzzles.insert(111, goal.clone());
        goal.offer = "other offer".to_owned();
        game.puzzles.insert(112, goal);
        assert_eq!(desk_speaker(&game, 111, "extra"), Some(Speaker::Hero));
        assert_eq!(desk_speaker(&game, 111, "offer"), Some(Speaker::Tile(484)));
        assert_eq!(desk_speaker(&game, 111, "hola"), None);
        assert_eq!(desk_speaker(&game, 112, "other offer"), None);
    }

    #[test]
    fn the_table_names_come_before_the_data_names() {
        let mut game = spanish_game();
        game.tile_names.insert(585, "Marko".to_owned());
        game.tile_names.insert(447, "Bonifacio".to_owned());
        assert_eq!(
            speaker_name(&game, Speaker::Tile(585)).as_deref(),
            Some("José")
        );
        assert_eq!(
            speaker_name(&game, Speaker::Tile(447)).as_deref(),
            Some("Bonifacio")
        );
        assert_eq!(speaker_name(&game, Speaker::Tile(1)), None);
        assert_eq!(speaker_name(&game, Speaker::Hero).as_deref(), Some("Indy"));
    }

    /// A name of a person in capitals is a mention with the face of that person, also when
    /// an item has the same name.
    #[test]
    #[ignore = "needs the original game files in binary/"]
    fn people_are_mentions_with_their_faces() {
        let root = da_test_data::INDY_SPANISH.folder();
        let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
        let game = GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).unwrap();
        let play = crate::Play::new(game, 0);
        assert_eq!(play.mention_named("JOSÉ"), Some(585), "a name of the table");
        assert_eq!(
            play.mention_named("MARKO"),
            Some(585),
            "the name of the data"
        );
        assert_eq!(play.mention_named("MARCUS BRODY"), Some(462));
        assert_eq!(play.mention_named("GABRIELA"), Some(485), "not item 1047");
        assert_eq!(
            play.mention_named("BAR DE GABRIELA"),
            None,
            "a place, not a person"
        );
    }
}
