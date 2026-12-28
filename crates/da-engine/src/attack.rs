//! The hero's attack with the equipped weapon, as `DESKADV.EXE` does it: the attack key
//! (`seg4:0x877C`), the swing of timer mode 8 (`seg4:0x9FE`), the hits (`seg4:0xA628`) and
//! the damage to a character (`seg3:0x1B1E`).
//!
//! - The attack starts in the standing mode of normal play (see [`crate::controls`]) when
//!   a weapon is equipped and the cell ahead of the hero is in the zone. The original
//!   starts it on each `WM_KEYDOWN` of Space or Insert (`seg4:0x87E9`) and on each press
//!   of the right mouse button (`seg4:0x6F44`). It does not read the repeat flags of
//!   `WM_KEYDOWN`, so the key repeat of Windows starts more attacks while the key is held.
//!   The engine does the same with its key repeat.
//! - The original attacks in the direction of the hero ([`crate::controls::Heading::attack_direction`]).
//!   That direction is (0, 0) at the start, so no attack is possible before the first walk
//!   key or mouse move.
//! - A swing has 4 steps, one in each tick. The characters act in these ticks, but the
//!   hero does not walk and the cell under the hero starts no check.
//! - Step 0 plays the weapon sound. Each of steps 1 to 3 can hit one cell, as the item
//!   of the weapon tells (see [`Reach`]), and then starts a "use item on" check for that
//!   cell with the weapon's item.
//! - A hit on a cell with an enemy frame adds the weapon damage to the first enabled
//!   character at that cell. When the sum is not less than the character's health, the
//!   character dies: the original plays the death sound and removes the
//!   character's shot and frame.
//! - Steps 0 to 2 draw the weapon frames of the item (`seg3:0x840`): the hero with the
//!   weapon, the weapon in the cell ahead, and a shot that flies one cell in each step.

use da_formats::character::{Character, ITEM_FRAME};
use da_formats::tile::flags;
use da_formats::{GameData, GameKind};

use crate::characters::{Cell, cell, end_shot, object_at, position, set_object, shot_frame};
use crate::rules::Rules;
use crate::scene::Sprite;
use crate::script::Trigger;
use crate::state::Event;
use crate::world::{Direction, World};
use crate::yoda;

/// The steps of a swing.
pub(crate) const SWING_STEPS: u16 = 4;
/// Below this difficulty, the weapons of the hero do more damage.
const EASY_DIFFICULTY: u16 = 50;
/// The original chooses the reach of a weapon from the tile number of its item.
pub const WHIP_ITEM: u16 = 449;
const MACHETE_ITEM: u16 = 438;
const AZTEC_SWORD_ITEM: u16 = 1066;

/// Weapon frames are in rows of 8. Rows 1 and 2 are the two frames of a swing, which
/// change from step to step. In these rows, columns 0, 1, 3 and 6 show the hero with the
/// weapon (up, down, left, right), and columns 2, 4, 5 and 7 the weapon in the cell
/// ahead. Row 0 has the shot frames.
const FRAMES_PER_ROW: usize = 8;
const SWING_ROWS: [usize; 2] = [1, 2];

/// What a swing draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SwingSprites {
    /// The hero with the weapon, if the weapon has that frame.
    pub hero: Option<Sprite>,
    pub weapon: Vec<Sprite>,
}

/// An attack in progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Swing {
    /// The hero's direction when the attack started.
    pub facing: Direction,
    /// The step of the next tick, 1 to 3. The last tick did the step before it.
    pub step: u16,
}

/// Which cell each of steps 1 to 3 hits. `f` is one cell ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// The whip: `f`, then `2f`, then `f`.
    Whip,
    /// The machete and the Aztec sword: the cell ahead and to one side, then `f`, then
    /// the cell ahead and to the other side. The first side is left for up and down, and
    /// up for left and right.
    Sweep,
    /// A weapon with a shot frame to the left (pistol, spear, bow): `f`, then `2f` if
    /// `f` has no object, then `3f` if `f` and `2f` have none.
    Shot,
}

impl Reach {
    /// Weapons without any of these (the fist) do not hit.
    fn of(weapon: &Character) -> Option<Self> {
        match weapon.frames[ITEM_FRAME] {
            Some(WHIP_ITEM) => Some(Self::Whip),
            Some(
                MACHETE_ITEM | AZTEC_SWORD_ITEM | yoda::weapon::SABER | yoda::weapon::SECOND_SABER,
            ) => Some(Self::Sweep),
            _ => shot_frame(weapon, (-1, 0)).map(|_| Self::Shot),
        }
    }

    /// The cell that `step` hits, and the cells that must have no object for the hit.
    fn target(self, step: u16, hero: Cell, (dx, dy): Cell) -> (Cell, Vec<Cell>) {
        let ahead = |distance: i32| (hero.0 + dx * distance, hero.1 + dy * distance);
        match (self, step) {
            (Self::Whip, 2) => (ahead(2), Vec::new()),
            (Self::Sweep, 1 | 3) => {
                let side = if step == 1 { -1 } else { 1 };
                let (x, y) = if dy == 0 { (dx, side) } else { (side, dy) };
                ((hero.0 + x, hero.1 + y), Vec::new())
            }
            (Self::Shot, 2) => (ahead(2), vec![ahead(1)]),
            (Self::Shot, 3) => (ahead(3), vec![ahead(1), ahead(2)]),
            _ => (ahead(1), Vec::new()),
        }
    }
}

/// A cell as steps from the hero.
pub type Offset = (i32, i32);

/// A cell that a swing hits, and the cells that must have no object for the hit.
pub type Hit = (Offset, Vec<Offset>);

/// The cells that a swing of `weapon` can hit when the hero looks along `facing`.
#[must_use]
pub fn hit_cells(weapon: &Character, facing: Offset) -> Vec<Hit> {
    Reach::of(weapon).map_or_else(Vec::new, |reach| {
        (1..SWING_STEPS)
            .map(|step| reach.target(step, (0, 0), facing))
            .collect()
    })
}

/// Starts an attack if the hero has a direction and a weapon, and the cell ahead is in
/// the zone.
pub(crate) fn start(world: &mut World) -> bool {
    let zone = world.current_zone();
    let hero = world.hero.position;
    let Some(facing) = world.hero.heading.attack_direction() else {
        return false;
    };
    let ahead_is_in_zone = match facing {
        Direction::Up => hero.y > 0,
        Direction::Down => hero.y + 1 < zone.height,
        Direction::Left => hero.x > 0,
        Direction::Right => hero.x + 1 < zone.width,
    };
    if world.weapon.is_none() || !ahead_is_in_zone {
        return false;
    }
    world.swing = Some(Swing { facing, step: 0 });
    true
}

/// Does the next step of the swing. Returns the "use item on" check that the step
/// starts, if any.
pub(crate) fn step(world: &mut World, game: &GameData, events: &mut Vec<Event>) -> Option<Trigger> {
    if game.kind == GameKind::Yoda {
        return yoda::attack_step(world, game, events);
    }
    let swing = world.swing?;
    world.swing = Some(Swing {
        step: swing.step + 1,
        ..swing
    })
    .filter(|next| next.step < SWING_STEPS);
    let weapon = game.characters.get(&world.weapon?)?;
    if swing.step == 0 {
        if let Some(sound) = weapon.reference {
            events.push(Event::Sound { sound });
        }
        return None;
    }
    let reach = Reach::of(weapon)?;
    let hero = cell(world.hero.position);
    let (target, must_be_empty) = reach.target(swing.step, hero, direction(swing.facing));
    if must_be_empty
        .iter()
        .all(|&at| object_at(world, at).is_none())
    {
        hit(
            world,
            game,
            target,
            damage(weapon, world.difficulty()),
            events,
        );
    }
    Some(Trigger {
        used_item: position(target).zip(weapon.frames[ITEM_FRAME]),
        ..Trigger::default()
    })
}

/// The damage of one hit: the weapon's damage, multiplied by 10 − difficulty / 5 below
/// [`EASY_DIFFICULTY`], and at least 1.
pub(crate) fn damage(weapon: &Character, difficulty: u16) -> u16 {
    let factor = if difficulty < EASY_DIFFICULTY {
        10 - difficulty / 5
    } else {
        1
    };
    weapon.damage.wrapping_mul(factor).max(1)
}

/// Hits the enemy frame at `at`, if there is one.
fn hit(world: &mut World, game: &GameData, at: Cell, damage: u16, events: &mut Vec<Event>) {
    let is_enemy = object_at(world, at)
        .and_then(|tile| game.tiles.get(usize::from(tile)))
        .is_some_and(|tile| tile.has(flags::ENEMY));
    let Some(cell_position) = position(at).filter(|_| is_enemy) else {
        return;
    };
    let characters = &world.zone_state().characters;
    let Some(index) = characters.iter().position(|placed| {
        placed.enabled
            && placed.position == cell_position
            && placed
                .character
                .is_some_and(|number| game.characters.contains_key(&number))
    }) else {
        return;
    };
    let mut placed = characters[index];
    let Some(character) = placed.character.and_then(|n| game.characters.get(&n)) else {
        return;
    };
    placed.damage = placed.damage.wrapping_add(damage);
    if signed(character.health) <= signed(placed.damage) {
        events.push(Event::Sound {
            sound: Rules::of(game.kind).sounds.death,
        });
        if let Some(weapon) = character
            .reference
            .and_then(|weapon| game.characters.get(&weapon))
        {
            end_shot(world, &mut placed, weapon);
        }
        placed.character = None;
        set_object(world, at, None);
    }
    world.zone_state_mut().characters[index] = placed;
}

/// What the step of the last tick draws: `None` when no swing is drawn.
pub(crate) fn sprites(world: &World, game: &GameData) -> Option<SwingSprites> {
    let swing = world.swing?;
    let drawn = yoda::drawn_step(swing)?;
    let facing = swing.facing;
    let weapon = game.characters.get(&world.weapon?)?;
    let (dx, dy) = direction(facing);
    let hero = cell(world.hero.position);
    let ahead = |distance: i32| (hero.0 + dx * distance, hero.1 + dy * distance);
    let row = SWING_ROWS[usize::from(drawn) % SWING_ROWS.len()];
    let (hero_column, ahead_column) = match facing {
        Direction::Up => (0, 2),
        Direction::Down => (1, 4),
        Direction::Left => (3, 5),
        Direction::Right => (6, 7),
    };
    let sprite = |at: Cell, tile: u16| {
        position(at).map(|at| Sprite {
            x: at.x,
            y: at.y,
            tile,
        })
    };
    let in_zone = |at: Cell| {
        position(at).is_some_and(|at| {
            let zone = world.current_zone();
            at.x < zone.width && at.y < zone.height
        })
    };
    let mut sprites = Vec::new();
    if let Some(tile) = weapon.frames[row * FRAMES_PER_ROW + ahead_column]
        && in_zone(ahead(1))
    {
        sprites.extend(sprite(ahead(1), tile));
    }
    let shot = ahead(i32::from(drawn) + 1);
    let behind_shot = ahead(i32::from(drawn));
    if let Some(tile) = shot_frame(weapon, (dx, dy))
        && in_zone(shot)
        && match game.kind {
            GameKind::Indy => [shot, ahead(1), behind_shot]
                .iter()
                .all(|&at| object_at(world, at).is_none()),
            GameKind::Yoda => yoda::shot_shows(world, game, weapon, drawn, (dx, dy)),
        }
    {
        sprites.extend(sprite(shot, tile));
    }
    Some(SwingSprites {
        hero: weapon.frames[row * FRAMES_PER_ROW + hero_column].and_then(|tile| sprite(hero, tile)),
        weapon: sprites,
    })
}

pub(crate) fn direction(facing: Direction) -> Cell {
    match facing {
        Direction::Up => (0, -1),
        Direction::Down => (0, 1),
        Direction::Left => (-1, 0),
        Direction::Right => (1, 0),
    }
}

/// The original compares these values as signed 16-bit numbers.
#[expect(
    clippy::cast_possible_wrap,
    reason = "the original compares signed 16-bit values"
)]
const fn signed(value: u16) -> i16 {
    value as i16
}

#[cfg(test)]
pub(crate) mod tests {
    use da_formats::character::CharacterKind;

    use super::*;
    use crate::characters::tests::{ENEMY_FRAME, at, enemy, placed, tile, world_with};
    use crate::world::{OBJECT_LAYER, Position};

    const HERO_WEAPON: u16 = 3;
    const HERO_WEAPON_SOUND: u16 = 11;
    const PISTOL_ITEM: u16 = 450;
    const SHOT_TILE: u16 = 40;
    const SITS: u16 = 4;

    /// A weapon for the hero with `item` and `damage`, and a shot frame to the left when
    /// `shoots`.
    fn hero_weapon(item: u16, damage: u16, shoots: bool) -> Character {
        let mut frames = [None; da_formats::character::FRAME_COUNT];
        frames[ITEM_FRAME] = Some(item);
        if shoots {
            for column in [0, 1, 3, 6] {
                frames[column] = Some(SHOT_TILE);
            }
        }
        Character {
            name: "Hero weapon".into(),
            kind: CharacterKind::Weapon,
            movement: 0,
            frames,
            reference: Some(HERO_WEAPON_SOUND),
            health: 0,
            damage,
        }
    }

    /// The hero at (3, 3) facing `facing` with the weapon, and a sitting enemy with health
    /// 2 at `enemy_at`.
    fn armed(weapon: Character, facing: Direction, enemy_at: (u16, u16)) -> (GameData, World) {
        let (mut game, mut world) = world_with(enemy(SITS, false), enemy_at, at(3, 3));
        let item = weapon.frames[ITEM_FRAME].unwrap();
        add_weapon_tile(&mut game, item);
        game.characters.insert(HERO_WEAPON, weapon);
        assert!(world.equip_weapon(&game, item));
        world.hero.heading = facing.into();
        (game, world)
    }

    /// Makes tile `item` a weapon item.
    pub(crate) fn add_weapon_tile(game: &mut GameData, item: u16) {
        let index = usize::from(item);
        if game.tiles.len() <= index {
            game.tiles.resize(index + 1, tile(0));
        }
        game.tiles[index] = tile(flags::WEAPON);
    }

    /// Starts a swing and does its 4 steps. Returns the checks and the events.
    fn swing(game: &GameData, world: &mut World) -> (Vec<Option<Trigger>>, Vec<Event>) {
        assert!(start(world));
        let mut events = Vec::new();
        let checks = (0..SWING_STEPS)
            .map(|_| step(world, game, &mut events))
            .collect();
        assert_eq!(world.swing, None);
        (checks, events)
    }

    fn used_cells(checks: &[Option<Trigger>]) -> Vec<Option<(usize, usize)>> {
        checks
            .iter()
            .map(|check| {
                check
                    .and_then(|trigger| trigger.used_item)
                    .map(|(cell, _)| (cell.x, cell.y))
            })
            .collect()
    }

    #[test]
    fn the_hit_cells_follow_the_reach_of_the_weapon() {
        let up = (0, -1);
        assert_eq!(
            hit_cells(&hero_weapon(WHIP_ITEM, 1, false), up),
            [((0, -1), vec![]), ((0, -2), vec![]), ((0, -1), vec![])]
        );
        assert_eq!(
            hit_cells(&hero_weapon(PISTOL_ITEM, 1, true), up),
            [
                ((0, -1), vec![]),
                ((0, -2), vec![(0, -1)]),
                ((0, -3), vec![(0, -1), (0, -2)])
            ]
        );
        assert_eq!(
            hit_cells(&hero_weapon(MACHETE_ITEM, 1, false), (1, 0)),
            [((1, -1), vec![]), ((1, 0), vec![]), ((1, 1), vec![])]
        );
        assert_eq!(
            hit_cells(&hero_weapon(PISTOL_ITEM, 1, false), up),
            Vec::<Hit>::new()
        );
    }

    #[test]
    fn the_whip_reaches_two_cells_in_the_middle_step() {
        let (game, mut world) = armed(hero_weapon(WHIP_ITEM, 1, false), Direction::Right, (5, 3));
        let (checks, events) = swing(&game, &mut world);
        assert_eq!(
            used_cells(&checks),
            [None, Some((4, 3)), Some((5, 3)), Some((4, 3))]
        );
        assert_eq!(
            checks[1].unwrap().used_item.map(|(_, item)| item),
            Some(WHIP_ITEM)
        );
        assert_eq!(
            events,
            [Event::Sound {
                sound: HERO_WEAPON_SOUND
            }]
        );
        assert_eq!(placed(&world).damage, 1);
        assert!(placed(&world).character.is_some());
    }

    #[test]
    fn an_enemy_dies_when_its_damage_reaches_its_health() {
        let (game, mut world) = armed(hero_weapon(WHIP_ITEM, 2, false), Direction::Right, (4, 3));
        let (_, events) = swing(&game, &mut world);
        assert!(events.contains(&Event::Sound { sound: 19 }));
        assert_eq!(placed(&world).character, None);
        assert_eq!(world.zone_state().tile(at(4, 3), OBJECT_LAYER), None);
    }

    #[test]
    fn the_machete_sweeps_from_one_side_to_the_other() {
        let (game, mut world) = armed(hero_weapon(MACHETE_ITEM, 1, false), Direction::Up, (0, 0));
        let (checks, _) = swing(&game, &mut world);
        assert_eq!(
            used_cells(&checks),
            [None, Some((2, 2)), Some((3, 2)), Some((4, 2))]
        );
        let (game, mut world) = armed(hero_weapon(MACHETE_ITEM, 1, false), Direction::Left, (0, 0));
        let (checks, _) = swing(&game, &mut world);
        assert_eq!(
            used_cells(&checks),
            [None, Some((2, 2)), Some((2, 3)), Some((2, 4))]
        );
    }

    #[test]
    fn a_shot_flies_further_only_over_cells_without_objects() {
        let pistol = hero_weapon(PISTOL_ITEM, 1, true);
        let (game, mut world) = armed(pistol.clone(), Direction::Down, (3, 5));
        let (checks, _) = swing(&game, &mut world);
        assert_eq!(
            used_cells(&checks),
            [None, Some((3, 4)), Some((3, 5)), Some((3, 6))]
        );
        assert_eq!(placed(&world).damage, 1);

        let (game, mut world) = armed(pistol, Direction::Down, (3, 5));
        world
            .zone_state_mut()
            .set_tile(at(3, 4), OBJECT_LAYER, Some(ENEMY_FRAME));
        swing(&game, &mut world);
        assert_eq!(placed(&world).damage, 0);
    }

    #[test]
    fn a_weapon_without_reach_and_a_hit_on_nothing_do_no_harm() {
        let fist = hero_weapon(1, 1, false);
        let (game, mut world) = armed(fist, Direction::Right, (4, 3));
        let (checks, _) = swing(&game, &mut world);
        assert_eq!(checks, [None; 4]);
        assert_eq!(placed(&world).damage, 0);
    }

    #[test]
    fn no_attack_without_a_weapon_or_out_of_the_zone() {
        let (game, mut world) = armed(hero_weapon(WHIP_ITEM, 1, false), Direction::Up, (0, 0));
        world.hero.position = Position { x: 3, y: 0 };
        assert!(!start(&mut world));
        world.hero.position = Position { x: 3, y: 3 };
        world.weapon = None;
        assert!(!start(&mut world));
        assert!(!world.equip_weapon(&game, 9999));
        let mut game = game;
        game.tiles[usize::from(WHIP_ITEM)] = tile(0);
        assert!(!world.equip_weapon(&game, WHIP_ITEM), "not a weapon tile");
    }

    #[test]
    fn easy_difficulties_multiply_the_damage() {
        let weapon = hero_weapon(WHIP_ITEM, 3, false);
        assert_eq!(damage(&weapon, 50), 3);
        assert_eq!(damage(&weapon, 49), 3);
        assert_eq!(damage(&weapon, 44), 6);
        assert_eq!(damage(&weapon, 1), 30);
        assert_eq!(damage(&hero_weapon(WHIP_ITEM, 0, false), 50), 1);
    }

    #[test]
    fn the_swing_draws_the_shot_ahead_of_the_hero() {
        let (game, mut world) = armed(hero_weapon(PISTOL_ITEM, 1, true), Direction::Left, (0, 0));
        assert!(start(&mut world));
        let mut events = Vec::new();
        let mut shots = Vec::new();
        for _ in 0..SWING_STEPS {
            step(&mut world, &game, &mut events);
            let drawn = sprites(&world, &game);
            shots.push(drawn.and_then(|drawn| drawn.weapon.first().map(|s| (s.x, s.y))));
        }
        assert_eq!(shots, [Some((2, 3)), Some((1, 3)), Some((0, 3)), None]);
    }
}
