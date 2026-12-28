//! The world files of Yoda Stories (writer 0x41F690, reader 0x420110). The parts are those
//! of Indiana Jones, with these differences:
//!
//! - Most counts, flags and places have 32 bits. All numbers are little-endian.
//! - After the seed: the planet, 1 when the hero is on Dagobah, and the two puzzle lists.
//! - The four cells of Dagobah and their zones come before the 100 cells of the planet.
//! - A cell has 42 bytes ([`write_cell`]), a hotspot has its kind and its place too, because
//!   a character that dies can leave an item in a new hotspot, and a placed character has
//!   92 bytes ([`write_placement`]).
//! - The charge of the weapon in the hand and of the three weapons that can become empty.
//! - The goal puzzle, two times, at the end.
//!
//! The layout comes from the program. No file of the original was compared.

use super::{
    CELL_PIXELS, Loader, Reader, WorldFileError, Writer, difficulty_list, doors, is_set,
    option_word,
};
use crate::controls::{Heading, Pose};
use crate::generator::{self, CELLS, Point};
use crate::score::ScoreRecord;
use crate::state::GameState;
use crate::world::{
    DEFAULT_DIFFICULTY, Health, Hero, PlacedCharacter, Position, Shot, World, WorldMap, WorldParts,
    ZoneChanges, ZoneState,
};
use crate::yoda::{
    Chain, CharacterMind, DAGOBAH, PLANETS, YodaMap, YodaState, dagobah_cells, weapon,
};
use da_formats::GameData;
use da_formats::zone_extras::{CharacterPlacement, Hotspot, WAY_POINT_COUNT};
use std::time::Duration;

pub(super) const HEADER: &[u8; 9] = b"YODASAV44";

impl Writer {
    fn long(&mut self, value: impl Into<i32>) {
        self.bytes(&value.into().to_le_bytes());
    }

    fn long_count(&mut self, count: usize) {
        self.long(i32::try_from(count).unwrap_or(i32::MAX));
    }

    fn puzzles(&mut self, puzzles: &[Option<u16>]) {
        self.count(puzzles.len());
        for &puzzle in puzzles {
            self.option(puzzle);
        }
    }
}

pub(super) fn save(state: &GameState, game: &GameData) -> Option<Vec<u8>> {
    let parts = state.world.to_parts();
    let map = parts.map.as_ref()?;
    let yoda_map = map.yoda.as_ref()?;
    let yoda = parts.yoda.as_ref()?;
    let dagobah = if yoda_map.on_dagobah {
        DAGOBAH.map(|(point, _)| map.cells[point.index()])
    } else {
        yoda_map.dagobah
    };
    let mut out = Writer::default();
    out.bytes(HEADER);
    out.long(map.seed);
    out.long(yoda_map.planet);
    out.long(yoda_map.on_dagobah);
    out.puzzles(&map.gate_puzzles);
    out.puzzles(&yoda_map.second_puzzles);
    // The original counts the cells of Dagobah from (0, 0) while the hero is on the planet.
    let first = if yoda_map.on_dagobah { 4 } else { 0 };
    let places = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| (first + x, first + y));
    write_cells(&mut out, game, &parts, &dagobah, |index| places[index])?;
    write_cells(&mut out, game, &parts, map.planet_cells(), |index| {
        let Point { x, y } = Point::from_index(index);
        (x, y)
    })?;
    out.long_count(parts.inventory.len());
    for &item in &parts.inventory {
        out.word(item);
    }
    out.word(parts.zone);
    out.long_count(map.current.x);
    out.long_count(map.current.y);
    out.option(parts.weapon);
    if parts.weapon.is_some() {
        let charge = state.world.weapon_charge(game).map_or(0, |(left, _)| left);
        out.word(charge);
    }
    for item in weapon::SAVED {
        out.word(yoda.charges.get(&item).copied().unwrap_or(0));
    }
    out.long_count(parts.hero.position.x * CELL_PIXELS);
    out.long_count(parts.hero.position.y * CELL_PIXELS);
    out.long(parts.health.points);
    out.long(parts.health.level);
    out.long(parts.difficulty);
    out.long(i32::try_from(parts.score.played.as_secs()).unwrap_or(i32::MAX));
    out.long(map.score_weight);
    out.word(parts.score.difficulty_count);
    out.word(parts.score.difficulty_sum);
    out.long(map.goal);
    out.long(map.goal);
    Some(out.bytes)
}

/// The cells, and then the zones behind them. `place` gives the x and the y that the file
/// has for a cell with a zone.
fn write_cells(
    out: &mut Writer,
    game: &GameData,
    parts: &WorldParts,
    cells: &[generator::Cell],
    place: impl Fn(usize) -> (usize, usize),
) -> Option<()> {
    for cell in cells {
        write_cell(out, cell);
    }
    for (index, cell) in cells.iter().enumerate() {
        let Some(zone) = cell.zone.filter(|&zone| is_set(zone)) else {
            continue;
        };
        let (x, y) = place(index);
        out.long_count(y);
        out.long_count(x);
        write_tree(out, game, parts, zone, cell.visited, &mut Vec::new())?;
    }
    out.long(-1);
    out.long(-1);
    Some(())
}

/// The kind of an empty cell.
const NO_KIND: u16 = 0;

fn write_cell(out: &mut Writer, cell: &generator::Cell) {
    let gate = |gate: Option<usize>| gate.and_then(|gate| u16::try_from(gate).ok());
    for flag in [
        cell.visited,
        cell.solved,
        cell.second_solved,
        cell.finished,
        cell.second_finished,
    ] {
        out.long(flag);
    }
    for word in [
        cell.zone,
        gate(cell.gate),
        cell.needed_item,
        cell.given_item,
        gate(cell.second_gate),
        cell.second_needed_item,
        cell.second_given_item,
        cell.hotspot_item,
    ] {
        out.option(word);
    }
    out.long(cell.kind.unwrap_or(NO_KIND));
    out.word(match cell.chain {
        Some(Chain::First) => 1,
        Some(Chain::Second) => 0,
        None => option_word(None),
    });
}

/// 0x427260.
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
    out.long(visited);
    write_zone(out, game, zone, &state, visited);
    path.push(zone);
    for next in doors(&state.hotspots) {
        if !path.contains(&next) {
            write_tree(out, game, parts, next, visited, path)?;
        }
    }
    path.pop();
    Some(())
}

/// 0x423080.
fn write_zone(out: &mut Writer, game: &GameData, zone: u16, state: &ZoneState, visited: bool) {
    let extras = game.zone_extras.get(usize::from(zone));
    if visited {
        out.long(state.counter);
        out.long(state.random);
        out.long_count(state.door.x);
        out.long_count(state.door.y);
        out.word(state.sector_counter.cast_unsigned());
        out.word(extras.map_or(0, |extras| extras.planet));
        for &tile in state.zone.cells.iter().flatten() {
            out.option(tile);
        }
    }
    out.long(state.set_up);
    out.long_count(state.hotspots.len());
    for hotspot in &state.hotspots {
        out.word(hotspot.enabled);
        out.option(hotspot.argument);
        out.long(i32::try_from(hotspot.kind).unwrap_or(-1));
        out.word(hotspot.x);
        out.word(hotspot.y);
    }
    if visited {
        out.long_count(state.characters.len());
        for (index, placed) in state.characters.iter().enumerate() {
            let placement = extras
                .and_then(|extras| extras.characters.get(index))
                .copied()
                .unwrap_or_default();
            write_placement(out, placed, &placement);
        }
        out.long_count(state.actions_enabled.len());
        for &enabled in &state.actions_enabled {
            out.long(!enabled);
        }
    }
}

/// The two 0 fields have values that no code of the engine reads.
fn write_placement(out: &mut Writer, placed: &PlacedCharacter, placement: &CharacterPlacement) {
    let short = |value: i32| i16::try_from(value).unwrap_or(-1).cast_unsigned();
    out.option(placed.character);
    out.count(placed.position.x);
    out.count(placed.position.y);
    out.word(placed.damage);
    out.long(placed.enabled);
    out.word(placed.mind.approach);
    out.count(placed.shot.position.x);
    out.count(placed.shot.position.y);
    out.word(placed.counter);
    out.long(placed.rolling);
    out.long(placed.retreating);
    out.long(0);
    out.word(short(placed.shot.dx));
    out.word(short(placed.shot.dy));
    out.word(placed.shot.ticks);
    out.word(placed.mind.index.cast_unsigned());
    out.word(0);
    out.word(placement.item_plus_one.cast_unsigned());
    out.long(0);
    out.long(placed.mind.first_draw);
    out.long(i32::try_from(placement.drops_item).unwrap_or(1));
    out.word(placed.mind.wait.cast_unsigned());
    out.word(placed.mind.heading.cast_unsigned());
    for point in placement.way_points {
        let [x, y] = point.map_or([-1, -1], |(x, y)| [i32::from(x), i32::from(y)]);
        out.long(x);
        out.long(y);
    }
}

impl Reader<'_> {
    fn long(&mut self) -> Result<i32, WorldFileError> {
        self.take::<4>().map(i32::from_le_bytes)
    }

    fn long_as<T: TryFrom<i32>>(&mut self, what: &'static str) -> Result<T, WorldFileError> {
        T::try_from(self.long()?).map_err(|_| WorldFileError::Unknown(what))
    }

    /// A count: a negative one is 0.
    fn long_count(&mut self) -> Result<usize, WorldFileError> {
        Ok(usize::try_from(self.long()?).unwrap_or(0))
    }

    fn long_flag(&mut self) -> Result<bool, WorldFileError> {
        Ok(self.long()? != 0)
    }

    fn puzzles(&mut self) -> Result<Vec<Option<u16>>, WorldFileError> {
        (0..self.count()?).map(|_| self.option()).collect()
    }

    fn cells(&mut self, count: usize) -> Result<Vec<generator::Cell>, WorldFileError> {
        (0..count).map(|_| self.yoda_cell()).collect()
    }

    fn yoda_cell(&mut self) -> Result<generator::Cell, WorldFileError> {
        let visited = self.long_flag()?;
        let solved = self.long_flag()?;
        let second_solved = self.long_flag()?;
        let finished = self.long_flag()?;
        let second_finished = self.long_flag()?;
        let zone = self.option()?;
        Ok(generator::Cell {
            visited,
            solved,
            second_solved,
            finished,
            second_finished,
            zone,
            has_zone_pointer: zone.is_some(),
            gate: self.option()?.map(usize::from),
            needed_item: self.option()?,
            given_item: self.option()?,
            second_gate: self.option()?.map(usize::from),
            second_needed_item: self.option()?,
            second_given_item: self.option()?,
            hotspot_item: self.option()?,
            kind: Some(self.long_as("cell kind")?).filter(|&kind| kind != NO_KIND),
            chain: match self.option()? {
                Some(1) => Some(Chain::First),
                Some(_) => Some(Chain::Second),
                None => None,
            },
        })
    }

    fn placement(&mut self) -> Result<PlacedCharacter, WorldFileError> {
        let character = self.option()?;
        let position = Position {
            x: usize::from(self.word()?),
            y: usize::from(self.word()?),
        };
        let damage = self.word()?;
        let enabled = self.long_flag()?;
        let approach = self.word()?;
        let shot_position = Position {
            x: usize::from(self.word()?),
            y: usize::from(self.word()?),
        };
        let counter = self.word()?;
        let rolling = self.long_flag()?;
        let retreating = self.long_flag()?;
        self.long()?;
        let dx = i32::from(self.signed()?);
        let dy = i32::from(self.signed()?);
        let ticks = self.word()?;
        let index = self.signed()?;
        self.word()?;
        self.word()?;
        self.long()?;
        let first_draw = self.long_flag()?;
        self.long()?;
        let wait = self.signed()?;
        let heading = self.signed()?;
        for _ in 0..WAY_POINT_COUNT * 2 {
            self.long()?;
        }
        Ok(PlacedCharacter {
            character,
            position,
            enabled,
            damage,
            shot: Shot {
                position: shot_position,
                dx,
                dy,
                ticks,
            },
            counter,
            retreating,
            rolling,
            roll_frame: 0,
            mind: CharacterMind {
                approach,
                wait,
                heading,
                first_draw,
                index,
            },
        })
    }
}

impl Loader<'_> {
    #[expect(clippy::too_many_lines, reason = "the fields in the order of the file")]
    pub(super) fn yoda_world(&mut self) -> Result<World, WorldFileError> {
        let seed = self.input.long()?;
        let planet = self.input.long_as("planet")?;
        if !PLANETS.contains(&planet) {
            return Err(WorldFileError::Unknown("planet"));
        }
        let on_dagobah = self.input.long_flag()?;
        let gate_puzzles = self.input.puzzles()?;
        let second_puzzles = self.input.puzzles()?;
        let dagobah: [generator::Cell; 4] = self.yoda_cells()?;
        let planet_cells: [generator::Cell; CELLS] = self.yoda_cells()?;
        let cells = if on_dagobah {
            dagobah_cells(&planet_cells, &dagobah)
        } else {
            planet_cells
        };
        let inventory = (0..self.input.long_count()?)
            .map(|_| self.input.word())
            .collect::<Result<Vec<u16>, _>>()?;
        let zone = self.input.word()?;
        let current = Point {
            x: self.input.long_count()?,
            y: self.input.long_count()?,
        };
        if current.x >= generator::SIDE || current.y >= generator::SIDE {
            return Err(WorldFileError::Unknown("cell"));
        }
        let weapon = self.input.option()?;
        let charge = weapon.map(|_| self.input.word()).transpose()?;
        let mut yoda = YodaState::default();
        for item in weapon::SAVED {
            let charge = self.input.word()?;
            if charge > 0 {
                yoda.charges.insert(item, charge);
            }
        }
        if let (Some(number), Some(charge)) = (weapon, charge) {
            let item = self
                .game
                .characters
                .get(&number)
                .ok_or(WorldFileError::Unknown("weapon"))?
                .frames[da_formats::character::ITEM_FRAME];
            if let Some(item) = item.filter(|&item| !weapon::is_saber(item)) {
                yoda.charges.insert(item, charge);
            }
        }
        let position = Position {
            x: self.input.long_count()? / CELL_PIXELS,
            y: self.input.long_count()? / CELL_PIXELS,
        };
        let health = Health {
            points: self.input.long_as("health")?,
            level: self.input.long_as("health")?,
        };
        let difficulty = self
            .input
            .long_as("difficulty")
            .unwrap_or(DEFAULT_DIFFICULTY);
        let played = Duration::from_secs(u64::try_from(self.input.long()?).unwrap_or(0));
        let score_weight = self.input.long_as("score weight")?;
        let score: ScoreRecord =
            difficulty_list(played, self.input.signed()?, self.input.signed()?);
        let goal: u16 = self.input.long_as("goal")?;
        self.input.long()?;
        for cell in &cells {
            if let Some(zone) = cell.zone
                && !cell.visited
            {
                self.draw_items(zone)?;
            }
        }
        self.zone(zone)?;
        World::from_parts(WorldParts {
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
            zones: std::mem::take(&mut self.zones),
            zone_changes: ZoneChanges::default(),
            map: Some(WorldMap {
                seed,
                cells,
                current,
                goal,
                goal_item: self.game.puzzles.get(&goal).map(|puzzle| puzzle.item),
                gate_puzzles,
                score_weight,
                yoda: Some(YodaMap {
                    planet,
                    second_puzzles,
                    on_dagobah,
                    dagobah,
                    planet_cells: planet_cells.to_vec(),
                }),
            }),
            overlays: Vec::new(),
            score,
            yoda: Some(yoda),
        })
        .ok_or(WorldFileError::Unknown("zone"))
    }

    /// The cells and their zone trees.
    fn yoda_cells<const COUNT: usize>(
        &mut self,
    ) -> Result<[generator::Cell; COUNT], WorldFileError> {
        let cells = self.input.cells(COUNT)?;
        loop {
            let y = self.input.long()?;
            let x = self.input.long()?;
            if (x, y) == (-1, -1) {
                break;
            }
            let zone = self.input.word()?;
            let visited = self.input.long_flag()?;
            self.yoda_tree(zone, visited, 0)?;
        }
        cells.try_into().map_err(|_| WorldFileError::Truncated)
    }

    /// 0x427300.
    fn yoda_tree(&mut self, zone: u16, visited: bool, depth: usize) -> Result<(), WorldFileError> {
        if depth > self.game.zones.len() {
            return Err(WorldFileError::EndlessDoors);
        }
        self.read_yoda_zone(zone, visited)?;
        for door in doors(&self.zone(zone)?.hotspots) {
            let next = self.input.word()?;
            let next_visited = self.input.long_flag()?;
            if next != door {
                break;
            }
            self.yoda_tree(door, next_visited, depth + 1)?;
        }
        Ok(())
    }

    /// 0x422D20.
    fn read_yoda_zone(&mut self, zone: u16, visited: bool) -> Result<(), WorldFileError> {
        self.zone(zone)?;
        let input = &mut self.input;
        let Some(state) = self.zones.get_mut(&zone) else {
            return Err(WorldFileError::Unknown("zone"));
        };
        if visited {
            state.counter = input.long_as("counter")?;
            state.random = input.long_as("random value")?;
            state.door = Position {
                x: input.long_count()?,
                y: input.long_count()?,
            };
            state.sector_counter = input.signed()?;
            input.word()?;
            for tile in state.zone.cells.iter_mut().flatten() {
                *tile = input.option()?;
            }
        }
        state.set_up = input.long_flag()?;
        for index in 0..input.long_count()? {
            let enabled = input.word()?;
            let argument = input.option()?;
            let hotspot = Hotspot {
                kind: input.long_as("hotspot")?,
                x: input.word()?,
                y: input.word()?,
                enabled,
                argument,
            };
            match state.hotspots.get_mut(index) {
                Some(slot) => *slot = hotspot,
                None => state.hotspots.push(hotspot),
            }
        }
        if visited {
            for index in 0..input.long_count()? {
                let placed = input.placement()?;
                if let Some(slot) = state.characters.get_mut(index) {
                    *slot = placed;
                }
            }
            for index in 0..input.long_count()? {
                let enabled = input.long()? == 0;
                if let Some(slot) = state.actions_enabled.get_mut(index) {
                    *slot = enabled;
                }
            }
        }
        Ok(())
    }
}
