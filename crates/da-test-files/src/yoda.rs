//! A made-up game with the structure of Yoda Stories. Each of the three planets has enough
//! zones of each kind for the world generator.
//!
//! `YODESK.EXE` has some numbers in its code (see `da_engine::rules` and `da_engine::yoda`):
//! the tiles in [`tiles`] without a group, the goal puzzles, the sounds, and the zones of
//! Dagobah. It loads the zones of one planet, and of the other zones only 0, 76, 77, 93 to
//! 96, 266, 267, 271, 471, 535 and 642 (0x421B40): all zones without a planet are here.

use std::collections::BTreeMap;

use da_formats::character::Character;
use da_formats::language::TextLanguage;
use da_formats::opcode::{conditions, instructions};
use da_formats::puzzle::Puzzle;
use da_formats::tile::{Tile, flags};
use da_formats::yoda::NameForm;
use da_formats::zone_extras::hotspot_kind;
use da_formats::{GameData, GameKind};

use crate::art::{self, color};
use crate::puzzles::{FOR_A_LOCK, FOR_A_PERSON, FOR_THE_LAST_GATE, GOAL, puzzle};
use crate::rooms::{self, Props, block, hero_says, number_is, place, stands_on, when};
use crate::tiles::item_class;
use crate::zones::{
    Area, CHARACTER_PLACE, ITEM_OF_THE_CELL, ITEM_PLACE, MIDDLE, OBJECT_LAYER, SPECIAL_ITEM_PLACE,
    Zones, argument, command, give_item, index, kinds, middle, once,
};
use crate::{cast, program, write};

/// The tile numbers.
pub mod tiles {
    use std::ops::Range;

    pub use crate::tiles::*;

    pub const COUNT: u16 = 2126;

    pub const ENEMIES: Range<u16> = 600..696;
    pub const PEOPLE: Range<u16> = 200..260;
    /// The items that the puzzles need and give.
    pub const QUEST_ITEMS: Range<u16> = 1204..1268;
    pub const GOAL_ITEMS: Range<u16> = 1300..1330;

    pub const SABER: u16 = 18;
    pub const SECOND_SABER: u16 = 510;
    pub const FORCE: u16 = 511;
    pub const BLASTER: u16 = 512;
    pub const RIFLE: u16 = 513;
    pub const DETONATOR: u16 = 514;
    pub const LOCATOR: u16 = 421;
    pub const SPECIAL_ITEM: u16 = 459;
    pub const HEALING: [u16; 8] = [480, 482, 505, 506, 507, 1196, 1197, 1198];
    pub const YODA: u16 = 780;
    pub const HINT_ITEM: u16 = 794;
    pub const HARMFUL: u16 = 1038;
    pub const EXTRA_LIFE: u16 = 1432;
}

/// The zones that the program has in its code.
mod fixed {
    pub const TITLE: u16 = 0;
    pub const END_SCREENS: [u16; 2] = [76, 77];
    pub const DAGOBAH: [u16; 4] = [93, 94, 95, 96];
    pub const YODA_ROOM: u16 = 535;
    /// Rooms on Dagobah.
    pub const TILES: u16 = 266;
    pub const CHARACTERS: u16 = 267;
    pub const ITEMS: u16 = 271;
    pub const LAST: u16 = 471;
    pub const NUMBERS: u16 = 642;
}

/// The planet number of the zones that belong to no planet.
const NO_PLANET: u16 = 5;
/// The goal puzzles of each planet (0x419B20).
const GOALS: [[u16; 5]; 3] = [
    [85, 115, 185, 199, 201],
    [103, 108, 135, 189, 197],
    [131, 132, 133, 134, 198],
];

const SHIP_ON_DAGOBAH: u32 = 14;
const SHIP_ON_PLANET: u32 = 15;
const SHIP: (u16, u16) = (6, 10);

/// The movements of the enemies, in the order of their character numbers.
const MOVEMENTS: [u16; 11] = [1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12];
const WAY_POINTS: u16 = 10;
const FIRST_ENEMY: u16 = 8;
const ENEMY_BLASTER: u16 = 7;
/// An enemy that no weapon can hurt.
const HARD_ENEMY: u16 = FIRST_ENEMY + 11;
/// The health of [`HARD_ENEMY`]: the program compares signed numbers.
const NO_DAMAGE: u16 = u16::MAX;

/// The game as the reader gives it.
#[must_use]
pub fn game() -> GameData {
    let mut game = GameData {
        kind: GameKind::Yoda,
        language: Some(TextLanguage::English),
        palette: art::palette(),
        startup_image: art::startup_image(),
        tiles: (0..tiles::COUNT).map(tile).collect(),
        tile_names: (0..tiles::COUNT)
            .filter_map(|number| Some((number, item_name(number)?)))
            .collect(),
        name_forms: tiles::QUEST_ITEMS
            .filter_map(|item| Some((item, name_form(item)?)))
            .collect(),
        zone_names: BTreeMap::new(),
        action_names: BTreeMap::new(),
        actions: BTreeMap::new(),
        hotspots: BTreeMap::new(),
        zone_extras: Vec::new(),
        zones: Vec::new(),
        characters: characters(),
        sounds: (0..64)
            .map(|number| format!("test{number:02}.wav"))
            .collect(),
        puzzle_names: Vec::new(),
        puzzles: puzzles(),
        strings: strings(),
        dialogs: BTreeMap::new(),
        icons: BTreeMap::new(),
        bitmaps: BTreeMap::new(),
        bananas_text: None,
    };
    made_up_zones().fill(&mut game);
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
    const ENGLISH: u16 = 0x409;
    program::yoda(&game(), ENGLISH)
}

fn item_name(number: u16) -> Option<String> {
    let name = match number {
        tiles::SABER => "Test Saber",
        tiles::SECOND_SABER => "Second Test Saber",
        tiles::FORCE => "Test Force",
        tiles::BLASTER => "Test Blaster",
        tiles::RIFLE => "Test Rifle",
        tiles::DETONATOR => "Test Detonator",
        tiles::LOCATOR => "Test Locator",
        tiles::SPECIAL_ITEM => "Special Item",
        tiles::HINT_ITEM => "Test Helper",
        tiles::HARMFUL => "Test Poison",
        tiles::EXTRA_LIFE => "Test Spirit",
        _ if tiles::HEALING.contains(&number) => return Some(format!("Medicine {number}")),
        _ if tiles::QUEST_ITEMS.contains(&number) => return Some(format!("Item {number}")),
        _ if tiles::GOAL_ITEMS.contains(&number) => return Some(format!("Goal {number}")),
        _ => return None,
    };
    Some(name.to_owned())
}

const fn name_form(item: u16) -> Option<NameForm> {
    match item % 3 {
        1 => Some(NameForm::Feminine),
        2 => Some(NameForm::NeuterOrPlural),
        _ => None,
    }
}

fn tile(number: u16) -> Tile {
    use tiles::{
        BLASTER, DETONATOR, ENEMIES, EXTRA_LIFE, FORCE, GOAL_ITEMS, HARMFUL, HEALING, HINT_ITEM,
        ITEM, LOCATOR, PEOPLE, PERSON, QUEST_ITEMS, RIFLE, SABER, SECOND_SABER, SPECIAL_ITEM,
        UNUSED, YODA,
    };
    /// The class of the items that the map calls valuable.
    const VALUABLE: u32 = 0x8_0000;
    const WEAPON: u32 = flags::TRANSPARENT | flags::WEAPON;
    let blue = color(2, 3, 5);
    let look = tiles::shared(number).unwrap_or_else(|| match number {
        SABER | SECOND_SABER => (WEAPON | flags::FRIEND, blue, 6),
        FORCE => (WEAPON | VALUABLE, blue, 6),
        BLASTER => (WEAPON | flags::STOPS_CHARACTERS, blue, 6),
        RIFLE | DETONATOR => (WEAPON | flags::ENEMY, blue, 6),
        LOCATOR => (ITEM | flags::MAP, color(5, 5, 2), 6),
        SPECIAL_ITEM | EXTRA_LIFE => (ITEM | VALUABLE, color(5, 5, 5), 6),
        HARMFUL => (ITEM | flags::HARMFUL, color(5, 0, 0), 6),
        YODA | HINT_ITEM => (PERSON | flags::FRIEND, color(1, 5, 1), 4),
        _ if HEALING.contains(&number) => (ITEM | flags::HEALING, color(1, 5, 1), 6),
        _ if ENEMIES.contains(&number) => (PERSON | flags::ENEMY, color(5, 0, 1), 4),
        _ if PEOPLE.contains(&number) => (PERSON | flags::FRIEND, color(4, 0, 4), 4),
        _ if QUEST_ITEMS.contains(&number) => (ITEM | item_class(number).1, color(0, 4, 4), 6),
        _ if GOAL_ITEMS.contains(&number) => (ITEM | item_class(number).1, color(5, 4, 0), 6),
        _ => UNUSED,
    });
    tiles::tile(number, look)
}

fn characters() -> BTreeMap<u16, Character> {
    let weapons = [
        cast::weapon("Saber", tiles::SABER, false, [9, 2]),
        cast::weapon("Saber2", tiles::SECOND_SABER, false, [9, 3]),
        cast::weapon("Force", tiles::FORCE, true, [10, 99]),
        cast::weapon("Blaster", tiles::BLASTER, true, [7, 4]),
        cast::weapon("Rifle", tiles::RIFLE, true, [8, 6]),
        cast::weapon("Bomb", tiles::DETONATOR, false, [11, 8]),
        cast::weapon("Enemy", tiles::RIFLE, true, [36, 5]),
    ];
    let enemies = (0..).zip(MOVEMENTS).map(|(at, movement)| {
        let mut enemy = cast::enemy(
            &format!("Movement{movement}"),
            movement,
            tiles::ENEMIES.start + at * 8,
            [2 + at, 3 + at],
        );
        enemy.reference = at.is_multiple_of(3).then_some(ENEMY_BLASTER);
        enemy
    });
    let hard = cast::enemy("Hard", 7, tiles::ENEMIES.end - 8, [NO_DAMAGE, 1]);
    (0..)
        .zip(
            std::iter::once(cast::hero())
                .chain(weapons)
                .chain(enemies)
                .chain([hard]),
        )
        .collect()
}

/// The goals in the order of their planets, each with its two items.
fn goals() -> impl Iterator<Item = (u16, [u16; 2])> {
    let items = tiles::GOAL_ITEMS.step_by(2).map(|item| [item, item + 1]);
    GOALS.into_iter().flatten().zip(items)
}

/// Each quest item has a puzzle of each kind that a gate can ask for. The goals have the
/// numbers of the program.
fn puzzles() -> BTreeMap<u16, Puzzle> {
    let mut puzzles: BTreeMap<_, _> = goals()
        .map(|(number, [item, second_item])| {
            let mut goal = puzzle(GOAL, item);
            goal.second_item = Some(second_item);
            (number, goal)
        })
        .collect();
    let free: Vec<_> = (0..)
        .filter(|number| !puzzles.contains_key(number))
        .take(192)
        .collect();
    let gates = [FOR_A_PERSON, FOR_A_LOCK, FOR_THE_LAST_GATE]
        .into_iter()
        .flat_map(|kind| tiles::QUEST_ITEMS.map(move |item| puzzle(kind, item)));
    for (number, mut gate) in free.into_iter().zip(gates) {
        if gate.kind == FOR_A_PERSON {
            "I need un ¢. Then you can have el ¥.".clone_into(&mut gate.request);
        }
        puzzles.insert(number, gate);
    }
    puzzles
}

fn strings() -> BTreeMap<u16, String> {
    let texts = [
        (0xE005, "The test game makes the world of the game..."),
        (0xE00B, "You did the test and the game is over!"),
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
    ];
    let hints = (0xE020..=0xE038).map(|number| (number, format!("This is hint {number:X}.")));
    let texts = texts.map(|(number, text)| (number, text.to_owned()));
    texts.into_iter().chain(hints).collect()
}

const FIELDS: usize = 48;
const LINES: usize = 3;
const TUNNELS: usize = 5;
const PERSON_GATES: usize = 26;
const LOCK_GATES: usize = 26;
const FINDS: usize = 40;

fn made_up_zones() -> Zones {
    let mut fixed = dagobah();
    let mut title = Area::room("Title".to_owned(), kinds::TITLE);
    title_scripts(&mut title);
    fixed.insert(fixed::TITLE, title);
    fixed.extend(fixed::END_SCREENS.into_iter().zip(rooms::end_screens()));
    for area in fixed.values_mut() {
        area.extras.planet = NO_PLANET;
    }
    let mut zones = Zones::new(fixed);
    let mut starts = Vec::new();
    for planet in 1..=3 {
        let first = usize::from(zones.next_number());
        starts.push(start(&mut zones));
        planet_zones(&mut zones, planet);
        for area in &mut zones.areas[first..] {
            if area.extras.planet == 0 {
                area.extras.planet = planet;
            }
        }
    }
    while zones.next_number() <= fixed::NUMBERS {
        let mut empty = Area::room("Empty".to_owned(), kinds::ROOM);
        empty.extras.planet = NO_PLANET;
        zones.add(empty);
    }
    ships(zones.area(fixed::DAGOBAH[0]), &starts);
    zones
}

/// The pictures at the start, and the way to Dagobah.
fn title_scripts(title: &mut Area) {
    title.script(
        "Title",
        vec![when(conditions::ZONE_ENTERED)],
        vec![
            command(instructions::PLAY_SOUND, &[40]),
            place(2, 2, OBJECT_LAYER, tiles::OPEN_LOCK),
            command(instructions::REDRAW_AREA, &[2, 2, 3, 3]),
            command(instructions::UPDATE_SCREEN, &[]),
            command(instructions::WAIT, &[2]),
            command(
                instructions::CHANGE_ZONE,
                &[argument(fixed::DAGOBAH[0]), 6, 12],
            ),
        ],
    );
}

/// The four fields of Dagobah, Yoda's room, and the rooms with the script commands.
fn dagobah() -> BTreeMap<u16, Area> {
    let props = Props {
        game: GameKind::Yoda,
        enemies: [FIRST_ENEMY, FIRST_ENEMY + 2],
        items: [tiles::HEALING[0], tiles::HEALING[1], tiles::HEALING[2]],
        goals: goals().map(|(_, [item, _])| item).collect(),
    };
    let field = |name: &str, kind, yoda, doors: &[((u16, u16), u16)]| {
        let mut area = Area::field(name.to_owned(), kind);
        area.hotspot(CHARACTER_PLACE, yoda, None);
        area.extras.zax3_npcs = vec![tiles::YODA];
        for &(place, room) in doors {
            area.hotspot(hotspot_kind::DOOR_IN, place, Some(room));
        }
        area
    };
    let [first, north_west, north_east, south_east] = fixed::DAGOBAH;
    let mut yoda_room = rooms::room("YodaRoom");
    for place in [(3, 3), (3, 2)] {
        yoda_room.hotspot(CHARACTER_PLACE, place, None);
    }
    yoda_room.extras.zax3_npcs = vec![tiles::YODA];
    BTreeMap::from([
        (first, field("Ship", kinds::TUNNEL_IN, (13, 4), &[])),
        (
            north_west,
            field(
                "NorthWest",
                kinds::FIELD,
                (7, 3),
                &[((5, 10), fixed::TILES), ((12, 10), fixed::CHARACTERS)],
            ),
        ),
        (
            north_east,
            field(
                "NorthEast",
                kinds::FIELD,
                (12, 8),
                &[((14, 5), fixed::YODA_ROOM), ((5, 10), fixed::ITEMS)],
            ),
        ),
        (
            south_east,
            field(
                "SouthEast",
                kinds::FIELD,
                (10, 6),
                &[((5, 10), fixed::NUMBERS)],
            ),
        ),
        (fixed::YODA_ROOM, yoda_room),
        (fixed::TILES, rooms::tile_room(&props)),
        (fixed::CHARACTERS, rooms::character_room(&props)),
        (fixed::ITEMS, rooms::item_room(&props, fixed::LAST)),
        (fixed::LAST, rooms::last_room(argument(props.items[2]))),
        (fixed::NUMBERS, number_room()),
    ])
}

/// The ships to the three planets, of which the goal enables one, and the first items.
fn ships(area: &mut Area, starts: &[u16]) {
    let first_ship = index(area.hotspots.len());
    for &start in starts {
        area.hotspot(SHIP_ON_DAGOBAH, SHIP, Some(start));
    }
    let disable = |ship| {
        command(
            instructions::DISABLE_HOTSPOT,
            &[argument(first_ship + ship)],
        )
    };
    let set_up = || when(conditions::ZONE_SET_UP);
    area.script(
        "NoShip",
        vec![set_up()],
        vec![
            disable(0),
            disable(1),
            disable(2),
            command(instructions::ADD_ITEM, &[argument(tiles::SABER)]),
        ],
    );
    for (at, (_, [item, _])) in goals().enumerate() {
        let ship = argument(first_ship + index(at / GOALS[0].len()));
        area.script(
            "Ship",
            vec![
                set_up(),
                number_is(conditions::MISSION_ITEM_IS, argument(item)),
            ],
            vec![command(instructions::ENABLE_HOTSPOT, &[ship])],
        );
    }
    area.script(
        "SecondSaber",
        vec![set_up(), number_is(conditions::GAMES_WON_ABOVE, 5)],
        vec![
            command(instructions::REMOVE_ITEM, &[argument(tiles::SABER)]),
            command(instructions::ADD_ITEM, &[argument(tiles::SECOND_SABER)]),
        ],
    );
    leave_the_ship(area, SHIP);
}

/// The hero goes away from the ship after the flight. Else the ship takes it back.
fn leave_the_ship(area: &mut Area, (x, y): (u16, u16)) {
    let (x, y) = (argument(x), argument(y));
    area.script(
        "LeaveShip",
        vec![
            when(conditions::AFTER_ZONE_CHANGE),
            command(conditions::HERO_IS_AT, &[x, y]),
        ],
        vec![command(instructions::MOVE_HERO, &[x, y + 3])],
    );
}

/// The zone where the ship lands.
fn start(zones: &mut Zones) -> u16 {
    let mut area = Area::field("Start".to_owned(), kinds::START);
    area.hotspot(SHIP_ON_PLANET, SHIP, Some(fixed::DAGOBAH[0]));
    leave_the_ship(&mut area, SHIP);
    zones.add(area)
}

fn planet_zones(zones: &mut Zones, planet: u16) {
    use tiles::QUEST_ITEMS;
    for number in 0..FIELDS {
        plain_field(zones, number);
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
    for number in 0..GOALS[0].len() {
        last_gate(zones, planet, number);
    }
    for (number, person) in (0..PERSON_GATES).zip(tiles::PEOPLE) {
        let mut area = Area::field(format!("Person{person}"), kinds::PERSON_GATE);
        area.extras.zax2_items = QUEST_ITEMS.collect();
        if number.is_multiple_of(2) {
            area.person(person, QUEST_ITEMS, vec![give_item()]);
        } else {
            area.person_without_a_script(person, QUEST_ITEMS);
        }
        zones.add(area);
    }
    for number in 0..LOCK_GATES {
        let mut area = Area::field(format!("Lock{number}"), kinds::LOCK_GATE);
        area.extras.zax2_items = QUEST_ITEMS.collect();
        if number.is_multiple_of(2) {
            area.lock(QUEST_ITEMS, vec![give_item()]);
            area.put((10, 8), tiles::LOCK);
            area.hotspot(ITEM_PLACE, (10, 8), None);
            lock_texts(&mut area);
        } else {
            area.lock_without_a_script(QUEST_ITEMS);
            area.hotspot(ITEM_PLACE, MIDDLE, None);
        }
        zones.add(area);
    }
    for number in 0..FINDS {
        find(zones, number);
    }
}

/// What the hero says about his items, about a wrong item, and about the open lock.
///
/// In a zone that needs two items, the original never ends the check of the scripts after
/// "has any required item": the condition writes to the number of the script (0x4240AE).
fn lock_texts(area: &mut Area) {
    let (x, y) = middle();
    area.script(
        "Tell",
        vec![
            when(conditions::ZONE_ENTERED),
            when(conditions::HAS_ANY_REQUIRED_ITEM),
        ],
        vec![hero_says("I have an item for this place."), once()],
    );
    let used = [x, y, OBJECT_LAYER, argument(tiles::LOCK), ITEM_OF_THE_CELL];
    area.script(
        "WrongItem",
        vec![command(conditions::USE_WRONG_ITEM_ON, &used)],
        vec![hero_says("This is not the correct item.")],
    );
    area.script(
        "Open",
        vec![
            command(conditions::BUMP_INTO, &[x, y, argument(tiles::OPEN_LOCK)]),
            when(conditions::PUZZLE_SOLVED),
        ],
        vec![hero_says("The lock is open."), once()],
    );
}

/// A zone without a puzzle: empty, with enemies, with a door, or with an arrival point.
fn plain_field(zones: &mut Zones, number: usize) {
    let mut area = Area::field(format!("Field{number}"), kinds::FIELD);
    match number % 8 {
        0 | 4 => {}
        1 | 3 | 5 => enemies(&mut area, index(number / 2)),
        7 => area.hotspot(hotspot_kind::TELEPORTER, (9, 13), None),
        _ => {
            let mut room = Area::room(format!("FieldRoom{number}"), kinds::ROOM);
            left_item(&mut room, number / 4);
            zones.add_with_room(area, room);
            return;
        }
    }
    zones.add(area);
}

fn enemies(area: &mut Area, number: u16) {
    let kinds = HARD_ENEMY + 1 - FIRST_ENEMY;
    for (at, place) in [(number, (5, 12)), (number * 5 + 3, (13, 6))] {
        let character = FIRST_ENEMY + at % kinds;
        area.enemy(character, place);
        let placed = area.extras.characters.last_mut().expect("the new enemy");
        placed.item_plus_one = -1;
        if at.is_multiple_of(2) {
            placed.item_plus_one = argument(tiles::HEALING[usize::from(at) % 8] + 1);
            placed.drops_item = 1;
        }
        if cast_movement(character) == Some(WAY_POINTS) {
            placed.way_points = [(5, 12), (10, 12), (10, 6), (5, 6)].map(Some);
        }
    }
}

fn cast_movement(character: u16) -> Option<u16> {
    let at = usize::from(character.checked_sub(FIRST_ENEMY)?);
    MOVEMENTS.get(at).copied()
}

/// An item that lies in a room, the same one in each world.
fn left_item(room: &mut Area, number: usize) {
    const LEFT_ITEM: u32 = 6;
    const ITEMS: [u16; 7] = [
        tiles::BLASTER,
        tiles::HINT_ITEM,
        tiles::RIFLE,
        tiles::DETONATOR,
        tiles::HARMFUL,
        tiles::EXTRA_LIFE,
        tiles::HEALING[7],
    ];
    match ITEMS.get(number % (ITEMS.len() + 1)) {
        Some(&item) => room.hotspot(LEFT_ITEM, (3, 3), Some(item)),
        None => room.hotspot(SPECIAL_ITEM_PLACE, (3, 3), None),
    }
}

/// The goal zone: two locks that need the last items of the two chains open the door to the
/// room with the items of the goal. The two items can go to the same place, and then only
/// the second one is there (0x4179C0).
fn last_gate(zones: &mut Zones, planet: u16, number: usize) {
    const ITEMS_FOR_EACH: u16 = 6;
    const LOCKS: [(u16, u16); 2] = [(6, 8), (10, 8)];
    const DOOR: i16 = 0;
    let first = tiles::QUEST_ITEMS.start + index(number) * ITEMS_FOR_EACH * 2;
    let needs = [first, first + ITEMS_FOR_EACH].map(|item| item..item + ITEMS_FOR_EACH);
    let mut area = Area::field(format!("LastGate{number}"), kinds::LAST_GATE);
    area.script(
        "Closed",
        vec![when(conditions::ZONE_SET_UP)],
        vec![command(instructions::DISABLE_HOTSPOT, &[DOOR])],
    );
    for ((x, y), items) in LOCKS.into_iter().zip(needs.clone()) {
        block(&mut area, (x, y));
        let (x, y) = (argument(x), argument(y));
        for item in items {
            let used = [x, y, OBJECT_LAYER, argument(tiles::LOCK), argument(item)];
            area.script(
                "UseItem",
                vec![
                    command(conditions::USE_ITEM_ON, &used),
                    number_is(conditions::REQUIRED_ITEM_IS, argument(item)),
                ],
                vec![
                    command(instructions::REMOVE_ITEM, &[argument(item)]),
                    place(x, y, OBJECT_LAYER, tiles::OPEN_LOCK),
                    command(instructions::REDRAW_CELL, &[x, y]),
                    command(instructions::ADD_TO_COUNTER, &[1]),
                ],
            );
        }
    }
    area.script(
        "Open",
        vec![number_is(conditions::COUNTER_IS, 2)],
        vec![
            command(instructions::ENABLE_HOTSPOT, &[DOOR]),
            command(instructions::ADD_TO_COUNTER, &[1]),
            hero_says("The door is open."),
        ],
    );
    let [first, second] = needs;
    area.extras.zaux_items = first.collect();
    area.extras.goal_items = second.collect();

    let mut room = Area::room(format!("LastRoom{number}"), kinds::ROOM);
    for place in [(3, 4), (5, 4)] {
        room.hotspot(ITEM_PLACE, place, None);
    }
    let win = block(&mut room, (4, 2));
    let goals = goals().skip(usize::from(planet - 1) * GOALS[0].len());
    for (_, items) in goals.take(GOALS[0].len()) {
        room.extras.zax2_items.extend(items);
        room.script(
            "Win",
            vec![
                win.clone(),
                number_is(conditions::HAS_ITEM, argument(items[1])),
            ],
            vec![command(instructions::WIN_GAME, &[])],
        );
    }
    zones.add_with_room(area, room);
}

/// A zone where the player finds an item: in the field, in a room, or on a dead enemy.
fn find(zones: &mut Zones, number: usize) {
    const OTHER_FIND: u16 = 18;
    let items = tiles::QUEST_ITEMS.chain([tiles::FORCE, tiles::LOCATOR]);
    let kind = if number.is_multiple_of(10) {
        OTHER_FIND
    } else {
        kinds::FIND
    };
    let mut area = Area::field(format!("Find{number}"), kind);
    match number % 4 {
        0 | 2 => area.finds(8, items),
        1 => {
            let mut room = Area::room(format!("FindRoom{number}"), kinds::ROOM);
            room.finds(3, items);
            zones.add_with_room(area, room);
            return;
        }
        _ => {
            area.finds(8, items);
            guard_the_item(&mut area);
        }
    }
    zones.add(area);
}

/// The first place of the zone gets no item, and the enemy leaves that item when it dies.
fn guard_the_item(area: &mut Area) {
    area.enemy(FIRST_ENEMY + 5, (9, 5));
    let guard = area.extras.characters.last_mut().expect("the guard");
    guard.drops_item = 1;
    let holds = [2, 8];
    area.script(
        "Guard",
        vec![
            when(conditions::ZONE_SET_UP),
            command(conditions::HOTSPOT_HOLDS_ITEM, &holds),
        ],
        vec![
            command(instructions::DISABLE_HOTSPOT, &[0]),
            command(instructions::REMOVE_TILE, &[2, 8, OBJECT_LAYER]),
        ],
    );
}

/// The script commands that only this game has: numbers, the hero, and the world cell.
fn number_room() -> Area {
    let mut area = rooms::room("Numbers");
    let counts = block(&mut area, (2, 2));
    let rolls = block(&mut area, (4, 2));
    let tells = block(&mut area, (6, 2));
    let sector = |condition, number| number_is(condition, number);
    area.script(
        "FirstVisit",
        vec![when(conditions::ZONE_SET_UP), when(conditions::ALWAYS)],
        vec![
            command(instructions::SET_SECTOR_COUNTER, &[4]),
            command(instructions::ADD_ITEM, &[argument(tiles::HEALING[3])]),
        ],
    );
    area.script(
        "Count",
        vec![counts.clone(), sector(conditions::SECTOR_COUNTER_ABOVE, 1)],
        vec![command(instructions::ADD_TO_SECTOR_COUNTER, &[-1])],
    );
    area.script(
        "CountIsLow",
        vec![counts.clone(), sector(conditions::SECTOR_COUNTER_BELOW, 3)],
        vec![hero_says("The sector counter is below 3.")],
    );
    area.script(
        "CountIsTwo",
        vec![
            counts.clone(),
            sector(conditions::SECTOR_COUNTER_IS, 2),
            number_is(conditions::COUNTER_IS_NOT, 7),
        ],
        vec![
            command(instructions::SET_COUNTER, &[7]),
            hero_says("The sector counter is 2."),
        ],
    );
    area.script(
        "CountIsNotOne",
        vec![counts, sector(conditions::SECTOR_COUNTER_IS_NOT, 1)],
        vec![place(1, 3, rooms::FLOOR_LAYER, tiles::GRASS)],
    );
    area.script(
        "SetRandom",
        vec![rolls.clone(), number_is(conditions::RANDOM_IS_NOT, 9)],
        vec![
            command(instructions::SET_RANDOM, &[9]),
            command(instructions::ADD_HEALTH, &[-20]),
        ],
    );
    area.script(
        "Healthy",
        vec![rolls, number_is(conditions::HEALTH_ABOVE, 250)],
        vec![hero_says("I am well."), once()],
    );
    area.script(
        "FirstGame",
        vec![
            tells.clone(),
            number_is(conditions::GAMES_WON_IS, 0),
            number_is(conditions::GIVEN_ITEM_IS, -1),
        ],
        vec![hero_says("This is my first game."), once()],
    );
    let used = [6, 2, OBJECT_LAYER, argument(tiles::LOCK)];
    area.script(
        "WrongItem",
        vec![command(
            conditions::USE_WRONG_ITEM_ON,
            &[used[0], used[1], used[2], used[3], argument(tiles::HARMFUL)],
        )],
        vec![hero_says("This is not a poison.")],
    );
    area.script(
        "Corner",
        vec![stands_on(1, 1), command(conditions::HERO_IS_AT, &[1, 1])],
        vec![place(1, 1, rooms::FLOOR_LAYER, tiles::GRASS)],
    );
    area
}
