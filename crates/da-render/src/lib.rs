//! Pictures of the game: a [`Scene`] of the engine, and the zones and tiles of the game
//! data. This crate reads no files and opens no windows, so every front end (video, PNG,
//! desktop window, browser canvas) can use it.

mod bdf_font;
mod bubble;
mod font;
mod palette_cycle;
mod ring;
mod window;
mod zone;

use std::ops::Range;

use da_engine::generator::SIDE;
use da_engine::{Command, MapScene, Point, Scene, SlideScene, map_view};
use da_formats::GameData;
use da_formats::help::Picture;
use da_formats::image::IndexedImage;
use da_formats::palette::Palette;
use da_formats::tile::TILE_SIZE;

pub use bubble::{BubbleButton, TextView, button_at as bubble_button_at, last_scroll};
pub use palette_cycle::animated_palette;
pub use ring::{
    BlockedTiles, Edge, OldZone, RING_SIZE, RingEdges, RingFrame, RingPicture, RingRect, RingStep,
    RingStyle, RingTiles, RingZone, play_area_ring_frame, ring_tiles,
};
pub use window::{play_area_frame, tile_rgba, window_frame, window_palette};
pub use zone::{
    MissingTile, Shift, TRANSPARENT_INDEX, render_cells, render_zone, render_zone_with, tile_atlas,
};

/// The play area of the original: a view of 9 × 9 cells of the zone, at the view origin
/// of the scene.
pub const VIEW_SIZE: usize = 9 * TILE_SIZE;
/// The cells on one side of the play area.
const VIEW_CELLS: usize = VIEW_SIZE / TILE_SIZE;
/// Palette index 0 is black in the game palette.
const BLACK: u8 = 0;
/// [`frame_with_status`] draws the view this many times larger, so that the status bar
/// has space for its text.
pub const STATUS_FRAME_SCALE: usize = 2;
/// Width of the pictures of [`frame_with_status`].
pub const STATUS_FRAME_WIDTH: usize = VIEW_SIZE * STATUS_FRAME_SCALE;
/// Height of the status bar below the view: two lines of text.
pub const BAR_HEIGHT: usize = 48;
const TEXT_SCALE: usize = 2;
const TEXT_MARGIN: usize = 8;
const LINE_SPACING: usize = 18;
const TEXT_COLOR: [u8; 3] = [255, 255, 255];
/// The debug lines are on the play area, which is small: smaller text.
const DEBUG_TEXT_SCALE: usize = 1;
const DEBUG_MARGIN: usize = 4;
const DEBUG_LINE_SPACING: usize = 9;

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

/// The picture of a scene: the play area, [`VIEW_SIZE`] × [`VIEW_SIZE`] pixels of the
/// current zone with the hero, from the view origin of the scene. The parts out of the
/// zone are transparent.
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
    if let Some(map) = &scene.map {
        return map_picture(game, map);
    }
    let zone = zone_picture(game, scene, sprite_shifts)?;
    view_from_zone(game, scene, &zone, false)
}

/// The whole current zone of `scene` with its sprites (see [`render_cells`]).
fn zone_picture(
    game: &GameData,
    scene: &Scene,
    sprite_shifts: &[Shift],
) -> Result<IndexedImage, MissingTile> {
    render_cells(
        scene.width,
        &scene.cells,
        &game.tiles,
        &scene.sprites,
        sprite_shifts,
        &scene.overlays,
    )
}

/// The play area of [`frame_shifted`] from `zone`, the picture of [`zone_picture`]. With
/// `exact_slide`, the edge slide puts the new zone where it is (see [`slide_view`]).
fn view_from_zone(
    game: &GameData,
    scene: &Scene,
    zone: &IndexedImage,
    exact_slide: bool,
) -> Result<IndexedImage, MissingTile> {
    let mut view = if scene.start_up_image {
        game.startup_image.clone()
    } else {
        view_of(zone, scene.view)
    };
    if let Some(slide) = &scene.slide {
        view = slide_view(game, slide, zone, scene.view, exact_slide)?;
    }
    if let Some(frame) = scene.zone_change_frame {
        hide_rings(&mut view, frame);
    }
    Ok(view)
}

/// The play area in a step of the edge slide: the old picture moves out to the side
/// opposite the walk, and the new zone comes in after it.
///
/// The copies of the original (`seg4:0x47B8`) put the new zone 1 pixel too far: they use
/// 287 and 559 where 288 and 560 are correct. In a walk to the right or down, the last
/// column or row of the play area keeps the old picture until the slide ends. With
/// `exact` (the play area in the ring, where the ring around shows the zones at their
/// places), the new zone is at its place and no line keeps the old picture.
fn slide_view(
    game: &GameData,
    slide: &SlideScene,
    new_zone: &IndexedImage,
    new_origin: Point,
    exact: bool,
) -> Result<IndexedImage, MissingTile> {
    let old_zone = render_cells(
        slide.width,
        &slide.cells,
        &game.tiles,
        &slide.sprites,
        &[],
        &[],
    )?;
    let old = view_of(&old_zone, slide.view);
    let size = isize::try_from(VIEW_SIZE).unwrap_or(isize::MAX);
    let last = size - 1;
    let edge = if exact { size } else { last };
    let shift = isize::try_from(slide.shift.min(VIEW_SIZE)).unwrap_or(size);
    let gap = edge - shift;
    let vertical = slide.heading.dx == 0;
    let forward = slide.heading.dx > 0 || slide.heading.dy > 0;
    let mut view = old.clone();
    for (index, pixel) in view.pixels.iter_mut().enumerate() {
        let (x, y) = (index % VIEW_SIZE, index / VIEW_SIZE);
        let at = isize::try_from(if vertical { y } else { x }).unwrap_or(0);
        let old_at = |at: isize| {
            let at = at.cast_unsigned();
            if vertical {
                old.pixels[at * VIEW_SIZE + x]
            } else {
                old.pixels[y * VIEW_SIZE + at]
            }
        };
        let new_at = |offset: isize| {
            let (dx, dy) = if vertical { (0, offset) } else { (offset, 0) };
            let zone_x = zone_pixel(new_origin.x, x, dx)?;
            let zone_y = zone_pixel(new_origin.y, y, dy)?;
            (zone_x < new_zone.width && zone_y < new_zone.height)
                .then(|| new_zone.pixels[zone_y * new_zone.width + zone_x])
        };
        *pixel = match (forward, at) {
            (true, at) if at < gap => old_at(at + shift),
            (true, at) if at < edge => new_at(-gap).unwrap_or(TRANSPARENT_INDEX),
            (true, _) => old_at(last),
            (false, at) if at >= shift => old_at(at - shift),
            (false, _) => new_at(gap).unwrap_or(TRANSPARENT_INDEX),
        };
    }
    Ok(view)
}

/// Whether frame `frame` of a zone change shows ring `ring` of the play area (see
/// [`da_engine::GameState::zone_change_frame`]): ring 0 is the edge, ring 4 the center.
fn shows_ring(frame: u8, ring: usize) -> bool {
    match frame {
        0..=4 => ring > usize::from(frame),
        5 => false,
        _ => ring >= usize::from(10_u8.saturating_sub(frame.min(9))),
    }
}

fn hide_rings(view: &mut IndexedImage, frame: u8) {
    for (index, pixel) in view.pixels.iter_mut().enumerate() {
        let (x, y) = (index % VIEW_SIZE / TILE_SIZE, index / VIEW_SIZE / TILE_SIZE);
        let ring = x.min(y).min(VIEW_CELLS - 1 - x).min(VIEW_CELLS - 1 - y);
        if !shows_ring(frame, ring) {
            *pixel = BLACK;
        }
    }
}

/// The world map in the play area, as [`da_engine::map_view`] describes it.
fn map_picture(game: &GameData, map: &MapScene) -> Result<IndexedImage, MissingTile> {
    let mut view = IndexedImage {
        width: VIEW_SIZE,
        height: VIEW_SIZE,
        pixels: vec![map_view::BACKGROUND; VIEW_SIZE * VIEW_SIZE],
    };
    let tile_pixels = |tile: u16| {
        game.tiles
            .get(usize::from(tile))
            .map(|found| &found.pixels)
            .ok_or(MissingTile(tile))
    };
    let corner = |cell: usize| map_view::MARGIN + map_view::ICON_SIZE * cell;
    for (index, icon) in map.icons.iter().enumerate() {
        let Some(icon) = *icon else { continue };
        let pixels = tile_pixels(icon)?;
        let (left, top) = (corner(index % SIDE), corner(index / SIDE));
        for y in 0..map_view::ICON_SIZE {
            let start = (top + y) * VIEW_SIZE + left;
            view.pixels[start..start + map_view::ICON_SIZE]
                .copy_from_slice(&pixels[y * TILE_SIZE..y * TILE_SIZE + map_view::ICON_SIZE]);
        }
    }
    if let Some(marker) = map.marker {
        let pixels = tile_pixels(marker.tile)?;
        let (left, top) = (corner(marker.x), corner(marker.y));
        for (y, row) in pixels.as_chunks::<TILE_SIZE>().0.iter().enumerate() {
            let start = (top + y) * VIEW_SIZE + left;
            for (target, &source) in view.pixels[start..start + TILE_SIZE].iter_mut().zip(row) {
                if source != TRANSPARENT_INDEX {
                    *target = source;
                }
            }
        }
    }
    Ok(view)
}

/// The [`VIEW_SIZE`] × [`VIEW_SIZE`] part of `zone` with its top left corner at `origin`.
fn view_of(zone: &IndexedImage, origin: Point) -> IndexedImage {
    let mut view = IndexedImage {
        width: VIEW_SIZE,
        height: VIEW_SIZE,
        pixels: vec![TRANSPARENT_INDEX; VIEW_SIZE * VIEW_SIZE],
    };
    for (view_y, view_row) in view
        .pixels
        .as_chunks_mut::<VIEW_SIZE>()
        .0
        .iter_mut()
        .enumerate()
    {
        let Some(zone_y) = zone_pixel(origin.y, view_y, 0).filter(|&y| y < zone.height) else {
            continue;
        };
        for (view_x, pixel) in view_row.iter_mut().enumerate() {
            if let Some(zone_x) = zone_pixel(origin.x, view_x, 0).filter(|&x| x < zone.width) {
                *pixel = zone.pixels[zone_y * zone.width + zone_x];
            }
        }
    }
    view
}

/// The zone pixel at `view + offset` pixels from the view origin `origin`, if it is not
/// before the zone.
fn zone_pixel(origin: i32, view: usize, offset: isize) -> Option<usize> {
    usize::try_from(i64::from(origin) + i64::try_from(view).ok()? + i64::try_from(offset).ok()?)
        .ok()
}

/// The colors of a scene: the palette of the game, animated for the palette step of the
/// scene.
#[must_use]
pub fn scene_palette(game: &GameData, scene: &Scene) -> Palette {
    animated_palette(&game.palette, scene.palette_step)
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

/// The picture of a scene, [`STATUS_FRAME_SCALE`] times larger, with a black status bar
/// below it (see [`status_lines`]). For videos and picture files.
///
/// # Errors
/// Returns an error when the scene refers to a tile that does not exist.
pub fn frame_with_status(
    game: &GameData,
    scene: &Scene,
    command: Command,
) -> Result<RgbImage, MissingTile> {
    let view = scaled(&frame(game, scene)?, STATUS_FRAME_SCALE);
    let mut image = RgbImage::from_indexed(&view, &scene_palette(game, scene));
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

/// `image` with each pixel as a square of `factor` × `factor` pixels.
fn scaled(image: &IndexedImage, factor: usize) -> IndexedImage {
    let width = image.width * factor;
    let pixels = image
        .pixels
        .chunks_exact(image.width.max(1))
        .flat_map(|row| {
            let wide: Vec<u8> = row
                .iter()
                .flat_map(|&pixel| std::iter::repeat_n(pixel, factor))
                .collect();
            std::iter::repeat_n(wide, factor).flatten()
        })
        .collect();
    IndexedImage {
        width,
        height: image.height * factor,
        pixels,
    }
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
    draw_scaled_text(pixels, width, color, (left, top), text, TEXT_SCALE);
}

/// As [`draw_text`], with the font `scale` times larger than its glyphs.
fn draw_scaled_text(
    pixels: &mut [u8],
    width: usize,
    color: &[u8],
    (left, top): (usize, usize),
    text: &str,
    scale: usize,
) {
    let size = color.len();
    let height = pixels.len() / (width * size).max(1);
    for (x, y) in font::lit_pixels(text, scale) {
        let (x, y) = (left + x, top + y);
        if x < width && y < height {
            let start = (y * width + x) * size;
            pixels[start..start + size].copy_from_slice(color);
        }
    }
}

/// The pixels from one line of a front-end dialog to the next: the height of the bubble
/// font.
pub const DIALOG_LINE_HEIGHT: usize = 13;
const DIALOG_MARGIN: usize = 8;

/// The width of `text` in pixels in a dialog of [`draw_dialog`].
#[must_use]
pub fn dialog_text_width(text: &str) -> usize {
    usize::try_from(bdf_font::BUBBLE.width(text)).unwrap_or(0)
}

/// A picture in a dialog of [`draw_dialog`]: its top is at the top of dialog line `line`
/// (less than 0 when it starts above the first line), and it shows only in the dialog
/// lines `lines`.
pub struct DialogPicture<'a> {
    pub line: isize,
    pub lines: Range<usize>,
    pub picture: &'a Picture,
}

/// Draws a modal dialog of the front ends: `lines` in black, in the font of the text
/// bubbles, on a white box with a black border in the middle of RGBA pixels in rows of
/// `width` pixels, and the `pictures` in their lines.
pub fn draw_dialog(
    rgba: &mut [u8],
    width: usize,
    lines: &[String],
    pictures: &[DialogPicture<'_>],
) {
    const PAPER: u8 = 0;
    const INK: u8 = 1;
    let font = &*bdf_font::BUBBLE;
    let height = rgba.len() / (width * 4).max(1);
    let text_width = lines
        .iter()
        .map(|line| usize::try_from(font.width(line)).unwrap_or(0))
        .max()
        .unwrap_or(0);
    let box_width = (text_width + 2 * DIALOG_MARGIN).min(width);
    let box_height = (lines.len() * DIALOG_LINE_HEIGHT + 2 * DIALOG_MARGIN).min(height);
    let mut image = IndexedImage {
        width: box_width,
        height: box_height,
        pixels: vec![PAPER; box_width * box_height],
    };
    for y in 0..box_height {
        for x in 0..box_width {
            if x == 0 || y == 0 || x + 1 == box_width || y + 1 == box_height {
                image.pixels[y * box_width + x] = INK;
            }
        }
    }
    for (index, line) in lines.iter().enumerate() {
        let top = DIALOG_MARGIN + index * DIALOG_LINE_HEIGHT;
        let (Ok(x), Ok(y)) = (i32::try_from(DIALOG_MARGIN), i32::try_from(top)) else {
            continue;
        };
        font.draw(&mut image, x, y, line, INK);
    }
    let left = (width - box_width) / 2;
    let top = (height - box_height) / 2;
    for (row, pixels) in image.pixels.chunks_exact(box_width.max(1)).enumerate() {
        for (column, &pixel) in pixels.iter().enumerate() {
            let start = ((top + row) * width + left + column) * 4;
            let value = if pixel == INK { 0 } else { u8::MAX };
            rgba[start..start + 4].copy_from_slice(&[value, value, value, u8::MAX]);
        }
    }
    for picture in pictures {
        draw_dialog_picture(rgba, width, (left, top), (box_width, box_height), picture);
    }
}

fn draw_dialog_picture(
    rgba: &mut [u8],
    width: usize,
    (left, top): (usize, usize),
    (box_width, box_height): (usize, usize),
    shown: &DialogPicture<'_>,
) {
    let picture = shown.picture;
    let first = shown.lines.start * DIALOG_LINE_HEIGHT;
    let end = shown.lines.end * DIALOG_LINE_HEIGHT;
    let line_top = shown.line * isize::try_from(DIALOG_LINE_HEIGHT).unwrap_or(0);
    for (row, pixels) in picture
        .pixels
        .chunks_exact(picture.width.max(1))
        .enumerate()
    {
        let Ok(y) = usize::try_from(line_top + isize::try_from(row).unwrap_or(isize::MAX)) else {
            continue;
        };
        if y < first || y >= end || DIALOG_MARGIN + y + 1 >= box_height {
            continue;
        }
        for (column, &[red, green, blue]) in pixels.iter().enumerate() {
            if DIALOG_MARGIN + column + 1 >= box_width {
                break;
            }
            let start = ((top + DIALOG_MARGIN + y) * width + left + DIALOG_MARGIN + column) * 4;
            rgba[start..start + 4].copy_from_slice(&[red, green, blue, u8::MAX]);
        }
    }
}

/// Draws debug lines in white on a black box at the top left of RGBA pixels in rows of
/// `width` pixels.
pub fn draw_debug_lines(rgba: &mut [u8], width: usize, lines: &[String]) {
    if width == 0 {
        return;
    }
    let advance = (font::GLYPH_WIDTH + 1) * DEBUG_TEXT_SCALE;
    let longest = lines
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);
    let box_width = (2 * DEBUG_MARGIN + longest * advance).min(width);
    let box_height = 2 * DEBUG_MARGIN + lines.len() * DEBUG_LINE_SPACING;
    for row in rgba.chunks_exact_mut(width * 4).take(box_height) {
        for pixel in row[..box_width * 4].as_chunks_mut::<4>().0 {
            *pixel = [0, 0, 0, u8::MAX];
        }
    }
    for (line, text) in lines.iter().enumerate() {
        let top = DEBUG_MARGIN + line * DEBUG_LINE_SPACING;
        let white = [u8::MAX; 4];
        draw_scaled_text(
            rgba,
            width,
            &white,
            (DEBUG_MARGIN, top),
            text,
            DEBUG_TEXT_SCALE,
        );
    }
}

#[cfg(test)]
mod tests {
    use da_engine::Buttons;

    use super::*;

    /// The rings that each frame of a door shows in QEMU (`qemu/shots/dd05.png` to
    /// `dd15.png`): ring 0 is the edge of the play area, ring 4 the center cell.
    #[test]
    fn the_frames_of_a_zone_change_show_the_rings_of_the_original() {
        let shown = |frame| {
            (0..=4)
                .filter(|&ring| shows_ring(frame, ring))
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(0), [1, 2, 3, 4]);
        assert_eq!(shown(3), [4]);
        assert_eq!(shown(4), []);
        assert_eq!(shown(5), []);
        assert_eq!(shown(6), [4]);
        assert_eq!(shown(9), [1, 2, 3, 4]);
        assert_eq!(shown(10), [1, 2, 3, 4]);
    }

    #[test]
    fn the_slide_moves_the_old_picture_out_and_the_new_zone_in_1_pixel_off_as_the_original() {
        let game = da_engine::test_game::game();
        let width = 2 * VIEW_SIZE;
        let new = IndexedImage {
            width,
            height: width,
            pixels: (0..width * width)
                .map(|i| u8::try_from(100 + (i % width + i / width) % 150).unwrap())
                .collect(),
        };
        let slide = |dx, dy, shift| SlideScene {
            width: VIEW_CELLS,
            cells: vec![[Some(da_engine::test_game::FLOOR), None, None]; VIEW_CELLS * VIEW_CELLS],
            view: Point::default(),
            sprites: Vec::new(),
            heading: da_engine::Heading { dx, dy },
            shift,
            sides: da_engine::SideZones::default(),
        };
        let at = |(dx, dy), shift, origin: (i32, i32), x, y| {
            let origin = Point {
                x: origin.0,
                y: origin.1,
            };
            slide_view(&game, &slide(dx, dy, shift), &new, origin, false)
                .unwrap()
                .pixels[y * VIEW_SIZE + x]
        };
        let old = 0;
        let (right, left, down, up) = ((1, 0), (-1, 0), (0, 1), (0, -1));
        let row = |heading, origin, xs: [usize; 4]| xs.map(|x| at(heading, 32, origin, x, 0));
        let column = |heading, origin, ys: [usize; 4]| ys.map(|y| at(heading, 32, origin, 0, y));
        assert_eq!(
            row(right, (0, 0), [254, 255, 286, 287]),
            [old, 100, 131, old]
        );
        assert_eq!(row(left, (288, 0), [0, 31, 32, 287]), [193, 224, old, old]);
        assert_eq!(
            column(down, (0, 0), [254, 255, 286, 287]),
            [old, 100, 131, old]
        );
        assert_eq!(column(up, (0, 288), [0, 31, 32, 287]), [193, 224, old, old]);
        assert_eq!(
            at(left, 288, (288, 0), 0, 0),
            237,
            "the column left of the view"
        );
        let exact = |(dx, dy), origin: (i32, i32), x, y| {
            let origin = Point {
                x: origin.0,
                y: origin.1,
            };
            slide_view(&game, &slide(dx, dy, 32), &new, origin, true)
                .unwrap()
                .pixels[y * VIEW_SIZE + x]
        };
        let exact_row = |heading, origin, xs: [usize; 4]| xs.map(|x| exact(heading, origin, x, 0));
        assert_eq!(
            exact_row(right, (0, 0), [255, 256, 286, 287]),
            [old, 100, 130, 131],
            "with exact, the new zone is at its place up to the last column"
        );
        assert_eq!(
            exact_row(left, (288, 0), [0, 31, 32, 287]),
            [194, 225, old, old]
        );
        assert_eq!(
            [254, 255, 256, 287].map(|y| exact(down, (0, 0), 0, y)),
            [old, old, 100, 131]
        );
    }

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
    fn the_view_shows_9_by_9_cells_from_its_origin() {
        let width = 18 * TILE_SIZE;
        let zone = IndexedImage {
            width,
            height: width,
            pixels: (0..width * width)
                .map(|i| u8::try_from((i % width) / TILE_SIZE + (i / width) / TILE_SIZE).unwrap())
                .collect(),
        };
        let view = view_of(&zone, Point { x: 64, y: 288 });
        assert_eq!((view.width, view.height), (VIEW_SIZE, VIEW_SIZE));
        assert_eq!(view.pixels[0], 2 + 9, "cell (2, 9) at the top left");
        assert_eq!(view.pixels[VIEW_SIZE * VIEW_SIZE - 1], 10 + 17);
        let out = view_of(&zone, Point { x: -32, y: 320 });
        assert_eq!(out.pixels[0], TRANSPARENT_INDEX, "before the zone");
        assert_eq!(
            out.pixels[VIEW_SIZE * VIEW_SIZE - 1],
            TRANSPARENT_INDEX,
            "after it"
        );
        assert_eq!(out.pixels[TILE_SIZE], 10, "cell (0, 10)");
    }

    #[test]
    fn the_status_frame_doubles_the_view() {
        let image = IndexedImage {
            width: 2,
            height: 1,
            pixels: vec![1, 2],
        };
        assert_eq!(scaled(&image, 2).pixels, [1, 1, 2, 2, 1, 1, 2, 2]);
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
