//! The world files (`*.wld`) of "Guardar Mundo" (Ctrl+G, `seg3:0xC458`) and "Abrir
//! Mundo" (Ctrl+A, `seg3:0xCC20`).
//!
//! The original writes the fields one by one with `CFile::Write`. Each field is a 16-bit
//! little-endian word, except where this list gives a size:
//!
//! 1. [`HEADER`], 9 bytes.
//! 2. The seed (game `+0x1AC`), 4 bytes.
//! 3. The count of the puzzle list (`+0x132`), then its puzzles. The last one is the goal.
//! 4. For each of the 100 cells, row by row, 9 words of the cell record (see
//!    [`generator::Cell`]): visited, solved, finished, zone, gate, needed item, given item,
//!    hotspot item and kind.
//! 5. For each cell with a zone: its y and its x, then the tree of its zone
//!    (`seg5:0x0A22`): the zone number, the visited word of the cell, the zone, and then
//!    the tree of the zone of each door-in hotspot (kind 9) with an argument. The zone
//!    (`seg3:0x2110`): for a visited cell first the script counter, the random value, the
//!    door cell (`+0x7FA` to `+0x800`) and the tiles (3 words for each cell, row by
//!    row); then always the set-up word (`+0x08`), the hotspot count, and the enabled
//!    word and the argument of each hotspot; for a visited cell last the character count,
//!    16 words for each placement (`+0x04` to `+0x22`), the action count and the done
//!    word of each action (`+0x20`): 1 after "disable action" (`seg3:0x3A67`), and the
//!    script loop skips the action then (`seg3:0x299C`).
//! 6. The words -1 and -1.
//! 7. The inventory: the count, then the tile of each item.
//! 8. The current zone; the current cell x and y (`+0xC28`, `+0xC2A`); the weapon, as
//!    its index in the character list (-1 for none); the hero pixel x and y (`+0x10A2`,
//!    `+0x10A4`); the health points and level (`+0x1096`, `+0x1098`); the difficulty
//!    (`+0x109A`); the play time in seconds, 4 bytes; the score weight (`+0x48`); the
//!    count and the 16-bit sum of the difficulty list (`+0x16A`).
//!
//! "Abrir Mundo" first starts an empty world (`seg5:0x0ED0(game, 1, 0)`), which reads
//! all zones from the data file again. Then it reads the fields back, and:
//! - it does not use the y and the x of a tree;
//! - each zone writes its hotspots, characters and actions over those of the data, for
//!   the count in the file;
//! - when the next tree in the file is not the zone of a door-in hotspot, the reader
//!   stops the doors of that zone, and the two words stay read;
//! - every cell with a zone gets an entry in the zone pointer table;
//! - the difficulty list gets `count` entries of `sum / count` when both are more than 0,
//!   else it is empty;
//! - the zone of each cell that is not visited gets its items (`seg5:0x7AE`);
//! - the game starts in the saved zone as a new game (timer mode 11).
//!
//! The original does not read the size of the file, and it does not look at the return
//! value of `CFile::Read`. After the last field (`seg3:0xD52E`) it closes the file
//! (`seg3:0xD598`), so it does not read the bytes after the last field. [`load`] also
//! does not read them. The world files of the port put their extension block there (see
//! `da_formats::save_extension`).
//!
//! The engine differs here:
//! - The original keeps the door cell of a zone after the hero went out through its door.
//!   The engine keeps only the doors of the way back ([`WorldParts::came_from`]), so it
//!   writes 0 and 0 for the other zones. A load gives that way back again from the doors
//!   of the current cell.
//! - Placement words `+0x0E` and `+0x1A` are 0: the engine uses no movement that reads
//!   them.
//! - The original reads past the end of a short file, and its door trees have no limit.
//!   The engine refuses such files.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use da_formats::GameData;
use da_formats::tile::TILE_SIZE;
use da_formats::zone_extras::{Hotspot, hotspot_kind};

use crate::controls::{Heading, Pose};
use crate::generator::{self, CELLS, Point};
use crate::random::Random;
use crate::score::ScoreRecord;
use crate::state::GameState;
use crate::world::{
    Health, Hero, PlacedCharacter, Position, Shot, World, WorldMap, WorldParts, ZoneChanges,
    ZoneState,
};

/// The first 9 bytes of a world file. "Abrir Mundo" shows string [`NOT_A_WORLD`] for a
/// file without them.
pub const HEADER: &[u8; 9] = b"INDYSAV44";
/// The file name that the save box of the original shows first.
pub const DEFAULT_NAME: &str = "SAVEGAME.WLD";
/// "¡En este fichero no hay un Mundo de las Aventuras de Despacho!"
pub const NOT_A_WORLD: u16 = 0xE008;

const NONE: u16 = 0xFFFF;
const CELL_PIXELS: usize = TILE_SIZE;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldFileError {
    /// The file does not start with [`HEADER`].
    NotAWorld,
    /// The file ends before its last field.
    Truncated,
    /// A field names something that the game data does not have.
    Unknown(&'static str),
    /// A door tree goes deeper than the number of zones.
    EndlessDoors,
}

impl fmt::Display for WorldFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAWorld => write!(f, "the file is not a world file"),
            Self::Truncated => write!(f, "the world file ends too early"),
            Self::Unknown(what) => write!(f, "the world file names an unknown {what}"),
            Self::EndlessDoors => write!(f, "the doors of the world file do not end"),
        }
    }
}

impl std::error::Error for WorldFileError {}

/// Whether "Guardar Mundo" writes a file now. The original does nothing in the timer
/// modes 1, 6, 7 and 11, after the end of the game (`+0x50`), and when the hero is
/// dead. A text or the map is modal in the original, so no menu command comes then.
#[must_use]
pub fn can_save(state: &GameState) -> bool {
    state.world.map.is_some()
        && state.world.ended.is_none()
        && state.world.ending.is_none()
        && !state.world.health.is_dead()
        && state.message.is_none()
        && !state.controls.map_open
        && state.controls.end_screen.is_none()
        && !state.in_zone_change()
}

/// The file of "Guardar Mundo". `None` without a generated world, or when a zone of the
/// world is not in `game`.
#[must_use]
pub fn save(state: &GameState, game: &GameData) -> Option<Vec<u8>> {
    let parts = state.world.to_parts();
    let map = parts.map.as_ref()?;
    let mut out = Writer::default();
    out.bytes(HEADER);
    out.bytes(&map.seed.to_le_bytes());
    out.count(map.gate_puzzles.len());
    for &puzzle in &map.gate_puzzles {
        out.option(puzzle);
    }
    for cell in &map.cells {
        for word in cell_words(cell) {
            out.word(word);
        }
    }
    for (index, cell) in map.cells.iter().enumerate() {
        let Some(zone) = cell.zone.filter(|&zone| is_set(zone)) else {
            continue;
        };
        let point = Point::from_index(index);
        out.count(point.y);
        out.count(point.x);
        let mut path = Vec::new();
        write_tree(&mut out, game, &parts, zone, cell.visited, &mut path)?;
    }
    out.word(NONE);
    out.word(NONE);
    out.count(parts.inventory.len());
    for &item in &parts.inventory {
        out.word(item);
    }
    out.word(parts.zone);
    out.count(map.current.x);
    out.count(map.current.y);
    out.option(parts.weapon);
    out.count(parts.hero.position.x * CELL_PIXELS);
    out.count(parts.hero.position.y * CELL_PIXELS);
    out.word(parts.health.points.cast_unsigned());
    out.word(parts.health.level.cast_unsigned());
    out.word(parts.difficulty);
    let seconds = i32::try_from(parts.score.played.as_secs()).unwrap_or(i32::MAX);
    out.bytes(&seconds.to_le_bytes());
    out.word(map.score_weight);
    out.word(parts.score.difficulty_count);
    out.word(parts.score.difficulty_sum);
    Some(out.bytes)
}

/// The game of a world file, as "Abrir Mundo" starts it. The game goes on with `random`:
/// the original does not seed its generator again.
///
/// # Errors
/// See [`WorldFileError`].
pub fn load(bytes: &[u8], game: &GameData, random: Random) -> Result<GameState, WorldFileError> {
    if bytes.get(..HEADER.len()) != Some(HEADER.as_slice()) {
        return Err(WorldFileError::NotAWorld);
    }
    let mut reader = Loader {
        input: Reader {
            bytes,
            at: HEADER.len(),
        },
        game,
        zones: BTreeMap::new(),
    };
    let world = reader.world()?;
    let mut state = GameState::from_world(world, random);
    // `seg3:0xD67D`.
    state.replay = true;
    Ok(state)
}

fn cell_words(cell: &generator::Cell) -> [u16; 9] {
    [
        u16::from(cell.visited),
        u16::from(cell.solved),
        u16::from(cell.finished),
        option_word(cell.zone),
        cell.gate
            .and_then(|gate| u16::try_from(gate).ok())
            .unwrap_or(NONE),
        option_word(cell.needed_item),
        option_word(cell.given_item),
        option_word(cell.hotspot_item),
        option_word(cell.kind),
    ]
}

/// `seg5:0x0A22`.
fn write_tree(
    out: &mut Writer,
    game: &GameData,
    parts: &WorldParts,
    zone: u16,
    visited: bool,
    path: &mut Vec<u16>,
) -> Option<()> {
    let state = match parts.zones.get(&zone) {
        Some(state) => state.clone(),
        None => ZoneState::new(game, zone, &parts.zone_changes)?,
    };
    out.word(zone);
    out.word(u16::from(visited));
    let door = parts
        .came_from
        .iter()
        .rev()
        .find(|(from, _)| *from == zone)
        .map_or(Position { x: 0, y: 0 }, |(_, position)| *position);
    write_zone(out, &state, door, visited);
    path.push(zone);
    for next in doors(&state.hotspots) {
        if !path.contains(&next) {
            write_tree(out, game, parts, next, visited, path)?;
        }
    }
    path.pop();
    Some(())
}

/// `seg3:0x2110`.
fn write_zone(out: &mut Writer, state: &ZoneState, door: Position, visited: bool) {
    if visited {
        out.word(state.counter.cast_unsigned());
        out.word(state.random.cast_unsigned());
        out.count(door.x);
        out.count(door.y);
        for cell in &state.zone.cells {
            for &tile in cell {
                out.option(tile);
            }
        }
    }
    out.word(u16::from(state.set_up));
    out.count(state.hotspots.len());
    for hotspot in &state.hotspots {
        out.word(hotspot.enabled);
        out.option(hotspot.argument);
    }
    if visited {
        out.count(state.characters.len());
        for placed in &state.characters {
            for word in placement_words(placed) {
                out.word(word);
            }
        }
        out.count(state.actions_enabled.len());
        for &enabled in &state.actions_enabled {
            out.word(u16::from(!enabled));
        }
    }
}

/// The placement record words `+0x04` to `+0x22`.
fn placement_words(placed: &PlacedCharacter) -> [u16; 16] {
    let small = |value: usize| u16::try_from(value).unwrap_or(NONE);
    let signed = |value: i32| i16::try_from(value).unwrap_or(-1).cast_unsigned();
    [
        option_word(placed.character),
        small(placed.position.x),
        small(placed.position.y),
        placed.damage,
        u16::from(placed.enabled),
        0,
        small(placed.shot.position.x),
        small(placed.shot.position.y),
        placed.counter,
        u16::from(placed.rolling),
        u16::from(placed.retreating),
        0,
        signed(placed.shot.dx),
        signed(placed.shot.dy),
        placed.shot.ticks,
        placed.roll_frame,
    ]
}

/// The zones of the door-in hotspots with an argument, in hotspot order.
fn doors(hotspots: &[Hotspot]) -> Vec<u16> {
    hotspots
        .iter()
        .filter(|hotspot| hotspot.kind == hotspot_kind::DOOR_IN)
        .filter_map(|hotspot| hotspot.argument.filter(|&zone| is_set(zone)))
        .collect()
}

/// The original tests its word fields with a signed compare: a negative word is "none".
fn is_set(word: u16) -> bool {
    i16::try_from(word).is_ok()
}

fn option_word(value: Option<u16>) -> u16 {
    value.unwrap_or(NONE)
}

fn word_option(word: u16) -> Option<u16> {
    is_set(word).then_some(word)
}

#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    fn bytes(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    fn word(&mut self, word: u16) {
        self.bytes(&word.to_le_bytes());
    }

    fn count(&mut self, count: usize) {
        self.word(u16::try_from(count).unwrap_or(NONE));
    }

    fn option(&mut self, value: Option<u16>) {
        self.word(option_word(value));
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], WorldFileError> {
        let bytes = self
            .bytes
            .get(self.at..self.at + N)
            .ok_or(WorldFileError::Truncated)?;
        self.at += N;
        Ok(bytes.try_into().unwrap_or([0; N]))
    }

    fn word(&mut self) -> Result<u16, WorldFileError> {
        self.take::<2>().map(u16::from_le_bytes)
    }

    fn signed(&mut self) -> Result<i16, WorldFileError> {
        self.word().map(u16::cast_signed)
    }

    /// A count: a negative one is 0.
    fn count(&mut self) -> Result<usize, WorldFileError> {
        Ok(usize::try_from(self.signed()?).unwrap_or(0))
    }

    fn option(&mut self) -> Result<Option<u16>, WorldFileError> {
        self.word().map(word_option)
    }

    fn flag(&mut self) -> Result<bool, WorldFileError> {
        Ok(self.word()? != 0)
    }
}

/// A zone as the reader changes it, and its door cell (`+0x7FE`, `+0x800`) when the file
/// has it.
struct LoadedZone {
    state: ZoneState,
    door: Option<Position>,
}

struct Loader<'a> {
    input: Reader<'a>,
    game: &'a GameData,
    zones: BTreeMap<u16, LoadedZone>,
}

impl Loader<'_> {
    fn world(&mut self) -> Result<World, WorldFileError> {
        let seed = i32::from_le_bytes(self.input.take::<4>()?);
        let mut gate_puzzles = Vec::new();
        for _ in 0..self.input.count()? {
            gate_puzzles.push(self.input.option()?);
        }
        let goal = gate_puzzles.last().copied().flatten().unwrap_or(0);
        let goal_item = self.game.puzzles.get(&goal).map(|puzzle| puzzle.item);
        let mut cells = [generator::Cell::default(); CELLS];
        for cell in &mut cells {
            *cell = self.cell()?;
        }
        self.trees()?;
        let mut inventory = Vec::new();
        for _ in 0..self.input.count()? {
            inventory.push(self.input.word()?);
        }
        let zone = self.input.word()?;
        let current = Point {
            x: self.input.count()?,
            y: self.input.count()?,
        };
        let weapon = self.input.option()?;
        if weapon.is_some_and(|weapon| !self.game.characters.contains_key(&weapon)) {
            return Err(WorldFileError::Unknown("weapon"));
        }
        let position = Position {
            x: usize::from(self.input.word()?) / CELL_PIXELS,
            y: usize::from(self.input.word()?) / CELL_PIXELS,
        };
        let health = Health {
            points: self.input.signed()?,
            level: self.input.signed()?,
        };
        let difficulty = self.input.word()?;
        let seconds = i32::from_le_bytes(self.input.take::<4>()?);
        let score_weight = self.input.word()?;
        let score = difficulty_list(
            Duration::from_secs(u64::try_from(seconds).unwrap_or(0)),
            self.input.signed()?,
            self.input.signed()?,
        );
        for cell in &cells {
            if let Some(zone) = cell.zone
                && !cell.visited
            {
                self.draw_items(zone)?;
            }
        }
        if current.x >= generator::SIDE || current.y >= generator::SIDE {
            return Err(WorldFileError::Unknown("cell"));
        }
        let came_from = self.way_back(cells[current.index()].zone, zone);
        self.zone(zone)?;
        let parts = WorldParts {
            zone,
            ending: None,
            ended: None,
            health,
            character_ticks: 0,
            difficulty,
            hero: Hero {
                position,
                heading: Heading::NONE,
                pose: Pose::default(),
                visible: true,
            },
            weapon,
            swing: None,
            inventory,
            came_from,
            zones: std::mem::take(&mut self.zones)
                .into_iter()
                .map(|(number, loaded)| (number, loaded.state))
                .collect(),
            zone_changes: ZoneChanges::default(),
            map: Some(WorldMap {
                seed,
                cells,
                current,
                goal,
                goal_item,
                gate_puzzles,
                score_weight,
            }),
            overlays: Vec::new(),
            score,
        };
        World::from_parts(parts).ok_or(WorldFileError::Unknown("zone"))
    }

    fn cell(&mut self) -> Result<generator::Cell, WorldFileError> {
        let visited = self.input.flag()?;
        let solved = self.input.flag()?;
        let finished = self.input.flag()?;
        let zone = self.input.option()?;
        let gate = self.input.option()?.map(usize::from);
        let needed_item = self.input.option()?;
        let given_item = self.input.option()?;
        let hotspot_item = self.input.option()?;
        let kind = self.input.option()?;
        Ok(generator::Cell {
            zone,
            has_zone_pointer: zone.is_some(),
            kind,
            gate,
            needed_item,
            given_item,
            hotspot_item,
            visited,
            solved,
            finished,
        })
    }

    fn trees(&mut self) -> Result<(), WorldFileError> {
        loop {
            let y = self.input.word()?;
            let x = self.input.word()?;
            if (x, y) == (NONE, NONE) {
                return Ok(());
            }
            let zone = self.input.word()?;
            let visited = self.input.flag()?;
            self.tree(zone, visited, 0)?;
        }
    }

    /// `seg5:0x0AF0`.
    fn tree(&mut self, zone: u16, visited: bool, depth: usize) -> Result<(), WorldFileError> {
        if depth > self.game.zones.len() {
            return Err(WorldFileError::EndlessDoors);
        }
        self.read_zone(zone, visited)?;
        for door in doors(&self.zone(zone)?.state.hotspots) {
            let next = self.input.word()?;
            let next_visited = self.input.flag()?;
            if next != door {
                break;
            }
            self.tree(door, next_visited, depth + 1)?;
        }
        Ok(())
    }

    /// `seg3:0x1DDC`.
    fn read_zone(&mut self, zone: u16, visited: bool) -> Result<(), WorldFileError> {
        self.zone(zone)?;
        let input = &mut self.input;
        let Some(loaded) = self.zones.get_mut(&zone) else {
            return Err(WorldFileError::Unknown("zone"));
        };
        let state = &mut loaded.state;
        if visited {
            state.counter = input.signed()?;
            state.random = input.signed()?;
            loaded.door = Some(Position {
                x: usize::from(input.word()?),
                y: usize::from(input.word()?),
            });
            for cell in &mut state.zone.cells {
                for tile in cell {
                    *tile = input.option()?;
                }
            }
        }
        state.set_up = input.flag()?;
        for index in 0..input.count()? {
            let enabled = input.word()?;
            let argument = input.option()?;
            if let Some(hotspot) = state.hotspots.get_mut(index) {
                hotspot.enabled = enabled;
                hotspot.argument = argument;
            }
        }
        if visited {
            for index in 0..input.count()? {
                let placed = read_placement(input)?;
                if let Some(slot) = state.characters.get_mut(index) {
                    *slot = placed;
                }
            }
            for index in 0..input.count()? {
                let enabled = input.word()? == 0;
                if let Some(slot) = state.actions_enabled.get_mut(index) {
                    *slot = enabled;
                }
            }
        }
        Ok(())
    }

    /// The zone as the reader has it, from the data the first time.
    fn zone(&mut self, zone: u16) -> Result<&mut LoadedZone, WorldFileError> {
        if !self.zones.contains_key(&zone) {
            let state = ZoneState::new(self.game, zone, &ZoneChanges::default())
                .ok_or(WorldFileError::Unknown("zone"))?;
            self.zones.insert(zone, LoadedZone { state, door: None });
        }
        self.zones
            .get_mut(&zone)
            .ok_or(WorldFileError::Unknown("zone"))
    }

    /// `seg5:0x7AE` on the zone of a cell that is not visited.
    fn draw_items(&mut self, zone: u16) -> Result<(), WorldFileError> {
        self.zone(zone)?.state.draw_hotspot_items();
        Ok(())
    }

    /// The doors from the zone of the current cell to the current zone, as the engine
    /// keeps them: each zone on the way with its door cell.
    fn way_back(&mut self, top: Option<u16>, current: u16) -> Vec<(u16, Position)> {
        let mut way = Vec::new();
        if let Some(top) = top {
            self.find_way(top, current, &mut way);
        }
        way
    }

    fn find_way(&mut self, from: u16, to: u16, way: &mut Vec<(u16, Position)>) -> bool {
        if from == to {
            return true;
        }
        if way.iter().any(|(zone, _)| *zone == from) {
            return false;
        }
        let Ok(loaded) = self.zone(from) else {
            return false;
        };
        let saved_door = loaded.door;
        let exits: Vec<(u16, Position)> = loaded
            .state
            .hotspots
            .iter()
            .filter(|hotspot| hotspot.kind == hotspot_kind::DOOR_IN)
            .filter_map(|hotspot| {
                let next = hotspot.argument.filter(|&zone| is_set(zone))?;
                let cell = Position {
                    x: usize::from(hotspot.x),
                    y: usize::from(hotspot.y),
                };
                Some((next, cell))
            })
            .collect();
        for (next, cell) in exits {
            way.push((from, saved_door.unwrap_or(cell)));
            if self.find_way(next, to, way) {
                return true;
            }
            way.pop();
        }
        false
    }
}

fn read_placement(input: &mut Reader<'_>) -> Result<PlacedCharacter, WorldFileError> {
    let character = input.option()?;
    let x = usize::from(input.word()?);
    let y = usize::from(input.word()?);
    let damage = input.word()?;
    let enabled = input.flag()?;
    input.word()?;
    let shot_x = usize::from(input.word()?);
    let shot_y = usize::from(input.word()?);
    let counter = input.word()?;
    let rolling = input.flag()?;
    let retreating = input.flag()?;
    input.word()?;
    let dx = i32::from(input.signed()?);
    let dy = i32::from(input.signed()?);
    let ticks = input.word()?;
    let roll_frame = input.word()?;
    Ok(PlacedCharacter {
        character,
        position: Position { x, y },
        enabled,
        damage,
        shot: Shot {
            position: Position {
                x: shot_x,
                y: shot_y,
            },
            dx,
            dy,
            ticks,
        },
        counter,
        retreating,
        rolling,
        roll_frame,
    })
}

/// The difficulty list after a load: `count` entries of `sum / count`.
fn difficulty_list(played: Duration, count: i16, sum: i16) -> ScoreRecord {
    let (count, sum) = if count > 0 && sum > 0 {
        let count = count.cast_unsigned();
        (count, count.wrapping_mul(sum.cast_unsigned() / count))
    } else {
        (0, 0)
    };
    ScoreRecord {
        played,
        difficulty_count: count,
        difficulty_sum: sum,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::CRand;

    #[test]
    fn a_file_without_the_header_is_not_a_world() {
        let game = crate::test_game::game();
        let random = Random::from(CRand::new(1));
        assert_eq!(
            load(b"INDYSAV43rest", &game, random.clone()),
            Err(WorldFileError::NotAWorld)
        );
        assert_eq!(load(b"INDY", &game, random), Err(WorldFileError::NotAWorld));
    }

    #[test]
    fn a_disabled_action_is_written_as_done() {
        let game = crate::test_game::game();
        let mut state = ZoneState::new(&game, 0, &ZoneChanges::default()).expect("a zone");
        state.actions_enabled = vec![true, false];
        let mut out = Writer { bytes: Vec::new() };
        write_zone(&mut out, &state, Position { x: 0, y: 0 }, true);
        assert_eq!(out.bytes[out.bytes.len() - 4..], [0, 0, 1, 0]);
    }

    #[test]
    fn the_difficulty_list_keeps_count_entries_of_the_mean() {
        let played = Duration::from_secs(7);
        let list = difficulty_list(played, 3, 100);
        assert_eq!((list.difficulty_count, list.difficulty_sum), (3, 99));
        assert_eq!(list.played, played);
        let empty = difficulty_list(played, 3, 0);
        assert_eq!((empty.difficulty_count, empty.difficulty_sum), (0, 0));
        let negative = difficulty_list(played, -1, 50);
        assert_eq!((negative.difficulty_count, negative.difficulty_sum), (0, 0));
    }
}
