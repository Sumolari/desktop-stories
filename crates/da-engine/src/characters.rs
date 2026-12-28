//! What the placed characters of the current zone do in each tick of normal play: the
//! character tick of `DESKADV.EXE` (`seg4:0x1018`). The engine follows it step by step,
//! also where its results look odd, so that a run makes the same moves as the original.
//!
//! For each living, enabled character, in placement order:
//! 1. A character with a weapon shoots when the hero is less than 4 cells away on both
//!    axes and in the same row or column. The shot flies one cell in each tick, is drawn
//!    for at most 3 cells, and damages the hero when it reaches the hero's cell.
//! 2. The character moves as its movement value (`CHAR`) tells:
//!    - 1: in odd ticks, towards the hero. After 15 ticks of attack, or when it hits the
//!      hero, it moves away from the hero or at random for 4 ticks.
//!    - 2: in odd ticks, towards the hero or at random, half of the time each.
//!    - 3: in odd ticks, at random. Near the hero (less than 2 cells on both axes),
//!      towards the hero half of the time.
//!    - 4: does not move, and turns to the hero.
//!    - 5: a rolling rock. In odd ticks it rolls one cell down. When it cannot roll, it
//!      starts again from its start cell.
//!
//!    A character without a weapon that tries to move onto the hero's cell damages the
//!    hero.
//! 3. The frame of its direction goes on the object layer of its cell.
//!
//! "Odd ticks" count only the ticks in which this code runs. A character moves only onto
//! a cell with an empty object layer and a floor without [`flags::STOPS_CHARACTERS`].
//! When the object layer of the next cell is not empty, the move check tries a cell to the
//! side. For a straight move, the original chooses the first side from the parity of
//! `GetTickCount()`; [`tick`] takes that choice as `side`. The walk of the hero uses the
//! same check after a bump.

use da_formats::character::Character;
use da_formats::tile::flags;
use da_formats::{GameData, GameKind};

use crate::controls::Heading;
use crate::random::Random;
use crate::rules::Rules;
use crate::state::Event;
use crate::world::{FLOOR_LAYER, OBJECT_LAYER, PlacedCharacter, Position, Shot, World};
use crate::yoda;

/// A shot is drawn while it has flown fewer ticks than this.
const SHOT_TICKS: u16 = 4;
/// Characters with a weapon shoot at a hero nearer than this on both axes.
const SHOT_DISTANCE: i32 = 4;
/// Movement 3 goes towards a hero nearer than this on both axes.
const CHASE_DISTANCE: i32 = 2;
/// Movement 1 attacks for this many ticks before it retreats.
const ATTACK_TICKS: u16 = 15;
/// Movement 1 retreats until its counter is above this.
const RETREAT_TICKS: u16 = 3;
/// Movement 1 retreats when a hit makes its counter larger than this.
const HITS_BEFORE_RETREAT: u16 = 1;
/// The frame that the original uses when a character has no frame for a direction.
pub(crate) const FALLBACK_FRAME: usize = 1;

/// A cell or a step, with signed coordinates: the move check can give cells outside the
/// zone.
pub(crate) type Cell = (i32, i32);

/// The movement values of the `CHAR` section.
mod movement {
    pub const ATTACK_AND_RETREAT: u16 = 1;
    pub const CHASE: u16 = 2;
    pub const WANDER: u16 = 3;
    pub const SIT: u16 = 4;
    pub const ROLL: u16 = 5;
}

/// Runs the characters of the current zone for one tick. `side` is +1 or -1: the first
/// side that the move check tries.
pub(crate) fn tick(
    world: &mut World,
    game: &GameData,
    random: &mut Random,
    side: i32,
    events: &mut Vec<Event>,
) {
    if game.kind == GameKind::Yoda {
        yoda::characters::tick(world, game, random, side, events);
        return;
    }
    world.character_ticks = world.character_ticks.wrapping_add(1);
    let odd = world.character_ticks % 2 == 1;
    let hero = cell(world.hero.position);
    for index in 0..world.zone_state().characters.len() {
        let mut placed = world.zone_state().characters[index];
        let Some(number) = placed.character else {
            continue;
        };
        let Some(character) = game.characters.get(&number) else {
            // The original stops the loop here.
            return;
        };
        let weapon = character
            .reference
            .and_then(|weapon| game.characters.get(&weapon));
        if placed.enabled {
            let mut run = Run {
                game,
                world: &mut *world,
                random: &mut *random,
                events: &mut *events,
                character,
                weapon,
                hero,
                side,
            };
            if let Some(weapon) = weapon {
                run.shoot(&mut placed, weapon);
            }
            let step = run.step(&mut placed, odd);
            run.draw(&mut placed, step);
        } else if let Some(weapon) = weapon {
            end_shot(world, &mut placed, weapon);
        }
        world.zone_state_mut().characters[index] = placed;
    }
}

/// The result of the movement of one character.
#[derive(Debug, Clone, Copy, Default)]
struct Move {
    /// Also the direction of the frame.
    step: Cell,
    moved: bool,
    /// A rock that stopped goes back to its start cell.
    rock_back: bool,
}

struct Run<'a> {
    game: &'a GameData,
    world: &'a mut World,
    random: &'a mut Random,
    events: &'a mut Vec<Event>,
    character: &'a Character,
    weapon: Option<&'a Character>,
    hero: Cell,
    side: i32,
}

impl Run<'_> {
    fn shoot(&mut self, placed: &mut PlacedCharacter, weapon: &Character) {
        let mut fired = false;
        if placed.shot.ticks == 0 {
            let (x, y) = cell(placed.position);
            let (hero_x, hero_y) = self.hero;
            if (x - hero_x).abs() >= SHOT_DISTANCE || (y - hero_y).abs() >= SHOT_DISTANCE {
                return;
            }
            placed.shot.position = placed.position;
            if x == hero_x {
                if y != hero_y {
                    placed.shot.dy = (hero_y - y).signum();
                }
                placed.shot.dx = 0;
                if !self.fires() {
                    placed.shot.dy = 0;
                    return;
                }
                fired = true;
            } else if y == hero_y {
                placed.shot.dx = (hero_x - x).signum();
                placed.shot.dy = 0;
                if !self.fires() {
                    placed.shot.dx = 0;
                    return;
                }
                fired = true;
            }
            // Out of line, the original goes on with the old step, which is (0, 0) here:
            // the shot cannot move, and ends below.
        }
        let frame = shot_frame(weapon, (placed.shot.dx, placed.shot.dy));
        placed.shot.ticks += 1;
        let from = cell(placed.shot.position);
        let mut moved = false;
        if check_move(
            self.world,
            from,
            (placed.shot.dx, placed.shot.dy),
            self.side,
        ) == MoveCheck::Free
        {
            let target = (from.0 + placed.shot.dx, from.1 + placed.shot.dy);
            if target == self.hero {
                placed.shot.dx = 0;
                placed.shot.dy = 0;
                self.weapon_sound();
                self.world.hurt(self.character.damage);
                self.events.push(hurt_sound(self.game));
            } else if let Some(position) = position(target) {
                placed.shot.position = position;
                moved = true;
                if placed.shot.ticks == 1 && fired {
                    self.weapon_sound();
                }
            }
        } else {
            placed.shot.dx = 0;
            placed.shot.dy = 0;
        }
        let at = cell(placed.shot.position);
        let previous = (at.0 - placed.shot.dx, at.1 - placed.shot.dy);
        if moved && placed.shot.ticks < SHOT_TICKS {
            set_object(self.world, previous, None);
            set_object(self.world, at, frame);
        } else {
            if object_at(self.world, previous) == frame {
                set_object(self.world, previous, None);
            }
            reset_shot(placed);
        }
    }

    /// Movement 4 shoots in a quarter of the ticks, the others in a seventh.
    fn fires(&mut self) -> bool {
        let number = self.random.rand();
        if self.character.movement == movement::SIT {
            number.is_multiple_of(4)
        } else {
            number % 7 == 3
        }
    }

    fn weapon_sound(&mut self) {
        if let Some(sound) = self.weapon.and_then(|weapon| weapon.reference) {
            self.events.push(Event::Sound { sound });
        }
    }

    /// -1, 0 or 1, from two calls of `rand()`: first x, then y.
    fn random_step(&mut self) -> Cell {
        let mut one = || i32::from(self.random.rand() % 3) - 1;
        let x = one();
        (x, one())
    }

    fn towards_hero(&self, placed: &PlacedCharacter) -> Cell {
        let (x, y) = cell(placed.position);
        ((self.hero.0 - x).signum(), (self.hero.1 - y).signum())
    }

    fn step(&mut self, placed: &mut PlacedCharacter, odd: bool) -> Move {
        match self.character.movement {
            movement::ATTACK_AND_RETREAT if odd => self.attack_and_retreat(placed),
            movement::CHASE if odd => {
                let step = if self.random.rand() & 1 == 0 {
                    self.random_step()
                } else {
                    self.towards_hero(placed)
                };
                self.walk(placed, step)
            }
            movement::WANDER if odd => {
                let (x, y) = cell(placed.position);
                let near = (x - self.hero.0).abs() < CHASE_DISTANCE
                    && (y - self.hero.1).abs() < CHASE_DISTANCE;
                let step = if near && self.random.rand() & 1 != 0 {
                    self.towards_hero(placed)
                } else {
                    self.random_step()
                };
                self.walk(placed, step)
            }
            movement::SIT => Move {
                step: self.towards_hero(placed),
                ..Move::default()
            },
            movement::ROLL => self.roll(placed, odd),
            // Movement 6 is not used by the data. For other values the original keeps the
            // step of the character before; the engine does not move.
            _ => Move::default(),
        }
    }

    fn attack_and_retreat(&mut self, placed: &mut PlacedCharacter) -> Move {
        let step = if placed.retreating {
            let step = if self.random.rand() & 1 == 0 {
                let (x, y) = self.towards_hero(placed);
                (-x, -y)
            } else {
                self.random_step()
            };
            placed.counter += 1;
            if placed.counter > RETREAT_TICKS {
                placed.retreating = false;
                placed.counter = 0;
            }
            step
        } else {
            self.towards_hero(placed)
        };
        let mut step = self.checked(placed, step);
        if self.hits_hero(placed, &mut step) {
            placed.counter += 1;
            if placed.counter > HITS_BEFORE_RETREAT {
                placed.retreating = true;
                placed.counter = 0;
            }
        }
        let result = self.commit(placed, step);
        if !placed.retreating {
            placed.counter += 1;
            if placed.counter >= ATTACK_TICKS {
                placed.retreating = true;
                placed.counter = 0;
            }
        }
        result
    }

    fn walk(&mut self, placed: &mut PlacedCharacter, step: Cell) -> Move {
        let mut step = self.checked(placed, step);
        self.hits_hero(placed, &mut step);
        self.commit(placed, step)
    }

    /// The step after the move check.
    fn checked(&self, placed: &PlacedCharacter, step: Cell) -> Cell {
        match check_move(self.world, cell(placed.position), step, self.side) {
            MoveCheck::Stop => (0, 0),
            MoveCheck::Free => step,
            MoveCheck::Turn((dx, dy)) => (step.0 + dx, step.1 + dy),
        }
    }

    /// A step onto the hero's cell stops, and a character without a weapon damages the
    /// hero.
    fn hits_hero(&mut self, placed: &PlacedCharacter, step: &mut Cell) -> bool {
        let (x, y) = cell(placed.position);
        if (x + step.0, y + step.1) != self.hero {
            return false;
        }
        *step = (0, 0);
        if self.weapon.is_none() {
            self.events.push(hurt_sound(self.game));
            self.world.hurt(self.character.damage);
        }
        true
    }

    /// Moves when the object layer of the target is empty and its floor allows it. A step
    /// of (0, 0) tests the character's own cell, which holds its frame.
    fn commit(&mut self, placed: &mut PlacedCharacter, step: Cell) -> Move {
        let (x, y) = cell(placed.position);
        let target = (x + step.0, y + step.1);
        if object_at(self.world, target).is_some() {
            return Move::default();
        }
        let floor_allows = tile_at(self.world, target, FLOOR_LAYER)
            .and_then(|floor| self.world_tile(floor))
            .is_some_and(|floor| !floor.has(flags::STOPS_CHARACTERS));
        let destination = position(target).filter(|_| floor_allows);
        if let Some(destination) = destination {
            placed.position = destination;
        }
        Move {
            step,
            moved: destination.is_some(),
            rock_back: false,
        }
    }

    fn roll(&mut self, placed: &mut PlacedCharacter, odd: bool) -> Move {
        if placed.shot.ticks == 0 {
            placed.shot.position = placed.position;
            placed.shot.ticks = 1;
        }
        if !placed.rolling {
            placed.position = placed.shot.position;
            placed.rolling = true;
        }
        if !odd {
            return Move::default();
        }
        let step = (0, 1);
        let (x, y) = cell(placed.position);
        let (hero_x, hero_y) = self.hero;
        let hits = ((x, y) == self.hero && hero_y == 0) || (x == hero_x && y == hero_y - 1);
        if hits && self.weapon.is_none() {
            self.events.push(hurt_sound(self.game));
            self.world.hurt(self.character.damage);
        }
        let below = (x, y + 1);
        let down = Move {
            step,
            moved: true,
            rock_back: false,
        };
        if check_move(self.world, (x, y), step, self.side) == MoveCheck::Free {
            placed.position.y += 1;
            return down;
        }
        match object_at(self.world, below) {
            Some(0) => Move {
                step,
                ..Move::default()
            },
            // Outside the zone the original reads a tile that does not exist; the engine
            // stops the rock.
            Some(tile)
                if self
                    .world_tile(tile)
                    .is_some_and(|tile| tile.has(flags::ENEMY)) =>
            {
                placed.position.y += 1;
                down
            }
            _ => {
                placed.rolling = false;
                Move {
                    rock_back: true,
                    ..Move::default()
                }
            }
        }
    }

    fn world_tile(&self, tile: u16) -> Option<&'_ da_formats::tile::Tile> {
        self.game.tiles.get(usize::from(tile))
    }

    fn draw(&mut self, placed: &mut PlacedCharacter, result: Move) {
        let at = cell(placed.position);
        let mut step = result.step;
        if step == (0, 0) {
            step = self.towards_hero(placed);
        } else if result.moved {
            set_object(self.world, (at.0 - step.0, at.1 - step.1), None);
        }
        if result.rock_back {
            set_object(self.world, at, None);
            placed.position = placed.shot.position;
            placed.roll_frame = 0;
        } else if self.character.movement == movement::ROLL {
            // The directions of the four roll frames (`seg4:0x1DF9`): up, down, left, down-left.
            let column = match placed.roll_frame {
                0 => 0,
                1 => 1,
                2 => 3,
                _ => 4,
            };
            set_object(self.world, at, character_frame(self.character, column));
            placed.roll_frame = (placed.roll_frame + 1) % 4;
        } else {
            set_object(
                self.world,
                at,
                character_frame(self.character, column(step)),
            );
        }
    }
}

/// The result of the move check of the original (`seg3:0x2710`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MoveCheck {
    /// The target is outside the zone, or it and the cells to its side are not empty.
    Stop,
    /// The object layer of the target is empty.
    Free,
    /// A cell to the side of the target is empty: add this to the step.
    Turn(Cell),
}

/// Tests a step from `from`. When the object layer of the target is not empty, it tries
/// cells to the side: for a vertical step first x - `side`, then x + `side`; for a
/// horizontal step the same with y; for other steps first the target without its x change,
/// then without its y change. The original tests only one bound of each side cell, and a
/// cell outside the zone counts as empty.
pub(crate) fn check_move(world: &World, from: Cell, (dx, dy): Cell, side: i32) -> MoveCheck {
    let zone = &world.zone_state().zone;
    let width = i32::try_from(zone.width).unwrap_or(i32::MAX);
    let height = i32::try_from(zone.height).unwrap_or(i32::MAX);
    let (x, y) = (from.0 + dx, from.1 + dy);
    if x < 0 || y < 0 || x >= width || y >= height {
        return MoveCheck::Stop;
    }
    let empty = |cell: Cell| object_at(world, cell).is_none();
    if empty((x, y)) {
        return MoveCheck::Free;
    }
    let tries: [Option<Cell>; 2] = if dx == 0 && dy != 0 {
        [
            Some((x - side, y)).filter(|cell| cell.0 >= 0),
            Some((x + side, y)).filter(|cell| cell.0 < width),
        ]
    } else if dy == 0 && dx != 0 {
        [
            Some((x, y - side)).filter(|cell| cell.1 >= 0),
            Some((x, y + side)).filter(|cell| cell.1 < height),
        ]
    } else {
        [
            Some((if dx < 0 { x + 1 } else { x - 1 }, y)),
            Some((x, if dy < 0 { y + 1 } else { y - 1 })),
        ]
    };
    let Some((side_x, side_y)) = tries.into_iter().flatten().find(|&cell| empty(cell)) else {
        return MoveCheck::Stop;
    };
    match (side_y.cmp(&y), side_x.cmp(&x)) {
        (std::cmp::Ordering::Less, _) => MoveCheck::Turn((0, -1)),
        (std::cmp::Ordering::Greater, _) => MoveCheck::Turn((0, 1)),
        (_, std::cmp::Ordering::Less) => MoveCheck::Turn((-1, 0)),
        (_, std::cmp::Ordering::Greater) => MoveCheck::Turn((1, 0)),
        _ => MoveCheck::Stop,
    }
}

/// A disabled character's shot ends, as the original does in each tick.
pub(crate) fn end_shot(world: &mut World, placed: &mut PlacedCharacter, weapon: &Character) {
    hide_shot(world, placed, weapon);
    reset_shot(placed);
}

/// Takes the picture of a shot off the zone. The shot itself goes on.
pub(crate) fn hide_shot(world: &mut World, placed: &PlacedCharacter, weapon: &Character) {
    let at = cell(placed.shot.position);
    if object_at(world, at) == shot_frame(weapon, (placed.shot.dx, placed.shot.dy)) {
        set_object(world, at, None);
    }
}

pub(crate) fn reset_shot(placed: &mut PlacedCharacter) {
    placed.shot = Shot {
        position: placed.position,
        ..Shot::NONE
    };
}

/// The frame of a shot: the weapon's frame for its direction. A shot without a
/// direction has none.
pub(crate) fn shot_frame(weapon: &Character, step: Cell) -> Option<u16> {
    let column = match step {
        (-1, _) => 3,
        (1, _) => 6,
        (0, -1) => 0,
        (0, 1) => 1,
        _ => return None,
    };
    weapon.frames[column]
}

/// The frame column of a direction, from all 8 columns as for the hero: the character tick
/// (`seg4:0x1E9F`) uses the frame routine of the hero (`seg3:0x754`).
pub(crate) fn column((dx, dy): Cell) -> usize {
    let sign = |value: i32| i8::try_from(value.signum()).unwrap_or(0);
    Heading::new(sign(dx), sign(dy)).frame_column()
}

fn character_frame(character: &Character, column: usize) -> Option<u16> {
    character.frames[column].or(character.frames[FALLBACK_FRAME])
}

pub(crate) fn cell(position: Position) -> Cell {
    (
        i32::try_from(position.x).unwrap_or(i32::MAX),
        i32::try_from(position.y).unwrap_or(i32::MAX),
    )
}

pub(crate) fn position((x, y): Cell) -> Option<Position> {
    Some(Position {
        x: usize::try_from(x).ok()?,
        y: usize::try_from(y).ok()?,
    })
}

/// The tile on `layer` of `at`. Like the original, a cell outside the zone has none.
pub(crate) fn tile_at(world: &World, at: Cell, layer: usize) -> Option<u16> {
    world.zone_state().tile(position(at)?, layer)
}

pub(crate) fn object_at(world: &World, at: Cell) -> Option<u16> {
    tile_at(world, at, OBJECT_LAYER)
}

pub(crate) fn set_object(world: &mut World, at: Cell, tile: Option<u16>) {
    if let Some(at) = position(at) {
        world.zone_state_mut().set_tile(at, OBJECT_LAYER, tile);
    }
}

fn hurt_sound(game: &GameData) -> Event {
    Event::Sound {
        sound: Rules::of(game.kind).sounds.hurt,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use da_formats::character::{CharacterKind, FRAME_COUNT};
    use da_formats::tile::{TILE_PIXELS, Tile};
    use da_formats::zone::Zone;
    use da_formats::zone_extras::{CharacterPlacement, ZoneExtras};

    use super::*;
    use crate::random::Sequence;
    use crate::test_game::{self, FLOOR};
    use crate::world::Health;

    pub(crate) const SIZE: usize = 7;
    pub(crate) const ENEMY_FRAME: u16 = 10;
    pub(crate) const SHOT_FRAME: u16 = 30;
    pub(crate) const ENEMY: u16 = 1;
    pub(crate) const WEAPON: u16 = 2;
    pub(crate) const DAMAGE: u16 = 20;
    pub(crate) const WEAPON_SOUND: u16 = 9;

    pub(crate) fn tile(flags: u32) -> Tile {
        Tile {
            flags,
            pixels: Box::new([0; TILE_PIXELS]),
        }
    }

    /// An enemy whose frame in column `c` is `ENEMY_FRAME + c`, so that a test can see its
    /// direction, and its weapon.
    pub(crate) fn enemy(movement: u16, armed: bool) -> Character {
        Character {
            name: "Enemy".into(),
            kind: CharacterKind::Enemy,
            movement,
            frames: std::array::from_fn(|c| Some(ENEMY_FRAME + u16::try_from(c).unwrap())),
            reference: armed.then_some(WEAPON),
            health: 2,
            damage: DAMAGE,
        }
    }

    pub(crate) fn weapon() -> Character {
        Character {
            name: "Weapon".into(),
            kind: CharacterKind::Weapon,
            movement: 0,
            frames: std::array::from_fn(|c| Some(SHOT_FRAME + u16::try_from(c).unwrap())),
            reference: Some(WEAPON_SOUND),
            health: 0,
            damage: 0,
        }
    }

    /// A 7 × 7 zone of floor with the enemy at `at` and the hero at `hero`.
    pub(crate) fn world_with(
        character: Character,
        at: (u16, u16),
        hero: Position,
    ) -> (GameData, World) {
        let mut game = test_game::game();
        game.hotspots.clear();
        game.zones[0] = Zone {
            width: SIZE,
            height: SIZE,
            kind: 0,
            unknown: 0,
            cells: vec![[Some(FLOOR), None, None]; SIZE * SIZE],
        };
        while game.tiles.len() < usize::from(SHOT_FRAME) + FRAME_COUNT {
            game.tiles.push(tile(flags::CHARACTER | flags::ENEMY));
        }
        game.characters.insert(ENEMY, character);
        game.characters.insert(WEAPON, weapon());
        game.zone_extras = vec![ZoneExtras {
            characters: vec![CharacterPlacement {
                character: ENEMY,
                x: at.0,
                y: at.1,
                ..CharacterPlacement::default()
            }],
            ..Default::default()
        }];
        let mut world = World::new(&game, 0).unwrap();
        world.hero.position = hero;
        world.zone_state_mut().place_characters(&game);
        (game, world)
    }

    fn run(game: &GameData, world: &mut World, numbers: Vec<u16>, ticks: usize) -> Vec<Event> {
        let mut random = Random::new(Sequence::new(numbers));
        let mut events = Vec::new();
        for _ in 0..ticks {
            tick(world, game, &mut random, 1, &mut events);
        }
        events
    }

    pub(crate) fn placed(world: &World) -> PlacedCharacter {
        world.zone_state().characters[0]
    }

    pub(crate) fn at(x: usize, y: usize) -> Position {
        Position { x, y }
    }

    #[test]
    fn a_chasing_enemy_moves_towards_the_hero_in_odd_ticks_only() {
        let (game, mut world) = world_with(enemy(movement::CHASE, false), (0, 0), at(5, 5));
        run(&game, &mut world, vec![1], 1);
        assert_eq!(placed(&world).position, at(1, 1));
        assert_eq!(world.zone_state().tile(at(0, 0), OBJECT_LAYER), None);
        assert_eq!(
            world.zone_state().tile(at(1, 1), OBJECT_LAYER),
            Some(ENEMY_FRAME + 7)
        );
        run(&game, &mut world, vec![1], 1);
        assert_eq!(placed(&world).position, at(1, 1));
    }

    #[test]
    fn an_enemy_without_a_weapon_hurts_the_hero_instead_of_moving_onto_it() {
        let (game, mut world) = world_with(enemy(movement::CHASE, false), (2, 3), at(3, 3));
        let events = run(&game, &mut world, vec![1], 1);
        assert_eq!(placed(&world).position, at(2, 3));
        assert!(events.contains(&hurt_sound(&game)));
        assert_eq!(
            world.health,
            Health {
                level: 1,
                points: 11
            }
        );
    }

    #[test]
    fn a_sitting_enemy_turns_to_the_hero() {
        let (game, mut world) = world_with(enemy(movement::SIT, false), (3, 5), at(3, 1));
        run(&game, &mut world, Vec::new(), 2);
        assert_eq!(placed(&world).position, at(3, 5));
        assert_eq!(
            world.zone_state().tile(at(3, 5), OBJECT_LAYER),
            Some(ENEMY_FRAME)
        );
    }

    #[test]
    fn a_floor_that_stops_characters_is_not_entered() {
        let (mut game, mut world) = world_with(enemy(movement::CHASE, false), (0, 0), at(5, 5));
        let stop = u16::try_from(game.tiles.len()).unwrap();
        game.tiles
            .push(tile(flags::FLOOR | flags::STOPS_CHARACTERS));
        world
            .zone_state_mut()
            .set_tile(at(1, 1), FLOOR_LAYER, Some(stop));
        run(&game, &mut world, vec![1], 1);
        assert_eq!(placed(&world).position, at(0, 0));
    }

    /// A sitting enemy fires when `rand() & 3 == 0`. The shot flies down the column and
    /// reaches the hero in the third tick.
    #[test]
    fn a_shot_flies_along_the_column_and_hurts_the_hero() {
        let (game, mut world) = world_with(enemy(movement::SIT, true), (3, 0), at(3, 3));
        let first = run(&game, &mut world, vec![0], 1);
        assert_eq!(
            first,
            [Event::Sound {
                sound: WEAPON_SOUND
            }]
        );
        assert_eq!(
            world.zone_state().tile(at(3, 1), OBJECT_LAYER),
            Some(SHOT_FRAME + 1)
        );
        run(&game, &mut world, vec![0], 1);
        assert_eq!(
            world.zone_state().tile(at(3, 2), OBJECT_LAYER),
            Some(SHOT_FRAME + 1)
        );
        let hit = run(&game, &mut world, vec![0], 1);
        assert_eq!(
            hit,
            [
                Event::Sound {
                    sound: WEAPON_SOUND
                },
                hurt_sound(&game)
            ]
        );
        assert_eq!(world.zone_state().tile(at(3, 2), OBJECT_LAYER), None);
        assert_eq!(placed(&world).shot.ticks, 0);
        assert_eq!(world.health.points, 11);
    }

    #[test]
    fn a_disabled_enemy_does_not_move_and_its_shot_ends() {
        let (game, mut world) = world_with(enemy(movement::SIT, true), (3, 0), at(3, 3));
        run(&game, &mut world, vec![0], 1);
        world.zone_state_mut().characters[0].enabled = false;
        run(&game, &mut world, vec![0], 1);
        assert_eq!(world.zone_state().tile(at(3, 1), OBJECT_LAYER), None);
        assert_eq!(placed(&world).shot.ticks, 0);
    }

    #[test]
    fn a_rock_rolls_down_and_starts_again_when_it_stops() {
        let (game, mut world) = world_with(enemy(movement::ROLL, false), (5, 4), at(0, 0));
        run(&game, &mut world, Vec::new(), 1);
        assert_eq!(placed(&world).position, at(5, 5));
        run(&game, &mut world, Vec::new(), 2);
        assert_eq!(placed(&world).position, at(5, 6));
        run(&game, &mut world, Vec::new(), 2);
        assert_eq!(placed(&world).position, at(5, 4));
        assert_eq!(world.zone_state().tile(at(5, 6), OBJECT_LAYER), None);
    }

    #[test]
    fn a_rolling_rock_shows_the_frames_of_up_down_left_and_down_left() {
        let (game, mut world) = world_with(enemy(movement::ROLL, false), (5, 0), at(0, 9));
        let mut frames = Vec::new();
        for _ in 0..5 {
            run(&game, &mut world, Vec::new(), 1);
            frames.push(
                world
                    .zone_state()
                    .tile(placed(&world).position, OBJECT_LAYER),
            );
        }
        let frame = |column| Some(ENEMY_FRAME + column);
        assert_eq!(frames, [frame(0), frame(1), frame(3), frame(4), frame(0)]);
    }

    #[test]
    fn the_move_check_turns_to_a_free_side_cell() {
        let (_game, mut world) = world_with(enemy(movement::SIT, false), (3, 3), at(0, 0));
        world
            .zone_state_mut()
            .set_tile(at(3, 2), OBJECT_LAYER, Some(1));
        assert_eq!(check_move(&world, (1, 1), (0, 1), 1), MoveCheck::Free);
        assert_eq!(
            check_move(&world, (3, 3), (0, -1), 1),
            MoveCheck::Turn((-1, 0))
        );
        assert_eq!(
            check_move(&world, (3, 3), (0, -1), -1),
            MoveCheck::Turn((1, 0))
        );
        assert_eq!(check_move(&world, (0, 0), (-1, 0), 1), MoveCheck::Stop);
        world
            .zone_state_mut()
            .set_tile(at(1, 0), OBJECT_LAYER, Some(1));
        assert_eq!(
            check_move(&world, (0, 1), (1, -1), 1),
            MoveCheck::Turn((-1, 0))
        );
    }
}
