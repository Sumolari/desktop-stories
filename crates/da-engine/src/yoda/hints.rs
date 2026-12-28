//! The text that the hint item shows for the cell where the player drops it (0x4091C0).

use da_formats::GameData;
use da_formats::tile::flags;

use crate::world::{FLOOR_LAYER, GameEnd, OBJECT_LAYER, Position, World};

const GAME_WON: u16 = 0xE02D;
const GAME_LOST: u16 = 0xE02E;
const HERO: u16 = 0xE033;
const CAN_BE_PUSHED: u16 = 0xE024;
const ENEMY: u16 = 0xE022;
const FRIEND: u16 = 0xE025;
/// The texts for all other things, which the program gives in turn.
const GENERAL: [u16; 5] = [0xE027, 0xE028, 0xE029, 0xE02A, 0xE02B];

/// The texts for floor tiles with no object on them.
const FLOORS: [(u16, u16); 2] = [(536, 0xE035), (537, 0xE034)];
/// Objects that get a general text, before the flags of the tile decide.
const PLAIN_OBJECTS: [u16; 2] = [0, 2034];
/// The texts for object tiles that come before the enemy and friend texts.
const OBJECTS: [(&[u16], u16); 8] = [
    (&[780], 0xE026),
    (&[512, 513, 514], 0xE038),
    (&[788, 1916, 1917, 1918], 0xE02C),
    (&[784, 1418, 1763, 1764], 0xE030),
    (&[952, 953, 954, 955], 0xE021),
    (&[797], 0xE036),
    (&[1605, 1606, 1615, 1616], 0xE02F),
    (&[1768, 1774, 1775, 1776, 1777], 0xE031),
];
/// The texts for object tiles that come after the enemy and friend texts.
const LATE_OBJECTS: [(&[u16], u16); 2] = [
    (&[16, 258, 633, 635, 636, 1165, 1765], 0xE020),
    (
        &[
            70, 71, 72, 73, 74, 75, 76, 145, 149, 152, 153, 220, 221, 223, 231, 232, 233, 350, 582,
            584, 586, 588, 702, 709, 755, 756, 759, 760, 804, 806, 983, 984, 1047, 1048, 1081,
            1112, 1120, 1259, 1461, 1462, 1472, 1473, 1536, 1539, 1544,
        ],
        0xE023,
    ),
];

/// The string number of the hint for `cell`.
pub(super) fn hint(world: &mut World, game: &GameData, cell: Position) -> u16 {
    match world.ended {
        Some(GameEnd::Won) => return GAME_WON,
        Some(GameEnd::Lost) => return GAME_LOST,
        None if cell == world.hero.position => return HERO,
        None => {}
    }
    hint_of_cell(world, game, cell).unwrap_or_else(|| {
        let Some(yoda) = &mut world.yoda else {
            return GENERAL[0];
        };
        let index = usize::from(yoda.hints) % GENERAL.len();
        yoda.hints = u8::try_from((index + 1) % GENERAL.len()).unwrap_or(0);
        GENERAL[index]
    })
}

fn hint_of_cell(world: &World, game: &GameData, cell: Position) -> Option<u16> {
    let state = world.zone_state();
    let Some(object) = state.tile(cell, OBJECT_LAYER) else {
        let floor = state.tile(cell, FLOOR_LAYER)?;
        return FLOORS
            .iter()
            .find(|(tile, _)| *tile == floor)
            .map(|(_, text)| *text);
    };
    let has = |flag: u32| {
        game.tiles
            .get(usize::from(object))
            .is_some_and(|tile| tile.has(flag))
    };
    let listed = |texts: &[(&[u16], u16)]| {
        texts
            .iter()
            .find(|(tiles, _)| tiles.contains(&object))
            .map(|(_, text)| *text)
    };
    if has(flags::PUSHABLE) {
        return Some(CAN_BE_PUSHED);
    }
    if PLAIN_OBJECTS.contains(&object) {
        return None;
    }
    listed(&OBJECTS)
        .or_else(|| has(flags::ENEMY).then_some(ENEMY))
        .or_else(|| has(flags::FRIEND).then_some(FRIEND))
        .or_else(|| listed(&LATE_OBJECTS))
}
