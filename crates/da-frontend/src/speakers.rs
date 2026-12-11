//! The names of the speakers of the journal and its bubbles (answer A50). The game data
//! has a name for some tiles only, and some of those names are of a place or a thing.
//! The user chose these names; they are Spanish, as the texts of the game.

use da_engine::World;
use da_formats::GameData;

use crate::Speaker;

/// The tiles that show the hero while the hero is hidden (the hero thinks, or a tile
/// stands in for the hero): their texts are of the hero.
const HERO_TILES: [u16; 3] = [93, 96, 226];

/// A tile that speaks as another tile, with its name and its face: Marcus Brody (791) and his
/// desk (794) as Marcus (462), the bar of Gabriela as Gabriela; all bandits as 493, all
/// soldiers as 688, all outlaws as 900, all officers as 1102.
const SPEAKS_AS: [(u16, u16); 10] = [
    (495, 493),
    (689, 688),
    (691, 688),
    (758, 485),
    (791, 462),
    (794, 462),
    (898, 900),
    (1050, 900),
    (1103, 1102),
    (1105, 1102),
];

/// A character (`CHAR`, by its name in the data) that speaks as a tile, with its name and
/// its face. No other character speaks.
const CHARACTER_SPEAKS_AS: [(&str, u16); 2] = [("BanditoHard", 493), ("NaziSSit", 1102)];

/// The names of tiles that have no name in the data, or a name that is not of the speaker.
const TILE_NAMES: [(u16, &str); 12] = [
    (180, "Xorzxees"),
    (462, "Marcus Brody"),
    (493, "Bandido"),
    (537, "Bandido a caballo"),
    (585, "José"),
    (688, "Soldado"),
    (900, "Forajido"),
    (1005, "Estatua"),
    (1062, "Esqueleto"),
    (1101, "Viajero espacial"),
    (1102, "Oficial"),
    (1120, "Amigo de padre"),
];

/// The speakers of the desk texts of Marcus (the "extra" text, then the "offer" text of the
/// goal puzzle) for a goal puzzle where Marcus is away. In puzzle 111 `MarcusGO` the hero
/// says the "extra" text and Schlossberg the "offer" text. The bubble keeps its place (it
/// points at the hero, as in the original).
const GOAL_SPEAKERS: [(u16, Speaker, Speaker); 1] = [(111, Speaker::Hero, Speaker::Tile(484))];

/// The speaker of `text` when it is a desk text of a goal puzzle of [`GOAL_SPEAKERS`].
#[must_use]
pub(crate) fn goal_speaker(game: &GameData, world: &World, text: &str) -> Option<Speaker> {
    let goal = world.map.as_ref()?.gate_puzzles.last().copied().flatten()?;
    desk_speaker(game, goal, text)
}

fn desk_speaker(game: &GameData, goal: u16, text: &str) -> Option<Speaker> {
    let &(_, extra, offer) = GOAL_SPEAKERS
        .iter()
        .find(|&&(puzzle, _, _)| puzzle == goal)?;
    let puzzle = game.puzzles.get(&goal)?;
    if text == puzzle.extra {
        Some(extra)
    } else {
        (text == puzzle.offer).then_some(offer)
    }
}

/// The speaker that the journal shows for a text that `speaker` says.
#[must_use]
pub(crate) fn shown_speaker(game: &GameData, speaker: Speaker) -> Speaker {
    let tile = match speaker {
        Speaker::Tile(tile) => tile,
        Speaker::Character(character) => {
            let Some(data) = game.characters.get(&character) else {
                return speaker;
            };
            return CHARACTER_SPEAKS_AS
                .iter()
                .find(|&&(name, _)| name == data.name)
                .map_or(speaker, |&(_, tile)| Speaker::Tile(tile));
        }
        Speaker::Hero | Speaker::Unknown => return speaker,
    };
    if HERO_TILES.contains(&tile) {
        return Speaker::Hero;
    }
    SPEAKS_AS
        .iter()
        .find(|&&(from, _)| from == tile)
        .map_or(speaker, |&(_, to)| Speaker::Tile(to))
}

/// The name of `speaker` as the journal shows it (see [`shown_speaker`]), if the table or the
/// data has one. The hero has no name here: the UI shows its own words for the hero.
#[must_use]
pub fn speaker_name(game: &GameData, speaker: Speaker) -> Option<String> {
    let name = match shown_speaker(game, speaker) {
        Speaker::Tile(tile) => TILE_NAMES
            .iter()
            .find(|&&(named, _)| named == tile)
            .map(|&(_, name)| name)
            .or_else(|| game.tile_names.get(&tile).map(String::as_str)),
        Speaker::Character(_) | Speaker::Hero | Speaker::Unknown => None,
    };
    name.filter(|name| !name.is_empty()).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_have_no_double_keys() {
        for (index, (tile, _)) in TILE_NAMES.iter().enumerate() {
            assert!(
                !TILE_NAMES[index + 1..]
                    .iter()
                    .any(|(other, _)| other == tile)
            );
            assert!(!HERO_TILES.contains(tile));
        }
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
        let mut game = da_engine::test_game::game();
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
        let mut game = da_engine::test_game::game();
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
        assert_eq!(speaker_name(&game, Speaker::Hero), None);
    }
}
