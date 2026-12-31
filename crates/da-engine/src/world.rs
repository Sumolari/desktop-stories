use std::borrow::Cow;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::sync::Arc;

use da_formats::character::{CharacterKind, ITEM_FRAME};
use da_formats::tile::flags;
use da_formats::zone::Zone;
use da_formats::zone_extras::{Hotspot, hotspot_kind};
use da_formats::{GameData, GameKind};

use crate::attack::{self, Swing};
use crate::characters;
use crate::controls::{CELL, Heading, Point, Pose, view_origin};
use crate::generator;
use crate::rules::Rules;
use crate::scene::Sprite;
use crate::score::ScoreRecord;
use crate::state::Event;
use crate::yoda::{self, CharacterMind, YodaMap, YodaState};

mod side_zones;
pub use side_zones::SideZones;

/// Frames of a character, as seen on the hero frame sheet: rows of 8, where row 0 is
/// standing and rows 1 and 2 are the two walking steps. Each column is a direction (see
/// [`Heading::frame_column`]); the hero data repeats the frames of up, down, left and
/// right in the diagonal columns.
const FRAMES_PER_ROW: usize = 8;
/// The layer of the ground.
pub(crate) const FLOOR_LAYER: usize = 0;
/// The layer of walls, objects, items and characters. Floors are below it, roofs above
/// it.
pub const OBJECT_LAYER: usize = 1;
/// The zone pixel 16 pixels right of and below the top left pixel of the cell at `x` `y`.
#[must_use]
pub(crate) fn cell_center(x: i32, y: i32) -> Point {
    Point {
        x: x.saturating_mul(CELL) + CELL / 2,
        y: y.saturating_mul(CELL) + CELL / 2,
    }
}

/// A cell coordinate for [`cell_center`].
pub(crate) fn cell_number(cell: usize) -> i32 {
    i32::try_from(cell).unwrap_or(i32::MAX)
}

/// After a push the hero goes into the cell of the object, unless a hotspot is there
/// that is not of this kind. The walk code of the original game also ignores it. Its
/// meaning is not known.
const HOTSPOT_KIND_HERO_CAN_ENTER: u32 = 12;
/// The zone kind of a room: a step out of it is not possible (`seg3:0x17AA`).
pub const ROOM_KIND: u16 = 8;
/// The kind of the world cell at the far end of a tunnel or a vehicle.
const FAR_END_KIND: u16 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Position {
    pub x: usize,
    pub y: usize,
}

impl Position {
    pub(crate) fn neighbour(self, direction: Direction) -> Option<Self> {
        let Self { x, y } = self;
        Some(match direction {
            Direction::Up => Self {
                x,
                y: y.checked_sub(1)?,
            },
            Direction::Down => Self { x, y: y + 1 },
            Direction::Left => Self {
                x: x.checked_sub(1)?,
                y,
            },
            Direction::Right => Self { x: x + 1, y },
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hero {
    pub position: Position,
    /// The direction of the walk and of an attack (see [`crate::controls`]).
    pub heading: Heading,
    /// The frame that the hero shows.
    pub pose: Pose,
    /// Scripts hide the hero during animations, for example in a vehicle.
    pub visible: bool,
}

/// The result of [`World::walk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Moved,
    /// The hero moved and pulled an object behind it into the cell that it left.
    Pulled(Push),
    /// An object is in the way, or a step out of the zone goes to a corner, or the game
    /// has no world map.
    Blocked,
    /// The hero went through a door into another zone, or back out of it.
    ChangedZone,
    /// The hero walked over the edge of the zone into the zone of the next world cell.
    /// `side` is the direction of that cell: after a diagonal step it is not the heading
    /// of the walk.
    CrossedEdge {
        side: Heading,
    },
    /// The hero cannot go over the edge of the zone: the original plays `NOGO.WAV`.
    NoGo,
    /// The hero went onto a teleporter (`seg4:0x807E`). There is no pull and no found item.
    Teleporter,
    /// The hero went onto a cell with an item hotspot, and found its item.
    FoundItem {
        item: u16,
        at: Position,
    },
}

/// The result of [`World::character_bump`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterBump {
    /// An enemy frame. The original plays `INDYHURT.WAV`, then damages the hero by the
    /// damage of the character of the first placement at the cell. There is no damage
    /// when no living character is placed there.
    Enemy { damage: Option<u16> },
    /// Another character frame: the character talks (`crate::talk`).
    Other,
}

/// The result of [`World::push`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Push {
    pub from: Position,
    pub to: Position,
    /// The hero goes into the cell that the object left: the cell has no hotspot, or one
    /// of kind 12 (`seg4:0x8541`). The caller moves the hero, after the item hotspot pass.
    pub hero_follows: bool,
}

/// The difficulty of the original when its settings do not have one (`Difficulty` in
/// section `OPTIONS`).
pub const DEFAULT_DIFFICULTY: u16 = 50;
/// The damage formula divides by 100 / difficulty, so the engine keeps the difficulty in
/// 1..=100, the range of the scroll bar of the difficulty dialog (`seg4:0xD719`).
pub const MIN_DIFFICULTY: u16 = 1;
pub const MAX_DIFFICULTY: u16 = 100;

/// The zone kinds in which the arrows of the main window stay unlit (`seg5:0x930`).
const NO_ARROW_KINDS: [u16; 4] = [8, 9, 13, 14];

/// The neighbor cells of the current world cell that have a zone: the lit arrows of the
/// main window.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the 4 independent bits of the original, one for each arrow"
)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Neighbors {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
}

impl World {
    /// The neighbors of the current world cell that have a zone (`seg5:0x930`); none
    /// without a world map or in a zone of kind 8, 9, 13 or 14.
    #[must_use]
    pub fn neighbors(&self) -> Neighbors {
        let Some(map) = &self.map else {
            return Neighbors::default();
        };
        if NO_ARROW_KINDS.contains(&self.current_zone().kind) {
            return Neighbors::default();
        }
        let generator::Point { x, y } = map.current;
        let has_zone = |x: Option<usize>, y: Option<usize>| {
            x.zip(y)
                .filter(|&(x, y)| x < generator::SIDE && y < generator::SIDE)
                .is_some_and(|(x, y)| map.cells[generator::Point { x, y }.index()].zone.is_some())
        };
        Neighbors {
            up: has_zone(Some(x), y.checked_sub(1)),
            down: has_zone(Some(x), y.checked_add(1)),
            left: has_zone(x.checked_sub(1), Some(y)),
            right: has_zone(x.checked_add(1), Some(y)),
        }
    }
}

/// The damage of the hero, in the two values that the original keeps: `points` (1 to 100)
/// and `level` (1 to 3). The start is level 1 with 1 point. The original changes them only
/// as [`Health::change`] does, so `points` can go out of 1..=100 after a very large change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Health {
    pub level: i16,
    pub points: i16,
}

impl Health {
    pub const FULL: Self = Self {
        level: 1,
        points: 1,
    };

    /// The value that the "health below" condition compares: 300 at the start, 1 at
    /// the most damage.
    #[must_use]
    pub const fn value(self) -> i16 {
        401_i16
            .wrapping_sub(self.level.wrapping_mul(100))
            .wrapping_sub(self.points)
    }

    /// At the most damage, the original ends the game as lost.
    #[must_use]
    pub const fn is_dead(self) -> bool {
        self.points > 99 && self.level >= 3
    }

    /// A positive `amount` heals. A negative `amount` damages, divided by
    /// 100 / `difficulty` and at least 1.
    fn change(&mut self, amount: i16, difficulty: u16) {
        if amount < 0 {
            let divisor =
                100 / i16::try_from(difficulty.clamp(MIN_DIFFICULTY, MAX_DIFFICULTY)).unwrap_or(1);
            self.points = self
                .points
                .wrapping_add((amount / divisor).unsigned_abs().max(1).cast_signed());
            if self.points > 100 {
                self.points -= 100;
                self.level += 1;
                if self.level > 3 {
                    *self = Self {
                        level: 3,
                        points: 100,
                    };
                }
            }
        } else {
            self.points = self.points.wrapping_sub(amount);
            if self.points < 1 {
                self.points += 100;
                self.level -= 1;
                if self.level < 1 {
                    *self = Self::FULL;
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameEnd {
    Won,
    Lost,
}

/// A character placed in a zone (`ZAUX`), with the state that the original keeps for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedCharacter {
    /// Number of an entry in the `CHAR` section. `None` after the character died.
    pub character: Option<u16>,
    pub position: Position,
    /// Every placed character starts enabled. A disabled one does not move, and the zone
    /// entry does not put it on the zone.
    pub enabled: bool,
    /// Damage that the character has taken.
    pub damage: u16,
    /// The shot of a character with a weapon. A rolling rock (movement 5) keeps its start
    /// cell here instead.
    pub shot: Shot,
    /// Movement 1: ticks of attack or of retreat, and hits on the hero.
    pub counter: u16,
    /// Movement 1: the character moves away from the hero or at random.
    pub retreating: bool,
    /// Movement 5: `false` after the rock stopped, so that it starts again from its start
    /// cell.
    pub rolling: bool,
    /// Movement 5: the frame of the rolling rock, 0 to 3.
    pub roll_frame: u16,
    /// Yoda Stories only.
    pub mind: CharacterMind,
}

/// A shot flies one cell in each tick, in the direction (`dx`, `dy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shot {
    pub position: Position,
    pub dx: i32,
    pub dy: i32,
    /// Ticks since the shot started; 0 when there is no shot.
    pub ticks: u16,
}

impl Shot {
    pub(crate) const NONE: Self = Self {
        position: Position { x: 0, y: 0 },
        dx: 0,
        dy: 0,
        ticks: 0,
    };
}

/// The changes that a generated world makes to the zone data (see
/// [`crate::generator::ZoneMemory`]). A zone uses them when the hero enters it the first
/// time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZoneChanges {
    /// The hotspots of the zones whose hotspots changed, by zone number.
    pub hotspots: BTreeMap<u16, Vec<Hotspot>>,
    /// Item tiles on the object layer: (zone, x, y) to tile.
    pub object_tiles: BTreeMap<(u16, u16, u16), u16>,
}

/// The map of a generated world in play: its cells, the current cell and the goal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldMap {
    /// The seed that made the world.
    pub seed: i32,
    /// Row by row from the top left.
    pub cells: [generator::Cell; generator::CELLS],
    /// The cell of the current zone (game `+0xC28`, `+0xC2A`).
    pub current: generator::Point,
    pub goal: u16,
    pub goal_item: Option<u16>,
    /// The puzzle of each gate, in gate order, then the goal (game `+0x132`).
    pub gate_puzzles: Vec<Option<u16>>,
    /// See [`generator::GeneratedWorld::score_weight`].
    pub score_weight: u16,
    /// `None` in Indiana Jones.
    pub yoda: Option<YodaMap>,
}

impl WorldMap {
    /// The map at the start of a game in `world`: the current cell is the center, or the
    /// start cell of Dagobah.
    #[must_use]
    pub fn new(world: &generator::GeneratedWorld) -> Self {
        Self {
            seed: world.seed,
            cells: world.cells,
            current: match world.yoda {
                Some(_) => yoda::DAGOBAH_START,
                None => world.center,
            },
            goal: world.goal,
            goal_item: world.goal_item,
            gate_puzzles: world.gate_puzzles.clone(),
            score_weight: world.score_weight,
            yoda: world.yoda.clone(),
        }
    }

    #[must_use]
    pub fn current_cell(&self) -> &generator::Cell {
        &self.cells[self.current.index()]
    }

    pub fn current_cell_mut(&mut self) -> &mut generator::Cell {
        &mut self.cells[self.current.index()]
    }
}

/// A zone as it is now: scripts change its tiles and turn its hotspots and actions
/// on and off. The values stay when the hero leaves and comes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneState {
    pub zone: Zone,
    pub hotspots: Vec<Hotspot>,
    /// One entry for each action of the zone in `ACTN`.
    pub actions_enabled: Vec<bool>,
    /// In the order of `ZAUX`; scripts use the index.
    pub characters: Vec<PlacedCharacter>,
    /// Set and tested by scripts.
    pub counter: i16,
    /// Yoda Stories only: a counter that the zones of one world cell share. A door takes it
    /// to the other zone.
    pub sector_counter: i16,
    /// The last value of the `roll random` instruction.
    pub random: i16,
    /// True after the first visit has started.
    pub set_up: bool,
    /// The cell of the last door in that the hero took out of this zone: a door out back
    /// into the zone puts him there (`+0x7FE`, `+0x800`).
    pub door: Position,
}

impl ZoneState {
    pub(crate) fn new(game: &GameData, number: u16, changes: &ZoneChanges) -> Option<Self> {
        let mut zone = game.zones.get(usize::from(number))?.clone();
        for (&(_, x, y), &tile) in changes
            .object_tiles
            .range((number, 0, 0)..=(number, u16::MAX, u16::MAX))
        {
            let index = usize::from(y) * zone.width + usize::from(x);
            if usize::from(x) < zone.width
                && let Some(cell) = zone.cells.get_mut(index)
            {
                cell[OBJECT_LAYER] = Some(tile);
            }
        }
        let hotspots = changes
            .hotspots
            .get(&number)
            .or_else(|| game.hotspots.get(&number))
            .cloned()
            .unwrap_or_default();
        Some(Self {
            zone,
            hotspots,
            actions_enabled: vec![true; game.actions.get(&number).map_or(0, Vec::len)],
            characters: game
                .zone_extras
                .get(usize::from(number))
                .map_or_else(Vec::new, |extras| {
                    extras
                        .characters
                        .iter()
                        .map(|placement| PlacedCharacter {
                            character: Some(placement.character),
                            position: Position {
                                x: usize::from(placement.x),
                                y: usize::from(placement.y),
                            },
                            enabled: true,
                            damage: 0,
                            shot: Shot::NONE,
                            counter: 0,
                            retreating: false,
                            rolling: false,
                            roll_frame: 0,
                            mind: CharacterMind::default(),
                        })
                        .collect()
                }),
            counter: 0,
            sector_counter: -1,
            random: -1,
            set_up: false,
            door: Position { x: 0, y: 0 },
        })
    }

    /// The tile on a layer of a cell, or `None` if the cell is outside the zone or the
    /// layer is empty.
    #[must_use]
    pub fn tile(&self, position: Position, layer: usize) -> Option<u16> {
        *self.zone.cell(position.x, position.y)?.get(layer)?
    }

    /// Changes the tile on a layer of a cell. Does nothing outside the zone.
    pub fn set_tile(&mut self, position: Position, layer: usize, tile: Option<u16>) {
        if position.x >= self.zone.width {
            return;
        }
        if let Some(slot) = self
            .zone
            .cells
            .get_mut(position.y * self.zone.width + position.x)
            .and_then(|cell| cell.get_mut(layer))
        {
            *slot = tile;
        }
    }

    /// `seg5:0x7AE`: puts the item of each enabled item hotspot on the object layer, when
    /// that cell is empty (see [`generator::hotspot_item`]).
    pub(crate) fn draw_hotspot_items(&mut self, game: &GameData) {
        let special_item = Rules::of(game.kind).special_item;
        let mut hotspots = std::mem::take(&mut self.hotspots);
        for hotspot in &mut hotspots {
            if let Some(tile) = generator::hotspot_item(hotspot, special_item) {
                let at = Position {
                    x: usize::from(hotspot.x),
                    y: usize::from(hotspot.y),
                };
                if self.tile(at, OBJECT_LAYER).is_none() {
                    self.set_tile(at, OBJECT_LAYER, Some(tile));
                }
            }
        }
        self.hotspots = hotspots;
    }

    /// Puts the tile of each living, enabled character on the object layer of its cell, as
    /// the original does in each zone entry, after the first checks. The tile is frame 1,
    /// the frame that faces down.
    pub fn place_characters(&mut self, game: &GameData) {
        let placed: Vec<(Position, u16)> = self
            .characters
            .iter()
            .filter(|placed| placed.enabled)
            .filter_map(|placed| {
                let character = game.characters.get(&placed.character?)?;
                Some((
                    placed.position,
                    character.frames[Heading::DOWN.frame_column()]?,
                ))
            })
            .collect();
        for (position, tile) in placed {
            self.set_tile(position, OBJECT_LAYER, Some(tile));
        }
    }

    /// The first enabled hotspot at `position`.
    #[must_use]
    pub fn hotspot_at(&self, position: Position) -> Option<&Hotspot> {
        self.hotspots.iter().find(|hotspot| {
            hotspot.enabled != 0
                && usize::from(hotspot.x) == position.x
                && usize::from(hotspot.y) == position.y
        })
    }

    /// A cell is free when it is inside the zone, no tile on it is an object, and its
    /// object layer is empty or holds a floor tile. Items and characters on the object
    /// layer block too: the pick-up scripts test "bump into" an item tile.
    #[must_use]
    pub fn is_free(&self, game: &GameData, position: Position) -> bool {
        let Some(cell) = self.zone.cell(position.x, position.y) else {
            return false;
        };
        let flags_of = |tile: u16| game.tiles.get(usize::from(tile)).map(|tile| tile.flags);
        let blocks = |(layer, tile): (usize, &Option<u16>)| {
            tile.is_some_and(|tile| match flags_of(tile) {
                None => true,
                Some(tile_flags) => {
                    tile_flags & flags::OBJECT != 0
                        || (layer == OBJECT_LAYER && tile_flags & flags::FLOOR == 0)
                }
            })
        };
        !cell.iter().enumerate().any(blocks)
    }

    /// The index of the first exit (door out) hotspot.
    fn exit(&self) -> Option<usize> {
        (self.hotspots.iter()).position(|hotspot| hotspot.kind == hotspot_kind::DOOR_OUT)
    }

    /// The zone that the first exit leads back to.
    fn exit_argument(&self) -> Option<u16> {
        self.exit().and_then(|index| self.hotspots[index].argument)
    }

    /// The cell where a door into this zone puts the hero: the exit of the zone if it has
    /// one, else the free cell nearest to its centre.
    #[must_use]
    pub fn arrival(&self, game: &GameData) -> Option<Position> {
        let exit = self
            .hotspots
            .iter()
            .find(|hotspot| hotspot.kind == hotspot_kind::DOOR_OUT);
        if let Some(exit) = exit {
            return Some(Position {
                x: usize::from(exit.x),
                y: usize::from(exit.y),
            });
        }
        let (width, height) = (self.zone.width, self.zone.height);
        (0..height)
            .flat_map(|y| (0..width).map(move |x| Position { x, y }))
            .filter(|&position| self.is_free(game, position))
            .min_by_key(|position| position.x.abs_diff(width / 2) + position.y.abs_diff(height / 2))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    pub zone: u16,
    /// Set by "win game" or "lose game". The next tick ends the game with it.
    pub ending: Option<GameEnd>,
    /// How the game ended, for the "game won" and "game lost" conditions.
    pub ended: Option<GameEnd>,
    pub health: Health,
    /// The number of character ticks, for the characters that move only in odd ones.
    pub character_ticks: u16,
    /// Change it with [`World::set_difficulty`].
    difficulty: u16,
    pub hero: Hero,
    /// The character number of the equipped weapon. Change it with
    /// [`World::equip_weapon`].
    pub weapon: Option<u16>,
    /// The attack in progress.
    pub swing: Option<Swing>,
    /// Item tiles, in the order the hero got them.
    pub inventory: Vec<u16>,
    /// Every zone that the hero has visited, as it is now. Each tick copies the world, and
    /// most zones stay the same, so the copies share them.
    zones: BTreeMap<u16, Arc<ZoneState>>,
    /// The changes of a generated world, for the zones that the hero has not visited yet.
    zone_changes: Arc<ZoneChanges>,
    /// The map of a generated world. `None` for a game that starts in a zone.
    pub map: Option<WorldMap>,
    /// Tiles that scripts drew on the screen with "draw tile over", in drawing order. The
    /// original draws them into its screen image only, so each one stays until the game
    /// draws its cell again: a redraw instruction or a zone change.
    pub overlays: Vec<(Position, u16)>,
    /// What the score of a won game counts.
    pub score: ScoreRecord,
    /// `None` in Indiana Jones.
    pub yoda: Option<YodaState>,
}

/// A [`World`] as plain data, to save it and load it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldParts {
    pub zone: u16,
    pub ending: Option<GameEnd>,
    pub ended: Option<GameEnd>,
    pub health: Health,
    pub character_ticks: u16,
    pub difficulty: u16,
    pub hero: Hero,
    pub weapon: Option<u16>,
    pub swing: Option<Swing>,
    pub inventory: Vec<u16>,
    pub zones: BTreeMap<u16, ZoneState>,
    pub zone_changes: ZoneChanges,
    pub map: Option<WorldMap>,
    pub overlays: Vec<(Position, u16)>,
    /// What the score of a won game counts.
    pub score: ScoreRecord,
    /// `None` in Indiana Jones.
    pub yoda: Option<YodaState>,
}

impl World {
    #[must_use]
    pub fn to_parts(&self) -> WorldParts {
        let Self {
            zone,
            ending,
            ended,
            health,
            character_ticks,
            difficulty,
            hero,
            weapon,
            swing,
            inventory,
            zones,
            zone_changes,
            map,
            overlays,
            score,
            yoda,
        } = self.clone();
        WorldParts {
            zone,
            ending,
            ended,
            health,
            character_ticks,
            difficulty,
            hero,
            weapon,
            swing,
            inventory,
            zones: zones
                .into_iter()
                .map(|(number, state)| (number, Arc::unwrap_or_clone(state)))
                .collect(),
            zone_changes: Arc::unwrap_or_clone(zone_changes),
            map,
            overlays,
            score,
            yoda,
        }
    }

    /// The world of `parts`, with the difficulty limited as [`World::set_difficulty`]
    /// does. Returns `None` when `parts.zones` has no state for the current zone.
    #[must_use]
    pub fn from_parts(parts: WorldParts) -> Option<Self> {
        let WorldParts {
            zone,
            ending,
            ended,
            health,
            character_ticks,
            difficulty,
            hero,
            weapon,
            swing,
            inventory,
            zones,
            zone_changes,
            map,
            overlays,
            score,
            yoda,
        } = parts;
        if !zones.contains_key(&zone) {
            return None;
        }
        let mut world = Self {
            zone,
            ending,
            ended,
            health,
            character_ticks,
            difficulty,
            hero,
            weapon,
            swing,
            inventory,
            zones: zones
                .into_iter()
                .map(|(number, state)| (number, Arc::new(state)))
                .collect(),
            zone_changes: Arc::new(zone_changes),
            map,
            overlays,
            score,
            yoda,
        };
        world.set_difficulty(difficulty);
        Some(world)
    }

    /// Puts the hero in `zone`, at its exit if it has one, else at the free cell
    /// nearest to its centre. Returns `None` if the zone does not exist or has no free cell.
    #[must_use]
    pub fn new(game: &GameData, zone: u16) -> Option<Self> {
        Self::with_changes(game, zone, ZoneChanges::default())
    }

    /// As [`World::new`], in a generated world with these zone changes.
    #[must_use]
    pub fn with_changes(game: &GameData, zone: u16, zone_changes: ZoneChanges) -> Option<Self> {
        let state = ZoneState::new(game, zone, &zone_changes)?;
        let position = state.arrival(game)?;
        Some(Self {
            zone,
            ending: None,
            ended: None,
            health: Health::FULL,
            character_ticks: 0,
            difficulty: DEFAULT_DIFFICULTY,
            hero: Hero {
                position,
                heading: Heading::NONE,
                pose: Pose::default(),
                visible: true,
            },
            weapon: None,
            swing: None,
            inventory: Vec::new(),
            zones: BTreeMap::from([(zone, Arc::new(state))]),
            zone_changes: Arc::new(zone_changes),
            map: None,
            overlays: Vec::new(),
            score: ScoreRecord::default(),
            yoda: (game.kind == GameKind::Yoda).then(YodaState::default),
        })
    }

    #[must_use]
    pub fn zone_state(&self) -> &ZoneState {
        &self.zones[&self.zone]
    }

    /// # Panics
    /// Never: the world makes a state for a zone before the zone becomes the current zone.
    pub fn zone_state_mut(&mut self) -> &mut ZoneState {
        let state = self
            .zones
            .get_mut(&self.zone)
            .expect("the current zone always has a state");
        Arc::make_mut(state)
    }

    #[must_use]
    pub fn current_zone(&self) -> &Zone {
        &self.zone_state().zone
    }

    /// The play-area pixel where a text bubble about the cell at `x` `y` of the current
    /// zone points: 16 pixels right of and below the top left pixel of the cell. The
    /// original takes the cell as it is, also out of the zone.
    #[must_use]
    pub fn cell_anchor(&self, x: i32, y: i32) -> Point {
        let view = view_origin(self.current_zone().width, self.hero.position);
        let zone_pixel = cell_center(x, y);
        Point {
            x: zone_pixel.x - view.x,
            y: zone_pixel.y - view.y,
        }
    }

    /// The anchor (see [`Self::cell_anchor`]) of the hero cell.
    #[must_use]
    pub fn hero_anchor(&self) -> Point {
        let Position { x, y } = self.hero.position;
        self.cell_anchor(cell_number(x), cell_number(y))
    }

    /// A door in (`seg4:0x2F65`) and a tunnel entrance (`seg4:0x2CE8`) call `seg5:0x7AE`
    /// on the target zone when it is not set up. The end of the generator does it only for
    /// the zones of the world cells, so this is the first time for a zone behind a door.
    pub(crate) fn draw_items_before_set_up(&mut self, game: &GameData, zone: u16) {
        let state = match self.zones.entry(zone) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => match ZoneState::new(game, zone, &self.zone_changes) {
                Some(state) => entry.insert(Arc::new(state)),
                None => return,
            },
        };
        if !state.set_up {
            Arc::make_mut(state).draw_hotspot_items(game);
        }
    }

    /// As [`Self::enter`]. A sector counter of 0 or more goes to the new zone, as after a
    /// door and "change zone" of Yoda Stories (0x406970).
    pub(crate) fn enter_with_counter(
        &mut self,
        game: &GameData,
        zone: u16,
        position: Position,
    ) -> bool {
        let counter = self.zone_state().sector_counter;
        let entered = self.enter(game, zone, Some(position));
        if entered && counter >= 0 {
            self.zone_state_mut().sector_counter = counter;
        }
        entered
    }

    /// Makes `zone` the current zone and puts the hero at `position`, or at the arrival cell
    /// of the zone. Returns false (and the hero stays) if the zone does not exist or has
    /// no free cell.
    pub fn enter(&mut self, game: &GameData, zone: u16, position: Option<Position>) -> bool {
        let state = match self.zones.entry(zone) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => match ZoneState::new(game, zone, &self.zone_changes) {
                Some(state) => entry.insert(Arc::new(state)),
                None => return false,
            },
        };
        let Some(position) = position.or_else(|| state.arrival(game)) else {
            return false;
        };
        self.zone = zone;
        self.hero.position = position;
        self.overlays.clear();
        // The zone change animation replaces the timer mode of the swing.
        self.swing = None;
        true
    }

    /// Moves the hero one cell in `heading`, as the original game does (see
    /// [`crate::controls`]). If the object layer of the cell ahead has a tile, the hero
    /// bumps into it and the hotspots of the cell are not used: a door in a wall opens
    /// only after a script removes the wall tile. Else the hero goes onto the cell, shows
    /// the walking frame of `step_counter`, and a hotspot there takes effect. On a cell
    /// without a hotspot and with `pull`, the hero pulls the object behind it.
    pub fn walk(
        &mut self,
        game: &GameData,
        heading: Heading,
        step_counter: u8,
        pull: bool,
    ) -> Step {
        let state = self.zone_state();
        let from = self.hero.position;
        let Some(target) = heading
            .from(from)
            .filter(|target| state.zone.cell(target.x, target.y).is_some())
        else {
            return self.cross_edge(game, heading, step_counter);
        };
        if state.tile(target, OBJECT_LAYER).is_some() {
            return Step::Blocked;
        }
        let found = state.hotspot_at(target).copied();
        if self.yoda.is_some()
            && let Some(hotspot) = found
            && yoda::hero_stays_out_of(hotspot.kind)
        {
            return self.reach_for_item(game, hotspot.kind, heading, target);
        }
        let tunnel = found.filter(|hotspot| {
            hotspot.kind == hotspot_kind::TUNNEL_ENTRANCE
                || hotspot.kind == hotspot_kind::TUNNEL_EXIT
        });
        let hotspot = found.map(|hotspot| (hotspot.kind, hotspot.argument));
        self.hero.position = target;
        self.hero.pose = Pose {
            heading,
            step: step_counter,
        };

        // The original passes the tunnel in the step (`seg4:0x7EE2`), and then ends the
        // step also when it cannot (`seg4:0x7F7C`).
        if let Some(tunnel) = tunnel {
            let passage = self.tunnel_exit(game, tunnel);
            if let Some((zone, _)) = passage
                && tunnel.kind == hotspot_kind::TUNNEL_ENTRANCE
            {
                self.draw_items_before_set_up(game, zone);
            }
            return if passage.is_some_and(|(zone, position)| self.enter(game, zone, Some(position)))
            {
                Step::ChangedZone
            } else {
                Step::Moved
            };
        }
        match hotspot {
            Some((hotspot_kind::DOOR_IN, Some(destination))) => {
                if self.door_in(game, target, destination) {
                    return Step::ChangedZone;
                }
            }
            Some((hotspot_kind::TELEPORTER, _)) => return Step::Teleporter,
            Some((hotspot_kind::DOOR_OUT, Some(back))) => {
                let door = self.zone_now(game, back).map(|state| state.door);
                if let Some(door) = door
                    && self.enter_with_counter(game, back, door)
                {
                    return Step::ChangedZone;
                }
            }
            _ => {}
        }
        let plain_cell = hotspot.is_none_or(|(kind, _)| kind == HOTSPOT_KIND_HERO_CAN_ENTER);
        if pull
            && plain_cell
            && let Some(pulled) = self.pull(game, from, heading)
        {
            return Step::Pulled(pulled);
        }
        match self.find_item(game, target) {
            Some(item) => Step::FoundItem { item, at: target },
            None => Step::Moved,
        }
    }

    /// After a door, "change zone" or the game start (`seg4:0x02B9`), when the original is
    /// not in a replay (`+0x10C6`): in the last row of the world map that has a cell with
    /// the current zone, the first such cell becomes the current cell. A zone that is not
    /// on the map, such as a room, keeps the current cell. The arrival solves the far end of
    /// a tunnel or a vehicle (`seg4:0x0399`; Yoda Stories: 0x402AF0).
    pub(crate) fn find_current_cell(&mut self) {
        let zone = self.zone;
        let Some(map) = &mut self.map else {
            return;
        };
        let found = (0..generator::SIDE).rev().find_map(|y| {
            (0..generator::SIDE)
                .find(|&x| map.cells[generator::Point { x, y }.index()].zone == Some(zone))
                .map(|x| generator::Point { x, y })
        });
        if let Some(cell) = found {
            map.current = cell;
        }
        if map.current_cell().kind == Some(FAR_END_KIND) {
            map.current_cell_mut().solved = true;
        }
    }

    /// A step out of the zone (`seg4:0x77BA` to `seg4:0x7DC2`). The target has exactly one
    /// coordinate out of the zone (`seg3:0x17AA`); then the hero goes into the zone of the
    /// next world cell in that direction, on the opposite edge, with the other coordinate
    /// of the target. In a room (zone kind 8), when the next cell is not on the map or has
    /// no zone, or when the object layer of the arrival cell has a tile, the original plays
    /// `NOGO.WAV`. A step to a corner does nothing. A game without a world map stops the
    /// hero.
    fn cross_edge(&mut self, game: &GameData, heading: Heading, step_counter: u8) -> Step {
        if self.current_zone().kind == ROOM_KIND {
            return Step::NoGo;
        }
        let Some(map) = &self.map else {
            return Step::Blocked;
        };
        let zone = self.current_zone();
        let target_x = self
            .hero
            .position
            .x
            .checked_add_signed(isize::from(heading.dx));
        let target_y = self
            .hero
            .position
            .y
            .checked_add_signed(isize::from(heading.dy));
        let inside_x = target_x.filter(|&x| x < zone.width);
        let inside_y = target_y.filter(|&y| y < zone.height);
        let cell_step: (i8, i8) = match (inside_x, inside_y) {
            (Some(_), None) => (0, heading.dy),
            (None, Some(_)) => (heading.dx, 0),
            _ => return Step::Blocked,
        };
        let next = map
            .current
            .x
            .checked_add_signed(isize::from(cell_step.0))
            .zip(map.current.y.checked_add_signed(isize::from(cell_step.1)))
            .filter(|&(x, y)| x < generator::SIDE && y < generator::SIDE)
            .map(|(x, y)| generator::Point { x, y });
        let Some((next, next_zone)) =
            next.and_then(|next| Some((next, map.cells[next.index()].zone?)))
        else {
            return Step::NoGo;
        };
        let Some(size) = game.zones.get(usize::from(next_zone)) else {
            return Step::NoGo;
        };
        let arrival = Position {
            x: match cell_step.0 {
                -1 => size.width.saturating_sub(1),
                1 => 0,
                _ => inside_x.unwrap_or_default(),
            },
            y: match cell_step.1 {
                -1 => size.height.saturating_sub(1),
                1 => 0,
                _ => inside_y.unwrap_or_default(),
            },
        };
        let arrival_has_object = match self.zones.get(&next_zone) {
            Some(state) => state.tile(arrival, OBJECT_LAYER).is_some(),
            None => ZoneState::new(game, next_zone, &self.zone_changes)
                .is_none_or(|state| state.tile(arrival, OBJECT_LAYER).is_some()),
        };
        if arrival_has_object || !self.enter(game, next_zone, Some(arrival)) {
            return Step::NoGo;
        }
        if let Some(map) = &mut self.map {
            map.current = next;
        }
        self.hero.pose = Pose {
            heading,
            step: step_counter,
        };
        Step::CrossedEdge {
            side: Heading::new(cell_step.0, cell_step.1),
        }
    }

    /// In a tunnel zone, takes the hero through each enabled tunnel hotspot on the hero
    /// cell (`seg4:0x30A8`). Returns true when the hero went into another zone. The
    /// original calls this after the standing check and after a bump. The loop also tests
    /// that the timer mode is not 6 or 7, which is always true at these times.
    ///
    /// For each passage (`seg4:0x2BF0`): the target zone in the argument must be on the
    /// world map (`seg5:0x8C0`), and its first hotspot of the opposite tunnel kind, also a
    /// disabled one, is where the hero comes out. The original goes on with the next
    /// hotspots from the same hero cell, so the last passage wins.
    pub(crate) fn pass_tunnel(&mut self, game: &GameData) -> bool {
        if !Rules::of(game.kind)
            .passage_zone_kinds
            .contains(&self.current_zone().kind)
        {
            return false;
        }
        if self.yoda.is_some() && self.fly(game) {
            return true;
        }
        let hero = self.hero.position;
        let tunnels: Vec<Hotspot> = self
            .zone_state()
            .hotspots
            .iter()
            .filter(|hotspot| {
                hotspot.enabled != 0
                    && (hotspot.kind == hotspot_kind::TUNNEL_ENTRANCE
                        || hotspot.kind == hotspot_kind::TUNNEL_EXIT)
                    && usize::from(hotspot.x) == hero.x
                    && usize::from(hotspot.y) == hero.y
            })
            .copied()
            .collect();
        let passage = tunnels
            .iter()
            .rev()
            .find_map(|&tunnel| self.tunnel_exit(game, tunnel));
        passage.is_some_and(|(zone, position)| self.enter(game, zone, Some(position)))
    }

    /// The zone `number` as it is now: as the hero left it, or as it starts in this world.
    /// `None` if the zone does not exist.
    #[must_use]
    pub fn zone_now(&self, game: &GameData, number: u16) -> Option<Cow<'_, ZoneState>> {
        match self.zones.get(&number) {
            Some(state) => Some(Cow::Borrowed(state)),
            None => ZoneState::new(game, number, &self.zone_changes).map(Cow::Owned),
        }
    }

    /// The zones and the cells that the doors out lead back to, the next one last: the
    /// argument of the exit of the current zone, then the argument of the exit of that zone,
    /// and so on.
    #[must_use]
    pub fn doors_back(&self) -> Vec<(u16, Position)> {
        let mut doors: Vec<(u16, Position)> = Vec::new();
        let mut zone = self.zone;
        while let Some(back) = self
            .zones
            .get(&zone)
            .and_then(|state| state.exit_argument())
            && back != self.zone
            && !doors.iter().any(|&(seen, _)| seen == back)
            && let Some(state) = self.zones.get(&back)
        {
            doors.push((back, state.door));
            zone = back;
        }
        doors.reverse();
        doors
    }

    /// A door in (`seg4:0x2E82`) on `door` into `destination`: the zone that the hero leaves
    /// keeps the door cell, the first exit of `destination` gets the number of that zone as
    /// its argument, and the hero goes onto that exit. Without an exit nothing happens
    /// (`seg4:0x2F47`), as at the door from zone 337 to the ending zone 338.
    fn door_in(&mut self, game: &GameData, door: Position, destination: u16) -> bool {
        let from = self.zone;
        let Some(exit) = self.zone_now(game, destination).map(|state| state.exit()) else {
            return false;
        };
        self.zone_state_mut().door = door;
        let Some(index) = exit else {
            return false;
        };
        self.draw_items_before_set_up(game, destination);
        let hotspot = self.zones[&destination].hotspots[index];
        let cell = Position {
            x: usize::from(hotspot.x),
            y: usize::from(hotspot.y),
        };
        if !self.enter_with_counter(game, destination, cell) {
            return false;
        }
        self.zone_state_mut().hotspots[index].argument = Some(from);
        true
    }

    /// The zone and the cell where `tunnel` takes the hero, if it can.
    fn tunnel_exit(&self, game: &GameData, tunnel: Hotspot) -> Option<(u16, Position)> {
        let zone = tunnel.argument?;
        let on_map = self
            .map
            .as_ref()
            .is_some_and(|map| map.cells.iter().any(|cell| cell.zone == Some(zone)));
        if !on_map {
            return None;
        }
        let exit_kind = if tunnel.kind == hotspot_kind::TUNNEL_ENTRANCE {
            hotspot_kind::TUNNEL_EXIT
        } else {
            hotspot_kind::TUNNEL_ENTRANCE
        };
        let exit = self.zone_hotspots(game, zone, |hotspots| {
            hotspots
                .iter()
                .find(|hotspot| hotspot.kind == exit_kind)
                .copied()
        })??;
        Some((
            zone,
            Position {
                x: usize::from(exit.x),
                y: usize::from(exit.y),
            },
        ))
    }

    /// `read` with the hotspots of `zone` as they are now: as the hero left them, or as
    /// the zone starts. `None` if the zone does not exist.
    pub(crate) fn zone_hotspots<R>(
        &self,
        game: &GameData,
        zone: u16,
        read: impl FnOnce(&[Hotspot]) -> R,
    ) -> Option<R> {
        match self.zones.get(&zone) {
            Some(state) => Some(read(&state.hotspots)),
            None => {
                ZoneState::new(game, zone, &self.zone_changes).map(|state| read(&state.hotspots))
            }
        }
    }

    /// A debug tool, not a rule of the original: makes each teleporter of the world a
    /// teleport target. The map of a teleporter takes the hero only to a visited kind 1
    /// cell whose zone has an enabled teleporter (see [`crate::map_view::click`]). So
    /// this enables each teleporter in the zones of the world cells and in the zones of
    /// [`Self::zones`], and then marks each kind 1 cell with a teleporter as visited.
    /// A visit changes more than the map: the scripts that test the set-up of a zone
    /// (`seg3:0x2BF4`) do not run in a visited cell. Returns the number of teleporters
    /// that it enabled and the number of cells that it marked.
    pub fn unblock_teleporters(&mut self, game: &GameData) -> (usize, usize) {
        let enabled = self.enable_teleporters(game);
        let targets: Vec<usize> = self
            .map
            .iter()
            .flat_map(|map| map.cells.iter().enumerate())
            .filter(|(_, cell)| cell.kind == Some(1) && !cell.visited)
            .filter(|(_, cell)| {
                cell.zone
                    .is_some_and(|zone| crate::map_view::teleporter(game, self, zone).is_some())
            })
            .map(|(index, _)| index)
            .collect();
        if let Some(map) = &mut self.map {
            for &index in &targets {
                map.cells[index].visited = true;
            }
        }
        (enabled, targets.len())
    }

    /// The part of [`Self::unblock_teleporters`] that enables the teleporters.
    fn enable_teleporters(&mut self, game: &GameData) -> usize {
        let blocked =
            |hotspot: &Hotspot| hotspot.kind == hotspot_kind::TELEPORTER && hotspot.enabled != 1;
        let mut count = 0;
        let mut unblock = |hotspots: &mut [Hotspot]| {
            for hotspot in hotspots.iter_mut().filter(|hotspot| blocked(hotspot)) {
                hotspot.enabled = 1;
                count += 1;
            }
        };
        for state in self.zones.values_mut() {
            unblock(&mut Arc::make_mut(state).hotspots);
        }
        let map_zones: Vec<u16> = self
            .map
            .iter()
            .flat_map(|map| map.cells.iter().filter_map(|cell| cell.zone))
            .filter(|zone| !self.zones.contains_key(zone))
            .collect();
        for zone in map_zones {
            let Some(hotspots) = ZoneState::new(game, zone, &self.zone_changes)
                .map(|state| state.hotspots)
                .filter(|hotspots| hotspots.iter().any(blocked))
            else {
                continue;
            };
            let changes = Arc::make_mut(&mut self.zone_changes);
            unblock(changes.hotspots.entry(zone).or_insert(hotspots));
        }
        count
    }

    /// After a step from `left` in `heading`: moves a pushable object from the cell behind
    /// `left` into `left`, if `left` has no object (`seg4:0x82B7`).
    fn pull(&mut self, game: &GameData, left: Position, heading: Heading) -> Option<Push> {
        let behind = Heading::new(-heading.dx, -heading.dy).from(left)?;
        let state = self.zone_state();
        let tile = state.tile(behind, OBJECT_LAYER)?;
        let pushable = game
            .tiles
            .get(usize::from(tile))
            .is_some_and(|tile| tile.has(flags::PUSHABLE));
        if !pushable || state.tile(left, OBJECT_LAYER).is_some() {
            return None;
        }
        let state = self.zone_state_mut();
        state.set_tile(behind, OBJECT_LAYER, None);
        state.set_tile(left, OBJECT_LAYER, Some(tile));
        Some(Push {
            from: behind,
            to: left,
            hero_follows: false,
        })
    }

    #[must_use]
    pub const fn difficulty(&self) -> u16 {
        self.difficulty
    }

    /// Keeps `difficulty` in [`MIN_DIFFICULTY`]..=[`MAX_DIFFICULTY`].
    pub fn set_difficulty(&mut self, difficulty: u16) {
        self.difficulty = difficulty.clamp(MIN_DIFFICULTY, MAX_DIFFICULTY);
    }

    /// Equips the weapon whose item is `item`: the first character whose item frame is
    /// `item`, if the item tile has [`flags::WEAPON`]. Returns false, and changes
    /// nothing, when it cannot. In the original, the player drags a weapon item from the
    /// inventory and drops it on the hero or on the weapon box of the side panel. This
    /// function does not check the inventory.
    pub fn equip_weapon(&mut self, game: &GameData, item: u16) -> bool {
        let is_weapon = game
            .tiles
            .get(usize::from(item))
            .is_some_and(|tile| tile.has(flags::WEAPON));
        let Some(number) = game
            .characters
            .iter()
            .find(|(_, character)| character.frames[ITEM_FRAME] == Some(item))
            .map(|(number, _)| *number)
            .filter(|_| is_weapon)
        else {
            return false;
        };
        self.weapon = Some(number);
        true
    }

    /// Heals the hero by `amount`, as the health code of the original does: the
    /// difficulty does not change it, and the best health is [`Health::FULL`].
    pub fn heal(&mut self, amount: u16) {
        let amount = i16::try_from(amount).unwrap_or(i16::MAX);
        self.change_health(amount, &mut Vec::new());
    }

    /// Damages the hero by `amount`, scaled by the difficulty. At the most damage, the
    /// next tick ends the game as lost, if it is not already won.
    pub fn hurt(&mut self, amount: u16) {
        let amount = i16::try_from(amount).unwrap_or(i16::MAX);
        self.change_health(-amount, &mut Vec::new());
    }

    /// Heals the hero by a positive `amount`, and damages the hero by a negative one.
    pub(crate) fn change_health(&mut self, amount: i16, events: &mut Vec<Event>) {
        if let Some(yoda) = &self.yoda {
            if yoda.invincible {
                return;
            }
            self.health = yoda::changed_health(self.health, amount, self.difficulty);
            if self.health.is_dead() && yoda::use_extra_life(self, events) {
                return;
            }
        } else {
            self.health.change(amount, self.difficulty);
            if amount >= 0 {
                return;
            }
        }
        if self.health.is_dead() && self.ended != Some(GameEnd::Won) {
            self.ending = Some(GameEnd::Lost);
        }
    }

    /// What a bump into the object at `cell` does, if that object is a character frame.
    #[must_use]
    pub fn character_bump(&self, game: &GameData, cell: Position) -> Option<CharacterBump> {
        let state = self.zone_state();
        let tile = game
            .tiles
            .get(usize::from(state.tile(cell, OBJECT_LAYER)?))?;
        if !tile.has(flags::CHARACTER) {
            return None;
        }
        if !tile.has(flags::ENEMY) {
            return Some(CharacterBump::Other);
        }
        let damage = state
            .characters
            .iter()
            .find(|placed| placed.position == cell)
            .and_then(|placed| placed.character)
            .and_then(|number| game.characters.get(&number))
            .and_then(|character| match game.kind {
                GameKind::Indy => Some(character.damage),
                GameKind::Yoda => yoda::damage_of(character).map(i16::cast_unsigned),
            });
        Some(CharacterBump::Enemy { damage })
    }

    /// The item of an item hotspot at `cell`. The object layer of the cell must be empty
    /// or hold a tile that is not an object or a character. Removes that tile and turns
    /// the hotspot off. The original game does the last step when the player takes the
    /// item, but the game stops until then, so the result is the same.
    ///
    /// Not as in the original: the item comes from the first item hotspot of the cell that
    /// has an item. The original reads only the first enabled hotspot of the cell
    /// (`seg3:0x1736`), so in zone 235 the Guitarra, on the second of two item hotspots
    /// under a rock, shows after the push but cannot be taken.
    pub fn find_item(&mut self, game: &GameData, cell: Position) -> Option<u16> {
        let state = self.zone_state_mut();
        let tile_allows = state.tile(cell, OBJECT_LAYER).is_none_or(|tile| {
            game.tiles
                .get(usize::from(tile))
                .is_some_and(|tile| !tile.has(flags::OBJECT) && !tile.has(flags::CHARACTER))
        });
        if !tile_allows {
            return None;
        }
        let on_cell = |hotspot: &Hotspot| {
            hotspot.enabled != 0
                && usize::from(hotspot.x) == cell.x
                && usize::from(hotspot.y) == cell.y
        };
        let gives_item = |hotspot: &Hotspot| {
            hotspot_kind::GIVES_ITEM.contains(&hotspot.kind) && hotspot.argument.is_some()
        };
        let index = (state.hotspots.iter())
            .position(|hotspot| on_cell(hotspot) && gives_item(hotspot))
            .or_else(|| state.hotspots.iter().position(on_cell))?;
        let hotspot = &mut state.hotspots[index];
        if !hotspot_kind::GIVES_ITEM.contains(&hotspot.kind) {
            return None;
        }
        let item = hotspot.argument?;
        hotspot.enabled = 0;
        state.set_tile(cell, OBJECT_LAYER, None);
        Some(item)
    }

    /// Whether the cell ahead of the hero (in its heading) has a pushable object. It does
    /// not check that the push can go on (the cell behind the object).
    #[must_use]
    pub fn faces_pushable(&self, game: &GameData) -> bool {
        self.hero
            .heading
            .from(self.hero.position)
            .and_then(|ahead| self.zone_state().tile(ahead, OBJECT_LAYER))
            .and_then(|tile| game.tiles.get(usize::from(tile)))
            .is_some_and(|tile| tile.has(flags::PUSHABLE))
    }

    /// Pushes the object ahead of the hero one cell further, as the original game does:
    /// the object must be pushable, the cell behind it must have a floor tile and no
    /// object. The result tells whether the hero follows the object; the caller moves it.
    pub fn push(&mut self, game: &GameData, direction: Direction) -> Option<Push> {
        let state = self.zone_state();
        let from = self.hero.position.neighbour(direction)?;
        let to = from.neighbour(direction)?;
        let tile = state.tile(from, OBJECT_LAYER)?;
        let pushable = game
            .tiles
            .get(usize::from(tile))
            .is_some_and(|tile| tile.has(flags::PUSHABLE));
        if !pushable
            || state.tile(to, FLOOR_LAYER).is_none()
            || state.tile(to, OBJECT_LAYER).is_some()
        {
            return None;
        }
        let hero_follows = state
            .hotspot_at(from)
            .is_none_or(|hotspot| hotspot.kind == HOTSPOT_KIND_HERO_CAN_ENTER);
        let state = self.zone_state_mut();
        state.set_tile(from, OBJECT_LAYER, None);
        state.set_tile(to, OBJECT_LAYER, Some(tile));
        Some(Push {
            from,
            to,
            hero_follows,
        })
    }

    /// Removes the overlays of the cells from `from` to `to`, both included, as the original
    /// does when it draws these cells again.
    pub fn redraw(&mut self, from: Position, to: Position) {
        self.overlays.retain(|(cell, _)| {
            !((from.x..=to.x).contains(&cell.x) && (from.y..=to.y).contains(&cell.y))
        });
    }

    /// The overlays as sprites, to draw above all layers.
    #[must_use]
    pub fn overlay_sprites(&self) -> Vec<Sprite> {
        self.overlays
            .iter()
            .map(|&(cell, tile)| Sprite {
                x: cell.x,
                y: cell.y,
                tile,
            })
            .collect()
    }

    /// The zone `zone`, if the hero was there, and the hero sprite at `hero` in it: the
    /// last picture of a zone that the hero left.
    #[must_use]
    pub fn zone_with_hero_at(
        &self,
        game: &GameData,
        zone: u16,
        hero: Position,
    ) -> Option<(&Zone, Vec<Sprite>)> {
        let zone = &self.zones.get(&zone)?.zone;
        let sprite = hero_tile(game, &self.hero)
            .filter(|_| self.hero.visible)
            .map(|tile| Sprite {
                x: hero.x,
                y: hero.y,
                tile,
            });
        Some((zone, sprite.into_iter().collect()))
    }

    /// The tiles to draw above the objects of the current zone.
    #[must_use]
    pub fn sprites(&self, game: &GameData) -> Vec<Sprite> {
        let hero = hero_tile(game, &self.hero)
            .filter(|_| self.hero.visible)
            .map(|tile| Sprite {
                x: self.hero.position.x,
                y: self.hero.position.y,
                tile,
            });
        match attack::sprites(self, game) {
            Some(swing) => swing
                .hero
                .or(hero)
                .into_iter()
                .chain(swing.weapon)
                .collect(),
            None => hero.into_iter().collect(),
        }
    }
}

fn hero_tile(game: &GameData, hero: &Hero) -> Option<u16> {
    hero_frame(game, hero.pose.heading, hero.pose.frame_row())
}

/// The tile of the hero frame of `heading` in `row` (0 standing, 1 and 2 the walking
/// steps; see [`FRAMES_PER_ROW`]).
#[must_use]
pub fn hero_frame(game: &GameData, heading: Heading, row: usize) -> Option<u16> {
    let character = game
        .characters
        .values()
        .find(|character| character.kind == CharacterKind::Hero)?;
    character.frames[row * FRAMES_PER_ROW + heading.frame_column()]
        .or(character.frames[characters::FALLBACK_FRAME])
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_game::{WALL, game};
    use da_formats::tile::Tile;

    fn map_with_zone_at(cells: &[generator::Point], zone: u16) -> WorldMap {
        let mut map = WorldMap {
            seed: 0,
            cells: [generator::Cell::default(); generator::CELLS],
            current: generator::Point { x: 0, y: 0 },
            goal: 0,
            goal_item: None,
            gate_puzzles: Vec::new(),
            score_weight: 0,
            yoda: None,
        };
        for cell in cells {
            map.cells[cell.index()].zone = Some(zone);
        }
        map
    }

    #[test]
    fn the_current_cell_after_a_door_is_in_the_last_row_with_the_zone() {
        let mut world = World::new(&game(), 0).unwrap();
        let first_row = generator::Point { x: 7, y: 2 };
        let last_row_first = generator::Point { x: 1, y: 6 };
        let last_row_second = generator::Point { x: 5, y: 6 };
        world.map = Some(map_with_zone_at(
            &[first_row, last_row_first, last_row_second],
            0,
        ));
        world.find_current_cell();
        assert_eq!(world.map.as_ref().unwrap().current, last_row_first);

        world.map = Some(map_with_zone_at(&[first_row], 1));
        world.find_current_cell();
        assert_eq!(
            world.map.as_ref().unwrap().current,
            generator::Point { x: 0, y: 0 },
            "a zone that is not on the map keeps the current cell"
        );
    }

    #[test]
    fn the_arrows_show_the_neighbor_cells_with_a_zone_but_not_in_some_zone_kinds() {
        let mut game = game();
        let mut world = World::new(&game, 0).unwrap();
        assert_eq!(world.neighbors(), Neighbors::default(), "no map");
        let point = |x, y| generator::Point { x, y };
        let mut map = map_with_zone_at(&[point(2, 1), point(1, 2)], 1);
        map.current = point(1, 1);
        world.map = Some(map);
        assert_eq!(
            world.neighbors(),
            Neighbors {
                right: true,
                down: true,
                ..Neighbors::default()
            }
        );
        game.zones[0].kind = 13;
        let world = World {
            map: world.map.clone(),
            ..World::new(&game, 0).unwrap()
        };
        assert_eq!(world.neighbors(), Neighbors::default(), "zone kind 13");
    }

    /// As the original in QEMU: zone 354 (18 × 18), with the view at (224, 32), gives the
    /// bubble of the character at (14, 7) the anchor (240, 208).
    #[test]
    fn an_anchor_is_in_the_pixels_of_the_view() {
        let mut game = game();
        game.zones[0].width = 18;
        game.zones[0].height = 18;
        game.zones[0].cells = vec![[None; 3]; 18 * 18];
        let mut world = World::new(&game, 0).unwrap();
        world.hero.position = Position { x: 11, y: 5 };
        assert_eq!(world.cell_anchor(14, 7), Point { x: 240, y: 208 });
        assert_eq!(world.hero_anchor(), Point { x: 144, y: 144 });
    }

    #[test]
    fn starts_in_the_centre_without_an_exit() {
        let world = World::new(&game(), 0).unwrap();
        assert_eq!(world.hero.position, Position { x: 1, y: 1 });
        assert_eq!(World::new(&game(), 2), None);
    }

    use crate::test_game::{ITEM, ROCK};

    /// Zone 0 without doors, with `tile` on the object layer of (0, 1), left of the hero.
    fn world_with_tile_left(tile: u16) -> (GameData, World) {
        let mut game = game();
        game.hotspots.clear();
        game.zones[0].cells[3][OBJECT_LAYER] = Some(tile);
        let world = World::new(&game, 0).unwrap();
        (game, world)
    }

    /// Zone 0 without doors, with a rock at (1, 2) and the hero right of it.
    fn rock_left_of_hero() -> (GameData, World) {
        let (game, mut world) = world_with_tile_left(ROCK);
        world
            .zone_state_mut()
            .set_tile(Position { x: 0, y: 1 }, OBJECT_LAYER, None);
        world
            .zone_state_mut()
            .set_tile(Position { x: 1, y: 2 }, OBJECT_LAYER, Some(ROCK));
        world.hero.position = Position { x: 2, y: 2 };
        (game, world)
    }

    #[test]
    fn push_moves_the_rock_and_the_hero_follows() {
        let (game, mut world) = rock_left_of_hero();
        let from = Position { x: 1, y: 2 };
        let to = Position { x: 0, y: 2 };
        assert_eq!(
            world.push(&game, Direction::Left),
            Some(Push {
                from,
                to,
                hero_follows: true
            })
        );
        assert_eq!(
            world.hero.position,
            Position { x: 2, y: 2 },
            "the caller moves it"
        );
        assert_eq!(world.zone_state().tile(from, OBJECT_LAYER), None);
        assert_eq!(world.zone_state().tile(to, OBJECT_LAYER), Some(ROCK));
        assert_eq!(world.push(&game, Direction::Left), None, "edge behind");
    }

    #[test]
    fn push_needs_a_floor_behind_the_rock() {
        let (game, mut world) = rock_left_of_hero();
        world
            .zone_state_mut()
            .set_tile(Position { x: 0, y: 2 }, FLOOR_LAYER, None);
        assert_eq!(world.push(&game, Direction::Left), None);
    }

    #[test]
    fn hero_stays_when_a_hotspot_is_under_the_rock() {
        let (game, mut world) = rock_left_of_hero();
        world.zone_state_mut().hotspots.push(Hotspot {
            kind: hotspot_kind::DOOR_OUT,
            x: 1,
            y: 2,
            enabled: 1,
            argument: None,
        });
        let push = world.push(&game, Direction::Left).unwrap();
        assert!(!push.hero_follows);
        assert_eq!(world.hero.position, Position { x: 2, y: 2 });
    }

    fn item_hotspot(x: u16, y: u16) -> Hotspot {
        Hotspot {
            kind: 6,
            x,
            y,
            enabled: 1,
            argument: Some(ITEM),
        }
    }

    #[test]
    fn walking_onto_an_item_hotspot_finds_the_item_once() {
        let game = game();
        let mut world = World::new(&game, 0).unwrap();
        world.zone_state_mut().hotspots.push(item_hotspot(1, 2));
        let at = Position { x: 1, y: 2 };
        assert_eq!(
            world.walk(&game, Direction::Down.into(), 1, false),
            Step::FoundItem { item: ITEM, at }
        );
        assert_eq!(world.hero.position, at);
        world.walk(&game, Direction::Up.into(), 1, false);
        assert_eq!(
            world.walk(&game, Direction::Down.into(), 1, false),
            Step::Moved
        );
    }

    #[test]
    fn an_item_on_the_second_hotspot_of_a_cell_is_found() {
        let game = game();
        let (_, mut world) = world_with_tile_left(ITEM);
        let empty = Hotspot {
            argument: None,
            ..item_hotspot(0, 1)
        };
        world.zone_state_mut().hotspots = vec![empty, item_hotspot(0, 1)];
        assert_eq!(world.find_item(&game, Position { x: 0, y: 1 }), Some(ITEM));
    }

    #[test]
    fn items_under_objects_and_characters_are_not_found() {
        let mut game = game();
        game.tiles.push(Tile {
            flags: flags::CHARACTER,
            pixels: game.tiles[0].pixels.clone(),
        });
        let character = u16::try_from(game.tiles.len() - 1).unwrap();
        for (tile, found) in [(WALL, None), (character, None), (ITEM, Some(ITEM))] {
            let (_, mut world) = world_with_tile_left(tile);
            world.zone_state_mut().hotspots.push(item_hotspot(0, 1));
            let left = Position { x: 0, y: 1 };
            assert_eq!(world.find_item(&game, left), found, "tile {tile}");
            let tile_left = world.zone_state().tile(left, OBJECT_LAYER);
            assert_eq!(tile_left.is_none(), found.is_some(), "tile {tile}");
        }
    }

    #[test]
    fn walls_cannot_be_pushed() {
        let (game, mut world) = world_with_tile_left(WALL);
        assert_eq!(world.push(&game, Direction::Left), None);
    }

    #[test]
    fn items_on_the_object_layer_block() {
        let (game, mut world) = world_with_tile_left(ITEM);
        assert_eq!(
            world.walk(&game, Direction::Left.into(), 1, false),
            Step::Blocked
        );
    }

    #[test]
    fn objects_and_edges_block() {
        let mut game = game();
        game.hotspots.remove(&0);
        let mut world = World::new(&game, 0).unwrap();
        assert_eq!(world.walk(&game, Heading::RIGHT, 1, false), Step::Blocked);
        assert_eq!(
            world.hero.pose,
            Pose::default(),
            "a bump does not turn the hero"
        );
        assert_eq!(
            world.walk(&game, Direction::Left.into(), 1, false),
            Step::Moved
        );
        assert_eq!(
            world.walk(&game, Direction::Left.into(), 1, false),
            Step::Blocked
        );
        assert_eq!(world.hero.position, Position { x: 0, y: 1 });
        assert_eq!(
            world.walk(&game, Direction::Down.into(), 1, false),
            Step::Moved
        );
        assert_eq!(
            world.walk(&game, Direction::Down.into(), 1, false),
            Step::Blocked
        );
    }

    #[test]
    fn doors_lead_in_and_back_out() {
        let game = game();
        let mut world = World::new(&game, 0).unwrap();
        assert_eq!(
            world.walk(&game, Direction::Up.into(), 1, false),
            Step::ChangedZone
        );
        assert_eq!(
            (world.zone, world.hero.position),
            (1, Position { x: 0, y: 1 })
        );
        assert_eq!(world.zone_state().hotspots[0].argument, Some(0));
        let door = Position { x: 1, y: 0 };
        assert_eq!(world.doors_back(), [(0, door)]);
        assert_eq!(
            world.walk(&game, Direction::Right.into(), 1, false),
            Step::Moved
        );
        assert_eq!(
            world.walk(&game, Direction::Left.into(), 1, false),
            Step::ChangedZone
        );
        assert_eq!((world.zone, world.hero.position), (0, door));
        assert_eq!(world.doors_back(), []);
    }

    #[test]
    fn an_exit_without_an_argument_leads_nowhere() {
        let game = game();
        let mut world = World::new(&game, 1).unwrap();
        world.walk(&game, Direction::Right.into(), 1, false);
        assert_eq!(
            world.walk(&game, Direction::Left.into(), 1, false),
            Step::Moved
        );
        assert_eq!(world.zone, 1);
    }

    #[test]
    fn a_door_into_a_zone_without_an_exit_only_keeps_the_door_cell() {
        let mut game = game();
        game.hotspots.insert(1, Vec::new());
        let mut world = World::new(&game, 0).unwrap();
        assert_eq!(
            world.walk(&game, Direction::Up.into(), 1, false),
            Step::Moved
        );
        assert_eq!(world.zone, 0);
        assert_eq!(world.zone_state().door, Position { x: 1, y: 0 });
    }

    #[test]
    fn door_in_a_wall_opens_only_after_the_wall_is_gone() {
        let game = game();
        let mut world = World::new(&game, 0).unwrap();
        assert_eq!(
            world.walk(&game, Direction::Right.into(), 1, false),
            Step::Blocked
        );
        assert_eq!(world.zone, 0);
        let door = Position { x: 2, y: 1 };
        world.zone_state_mut().set_tile(door, OBJECT_LAYER, None);
        assert_eq!(
            world.walk(&game, Direction::Right.into(), 1, false),
            Step::ChangedZone
        );
        assert_eq!(world.zone, 1);
        world.walk(&game, Direction::Right.into(), 1, false);
        assert_eq!(
            world.walk(&game, Direction::Left.into(), 1, false),
            Step::ChangedZone
        );
        assert_eq!((world.zone, world.hero.position), (0, door));
    }

    #[test]
    fn hero_sprite_shows_the_frame_of_the_direction_and_the_step_counter() {
        let mut game = game();
        game.hotspots.remove(&0);
        let mut world = World::new(&game, 0).unwrap();
        let tile = |world: &World| world.sprites(&game)[0].tile;
        assert_eq!(tile(&world), 100 + 1, "row 0, facing down");
        world.walk(&game, Heading::UP_LEFT, 1, false);
        assert_eq!(tile(&world), 100 + 8 + 2, "row 1, facing up-left");
        world.walk(&game, Heading::DOWN, 3, false);
        assert_eq!(tile(&world), 100 + 16 + 1, "row 2, facing down");
        world.walk(&game, Heading::RIGHT, 2, false);
        assert_eq!(tile(&world), 100 + 6, "row 0, facing right");
    }

    #[test]
    fn zone_entry_places_only_living_enabled_characters() {
        let mut game = game();
        game.zone_extras = vec![placements(&[(0, 0), (1, 0), (2, 0)])];
        let mut world = World::new(&game, 0).unwrap();
        let state = world.zone_state_mut();
        state.characters[1].enabled = false;
        state.characters[2].character = None;
        state.place_characters(&game);
        let hero_facing_down = game.characters[&0].frames[1];
        let row: Vec<Option<u16>> = (0..3)
            .map(|x| state.tile(Position { x, y: 0 }, OBJECT_LAYER))
            .collect();
        assert_eq!(row, [hero_facing_down, None, None]);
    }

    /// Zone extras with a placement of character 0 (the hero) at each cell.
    pub(crate) fn placements(cells: &[(u16, u16)]) -> da_formats::zone_extras::ZoneExtras {
        da_formats::zone_extras::ZoneExtras {
            characters: cells
                .iter()
                .map(|&(x, y)| da_formats::zone_extras::CharacterPlacement {
                    character: 0,
                    x,
                    y,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn health(level: i16, points: i16) -> Health {
        Health { level, points }
    }

    #[test]
    fn damage_is_divided_by_100_over_the_difficulty_and_is_at_least_1() {
        let mut hurt = Health::FULL;
        hurt.change(-10, 50);
        assert_eq!((hurt, hurt.value()), (health(1, 6), 295));
        hurt.change(-1, 50);
        assert_eq!(hurt, health(1, 7));
        hurt.change(-10, 100);
        assert_eq!(hurt, health(1, 17));
    }

    #[test]
    fn damage_goes_into_the_next_level_once_and_stops_at_the_most_damage() {
        let mut hurt = health(1, 98);
        hurt.change(-10, 100);
        assert_eq!(hurt, health(2, 8));
        let mut lose_game = Health::FULL;
        lose_game.change(-300, 50);
        assert_eq!(lose_game, health(2, 51));
        let mut last = health(3, 95);
        last.change(-10, 100);
        assert_eq!(
            (last, last.is_dead(), last.value()),
            (health(3, 100), true, 1)
        );
    }

    #[test]
    fn healing_goes_back_one_level_and_stops_at_no_damage() {
        let mut healed = health(2, 5);
        healed.change(10, 50);
        assert_eq!(healed, health(1, 95));
        healed.change(200, 50);
        assert_eq!(healed, Health::FULL);
    }

    #[test]
    fn the_most_damage_loses_the_game_only_if_it_is_not_won() {
        let mut world = World::new(&game(), 0).unwrap();
        world.set_difficulty(100);
        world.health = health(3, 95);
        world.ended = Some(GameEnd::Won);
        world.hurt(10);
        assert_eq!(world.ending, None);
        world.ended = None;
        world.hurt(10);
        assert_eq!(world.ending, Some(GameEnd::Lost));
    }

    #[test]
    fn difficulty_stays_in_its_range() {
        let mut world = World::new(&game(), 0).unwrap();
        assert_eq!(world.difficulty(), DEFAULT_DIFFICULTY);
        world.set_difficulty(0);
        assert_eq!(world.difficulty(), MIN_DIFFICULTY);
        world.set_difficulty(500);
        assert_eq!(world.difficulty(), MAX_DIFFICULTY);
    }
}
