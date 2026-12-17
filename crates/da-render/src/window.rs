//! The play area of the main window, with the text bubble of the original over it (see
//! [`crate::bubble`]), and the palette of the window.
//!
//! The window colors are Windows system colors. In the 256 color mode of the original,
//! Windows keeps 20 static palette entries (0 to 9 and 246 to 255) for them; the game
//! palette leaves these entries black, and no tile uses them. [`window_palette`] puts the
//! default static colors there (the table of Wine, `dlls/win32u/dib.c`).

use da_engine::Scene;
use da_formats::GameData;
use da_formats::image::IndexedImage;
use da_formats::palette::{Palette, Rgb};
use da_formats::tile::TILE_SIZE;

use crate::bubble::{self, TextView};
use crate::zone::{MissingTile, Shift, TRANSPARENT_INDEX};

pub(crate) const BLACK: u8 = 0;
/// `0xFFFFFF`: the text bubbles.
pub(crate) const WHITE: u8 = 255;

/// The 20 static entries of the Windows palette, by palette index.
const STATIC_COLORS: [(usize, Rgb); 20] = [
    (0, rgb(0, 0, 0)),
    (1, rgb(128, 0, 0)),
    (2, rgb(0, 128, 0)),
    (3, rgb(128, 128, 0)),
    (4, rgb(0, 0, 128)),
    (5, rgb(128, 0, 128)),
    (6, rgb(0, 128, 128)),
    (7, rgb(192, 192, 192)),
    (8, rgb(192, 220, 192)),
    (9, rgb(166, 202, 240)),
    (246, rgb(255, 251, 240)),
    (247, rgb(160, 160, 164)),
    (248, rgb(128, 128, 128)),
    (249, rgb(255, 0, 0)),
    (250, rgb(0, 255, 0)),
    (251, rgb(255, 255, 0)),
    (252, rgb(0, 0, 255)),
    (253, rgb(255, 0, 255)),
    (254, rgb(0, 255, 255)),
    (255, rgb(255, 255, 255)),
];

const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

/// The palette entry of the static Windows color `color`, or black for another color.
pub(crate) fn static_index(color: Rgb) -> u8 {
    STATIC_COLORS
        .iter()
        .find(|(_, static_color)| *static_color == color)
        .and_then(|(index, _)| u8::try_from(*index).ok())
        .unwrap_or(BLACK)
}

/// `palette` with the static Windows colors in the entries that Windows keeps for them.
#[must_use]
pub fn window_palette(palette: &Palette) -> Palette {
    let mut palette = palette.clone();
    for (index, color) in STATIC_COLORS {
        palette.0[index] = color;
    }
    palette
}

/// The picture of the play area, without the rest of the window. The text bubble shows as
/// `text` tells, or not at all without `text`: then a shell can show the text with its own
/// controls.
///
/// # Errors
/// Returns an error when the scene refers to a tile that does not exist.
pub fn play_area_frame(
    game: &GameData,
    scene: &Scene,
    sprite_shifts: &[Shift],
    text: Option<TextView>,
) -> Result<IndexedImage, MissingTile> {
    let play_area = crate::frame_shifted(game, scene, sprite_shifts)?;
    Ok(with_bubble(play_area, game, scene, text))
}

/// [`play_area_frame`] from `zone`, the whole current zone that [`crate::frame_shifted`]
/// draws, so that a caller that needs the zone too draws it once. This is the play area of
/// the ring: the edge slide puts the new zone at its place, not 1 pixel off as the original.
pub(crate) fn play_area_from_zone(
    game: &GameData,
    scene: &Scene,
    zone: &IndexedImage,
    text: Option<TextView>,
) -> Result<IndexedImage, MissingTile> {
    let play_area = crate::view_from_zone(game, scene, zone, true)?;
    Ok(with_bubble(play_area, game, scene, text))
}

fn with_bubble(
    mut play_area: IndexedImage,
    game: &GameData,
    scene: &Scene,
    text: Option<TextView>,
) -> IndexedImage {
    if let (Some(message), Some(text)) = (&scene.message, text) {
        bubble::draw(&mut play_area, game, message, text);
    }
    play_area
}

/// The pixels of tile `tile` with 4 bytes (red, green, blue, alpha) each, row by row. The
/// pixels of [`TRANSPARENT_INDEX`] are transparent black.
///
/// # Errors
/// Returns an error when the tile does not exist.
pub fn tile_rgba(game: &GameData, tile: u16, palette: &Palette) -> Result<Vec<u8>, MissingTile> {
    Ok(tile_image(game, tile, TILE_SIZE)?
        .pixels
        .iter()
        .flat_map(|&index| {
            if index == TRANSPARENT_INDEX {
                [0; 4]
            } else {
                let color = palette.color(index);
                [color.r, color.g, color.b, u8::MAX]
            }
        })
        .collect())
}

/// The top left `size` × `size` pixels of the tile `item`.
fn tile_image(game: &GameData, item: u16, size: usize) -> Result<IndexedImage, MissingTile> {
    let tile = game.tiles.get(usize::from(item)).ok_or(MissingTile(item))?;
    let pixels = tile
        .pixels
        .chunks(TILE_SIZE)
        .take(size)
        .flat_map(|row| row.iter().take(size))
        .copied()
        .collect();
    Ok(IndexedImage {
        width: size,
        height: size,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_engine::test_game;

    #[test]
    fn the_window_palette_has_the_static_windows_colors() {
        let palette = window_palette(&test_game::game().palette);
        assert_eq!(palette.0[7], rgb(192, 192, 192));
        assert_eq!(palette.0[248], rgb(128, 128, 128));
        assert_eq!(palette.0[255], rgb(255, 255, 255));
    }
}
