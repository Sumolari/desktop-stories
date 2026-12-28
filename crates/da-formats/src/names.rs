//! The name sections. Each name is a 16-byte field (24-byte in Yoda Stories) that ends at the
//! first zero byte. Bytes after it are not used (the original data has random values there).
//!
//! | Section | Layout                                                                           |
//! |---------|----------------------------------------------------------------------------------|
//! | `TNAM`  | list of (`u16` tile, name), then `0xFFFF`                                        |
//! | `ZNAM`  | list of (`u16` zone, name), then `0xFFFF`                                        |
//! | `PNAM`  | `u16` count, then that many names                                                |
//! | `ANAM`  | for each zone: `u16` zone, list of (`u16` action, name), `0xFFFF`; then `0xFFFF` |

use std::collections::BTreeMap;
use std::fmt;

use crate::bytes::read_u16_le;
use crate::game::GameKind;
use crate::text::CodePage;

const NAME_LEN: usize = 16;
const YODA_NAME_LEN: usize = 24;
const END: u16 = 0xFFFF;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Truncated {
    pub offset: usize,
}

impl fmt::Display for Truncated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "name data ends at {}", self.offset)
    }
}

impl std::error::Error for Truncated {}

/// Reads `TNAM` (names by tile) or `ZNAM` (names by zone).
///
/// # Errors
/// Returns an error when the data ends before the end marker.
pub fn parse_numbered_names(
    data: &[u8],
    game: GameKind,
    page: CodePage,
) -> Result<BTreeMap<u16, String>, Truncated> {
    let mut reader = Reader {
        name_len: match game {
            GameKind::Indy => NAME_LEN,
            GameKind::Yoda => YODA_NAME_LEN,
        },
        page,
        ..Reader::new(data)
    };
    reader.numbered_list()
}

/// Reads `PNAM`.
///
/// # Errors
/// Returns an error when the data ends before the last name.
pub fn parse_puzzle_names(data: &[u8]) -> Result<Vec<String>, Truncated> {
    let mut reader = Reader::new(data);
    let count = reader.u16()?;
    (0..count).map(|_| reader.name()).collect()
}

/// Reads `ANAM`: for each zone, the names of its actions by action number.
///
/// # Errors
/// Returns an error when the data ends before an end marker.
pub fn parse_action_names(data: &[u8]) -> Result<BTreeMap<u16, BTreeMap<u16, String>>, Truncated> {
    let mut reader = Reader::new(data);
    let mut zones = BTreeMap::new();
    loop {
        let zone = reader.u16()?;
        if zone == END {
            return Ok(zones);
        }
        zones.insert(zone, reader.numbered_list()?);
    }
}

struct Reader<'a> {
    data: &'a [u8],
    offset: usize,
    name_len: usize,
    page: CodePage,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            offset: 0,
            name_len: NAME_LEN,
            page: CodePage::Windows1252,
        }
    }

    fn u16(&mut self) -> Result<u16, Truncated> {
        let value = read_u16_le(self.data, self.offset).ok_or(Truncated {
            offset: self.offset,
        })?;
        self.offset += 2;
        Ok(value)
    }

    fn name(&mut self) -> Result<String, Truncated> {
        let field = self
            .data
            .get(self.offset..self.offset + self.name_len)
            .ok_or(Truncated {
                offset: self.offset,
            })?;
        self.offset += self.name_len;
        Ok(self.page.decode_fixed(field))
    }

    fn numbered_list(&mut self) -> Result<BTreeMap<u16, String>, Truncated> {
        let mut names = BTreeMap::new();
        loop {
            let number = self.u16()?;
            if number == END {
                return Ok(names);
            }
            names.insert(number, self.name()?);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_numbered(data: &[u8]) -> Result<BTreeMap<u16, String>, Truncated> {
        parse_numbered_names(data, GameKind::Indy, CodePage::Windows1252)
    }

    #[test]
    fn names_of_the_second_game_are_longer() {
        let mut data = 18_u16.to_le_bytes().to_vec();
        let mut name = b"Espada de Luz de Obi-Wan".to_vec();
        assert_eq!(name.len(), YODA_NAME_LEN);
        data.append(&mut name);
        data.extend(END.to_le_bytes());
        let names = parse_numbered_names(&data, GameKind::Yoda, CodePage::Windows1252).unwrap();
        assert_eq!(names[&18], "Espada de Luz de Obi-Wan");
    }

    fn field(name: &[u8]) -> Vec<u8> {
        let mut field = name.to_vec();
        field.resize(NAME_LEN, 0xCD);
        field[name.len()] = 0;
        field
    }

    fn numbered(entries: &[(u16, &[u8])]) -> Vec<u8> {
        let mut data = Vec::new();
        for (number, name) in entries {
            data.extend_from_slice(&number.to_le_bytes());
            data.extend(field(name));
        }
        data.extend_from_slice(&END.to_le_bytes());
        data
    }

    #[test]
    fn reads_numbered_names() {
        let data = numbered(&[(67, b"Mapa Falso"), (1126, b"Ganz\xFAa Tosca")]);
        let names = parse_numbered(&data).unwrap();
        assert_eq!(names[&67], "Mapa Falso");
        assert_eq!(names[&1126], "Ganzúa Tosca");
        assert_eq!(names.len(), 2);
    }

    #[test]
    fn numbered_names_need_end_marker() {
        let mut data = numbered(&[(1, b"A")]);
        data.truncate(data.len() - 2);
        assert_eq!(parse_numbered(&data).unwrap_err(), Truncated { offset: 18 });
    }

    #[test]
    fn reads_puzzle_names() {
        let mut data = 2_u16.to_le_bytes().to_vec();
        data.extend(field(b"GasTX"));
        data.extend(field(b"GasKL"));
        assert_eq!(parse_puzzle_names(&data).unwrap(), ["GasTX", "GasKL"]);
    }

    #[test]
    fn reads_action_names_by_zone() {
        let mut data = 0_u16.to_le_bytes().to_vec();
        data.extend(numbered(&[(0, b"SetUpMaze"), (1, b"SetMaze1")]));
        data.extend_from_slice(&5_u16.to_le_bytes());
        data.extend(numbered(&[(0, b"Door")]));
        data.extend_from_slice(&END.to_le_bytes());
        let zones = parse_action_names(&data).unwrap();
        assert_eq!(zones[&0][&1], "SetMaze1");
        assert_eq!(zones[&5][&0], "Door");
        assert_eq!(zones.len(), 2);
    }
}
