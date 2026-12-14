//! The client area of the main window, as the original paints it (`seg3:0xE5EE`): the
//! background, the 3D lines around the parts, the play area, the inventory, the weapon
//! box, the health meter and the arrows, and the text bubble over the play area (see
//! [`crate::bubble`]). See [`da_engine::window`] for the places.
//!
//! The window colors are Windows system colors. In the 256 color mode of the original,
//! Windows keeps 20 static palette entries (0 to 9 and 246 to 255) for them; the game
//! palette leaves these entries black, and no tile uses them. [`window_palette`] puts the
//! default static colors there (the table of Wine, `dlls/win32u/dib.c`), and the window
//! colors are the static entries of the Windows 3.1 default colors: button face light
//! gray, shadow dark gray, highlight white, text black.
//!
//! The won screen writes the score with the font of the window (`seg4:0x22F7`), which is
//! the Windows "System" font (see [`bdf_font::SCORE`]).

use da_engine::inventory;
use da_engine::window::{self, INVENTORY, INVENTORY_ROWS, PLAY_AREA, ROW_HEIGHT, Rect};
use da_engine::{Health, Neighbors, Point, Scene};
use da_formats::GameData;
use da_formats::icon::{Icon, IconPixel};
use da_formats::image::IndexedImage;
use da_formats::palette::{Palette, Rgb};
use da_formats::tile::TILE_SIZE;

use crate::bdf_font;
use crate::bubble::{self, TextView};
use crate::zone::{MissingTile, Shift, TRANSPARENT_INDEX};

pub(crate) const BLACK: u8 = 0;
const BUTTON_FACE: u8 = 7;
const BUTTON_SHADOW: u8 = 248;
const BUTTON_HIGHLIGHT: u8 = 255;
/// `0xFFFFFF`: the text of the score, and the text bubbles.
pub(crate) const WHITE: u8 = 255;
/// The button face color, as the original asks the game palette for it
/// (`GetNearestPaletteIndex`, `seg4:0x3592`): the background of the inventory tiles.
const BUTTON_FACE_RGB: Rgb = Rgb {
    r: 192,
    g: 192,
    b: 192,
};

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

/// The picture of the client area of the main window for a scene. The play area is
/// [`crate::frame_shifted`]; the parts out of the zone are black. The text bubble shows
/// as `text` tells.
///
/// # Errors
/// Returns an error when the scene refers to a tile that does not exist.
pub fn window_frame(
    game: &GameData,
    scene: &Scene,
    sprite_shifts: &[Shift],
    text: TextView,
) -> Result<IndexedImage, MissingTile> {
    let mut image = Canvas::new(window::CLIENT, BUTTON_FACE);
    image.bevel(window::CLIENT, 3, Style::Raised);
    image.bevel(PLAY_AREA.grown(3), 3, Style::Sunken);
    image.bevel(INVENTORY.grown(2), 2, Style::Sunken);
    image.bevel(window::SCROLL_BAR.grown(2), 2, Style::Sunken);
    image.inventory(game, scene)?;
    image.scroll_bar(scene);
    image.weapon_box(game, scene)?;
    image.health_meter(scene.meter);
    image.arrows(game, scene.neighbors);
    let play_area = play_area_frame(game, scene, sprite_shifts, Some(text))?;
    image.copy(
        &play_area,
        PLAY_AREA.left,
        PLAY_AREA.top,
        Transparent::Opaque,
    );
    if let Some(score) = scene.score {
        let Point { x, y } = window::SCORE_AT;
        bdf_font::SCORE.draw(&mut image.0, x, y, &score.to_string(), WHITE);
    }
    if let Some((carried, at)) = scene.carried {
        let tile = tile_image(game, carried.item, TILE_SIZE)?;
        image.copy(&tile, at.x, at.y, Transparent::Skip);
    }
    Ok(image.0)
}

/// The picture of the play area of [`window_frame`], without the rest of the window. The
/// text bubble shows as `text` tells, or not at all without `text`: then a shell can show
/// the text with its own controls.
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

#[derive(Clone, Copy)]
enum Style {
    /// Highlight on the top and left lines, shadow on the bottom and right lines.
    Raised,
    Sunken,
}

/// What [`Canvas::copy`] does with the transparent pixels of the source.
#[derive(Clone, Copy)]
enum Transparent {
    /// It copies them as they are.
    Opaque,
    /// It puts this color in their place.
    Fill(u8),
    /// It keeps the pixels below them.
    Skip,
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

struct Canvas(IndexedImage);

impl Canvas {
    fn new(area: Rect, color: u8) -> Self {
        let width = usize::try_from(area.width()).unwrap_or(0);
        let height = usize::try_from(area.height()).unwrap_or(0);
        Self(IndexedImage {
            width,
            height,
            pixels: vec![color; width * height],
        })
    }

    fn get(&self, x: i32, y: i32) -> Option<&u8> {
        let image = &self.0;
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        (x < image.width).then(|| image.pixels.get(y * image.width + x))?
    }

    fn put(&mut self, x: i32, y: i32, color: u8) {
        let image = &mut self.0;
        if let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y))
            && x < image.width
            && y < image.height
        {
            image.pixels[y * image.width + x] = color;
        }
    }

    fn fill(&mut self, area: Rect, color: u8) {
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                self.put(x, y, color);
            }
        }
    }

    /// `count` lines around the inside of `area`, each one pixel further in
    /// (`seg3:0xBDF2`). Each top line goes from the left edge to one pixel less on the
    /// right for each line in; each left line from the top edge down to one pixel less at
    /// the bottom; then the same for the bottom and right lines.
    fn bevel(&mut self, area: Rect, count: i32, style: Style) {
        let (top_left, bottom_right) = match style {
            Style::Raised => (BUTTON_HIGHLIGHT, BUTTON_SHADOW),
            Style::Sunken => (BUTTON_SHADOW, BUTTON_HIGHLIGHT),
        };
        for line in 0..count {
            for x in area.left..area.right - line {
                self.put(x, area.top + line, top_left);
            }
            for y in area.top..area.bottom - 1 - line {
                self.put(area.left + line, y, top_left);
            }
        }
        for line in 0..count {
            for x in area.left + line..area.right {
                self.put(x, area.bottom - 1 - line, bottom_right);
            }
            for y in area.top + line..area.bottom {
                self.put(area.right - 1 - line, y, bottom_right);
            }
        }
    }

    /// Copies `source` with its top left corner at (`x`, `y`).
    fn copy(&mut self, source: &IndexedImage, x: i32, y: i32, transparent: Transparent) {
        for (row_y, row) in (y..).zip(source.pixels.chunks(source.width.max(1))) {
            for (column_x, &pixel) in (x..).zip(row) {
                let color = match transparent {
                    Transparent::Fill(color) if pixel == TRANSPARENT_INDEX => color,
                    Transparent::Skip if pixel == TRANSPARENT_INDEX => continue,
                    _ => pixel,
                };
                self.put(column_x, row_y, color);
            }
        }
    }

    /// The rows of the inventory (`seg4:0x345C`). Each row has an icon box with the item
    /// tile and a name box with the item name, both raised; the rows after the last item
    /// have empty boxes.
    fn inventory(&mut self, game: &GameData, scene: &Scene) -> Result<(), MissingTile> {
        let tile_background = nearest_index(&game.palette, BUTTON_FACE_RGB);
        let row_tops = (INVENTORY.top..).step_by(usize::try_from(ROW_HEIGHT).unwrap_or(1));
        for (row, top) in (0..INVENTORY_ROWS).zip(row_tops) {
            let index = row + usize::from(scene.inventory_scroll);
            let item = scene.inventory.get(index).copied();
            let carried = scene
                .carried
                .is_some_and(|(carried, _)| usize::from(carried.index) == index);
            let icon = Rect {
                left: INVENTORY.left,
                top,
                right: INVENTORY.left + ROW_HEIGHT,
                bottom: top + ROW_HEIGHT,
            };
            self.fill(icon, BUTTON_FACE);
            self.bevel(icon, 1, Style::Raised);
            if let Some(item) = item.filter(|_| !carried) {
                let inner = usize::try_from(ROW_HEIGHT - 2).unwrap_or(0);
                let image = tile_image(game, item, inner)?;
                let background = Transparent::Fill(tile_background);
                self.copy(&image, icon.left + 1, icon.top + 1, background);
            }
            let name = Rect {
                left: icon.right + 1,
                right: INVENTORY.right,
                ..icon
            };
            self.fill(name, BUTTON_FACE);
            self.bevel(name, 1, Style::Raised);
            if let Some(text) = item.and_then(|item| game.tile_names.get(&item)) {
                bdf_font::ITEM_NAMES.draw(&mut self.0, name.left + 4, name.top + 8, text, BLACK);
            }
        }
        Ok(())
    }

    /// The weapon box (`seg4:0xADF2`): 2 sunken lines around it, the item tile of the
    /// weapon as in an inventory row, and 1 raised line on it. Without a weapon the
    /// original does not clear the box, so the last weapon stays until the window paints
    /// again; here the box is empty.
    fn weapon_box(&mut self, game: &GameData, scene: &Scene) -> Result<(), MissingTile> {
        let area = window::WEAPON_BOX;
        self.bevel(area.grown(2), 2, Style::Sunken);
        if let Some(item) = scene.weapon {
            let inner = usize::try_from(ROW_HEIGHT - 2).unwrap_or(0);
            let image = tile_image(game, item, inner)?;
            let background = nearest_index(&game.palette, BUTTON_FACE_RGB);
            self.copy(
                &image,
                area.left + 1,
                area.top + 1,
                Transparent::Fill(background),
            );
        }
        self.bevel(area, 1, Style::Raised);
        Ok(())
    }

    /// The health meter: a sunken round frame (`seg4:0x9F68`, two `Chord` calls on the
    /// meter grown by 2), and the meter (`seg4:0xA242`): a disk in the color of the
    /// damage, with the part that is not damaged in the color of the level over it. The
    /// damage part grows clockwise from the top.
    fn health_meter(&mut self, health: Health) {
        let area = window::HEALTH;
        let center = Point {
            x: area.left + 16,
            y: area.top + 16,
        };
        let frame = area.grown(2);
        for y in frame.top..frame.bottom {
            for x in frame.left..frame.right {
                let at = Point {
                    x: x - center.x,
                    y: y - center.y,
                };
                if let Some(color) = meter_color(health, at) {
                    self.put(x, y, color);
                } else if in_disk(at, 18) {
                    // The second chord, in the shadow color, covers the top left half
                    // and the line between the halves.
                    let shadow = at.x + at.y <= 0;
                    self.put(
                        x,
                        y,
                        if shadow {
                            BUTTON_SHADOW
                        } else {
                            BUTTON_HIGHLIGHT
                        },
                    );
                }
            }
        }
    }

    /// The arrows (`seg4:0x9C32`): the button face behind them, then one icon for each
    /// direction, lit when the neighbor cell has a zone.
    fn arrows(&mut self, game: &GameData, neighbors: Neighbors) {
        let area = window::ARROWS;
        self.fill(
            Rect {
                left: area.left - 4,
                bottom: area.bottom + 4,
                ..area
            },
            BUTTON_FACE,
        );
        let arrows = [
            (neighbors.up, UP_ICONS, 11, 0),
            (neighbors.left, LEFT_ICONS, -3, 14),
            (neighbors.down, DOWN_ICONS, 11, 29),
            (neighbors.right, RIGHT_ICONS, 26, 14),
        ];
        for (lit, [unlit_icon, lit_icon], x, y) in arrows {
            let id = if lit { lit_icon } else { unlit_icon };
            if let Some(icon) = game.icons.get(&id) {
                self.icon(icon, area.left + x, area.top + y);
            }
        }
    }

    /// An icon as `DrawIcon` draws it, with the colors of the static palette entries.
    fn icon(&mut self, icon: &Icon, x: i32, y: i32) {
        let statics = static_palette();
        for (row_y, row) in (y..).zip(icon.pixels.chunks(icon.width.max(1))) {
            for (column_x, pixel) in (x..).zip(row) {
                let color = match *pixel {
                    IconPixel::Color(color) => color,
                    IconPixel::Screen(Rgb { r: 0, g: 0, b: 0 }) => continue,
                    IconPixel::Screen(change) => {
                        let Some(&below) = self.get(column_x, row_y) else {
                            continue;
                        };
                        let below = statics.0[usize::from(below)];
                        Rgb {
                            r: below.r ^ change.r,
                            g: below.g ^ change.g,
                            b: below.b ^ change.b,
                        }
                    }
                };
                self.put(column_x, row_y, nearest_index(&statics, color));
            }
        }
    }

    /// The scroll bar of the inventory. The original uses a Windows scroll bar control
    /// with the range 0 to 1, or 0 to the item count less 7 with more than 7 items
    /// (`seg4:0x29E4`). The look is not from the original: square arrow buttons and a
    /// square thumb in the style of Windows 3.1.
    fn scroll_bar(&mut self, scene: &Scene) {
        self.fill(window::SCROLL_BAR, BUTTON_FACE);
        self.button(inventory::UP_BUTTON);
        self.arrow(inventory::UP_BUTTON, -1);
        self.button(inventory::DOWN_BUTTON);
        self.arrow(inventory::DOWN_BUTTON, 1);
        self.button(inventory::thumb(
            scene.inventory_scroll,
            scene.inventory.len(),
        ));
    }

    /// A button of the scroll bar: a black frame around a raised face.
    fn button(&mut self, area: Rect) {
        self.fill(area, BLACK);
        let face = area.grown(-1);
        self.fill(face, BUTTON_FACE);
        self.bevel(face, 1, Style::Raised);
    }

    /// A black triangle in the middle of `area`, its point up for `direction` −1 and down
    /// for 1.
    fn arrow(&mut self, area: Rect, direction: i32) {
        let center_x = area.left + area.width() / 2 - 1;
        let center_y = area.top + area.height() / 2;
        for step in 0..4 {
            let y = center_y + direction * (step - 2);
            for x in center_x - step..=center_x + step {
                self.put(x, y, BLACK);
            }
        }
    }
}

/// The entry of `palette` nearest to `color`, the first one of equal ones.
fn nearest_index(palette: &Palette, color: Rgb) -> u8 {
    let distance = |entry: &Rgb| {
        let channel = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
        channel(entry.r, color.r) + channel(entry.g, color.g) + channel(entry.b, color.b)
    };
    (0..=u8::MAX)
        .zip(&palette.0)
        .min_by_key(|(_, entry)| distance(entry))
        .map_or(0, |(index, _)| index)
}

/// The `ICON` resources of the arrows: unlit, then lit.
const UP_ICONS: [u16; 2] = [0xCA, 0xCB];
const LEFT_ICONS: [u16; 2] = [0xC6, 0xC7];
const DOWN_ICONS: [u16; 2] = [0xC4, 0xC5];
const RIGHT_ICONS: [u16; 2] = [0xC8, 0xC9];

/// The colors of the meter for each level: damage, then not damaged (`seg4:0xA31A`).
const METER_COLORS: [(u8, u8); 3] = [(YELLOW, GREEN), (RED, YELLOW), (BLACK, RED)];
const RED: u8 = 249;
const GREEN: u8 = 250;
const YELLOW: u8 = 251;
/// The pixel offsets of a quarter circle of radius 16, in steps of 1 point (`DS:0x588`).
/// The meter reads one entry past the end at 25, 50 and 75 points (the word 646): the
/// point is then far out on an axis, which gives the same direction.
const METER_STEPS: [i32; 26] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 15, 15, 16, 16, 646,
];

/// A palette with only the static entries, for the colors of the icons.
fn static_palette() -> Palette {
    window_palette(&Palette([Rgb { r: 0, g: 0, b: 0 }; 256]))
}

/// The pixel `at` (from the center of the meter) is in the round area of `radius`, as a
/// GDI ellipse fills it.
fn in_disk(at: Point, radius: i32) -> bool {
    at.x * at.x + at.y * at.y <= radius * radius + radius
}

/// The color of the meter at `at`, from its center, or `None` out of the meter. The
/// original draws nothing for 0 points or for a level out of 1 to 3.
fn meter_color(health: Health, at: Point) -> Option<u8> {
    let (damage, rest) = *METER_COLORS.get(usize::try_from(health.level - 1).ok()?)?;
    if health.points == 0 || !in_disk(at, 16) {
        return None;
    }
    if health.points == 100 {
        return Some(damage);
    }
    let end = meter_point(health.points);
    let clockwise = |point: Point| {
        let angle = f64::from(point.x).atan2(f64::from(-point.y));
        if angle < 0.0 {
            angle + std::f64::consts::TAU
        } else {
            angle
        }
    };
    let on_top_radius = at.x == 0 && at.y < 0;
    Some(if on_top_radius || clockwise(at) >= clockwise(end) {
        rest
    } else {
        damage
    })
}

/// The end of the damage part, from the center, for `points` (`seg4:0xA467`).
fn meter_point(points: i16) -> Point {
    let step = |index: i16| METER_STEPS[usize::try_from(index).unwrap_or(0).min(25)];
    let (x, y) = match points {
        1..=24 => (step(points), -step(25 - points)),
        25..=49 => (step(50 - points), step(points - 25)),
        50..=74 => (-step(points - 50), step(75 - points)),
        _ => (-step(100 - points), -step(points - 75)),
    };
    Point { x, y }
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_engine::test_game::{self, ITEM};
    use da_engine::{GameState, Scene};

    fn scene_with(inventory: Vec<u16>) -> (GameData, Scene) {
        let mut game = test_game::game();
        game.tile_names.insert(ITEM, "Llave".to_owned());
        let floor = game.tiles[0].clone();
        game.tiles.resize(200, floor);
        let state = GameState::new(&game, 0, 0).unwrap();
        let mut scene = Scene::new(&game, &state);
        scene.inventory = inventory;
        (game, scene)
    }

    fn pixel(image: &IndexedImage, x: i32, y: i32) -> u8 {
        let (x, y) = (usize::try_from(x).unwrap(), usize::try_from(y).unwrap());
        image.pixels[y * image.width + x]
    }

    fn colors_in(image: &IndexedImage, area: Rect) -> Vec<u8> {
        let mut colors: Vec<u8> = (area.top..area.bottom)
            .flat_map(|y| (area.left..area.right).map(move |x| (x, y)))
            .map(|(x, y)| pixel(image, x, y))
            .collect();
        colors.sort_unstable();
        colors.dedup();
        colors
    }

    #[test]
    fn the_window_has_the_client_size_and_the_play_area_in_its_place() {
        let (game, scene) = scene_with(Vec::new());
        let window = window_frame(&game, &scene, &[], TextView::default()).unwrap();
        assert_eq!((window.width, window.height), (509, 314));
        let play_area = crate::frame(&game, &scene).unwrap();
        for (y, row) in play_area.pixels.chunks(play_area.width).enumerate() {
            let start = (12 + y) * window.width + 12;
            assert_eq!(&window.pixels[start..start + row.len()], row);
        }
        assert_eq!(pixel(&window, 0, 0), BUTTON_HIGHLIGHT);
        assert_eq!(pixel(&window, 508, 313), BUTTON_SHADOW);
        assert_eq!(pixel(&window, 9, 9), BUTTON_SHADOW);
    }

    #[test]
    fn an_inventory_row_shows_the_item_tile_and_its_name() {
        let (game, scene) = scene_with(vec![ITEM]);
        let window = window_frame(&game, &scene, &[], TextView::default()).unwrap();
        let first_name = Rect {
            left: 345,
            top: 12,
            right: 472,
            bottom: 42,
        };
        assert!(colors_in(&window, first_name).contains(&BLACK));
        let second_name = Rect {
            top: 44,
            bottom: 74,
            ..first_name
        };
        assert_eq!(colors_in(&window, second_name), [BUTTON_FACE]);
        assert_eq!(pixel(&window, 311, 11), BUTTON_HIGHLIGHT);
        assert_eq!(pixel(&window, 342, 42), BUTTON_SHADOW);
    }

    #[test]
    fn the_window_palette_has_the_static_windows_colors() {
        let palette = window_palette(&test_game::game().palette);
        assert_eq!(palette.0[usize::from(BUTTON_FACE)], rgb(192, 192, 192));
        assert_eq!(palette.0[usize::from(BUTTON_SHADOW)], rgb(128, 128, 128));
        assert_eq!(palette.0[usize::from(BUTTON_HIGHLIGHT)], rgb(255, 255, 255));
    }

    #[test]
    fn the_carried_item_leaves_its_row_and_follows_the_cursor() {
        const ITEM_COLOR: u8 = 77;
        let (mut game, mut scene) = scene_with(vec![ITEM, ITEM, ITEM]);
        game.tiles[usize::from(ITEM)].pixels.fill(ITEM_COLOR);
        scene.inventory_scroll = 1;
        let carried = da_engine::Carried {
            item: ITEM,
            index: 1,
        };
        scene.carried = Some((carried, da_engine::Point { x: 100, y: 120 }));
        let window = window_frame(&game, &scene, &[], TextView::default()).unwrap();
        let icon = |row: i32| Rect {
            left: 312,
            top: 12 + 32 * row,
            right: 342,
            bottom: 42 + 32 * row,
        };
        assert_eq!(
            colors_in(&window, icon(0)),
            [BUTTON_FACE],
            "item 1 is carried"
        );
        assert_eq!(colors_in(&window, icon(1)), [ITEM_COLOR], "item 2");
        assert_eq!(colors_in(&window, icon(2)), [BUTTON_FACE], "no item 3");
        let tile = Rect {
            left: 100,
            top: 120,
            right: 132,
            bottom: 152,
        };
        assert_eq!(colors_in(&window, tile), [ITEM_COLOR]);
    }

    #[test]
    fn the_health_meter_shows_the_damage_clockwise_from_the_top_in_the_level_colors() {
        let (game, mut scene) = scene_with(Vec::new());
        let center = Point { x: 459, y: 272 };
        let at = |window: &IndexedImage, x, y| pixel(window, center.x + x, center.y + y);
        let window = window_frame(&game, &scene, &[], TextView::default()).unwrap();
        assert_eq!(at(&window, 10, -5), GREEN, "full health");
        assert_eq!(at(&window, -10, 5), GREEN);
        assert_eq!(at(&window, -17, 0), BUTTON_SHADOW, "the frame");
        assert_eq!(at(&window, 17, 0), BUTTON_HIGHLIGHT);
        assert_eq!(at(&window, 0, 20), BUTTON_FACE);

        scene.meter = Health {
            level: 2,
            points: 50,
        };
        let window = window_frame(&game, &scene, &[], TextView::default()).unwrap();
        assert_eq!(at(&window, 10, 0), RED, "damage on the right half");
        assert_eq!(at(&window, -10, 0), YELLOW);

        scene.meter = Health {
            level: 3,
            points: 100,
        };
        let window = window_frame(&game, &scene, &[], TextView::default()).unwrap();
        assert_eq!(at(&window, -10, 0), BLACK);
    }

    #[test]
    fn the_meter_points_follow_the_table_of_the_original() {
        assert_eq!(meter_point(1), Point { x: 1, y: -16 });
        assert_eq!(meter_point(25), Point { x: 646, y: 0 });
        assert_eq!(meter_point(50), Point { x: 0, y: 646 });
        assert_eq!(meter_point(62), Point { x: -11, y: 11 });
        assert_eq!(meter_point(99), Point { x: -1, y: -16 });
    }

    #[test]
    fn the_weapon_box_shows_the_weapon_tile_and_the_arrows_their_icons() {
        const ITEM_COLOR: u8 = 77;
        let (mut game, mut scene) = scene_with(Vec::new());
        game.tiles[usize::from(ITEM)].pixels.fill(ITEM_COLOR);
        let icon = |color| Icon {
            width: 1,
            height: 1,
            pixels: vec![IconPixel::Color(color)],
        };
        game.icons.insert(UP_ICONS[0], icon(rgb(255, 0, 0)));
        game.icons.insert(UP_ICONS[1], icon(rgb(0, 255, 0)));
        let window = window_frame(&game, &scene, &[], TextView::default()).unwrap();
        let box_inside = Rect {
            left: 385,
            top: 257,
            right: 415,
            bottom: 287,
        };
        assert_eq!(colors_in(&window, box_inside), [BUTTON_FACE]);
        assert_eq!(pixel(&window, 336, 250), RED, "unlit up arrow");

        scene.weapon = Some(ITEM);
        scene.neighbors.up = true;
        let window = window_frame(&game, &scene, &[], TextView::default()).unwrap();
        assert_eq!(colors_in(&window, box_inside), [ITEM_COLOR]);
        assert_eq!(pixel(&window, 384, 256), BUTTON_HIGHLIGHT);
        assert_eq!(pixel(&window, 382, 254), BUTTON_SHADOW);
        assert_eq!(pixel(&window, 336, 250), GREEN, "lit up arrow");
    }

    #[test]
    fn the_won_screen_writes_the_score_in_white() {
        let (game, mut scene) = scene_with(Vec::new());
        let text = Rect {
            left: window::SCORE_AT.x,
            top: window::SCORE_AT.y,
            right: window::SCORE_AT.x + 30,
            bottom: window::SCORE_AT.y + 16,
        };
        let before = window_frame(&game, &scene, &[], TextView::default()).unwrap();
        assert!(!colors_in(&before, text).contains(&WHITE));
        scene.score = Some(540);
        let won = window_frame(&game, &scene, &[], TextView::default()).unwrap();
        assert!(colors_in(&won, text).contains(&WHITE));
    }
}
