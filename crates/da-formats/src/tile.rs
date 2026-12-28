//! The `TILE` section: a list of records, each a little-endian `u32` of flags
//! followed by 32 × 32 palette indices.

use crate::image::WrongSize;

pub const TILE_SIZE: usize = 32;
pub const TILE_PIXELS: usize = TILE_SIZE * TILE_SIZE;
const RECORD_LEN: usize = 4 + TILE_PIXELS;

/// Tile flag bits. Found from the layer where the zones use each tile:
/// floor tiles only on layer 0, object tiles almost only on layer 1, roof tiles only on layer 2.
pub mod flags {
    /// Pixels with the transparent palette index are not drawn.
    pub const TRANSPARENT: u32 = 0x1;
    pub const FLOOR: u32 = 0x2;
    /// Blocks the hero.
    pub const OBJECT: u32 = 0x4;
    /// The hero can push it. Only on 14 tiles (rocks, crates), always on layer 1; zone
    /// scripts expect these cells to become empty without a script, and there is a
    /// `PUSH.WAV` sound.
    pub const PUSHABLE: u32 = 0x8;
    /// Drawn above the hero.
    pub const ROOF: u32 = 0x10;
    /// A weapon item or a weapon frame. On 23 tiles. In `DESKADV.EXE`, only an item with
    /// this flag can be equipped as the weapon.
    pub const WEAPON: u32 = 0x40;
    /// An inventory item. On 102 tiles, all with a name. In `DESKADV.EXE`, the hero takes
    /// such a tile from an item hotspot when it stands on it.
    pub const ITEM: u32 = 0x80;
    /// A frame of a character. On 111 tiles. In `DESKADV.EXE`, a bump into such a tile
    /// goes to the character code, not to the push or hotspot code.
    pub const CHARACTER: u32 = 0x100;
    /// A frame of an enemy, with [`CHARACTER`]. In `DESKADV.EXE`, a bump into such a tile
    /// plays `INDYHURT.WAV` and damages the hero.
    pub const ENEMY: u32 = 0x2_0000;
    /// A frame of a friend, with [`CHARACTER`]. Yoda Stories tests it (0x403BE0, 0x4091C0).
    pub const FRIEND: u32 = 0x4_0000;
    /// On a floor tile: characters do not walk onto it (`DESKADV.EXE`, character moves).
    /// On 50 floor tiles. The same bit is also on item tiles and character frames, where
    /// it has other meanings.
    pub const STOPS_CHARACTERS: u32 = 0x1_0000;
    /// On an item: the item heals when the player drops it on the hero. On 4 tiles. Only
    /// 3 of them heal: `DESKADV.EXE` chooses the amount from the tile number.
    pub const HEALING: u32 = 0x40_0000;
    /// On an item: the item damages the hero when the player drops it on the hero. On 2
    /// tiles, one of them the tequila.
    pub const HARMFUL: u32 = 0x20_0000;
    /// On 2 tiles; one of them is the item "Mapa". In `DESKADV.EXE`, the inventory holds
    /// such an item only once.
    pub const MAP: u32 = 0x10_0000;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    /// Raw flag bits. See [`flags`] for the bits that are known.
    pub flags: u32,
    pub pixels: Box<[u8; TILE_PIXELS]>,
}

impl Tile {
    #[must_use]
    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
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
