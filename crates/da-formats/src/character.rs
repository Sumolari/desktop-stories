//! Characters (`CHAR`, `CHWP`, `CAUX`) and sounds (`SNDS`).
//!
//! `CHAR`: records of `u16` number, `ICHA`, `u32` length (counted after the length field),
//! then: 16-byte name, `u16` kind, `u16` movement, 24 × `u16` frame tiles (`0xFFFF` for none).
//! After the last record: `0xFFFF`. In Yoda Stories the movement is before a `u16` tile
//! (`0xFFFF` for none) and a `u32`.
//!
//! `CHWP`: records of `u16` character, `u16` reference (`0xFFFF` for none), `u16` health; then `0xFFFF`.
//! `CAUX`: records of `u16` character, `u16` damage; then `0xFFFF`.
//!
//! `SNDS`: `i16` minus the count, then for each sound a `u16` length and that many bytes
//! of a zero-terminated file path.

use std::collections::BTreeMap;
use std::fmt;

use crate::bytes::{read_u16_le, read_u32_le};
use crate::game::GameKind;
use crate::text::CodePage;

const NONE: u16 = 0xFFFF;
const MARKER: &[u8; 4] = b"ICHA";
const NAME_LEN: usize = 16;
pub const FRAME_COUNT: usize = 24;
/// For a weapon, the frame that is the tile of its item. `DESKADV.EXE` equips the weapon
/// whose item frame is the item that the player selects.
pub const ITEM_FRAME: usize = 7;
const RECORD_CONTENT_LEN: usize = NAME_LEN + 2 + 2 + FRAME_COUNT * 2;
const YODA_EXTRA_LEN: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterKind {
    Hero,
    Enemy,
    Weapon,
    Other(u16),
}

impl From<u16> for CharacterKind {
    /// The values agree with the names: 1 only for HERO, 4 for all `…Weapon` characters.
    fn from(value: u16) -> Self {
        match value {
            1 => Self::Hero,
            2 => Self::Enemy,
            4 => Self::Weapon,
            other => Self::Other(other),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    pub name: String,
    pub kind: CharacterKind,
    /// Raw value: 0 for the hero and weapons, 1–5 for enemies. Meaning not decoded yet.
    pub movement: u16,
    pub frames: [Option<u16>; FRAME_COUNT],
    /// For a weapon: its sound number (index into `SNDS`).
    /// For an enemy: the character number of its weapon, if it has one.
    pub reference: Option<u16>,
    /// For an enemy: the damage that kills it. `DESKADV.EXE` adds the damage of each hit
    /// of the hero's weapon, and the enemy dies when the sum is not less than this.
    pub health: u16,
    /// `CAUX`. For an enemy: the damage that it does to the hero when the hero bumps into
    /// it or its shot hits the hero. For a weapon: the damage of one hit by the hero.
    pub damage: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Truncated {
        section: &'static str,
        offset: usize,
    },
    MissingMarker {
        character: u16,
    },
    WrongLength {
        character: u16,
        length: usize,
    },
    MissingEntry {
        section: &'static str,
        character: u16,
    },
    WrongSoundCount {
        count: i16,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { section, offset } => write!(f, "{section}: data ends at {offset}"),
            Self::MissingMarker { character } => {
                write!(f, "CHAR: character {character} has no ICHA marker")
            }
            Self::WrongLength { character, length } => write!(
                f,
                "CHAR: character {character} has the wrong length {length}"
            ),
            Self::MissingEntry { section, character } => {
                write!(f, "{section}: no entry for character {character}")
            }
            Self::WrongSoundCount { count } => {
                write!(f, "SNDS: count {count} is not a negative number")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Reads `CHAR`, `CHWP` and `CAUX` together, by character number.
///
/// # Errors
/// Returns an error when a section is damaged or a character has no `CHWP` or `CAUX` entry.
pub fn parse_characters(
    char_data: &[u8],
    chwp_data: &[u8],
    caux_data: &[u8],
    game: GameKind,
    page: CodePage,
) -> Result<BTreeMap<u16, Character>, Error> {
    let chwp = numbered_values::<2>("CHWP", chwp_data)?;
    let caux = numbered_values::<1>("CAUX", caux_data)?;
    let mut reader = Reader::new("CHAR", char_data);
    let mut characters = BTreeMap::new();
    loop {
        let number = reader.u16()?;
        if number == NONE {
            return Ok(characters);
        }
        if reader.bytes(MARKER.len())? != MARKER {
            return Err(Error::MissingMarker { character: number });
        }
        let length = reader.u32()? as usize;
        let extra_len = match game {
            GameKind::Indy => 0,
            GameKind::Yoda => YODA_EXTRA_LEN,
        };
        if length != RECORD_CONTENT_LEN + extra_len {
            return Err(Error::WrongLength {
                character: number,
                length,
            });
        }
        let name = page.decode_fixed(reader.bytes(NAME_LEN)?);
        let kind = CharacterKind::from(reader.u16()?);
        let movement = reader.u16()?;
        reader.bytes(extra_len)?;
        let mut frames = [None; FRAME_COUNT];
        for frame in &mut frames {
            *frame = Some(reader.u16()?).filter(|&tile| tile != NONE);
        }
        let missing = |section| Error::MissingEntry {
            section,
            character: number,
        };
        let [reference, health] = *chwp.get(&number).ok_or_else(|| missing("CHWP"))?;
        let [damage] = *caux.get(&number).ok_or_else(|| missing("CAUX"))?;
        characters.insert(
            number,
            Character {
                name,
                kind,
                movement,
                frames,
                reference: Some(reference).filter(|&value| value != NONE),
                health,
                damage,
            },
        );
    }
}

/// Reads `SNDS`: the sound file paths, by sound number.
///
/// # Errors
/// Returns an error when the count is not negative or the data ends early.
pub fn parse_sounds(data: &[u8]) -> Result<Vec<String>, Error> {
    let mut reader = Reader::new("SNDS", data);
    let count = reader.u16()?.cast_signed();
    if count > 0 {
        return Err(Error::WrongSoundCount { count });
    }
    (0..count.unsigned_abs())
        .map(|_| {
            let length = usize::from(reader.u16()?);
            Ok(CodePage::Windows1252.decode_fixed(reader.bytes(length)?))
        })
        .collect()
}

/// The file name at the end of a sound path: `C:\INDY\MASTER\WHIP.WAV` gives `WHIP.WAV`.
#[must_use]
pub fn sound_file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

fn numbered_values<const N: usize>(
    section: &'static str,
    data: &[u8],
) -> Result<BTreeMap<u16, [u16; N]>, Error> {
    let mut reader = Reader::new(section, data);
    let mut values = BTreeMap::new();
    loop {
        let number = reader.u16()?;
        if number == NONE {
            return Ok(values);
        }
        let mut entry = [0; N];
        for value in &mut entry {
            *value = reader.u16()?;
        }
        values.insert(number, entry);
    }
}

struct Reader<'a> {
    section: &'static str,
    data: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    fn new(section: &'static str, data: &'a [u8]) -> Self {
        Self {
            section,
            data,
            offset: 0,
        }
    }

    fn truncated(&self) -> Error {
        Error::Truncated {
            section: self.section,
            offset: self.offset,
        }
    }

    fn bytes(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let bytes = self
            .data
            .get(self.offset..self.offset + len)
            .ok_or_else(|| self.truncated())?;
        self.offset += len;
        Ok(bytes)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        let value = read_u16_le(self.data, self.offset).ok_or_else(|| self.truncated())?;
        self.offset += 2;
        Ok(value)
    }

    fn u32(&mut self) -> Result<u32, Error> {
        let value = read_u32_le(self.data, self.offset).ok_or_else(|| self.truncated())?;
        self.offset += 4;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(char: &[u8], chwp: &[u8], caux: &[u8]) -> Result<BTreeMap<u16, Character>, Error> {
        parse_characters(char, chwp, caux, GameKind::Indy, CodePage::Windows1252)
    }

    fn u16s(values: &[u16]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    fn char_record(number: u16, name: &[u8], kind: u16, movement: u16) -> Vec<u8> {
        let mut data = u16s(&[number]);
        data.extend_from_slice(MARKER);
        data.extend(u32::try_from(RECORD_CONTENT_LEN).unwrap().to_le_bytes());
        let mut field = name.to_vec();
        field.resize(NAME_LEN, 0);
        data.extend(field);
        data.extend(u16s(&[kind, movement]));
        let mut frames = vec![NONE; FRAME_COUNT];
        frames[0] = 94;
        data.extend(u16s(&frames));
        data
    }

    #[test]
    fn reads_character_with_weapon_and_stats() {
        let mut char_data = char_record(0, b"HERO", 1, 0);
        char_data.extend(char_record(1, b"Nazi", 2, 2));
        char_data.extend(u16s(&[NONE]));
        let chwp = u16s(&[0, NONE, 0, 1, 2, 4, NONE]);
        let caux = u16s(&[0, 1, 1, 4, NONE]);
        let characters = parse(&char_data, &chwp, &caux).unwrap();
        let hero = &characters[&0];
        assert_eq!(hero.name, "HERO");
        assert_eq!(hero.kind, CharacterKind::Hero);
        assert_eq!(hero.frames[0], Some(94));
        assert_eq!(hero.frames[1], None);
        assert_eq!(hero.reference, None);
        let nazi = &characters[&1];
        assert_eq!(nazi.kind, CharacterKind::Enemy);
        assert_eq!(
            (nazi.movement, nazi.reference, nazi.health, nazi.damage),
            (2, Some(2), 4, 4)
        );
    }

    #[test]
    fn reports_missing_stats() {
        let mut char_data = char_record(0, b"HERO", 1, 0);
        char_data.extend(u16s(&[NONE]));
        let error = parse(&char_data, &u16s(&[NONE]), &u16s(&[NONE])).unwrap_err();
        assert_eq!(
            error,
            Error::MissingEntry {
                section: "CHWP",
                character: 0
            }
        );
    }

    #[test]
    fn rejects_wrong_record_length() {
        let mut char_data = char_record(0, b"HERO", 1, 0);
        char_data[6] = 0;
        assert_eq!(
            parse(&char_data, &[], &[]).unwrap_err(),
            Error::Truncated {
                section: "CHWP",
                offset: 0
            }
        );
        let error = parse(&char_data, &u16s(&[NONE]), &u16s(&[NONE])).unwrap_err();
        assert_eq!(
            error,
            Error::WrongLength {
                character: 0,
                length: 0
            }
        );
    }

    #[test]
    fn reads_sounds() {
        let mut data = (-2_i16).to_le_bytes().to_vec();
        for path in [&b"C:\\INDY\\WHIP.WAV\0"[..], b"K:\\THEME.MID\0"] {
            data.extend(u16s(&[u16::try_from(path.len()).unwrap()]));
            data.extend_from_slice(path);
        }
        let sounds = parse_sounds(&data).unwrap();
        assert_eq!(sounds, ["C:\\INDY\\WHIP.WAV", "K:\\THEME.MID"]);
        assert_eq!(sound_file_name(&sounds[0]), "WHIP.WAV");
    }
}
