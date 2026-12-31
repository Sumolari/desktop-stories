//! The parts of a made-up game that both games have: zones, their scripts, and some tiles.

use std::collections::BTreeMap;
use std::ops::Range;

use da_formats::GameData;
use da_formats::action::{Action, Command};
use da_formats::opcode::{conditions, instructions};
use da_formats::zone::{Cell, Zone};
use da_formats::zone_extras::{CharacterPlacement, Hotspot, ZoneExtras, hotspot_kind};

use crate::tiles;

/// The zone kinds that the generator and the engine look for.
pub mod kinds {
    pub const FIELD: u16 = 1;
    /// A zone at the start of a line of cells, for each direction.
    pub const LINES: [u16; 4] = [2, 3, 4, 5];
    pub const TUNNEL_IN: u16 = 6;
    pub const TUNNEL_OUT: u16 = 7;
    pub const ROOM: u16 = 8;
    pub const TITLE: u16 = 9;
    pub const LAST_GATE: u16 = 10;
    pub const START: u16 = 11;
    pub const LOCK_GATE: u16 = 15;
    pub const PERSON_GATE: u16 = 16;
    pub const FIND: u16 = 17;
}

/// The hotspot kinds that only the generator uses.
pub const CHARACTER_PLACE: u32 = 1;
pub const ITEM_PLACE: u32 = 0;
pub const WEAPON_PLACE: u32 = 2;
pub const MAP_PLACE: u32 = 5;
pub const NEED_PLACE: u32 = 12;
pub const SPECIAL_ITEM_PLACE: u32 = 11;
/// The kinds that start disabled.
const PLACES_OF_ITEMS: [u32; 4] = [ITEM_PLACE, CHARACTER_PLACE, WEAPON_PLACE, MAP_PLACE];

const FIELD_SIDE: u16 = 18;
const ROOM_SIDE: u16 = 9;
pub const OBJECT_LAYER: i16 = 1;
/// The cell of the lock or of the person of a zone.
pub const MIDDLE: (u16, u16) = (8, 8);
/// The item of a script command that takes the item from the world cell.
pub const ITEM_OF_THE_CELL: i16 = -1;

pub fn index(value: usize) -> u16 {
    u16::try_from(value).expect("a number of 16 bits")
}

pub const fn argument(value: u16) -> i16 {
    assert!(value <= i16::MAX.unsigned_abs(), "a script argument");
    value.cast_signed()
}

pub struct Script {
    pub name: &'static str,
    pub action: Action,
}

pub struct Area {
    pub name: String,
    pub map: Zone,
    pub hotspots: Vec<Hotspot>,
    pub extras: ZoneExtras,
    pub scripts: Vec<Script>,
}

impl Area {
    pub fn new(name: String, kind: u16, side: u16, floor: u16) -> Self {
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
    pub fn field(name: String, kind: u16) -> Self {
        let mut area = Self::new(name, kind, FIELD_SIDE, tiles::GRASS);
        for at in [(3, 3), (14, 3), (3, 14), (14, 14)] {
            area.put(at, tiles::TREE);
        }
        area.put((12, 12), tiles::ROCK);
        area.cell((3, 2))[2] = Some(tiles::ROOF);
        area
    }

    /// A zone behind a door, with walls around it.
    pub fn room(name: String, kind: u16) -> Self {
        let mut area = Self::new(name, kind, ROOM_SIDE, tiles::ROOM_FLOOR);
        let last = ROOM_SIDE - 1;
        for at in 0..ROOM_SIDE {
            for wall in [(at, 0), (0, at), (last, at), (at, last)] {
                area.put(wall, tiles::WALL);
            }
        }
        area
    }

    pub fn cell(&mut self, (x, y): (u16, u16)) -> &mut Cell {
        &mut self.map.cells[usize::from(y) * self.map.width + usize::from(x)]
    }

    pub fn put(&mut self, at: (u16, u16), tile: u16) {
        self.cell(at)[1] = Some(tile);
    }

    pub fn hotspot(&mut self, kind: u32, (x, y): (u16, u16), argument: Option<u16>) {
        self.hotspots.push(Hotspot {
            kind,
            x,
            y,
            enabled: u16::from(!PLACES_OF_ITEMS.contains(&kind)),
            argument,
        });
    }

    pub fn script(&mut self, name: &'static str, conditions: Vec<Command>, then: Vec<Command>) {
        self.scripts.push(Script {
            name,
            action: Action {
                conditions,
                instructions: then,
            },
        });
    }

    pub fn enemy(&mut self, character: u16, (x, y): (u16, u16)) {
        self.extras.characters.push(CharacterPlacement {
            character,
            x,
            y,
            ..CharacterPlacement::default()
        });
    }

    /// The use of the item of the world cell on `tile` in the middle: the first instructions
    /// are `first`, then the cell is solved and `last` follow.
    pub fn use_in_the_middle(&mut self, tile: u16, first: Vec<Command>, last: Vec<Command>) {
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
    pub fn lock(&mut self, needs: Range<u16>, last: Vec<Command>) {
        let (x, y) = middle();
        self.lock_without_a_script(needs);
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
    pub fn person(&mut self, person: u16, needs: Range<u16>, last: Vec<Command>) {
        let (x, y) = middle();
        self.person_without_a_script(person, needs);
        let thanks = says(
            instructions::CHARACTER_SAYS,
            &[x, y],
            "That is what I need!",
        );
        self.use_in_the_middle(person, vec![thanks], last);
    }

    /// The program itself accepts the item.
    pub fn lock_without_a_script(&mut self, needs: Range<u16>) {
        self.put(MIDDLE, tiles::LOCK);
        self.hotspot(NEED_PLACE, MIDDLE, None);
        self.extras.zaux_items = needs.collect();
    }

    pub fn person_without_a_script(&mut self, person: u16, needs: Range<u16>) {
        self.hotspot(CHARACTER_PLACE, MIDDLE, None);
        self.extras.zaux_items = needs.collect();
        self.extras.zax3_npcs = vec![person];
    }

    /// The places for each kind of item that the player can find.
    pub fn finds(&mut self, y: u16, items: impl IntoIterator<Item = u16>) {
        self.hotspot(ITEM_PLACE, (2, y), None);
        self.hotspot(WEAPON_PLACE, (4, y), None);
        self.hotspot(MAP_PLACE, (6, y), None);
        self.extras.zax2_items = items.into_iter().collect();
    }
}

pub fn middle() -> (i16, i16) {
    (argument(MIDDLE.0), argument(MIDDLE.1))
}

pub fn command(opcode: u16, arguments: &[i16]) -> Command {
    says(opcode, arguments, "")
}

pub fn says(opcode: u16, arguments: &[i16], text: &str) -> Command {
    Command {
        opcode,
        arguments: std::array::from_fn(|at| arguments.get(at).copied().unwrap_or(0)),
        text: text.to_owned(),
    }
}

/// The hero gets the item of the world cell below the middle.
pub fn give_item() -> Command {
    let (x, y) = middle();
    command(instructions::TAKE_ITEM_AT, &[ITEM_OF_THE_CELL, x, y + 1])
}

pub fn once() -> Command {
    command(instructions::DISABLE_ACTION, &[])
}

/// The zones in the order of their numbers. The program has some zone numbers in its code: an
/// area in `fixed` gets its place when the numbers before it have their zones.
pub struct Zones {
    pub areas: Vec<Area>,
    fixed: BTreeMap<u16, Area>,
}

impl Zones {
    pub fn new(fixed: BTreeMap<u16, Area>) -> Self {
        Self {
            areas: Vec::new(),
            fixed,
        }
    }

    pub fn next_number(&mut self) -> u16 {
        loop {
            let number = index(self.areas.len());
            match self.fixed.remove(&number) {
                Some(area) => self.areas.push(area),
                None => return number,
            }
        }
    }

    pub fn add(&mut self, area: Area) -> u16 {
        let number = self.next_number();
        self.areas.push(area);
        number
    }

    pub fn area(&mut self, number: u16) -> &mut Area {
        &mut self.areas[usize::from(number)]
    }

    /// Adds a zone with a door into a room.
    pub fn add_with_room(&mut self, area: Area, mut room: Area) {
        let area = self.add(area);
        room.hotspot(hotspot_kind::DOOR_OUT, (4, 7), None);
        let room = self.add(room);
        self.area(area)
            .hotspot(hotspot_kind::DOOR_IN, (6, 4), Some(room));
    }

    /// Adds two zones with a tunnel between them.
    pub fn add_tunnel(&mut self, area: Area, mut other: Area) {
        const PLACE: (u16, u16) = (5, 12);
        let entrance = self.add(area);
        other.hotspot(hotspot_kind::TUNNEL_EXIT, PLACE, Some(entrance));
        let exit = self.add(other);
        self.area(entrance)
            .hotspot(hotspot_kind::TUNNEL_ENTRANCE, PLACE, Some(exit));
    }

    pub fn collect<T>(&self, part: impl Fn(&Area) -> Option<T>) -> BTreeMap<u16, T> {
        (0..)
            .zip(&self.areas)
            .filter_map(|(number, area)| Some((number, part(area)?)))
            .collect()
    }

    /// Puts the zones into the game.
    pub fn fill(&self, game: &mut GameData) {
        game.zones = self.areas.iter().map(|area| area.map.clone()).collect();
        game.zone_extras = self.areas.iter().map(|area| area.extras.clone()).collect();
        game.hotspots =
            self.collect(|area| (!area.hotspots.is_empty()).then(|| area.hotspots.clone()));
        game.actions = self.collect(|area| {
            let actions = || area.scripts.iter().map(|script| script.action.clone());
            (!area.scripts.is_empty()).then(|| actions().collect())
        });
    }
}
