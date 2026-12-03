//! The `TILE` section: a list of records, each a little-endian `u32` of flags
//! followed by 32 × 32 palette indices.

use crate::image::WrongSize;

pub const TILE_SIZE: usize = 32;
pub const TILE_PIXELS: usize = TILE_SIZE * TILE_SIZE;
const RECORD_LEN: usize = 4 + TILE_PIXELS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    /// Raw flag bits. Their meaning is not decoded yet.
    pub flags: u32,
    pub pixels: Box<[u8; TILE_PIXELS]>,
}

/// # Errors
/// Returns an error when the data is not a whole number of tile records.
pub fn parse_tiles(data: &[u8]) -> Result<Vec<Tile>, WrongSize> {
    let (records, rest) = data.as_chunks::<RECORD_LEN>();
    if !rest.is_empty() {
        return Err(WrongSize {
            expected: data.len().next_multiple_of(RECORD_LEN),
            actual: data.len(),
        });
    }
    Ok(records
        .iter()
        .map(|record| Tile {
            flags: u32::from_le_bytes([record[0], record[1], record[2], record[3]]),
            pixels: Box::new(std::array::from_fn(|i| record[4 + i])),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_flags_and_pixels() {
        let mut data = 0x0012_0004_u32.to_le_bytes().to_vec();
        data.extend((0..TILE_PIXELS).map(|i| u8::try_from(i % 256).unwrap()));
        let tiles = parse_tiles(&data).unwrap();
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[0].flags, 0x0012_0004);
        assert_eq!(tiles[0].pixels[255], 255);
        assert_eq!(tiles[0].pixels[256], 0);
    }

    #[test]
    fn rejects_partial_record() {
        assert!(parse_tiles(&[0; RECORD_LEN + 1]).is_err());
    }
}
