use std::fmt;

use da_engine::Sprite;
use da_formats::image::IndexedImage;
use da_formats::palette::Palette;
use da_formats::tile::{TILE_SIZE, Tile};
use da_formats::zone::{LAYERS, Zone};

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
    render_zone_with(zone, tiles, &[], &[])
}

/// The sums of the red, green and blue values of all pixels of the picture of
/// [`render_zone`] in `palette`, and the count of its pixels, without the picture: a pixel
/// has the index of the highest layer of its cell where the tile pixel is not
/// [`TRANSPARENT_INDEX`], else that index.
///
/// # Errors
/// Returns an error when a cell refers to a tile that does not exist.
pub fn zone_color_sum(
    zone: &Zone,
    tiles: &[Tile],
    palette: &Palette,
) -> Result<([u64; 3], u64), MissingTile> {
    let colors = palette.0.map(|rgb| [rgb.r, rgb.g, rgb.b].map(u64::from));
    let add = |sum: &mut [u64; 3], index: u8| {
        for (total, value) in sum.iter_mut().zip(colors[usize::from(index)]) {
            *total += value;
        }
    };
    // A zone has the same floor tiles in many cells: each one is summed once.
    let mut tile_sums = std::collections::HashMap::new();
    let mut sum = [0_u64; 3];
    let height = zone.cells.len().checked_div(zone.width).unwrap_or(0);
    let cells = zone.width * height;
    for cell in zone.cells.iter().take(cells) {
        let mut layers: [&[u8]; LAYERS] = [&[]; LAYERS];
        let mut count = 0;
        let mut single = None;
        for &tile_id in cell.iter().rev().flatten() {
            let tile = tiles
                .get(usize::from(tile_id))
                .ok_or(MissingTile(tile_id))?;
            layers[count] = &tile.pixels[..];
            count += 1;
            single = Some(tile_id);
        }
        let cell_sum = match (&layers[..count], single) {
            ([only], Some(tile_id)) => *tile_sums.entry(tile_id).or_insert_with(|| {
                let mut tile_sum = [0; 3];
                only.iter().for_each(|&index| add(&mut tile_sum, index));
                tile_sum
            }),
            (highest_first, _) => {
                let mut cell_sum = [0; 3];
                for pixel in 0..TILE_SIZE * TILE_SIZE {
                    let index = highest_first
                        .iter()
                        .map(|layer| layer[pixel])
                        .find(|&index| index != TRANSPARENT_INDEX)
                        .unwrap_or(TRANSPARENT_INDEX);
                    add(&mut cell_sum, index);
                }
                cell_sum
            }
        };
        for (total, value) in sum.iter_mut().zip(cell_sum) {
            *total += value;
        }
    }
    Ok((sum, (cells * TILE_SIZE * TILE_SIZE) as u64))
}

/// Draws the floor and object layers, then the sprites, then the roof layer, then the
/// overlays. Overlays are tiles that a script drew on the screen, above everything.
///
/// # Errors
/// Returns an error when a cell, a sprite or an overlay refers to a tile that does not
/// exist.
pub fn render_zone_with(
    zone: &Zone,
    tiles: &[Tile],
    sprites: &[Sprite],
    overlays: &[Sprite],
) -> Result<IndexedImage, MissingTile> {
    render_cells(zone.width, &zone.cells, tiles, sprites, &[], overlays)
}

/// A move of a sprite from its cell, in pixels: for example, a hero that walks from one
/// cell to the next one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Shift {
    pub x: isize,
    pub y: isize,
}

impl Shift {
    pub const NONE: Self = Self { x: 0, y: 0 };
}

/// As [`render_zone_with`], for the cells of a zone that is `width` cells wide. Sprite
/// `i` moves by `sprite_shifts[i]`, or not at all if `sprite_shifts` is shorter; the
/// parts outside the zone are not drawn.
///
/// # Errors
/// Returns an error when a cell, a sprite or an overlay refers to a tile that does not
/// exist.
pub fn render_cells(
    width: usize,
    cells: &[[Option<u16>; LAYERS]],
    tiles: &[Tile],
    sprites: &[Sprite],
    sprite_shifts: &[Shift],
    overlays: &[Sprite],
) -> Result<IndexedImage, MissingTile> {
    let height = cells.len().checked_div(width).unwrap_or(0);
    let tile = |tile_id: u16| tiles.get(usize::from(tile_id)).ok_or(MissingTile(tile_id));
    let mut image = blank(width * TILE_SIZE, height * TILE_SIZE);
    let draw_layers = |image: &mut IndexedImage, layers: std::ops::Range<usize>| {
        for (cell_index, cell) in cells.iter().enumerate() {
            let left = (cell_index % width) * TILE_SIZE;
            let top = (cell_index / width) * TILE_SIZE;
            for layer in layers.clone() {
                let Some(tile_id) = cell[layer] else { continue };
                draw_tile(image, tile(tile_id)?, left, top, layer > 0);
            }
        }
        Ok(())
    };
    let draw_sprites = |image: &mut IndexedImage, sprites: &[Sprite], shifts: &[Shift]| {
        for (index, sprite) in sprites.iter().enumerate() {
            let shift = shifts.get(index).copied().unwrap_or_default();
            if sprite.x < width && sprite.y < height {
                let left = (sprite.x * TILE_SIZE).cast_signed() + shift.x;
                let top = (sprite.y * TILE_SIZE).cast_signed() + shift.y;
                draw_clipped_tile(image, tile(sprite.tile)?, left, top);
            }
        }
        Ok(())
    };
    draw_layers(&mut image, 0..LAYERS - 1)?;
    draw_sprites(&mut image, sprites, sprite_shifts)?;
    draw_layers(&mut image, LAYERS - 1..LAYERS)?;
    draw_sprites(&mut image, overlays, &[])?;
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

/// Draws the parts of a transparent tile that are in the image. `left` and `top` can be
/// outside the image.
fn draw_clipped_tile(image: &mut IndexedImage, tile: &Tile, left: isize, top: isize) {
    for (y, row) in tile.pixels.as_chunks::<TILE_SIZE>().0.iter().enumerate() {
        let Some(target_y) = top
            .checked_add_unsigned(y)
            .and_then(|y| usize::try_from(y).ok())
        else {
            continue;
        };
        if target_y >= image.height {
            break;
        }
        for (x, &source) in row.iter().enumerate() {
            let target_x = left
                .checked_add_unsigned(x)
                .and_then(|x| usize::try_from(x).ok());
            match target_x {
                Some(target_x) if target_x < image.width && source != TRANSPARENT_INDEX => {
                    image.pixels[target_y * image.width + target_x] = source;
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_formats::tile::TILE_PIXELS;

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
    fn the_color_sum_is_the_sum_of_the_zone_picture() {
        let mut mixed = solid(3);
        mixed.pixels[..TILE_SIZE].fill(TRANSPARENT_INDEX);
        mixed.pixels[TILE_SIZE..2 * TILE_SIZE].fill(5);
        let tiles = [solid(7), with_hole(9), mixed, with_hole(2)];
        let zone = Zone {
            width: 3,
            height: 2,
            kind: 1,
            unknown: 0,
            cells: vec![
                [Some(0), Some(1), None],
                [Some(3), None, None],
                [None, None, None],
                [Some(0), Some(2), Some(1)],
                [None, Some(3), Some(2)],
                [Some(2), None, Some(3)],
            ],
        };
        let palette = Palette(std::array::from_fn(|index| {
            let index = u8::try_from(index).unwrap();
            da_formats::palette::Rgb {
                r: index,
                g: index.wrapping_mul(7),
                b: 255 - index,
            }
        }));
        let picture = render_zone(&zone, &tiles).unwrap();
        let mut expected = [0_u64; 3];
        for &index in &picture.pixels {
            let color = palette.color(index);
            for (total, value) in expected.iter_mut().zip([color.r, color.g, color.b]) {
                *total += u64::from(value);
            }
        }
        assert_eq!(
            zone_color_sum(&zone, &tiles, &palette).unwrap(),
            (expected, picture.pixels.len() as u64)
        );
        let missing = Zone {
            cells: vec![[Some(0), Some(8), None]],
            width: 1,
            height: 1,
            ..zone
        };
        assert_eq!(
            zone_color_sum(&missing, &tiles, &palette),
            Err(MissingTile(8))
        );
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
    fn a_shifted_sprite_is_drawn_between_cells_and_clipped_at_the_edge() {
        let tiles = [solid(1), solid(5)];
        let cells = vec![[Some(0), None, None]; 2];
        let hero = [Sprite {
            x: 0,
            y: 0,
            tile: 1,
        }];
        let half = TILE_SIZE.cast_signed() / 2;
        let image =
            render_cells(2, &cells, &tiles, &hero, &[Shift { x: half, y: 0 }], &[]).unwrap();
        let row: Vec<u8> = image.pixels[..image.width].to_vec();
        assert_eq!(row[TILE_SIZE / 2 - 1], 1, "floor before the hero");
        assert_eq!(
            row[TILE_SIZE / 2],
            5,
            "the hero starts half a cell to the right"
        );
        assert_eq!(row[TILE_SIZE + TILE_SIZE / 2 - 1], 5);
        assert_eq!(row[TILE_SIZE + TILE_SIZE / 2], 1, "floor after the hero");

        let left = render_cells(
            2,
            &cells,
            &tiles,
            &hero,
            &[Shift { x: -half, y: -half }],
            &[],
        );
        let left = left.unwrap();
        assert_eq!(left.pixels[0], 5, "the part in the zone is drawn");
        assert_eq!(left.pixels[left.width * (TILE_SIZE / 2)], 1);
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
    fn sprite_goes_between_objects_and_roof() {
        let mut roof = solid(5);
        roof.pixels[1] = TRANSPARENT_INDEX;
        let tiles = [solid(7), with_hole(9), solid(3), roof];
        let zone = Zone {
            width: 2,
            height: 1,
            kind: 1,
            unknown: 0,
            cells: vec![[Some(0), Some(1), Some(3)], [Some(0), None, None]],
        };
        let sprites = [
            Sprite {
                x: 0,
                y: 0,
                tile: 2,
            },
            Sprite {
                x: 1,
                y: 0,
                tile: 2,
            },
        ];
        let image = render_zone_with(&zone, &tiles, &sprites, &[]).unwrap();
        assert_eq!(image.pixels[0], 5, "roof covers the sprite");
        assert_eq!(image.pixels[1], 3, "sprite covers the object");
        assert_eq!(image.pixels[TILE_SIZE], 3, "sprite on the second cell");
    }

    #[test]
    fn overlay_covers_the_roof_except_its_transparent_pixels() {
        let tiles = [solid(7), solid(5), with_hole(2)];
        let zone = Zone {
            width: 1,
            height: 1,
            kind: 1,
            unknown: 0,
            cells: vec![[Some(0), None, Some(1)]],
        };
        let overlay = Sprite {
            x: 0,
            y: 0,
            tile: 2,
        };
        let image = render_zone_with(&zone, &tiles, &[], &[overlay]).unwrap();
        assert_eq!(image.pixels[0], 5, "roof shows through the hole");
        assert_eq!(image.pixels[1], 2, "overlay covers the roof");
    }

    #[test]
    fn atlas_places_tiles_in_rows() {
        let atlas = tile_atlas(&[solid(1), solid(2), solid(3)], 2);
        assert_eq!((atlas.width, atlas.height), (2 * TILE_SIZE, 2 * TILE_SIZE));
        assert_eq!(atlas.pixels[TILE_SIZE], 2);
        assert_eq!(atlas.pixels[TILE_SIZE * atlas.width], 3);
    }
}
