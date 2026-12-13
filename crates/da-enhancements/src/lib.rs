//! The additions to the original game data: the things that the original does not have and
//! that the front ends add to it. The engine does not know them. They are in the TOML files
//! of `data/`, which are part of the program:
//!
//! - `speakers.toml`: the names and the faces of the speakers of the journal.
//! - `locks.toml`: the request and thanks texts of the lock puzzles.
//! - `item_names.toml`: the other names of items in the texts.

use std::sync::LazyLock;

use serde::Deserialize;

/// The character that stands for an item in the texts of the original data: the item that
/// the world cell needs. The texts with it are requests of a person, or thoughts of the
/// hero, for that item. The original program has no code that replaces it.
pub const ITEM_PLACEHOLDER: char = '\u{a2}';

/// The speaker tables of `speakers.toml` (see the comments in that file).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Speakers {
    pub hero_tiles: Vec<u16>,
    pub speaks_as: Vec<SpeaksAs>,
    pub character_speaks_as: Vec<CharacterSpeaksAs>,
    pub tile_names: Vec<TileName>,
    pub goal_desk: Vec<GoalDesk>,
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

/// An other name of an item in the texts, in capitals.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemName {
    pub name: String,
    pub tile: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemNames {
    #[serde(default)]
    item: Vec<ItemName>,
}

/// All the additions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enhancements {
    pub speakers: Speakers,
    pub locks: Vec<LockTexts>,
    pub item_names: Vec<ItemName>,
}

impl Enhancements {
    /// The texts of the lock puzzle `puzzle`, if the files have them.
    #[must_use]
    pub fn lock(&self, puzzle: u16) -> Option<&LockTexts> {
        self.locks.iter().find(|lock| lock.puzzle == puzzle)
    }
}

static ORIGINAL: LazyLock<Enhancements> = LazyLock::new(|| {
    parse(
        include_str!("../data/speakers.toml"),
        include_str!("../data/locks.toml"),
        include_str!("../data/item_names.toml"),
    )
    .expect("the data files of da-enhancements are valid (see the tests)")
});

/// The additions for the original game.
#[must_use]
pub fn original() -> &'static Enhancements {
    &ORIGINAL
}

/// Reads the additions from the texts of `speakers.toml`, `locks.toml` and `item_names.toml`.
///
/// # Errors
/// Returns the error of the file that is not valid.
pub fn parse(
    speakers: &str,
    locks: &str,
    item_names: &str,
) -> Result<Enhancements, toml::de::Error> {
    Ok(Enhancements {
        speakers: toml::from_str(speakers)?,
        locks: toml::from_str::<Locks>(locks)?.lock,
        item_names: toml::from_str::<ItemNames>(item_names)?.item,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_files_are_valid_and_have_no_double_keys() {
        let data = original();
        let speakers = &data.speakers;
        let unique = |keys: Vec<u16>| {
            let mut sorted = keys.clone();
            sorted.sort_unstable();
            sorted.dedup();
            sorted.len() == keys.len()
        };
        assert!(unique(
            speakers.tile_names.iter().map(|named| named.tile).collect()
        ));
        assert!(unique(
            speakers.speaks_as.iter().map(|alias| alias.tile).collect()
        ));
        assert!(unique(data.locks.iter().map(|lock| lock.puzzle).collect()));
        let mut names: Vec<&str> = data
            .item_names
            .iter()
            .map(|item| item.name.as_str())
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), data.item_names.len());
        for item in &data.item_names {
            assert_eq!(item.name, item.name.to_uppercase());
        }
        for named in &speakers.tile_names {
            assert!(!speakers.hero_tiles.contains(&named.tile));
        }
        for lock in &data.locks {
            assert!(!lock.request.is_empty() && !lock.thanks.is_empty());
        }
        assert_eq!(
            speakers.goal_desk,
            [GoalDesk {
                puzzle: 111,
                extra: DeskSpeaker::Hero(HeroWord::Hero),
                offer: DeskSpeaker::Tile(484),
            }]
        );
    }

    #[test]
    fn an_unknown_field_is_an_error() {
        let speakers = include_str!("../data/speakers.toml");
        assert!(
            parse(
                speakers,
                "[[lock]]\npuzzle = 1\nrequest = \"a\"\nthanks = \"b\"\n",
                "",
            )
            .is_ok()
        );
        assert!(
            parse(
                speakers,
                "[[lock]]\npuzzle = 1\nrequest = \"a\"\nthank = \"b\"\n",
                "",
            )
            .is_err()
        );
    }
}
