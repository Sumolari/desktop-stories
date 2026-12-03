use da_formats::GameData;
use da_formats::character::CharacterKind;
use da_formats::render::Sprite;
use da_formats::tile::flags;
use da_formats::zone::Zone;
use da_formats::zone_extras::{Hotspot, hotspot_kind};

/// Frames of a character, as seen on the hero frame sheet: rows of 8, where row 0 is
/// standing and rows 1 and 2 are the two walking steps. In each row, column 0 faces up,
/// 1 down, 3 left and 6 right (columns 2, 4, 5 and 7 repeat these in the hero data).
const FRAMES_PER_ROW: usize = 8;
const WALK_ROWS: [usize; 2] = [1, 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    fn frame_column(self) -> usize {
        match self {
            Self::Up => 0,
            Self::Down => 1,
            Self::Left => 3,
            Self::Right => 6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub x: usize,
    pub y: usize,
}

impl Position {
    fn neighbour(self, direction: Direction) -> Option<Self> {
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
    pub facing: Direction,
    /// Counts the steps, to change between the walking frames.
    pub steps: usize,
}

/// The result of [`World::walk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Moved,
    /// The hero turned, but an object or the edge of the zone is in the way.
    Blocked,
    /// The hero went through a door into another zone, or back out of it.
    ChangedZone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    pub zone: u16,
    pub hero: Hero,
    /// Where the hero stood when going through a door, to go back to through a
    /// `DOOR_OUT` hotspot. The last door is on top.
    came_from: Vec<(u16, Position)>,
}

impl World {
    /// Puts the hero in `zone`, at its exit if it has one, else at the free cell
    /// nearest to its centre. Returns `None` if the zone does not exist.
    #[must_use]
    pub fn new(game: &GameData, zone: u16) -> Option<Self> {
        let position = arrival(game, zone)?;
        Some(Self {
            zone,
            hero: Hero {
                position,
                facing: Direction::Down,
                steps: 0,
            },
            came_from: Vec::new(),
        })
    }

    #[must_use]
    pub fn current_zone<'a>(&self, game: &'a GameData) -> &'a Zone {
        &game.zones[usize::from(self.zone)]
    }

    /// Moves the hero one cell, if the cell is free. A door hotspot on the cell takes the
    /// hero to another zone also when the cell is not free: most doors are in walls.
    pub fn walk(&mut self, game: &GameData, direction: Direction) -> Step {
        self.hero.facing = direction;
        let zone = self.current_zone(game);
        let Some(target) = self
            .hero
            .position
            .neighbour(direction)
            .filter(|target| zone.cell(target.x, target.y).is_some())
        else {
            return Step::Blocked;
        };
        let free = is_free(game, zone, target);
        if free {
            self.hero.position = target;
            self.hero.steps += 1;
        }

        match hotspot_at(game, self.zone, target).map(|hotspot| (hotspot.kind, hotspot.argument)) {
            Some((hotspot_kind::DOOR_IN, Some(destination))) => {
                if let Some(position) = arrival(game, destination) {
                    self.came_from.push((self.zone, self.hero.position));
                    self.zone = destination;
                    self.hero.position = position;
                    return Step::ChangedZone;
                }
            }
            Some((hotspot_kind::DOOR_OUT, _)) => {
                if let Some((zone, position)) = self.came_from.pop() {
                    self.zone = zone;
                    self.hero.position = position;
                    return Step::ChangedZone;
                }
            }
            _ => {}
        }
        if free { Step::Moved } else { Step::Blocked }
    }

    /// The tiles to draw above the objects of the current zone.
    #[must_use]
    pub fn sprites(&self, game: &GameData) -> Vec<Sprite> {
        hero_tile(game, &self.hero)
            .map(|tile| Sprite {
                x: self.hero.position.x,
                y: self.hero.position.y,
                tile,
            })
            .into_iter()
            .collect()
    }
}

fn hero_tile(game: &GameData, hero: &Hero) -> Option<u16> {
    let character = game
        .characters
        .values()
        .find(|character| character.kind == CharacterKind::Hero)?;
    let row = WALK_ROWS[hero.steps % WALK_ROWS.len()];
    character.frames[row * FRAMES_PER_ROW + hero.facing.frame_column()]
}

fn hotspot_at(game: &GameData, zone: u16, position: Position) -> Option<&Hotspot> {
    game.hotspots.get(&zone)?.iter().find(|hotspot| {
        hotspot.enabled != 0
            && usize::from(hotspot.x) == position.x
            && usize::from(hotspot.y) == position.y
    })
}

/// A cell is free when it is inside the zone and has no object on it.
fn is_free(game: &GameData, zone: &Zone, position: Position) -> bool {
    let Some(cell) = zone.cell(position.x, position.y) else {
        return false;
    };
    !cell.iter().flatten().any(|&tile| {
        game.tiles
            .get(usize::from(tile))
            .is_none_or(|tile| tile.has(flags::OBJECT))
    })
}

fn arrival(game: &GameData, zone_number: u16) -> Option<Position> {
    let zone = game.zones.get(usize::from(zone_number))?;
    let exit = game.hotspots.get(&zone_number).and_then(|hotspots| {
        hotspots
            .iter()
            .find(|hotspot| hotspot.kind == hotspot_kind::DOOR_OUT)
    });
    if let Some(exit) = exit {
        return Some(Position {
            x: usize::from(exit.x),
            y: usize::from(exit.y),
        });
    }
    let centre = (zone.width / 2, zone.height / 2);
    (0..zone.height)
        .flat_map(|y| (0..zone.width).map(move |x| Position { x, y }))
        .filter(|&position| is_free(game, zone, position))
        .min_by_key(|position| position.x.abs_diff(centre.0) + position.y.abs_diff(centre.1))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use da_formats::character::{Character, FRAME_COUNT};
    use da_formats::image::IndexedImage;
    use da_formats::palette::{Palette, Rgb};
    use da_formats::tile::{TILE_PIXELS, Tile};

    use super::*;

    const FLOOR: u16 = 0;
    const WALL: u16 = 1;

    fn tile(flags: u32) -> Tile {
        Tile {
            flags,
            pixels: Box::new([0; TILE_PIXELS]),
        }
    }

    fn hotspot(kind: u32, x: u16, y: u16, argument: Option<u16>) -> Hotspot {
        Hotspot {
            kind,
            x,
            y,
            enabled: 1,
            argument,
        }
    }

    /// Zone 0 is 3 × 3 with a wall at (2, 1), a door at (1, 0) into zone 1 and a door
    /// in the wall at (2, 1) into zone 1.
    /// Zone 1 is 2 × 2 with its exit at (0, 1).
    fn game() -> GameData {
        let floor = |width, height| Zone {
            width,
            height,
            kind: 0,
            unknown: 0,
            cells: vec![[Some(FLOOR), None, None]; width * height],
        };
        let mut outside = floor(3, 3);
        outside.cells[5][1] = Some(WALL);
        let hero = Character {
            name: "HERO".into(),
            kind: CharacterKind::Hero,
            movement: 0,
            frames: std::array::from_fn(|frame| Some(u16::try_from(100 + frame).unwrap())),
            reference: None,
            health: 0,
            damage: 0,
        };
        assert_eq!(hero.frames.len(), FRAME_COUNT);
        GameData {
            palette: Palette([Rgb { r: 0, g: 0, b: 0 }; 256]),
            startup_image: IndexedImage {
                width: 0,
                height: 0,
                pixels: Vec::new(),
            },
            tiles: vec![tile(flags::FLOOR), tile(flags::OBJECT)],
            zones: vec![outside, floor(2, 2)],
            tile_names: BTreeMap::new(),
            zone_names: BTreeMap::new(),
            puzzle_names: Vec::new(),
            action_names: BTreeMap::new(),
            hotspots: BTreeMap::from([
                (
                    0,
                    vec![
                        hotspot(hotspot_kind::DOOR_IN, 1, 0, Some(1)),
                        hotspot(hotspot_kind::DOOR_IN, 2, 1, Some(1)),
                    ],
                ),
                (1, vec![hotspot(hotspot_kind::DOOR_OUT, 0, 1, None)]),
            ]),
            zone_extras: Vec::new(),
            characters: BTreeMap::from([(0, hero)]),
            sounds: Vec::new(),
            puzzles: BTreeMap::new(),
            actions: BTreeMap::new(),
        }
    }

    #[test]
    fn starts_in_the_centre_without_an_exit() {
        let world = World::new(&game(), 0).unwrap();
        assert_eq!(world.hero.position, Position { x: 1, y: 1 });
        assert_eq!(World::new(&game(), 2), None);
    }

    #[test]
    fn objects_and_edges_block() {
        let mut game = game();
        game.hotspots.remove(&0);
        let mut world = World::new(&game, 0).unwrap();
        assert_eq!(world.walk(&game, Direction::Right), Step::Blocked);
        assert_eq!(world.hero.facing, Direction::Right);
        assert_eq!(world.walk(&game, Direction::Left), Step::Moved);
        assert_eq!(world.walk(&game, Direction::Left), Step::Blocked);
        assert_eq!(world.hero.position, Position { x: 0, y: 1 });
        assert_eq!(world.walk(&game, Direction::Down), Step::Moved);
        assert_eq!(world.walk(&game, Direction::Down), Step::Blocked);
    }

    #[test]
    fn doors_lead_in_and_back_out() {
        let game = game();
        let mut world = World::new(&game, 0).unwrap();
        assert_eq!(world.walk(&game, Direction::Up), Step::ChangedZone);
        assert_eq!(
            (world.zone, world.hero.position),
            (1, Position { x: 0, y: 1 })
        );
        assert_eq!(world.walk(&game, Direction::Right), Step::Moved);
        assert_eq!(world.walk(&game, Direction::Left), Step::ChangedZone);
        assert_eq!(
            (world.zone, world.hero.position),
            (0, Position { x: 1, y: 0 })
        );
    }

    #[test]
    fn door_in_a_wall_leads_in_and_back_to_where_the_hero_stood() {
        let game = game();
        let mut world = World::new(&game, 0).unwrap();
        assert_eq!(world.walk(&game, Direction::Right), Step::ChangedZone);
        assert_eq!(world.zone, 1);
        world.walk(&game, Direction::Right);
        assert_eq!(world.walk(&game, Direction::Left), Step::ChangedZone);
        assert_eq!(
            (world.zone, world.hero.position),
            (0, Position { x: 1, y: 1 })
        );
    }

    #[test]
    fn hero_sprite_changes_frame_with_each_step() {
        let game = game();
        let mut world = World::new(&game, 0).unwrap();
        let tile = |world: &World| world.sprites(&game)[0].tile;
        assert_eq!(tile(&world), 100 + 8 + 1, "row 1, facing down");
        world.walk(&game, Direction::Left);
        assert_eq!(tile(&world), 100 + 16 + 3, "row 2, facing left");
        world.walk(&game, Direction::Down);
        assert_eq!(tile(&world), 100 + 8 + 1, "row 1, facing down");
    }
}
