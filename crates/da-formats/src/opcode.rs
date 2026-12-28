//! What each script opcode means, as found from the original data.
//!
//! Method: the argument count of an opcode is the number of leading argument positions
//! whose values are always plausible (unused positions hold random memory). The meaning
//! comes from the action names in `ANAM`, from what the arguments point to (cells,
//! tiles, item names, sounds, hotspots, character placements), and from scripts that
//! use the opcode together with others. `evidence` records the main reason for each.
//! Where the evidence starts with "EXE:", it comes from the script interpreter in
//! `DESKADV.EXE` (code segment 3, jump tables at 0x2A36 and 0x2F92).

/// Condition opcodes by name. [`condition`] gives the meaning and the evidence.
pub mod conditions {
    pub const CLICKED_ON: u16 = 0;
    pub const STANDING_ON: u16 = 1;
    pub const BUMP_INTO: u16 = 2;
    pub const USE_ITEM_ON: u16 = 3;
    pub const ZONE_SET_UP: u16 = 4;
    pub const ZONE_ENTERED: u16 = 5;
    pub const COUNTER_IS: u16 = 6;
    pub const GAME_LOST: u16 = 8;
    pub const GAME_WON: u16 = 9;
    pub const HAS_ITEM: u16 = 10;
    pub const RANDOM_ROLLED: u16 = 11;
    pub const RANDOM_ABOVE: u16 = 12;
    pub const RANDOM_IS: u16 = 13;
    pub const RANDOM_BELOW: u16 = 14;
    pub const PUZZLE_SOLVED: u16 = 15;
    pub const AFTER_ZONE_CHANGE: u16 = 16;
    pub const CHARACTER_IS_DEAD: u16 = 17;
    pub const ALL_CHARACTERS_DEAD: u16 = 18;
    pub const TILE_AT_IS: u16 = 19;
    pub const REQUIRED_ITEM_IS: u16 = 20;
    pub const MISSION_ITEM_IS: u16 = 21;
    pub const HEALTH_BELOW: u16 = 22;

    /// The conditions from this number on are of Yoda Stories only (see [`crate::yoda`]).
    pub const FIRST_YODA: u16 = 0x100;
    pub const HEALTH_ABOVE: u16 = FIRST_YODA;
    pub const ALWAYS: u16 = FIRST_YODA + 1;
    pub const GIVEN_ITEM_IS: u16 = FIRST_YODA + 2;
    pub const USE_WRONG_ITEM_ON: u16 = FIRST_YODA + 3;
    pub const HERO_IS_AT: u16 = FIRST_YODA + 4;
    pub const SECTOR_COUNTER_IS: u16 = FIRST_YODA + 5;
    pub const SECTOR_COUNTER_BELOW: u16 = FIRST_YODA + 6;
    pub const SECTOR_COUNTER_ABOVE: u16 = FIRST_YODA + 7;
    pub const GAMES_WON_IS: u16 = FIRST_YODA + 8;
    pub const HOTSPOT_HOLDS_ITEM: u16 = FIRST_YODA + 9;
    pub const HAS_ANY_REQUIRED_ITEM: u16 = FIRST_YODA + 10;
    pub const COUNTER_IS_NOT: u16 = FIRST_YODA + 11;
    pub const RANDOM_IS_NOT: u16 = FIRST_YODA + 12;
    pub const SECTOR_COUNTER_IS_NOT: u16 = FIRST_YODA + 13;
    pub const GAMES_WON_ABOVE: u16 = FIRST_YODA + 14;
}

/// Instruction opcodes by name. [`instruction`] gives the meaning and the evidence.
pub mod instructions {
    pub const PLACE_TILE: u16 = 0;
    pub const MOVE_TILE: u16 = 1;
    pub const REMOVE_TILE: u16 = 2;
    pub const ENABLE_HOTSPOT: u16 = 3;
    pub const DISABLE_HOTSPOT: u16 = 4;
    pub const HERO_SAYS: u16 = 5;
    pub const WAIT: u16 = 6;
    pub const SET_COUNTER: u16 = 9;
    pub const ADD_TO_COUNTER: u16 = 10;
    pub const PLAY_SOUND: u16 = 11;
    pub const UPDATE_SCREEN: u16 = 12;
    pub const ROLL_RANDOM: u16 = 13;
    pub const HIDE_HERO: u16 = 14;
    pub const SHOW_HERO: u16 = 15;
    pub const DRAW_TILE_OVER: u16 = 16;
    pub const REDRAW_CELL: u16 = 17;
    pub const MOVE_HERO: u16 = 18;
    pub const REDRAW_AREA: u16 = 19;
    pub const REDRAW_ZONE: u16 = 20;
    pub const DISABLE_ACTION: u16 = 21;
    pub const ENABLE_CHARACTER: u16 = 22;
    pub const DISABLE_CHARACTER: u16 = 23;
    pub const ENABLE_ALL_CHARACTERS: u16 = 24;
    pub const DISABLE_ALL_CHARACTERS: u16 = 25;
    pub const WALK_HERO: u16 = 26;
    pub const WIN_GAME: u16 = 27;
    pub const CHARACTER_SAYS: u16 = 28;
    pub const ADD_ITEM: u16 = 29;
    pub const TAKE_ITEM_AT: u16 = 30;
    pub const LOSE_GAME: u16 = 31;
    pub const REMOVE_ITEM: u16 = 32;
    pub const MARK_PUZZLE_SOLVED: u16 = 33;
    pub const CHANGE_ZONE: u16 = 34;
    pub const NO_DROP_SOUND: u16 = 35;

    /// The instructions from this number on are of Yoda Stories only (see [`crate::yoda`]).
    pub const FIRST_YODA: u16 = 0x100;
    pub const SET_SECTOR_COUNTER: u16 = FIRST_YODA;
    pub const ADD_TO_SECTOR_COUNTER: u16 = FIRST_YODA + 1;
    pub const SET_RANDOM: u16 = FIRST_YODA + 2;
    pub const ADD_HEALTH: u16 = FIRST_YODA + 3;
}

/// How sure the meaning is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Certainty {
    /// Several independent observations agree.
    Confirmed,
    /// One clear observation, or several that fit but do not prove it.
    Likely,
    /// Only the argument count is known.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpcodeInfo {
    pub name: &'static str,
    /// Names of the arguments that the opcode uses, in stored order.
    pub arguments: &'static [&'static str],
    pub certainty: Certainty,
    pub evidence: &'static str,
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the tables hold Option so that unused opcodes can be None"
)]
const fn op(
    name: &'static str,
    arguments: &'static [&'static str],
    certainty: Certainty,
    evidence: &'static str,
) -> Option<OpcodeInfo> {
    Some(OpcodeInfo {
        name,
        arguments,
        certainty,
        evidence,
    })
}

use Certainty::{Confirmed, Likely};

const XY: &[&str] = &["x", "y"];
const XYL: &[&str] = &["x", "y", "layer"];

const CONDITIONS: [Option<OpcodeInfo>; 23] = [
    op(
        "clicked on",
        &["x × 32", "y × 32", "layer", "tile"],
        Confirmed,
        "EXE seg3:0x2A64: a click in the play area (view +0x3A), the clicked cell × 32 \
         (game +0x10AA, +0x10AC) is x, y, and the cell of the check has the tile in the \
         layer; false in the checks of a bump, a use or a set-up; no script uses it",
    ),
    op(
        "standing on",
        &["x", "y", "floor tile"],
        Confirmed,
        "EXE: the hero is at x, y and the floor layer has the tile; checked every tick",
    ),
    op(
        "bump into",
        &["x", "y", "object tile"],
        Confirmed,
        "EXE: the hero walks against x, y and the object layer has the tile",
    ),
    op(
        "use item on",
        &["x", "y", "layer", "tile", "item"],
        Confirmed,
        "EXE: the hero uses the item on x, y, the layer has the tile, and the item is the \
         used one; for item -1 the original takes the item from the world entry of the \
         zone, and any item is true when that entry has none; each hit step of an attack \
         uses the weapon's item; action names OnUseKey, UseItem",
    ),
    op(
        "zone set up",
        &[],
        Confirmed,
        "every SetUp action; random layout variants test it",
    ),
    op(
        "zone entered",
        &[],
        Likely,
        "Growl/NoGrowl and HealthCheck actions that must run on each entry",
    ),
    op(
        "counter is",
        &["value"],
        Confirmed,
        "tests the value that 'set counter' and 'add to counter' change",
    ),
    None,
    op(
        "game lost",
        &[],
        Confirmed,
        "EXE: game+0x50 is -1, set at the end of a lost game; no script uses it",
    ),
    op(
        "game won",
        &[],
        Confirmed,
        "EXE: game+0x50 is 1, set at the end of a won game; only zone 108 uses it",
    ),
    op(
        "has item",
        &["item"],
        Confirmed,
        "argument is always a named item; action names HasPickaxe, HasKey",
    ),
    op(
        "random rolled",
        &[],
        Confirmed,
        "EXE seg3:0x2D24: the random value of the zone (+0x7FC, -1 until the first \
         'roll random') is 0 or more; no script uses it",
    ),
    op(
        "random above",
        &["value"],
        Likely,
        "'off' variants after 'roll random' with a larger range",
    ),
    op(
        "random is",
        &["value"],
        Confirmed,
        "SetUp does 'roll random n', then actions 1..n test each value",
    ),
    op(
        "random below",
        &["value"],
        Likely,
        "used like 'random above' with opposite variants",
    ),
    op(
        "puzzle solved",
        &[],
        Likely,
        "action names OnPuzSolved, OpenChest",
    ),
    op(
        "after zone change",
        &[],
        Confirmed,
        "EXE: true in the checks at frames 5 and 10 of the zone change; FlyIn/DriveIn arrivals",
    ),
    op(
        "character is dead",
        &["placement"],
        Confirmed,
        "EXE: the placed character has no character number (-1) after it died; \
         action names OnKilledEnemy",
    ),
    op(
        "all characters dead",
        &[],
        Confirmed,
        "EXE: no placed character of the zone is alive; action names AllEnemyDead, AllDead",
    ),
    op(
        "tile at is",
        &["tile", "x", "y", "layer"],
        Confirmed,
        "x, y inside the zone, layer 0-2; scripts store flags as tiles 0/1 at (0,0)",
    ),
    op(
        "required item is",
        &["item"],
        Confirmed,
        "EXE: compares with the item that the puzzle of this world cell needs",
    ),
    op(
        "mission item is",
        &["item"],
        Likely,
        "only KidnapGabe!/KidnapMarcus! with the people Gabriela and Marcus",
    ),
    op(
        "health below",
        &["value"],
        Confirmed,
        "EXE: 401 - 100 x damage level - damage points is below the value; HealthCheck",
    ),
];

const INSTRUCTIONS: [Option<OpcodeInfo>; 36] = [
    op(
        "place tile",
        &["x", "y", "layer", "tile"],
        Confirmed,
        "x, y inside the zone, layer 0-2, tile number; BlowUpWall, maze set-up",
    ),
    op(
        "move tile",
        &["x", "y", "layer", "to x", "to y"],
        Confirmed,
        "moves boats and planes one cell at a time in arrival animations",
    ),
    op(
        "remove tile",
        XYL,
        Confirmed,
        "BlowUpWall; cells that later get redrawn",
    ),
    op(
        "enable hotspot",
        &["hotspot"],
        Confirmed,
        "zone 15: RevealDoor1 enables hotspot 1 that SetUpDoor disabled",
    ),
    op(
        "disable hotspot",
        &["hotspot"],
        Confirmed,
        "zone 18: each random variant disables the hotspots it hides",
    ),
    op(
        "hero says",
        &[],
        Confirmed,
        "always has text; text is Indy speaking (NoticeDoor)",
    ),
    op(
        "wait",
        &["tenths of a second"],
        Confirmed,
        "EXE: waits for the argument × 100 ms of the clock",
    ),
    None,
    None,
    op(
        "set counter",
        &["value"],
        Confirmed,
        "paired with 'counter is' in 136 of 140 zones",
    ),
    op(
        "add to counter",
        &["value"],
        Confirmed,
        "zone 59: each killed snake adds 1; messages at counter 3, 9, 16",
    ),
    op(
        "play sound",
        &["sound"],
        Confirmed,
        "Growl plays ROAR.WAV, Explosion EXPLODE.WAV, OpenDoor DOOR.WAV",
    ),
    op(
        "update screen",
        &[],
        Confirmed,
        "after 'redraw cell'/'redraw area', before 'wait'",
    ),
    op(
        "roll random",
        &["range"],
        Confirmed,
        "SetUp actions; 'random is' tests 1..range",
    ),
    op(
        "hide hero",
        &[],
        Confirmed,
        "start of vehicle and movement animations",
    ),
    op(
        "show hero",
        &[],
        Confirmed,
        "end of vehicle and movement animations",
    ),
    op(
        "draw tile over",
        &["x", "y", "tile"],
        Confirmed,
        "EXE: copies the tile into the screen image only (index 0 transparent); it stays \
         until a redraw of the cell",
    ),
    op(
        "redraw cell",
        XY,
        Confirmed,
        "after a tile change at the same cell",
    ),
    op(
        "move hero",
        XY,
        Confirmed,
        "follows the boat or plane cell by cell while the hero is hidden",
    ),
    op(
        "redraw area",
        &["x", "y", "to x", "to y"],
        Confirmed,
        "covers exactly the cells that the action changed",
    ),
    op(
        "redraw zone",
        &[],
        Confirmed,
        "EXE: draws every cell of the zone again; 4 uses, at the end of maze variants",
    ),
    op(
        "disable action",
        &[],
        Confirmed,
        "last instruction of actions that must run once",
    ),
    op(
        "enable character",
        &["placement"],
        Confirmed,
        "EXE: sets the enabled flag of the placed character; ActAll, ActD1",
    ),
    op(
        "disable character",
        &["placement"],
        Confirmed,
        "EXE: clears the enabled flag of the placed character; SetUp actions",
    ),
    op(
        "enable all characters",
        &[],
        Confirmed,
        "EXE: sets the enabled flag of every placed character of the zone",
    ),
    op(
        "disable all characters",
        &[],
        Confirmed,
        "EXE: clears the enabled flag of every placed character; turnoffenemies",
    ),
    op(
        "walk hero",
        &["x", "y", "to x", "to y", "delay"],
        Confirmed,
        "EXE: one cell per step, x and y each move 1 toward the end; delay × 100 ms per step",
    ),
    op(
        "win game",
        &[],
        Confirmed,
        "EXE: ends the game as won and adds 1 to the won games; after 'mark puzzle solved'",
    ),
    op(
        "character says",
        XY,
        Confirmed,
        "always has text; x, y is a character in the zone",
    ),
    op(
        "add item",
        &["item"],
        Confirmed,
        "SandBag gives Ídolo de Oro; the bucket becomes Cubo de Agua",
    ),
    op(
        "take item at",
        &["item", "x", "y"],
        Confirmed,
        "GetP1 gives the item; EXE: item -1 is the world cell's item, and no later action runs",
    ),
    op(
        "lose game",
        &[],
        Confirmed,
        "EXE: adds 300 damage, then ends the game as lost",
    ),
    op(
        "remove item",
        &["item"],
        Confirmed,
        "SandBag removes Saco de Arena; EXE: -1 removes the item that the world cell needs",
    ),
    op(
        "mark puzzle solved",
        &[],
        Confirmed,
        "EXE: sets the solved marks of the world cell that 'puzzle solved' tests",
    ),
    op(
        "change zone",
        &["zone", "x", "y"],
        Confirmed,
        "EXE: puts the hero at x, y; the zone changes after the check of all actions",
    ),
    op(
        "no drop sound",
        &[],
        Confirmed,
        "EXE: seg3:0x33E8 sets the result bit of 'play sound', and seg4:0x4773 then plays \
         no sound for the drop of the item; start of some trade and raft scenes",
    ),
];

#[must_use]
pub fn condition(opcode: u16) -> Option<OpcodeInfo> {
    CONDITIONS.get(usize::from(opcode)).copied().flatten()
}

#[must_use]
pub fn instruction(opcode: u16) -> Option<OpcodeInfo> {
    INSTRUCTIONS.get(usize::from(opcode)).copied().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::ARGUMENT_COUNT;

    #[test]
    fn no_opcode_uses_more_than_the_stored_arguments() {
        for info in CONDITIONS.iter().chain(&INSTRUCTIONS).flatten() {
            assert!(info.arguments.len() <= ARGUMENT_COUNT, "{}", info.name);
        }
    }

    #[test]
    fn every_named_opcode_has_a_table_entry() {
        use super::{conditions as c, instructions as i};
        let named_conditions = [
            c::CLICKED_ON,
            c::STANDING_ON,
            c::BUMP_INTO,
            c::USE_ITEM_ON,
            c::ZONE_SET_UP,
            c::ZONE_ENTERED,
            c::COUNTER_IS,
            c::GAME_LOST,
            c::GAME_WON,
            c::HAS_ITEM,
            c::RANDOM_ROLLED,
            c::RANDOM_ABOVE,
            c::RANDOM_IS,
            c::RANDOM_BELOW,
            c::PUZZLE_SOLVED,
            c::AFTER_ZONE_CHANGE,
            c::CHARACTER_IS_DEAD,
            c::ALL_CHARACTERS_DEAD,
            c::TILE_AT_IS,
            c::REQUIRED_ITEM_IS,
            c::MISSION_ITEM_IS,
            c::HEALTH_BELOW,
        ];
        let named_instructions = [
            i::PLACE_TILE,
            i::MOVE_TILE,
            i::REMOVE_TILE,
            i::ENABLE_HOTSPOT,
            i::DISABLE_HOTSPOT,
            i::HERO_SAYS,
            i::WAIT,
            i::SET_COUNTER,
            i::ADD_TO_COUNTER,
            i::PLAY_SOUND,
            i::UPDATE_SCREEN,
            i::ROLL_RANDOM,
            i::HIDE_HERO,
            i::SHOW_HERO,
            i::DRAW_TILE_OVER,
            i::REDRAW_CELL,
            i::MOVE_HERO,
            i::REDRAW_AREA,
            i::REDRAW_ZONE,
            i::DISABLE_ACTION,
            i::ENABLE_CHARACTER,
            i::DISABLE_CHARACTER,
            i::ENABLE_ALL_CHARACTERS,
            i::DISABLE_ALL_CHARACTERS,
            i::WALK_HERO,
            i::WIN_GAME,
            i::CHARACTER_SAYS,
            i::ADD_ITEM,
            i::TAKE_ITEM_AT,
            i::REMOVE_ITEM,
            i::LOSE_GAME,
            i::MARK_PUZZLE_SOLVED,
            i::CHANGE_ZONE,
            i::NO_DROP_SOUND,
        ];
        assert!(named_conditions.iter().all(|&op| condition(op).is_some()));
        assert!(
            named_instructions
                .iter()
                .all(|&op| instruction(op).is_some())
        );
    }

    #[test]
    fn looks_up_by_opcode() {
        assert_eq!(instruction(0).unwrap().name, "place tile");
        assert_eq!(condition(2).unwrap().arguments, ["x", "y", "object tile"]);
        assert_eq!(condition(7), None);
        assert_eq!(instruction(999), None);
    }
}
