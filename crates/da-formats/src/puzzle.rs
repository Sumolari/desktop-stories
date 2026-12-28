//! The `PUZ2` section: puzzles. Their names are in `PNAM`, in the same order.
//!
//! Records of `u16` number, `IPUZ`, `u32` length (counted after the length field), then:
//!
//! | Type             | Field                                                    |
//! |------------------|----------------------------------------------------------|
//! | `u32`            | kind                                                     |
//! | `u32`            | item class                                               |
//! | `u16`            | unknown bit mask                                         |
//! | 5 × text         | request, thanks, offer, extra, fifth text                |
//! | `u16`            | item tile                                                |
//!
//! A text is a `u16` length followed by that many bytes (no zero byte).
//! After the last record: `0xFFFF`.
//!
//! In Yoda Stories the unknown mask comes after one more `u32`, and a second item tile is
//! after the item tile. Only the goal puzzles (kind 3) use it.

use std::collections::BTreeMap;
use std::fmt;

use crate::bytes::{read_u16_le, read_u32_le};
use crate::game::GameKind;
use crate::text::CodePage;

const NONE: u16 = 0xFFFF;
const MARKER: &[u8; 4] = b"IPUZ";
const GOAL: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Puzzle {
    /// Raw kind. In the original data it agrees with the suffix of the puzzle name:
    /// 0 = `…TX`, 1 = `…KL`, 2 = `…GW`, 3 = `…GO`, `0xFFFF_FFFF` for one puzzle that is not used.
    pub kind: u32,
    /// Raw item class. In the original data it agrees with bits 16–19 of the item tile flags:
    /// 0 = `0x1_0000`, 1 = `0x2_0000`, 2 = `0x4_0000`, 4 = `0x8_0000`.
    pub item_class: u32,
    /// Meaning not decoded yet.
    pub unknown_mask: u16,
    /// What a character says when it wants the item.
    pub request: String,
    /// What a character says when it gets the item.
    pub thanks: String,
    /// What a character says when it offers the item.
    pub offer: String,
    /// For `…GO` puzzles the mission briefing; for some others what a rescued person says.
    pub extra: String,
    /// Empty in every puzzle of the original data. `DESKADV.EXE` reads it as a fifth text
    /// (`seg3:0xDB1`, into the puzzle object at `+0x30`).
    pub fifth_text: String,
    pub item: u16,
    /// Yoda Stories only: the second item of a goal puzzle.
    pub second_item: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Truncated { offset: usize },
    MissingMarker { puzzle: u16 },
    LengthMismatch { puzzle: u16 },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { offset } => write!(f, "PUZ2: data ends at {offset}"),
            Self::MissingMarker { puzzle } => write!(f, "PUZ2: puzzle {puzzle} has no IPUZ marker"),
            Self::LengthMismatch { puzzle } => write!(
                f,
                "PUZ2: the record length of puzzle {puzzle} does not match its content"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// # Errors
/// Returns an error when a record is damaged or the data ends before the end marker.
pub fn parse_puzzles(
    data: &[u8],
    game: GameKind,
    page: CodePage,
) -> Result<BTreeMap<u16, Puzzle>, Error> {
    let mut reader = Reader {
        data,
        offset: 0,
        page,
    };
    let mut puzzles = BTreeMap::new();
    loop {
        let number = reader.u16()?;
        if number == NONE {
            return Ok(puzzles);
        }
        if reader.bytes(MARKER.len())? != MARKER {
            return Err(Error::MissingMarker { puzzle: number });
        }
        let length = reader.u32()? as usize;
        let end = reader.offset + length;
        let kind = reader.u32()?;
        let item_class = reader.u32()?;
        if game == GameKind::Yoda {
            reader.u32()?;
        }
        let mut puzzle = Puzzle {
            kind,
            item_class,
            unknown_mask: reader.u16()?,
            request: reader.text()?,
            thanks: reader.text()?,
            offer: reader.text()?,
            extra: reader.text()?,
            fifth_text: reader.text()?,
            item: reader.u16()?,
            second_item: None,
        };
        if game == GameKind::Yoda {
            puzzle.second_item = (kind == GOAL).then_some(reader.u16()?);
        }
        if reader.offset != end {
            return Err(Error::LengthMismatch { puzzle: number });
        }
        puzzles.insert(number, puzzle);
    }
}

struct Reader<'a> {
    data: &'a [u8],
    offset: usize,
    page: CodePage,
}

impl<'a> Reader<'a> {
    fn truncated(&self) -> Error {
        Error::Truncated {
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

    fn text(&mut self) -> Result<String, Error> {
        let len = usize::from(self.u16()?);
        Ok(self.page.decode(self.bytes(len)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(data: &[u8]) -> Result<BTreeMap<u16, Puzzle>, Error> {
        parse_puzzles(data, GameKind::Indy, CodePage::Windows1252)
    }

    #[test]
    fn a_goal_of_the_second_game_has_two_items() {
        let mut data = 9_u16.to_le_bytes().to_vec();
        data.extend_from_slice(MARKER);
        data.extend(28_u32.to_le_bytes());
        for value in [GOAL, 4, 4] {
            data.extend(value.to_le_bytes());
        }
        for value in [0_u16, 0, 0, 0, 0, 0, 610, 529, NONE] {
            data.extend(value.to_le_bytes());
        }
        let puzzle = &parse_puzzles(&data, GameKind::Yoda, CodePage::Windows1252).unwrap()[&9];
        assert_eq!((puzzle.kind, puzzle.item_class), (3, 4));
        assert_eq!((puzzle.item, puzzle.second_item), (610, Some(529)));
    }

    fn record(number: u16, texts: [&[u8]; 5], item: u16) -> Vec<u8> {
        let mut content = 0_u32.to_le_bytes().to_vec();
        content.extend(1_u32.to_le_bytes());
        content.extend(0x11F_u16.to_le_bytes());
        for text in texts {
            content.extend(u16::try_from(text.len()).unwrap().to_le_bytes());
            content.extend_from_slice(text);
        }
        content.extend(item.to_le_bytes());

        let mut data = number.to_le_bytes().to_vec();
        data.extend_from_slice(MARKER);
        data.extend(u32::try_from(content.len()).unwrap().to_le_bytes());
        data.extend(content);
        data
    }

    #[test]
    fn reads_puzzle() {
        let mut data = record(
            0,
            [
                b"Necesito GASOLINA.",
                b"Gracias.",
                b"Te dar\xE9 una LATA.",
                b"",
                b"",
            ],
            510,
        );
        data.extend(NONE.to_le_bytes());
        let puzzles = parse(&data).unwrap();
        let puzzle = &puzzles[&0];
        assert_eq!(
            (puzzle.kind, puzzle.item_class, puzzle.unknown_mask),
            (0, 1, 0x11F)
        );
        assert_eq!(puzzle.request, "Necesito GASOLINA.");
        assert_eq!(puzzle.offer, "Te daré una LATA.");
        assert_eq!(puzzle.extra, "");
        assert_eq!(puzzle.item, 510);
    }

    #[test]
    fn reads_a_fifth_text_before_the_item() {
        let mut data = record(3, [b"a", b"b", b"c", b"d", b"quinto"], 444);
        data.extend(NONE.to_le_bytes());
        let puzzle = &parse(&data).unwrap()[&3];
        assert_eq!(puzzle.fifth_text, "quinto");
        assert_eq!(puzzle.item, 444);
    }

    #[test]
    fn rejects_length_that_does_not_match_content() {
        let mut data = record(0, [b"a", b"b", b"c", b"d", b""], 1);
        data[6] += 1;
        data.push(0);
        data.extend(NONE.to_le_bytes());
        assert_eq!(
            parse(&data).unwrap_err(),
            Error::LengthMismatch { puzzle: 0 }
        );
    }

    #[test]
    fn needs_end_marker() {
        let data = record(0, [b"a", b"b", b"c", b"d", b""], 1);
        assert_eq!(
            parse(&data).unwrap_err(),
            Error::Truncated { offset: data.len() }
        );
    }
}
