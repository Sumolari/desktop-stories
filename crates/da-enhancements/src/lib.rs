//! The additions to the original game data: the things that the original does not have and
//! that the front ends add to it. The engine does not know them. They are in the TOML files
//! of `data/`, which are part of the program. Each game has a folder with a file of numbers
//! and a folder for each language of the game texts:
//!
//! - `speakers.toml`: the faces of the speakers of the journal.
//! - `en/names.toml`: the names of the speakers.
//! - `en/locks.toml`: the request and thanks texts of the lock puzzles.
//! - `en/item_names.toml`: the names of items in the texts: the other names, and the words
//!   that are not an item.
//! - `es/text_corrections.toml`: the corrections of wrong translations in the texts.
//!
//! A language folder has only the files that the game needs in that language.
//!
//! A game in a language with no folder has no additional names and texts.

use std::sync::LazyLock;

use da_formats::language::TextLanguage;
use da_formats::{GameData, GameKind};
use serde::Deserialize;

/// The character that stands for an item in the texts of the original data: the item that
/// the world cell needs. The texts with it are requests of a person, or thoughts of the
/// hero, for that item. The original program has no code that replaces it.
pub const ITEM_PLACEHOLDER: char = '\u{a2}';

/// The speaker tables of `speakers.toml` (see the comments in that file).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Speakers {
    pub hero_name: String,
    pub hero_tiles: Vec<u16>,
    pub speaks_as: Vec<SpeaksAs>,
    pub character_speaks_as: Vec<CharacterSpeaksAs>,
    pub goal_desk: Vec<GoalDesk>,
    #[serde(default)]
    pub written_names: Vec<WrittenNames>,
    /// Speakers whose name in a text is not a mention of them.
    #[serde(default)]
    pub not_mentioned: Vec<u16>,
    /// Object tiles that are not a speaker: the person is on the top layer of the cell.
    #[serde(default)]
    pub invisible_tiles: Vec<u16>,
    #[serde(default)]
    pub cell_speakers: Vec<CellSpeaker>,
}

/// The ways to write the name of a person or an item that are not words in capitals ("C3PO"),
/// with the tile of the face or the item.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrittenNames {
    pub tile: u16,
    pub names: Vec<String>,
    /// Phrases in which a name has another meaning: "R2 unit" is a type of droid.
    #[serde(default)]
    pub not_in: Vec<String>,
}

/// A tile that speaks as another tile, with the name and the face of `as`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeaksAs {
    pub tile: u16,
    #[serde(rename = "as")]
    pub speaks_as: u16,
}

/// A character of the `CHAR` section, by its name, that speaks as a tile.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterSpeaksAs {
    pub character: String,
    #[serde(rename = "as")]
    pub speaks_as: u16,
}

/// The tile that says the texts that the scripts of `zone` show at a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CellSpeaker {
    pub zone: u16,
    pub x: usize,
    pub y: usize,
    #[serde(rename = "as")]
    pub speaks_as: u16,
}

/// The name of a tile as a speaker.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TileName {
    pub tile: u16,
    pub name: String,
}

/// The speakers of the desk texts of a goal puzzle where Marcus is away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalDesk {
    pub puzzle: u16,
    pub extra: DeskSpeaker,
    pub offer: DeskSpeaker,
}

/// The speaker of a desk text: `"hero"` or a tile number in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum DeskSpeaker {
    Tile(u16),
    Hero(HeroWord),
}

/// The word `"hero"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HeroWord {
    Hero,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Names {
    tile_names: Vec<TileName>,
}

/// The texts of one lock puzzle.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockTexts {
    pub puzzle: u16,
    pub request: String,
    pub thanks: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Locks {
    lock: Vec<LockTexts>,
}

/// An other name of an item in the texts: it counts as it is written here and in capitals.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemName {
    pub name: String,
    pub tile: u16,
}

/// The names of items in the texts of one language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ItemNames {
    /// Tile names that are also usual words of the language: only the name in capitals is the
    /// item.
    pub only_in_capitals: Vec<String>,
    /// Phrases in which a tile name is not the item.
    pub not_in: Vec<String>,
    #[serde(rename = "item")]
    pub others: Vec<ItemName>,
}

/// A correction of the texts of one action of a zone: `to` in place of `from`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextCorrection {
    pub zone: u16,
    pub action: usize,
    pub from: String,
    pub to: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TextCorrections {
    #[serde(default)]
    correction: Vec<TextCorrection>,
}

/// The additions for one game in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enhancements {
    pub speakers: Speakers,
    pub tile_names: Vec<TileName>,
    pub locks: Vec<LockTexts>,
    pub item_names: ItemNames,
    pub text_corrections: Vec<TextCorrection>,
}

impl Enhancements {
    /// The texts of the lock puzzle `puzzle`, if the files have them.
    #[must_use]
    pub fn lock(&self, puzzle: u16) -> Option<&LockTexts> {
        self.locks.iter().find(|lock| lock.puzzle == puzzle)
    }
}

/// The texts of the files of one language.
#[derive(Clone, Copy)]
struct Files {
    names: &'static str,
    locks: &'static str,
    item_names: &'static str,
    text_corrections: &'static str,
}

macro_rules! indy_files {
    ($folder:literal) => {
        Files {
            names: include_str!(concat!("../data/", $folder, "/names.toml")),
            locks: include_str!(concat!("../data/", $folder, "/locks.toml")),
            item_names: include_str!(concat!("../data/", $folder, "/item_names.toml")),
            ..NO_FILES
        }
    };
}

macro_rules! yoda_files {
    ($folder:literal) => {
        Files {
            names: include_str!(concat!("../data/yoda/", $folder, "/names.toml")),
            item_names: include_str!(concat!("../data/yoda/", $folder, "/item_names.toml")),
            ..NO_FILES
        }
    };
}

const NO_FILES: Files = Files {
    names: "tile_names = []",
    locks: "lock = []",
    item_names: "",
    text_corrections: "",
};
const INDY_SPEAKERS: &str = include_str!("../data/indy/speakers.toml");
const YODA_SPEAKERS: &str = include_str!("../data/yoda/speakers.toml");

macro_rules! additions {
    ($speakers:expr, $files:expr) => {
        LazyLock::new(|| {
            parse($speakers, $files)
                .expect("the data files of da-enhancements are valid (see the tests)")
        })
    };
}

static INDY_ENGLISH: LazyLock<Enhancements> = additions!(INDY_SPEAKERS, indy_files!("indy/en"));
static INDY_SPANISH: LazyLock<Enhancements> = additions!(INDY_SPEAKERS, indy_files!("indy/es"));
static INDY_OTHER: LazyLock<Enhancements> = additions!(INDY_SPEAKERS, NO_FILES);
static YODA_ENGLISH: LazyLock<Enhancements> = additions!(YODA_SPEAKERS, yoda_files!("en"));
static YODA_SPANISH: LazyLock<Enhancements> = additions!(
    YODA_SPEAKERS,
    Files {
        text_corrections: include_str!("../data/yoda/es/text_corrections.toml"),
        ..yoda_files!("es")
    }
);
static YODA_GERMAN: LazyLock<Enhancements> = additions!(YODA_SPEAKERS, yoda_files!("de"));
static YODA_FRENCH: LazyLock<Enhancements> = additions!(YODA_SPEAKERS, yoda_files!("fr"));
static YODA_PORTUGUESE: LazyLock<Enhancements> = additions!(YODA_SPEAKERS, yoda_files!("pt"));
static YODA_JAPANESE: LazyLock<Enhancements> = additions!(YODA_SPEAKERS, yoda_files!("ja"));
static YODA_OTHER: LazyLock<Enhancements> = additions!(YODA_SPEAKERS, NO_FILES);

/// The additions for the game `kind` with texts in `language`.
#[must_use]
pub fn additions(kind: GameKind, language: Option<TextLanguage>) -> &'static Enhancements {
    match (kind, language) {
        (GameKind::Indy, Some(TextLanguage::English)) => &INDY_ENGLISH,
        (GameKind::Indy, Some(TextLanguage::Spanish)) => &INDY_SPANISH,
        (GameKind::Indy, _) => &INDY_OTHER,
        (GameKind::Yoda, Some(TextLanguage::English)) => &YODA_ENGLISH,
        (GameKind::Yoda, Some(TextLanguage::Spanish)) => &YODA_SPANISH,
        (GameKind::Yoda, Some(TextLanguage::German)) => &YODA_GERMAN,
        (GameKind::Yoda, Some(TextLanguage::French)) => &YODA_FRENCH,
        (GameKind::Yoda, Some(TextLanguage::Portuguese)) => &YODA_PORTUGUESE,
        (GameKind::Yoda, Some(TextLanguage::Japanese)) => &YODA_JAPANESE,
        (GameKind::Yoda, _) => &YODA_OTHER,
    }
}

/// The additions for `game`.
#[must_use]
pub fn of(game: &GameData) -> &'static Enhancements {
    additions(game.kind, game.language)
}

/// Corrects the wrong translations in the texts of `game` (see `text_corrections.toml`).
pub fn correct_texts(game: &mut GameData) {
    for correction in &of(game).text_corrections {
        let action = game
            .actions
            .get_mut(&correction.zone)
            .and_then(|actions| actions.get_mut(correction.action));
        for command in action
            .into_iter()
            .flat_map(|action| &mut action.instructions)
        {
            command.text = command.text.replace(&correction.from, &correction.to);
        }
    }
}

fn parse(speakers: &str, files: Files) -> Result<Enhancements, toml::de::Error> {
    Ok(Enhancements {
        speakers: toml::from_str(speakers)?,
        tile_names: toml::from_str::<Names>(files.names)?.tile_names,
        locks: toml::from_str::<Locks>(files.locks)?.lock,
        item_names: toml::from_str(files.item_names)?,
        text_corrections: toml::from_str::<TextCorrections>(files.text_corrections)?.correction,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDY_LANGUAGES: [TextLanguage; 2] = [TextLanguage::English, TextLanguage::Spanish];

    fn unique<T: Ord + Clone>(keys: &[T]) -> bool {
        let mut sorted = keys.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        sorted.len() == keys.len()
    }

    #[test]
    fn the_data_files_are_valid_and_have_no_double_keys() {
        for language in INDY_LANGUAGES {
            let data = additions(GameKind::Indy, Some(language));
            let speakers = &data.speakers;
            let tiles: Vec<u16> = data.tile_names.iter().map(|named| named.tile).collect();
            assert!(unique(&tiles));
            let aliases: Vec<u16> = speakers.speaks_as.iter().map(|alias| alias.tile).collect();
            assert!(unique(&aliases));
            let locks: Vec<u16> = data.locks.iter().map(|lock| lock.puzzle).collect();
            assert!(unique(&locks));
            let names: Vec<&str> = data
                .item_names
                .others
                .iter()
                .map(|item| &*item.name)
                .collect();
            assert!(unique(&names));
            assert!(tiles.iter().all(|tile| !speakers.hero_tiles.contains(tile)));
            assert!(
                data.locks
                    .iter()
                    .all(|lock| !lock.request.is_empty() && !lock.thanks.is_empty())
            );
            assert_eq!(
                speakers.goal_desk,
                [GoalDesk {
                    puzzle: 111,
                    extra: DeskSpeaker::Hero(HeroWord::Hero),
                    offer: DeskSpeaker::Tile(484),
                }]
            );
        }
    }

    #[test]
    fn all_languages_name_the_same_tiles_and_locks() {
        let [english, spanish] =
            INDY_LANGUAGES.map(|language| additions(GameKind::Indy, Some(language)));
        let tiles = |data: &Enhancements| -> Vec<u16> {
            data.tile_names.iter().map(|named| named.tile).collect()
        };
        let locks = |data: &Enhancements| -> Vec<u16> {
            data.locks.iter().map(|lock| lock.puzzle).collect()
        };
        assert_eq!(tiles(english), tiles(spanish));
        assert_eq!(locks(english), locks(spanish));
    }

    #[test]
    fn a_language_with_no_files_has_the_faces_only() {
        let data = additions(GameKind::Indy, Some(TextLanguage::German));
        assert_ne!(data.speakers.speaks_as, [] as [SpeaksAs; 0]);
        assert!(data.tile_names.is_empty() && data.locks.is_empty());
        assert_eq!(additions(GameKind::Yoda, None).locks, [] as [LockTexts; 0]);
    }

    #[test]
    fn the_yoda_names_have_no_double_tiles_and_no_marks_of_the_data() {
        const LANGUAGES: [TextLanguage; 6] = [
            TextLanguage::English,
            TextLanguage::Spanish,
            TextLanguage::German,
            TextLanguage::French,
            TextLanguage::Portuguese,
            TextLanguage::Japanese,
        ];
        let english: Vec<u16> = additions(GameKind::Yoda, Some(TextLanguage::English))
            .tile_names
            .iter()
            .map(|named| named.tile)
            .collect();
        for language in LANGUAGES {
            let data = additions(GameKind::Yoda, Some(language));
            let tiles: Vec<u16> = data.tile_names.iter().map(|named| named.tile).collect();
            assert!(unique(&tiles), "{language:?}");
            assert!(english.iter().all(|tile| tiles.contains(tile)));
            assert!(
                data.tile_names
                    .iter()
                    .all(|named| { !named.name.is_empty() && !named.name.contains(['(', '（']) })
            );
            let aliases = &data.speakers.speaks_as;
            assert!(aliases.iter().all(|alias| {
                !tiles.contains(&alias.tile)
                    && !aliases.iter().any(|other| other.tile == alias.speaks_as)
            }));
        }
    }

    #[test]
    fn an_unknown_field_is_an_error() {
        let with_locks = |locks| parse(INDY_SPEAKERS, Files { locks, ..NO_FILES });
        assert!(with_locks("[[lock]]\npuzzle = 1\nrequest = \"a\"\nthanks = \"b\"\n").is_ok());
        assert!(with_locks("[[lock]]\npuzzle = 1\nrequest = \"a\"\nthank = \"b\"\n").is_err());
    }
}
