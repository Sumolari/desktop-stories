//! The rooms behind the doors of the start zone. Their scripts use each script command of
//! the game at least once, with the commands of the other zones.

use da_formats::action::Command;
use da_formats::opcode::{conditions, instructions};
use da_formats::zone_extras::hotspot_kind;

use super::{
    Area, ENEMIES, OBJECT_LAYER, START_ZONE, Zones, argument, command, says, tiles, zone_kinds,
};

const FLOOR_LAYER: i16 = 0;
/// The place of the door to the last room in the hotspots of the item room.
const LAST_DOOR: u16 = 1;

/// Adds the rooms and their doors.
pub(super) fn build(zones: &mut Zones) {
    let first = zones.next_number();
    let rooms = [
        tile_room(),
        character_room(),
        item_room(first + 3),
        last_room(first + 4),
        end_room(),
    ];
    let doors = [(5, 10), (8, 10), (11, 10)];
    let start = &mut zones.0[usize::from(START_ZONE)];
    for (door, room) in doors.into_iter().zip(first..) {
        start.hotspot(hotspot_kind::DOOR_IN, door, Some(room));
    }
    zones.0.extend(rooms);
}

fn room(name: &str) -> Area {
    let mut area = Area::room(name.to_owned(), zone_kinds::ROOM);
    area.hotspot(hotspot_kind::DOOR_OUT, (4, 7), None);
    area
}

/// Something that starts a script when the hero walks against it.
fn block(area: &mut Area, (x, y): (u16, u16)) -> Command {
    area.put((x, y), tiles::LOCK);
    bump((x, y))
}

fn bump((x, y): (u16, u16)) -> Command {
    let tile = argument(tiles::LOCK);
    command(conditions::BUMP_INTO, &[argument(x), argument(y), tile])
}

fn stands_on(x: i16, y: i16) -> Command {
    let floor = argument(tiles::ROOM_FLOOR);
    command(conditions::STANDING_ON, &[x, y, floor])
}

fn when(condition: u16) -> Command {
    command(condition, &[])
}

fn number_is(condition: u16, number: i16) -> Command {
    command(condition, &[number])
}

fn hero_says(text: &str) -> Command {
    says(instructions::HERO_SAYS, &[], text)
}

fn once() -> Command {
    command(instructions::DISABLE_ACTION, &[])
}

fn place(x: i16, y: i16, layer: i16, tile: u16) -> Command {
    command(instructions::PLACE_TILE, &[x, y, layer, argument(tile)])
}

/// The tiles, the picture, the counter and the random number.
fn tile_room() -> Area {
    let mut area = room("Tiles");
    roll_a_die(&mut area);
    let moved = block(&mut area, (4, 2));
    let removed = block(&mut area, (7, 2));
    area.script(
        "FirstVisit",
        vec![when(conditions::ZONE_SET_UP)],
        vec![
            command(instructions::SET_COUNTER, &[3]),
            place(1, 5, OBJECT_LAYER, tiles::ROCK),
            hero_says("This is my first visit."),
        ],
    );
    area.script(
        "Enter",
        vec![when(conditions::ZONE_ENTERED)],
        vec![
            command(instructions::ADD_TO_COUNTER, &[1]),
            command(instructions::PLAY_SOUND, &[3]),
        ],
    );
    area.script(
        "Picture",
        vec![when(conditions::AFTER_ZONE_CHANGE)],
        vec![
            command(instructions::DRAW_TILE_OVER, &[4, 4, argument(tiles::ROOF)]),
            command(instructions::UPDATE_SCREEN, &[]),
            command(instructions::WAIT, &[3]),
            command(instructions::REDRAW_CELL, &[4, 4]),
        ],
    );
    area.script(
        "MoveRight",
        vec![
            moved,
            command(
                conditions::TILE_AT_IS,
                &[argument(tiles::LOCK), 4, 2, OBJECT_LAYER],
            ),
        ],
        vec![
            command(instructions::MOVE_TILE, &[4, 2, OBJECT_LAYER, 5, 2]),
            command(instructions::SET_COUNTER, &[20]),
        ],
    );
    area.script(
        "MoveLeft",
        vec![bump((5, 2)), number_is(conditions::COUNTER_IS, 20)],
        vec![
            command(instructions::MOVE_TILE, &[5, 2, OBJECT_LAYER, 4, 2]),
            command(instructions::ADD_TO_COUNTER, &[-10]),
        ],
    );
    area.script(
        "Hide",
        vec![stands_on(6, 5)],
        vec![
            command(instructions::HIDE_HERO, &[]),
            command(instructions::UPDATE_SCREEN, &[]),
            command(instructions::WAIT, &[2]),
            command(instructions::SHOW_HERO, &[]),
            once(),
        ],
    );
    area.script(
        "Remove",
        vec![removed, when(conditions::ALL_CHARACTERS_DEAD)],
        vec![
            command(instructions::REMOVE_TILE, &[7, 2, OBJECT_LAYER]),
            says(
                instructions::CHARACTER_SAYS,
                &[7, 2],
                "The block is not here now.",
            ),
            once(),
        ],
    );
    area
}

fn roll_a_die(area: &mut Area) {
    let dice = block(area, (2, 2));
    area.script(
        "Roll",
        vec![dice.clone()],
        vec![command(instructions::ROLL_RANDOM, &[6])],
    );
    area.script(
        "High",
        vec![
            dice.clone(),
            when(conditions::RANDOM_ROLLED),
            number_is(conditions::RANDOM_ABOVE, 3),
        ],
        vec![
            place(1, 3, FLOOR_LAYER, tiles::GRASS),
            command(instructions::REDRAW_AREA, &[1, 3, 2, 4]),
        ],
    );
    area.script(
        "Low",
        vec![dice.clone(), number_is(conditions::RANDOM_BELOW, 4)],
        vec![
            place(1, 3, FLOOR_LAYER, tiles::ROOM_FLOOR),
            command(instructions::REDRAW_ZONE, &[]),
        ],
    );
    area.script(
        "Six",
        vec![dice, number_is(conditions::RANDOM_IS, 6)],
        vec![hero_says("This is a six.")],
    );
}

/// The characters, the health and the moves of the hero.
fn character_room() -> Area {
    let mut area = room("Characters");
    area.enemy(ENEMIES[0], (2, 2));
    area.enemy(ENEMIES[1], (2, 4));
    let one = block(&mut area, (6, 2));
    let all = block(&mut area, (7, 4));
    area.script(
        "FirstVisit",
        vec![when(conditions::ZONE_SET_UP)],
        vec![command(instructions::DISABLE_ALL_CHARACTERS, &[])],
    );
    area.script(
        "One",
        vec![one.clone()],
        vec![
            command(instructions::ENABLE_CHARACTER, &[0]),
            hero_says("The snake can move."),
            once(),
        ],
    );
    area.script(
        "OneIsDead",
        vec![one.clone(), number_is(conditions::CHARACTER_IS_DEAD, 0)],
        vec![hero_says("The snake is dead."), once()],
    );
    area.script(
        "All",
        vec![all.clone()],
        vec![
            command(instructions::ENABLE_ALL_CHARACTERS, &[]),
            command(instructions::DISABLE_CHARACTER, &[0]),
            once(),
        ],
    );
    area.script(
        "AllAreDead",
        vec![all, when(conditions::ALL_CHARACTERS_DEAD)],
        vec![hero_says("They are all dead."), once()],
    );
    area.script(
        "Hurt",
        vec![one, number_is(conditions::HEALTH_BELOW, 295)],
        vec![
            command(instructions::ADD_ITEM, &[argument(tiles::MEDICINE)]),
            once(),
        ],
    );
    area.script(
        "Walk",
        vec![stands_on(2, 6)],
        vec![
            command(instructions::WALK_HERO, &[2, 6, 6, 6, 1]),
            command(instructions::MOVE_HERO, &[5, 5]),
        ],
    );
    area
}

/// The items, the hotspots and the world cell.
fn item_room(last_room: u16) -> Area {
    const MINT: i16 = argument(tiles::MINT);
    const BANANAS: i16 = argument(tiles::BANANAS);
    let mut area = room("Items");
    area.hotspot(hotspot_kind::DOOR_IN, (7, 6), Some(last_room));
    let gives = block(&mut area, (2, 2));
    let trades = block(&mut area, (4, 2));
    block(&mut area, (6, 2));
    let shows = block(&mut area, (2, 4));
    let tells = block(&mut area, (6, 4));
    area.script(
        "FirstVisit",
        vec![when(conditions::ZONE_SET_UP)],
        vec![command(
            instructions::DISABLE_HOTSPOT,
            &[argument(LAST_DOOR)],
        )],
    );
    area.script(
        "Give",
        vec![gives],
        vec![
            command(instructions::ADD_ITEM, &[MINT]),
            command(instructions::MARK_PUZZLE_SOLVED, &[]),
            once(),
        ],
    );
    area.script(
        "Trade",
        vec![trades, number_is(conditions::HAS_ITEM, MINT)],
        vec![
            command(instructions::REMOVE_ITEM, &[MINT]),
            command(instructions::ADD_ITEM, &[BANANAS]),
            once(),
        ],
    );
    let used = [6, 2, OBJECT_LAYER, argument(tiles::LOCK), BANANAS];
    area.script(
        "OpenDoor",
        vec![command(conditions::USE_ITEM_ON, &used)],
        vec![
            command(instructions::NO_DROP_SOUND, &[]),
            command(instructions::REMOVE_ITEM, &[BANANAS]),
            command(instructions::ENABLE_HOTSPOT, &[argument(LAST_DOOR)]),
            once(),
        ],
    );
    area.script(
        "Show",
        vec![shows],
        vec![
            command(
                instructions::TAKE_ITEM_AT,
                &[argument(tiles::MEDICINE), 2, 5],
            ),
            once(),
        ],
    );
    area.script(
        "Solved",
        vec![
            tells.clone(),
            when(conditions::PUZZLE_SOLVED),
            number_is(conditions::REQUIRED_ITEM_IS, -1),
        ],
        vec![
            hero_says("The start needs no item, and I know my mission."),
            once(),
        ],
    );
    for goal in tiles::GOAL_ITEMS {
        area.script(
            "Mission",
            vec![
                tells.clone(),
                number_is(conditions::MISSION_ITEM_IS, argument(goal)),
            ],
            vec![
                hero_says(&format!("I must find Goal {goal}.")),
                command(instructions::DISABLE_HOTSPOT, &[argument(LAST_DOOR)]),
                once(),
            ],
        );
    }
    area
}

/// The use of an item on the first block ends the game. The second block brings the hero to
/// the end room, as the last scene of Indiana Jones does: in the original, the hero cannot
/// walk after a script changes the zone. The hero must first wait in the corner, so that the
/// computer player does not come to this end.
fn last_room(end_room: u16) -> Area {
    let mut area = room("Lose");
    block(&mut area, (4, 2));
    let used = [4, 2, OBJECT_LAYER, argument(tiles::LOCK), -1];
    area.script(
        "LoseGame",
        vec![command(conditions::USE_ITEM_ON, &used)],
        vec![command(instructions::LOSE_GAME, &[])],
    );
    let goes = block(&mut area, (6, 2));
    area.script(
        "Wait",
        vec![stands_on(1, 1)],
        vec![command(instructions::ADD_TO_COUNTER, &[1])],
    );
    area.script(
        "GoToTheEnd",
        vec![goes, number_is(conditions::COUNTER_IS, 5)],
        vec![command(
            instructions::CHANGE_ZONE,
            &[argument(end_room), 4, 4],
        )],
    );
    area
}

fn end_room() -> Area {
    let mut area = room("End");
    area.script(
        "LoseGame",
        vec![when(conditions::ZONE_SET_UP)],
        vec![command(instructions::LOSE_GAME, &[])],
    );
    area
}
