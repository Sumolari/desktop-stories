//! The client area of the main window, as the original paints it (`seg3:0xE5EE`): the
//! background, the 3D lines around the parts, the play area and the inventory. See
//! [`da_engine::window`] for the places.
//!
//! The window colors are Windows system colors. In the 256 color mode of the original,
//! Windows keeps 20 static palette entries (0 to 9 and 246 to 255) for them; the game
//! palette leaves these entries black, and no tile uses them. [`window_palette`] puts the
//! default static colors there (the table of Wine, `dlls/win32u/dib.c`), and the window
//! colors are the static entries of the Windows 3.1 default colors: button face light
//! gray, shadow dark gray, highlight white, text black.

use da_engine::Scene;
use da_engine::inventory;
use da_engine::window::{self, INVENTORY, INVENTORY_ROWS, PLAY_AREA, ROW_HEIGHT, Rect};
use da_formats::GameData;
use da_formats::image::IndexedImage;
use da_formats::palette::{Palette, Rgb};
use da_formats::tile::TILE_SIZE;

use crate::item_font;
use crate::zone::{MissingTile, Shift, TRANSPARENT_INDEX};

const BLACK: u8 = 0;
const BUTTON_FACE: u8 = 7;
const BUTTON_SHADOW: u8 = 248;
const BUTTON_HIGHLIGHT: u8 = 255;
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
/// [`crate::frame_shifted`]; the parts out of the zone are black.
///
/// # Errors
/// Returns an error when the scene refers to a tile that does not exist.
pub fn window_frame(
    game: &GameData,
    scene: &Scene,
    sprite_shifts: &[Shift],
) -> Result<IndexedImage, MissingTile> {
    let mut image = Canvas::new(window::CLIENT, BUTTON_FACE);
    image.bevel(window::CLIENT, 3, Style::Raised);
    image.bevel(PLAY_AREA.grown(3), 3, Style::Sunken);
    image.bevel(INVENTORY.grown(2), 2, Style::Sunken);
    image.bevel(window::SCROLL_BAR.grown(2), 2, Style::Sunken);
    image.inventory(game, scene)?;
    image.scroll_bar(scene);
    let play_area = crate::frame_shifted(game, scene, sprite_shifts)?;
    image.copy(
        &play_area,
        PLAY_AREA.left,
        PLAY_AREA.top,
        Transparent::Opaque,
    );
    if let Some((carried, at)) = scene.carried {
        let tile = tile_image(game, carried.item, TILE_SIZE)?;
        image.copy(&tile, at.x, at.y, Transparent::Skip);
    }
    Ok(image.0)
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
                item_font::draw(&mut self.0, name.left + 4, name.top + 8, text, BLACK);
            }
        }
        Ok(())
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
        let window = window_frame(&game, &scene, &[]).unwrap();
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
        let window = window_frame(&game, &scene, &[]).unwrap();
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
        let window = window_frame(&game, &scene, &[]).unwrap();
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
}
