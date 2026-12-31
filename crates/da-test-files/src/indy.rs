//! A made-up game with the structure of Indiana Jones. It has enough zones of each kind for
//! the world generator, also when the zones of the last world cannot be used again.
//!
//! `DESKADV.EXE` has some numbers in its code (see `da_engine::rules`): the tiles in
//! [`tiles`] without a group, puzzle 134, and the sounds. The game must have them too. The
//! program has room for 18 sounds: with more, it writes over its other data (`seg3:0xB570`)
//! and stops with a fault. The character numbers must have no gap: it uses them as places in
//! its list (`seg3:0xB45A`).

use std::collections::BTreeMap;

use da_formats::character::Character;
use da_formats::opcode::instructions;
use da_formats::puzzle::Puzzle;
use da_formats::tile::{Tile, flags};
use da_formats::zone_extras::hotspot_kind;
use da_formats::{GameData, GameKind};

use crate::art::{self, color};
use crate::puzzles::{FOR_A_LOCK, FOR_A_PERSON, FOR_THE_LAST_GATE, GOAL, puzzle};
use crate::rooms::{self, Props};
use crate::tiles::item_class;
use crate::zones::{
    Area, ITEM_PLACE, SPECIAL_ITEM_PLACE, Script, Zones, command, give_item, index, kinds,
};
use crate::{cast, program, write};

/// The tile numbers.
pub mod tiles {
    use std::ops::Range;

    pub use crate::tiles::*;

    pub const COUNT: u16 = 1144;

    pub const ENEMIES: [Range<u16>; 2] = [120..128, 128..136];
    pub const PEOPLE: Range<u16> = 200..260;
    /// The items that the puzzles need and give.
    pub const QUEST_ITEMS: Range<u16> = 900..948;
    pub const GOAL_ITEMS: Range<u16> = 950..966;

    pub const MACHETE: u16 = 438;
    pub const MAP: u16 = 443;
    pub const WHIP: u16 = 449;
    pub const PISTOL: u16 = 450;
    pub const SPEAR: u16 = 454;
    pub const BOW: u16 = 515;
    pub const MINT: u16 = 696;
    pub const MARCUS: u16 = 791;
    pub const DESK: u16 = 794;
    pub const TEQUILA: u16 = 1038;
    pub const MEDICINE: u16 = 1085;
    pub const BANANAS: u16 = 1133;
}

/// The program always starts in this zone (`seg5:0x0F4A`).
pub const START_ZONE: u16 = 120;

const ENEMIES: [u16; 2] = [6, 7];

/// The game as the reader gives it.
#[must_use]
pub fn game() -> GameData {
    let zones = made_up_zones();
    let mut game = GameData {
        kind: GameKind::Indy,
        language: Some(da_formats::language::TextLanguage::English),
        palette: art::palette(),
        startup_image: art::startup_image(),
        tiles: (0..tiles::COUNT).map(tile).collect(),
        tile_names: (0..tiles::COUNT)
            .filter_map(|number| Some((number, item_name(number)?)))
            .collect(),
        name_forms: BTreeMap::new(),
        zone_names: zones.collect(|zone| Some(zone.name.clone())),
        action_names: zones.collect(|zone| {
            let names = |(at, action): (usize, &Script)| (index(at), action.name.to_owned());
            (!zone.scripts.is_empty()).then(|| zone.scripts.iter().enumerate().map(names).collect())
        }),
        actions: BTreeMap::new(),
        hotspots: BTreeMap::new(),
        zone_extras: Vec::new(),
        zones: Vec::new(),
        characters: characters(),
        sounds: sounds(),
        puzzle_names: puzzles()
            .iter()
            .map(|(number, puzzle)| format!("Puzzle{number}K{}", puzzle.kind))
            .collect(),
        puzzles: puzzles(),
        strings: strings(),
        dialogs: BTreeMap::new(),
        icons: BTreeMap::new(),
        bitmaps: BTreeMap::new(),
        bananas_text: Some("These test bananas are good.".to_owned()),
    };
    zones.fill(&mut game);
    game
}

/// The data file of [`game`].
#[must_use]
pub fn data_file() -> Vec<u8> {
    write::data_file(&game())
}

/// The program file of [`game`].
#[must_use]
pub fn program_file() -> Vec<u8> {
    program::indy(&game())
}

fn item_name(number: u16) -> Option<String> {
    let name = match number {
        tiles::MACHETE => "Test Machete",
        tiles::MAP => "Test Map",
        tiles::WHIP => "Test Whip",
        tiles::PISTOL => "Test Pistol",
        tiles::SPEAR => "Test Spear",
        tiles::BOW => "Test Bow",
        tiles::MINT => "Test Mint",
        tiles::MEDICINE => "Test Medicine",
        tiles::BANANAS => "Test Bananas",
        tiles::TEQUILA => "Test Tequila",
        _ if tiles::QUEST_ITEMS.contains(&number) => return Some(format!("Item {number}")),
        _ if tiles::GOAL_ITEMS.contains(&number) => return Some(format!("Goal {number}")),
        _ => return None,
    };
    Some(name.to_owned())
}

fn tile(number: u16) -> Tile {
    use tiles::{
        BANANAS, BOW, DESK, ENEMIES, GOAL_ITEMS, ITEM, MACHETE, MAP, MARCUS, MEDICINE, MINT,
        PEOPLE, PERSON, PISTOL, QUEST_ITEMS, SPEAR, TEQUILA, UNUSED, WHIP,
    };
    let look = tiles::shared(number).unwrap_or_else(|| match number {
        MAP => (ITEM | flags::MAP, color(5, 5, 2), 6),
        MACHETE | PISTOL => (ITEM | flags::WEAPON, color(2, 3, 5), 6),
        WHIP => (ITEM | flags::WEAPON | flags::FRIEND, color(2, 3, 5), 6),
        SPEAR | BOW => (ITEM | flags::WEAPON | flags::ENEMY, color(2, 3, 5), 6),
        MINT | MEDICINE | BANANAS => (ITEM | flags::HEALING, color(1, 5, 1), 6),
        TEQUILA => (ITEM | flags::HARMFUL, color(5, 0, 0), 6),
        MARCUS | DESK => (PERSON | flags::FRIEND, color(4, 0, 4), 4),
        _ if ENEMIES.iter().any(|frames| frames.contains(&number)) => {
            (PERSON | flags::ENEMY, color(5, 0, 1), 4)
        }
        _ if PEOPLE.contains(&number) => (PERSON | flags::FRIEND, color(4, 0, 4), 4),
        _ if QUEST_ITEMS.contains(&number) => (ITEM | item_class(number).1, color(0, 4, 4), 6),
        _ if GOAL_ITEMS.contains(&number) => (ITEM | item_class(number).1, color(5, 4, 0), 6),
        _ => UNUSED,
    });
    tiles::tile(number, look)
}

fn sounds() -> Vec<String> {
    const PROGRAM_SOUNDS: [&str; 18] = [
        "SCHWING.WAV",
        "PUSH.WAV",
        "SWITCH.WAV",
        "SHPOONK.WAV",
        "INDYHURT.WAV",
        "ROAR.WAV",
        "DOOR.WAV",
        "EXPLODE.WAV",
        "NOGO.WAV",
        "WHIP.WAV",
        "GUNSHOT.WAV",
        "MACHETE.WAV",
        "SPEAR.WAV",
        "ARROW.WAV",
        "FLOURISH.MID",
        "THEME.MID",
        "DEFEAT.MID",
        "VICTORY.MID",
    ];
    PROGRAM_SOUNDS
        .iter()
        .map(|name| format!("C:\\TEST\\{name}"))
        .collect()
}

fn characters() -> BTreeMap<u16, Character> {
    let all = [
        cast::hero(),
        cast::weapon("Whip", tiles::WHIP, false, [9, 2]),
        cast::weapon("Pistol", tiles::PISTOL, true, [10, 5]),
        cast::weapon("Machete", tiles::MACHETE, false, [11, 7]),
        cast::weapon("Spear", tiles::SPEAR, true, [12, 4]),
        cast::weapon("Bow", tiles::BOW, true, [13, 4]),
        cast::enemy("Snake", 1, tiles::ENEMIES[0].start, [4, 5]),
        cast::enemy("Guard", 3, tiles::ENEMIES[1].start, [8, 10]),
    ];
    (0..).zip(all).collect()
}

/// Each quest item has a puzzle of each kind that a gate can ask for, and each goal item has
/// a goal.
fn puzzles() -> BTreeMap<u16, Puzzle> {
    let gate = |kind| tiles::QUEST_ITEMS.map(move |item| puzzle(kind, item));
    let all = [FOR_A_PERSON, FOR_A_LOCK]
        .into_iter()
        .flat_map(gate)
        .chain(tiles::GOAL_ITEMS.map(|item| puzzle(GOAL, item)))
        .chain(gate(FOR_THE_LAST_GATE));
    (0..).zip(all).collect()
}

fn strings() -> BTreeMap<u16, String> {
    [
        (0xE005, "The test game makes the world of the game..."),
        (0xE00B, "You did the test and the game is over!"),
        (0xE00C, "That was the last thing that I had to do."),
        (0xE00D, "Solved"),
        (0xE00E, "This place needs "),
        (0xE00F, "You can find "),
        (0xE010, "a map"),
        (0xE011, "something of use"),
        (0xE012, "a weapon"),
        (0xE013, "The start of the game"),
        (0xE014, "You won the game"),
        (0xE015, "The map does not know this place"),
        (0xE016, "a tool"),
        (0xE017, "a part"),
        (0xE018, "a valuable thing"),
        (0xE019, "a key"),
        (0xE01A, "Open place"),
    ]
    .into_iter()
    .map(|(number, text)| (number, text.to_owned()))
    .collect()
}

const FIELDS: usize = 69;
const LINES: usize = 8;
const TUNNELS: usize = 12;
const LAST_GATES: usize = 8;
const PERSON_GATES: usize = 36;
const LOCK_GATES: usize = 36;
const FINDS: usize = 40;

fn made_up_zones() -> Zones {
    use tiles::QUEST_ITEMS;
    let mut zones = Zones::new(BTreeMap::from([(START_ZONE, start())]));
    for screen in rooms::end_screens() {
        zones.add(screen);
    }
    for number in 0..FIELDS {
        plain_field(&mut zones, number);
    }
    for kind in kinds::LINES {
        for number in 0..LINES {
            let mut area = Area::field(format!("Line{kind}N{number}"), kind);
            area.lock(QUEST_ITEMS, Vec::new());
            zones.add(area);
        }
    }
    for number in 0..TUNNELS {
        let mut area = Area::field(format!("TunnelIn{number}"), kinds::TUNNEL_IN);
        area.lock(QUEST_ITEMS, Vec::new());
        let other = Area::field(format!("TunnelOut{number}"), kinds::TUNNEL_OUT);
        zones.add_tunnel(area, other);
    }
    let mut people = tiles::PEOPLE;
    for person in people.by_ref().take(LAST_GATES) {
        let mut area = Area::field(format!("LastGate{person}"), kinds::LAST_GATE);
        area.hotspot(ITEM_PLACE, (5, 8), None);
        area.extras.zax2_items = tiles::GOAL_ITEMS.collect();
        area.person(
            person,
            QUEST_ITEMS,
            vec![command(instructions::WIN_GAME, &[])],
        );
        zones.add(area);
    }
    for person in people.take(PERSON_GATES) {
        let mut area = Area::field(format!("Person{person}"), kinds::PERSON_GATE);
        area.extras.zax2_items = QUEST_ITEMS.collect();
        area.person(person, QUEST_ITEMS, vec![give_item()]);
        zones.add(area);
    }
    for number in 0..LOCK_GATES {
        let mut area = Area::field(format!("Lock{number}"), kinds::LOCK_GATE);
        area.lock(QUEST_ITEMS, vec![give_item()]);
        area.put((10, 8), tiles::LOCK);
        area.hotspot(ITEM_PLACE, (10, 8), None);
        area.extras.zax2_items = QUEST_ITEMS.collect();
        zones.add(area);
    }
    for number in 0..FINDS {
        find(&mut zones, number);
    }
    rooms_of_the_start(&mut zones);
    zones
}

/// The zone where the game starts, with the person that tells the mission.
fn start() -> Area {
    let mut area = Area::field("Start".to_owned(), kinds::START);
    area.put((4, 1), tiles::MARCUS);
    area.put((4, 2), tiles::DESK);
    area
}

/// A zone without a puzzle: empty, with enemies, with an arrival point, or with a door.
fn plain_field(zones: &mut Zones, number: usize) {
    let mut area = Area::field(format!("Field{number}"), kinds::FIELD);
    match number % 4 {
        0 => {}
        1 => {
            area.enemy(ENEMIES[0], (5, 12));
            area.enemy(ENEMIES[1], (13, 6));
        }
        2 => area.hotspot(hotspot_kind::TELEPORTER, (9, 13), None),
        _ => {
            let mut room = Area::room(format!("FieldRoom{number}"), kinds::ROOM);
            room.hotspot(SPECIAL_ITEM_PLACE, (3, 3), None);
            return zones.add_with_room(area, room);
        }
    }
    zones.add(area);
}

/// A zone where the player finds an item, in the field or in a room.
fn find(zones: &mut Zones, number: usize) {
    let items = tiles::QUEST_ITEMS.chain([
        tiles::MAP,
        tiles::MACHETE,
        tiles::PISTOL,
        tiles::SPEAR,
        tiles::BOW,
    ]);
    let mut area = Area::field(format!("Find{number}"), kinds::FIND);
    if number.is_multiple_of(2) {
        area.finds(8, items);
        zones.add(area);
    } else {
        let mut room = Area::room(format!("FindRoom{number}"), kinds::ROOM);
        room.finds(3, items);
        zones.add_with_room(area, room);
    }
}

/// The rooms with the script commands, behind doors of the start zone.
fn rooms_of_the_start(zones: &mut Zones) {
    let props = Props {
        game: GameKind::Indy,
        enemies: ENEMIES,
        items: [tiles::MINT, tiles::BANANAS, tiles::MEDICINE],
        goals: tiles::GOAL_ITEMS.collect(),
    };
    let first = zones.next_number();
    let rooms = [
        rooms::tile_room(&props),
        rooms::character_room(&props),
        rooms::item_room(&props, first + 3),
        rooms::last_room_with_a_way_to(first + 4),
        rooms::end_room(),
    ];
    let doors = [(5, 10), (8, 10), (11, 10)];
    let start = zones.area(START_ZONE);
    for (door, room) in doors.into_iter().zip(first..) {
        start.hotspot(hotspot_kind::DOOR_IN, door, Some(room));
    }
    zones.areas.extend(rooms);
}
