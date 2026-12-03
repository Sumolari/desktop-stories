//! What each script opcode means, as found from the original data.
//!
//! Method: the argument count of an opcode is the number of leading argument positions
//! whose values are always plausible (unused positions hold random memory). The meaning
//! comes from the action names in `ANAM`, from what the arguments point to (cells,
//! tiles, item names, sounds, hotspots, character placements), and from scripts that
//! use the opcode together with others. `evidence` records the main reason for each.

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

use Certainty::{Confirmed, Likely, Unknown};

const XY: &[&str] = &["x", "y"];
const XYL: &[&str] = &["x", "y", "layer"];

const CONDITIONS: [Option<OpcodeInfo>; 23] = [
    None,
    op(
        "standing on",
        &["x", "y", "tile"],
        Confirmed,
        "action names WalkOn<x>,<y>; x and y always inside the zone",
    ),
    op(
        "bump into",
        &["x", "y", "tile"],
        Confirmed,
        "action names NoticeDoor, NoticeBlock, GetP; tile is the one at that cell",
    ),
    op(
        "use item on",
        &["x", "y", "layer", "tile", "item"],
        Confirmed,
        "action names OnUseKey, UseItem; item -1 means any item",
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
    None,
    op(
        "used item is puzzle item",
        &[],
        Likely,
        "only with 'use item on' in Return<item> actions",
    ),
    op(
        "has item",
        &["item"],
        Confirmed,
        "argument is always a named item; action names HasPickaxe, HasKey",
    ),
    None,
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
        "entered by vehicle",
        &[],
        Confirmed,
        "starts every FlyIn/DriveIn/BoatIn arrival animation",
    ),
    op(
        "character is dead",
        &["placement"],
        Confirmed,
        "argument always below the zone's placement count; action names OnKilledEnemy",
    ),
    op(
        "all enemies dead",
        &[],
        Confirmed,
        "action names AllEnemyDead, AllDead",
    ),
    op(
        "tile at is",
        &["tile", "x", "y", "layer"],
        Confirmed,
        "x, y inside the zone, layer 0-2; scripts store flags as tiles 0/1 at (0,0)",
    ),
    op(
        "lacks item",
        &["item"],
        Likely,
        "argument always a named item; action names NoPole, NoBranch",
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
        Likely,
        "action names HealthCheck, NearDeathChk",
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
        &["time"],
        Confirmed,
        "between screen updates in animations",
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
        Likely,
        "inside animations, next to 'move tile'",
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
        "unknown 20",
        &[],
        Unknown,
        "4 uses, at the end of maze variants",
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
        Likely,
        "argument always below the zone's placement count; ActAll, ActD1",
    ),
    op(
        "disable character",
        &["placement"],
        Likely,
        "argument always below the zone's placement count; SetUp actions",
    ),
    op(
        "enable all enemies",
        &[],
        Likely,
        "at the end of talk scenes that disabled them",
    ),
    op(
        "disable all enemies",
        &[],
        Likely,
        "action names turnoffenemies, SetUpSpiders; start of talk scenes",
    ),
    op(
        "unknown 26",
        &["x", "y", "to x", "to y", "argument 5"],
        Unknown,
        "MoveIndy actions; fifth argument always 1",
    ),
    op(
        "puzzle done (A)",
        &[],
        Likely,
        "in 16 puzzle-solved actions just after (B); alone in 1",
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
        "GetP1: removes the item tile at x, y and gives the item",
    ),
    op("unknown 31", &[], Unknown, "1 use"),
    op(
        "remove item",
        &["item"],
        Confirmed,
        "SandBag removes Saco de Arena; -1 removes the used item",
    ),
    op(
        "puzzle done (B)",
        &[],
        Likely,
        "in 16 puzzle-solved actions just before (A); alone in 7",
    ),
    op(
        "change zone",
        &["zone", "x", "y"],
        Likely,
        "1 use, GoWithET; zone 338, cell (4, 4)",
    ),
    op(
        "unknown 35",
        &[],
        Unknown,
        "start of some trade and raft scenes",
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
    fn looks_up_by_opcode() {
        assert_eq!(instruction(0).unwrap().name, "place tile");
        assert_eq!(condition(2).unwrap().arguments, ["x", "y", "tile"]);
        assert_eq!(condition(0), None);
        assert_eq!(instruction(999), None);
    }
}
