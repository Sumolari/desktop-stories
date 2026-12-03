use std::fmt;

use crate::image::IndexedImage;
use crate::tile::{TILE_SIZE, Tile};
use crate::zone::Zone;

/// Palette index that is not drawn on the layers above the floor.
/// Checked visually: roofs, trees and characters draw correctly with it.
pub const TRANSPARENT_INDEX: u8 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingTile(pub u16);

impl fmt::Display for MissingTile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "tile {} does not exist", self.0)
    }
}

impl std::error::Error for MissingTile {}

/// Draws the layers of each cell from the floor up.
///
/// # Errors
/// Returns an error when a cell refers to a tile that does not exist.
pub fn render_zone(zone: &Zone, tiles: &[Tile]) -> Result<IndexedImage, MissingTile> {
    let mut image = blank(zone.width * TILE_SIZE, zone.height * TILE_SIZE);
    for (cell_index, cell) in zone.cells.iter().enumerate() {
        let left = (cell_index % zone.width) * TILE_SIZE;
        let top = (cell_index / zone.width) * TILE_SIZE;
        for (layer, tile_id) in cell.iter().enumerate() {
            let Some(tile_id) = *tile_id else { continue };
            let tile = tiles
                .get(usize::from(tile_id))
                .ok_or(MissingTile(tile_id))?;
            draw_tile(&mut image, tile, left, top, layer > 0);
        }
    }
    Ok(image)
}

/// Puts all tiles in one image, `columns` tiles for each row.
#[must_use]
pub fn tile_atlas(tiles: &[Tile], columns: usize) -> IndexedImage {
    let rows = tiles.len().div_ceil(columns);
    let mut image = blank(columns * TILE_SIZE, rows * TILE_SIZE);
    for (index, tile) in tiles.iter().enumerate() {
        let left = (index % columns) * TILE_SIZE;
        let top = (index / columns) * TILE_SIZE;
        draw_tile(&mut image, tile, left, top, false);
    }
    image
}

fn blank(width: usize, height: usize) -> IndexedImage {
    IndexedImage {
        width,
        height,
        pixels: vec![TRANSPARENT_INDEX; width * height],
    }
}

fn draw_tile(image: &mut IndexedImage, tile: &Tile, left: usize, top: usize, transparent: bool) {
    for (y, row) in tile.pixels.as_chunks::<TILE_SIZE>().0.iter().enumerate() {
        let start = (top + y) * image.width + left;
        for (target, &source) in image.pixels[start..start + TILE_SIZE].iter_mut().zip(row) {
            if !transparent || source != TRANSPARENT_INDEX {
                *target = source;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::TILE_PIXELS;

    fn solid(index: u8) -> Tile {
        Tile {
            flags: 0,
            pixels: Box::new([index; TILE_PIXELS]),
        }
    }

    fn with_hole(index: u8) -> Tile {
        let mut tile = solid(index);
        tile.pixels[0] = TRANSPARENT_INDEX;
        tile
    }

    #[test]
    fn upper_layers_keep_floor_under_transparent_pixels() {
        let tiles = [solid(7), with_hole(9)];
        let zone = Zone {
            width: 1,
            height: 1,
            kind: 1,
            unknown: 0,
            cells: vec![[Some(0), Some(1), None]],
        };
        let image = render_zone(&zone, &tiles).unwrap();
        assert_eq!((image.width, image.height), (TILE_SIZE, TILE_SIZE));
        assert_eq!(image.pixels[0], 7, "floor shows through the hole");
        assert_eq!(image.pixels[1], 9, "upper layer covers the floor");
    }

    #[test]
    fn floor_draws_transparent_index_too() {
        let tiles = [with_hole(7)];
        let zone = Zone {
            width: 1,
            height: 1,
            kind: 1,
            unknown: 0,
            cells: vec![[Some(0), None, None]],
        };
        let image = render_zone(&zone, &tiles).unwrap();
        assert_eq!(image.pixels[0], TRANSPARENT_INDEX);
    }

    #[test]
    fn reports_missing_tile() {
        let zone = Zone {
            width: 1,
            height: 1,
            kind: 1,
            unknown: 0,
            cells: vec![[Some(3), None, None]],
        };
        assert_eq!(render_zone(&zone, &[]).unwrap_err(), MissingTile(3));
    }

    #[test]
    fn atlas_places_tiles_in_rows() {
        let atlas = tile_atlas(&[solid(1), solid(2), solid(3)], 2);
        assert_eq!((atlas.width, atlas.height), (2 * TILE_SIZE, 2 * TILE_SIZE));
        assert_eq!(atlas.pixels[TILE_SIZE], 2);
        assert_eq!(atlas.pixels[TILE_SIZE * atlas.width], 3);
    }
}
