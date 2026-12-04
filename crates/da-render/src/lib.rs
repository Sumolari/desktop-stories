//! Pictures of the game: a [`Scene`] of the engine, and the zones and tiles of the game
//! data. This crate reads no files and opens no windows, so every front end (video, PNG,
//! desktop window, browser canvas) can use it.

mod font;
mod palette_cycle;
mod zone;

use da_engine::{Command, Scene};
use da_formats::GameData;
use da_formats::image::IndexedImage;
use da_formats::palette::Palette;
use da_formats::tile::TILE_SIZE;

pub use palette_cycle::animated_palette;
pub use zone::{
    MissingTile, Shift, TRANSPARENT_INDEX, render_cells, render_zone, render_zone_with, tile_atlas,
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
    frame_shifted(game, scene, &[])
}

/// As [`frame`], with sprite `i` of the scene moved by `sprite_shifts[i]` (see
/// [`render_cells`]).
///
/// # Errors
/// Returns an error when the scene refers to a tile that does not exist.
pub fn frame_shifted(
    game: &GameData,
    scene: &Scene,
    sprite_shifts: &[Shift],
) -> Result<IndexedImage, MissingTile> {
    let zone = render_cells(
        scene.width,
        &scene.cells,
        &game.tiles,
        &scene.sprites,
        sprite_shifts,
        &scene.overlays,
    )?;
    let mut canvas = IndexedImage {
        width: CANVAS_SIZE,
        height: CANVAS_SIZE,
        pixels: vec![TRANSPARENT_INDEX; CANVAS_SIZE * CANVAS_SIZE],
    };
    let (left, top) = zone_origin(zone.width, zone.height);
    for (y, row) in zone.pixels.chunks(zone.width).take(CANVAS_SIZE).enumerate() {
        let start = (top + y) * CANVAS_SIZE + left;
        let width = row.len().min(CANVAS_SIZE - left);
        canvas.pixels[start..start + width].copy_from_slice(&row[..width]);
    }
    Ok(canvas)
}

/// The colors of a scene: the palette of the game, animated for the palette step of the
/// scene.
#[must_use]
pub fn scene_palette(game: &GameData, scene: &Scene) -> Palette {
    animated_palette(&game.palette, scene.palette_step)
}

/// The canvas pixel of the top left corner of a zone picture of `width` × `height`
/// pixels in [`frame`].
#[must_use]
pub fn zone_origin(width: usize, height: usize) -> (usize, usize) {
    (
        CANVAS_SIZE.saturating_sub(width) / 2,
        CANVAS_SIZE.saturating_sub(height) / 2,
    )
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
    let mut image = RgbImage::from_indexed(&frame(game, scene)?, &scene_palette(game, scene));
    let (width, zone_height) = (image.width, image.height);
    image
        .pixels
        .resize(width * (zone_height + BAR_HEIGHT) * 3, 0);
    image.height = zone_height + BAR_HEIGHT;
    for (line, text) in status_lines(scene, command).iter().enumerate() {
        let top = zone_height + TEXT_MARGIN + line * LINE_SPACING;
        draw_text(
            &mut image.pixels,
            width,
            &TEXT_COLOR,
            TEXT_MARGIN,
            top,
            text,
        );
    }
    Ok(image)
}

/// Draws `text` in `color` with its top left at (`left`, `top`), on pixels of
/// `color.len()` bytes each (3 for RGB, 4 for RGBA) in rows of `width` pixels. The parts
/// outside the pixels are not drawn.
pub fn draw_text(
    pixels: &mut [u8],
    width: usize,
    color: &[u8],
    left: usize,
    top: usize,
    text: &str,
) {
    let size = color.len();
    let height = pixels.len() / (width * size).max(1);
    for (x, y) in font::lit_pixels(text, TEXT_SCALE) {
        let (x, y) = (left + x, top + y);
        if x < width && y < height {
            let start = (y * width + x) * size;
            pixels[start..start + size].copy_from_slice(color);
        }
    }
}

/// Draws debug lines in white on a black box at the top left of RGBA pixels in rows of
/// `width` pixels.
pub fn draw_debug_lines(rgba: &mut [u8], width: usize, lines: &[String]) {
    if width == 0 {
        return;
    }
    let advance = (font::GLYPH_WIDTH + 1) * TEXT_SCALE;
    let longest = lines
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    let box_width = (2 * TEXT_MARGIN + longest * advance).min(width);
    let box_height = 2 * TEXT_MARGIN + lines.len() * LINE_SPACING;
    for row in rgba.chunks_exact_mut(width * 4).take(box_height) {
        for pixel in row[..box_width * 4].as_chunks_mut::<4>().0 {
            *pixel = [0, 0, 0, u8::MAX];
        }
    }
    for (line, text) in lines.iter().enumerate() {
        let top = TEXT_MARGIN + line * LINE_SPACING;
        draw_text(rgba, width, &[255, 255, 255, 255], TEXT_MARGIN, top, text);
    }
}

#[cfg(test)]
mod tests {
    use da_engine::Buttons;

    use super::*;

    #[test]
    fn debug_lines_are_white_on_a_black_box_and_use_only_characters_of_the_font() {
        let text = "fps 59.9  avg 60.0  1% low 48.2".to_owned();
        assert!(
            text.chars()
                .all(|character| font::glyph(character).is_some())
        );
        let width = 400;
        let mut rgba = vec![7; width * 100 * 4];
        draw_debug_lines(&mut rgba, width, &[text]);
        let pixels = rgba.as_chunks::<4>().0;
        assert_eq!(pixels[0], [0, 0, 0, 255], "the box");
        assert!(pixels.contains(&[255; 4]), "the text");
        assert_eq!(pixels[pixels.len() - 1], [7; 4], "outside the box");
        draw_debug_lines(&mut [], 0, &["no width".to_owned()]);
    }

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
