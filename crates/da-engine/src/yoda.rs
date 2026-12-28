//! The parts of a game that only Yoda Stories has: the charges of the weapons, the second
//! puzzle chain, and the second world map (the four cells of Dagobah, where the game
//! starts).

mod attack;
pub(crate) mod characters;
mod hints;
mod items;
mod score;
pub(crate) mod scripts;
mod texts;
mod travel;

use std::collections::BTreeMap;

use da_formats::GameData;
use da_formats::character::{Character, ITEM_FRAME};

use crate::command::Cheat;
use crate::generator::{CELLS, Cell, Point, SIDE};
use crate::random::Random;
use crate::state::Event;
use crate::world::{DEFAULT_DIFFICULTY, Health, World, WorldMap};

pub(crate) use attack::{drawn_step, shot_shows, step as attack_step, swing_is_over};
pub use characters::CharacterMind;
pub(crate) use items::{carry_sound, equip, takes_any_cell};
pub(crate) use score::score;
pub(crate) use texts::with_names;
pub(crate) use travel::solve_on_arrival;
pub use travel::{SHIP_KINDS, hero_stays_out_of};

/// The weapon items that the program tests (0x4097F0, 0x403BE0).
pub mod weapon {
    /// The first light saber, and the one after some won games.
    pub const SABER: u16 = 18;
    pub const SECOND_SABER: u16 = 510;
    pub const FORCE: u16 = 511;
    pub const BLASTER: u16 = 512;
    pub const RIFLE: u16 = 513;
    /// Not equipped: the player drops it on a cell.
    pub const DETONATOR: u16 = 514;
    /// The items of the cheat [`crate::Cheat::JediItems`], in the order of the program.
    pub const JEDI_ITEMS: [u16; 8] = [
        FORCE, BLASTER, RIFLE, DETONATOR, DETONATOR, DETONATOR, DETONATOR, DETONATOR,
    ];
    /// Items with charges in the program that no weapon of the game has.
    pub const UNUSED: [u16; 2] = [516, 517];
    /// The weapon items whose charges a world file keeps, in the order of the file.
    pub const SAVED: [u16; 3] = [FORCE, BLASTER, RIFLE];

    #[must_use]
    pub const fn is_saber(item: u16) -> bool {
        matches!(item, SABER | SECOND_SABER)
    }

    /// The charges after the player equips an empty weapon.
    #[must_use]
    pub const fn full_charge(item: u16) -> u16 {
        match item {
            SABER | SECOND_SABER | BLASTER => 30,
            RIFLE => 10,
            _ => 15,
        }
    }

    pub(crate) const fn equip_sound(item: u16) -> Option<u16> {
        match item {
            SABER | SECOND_SABER => Some(31),
            FORCE => Some(52),
            BLASTER | RIFLE => Some(32),
            _ => None,
        }
    }
}

/// The item that gives hints, and the item that gives one more life.
pub const HINT_ITEM: u16 = 794;
pub const EXTRA_LIFE: u16 = 1432;
/// The sound when [`EXTRA_LIFE`] saves the hero (0x410D9A).
pub(crate) const EXTRA_LIFE_SOUND: u16 = 58;

/// The planets of the zones: `ZoneExtras::planet`.
pub const PLANETS: std::ops::RangeInclusive<u16> = 1..=3;

/// The planet of a new world (0x41D0B5): never the last one. The registry has the last planet
/// in `OPTIONS`, `Terrain`.
#[must_use]
pub fn next_planet(last: u16, games_won: u16, random: &mut Random) -> u16 {
    let special = matches!(games_won, 5 | 10 | 15);
    match last {
        1 => either(3, 2, special, random),
        2 => either(3, 1, false, random),
        3 => either(1, 2, special, random),
        other => other,
    }
}

/// `first` for an even random number or always with `special`, which takes no number.
fn either(first: u16, second: u16, special: bool, random: &mut Random) -> u16 {
    if special || random.rand().is_multiple_of(2) {
        first
    } else {
        second
    }
}

/// The zone where the scripts show the title pictures and then start the game.
pub const FIRST_ZONE: u16 = 0;
/// The world cells of Dagobah in the order of a world file, and their zones (0x4214C0).
pub const DAGOBAH: [(Point, u16); 4] = [
    (Point { x: 4, y: 4 }, 94),
    (Point { x: 5, y: 4 }, 95),
    (Point { x: 4, y: 5 }, 93),
    (Point { x: 5, y: 5 }, 96),
];
/// The cell where the game starts (0x4211A3).
pub(crate) const DAGOBAH_START: Point = Point { x: 4, y: 5 };

/// The state of a world of Yoda Stories, next to the parts that both games have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YodaState {
    /// The games that the player won, for the scripts and the last weapon.
    pub games_won: u16,
    /// The charges left for each weapon item that was in the hand. An item with no charge
    /// becomes full at the next equip.
    pub charges: BTreeMap<u16, u16>,
    /// A moving mean of the difficulty, for the score (document `+0x3320`).
    pub mean_difficulty: u16,
    /// The tile that each character shows now, by character number. All placed characters
    /// with one number share it (character `+0x3C`).
    pub frames: BTreeMap<u16, u16>,
    /// The number of general hints given (`+0x2EC` of the view).
    pub hints: u8,
    /// The items that a script gives at the start of a game make no sound (`+0x2F0` of the
    /// view).
    pub silent_items: bool,
    /// [`crate::Cheat::Invincible`] is on (`+0x180` of the view).
    pub invincible: bool,
}

/// Does a cheat (0x40ED40). Nothing in a world of Indiana Jones.
pub(crate) fn use_cheat(world: &mut World, game: &GameData, cheat: Cheat) -> Vec<Event> {
    let mut events = Vec::new();
    let Some(yoda) = &mut world.yoda else {
        return events;
    };
    match cheat {
        Cheat::Invincible(on) => yoda.invincible = on,
        Cheat::JediItems => {
            for item in weapon::JEDI_ITEMS {
                crate::items::add(world, game, item, &mut events);
            }
        }
    }
    events
}

impl Default for YodaState {
    fn default() -> Self {
        Self {
            games_won: 0,
            charges: BTreeMap::new(),
            mean_difficulty: DEFAULT_DIFFICULTY,
            frames: BTreeMap::new(),
            hints: 0,
            silent_items: false,
            invincible: false,
        }
    }
}

/// The parts of the world map that only Yoda Stories has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YodaMap {
    pub planet: u16,
    /// The puzzles of the second chain, which starts with the item of Yoda, and then the
    /// goal ([`WorldMap::gate_puzzles`] has the first chain).
    pub second_puzzles: Vec<Option<u16>>,
    /// [`WorldMap::cells`] holds the cells of Dagobah.
    pub on_dagobah: bool,
    /// The four cells of Dagobah while the hero is on the planet.
    pub dagobah: [Cell; 4],
    /// The cells of the planet while the hero is on Dagobah.
    pub planet_cells: Vec<Cell>,
}

/// The puzzle chain of a gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Chain {
    /// [`WorldMap::gate_puzzles`].
    First,
    /// [`YodaMap::second_puzzles`].
    Second,
}

impl WorldMap {
    /// The puzzle chain that `cell` belongs to (0x4097F0): the first one in Indiana Jones.
    #[must_use]
    pub fn puzzles(&self, cell: &Cell) -> &[Option<u16>] {
        match &self.yoda {
            Some(yoda) if cell.chain != Some(Chain::First) => &yoda.second_puzzles,
            _ => &self.gate_puzzles,
        }
    }

    /// The puzzle whose item the giver of the goal gives.
    #[must_use]
    pub fn first_puzzle(&self) -> Option<u16> {
        let puzzles = self
            .yoda
            .as_ref()
            .map_or(&self.gate_puzzles, |yoda| &yoda.second_puzzles);
        puzzles.first().copied().flatten()
    }

    /// The cells of the planet, also while the hero is on Dagobah.
    #[must_use]
    pub fn planet_cells(&self) -> &[Cell] {
        match &self.yoda {
            Some(yoda) if yoda.on_dagobah => &yoda.planet_cells,
            _ => &self.cells,
        }
    }

    /// Puts the cells of the other map in [`WorldMap::cells`] (0x407CA0).
    pub(crate) fn change_map(&mut self) {
        let Some(yoda) = &mut self.yoda else {
            return;
        };
        if yoda.on_dagobah {
            for (place, (point, _)) in yoda.dagobah.iter_mut().zip(DAGOBAH) {
                *place = self.cells[point.index()];
            }
            self.cells.copy_from_slice(&yoda.planet_cells);
        } else {
            yoda.planet_cells = self.cells.to_vec();
            self.cells = dagobah_cells(&self.cells, &yoda.dagobah);
        }
        yoda.on_dagobah = !yoda.on_dagobah;
    }
}

/// The world map of Dagobah. A cell with no zone keeps the kind of the planet cell at its
/// place, as in the program (0x421AE0).
pub(crate) fn dagobah_cells(planet: &[Cell], dagobah: &[Cell; 4]) -> [Cell; CELLS] {
    let mut cells: [Cell; CELLS] = std::array::from_fn(|index| Cell {
        kind: planet[index].kind,
        ..Cell::default()
    });
    for (cell, (point, _)) in dagobah.iter().zip(DAGOBAH) {
        cells[point.index()] = *cell;
    }
    cells
}

/// `zone` is one of the four zones of [`DAGOBAH`].
pub(crate) fn is_dagobah(zone: u16) -> bool {
    DAGOBAH.iter().any(|&(_, number)| number == zone)
}

/// The place in [`DAGOBAH`] of the world cell at `point`.
#[must_use]
pub fn dagobah_place(point: Point) -> Option<usize> {
    debug_assert!(point.x < SIDE && point.y < SIDE);
    DAGOBAH.iter().position(|&(place, _)| place == point)
}

impl World {
    /// The item tile of the equipped weapon.
    #[must_use]
    pub fn weapon_item(&self, game: &GameData) -> Option<u16> {
        game.characters.get(&self.weapon?)?.frames[ITEM_FRAME]
    }

    /// The charges left in the equipped weapon and its full charge. `None` without a
    /// weapon, and in Indiana Jones.
    #[must_use]
    pub fn weapon_charge(&self, game: &GameData) -> Option<(u16, u16)> {
        let yoda = self.yoda.as_ref()?;
        let item = self.weapon_item(game)?;
        let full = weapon::full_charge(item);
        let left = if weapon::is_saber(item) {
            full
        } else {
            yoda.charges.get(&item).copied().unwrap_or(full)
        };
        Some((left, full))
    }
}

/// The damage of a character. A negative number is no damage.
pub(crate) fn damage_of(character: &Character) -> Option<i16> {
    Some(character.damage.cast_signed()).filter(|&damage| damage >= 0)
}

/// The health after `amount` (0x410BC0): negative hurts, and 0 or more heals at least 1.
pub(crate) fn changed_health(health: Health, amount: i16, difficulty: u16) -> Health {
    let amount = i32::from(amount);
    let (mut level, mut points) = (i32::from(health.level), i32::from(health.points));
    let (levels, points_change) = if amount < 0 {
        let hurt = (-amount / (100 / i32::from(difficulty.clamp(1, 100)))).max(1);
        match hurt / 100 {
            0 => (0, hurt),
            levels => (levels.min(3), hurt / 3 - 1),
        }
    } else {
        let heal = amount.max(1);
        match heal / 100 {
            0 => (0, -heal),
            1 => (-1, 0),
            2 => (-2, 1 - heal / 3),
            _ => return Health::FULL,
        }
    };
    level += levels;
    points += points_change;
    if levels == 0 {
        if amount < 0 && points > 100 {
            points -= 100;
            level += 1;
        } else if amount >= 0 && points < 1 {
            points += 100;
            level -= 1;
        }
    }
    if level > 3 {
        (level, points) = (3, 100);
    } else if level < 1 {
        return Health::FULL;
    }
    Health {
        level: i16::try_from(level).unwrap_or(1),
        points: i16::try_from(points).unwrap_or(100),
    }
}

/// [`EXTRA_LIFE`] saves the hero. Returns false when the hero does not have it.
pub(crate) fn use_extra_life(world: &mut World, events: &mut Vec<Event>) -> bool {
    if !world.inventory.contains(&EXTRA_LIFE) {
        return false;
    }
    world.health = Health::FULL;
    events.push(Event::Sound {
        sound: EXTRA_LIFE_SOUND,
    });
    crate::items::remove(world, EXTRA_LIFE, events);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn health(level: i16, points: i16) -> Health {
        Health { level, points }
    }

    #[test]
    fn large_health_changes_go_over_more_than_one_level() {
        assert_eq!(changed_health(Health::FULL, -40, 50), health(1, 21));
        assert_eq!(changed_health(health(1, 90), -40, 50), health(2, 10));
        assert_eq!(changed_health(Health::FULL, -300, 100), health(3, 100));
        assert_eq!(changed_health(Health::FULL, -150, 100), health(2, 50));
        assert_eq!(changed_health(health(3, 40), -10, 1), health(3, 41));
        assert_eq!(changed_health(health(3, 40), 100, 50), health(2, 40));
        assert_eq!(changed_health(health(2, 10), 25, 50), health(1, 85));
        assert_eq!(changed_health(health(3, 90), 300, 50), Health::FULL);
        assert_eq!(changed_health(health(2, 10), 0, 50), health(2, 9));
    }
}
