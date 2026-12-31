//! A made-up game with the structure of Indiana Jones. It has enough zones of each kind for
//! the world generator, also when the zones of the last world cannot be used again.
//!
//! `DESKADV.EXE` has some numbers in its code (see `da_engine::rules`): the tiles in
//! [`tiles`] without a group, puzzle 134, and the sounds. The game must have them too. The
//! program has room for 18 sounds: with more, it writes over its other data (`seg3:0xB570`)
//! and stops with a fault. The character numbers must have no gap: it uses them as places in
//! its list (`seg3:0xB45A`).

mod workshop;

use std::collections::BTreeMap;

use da_formats::action::{Action, Command};
use da_formats::character::{Character, CharacterKind, FRAME_COUNT, ITEM_FRAME};
use da_formats::opcode::{conditions, instructions};
use da_formats::puzzle::Puzzle;
use da_formats::tile::{Tile, flags};
use da_formats::zone::{Cell, Zone};
use da_formats::zone_extras::{CharacterPlacement, Hotspot, ZoneExtras, hotspot_kind};
use da_formats::{GameData, GameKind};

use crate::art::{self, color};
use crate::{program, write};

/// The tile numbers.
pub mod tiles {
    use std::ops::Range;

    pub const COUNT: u16 = 1144;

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

/// The zone kinds that the generator and the engine look for.
pub mod zone_kinds {
    pub const FIELD: u16 = 1;
    /// A zone at the start of a line of cells, for each direction.
    pub const LINES: [u16; 4] = [2, 3, 4, 5];
    pub const TUNNEL_IN: u16 = 6;
    pub const TUNNEL_OUT: u16 = 7;
    pub const ROOM: u16 = 8;
    pub const LAST_GATE: u16 = 10;
    pub const START: u16 = 11;
    pub const WON: u16 = 13;
    pub const LOST: u16 = 14;
    pub const LOCK_GATE: u16 = 15;
    pub const PERSON_GATE: u16 = 16;
    pub const FIND: u16 = 17;
}

/// The puzzle kinds.
const FOR_A_PERSON: u32 = 0;
const FOR_A_LOCK: u32 = 1;
const FOR_THE_LAST_GATE: u32 = 2;
const GOAL: u32 = 3;

/// The hotspot kinds that only the generator uses.
const CHARACTER_PLACE: u32 = 1;
const ITEM_PLACE: u32 = 0;
const WEAPON_PLACE: u32 = 2;
const MAP_PLACE: u32 = 5;
const NEED_PLACE: u32 = 12;
const SPECIAL_ITEM_PLACE: u32 = 11;
/// The kinds that start disabled.
const PLACES_OF_ITEMS: [u32; 4] = [ITEM_PLACE, CHARACTER_PLACE, WEAPON_PLACE, MAP_PLACE];

const FIELD_SIDE: u16 = 18;
const ROOM_SIDE: u16 = 9;
const OBJECT_LAYER: i16 = 1;
/// The cell of the lock or of the person of a zone.
const MIDDLE: (u16, u16) = (8, 8);
/// The item of a script command that takes the item from the world cell.
const ITEM_OF_THE_CELL: i16 = -1;

/// The program always starts in this zone (`seg5:0x0F4A`).
pub const START_ZONE: u16 = 120;

const HERO: u16 = 0;
const ENEMIES: [u16; 2] = [6, 7];

/// The game as the reader gives it.
#[must_use]
pub fn game() -> GameData {
    let zones = Zones::made_up();
    GameData {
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
        actions: zones.collect(|zone| {
            let actions = || zone.scripts.iter().map(|script| script.action.clone());
            (!zone.scripts.is_empty()).then(|| actions().collect())
        }),
        hotspots: zones.collect(|zone| (!zone.hotspots.is_empty()).then(|| zone.hotspots.clone())),
        zone_extras: zones.0.iter().map(|zone| zone.extras.clone()).collect(),
        zones: zones.0.iter().map(|zone| zone.map.clone()).collect(),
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
    }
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

fn index(value: usize) -> u16 {
    u16::try_from(value).expect("a number of 16 bits")
}

const fn argument(value: u16) -> i16 {
    assert!(value <= i16::MAX.unsigned_abs(), "a script argument");
    value.cast_signed()
}

/// The item classes, each with its bit in the tile flags.
const ITEM_CLASSES: [(u32, u32); 4] = [(0, 0x1_0000), (1, 0x2_0000), (2, 0x4_0000), (4, 0x8_0000)];

fn item_class(item: u16) -> (u32, u32) {
    ITEM_CLASSES[usize::from(item) % ITEM_CLASSES.len()]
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
        BANANAS, BOW, DESK, ENEMIES, GOAL_ITEMS, GRASS, HERO, LOCK, MACHETE, MAP, MARCUS, MEDICINE,
        MINT, OPEN_LOCK, PEOPLE, PISTOL, QUEST_ITEMS, ROCK, ROOF, ROOM_FLOOR, SHOT, SPEAR, SWING,
        TEQUILA, TREE, WALL, WHIP,
    };
    const ITEM: u32 = flags::TRANSPARENT | flags::ITEM;
    const PERSON: u32 = flags::TRANSPARENT | flags::CHARACTER;
    let (flags, fill, margin) = match number {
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
        MAP => (ITEM | flags::MAP, color(5, 5, 2), 6),
        MACHETE | PISTOL => (ITEM | flags::WEAPON, color(2, 3, 5), 6),
        WHIP => (ITEM | flags::WEAPON | flags::FRIEND, color(2, 3, 5), 6),
        SPEAR | BOW => (ITEM | flags::WEAPON | flags::ENEMY, color(2, 3, 5), 6),
        MINT | MEDICINE | BANANAS => (ITEM | flags::HEALING, color(1, 5, 1), 6),
        TEQUILA => (ITEM | flags::HARMFUL, color(5, 0, 0), 6),
        MARCUS | DESK => (PERSON | flags::FRIEND, color(4, 0, 4), 4),
        _ if HERO.contains(&number) || SWING.contains(&number) => {
            (PERSON | flags::STOPS_CHARACTERS, color(0, 1, 5), 4)
        }
        _ if SHOT.contains(&number) => (flags::TRANSPARENT | flags::WEAPON, color(5, 3, 0), 10),
        _ if ENEMIES.iter().any(|frames| frames.contains(&number)) => {
            (PERSON | flags::ENEMY, color(5, 0, 1), 4)
        }
        _ if PEOPLE.contains(&number) => (PERSON | flags::FRIEND, color(4, 0, 4), 4),
        _ if QUEST_ITEMS.contains(&number) => (ITEM | item_class(number).1, color(0, 4, 4), 6),
        _ if GOAL_ITEMS.contains(&number) => (ITEM | item_class(number).1, color(5, 4, 0), 6),
        _ => (flags::TRANSPARENT, color(1, 1, 1), 2),
    };
    Tile {
        flags,
        pixels: art::tile(number, fill, margin),
    }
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
    /// Rows of 8 columns. The standing and walking frames of a character, and the frames of
    /// the hero with a weapon.
    fn rows(rows: [Option<u16>; 3]) -> [Option<u16>; FRAME_COUNT] {
        std::array::from_fn(|at| rows[at / 8].map(|first| first + index(at % 8)))
    }
    let weapon = |name: &str, item: u16, has_shot: bool, [sound, damage]: [u16; 2]| {
        let swing = tiles::SWING.start;
        let mut frames = rows([None, Some(swing), Some(swing)]);
        if has_shot {
            for (column, shot) in [0, 1, 3, 6].into_iter().zip(tiles::SHOT) {
                frames[column] = Some(shot);
            }
        }
        frames[ITEM_FRAME] = Some(item);
        Character {
            name: format!("{name}Weapon"),
            kind: CharacterKind::Weapon,
            movement: 0,
            frames,
            reference: Some(sound),
            health: 0,
            damage,
        }
    };
    let enemy = |name: &str, movement: u16, frames: u16, [health, damage]: [u16; 2]| Character {
        name: name.to_owned(),
        kind: CharacterKind::Enemy,
        movement,
        frames: rows([Some(frames), None, None]),
        reference: None,
        health,
        damage,
    };
    let hero = tiles::HERO.start;
    BTreeMap::from([
        (
            HERO,
            Character {
                name: "HERO".to_owned(),
                kind: CharacterKind::Hero,
                movement: 0,
                frames: rows([Some(hero); 3]),
                reference: None,
                health: 0,
                damage: 1,
            },
        ),
        (1, weapon("Whip", tiles::WHIP, false, [9, 2])),
        (2, weapon("Pistol", tiles::PISTOL, true, [10, 5])),
        (3, weapon("Machete", tiles::MACHETE, false, [11, 7])),
        (4, weapon("Spear", tiles::SPEAR, true, [12, 4])),
        (5, weapon("Bow", tiles::BOW, true, [13, 4])),
        (
            ENEMIES[0],
            enemy("Snake", 1, tiles::ENEMIES[0].start, [4, 5]),
        ),
        (
            ENEMIES[1],
            enemy("Guard", 3, tiles::ENEMIES[1].start, [8, 10]),
        ),
    ])
}

/// Each quest item has a puzzle of each kind that a gate can ask for, and each goal item has
/// a goal.
fn puzzles() -> BTreeMap<u16, Puzzle> {
    let gate = |kind| tiles::QUEST_ITEMS.map(move |item| (kind, item));
    let all = [FOR_A_PERSON, FOR_A_LOCK]
        .into_iter()
        .flat_map(gate)
        .chain(tiles::GOAL_ITEMS.map(|item| (GOAL, item)))
        .chain(gate(FOR_THE_LAST_GATE));
    (0..)
        .zip(all)
        .map(|(number, (kind, item))| {
            let extra = match kind {
                GOAL => format!("Your mission: find Goal {item}. Start with this item."),
                _ => String::new(),
            };
            let puzzle = Puzzle {
                kind,
                item_class: item_class(item).0,
                unknown_mask: 0,
                request: format!("I need item {item}."),
                thanks: format!("Thank you for item {item}."),
                offer: format!("Then you can have item {item}."),
                extra,
                fifth_text: String::new(),
                item,
                second_item: None,
            };
            (number, puzzle)
        })
        .collect()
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

struct Script {
    name: &'static str,
    action: Action,
}

struct Area {
    name: String,
    map: Zone,
    hotspots: Vec<Hotspot>,
    extras: ZoneExtras,
    scripts: Vec<Script>,
}

impl Area {
    fn new(name: String, kind: u16, side: u16, floor: u16) -> Self {
        let side = usize::from(side);
        Self {
            name,
            map: Zone {
                width: side,
                height: side,
                kind,
                unknown: 0,
                cells: vec![[Some(floor), None, None]; side * side],
            },
            hotspots: Vec::new(),
            extras: ZoneExtras {
                zax4_value: 1,
                ..ZoneExtras::default()
            },
            scripts: Vec::new(),
        }
    }

    /// An outdoor zone with some trees and a rock. All its edges are open.
    fn field(name: String, kind: u16) -> Self {
        let mut area = Self::new(name, kind, FIELD_SIDE, tiles::GRASS);
        for at in [(3, 3), (14, 3), (3, 14), (14, 14)] {
            area.put(at, tiles::TREE);
        }
        area.put((12, 12), tiles::ROCK);
        area.cell((3, 2))[2] = Some(tiles::ROOF);
        area
    }

    /// A zone behind a door, with walls around it.
    fn room(name: String, kind: u16) -> Self {
        let mut area = Self::new(name, kind, ROOM_SIDE, tiles::ROOM_FLOOR);
        let last = ROOM_SIDE - 1;
        for at in 0..ROOM_SIDE {
            for wall in [(at, 0), (0, at), (last, at), (at, last)] {
                area.put(wall, tiles::WALL);
            }
        }
        area
    }

    fn cell(&mut self, (x, y): (u16, u16)) -> &mut Cell {
        &mut self.map.cells[usize::from(y) * self.map.width + usize::from(x)]
    }

    fn put(&mut self, at: (u16, u16), tile: u16) {
        self.cell(at)[1] = Some(tile);
    }

    fn hotspot(&mut self, kind: u32, (x, y): (u16, u16), argument: Option<u16>) {
        self.hotspots.push(Hotspot {
            kind,
            x,
            y,
            enabled: u16::from(!PLACES_OF_ITEMS.contains(&kind)),
            argument,
        });
    }

    fn script(&mut self, name: &'static str, conditions: Vec<Command>, then: Vec<Command>) {
        self.scripts.push(Script {
            name,
            action: Action {
                conditions,
                instructions: then,
            },
        });
    }

    fn enemy(&mut self, character: u16, (x, y): (u16, u16)) {
        self.extras.characters.push(CharacterPlacement {
            character,
            x,
            y,
            ..CharacterPlacement::default()
        });
    }

    /// The use of the item of the world cell on `tile` in the middle: the first instructions
    /// are `first`, then the cell is solved and `last` follow.
    fn use_in_the_middle(&mut self, tile: u16, first: Vec<Command>, last: Vec<Command>) {
        let (x, y) = middle();
        let used = [x, y, OBJECT_LAYER, argument(tile), ITEM_OF_THE_CELL];
        let mut then = vec![command(instructions::REMOVE_ITEM, &[ITEM_OF_THE_CELL])];
        then.extend(first);
        then.push(command(instructions::MARK_PUZZLE_SOLVED, &[]));
        then.push(command(instructions::DISABLE_ACTION, &[]));
        then.extend(last);
        self.script(
            "UseItem",
            vec![command(conditions::USE_ITEM_ON, &used)],
            then,
        );
    }

    /// A lock that needs one of the quest items.
    fn lock(&mut self, last: Vec<Command>) {
        let (x, y) = middle();
        self.put(MIDDLE, tiles::LOCK);
        self.hotspot(NEED_PLACE, MIDDLE, None);
        self.extras.zaux_items = tiles::QUEST_ITEMS.collect();
        let open = [x, y, OBJECT_LAYER, argument(tiles::OPEN_LOCK)];
        self.use_in_the_middle(
            tiles::LOCK,
            vec![
                command(instructions::PLACE_TILE, &open),
                command(instructions::REDRAW_CELL, &[x, y]),
            ],
            last,
        );
    }

    /// A person that needs one of the quest items. The generator puts the person in the zone.
    fn person(&mut self, person: u16, last: Vec<Command>) {
        let (x, y) = middle();
        self.hotspot(CHARACTER_PLACE, MIDDLE, None);
        self.extras.zaux_items = tiles::QUEST_ITEMS.collect();
        self.extras.zax3_npcs = vec![person];
        let thanks = says(
            instructions::CHARACTER_SAYS,
            &[x, y],
            "That is what I need!",
        );
        self.use_in_the_middle(person, vec![thanks], last);
    }

    /// The places for each kind of item that the player can find.
    fn finds(&mut self, y: u16) {
        self.hotspot(ITEM_PLACE, (2, y), None);
        self.hotspot(WEAPON_PLACE, (4, y), None);
        self.hotspot(MAP_PLACE, (6, y), None);
        self.extras.zax2_items = tiles::QUEST_ITEMS
            .chain([
                tiles::MAP,
                tiles::MACHETE,
                tiles::PISTOL,
                tiles::SPEAR,
                tiles::BOW,
            ])
            .collect();
    }
}

fn middle() -> (i16, i16) {
    (argument(MIDDLE.0), argument(MIDDLE.1))
}

fn command(opcode: u16, arguments: &[i16]) -> Command {
    says(opcode, arguments, "")
}

fn says(opcode: u16, arguments: &[i16], text: &str) -> Command {
    Command {
        opcode,
        arguments: std::array::from_fn(|at| arguments.get(at).copied().unwrap_or(0)),
        text: text.to_owned(),
    }
}

/// The hero gets the item of the world cell below the middle.
fn give_item() -> Command {
    let (x, y) = middle();
    command(instructions::TAKE_ITEM_AT, &[ITEM_OF_THE_CELL, x, y + 1])
}

/// The zones, by number.
struct Zones(Vec<Area>);

impl Zones {
    const FIELDS: usize = 69;
    const LINES: usize = 8;
    const TUNNELS: usize = 12;
    const LAST_GATES: u16 = 8;
    const PERSON_GATES: u16 = 36;
    const LOCK_GATES: usize = 36;
    const FINDS: usize = 40;

    fn made_up() -> Self {
        let mut zones = Self(Vec::new());
        zones.ends();
        for number in 0..Self::FIELDS {
            zones.plain_field(number);
        }
        for kind in zone_kinds::LINES {
            for number in 0..Self::LINES {
                let mut area = Area::field(format!("Line{kind}N{number}"), kind);
                area.lock(Vec::new());
                zones.0.push(area);
            }
        }
        zones.start();
        for number in 0..Self::TUNNELS {
            zones.tunnel(number);
        }
        let mut people = tiles::PEOPLE;
        for person in people.by_ref().take(usize::from(Self::LAST_GATES)) {
            let mut area = Area::field(format!("LastGate{person}"), zone_kinds::LAST_GATE);
            area.hotspot(ITEM_PLACE, (5, 8), None);
            area.extras.zax2_items = tiles::GOAL_ITEMS.collect();
            area.person(person, vec![command(instructions::WIN_GAME, &[])]);
            zones.0.push(area);
        }
        for person in people.take(usize::from(Self::PERSON_GATES)) {
            let mut area = Area::field(format!("Person{person}"), zone_kinds::PERSON_GATE);
            area.extras.zax2_items = tiles::QUEST_ITEMS.collect();
            area.person(person, vec![give_item()]);
            zones.0.push(area);
        }
        for number in 0..Self::LOCK_GATES {
            let mut area = Area::field(format!("Lock{number}"), zone_kinds::LOCK_GATE);
            area.lock(vec![give_item()]);
            area.put((10, 8), tiles::LOCK);
            area.hotspot(ITEM_PLACE, (10, 8), None);
            area.extras.zax2_items = tiles::QUEST_ITEMS.collect();
            zones.0.push(area);
        }
        for number in 0..Self::FINDS {
            zones.find(number);
        }
        workshop::build(&mut zones);
        zones
    }

    fn next_number(&self) -> u16 {
        index(self.0.len())
    }

    fn collect<T>(&self, part: impl Fn(&Area) -> Option<T>) -> BTreeMap<u16, T> {
        (0..)
            .zip(&self.0)
            .filter_map(|(number, area)| Some((number, part(area)?)))
            .collect()
    }

    /// The zone where the game starts, with the person that tells the mission.
    fn start(&mut self) {
        assert_eq!(
            self.next_number(),
            START_ZONE,
            "the number of the start zone"
        );
        let mut area = Area::field("Start".to_owned(), zone_kinds::START);
        area.put((4, 1), tiles::MARCUS);
        area.put((4, 2), tiles::DESK);
        self.0.push(area);
    }

    fn ends(&mut self) {
        for (name, kind, condition) in [
            ("Won", zone_kinds::WON, conditions::GAME_WON),
            ("Lost", zone_kinds::LOST, conditions::GAME_LOST),
        ] {
            let mut area = Area::room(name.to_owned(), kind);
            let (x, y) = (4, 4);
            area.script(
                "End",
                vec![command(condition, &[])],
                vec![command(
                    instructions::PLACE_TILE,
                    &[x, y, OBJECT_LAYER, argument(tiles::OPEN_LOCK)],
                )],
            );
            self.0.push(area);
        }
    }

    /// Adds a zone with a door into a room.
    fn with_room(&mut self, mut area: Area, mut room: Area) {
        area.hotspot(hotspot_kind::DOOR_IN, (6, 4), Some(self.next_number() + 1));
        room.hotspot(hotspot_kind::DOOR_OUT, (4, 7), None);
        self.0.extend([area, room]);
    }

    /// A zone without a puzzle: empty, with enemies, with an arrival point, or with a door.
    fn plain_field(&mut self, number: usize) {
        let mut area = Area::field(format!("Field{number}"), zone_kinds::FIELD);
        match number % 4 {
            0 => {}
            1 => {
                area.enemy(ENEMIES[0], (5, 12));
                area.enemy(ENEMIES[1], (13, 6));
            }
            2 => area.hotspot(hotspot_kind::TELEPORTER, (9, 13), None),
            _ => {
                let mut room = Area::room(format!("FieldRoom{number}"), zone_kinds::ROOM);
                room.hotspot(SPECIAL_ITEM_PLACE, (3, 3), None);
                return self.with_room(area, room);
            }
        }
        self.0.push(area);
    }

    fn tunnel(&mut self, number: usize) {
        let entrance = self.next_number();
        let exit = entrance + 1;
        let place = (5, 12);
        let mut area = Area::field(format!("TunnelIn{number}"), zone_kinds::TUNNEL_IN);
        area.lock(Vec::new());
        area.hotspot(hotspot_kind::TUNNEL_ENTRANCE, place, Some(exit));
        let mut other = Area::field(format!("TunnelOut{number}"), zone_kinds::TUNNEL_OUT);
        other.hotspot(hotspot_kind::TUNNEL_EXIT, place, Some(entrance));
        self.0.extend([area, other]);
    }

    /// A zone where the player finds an item, in the field or in a room.
    fn find(&mut self, number: usize) {
        let mut area = Area::field(format!("Find{number}"), zone_kinds::FIND);
        if number.is_multiple_of(2) {
            area.finds(8);
            self.0.push(area);
        } else {
            let mut room = Area::room(format!("FindRoom{number}"), zone_kinds::ROOM);
            room.finds(3);
            self.with_room(area, room);
        }
    }
}
