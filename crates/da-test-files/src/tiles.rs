//! The tiles that both games have, and the flags of the others.

use std::ops::Range;

use da_formats::tile::{Tile, flags};

use crate::art::{self, color};

pub const GRASS: u16 = 1;
pub const ROOM_FLOOR: u16 = 2;
pub const TREE: u16 = 10;
pub const WALL: u16 = 11;
pub const ROCK: u16 = 20;
pub const LOCK: u16 = 21;
pub const OPEN_LOCK: u16 = 22;
pub const ROOF: u16 = 23;
pub const HERO: Range<u16> = 100..108;
pub const SWING: Range<u16> = 108..116;
pub const SHOT: Range<u16> = 116..120;

pub const ITEM: u32 = flags::TRANSPARENT | flags::ITEM;
pub const PERSON: u32 = flags::TRANSPARENT | flags::CHARACTER;

/// The flags of a tile, its color, and the width of its transparent border.
pub type Look = (u32, u8, usize);

/// A tile of both games. `None` for the others.
#[must_use]
pub fn shared(number: u16) -> Option<Look> {
    Some(match number {
        GRASS => (flags::FLOOR, color(1, 3, 1), 0),
        ROOM_FLOOR => (flags::FLOOR, color(3, 2, 1), 0),
        TREE => (flags::TRANSPARENT | flags::OBJECT, color(0, 2, 0), 2),
        WALL => (flags::OBJECT, color(2, 2, 2), 0),
        ROCK => (
            flags::TRANSPARENT | flags::OBJECT | flags::PUSHABLE,
            color(3, 3, 3),
            3,
        ),
        LOCK | OPEN_LOCK => (flags::TRANSPARENT | flags::OBJECT, color(4, 2, 0), 1),
        ROOF => (flags::TRANSPARENT | flags::ROOF, color(5, 1, 1), 1),
        _ if HERO.contains(&number) || SWING.contains(&number) => {
            (PERSON | flags::STOPS_CHARACTERS, color(0, 1, 5), 4)
        }
        _ if SHOT.contains(&number) => (flags::TRANSPARENT | flags::WEAPON, color(5, 3, 0), 10),
        _ => return None,
    })
}

/// A tile that nothing uses.
pub const UNUSED: Look = (flags::TRANSPARENT, color(1, 1, 1), 2);

#[must_use]
pub fn tile(number: u16, (flags, fill, margin): Look) -> Tile {
    Tile {
        flags,
        pixels: art::tile(number, fill, margin),
    }
}

/// The item classes, each with its bit in the tile flags.
const ITEM_CLASSES: [(u32, u32); 4] = [(0, 0x1_0000), (1, 0x2_0000), (2, 0x4_0000), (4, 0x8_0000)];

#[must_use]
pub fn item_class(item: u16) -> (u32, u32) {
    ITEM_CLASSES[usize::from(item) % ITEM_CLASSES.len()]
}
