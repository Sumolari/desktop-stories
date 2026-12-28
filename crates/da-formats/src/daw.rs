//! The `.DAW` game data container.
//!
//! Layout: `VERS` + little-endian `u32` version, then sections of
//! 4-byte tag + little-endian `u32` length + data, until an `ENDF` tag. In the file of Yoda
//! Stories the `ZONE` section has no length (see [`crate::yoda`]).

use std::fmt;

use crate::bytes::read_u32_le;
use crate::game::GameKind;
use crate::yoda;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tag(pub [u8; 4]);

impl Tag {
    pub const VERSION: Self = Self(*b"VERS");
    pub const END: Self = Self(*b"ENDF");
    pub const STARTUP_IMAGE: Self = Self(*b"STUP");
    pub const TILES: Self = Self(*b"TILE");
    pub const ZONES: Self = Self(*b"ZONE");
    pub const TILE_NAMES: Self = Self(*b"TNAM");
    pub const ZONE_NAMES: Self = Self(*b"ZNAM");
    pub const PUZZLE_NAMES: Self = Self(*b"PNAM");
    pub const ACTION_NAMES: Self = Self(*b"ANAM");
    pub const HOTSPOTS: Self = Self(*b"HTSP");
    pub const ZONE_AUX: Self = Self(*b"ZAUX");
    pub const ZONE_AUX_2: Self = Self(*b"ZAX2");
    pub const ZONE_AUX_3: Self = Self(*b"ZAX3");
    pub const ZONE_AUX_4: Self = Self(*b"ZAX4");
    pub const SOUNDS: Self = Self(*b"SNDS");
    pub const CHARACTERS: Self = Self(*b"CHAR");
    pub const CHARACTER_WEAPONS: Self = Self(*b"CHWP");
    pub const CHARACTER_AUX: Self = Self(*b"CAUX");
    pub const PUZZLES: Self = Self(*b"PUZ2");
    pub const ACTIONS: Self = Self(*b"ACTN");
    pub const TILE_GENDERS: Self = Self(*b"TGEN");
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf8_lossy(&self.0))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Section<'a> {
    pub tag: Tag,
    /// Position of the tag in the file.
    pub offset: usize,
    pub data: &'a [u8],
}

#[derive(Debug)]
pub struct Container<'a> {
    pub game: GameKind,
    pub version: u32,
    pub sections: Vec<Section<'a>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    MissingVersion,
    Truncated { offset: usize },
    MissingSection(Tag),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingVersion => write!(f, "file does not start with a {} tag", Tag::VERSION),
            Self::Truncated { offset } => write!(f, "file ends inside the section at {offset}"),
            Self::MissingSection(tag) => write!(f, "no {tag} section"),
        }
    }
}

impl std::error::Error for Error {}

impl<'a> Container<'a> {
    /// # Errors
    /// Returns an error when the version tag is missing or a section runs past the end of the data.
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let tag_at = |offset: usize| -> Option<Tag> {
            data.get(offset..)?.first_chunk::<4>().copied().map(Tag)
        };

        if tag_at(0) != Some(Tag::VERSION) {
            return Err(Error::MissingVersion);
        }
        let version = read_u32_le(data, 4).ok_or(Error::MissingVersion)?;

        let mut game = GameKind::Indy;
        let mut sections = Vec::new();
        let mut offset = 8;
        loop {
            let tag = tag_at(offset).ok_or(Error::Truncated { offset })?;
            if tag == Tag::END {
                break;
            }
            let zones = (tag == Tag::ZONES)
                .then(|| yoda::zone_data_len(&data[offset + 4..]))
                .flatten();
            let (start, len) = if let Some(len) = zones {
                game = GameKind::Yoda;
                (offset + 4, len)
            } else {
                let len = read_u32_le(data, offset + 4).ok_or(Error::Truncated { offset })?;
                (offset + 8, len as usize)
            };
            let section_data = data
                .get(start..start + len)
                .ok_or(Error::Truncated { offset })?;
            sections.push(Section {
                tag,
                offset,
                data: section_data,
            });
            offset = start + len;
        }
        Ok(Self {
            game,
            version,
            sections,
        })
    }

    /// # Errors
    /// Returns an error when no section has this tag.
    pub fn section(&self, tag: Tag) -> Result<&Section<'a>, Error> {
        self.sections
            .iter()
            .find(|section| section.tag == tag)
            .ok_or(Error::MissingSection(tag))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container(sections: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut data = b"VERS".to_vec();
        data.extend_from_slice(&0x200_u32.to_le_bytes());
        for (tag, body) in sections {
            data.extend_from_slice(*tag);
            data.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
            data.extend_from_slice(body);
        }
        data.extend_from_slice(b"ENDF\0\0\0\0");
        data
    }

    #[test]
    fn reads_sections_in_order() {
        let data = container(&[(b"STUP", b"abc"), (b"TILE", b"")]);
        let parsed = Container::parse(&data).unwrap();
        assert_eq!(parsed.version, 0x200);
        let tags: Vec<Tag> = parsed.sections.iter().map(|s| s.tag).collect();
        assert_eq!(tags, [Tag::STARTUP_IMAGE, Tag::TILES]);
        assert_eq!(parsed.section(Tag::STARTUP_IMAGE).unwrap().data, b"abc");
        assert_eq!(parsed.section(Tag::STARTUP_IMAGE).unwrap().offset, 8);
    }

    #[test]
    fn rejects_missing_version() {
        assert_eq!(
            Container::parse(b"STUP").unwrap_err(),
            Error::MissingVersion
        );
    }

    #[test]
    fn rejects_section_past_end() {
        let mut data = container(&[(b"STUP", b"abc")]);
        data.truncate(15);
        assert_eq!(
            Container::parse(&data).unwrap_err(),
            Error::Truncated { offset: 8 }
        );
    }

    #[test]
    fn reports_missing_section() {
        let data = container(&[]);
        let parsed = Container::parse(&data).unwrap();
        assert_eq!(
            parsed.section(Tag::TILES).unwrap_err(),
            Error::MissingSection(Tag::TILES)
        );
    }
}
