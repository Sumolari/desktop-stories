//! What the placed characters of the current zone do in each tick in Yoda Stories
//! (`YODESK.EXE`, 0x404770). Each step follows the original, also the order of the `rand`
//! calls.
//!
//! The differences from Indiana Jones ([`crate::characters`]): other movements, a wait that
//! also holds a stunned character, way points, and a frame that all placed characters with the
//! same number share.

use da_formats::GameData;
use da_formats::character::Character;
use da_formats::tile::flags;

use crate::characters::{
    Cell, FALLBACK_FRAME, MoveCheck, cell, check_move, column, end_shot, object_at, position,
    reset_shot, set_object, shot_frame, tile_at,
};
use crate::random::Random;
use crate::rules::Rules;
use crate::state::Event;
use crate::world::{FLOOR_LAYER, PlacedCharacter, World};

use super::damage_of;

mod movement {
    pub const ATTACK_AND_RETREAT: u16 = 1;
    pub const STAY_NEAR: u16 = 2;
    pub const WANDER: u16 = 3;
    pub const SIT: u16 = 4;
    pub const APPROACH: u16 = 6;
    pub const PATROL_AND_CHASE: u16 = 7;
    pub const PATROL_AND_WANDER: u16 = 8;
    pub const PATROL: u16 = 9;
    pub const WAY_POINTS: u16 = 10;
    pub const FLEE: u16 = 11;
    pub const ANIMATION: u16 = 12;
}

const SHOT_TICKS: u16 = 4;
const SHOT_DISTANCE: i32 = 4;
const NEAR_DISTANCE: i32 = 2;
const FLEE_DISTANCE: i32 = 6;
const ATTACK_TICKS: u16 = 14;
const RETREAT_TICKS: u16 = 3;
const HITS_BEFORE_RETREAT: u16 = 1;
const HITS_BEFORE_BACK_OFF: u16 = 4;
/// The way point index goes from −1 to 2, and the target is the way point after it.
const LAST_WAY_POINT_INDEX: i16 = 2;
const LAST_ANIMATION_FRAME: i16 = 5;
/// The original looks for a free cell without a limit in movement 11. The engine stops.
const FLEE_TRIES: usize = 1000;

/// The headings of [`CharacterMind::heading`].
const DOWN: i16 = 0;
const RIGHT: i16 = 1;
const LEFT: i16 = 2;

/// What a placed character of Yoda Stories remembers, next to the values that both games
/// have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterMind {
    /// Movement 6: not 0 while the character comes to the hero.
    pub approach: u16,
    /// The ticks that the character stands still and starts no shot.
    pub wait: i16,
    /// 0 down, 1 right, 2 left, −1 up.
    pub heading: i16,
    /// The character has not set its frame yet. Always true for a character that wanders.
    pub first_draw: bool,
    /// Movement 10: the way point. Movement 12: the frame.
    pub index: i16,
}

impl Default for CharacterMind {
    fn default() -> Self {
        Self {
            approach: 0,
            wait: 0,
            heading: RIGHT,
            first_draw: true,
            index: 0,
        }
    }
}

/// Runs the characters of the current zone for one tick. `side` as in
/// [`crate::characters::tick`].
pub(crate) fn tick(
    world: &mut World,
    game: &GameData,
    random: &mut Random,
    side: i32,
    events: &mut Vec<Event>,
) {
    world.character_ticks = world.character_ticks.wrapping_add(1);
    let hero = cell(world.hero.position);
    let mut turns = false;
    for index in 0..world.zone_state().characters.len() {
        let mut placed = world.zone_state().characters[index];
        let Some(number) = placed.character else {
            continue;
        };
        let Some(character) = game.characters.get(&number) else {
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
                number,
                weapon,
                index,
                hero,
                side,
                turns,
            };
            if let Some(weapon) = weapon {
                run.shoot(&mut placed, weapon);
            }
            let result = run.step(&mut placed);
            run.draw(&mut placed, result);
            turns = run.turns;
        } else if let Some(weapon) = weapon {
            end_shot(world, &mut placed, weapon);
        }
        world.zone_state_mut().characters[index] = placed;
    }
}

/// The zone entry puts frame 1 of each placed character on the zone (0x404660).
pub(crate) fn reset_frames(world: &mut World, game: &GameData) {
    let numbers: Vec<u16> = world
        .zone_state()
        .characters
        .iter()
        .filter(|placed| placed.enabled)
        .filter_map(|placed| placed.character)
        .collect();
    for number in numbers {
        if let Some(frame) = game
            .characters
            .get(&number)
            .and_then(|character| character.frames[FALLBACK_FRAME])
            && let Some(yoda) = &mut world.yoda
        {
            yoda.frames.insert(number, frame);
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Move {
    step: Cell,
    moved: bool,
}

struct Run<'a> {
    game: &'a GameData,
    world: &'a mut World,
    random: &'a mut Random,
    events: &'a mut Vec<Event>,
    character: &'a Character,
    number: u16,
    weapon: Option<&'a Character>,
    index: usize,
    hero: Cell,
    side: i32,
    /// The move check may turn a step to a side. One flag of the original serves all the
    /// characters of a tick.
    turns: bool,
}

impl Run<'_> {
    fn odd_tick(&self) -> bool {
        self.world.character_ticks % 2 == 1
    }

    fn odd_number(&mut self) -> bool {
        self.random.rand() & 1 != 0
    }

    fn below(&mut self, limit: u16) -> i16 {
        (self.random.rand() % limit).cast_signed()
    }

    fn random_step(&mut self) -> Cell {
        let x = i32::from(self.below(3)) - 1;
        (x, i32::from(self.below(3)) - 1)
    }

    fn distance(&self, placed: &PlacedCharacter) -> Cell {
        let (x, y) = cell(placed.position);
        (self.hero.0 - x, self.hero.1 - y)
    }

    fn towards_hero(&self, placed: &PlacedCharacter) -> Cell {
        let (dx, dy) = self.distance(placed);
        (dx.signum(), dy.signum())
    }

    fn away_from_hero(&self, placed: &PlacedCharacter) -> Cell {
        let (dx, dy) = self.towards_hero(placed);
        (-dx, -dy)
    }

    fn hero_is_nearer_than(&self, placed: &PlacedCharacter, distance: i32) -> bool {
        let (dx, dy) = self.distance(placed);
        dx.abs() < distance && dy.abs() < distance
    }

    /// While a character waits, the original does not skip a shot that has not started: it
    /// flies in no direction from its last position, shows nothing, and counts its ticks. The
    /// character starts a new shot only after these ticks.
    fn shoot(&mut self, placed: &mut PlacedCharacter, weapon: &Character) {
        let mut fired = false;
        if placed.shot.ticks == 0 && placed.mind.wait < 1 {
            if !self.hero_is_nearer_than(placed, SHOT_DISTANCE) {
                return;
            }
            placed.shot.position = placed.position;
            let (dx, dy) = self.distance(placed);
            // Out of line, the original goes on with the old step, which is (0, 0) here.
            if dx == 0 || dy == 0 {
                fired = self.random.rand() % 7 == 3;
                if !fired {
                    placed.shot.dx = 0;
                    placed.shot.dy = 0;
                    return;
                }
                placed.shot.dx = dx.signum();
                placed.shot.dy = if dx == 0 { dy.signum() } else { 0 };
            }
        }
        let step = (placed.shot.dx, placed.shot.dy);
        let frame = shot_frame(weapon, step);
        placed.shot.ticks += 1;
        let from = cell(placed.shot.position);
        let target = (from.0 + step.0, from.1 + step.1);
        let free = check_move(self.world, from, step, self.side) == MoveCheck::Free;
        let landed = position(target).filter(|_| free && target != self.hero);
        if let Some(position) = landed {
            placed.shot.position = position;
            if fired && let Some(sound) = weapon.reference {
                self.events.push(Event::Sound { sound });
            }
            if placed.shot.ticks < SHOT_TICKS {
                set_object(self.world, from, None);
                set_object(self.world, target, frame);
                return;
            }
        } else if free {
            let damage = self.character.damage.cast_signed();
            self.world.change_health(-damage, self.events);
            self.hurt_sound();
        }
        if object_at(self.world, from) == frame {
            set_object(self.world, from, None);
        }
        reset_shot(placed);
    }

    fn hurt_sound(&mut self) {
        self.events.push(Event::Sound {
            sound: Rules::of(self.game.kind).sounds.hurt,
        });
    }

    fn hurt_hero(&mut self) {
        if let Some(damage) = damage_of(self.character) {
            self.hurt_sound();
            self.world.change_health(-damage, self.events);
        }
    }

    fn step(&mut self, placed: &mut PlacedCharacter) -> Move {
        let kind = self.character.movement;
        let waits = !matches!(kind, movement::SIT | movement::FLEE | movement::ANIMATION);
        if waits && placed.mind.wait != 0 {
            placed.mind.wait -= 1;
            return Move::default();
        }
        match kind {
            movement::ATTACK_AND_RETREAT if self.odd_number() => self.attack_and_retreat(placed),
            movement::STAY_NEAR if self.odd_number() => {
                let step = if self.hero_is_nearer_than(placed, NEAR_DISTANCE) {
                    if self.odd_number() {
                        self.turns = true;
                        self.towards_hero(placed)
                    } else {
                        self.random_step()
                    }
                } else {
                    self.turns = false;
                    heading_step(placed.mind.heading)
                };
                let step = self.checked_or_wait(placed, step, |run| run.below(3));
                self.hit_and_commit(placed, step, true)
            }
            movement::WANDER if self.odd_number() => {
                let near = self.hero_is_nearer_than(placed, NEAR_DISTANCE);
                let step = if near && self.odd_number() {
                    self.towards_hero(placed)
                } else {
                    self.random_step()
                };
                let step = self.checked(placed, step);
                self.hit_and_commit(placed, step, self.weapon.is_none())
            }
            movement::SIT => Move {
                step: self.towards_hero(placed),
                moved: false,
            },
            movement::APPROACH if self.world.character_ticks.is_multiple_of(3) => {
                self.approach(placed)
            }
            movement::PATROL_AND_CHASE if self.odd_number() => {
                self.turns = self.hero_is_nearer_than(placed, NEAR_DISTANCE);
                let step = if self.turns {
                    self.towards_hero(placed)
                } else {
                    heading_step(placed.mind.heading)
                };
                let step = self.checked_or_wait(placed, step, |run| run.below(8));
                self.hit_and_commit(placed, step, true)
            }
            movement::PATROL_AND_WANDER => self.patrol_and_wander(placed),
            movement::PATROL if self.odd_tick() => {
                self.turns = false;
                let step = heading_step(placed.mind.heading);
                let step = self.checked_or_wait(placed, step, |run| run.below(3));
                self.hit_and_commit(placed, step, self.weapon.is_none())
            }
            movement::WAY_POINTS if self.odd_tick() => {
                let step = self.way_point_step(placed);
                self.hit_and_commit(placed, step, true)
            }
            movement::FLEE => self.flee(placed),
            _ => Move::default(),
        }
    }

    fn attack_and_retreat(&mut self, placed: &mut PlacedCharacter) -> Move {
        let step = if placed.retreating {
            let step = if self.odd_number() {
                self.random_step()
            } else {
                self.away_from_hero(placed)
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
        if self.hits_hero(placed, &mut step, true) {
            placed.counter += 1;
            if placed.counter > HITS_BEFORE_RETREAT {
                placed.retreating = true;
                placed.counter = 0;
            }
        }
        let result = self.commit(placed, step);
        if !placed.retreating {
            placed.counter += 1;
            if placed.counter > ATTACK_TICKS {
                placed.retreating = true;
                placed.counter = 0;
            }
        }
        result
    }

    fn approach(&mut self, placed: &mut PlacedCharacter) -> Move {
        if placed.mind.approach == 0 && self.world.character_ticks.is_multiple_of(10) {
            placed.mind.approach = 1;
        }
        let mut step = if placed.mind.approach == 0 {
            self.away_from_hero(placed)
        } else {
            self.towards_hero(placed)
        };
        if self.hero_is_nearer_than(placed, FLEE_DISTANCE) {
            step = self.random_step();
        }
        let mut step = self.checked(placed, step);
        if self.hits_hero(placed, &mut step, self.weapon.is_none()) {
            placed.mind.approach += 1;
            if placed.mind.approach > HITS_BEFORE_BACK_OFF {
                placed.mind.approach = 0;
            }
        }
        self.commit(placed, step)
    }

    fn patrol_and_wander(&mut self, placed: &mut PlacedCharacter) -> Move {
        let near = self.hero_is_nearer_than(placed, NEAR_DISTANCE);
        let step = if near {
            self.turns = true;
            if self.odd_number() {
                self.towards_hero(placed)
            } else {
                self.random_step()
            }
        } else if self.below(3) == 0 {
            self.turns = true;
            self.random_step()
        } else {
            self.turns = false;
            heading_step(placed.mind.heading)
        };
        let mut step = self.checked_or_wait(placed, step, |run| run.below(10));
        if self.hits_hero(placed, &mut step, false)
            && self.weapon.is_none()
            && damage_of(self.character).is_some()
            && !self.odd_number()
        {
            self.hurt_hero();
        }
        self.commit(placed, step)
    }

    fn way_point_step(&self, placed: &mut PlacedCharacter) -> Cell {
        let points = self
            .game
            .zone_extras
            .get(usize::from(self.world.zone))
            .and_then(|extras| extras.characters.get(self.index))
            .map_or_default(|placement| placement.way_points);
        let target = usize::try_from(placed.mind.index + 1)
            .ok()
            .and_then(|index| points.get(index).copied().flatten())
            .map_or((-1, -1), |(x, y)| (i32::from(x), i32::from(y)));
        let (x, y) = cell(placed.position);
        let step = ((target.0 - x).signum(), (target.1 - y).signum());
        if step == (0, 0) {
            placed.mind.index += 1;
            if placed.mind.index > LAST_WAY_POINT_INDEX {
                placed.mind.index = -1;
            }
        }
        step
    }

    fn flee(&mut self, placed: &mut PlacedCharacter) -> Move {
        let mut step = if self.hero_is_nearer_than(placed, FLEE_DISTANCE) {
            self.away_from_hero(placed)
        } else {
            self.random_step()
        };
        for _ in 0..FLEE_TRIES {
            step = self.checked(placed, step);
            self.hits_hero(placed, &mut step, true);
            let (x, y) = cell(placed.position);
            let target = (x + step.0, y + step.1);
            if object_at(self.world, target).is_some() {
                break;
            }
            match self.floor(target) {
                Some(true) => return self.commit(placed, step),
                Some(false) => step = self.random_step(),
                None => return Move { step, moved: false },
            }
        }
        Move::default()
    }

    /// The step after the move check, when the check may turn it.
    fn checked(&self, placed: &PlacedCharacter, step: Cell) -> Cell {
        match check_move(self.world, cell(placed.position), step, self.side) {
            MoveCheck::Stop => (0, 0),
            MoveCheck::Free => step,
            MoveCheck::Turn((dx, dy)) => (step.0 + dx, step.1 + dy),
        }
    }

    /// As [`Self::checked`] when a turn is allowed. Else a step onto a cell that is not free
    /// stops the character for `wait` ticks, and it takes a new heading.
    fn checked_or_wait(
        &mut self,
        placed: &mut PlacedCharacter,
        step: Cell,
        wait: impl FnOnce(&mut Self) -> i16,
    ) -> Cell {
        if self.turns {
            return self.checked(placed, step);
        }
        if check_move(self.world, cell(placed.position), step, self.side) == MoveCheck::Free {
            return step;
        }
        placed.mind.wait = wait(self);
        placed.mind.heading = (self.random.rand() & 3).cast_signed() - 1;
        (0, 0)
    }

    fn hit_and_commit(
        &mut self,
        placed: &mut PlacedCharacter,
        mut step: Cell,
        hurts: bool,
    ) -> Move {
        self.hits_hero(placed, &mut step, hurts);
        self.commit(placed, step)
    }

    /// A step onto the hero's cell stops.
    fn hits_hero(&mut self, placed: &PlacedCharacter, step: &mut Cell, hurts: bool) -> bool {
        let (x, y) = cell(placed.position);
        if (x + step.0, y + step.1) != self.hero {
            return false;
        }
        *step = (0, 0);
        if hurts {
            self.hurt_hero();
        }
        true
    }

    /// The floor of `at` lets characters go there; `None` without a floor tile.
    fn floor(&self, at: Cell) -> Option<bool> {
        let floor = tile_at(self.world, at, FLOOR_LAYER)?;
        let tile = self.game.tiles.get(usize::from(floor))?;
        Some(!tile.has(flags::STOPS_CHARACTERS))
    }

    /// A floor that stops the character keeps the step, so the character turns to it.
    fn commit(&mut self, placed: &mut PlacedCharacter, step: Cell) -> Move {
        let (x, y) = cell(placed.position);
        let target = (x + step.0, y + step.1);
        if object_at(self.world, target).is_some() {
            return Move::default();
        }
        let destination = position(target).filter(|_| self.floor(target) == Some(true));
        if let Some(destination) = destination {
            placed.position = destination;
        }
        Move {
            step,
            moved: destination.is_some(),
        }
    }

    fn draw(&mut self, placed: &mut PlacedCharacter, result: Move) {
        let at = cell(placed.position);
        let still = result.step == (0, 0);
        if result.moved && !still {
            set_object(
                self.world,
                (at.0 - result.step.0, at.1 - result.step.1),
                None,
            );
        }
        if self.character.movement == movement::ANIMATION {
            let index = usize::try_from(placed.mind.index).unwrap_or(0);
            self.set_frame(self.character.frames[index]);
            placed.mind.index += 1;
            if placed.mind.index > LAST_ANIMATION_FRAME {
                placed.mind.index = 0;
            }
        } else {
            let (dx, dy) = self.distance(placed);
            let in_line = dx == 0 || dy == 0;
            let wanders = self.character.movement == movement::WANDER;
            let step = if still && (in_line || wanders) {
                (dx.signum(), dy.signum())
            } else {
                result.step
            };
            let turns = match self.character.movement {
                movement::WANDER => true,
                _ if still => in_line,
                kind => result.moved || kind == movement::SIT,
            };
            if turns || placed.mind.first_draw {
                self.set_frame(self.frame(step));
            }
        }
        placed.mind.first_draw &= self.character.movement == movement::WANDER;
        let shown = self
            .world
            .yoda
            .as_ref()
            .and_then(|yoda| yoda.frames.get(&self.number).copied())
            .or(self.character.frames[FALLBACK_FRAME]);
        set_object(self.world, at, shown);
    }

    fn frame(&self, step: Cell) -> Option<u16> {
        self.character.frames[column(step)].or(self.character.frames[FALLBACK_FRAME])
    }

    fn set_frame(&mut self, frame: Option<u16>) {
        if let Some(frame) = frame
            && let Some(yoda) = &mut self.world.yoda
        {
            yoda.frames.insert(self.number, frame);
        }
    }
}

fn heading_step(heading: i16) -> Cell {
    match heading {
        DOWN => (0, 1),
        RIGHT => (1, 0),
        LEFT => (-1, 0),
        _ => (0, -1),
    }
}
