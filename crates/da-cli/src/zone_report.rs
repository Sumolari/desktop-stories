//! Marks on zone images and a text report of the per-zone data, to check
//! `HTSP`, `ZAUX`, `ZAX2`, `ZAX3` and `ZAX4` against the maps.

use std::fmt::Write;

use da_formats::GameData;
use da_formats::image::IndexedImage;
use da_formats::palette::{Palette, Rgb};
use da_formats::tile::TILE_SIZE;

const MARK_WIDTH: usize = 2;
/// Character marks are drawn inside hotspot marks, so both show on the same cell.
const CHARACTER_MARK_INSET: usize = 4;

#[derive(Debug, Clone, Copy)]
pub struct MarkColors {
    pub hotspot: u8,
    pub character: u8,
}

impl MarkColors {
    pub fn from_palette(palette: &Palette) -> Self {
        Self {
            hotspot: nearest_index(palette, Rgb { r: 255, g: 0, b: 0 }),
            character: nearest_index(
                palette,
                Rgb {
                    r: 255,
                    g: 255,
                    b: 0,
                },
            ),
        }
    }
}

fn nearest_index(palette: &Palette, target: Rgb) -> u8 {
    let distance = |color: &Rgb| {
        let channel = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
        channel(color.r, target.r) + channel(color.g, target.g) + channel(color.b, target.b)
    };
    let (index, _) = palette
        .0
        .iter()
        .enumerate()
        .min_by_key(|(_, color)| distance(color))
        .expect("a palette has 256 colors");
    u8::try_from(index).expect("a palette has 256 colors")
}

/// Returns a copy of the zone image with outlines on hotspot and character cells.
pub fn marked_zone(
    image: &IndexedImage,
    zone_number: u16,
    game: &GameData,
    colors: MarkColors,
) -> IndexedImage {
    let mut marked = image.clone();
    for hotspot in game.hotspots.get(&zone_number).into_iter().flatten() {
        outline_cell(&mut marked, hotspot.x, hotspot.y, 0, colors.hotspot);
    }
    if let Some(extras) = game.zone_extras.get(usize::from(zone_number)) {
        for placement in &extras.characters {
            outline_cell(
                &mut marked,
                placement.x,
                placement.y,
                CHARACTER_MARK_INSET,
                colors.character,
            );
        }
    }
    marked
}

fn outline_cell(image: &mut IndexedImage, x: u16, y: u16, inset: usize, color: u8) {
    let left = usize::from(x) * TILE_SIZE + inset;
    let top = usize::from(y) * TILE_SIZE + inset;
    let size = TILE_SIZE - 2 * inset;
    if left + size > image.width || top + size > image.height {
        return;
    }
    for dy in 0..size {
        for dx in 0..size {
            let on_edge = dx < MARK_WIDTH
                || dy < MARK_WIDTH
                || dx >= size - MARK_WIDTH
                || dy >= size - MARK_WIDTH;
            if on_edge {
                image.pixels[(top + dy) * image.width + left + dx] = color;
            }
        }
    }
}

/// One block for each zone: hotspots, character placements and tile lists, with tile names.
pub fn zones_report(game: &GameData) -> String {
    let mut report = String::new();
    let mut line = |text: String| writeln!(report, "{text}").expect("writing to a String");
    let tile = |number: &u16| {
        game.tile_names
            .get(number)
            .map_or_else(|| format!("{number}"), |name| format!("{number} {name}"))
    };
    let tiles = |numbers: &[u16]| numbers.iter().map(tile).collect::<Vec<_>>().join(", ");

    line(
        "Coordinates are (x, y) in cells, from the top left. Kinds and flags are raw values."
            .into(),
    );
    for (index, zone) in game.zones.iter().enumerate() {
        let number = u16::try_from(index).expect("zone count fits in u16");
        let name = game.zone_names.get(&number).map_or("", String::as_str);
        line(format!(
            "\nZONE {index:3}  {name}  kind {}  {}x{}",
            zone.kind, zone.width, zone.height
        ));
        for hotspot in game.hotspots.get(&number).into_iter().flatten() {
            let argument = hotspot
                .argument
                .map_or_else(|| "none".to_owned(), |value| value.to_string());
            line(format!(
                "  hotspot    kind {:2} at ({:2}, {:2})  argument {argument}  enabled {}",
                hotspot.kind, hotspot.x, hotspot.y, hotspot.enabled
            ));
        }
        let Some(extras) = game.zone_extras.get(index) else {
            continue;
        };
        for placement in &extras.characters {
            line(format!(
                "  character  {:2} at ({:2}, {:2})  {}",
                placement.character,
                placement.x,
                placement.y,
                crate::character_report::character_name(game, placement.character)
            ));
        }
        line(format!(
            "  ZAUX flag {}  ZAX4 value {}",
            extras.zaux_flag, extras.zax4_value
        ));
        for (label, list) in [
            ("ZAUX items", &extras.zaux_items),
            ("ZAX2 items", &extras.zax2_items),
            ("ZAX3 NPCs ", &extras.zax3_npcs),
        ] {
            if !list.is_empty() {
                line(format!("  {label}  {}", tiles(list)));
            }
        }
    }
    report
}
