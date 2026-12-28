//! A small made-up game for unit tests.

use std::collections::BTreeMap;

use da_formats::character::{Character, FRAME_COUNT};
use da_formats::image::IndexedImage;
use da_formats::palette::{Palette, Rgb};
use da_formats::tile::{TILE_PIXELS, Tile};

use da_formats::GameData;
use da_formats::character::CharacterKind;
use da_formats::tile::flags;
use da_formats::zone::Zone;
use da_formats::zone_extras::{Hotspot, hotspot_kind};

pub const FLOOR: u16 = 0;
pub const WALL: u16 = 1;
pub const ROCK: u16 = 2;
/// An item tile: no object flag, but it blocks on the object layer.
pub const ITEM: u16 = 3;

fn tile(flags: u32) -> Tile {
    Tile {
        flags,
        pixels: Box::new([0; TILE_PIXELS]),
    }
}

fn hotspot(kind: u32, x: u16, y: u16, argument: Option<u16>) -> Hotspot {
    Hotspot {
        kind,
        x,
        y,
        enabled: 1,
        argument,
    }
}

/// Zone 0 is 3 × 3 with a wall at (2, 1), a door at (1, 0) into zone 1 and a door
/// in the wall at (2, 1) into zone 1.
/// Zone 1 is 2 × 2 with its exit at (0, 1).
///
/// # Panics
/// Never: the frame numbers fit in a `u16`.
#[must_use]
pub fn game() -> GameData {
    let floor = |width, height| Zone {
        width,
        height,
        kind: 0,
        unknown: 0,
        cells: vec![[Some(FLOOR), None, None]; width * height],
    };
    let mut outside = floor(3, 3);
    outside.cells[5][1] = Some(WALL);
    let hero = Character {
        name: "HERO".into(),
        kind: CharacterKind::Hero,
        movement: 0,
        frames: std::array::from_fn(|frame| Some(u16::try_from(100 + frame).unwrap())),
        reference: None,
        health: 0,
        damage: 0,
    };
    assert_eq!(hero.frames.len(), FRAME_COUNT);
    GameData {
        kind: da_formats::GameKind::Indy,
        language: None,
        name_forms: std::collections::BTreeMap::new(),
        bananas_text: Some("So many bananas!".to_owned()),
        palette: Palette([Rgb { r: 0, g: 0, b: 0 }; 256]),
        startup_image: IndexedImage {
            width: da_formats::image::STARTUP_IMAGE_SIZE,
            height: da_formats::image::STARTUP_IMAGE_SIZE,
            pixels: vec![0; da_formats::image::STARTUP_IMAGE_SIZE.pow(2)],
        },
        tiles: vec![
            tile(flags::FLOOR),
            tile(flags::OBJECT),
            tile(flags::OBJECT | flags::PUSHABLE),
            tile(0x80),
        ],
        zones: vec![outside, floor(2, 2)],
        tile_names: BTreeMap::new(),
        zone_names: BTreeMap::new(),
        puzzle_names: Vec::new(),
        action_names: BTreeMap::new(),
        hotspots: BTreeMap::from([
            (
                0,
                vec![
                    hotspot(hotspot_kind::DOOR_IN, 1, 0, Some(1)),
                    hotspot(hotspot_kind::DOOR_IN, 2, 1, Some(1)),
                ],
            ),
            (1, vec![hotspot(hotspot_kind::DOOR_OUT, 0, 1, None)]),
        ]),
        zone_extras: Vec::new(),
        characters: BTreeMap::from([(0, hero)]),
        sounds: Vec::new(),
        puzzles: BTreeMap::new(),
        actions: BTreeMap::new(),
        strings: BTreeMap::new(),
        icons: BTreeMap::new(),
        bitmaps: BTreeMap::new(),
        dialogs: BTreeMap::new(),
    }
}
