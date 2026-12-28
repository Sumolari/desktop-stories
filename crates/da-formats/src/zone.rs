//! The `ZONE` section: the maps.
//!
//! Layout: little-endian `u16` zone count, then one record per zone:
//!
//! | Offset | Type      | Field                                         |
//! |--------|-----------|-----------------------------------------------|
//! | 0      | `[u8; 4]` | `IZON`                                        |
//! | 4      | `u32`     | record length, including these 8 bytes        |
//! | 8      | `u16`     | width in cells                                |
//! | 10     | `u16`     | height in cells                               |
//! | 12     | `u16`     | zone kind (meaning not decoded yet)           |
//! | 14     | `u16`     | unknown, 0 in every zone of the original data |
//! | 16     | `u16` × 3 × width × height | cells, row by row; each cell has 3 tile numbers, `0xFFFF` for none |

use std::fmt;

use crate::bytes::{read_u16_le, read_u32_le};

const MARKER: &[u8; 4] = b"IZON";
const HEADER_LEN: usize = 16;
pub const LAYERS: usize = 3;
pub(crate) const CELL_LEN: usize = LAYERS * 2;
const NO_TILE: u16 = 0xFFFF;

/// One cell of a zone: a tile number for each layer, from the bottom (floor) to the top.
pub type Cell = [Option<u16>; LAYERS];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub width: usize,
    pub height: usize,
    /// Raw zone kind. The meaning of the values is not decoded yet.
    pub kind: u16,
    pub unknown: u16,
    /// `width × height` cells, row by row from the top left.
    pub cells: Vec<Cell>,
}

impl Zone {
    #[must_use]
    pub fn cell(&self, x: usize, y: usize) -> Option<&Cell> {
        if x >= self.width {
            return None;
        }
        self.cells.get(y * self.width + x)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Truncated {
        offset: usize,
    },
    MissingMarker {
        zone: usize,
        offset: usize,
    },
    LengthMismatch {
        zone: usize,
        declared: usize,
        expected: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { offset } => write!(f, "zone data ends at {offset}"),
            Self::MissingMarker { zone, offset } => {
                write!(f, "zone {zone}: no IZON marker at {offset}")
            }
            Self::LengthMismatch {
                zone,
                declared,
                expected,
            } => write!(
                f,
                "zone {zone}: record length is {declared}, but its size needs {expected}"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// # Errors
/// Returns an error when a record is missing its marker, its length does not match its size,
/// or the data ends too early.
pub fn parse_zones(data: &[u8]) -> Result<Vec<Zone>, Error> {
    let count = read_u16_le(data, 0).ok_or(Error::Truncated { offset: 0 })?;
    let mut offset = 2;
    (0..usize::from(count))
        .map(|index| {
            let (zone, len) = parse_zone(data, offset, index)?;
            offset += len;
            Ok(zone)
        })
        .collect()
}

fn parse_zone(data: &[u8], offset: usize, index: usize) -> Result<(Zone, usize), Error> {
    let truncated = Error::Truncated { offset };
    if data.get(offset..offset + MARKER.len()) != Some(MARKER) {
        return Err(Error::MissingMarker {
            zone: index,
            offset,
        });
    }
    let u16_at = |field: usize| read_u16_le(data, offset + field).ok_or(truncated.clone());
    let declared = read_u32_le(data, offset + 4).ok_or(truncated.clone())? as usize;
    let width = usize::from(u16_at(8)?);
    let height = usize::from(u16_at(10)?);
    let kind = u16_at(12)?;
    let unknown = u16_at(14)?;

    let expected = HEADER_LEN + width * height * CELL_LEN;
    if declared != expected {
        return Err(Error::LengthMismatch {
            zone: index,
            declared,
            expected,
        });
    }
    let cell_data = data
        .get(offset + HEADER_LEN..offset + expected)
        .ok_or(truncated)?;
    let cells = parse_cells(cell_data);

    let zone = Zone {
        width,
        height,
        kind,
        unknown,
        cells,
    };
    Ok((zone, declared))
}

pub(crate) fn parse_cells(data: &[u8]) -> Vec<Cell> {
    data.as_chunks::<CELL_LEN>()
        .0
        .iter()
        .map(|cell| {
            std::array::from_fn(|layer| {
                let tile = u16::from_le_bytes([cell[layer * 2], cell[layer * 2 + 1]]);
                (tile != NO_TILE).then_some(tile)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(width: u16, height: u16, kind: u16, tiles: &[u16]) -> Vec<u8> {
        let mut data = MARKER.to_vec();
        let len = HEADER_LEN + tiles.len() * 2;
        data.extend_from_slice(&u32::try_from(len).unwrap().to_le_bytes());
        for field in [width, height, kind, 0] {
            data.extend_from_slice(&field.to_le_bytes());
        }
        for tile in tiles {
            data.extend_from_slice(&tile.to_le_bytes());
        }
        data
    }

    fn section(records: &[Vec<u8>]) -> Vec<u8> {
        let mut data = u16::try_from(records.len()).unwrap().to_le_bytes().to_vec();
        for record in records {
            data.extend_from_slice(record);
        }
        data
    }

    #[test]
    fn reads_cells_and_layers() {
        let tiles = [1, 0xFFFF, 0xFFFF, 2, 3, 0xFFFF];
        let data = section(&[record(2, 1, 8, &tiles), record(1, 1, 1, &[5, 6, 7])]);
        let zones = parse_zones(&data).unwrap();
        assert_eq!(zones.len(), 2);
        assert_eq!(zones[0].kind, 8);
        assert_eq!(zones[0].cell(0, 0), Some(&[Some(1), None, None]));
        assert_eq!(zones[0].cell(1, 0), Some(&[Some(2), Some(3), None]));
        assert_eq!(zones[0].cell(2, 0), None);
        assert_eq!(zones[1].cell(0, 0), Some(&[Some(5), Some(6), Some(7)]));
    }

    #[test]
    fn rejects_missing_marker() {
        let mut data = section(&[record(1, 1, 1, &[0, 0, 0])]);
        data[2] = b'X';
        assert_eq!(
            parse_zones(&data).unwrap_err(),
            Error::MissingMarker { zone: 0, offset: 2 }
        );
    }

    #[test]
    fn rejects_length_that_does_not_match_size() {
        let data = section(&[record(2, 2, 1, &[0, 0, 0])]);
        assert_eq!(
            parse_zones(&data).unwrap_err(),
            Error::LengthMismatch {
                zone: 0,
                declared: 22,
                expected: 40
            }
        );
    }

    #[test]
    fn rejects_truncated_cells() {
        let mut data = section(&[record(1, 1, 1, &[0, 0, 0])]);
        data.pop();
        assert_eq!(
            parse_zones(&data).unwrap_err(),
            Error::Truncated { offset: 2 }
        );
    }
}
