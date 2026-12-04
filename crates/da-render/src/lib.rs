//! Pictures of the game: a [`Scene`] of the engine, and the zones and tiles of the game
//! data. This crate reads no files and opens no windows, so every front end (video, PNG,
//! desktop window, browser canvas) can use it.

mod font;
mod zone;

use da_engine::{Command, Scene};
use da_formats::GameData;
use da_formats::image::IndexedImage;
use da_formats::palette::Palette;
use da_formats::tile::TILE_SIZE;

pub use zone::{
    MissingTile, TRANSPARENT_INDEX, render_cells, render_zone, render_zone_with, tile_atlas,
};

/// The largest zone is 18 × 18 cells. Smaller zones are put in the centre.
pub const CANVAS_SIZE: usize = 18 * TILE_SIZE;
/// Height of the status bar below the zone: two lines of text.
pub const BAR_HEIGHT: usize = 48;
const TEXT_SCALE: usize = 2;
const TEXT_MARGIN: usize = 8;
const LINE_SPACING: usize = 18;
const TEXT_COLOR: [u8; 3] = [255, 255, 255];

/// An image with 3 bytes (red, green, blue) for each pixel, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl RgbImage {
    #[must_use]
    pub fn from_indexed(image: &IndexedImage, palette: &Palette) -> Self {
        Self {
            width: image.width,
            height: image.height,
            pixels: image
                .pixels
                .iter()
                .flat_map(|&index| {
                    let color = palette.color(index);
                    [color.r, color.g, color.b]
                })
                .collect(),
        }
    }
}

/// The picture of a scene: the current zone with the hero, centred on a
/// `CANVAS_SIZE` × `CANVAS_SIZE` canvas.
///
/// # Errors
/// Returns an error when the scene refers to a tile that does not exist.
pub fn frame(game: &GameData, scene: &Scene) -> Result<IndexedImage, MissingTile> {
    let zone = render_cells(
        scene.width,
        &scene.cells,
        &game.tiles,
        &scene.sprites,
        &scene.overlays,
    )?;
    let mut canvas = IndexedImage {
        width: CANVAS_SIZE,
        height: CANVAS_SIZE,
        pixels: vec![TRANSPARENT_INDEX; CANVAS_SIZE * CANVAS_SIZE],
    };
    let left = CANVAS_SIZE.saturating_sub(zone.width) / 2;
    let top = CANVAS_SIZE.saturating_sub(zone.height) / 2;
    for (y, row) in zone.pixels.chunks(zone.width).take(CANVAS_SIZE).enumerate() {
        let start = (top + y) * CANVAS_SIZE + left;
        let width = row.len().min(CANVAS_SIZE - left);
        canvas.pixels[start..start + width].copy_from_slice(&row[..width]);
    }
    Ok(canvas)
}

/// The two lines of the status bar: the tick and the command that led to the scene, then
/// the zone, the hero cell, the health and whether a text is on the screen.
#[must_use]
pub fn status_lines(scene: &Scene, command: Command) -> [String; 2] {
    [
        format!("tick {}  input {command}", scene.tick),
        format!(
            "zone {}  hero {},{}  health {}{}",
            scene.zone,
            scene.hero.x,
            scene.hero.y,
            scene.health,
            if scene.message.is_some() {
                "  message"
            } else {
                ""
            }
        ),
    ]
}

/// The picture of a scene with a black status bar below it (see [`status_lines`]).
///
/// # Errors
/// Returns an error when the scene refers to a tile that does not exist.
pub fn frame_with_status(
    game: &GameData,
    scene: &Scene,
    command: Command,
) -> Result<RgbImage, MissingTile> {
    let mut image = RgbImage::from_indexed(&frame(game, scene)?, &game.palette);
    let (width, zone_height) = (image.width, image.height);
    image
        .pixels
        .resize(width * (zone_height + BAR_HEIGHT) * 3, 0);
    image.height = zone_height + BAR_HEIGHT;
    for (line, text) in status_lines(scene, command).iter().enumerate() {
        let top = zone_height + TEXT_MARGIN + line * LINE_SPACING;
        for (x, y) in font::lit_pixels(text, TEXT_SCALE) {
            let x = TEXT_MARGIN + x;
            if x < width {
                let start = ((top + y) * width + x) * 3;
                image.pixels[start..start + 3].copy_from_slice(&TEXT_COLOR);
            }
        }
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use da_engine::Buttons;

    use super::*;

    #[test]
    fn status_text_has_only_characters_of_the_font() {
        let all = Buttons::UP
            .with(Buttons::DOWN)
            .with(Buttons::LEFT)
            .with(Buttons::RIGHT)
            .with(Buttons::ACTION)
            .with(Buttons::PUSH)
            .with(Buttons::ATTACK);
        let drop = Command::DropItemOnHero { item: 1038 };
        let text = format!(
            "tick 1234567890  input {all} {} {drop}  zone 0  hero 1,2  health -5  message",
            Buttons::NONE
        );
        let missing: Vec<char> = text.chars().filter(|&c| font::glyph(c).is_none()).collect();
        assert_eq!(missing, []);
    }
}
