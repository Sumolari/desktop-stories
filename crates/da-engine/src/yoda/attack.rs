//! The hero's attack in Yoda Stories (0x403BE0, 0x411250). [`crate::attack`] has the parts
//! that both games share: the start, the steps, the frames and the damage of a weapon.
//!
//! - The light sabers hit as the machete of Indiana Jones and use no charge. Each use of
//!   another weapon takes one charge at step 0.
//! - A shot hits the cell that is as many cells ahead as the number of the step. A thing that
//!   stops the shot ends the attack after its step.
//! - The Force does no damage: it holds the enemy still.
//! - At the last charge, one item of the weapon leaves the inventory, and the hero gets
//!   another weapon in the hand at once.

use da_formats::GameData;
use da_formats::character::{Character, ITEM_FRAME};
use da_formats::tile::flags;
use da_formats::zone_extras::{Hotspot, LeftItem};

use crate::attack::{SWING_STEPS, Swing, damage, direction};
use crate::characters::{Cell, cell, hide_shot, object_at, position, set_object, shot_frame};
use crate::rules::Rules;
use crate::script::Trigger;
use crate::state::Event;
use crate::world::{Position, World};

use super::items::hold;
use super::weapon;

/// A swing whose shot stopped has this number added to its step. It still shows its last
/// frame, and the hero is free in the next tick.
const STOPPED: u16 = 0x100;
/// The item of a dead character lies on a new hotspot of this kind.
const LEFT_ITEM_KIND: u32 = 6;
/// The hotspots where the generator puts the item that a zone gives.
const ZONE_ITEM_KIND: u32 = 0;
/// The hero gets the second light saber after more won games than this.
const GAMES_FOR_SECOND_SABER: u16 = 4;

/// The object tiles that shots fly over, by first and last number (0x403AF0).
const SHOTS_FLY_OVER: [(u16, u16); 14] = [
    (103, 105),
    (107, 107),
    (355, 355),
    (374, 376),
    (380, 390),
    (625, 626),
    (838, 855),
    (918, 920),
    (923, 923),
    (925, 932),
    (1021, 1021),
    (1147, 1158),
    (1341, 1341),
    (1856, 1856),
];

fn stops_shots(tile: u16) -> bool {
    !SHOTS_FLY_OVER
        .iter()
        .any(|&(first, last)| (first..=last).contains(&tile))
}

fn is_person(game: &GameData, tile: u16) -> bool {
    game.tiles
        .get(usize::from(tile))
        .is_some_and(|tile| tile.flags & (flags::ENEMY | flags::FRIEND) != 0)
}

/// The attack ended in the last tick, which still shows it.
pub(crate) fn swing_is_over(swing: Swing) -> bool {
    swing.step >= STOPPED
}

/// The step that the last tick did.
pub(crate) fn drawn_step(swing: Swing) -> Option<u16> {
    (swing.step % STOPPED).checked_sub(1)
}

/// What a step does with the shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shot {
    Shows,
    /// The shot flies behind a person.
    Hidden,
    Stops,
}

fn shot(world: &World, game: &GameData, weapon: &Character, step: u16, facing: Cell) -> Shot {
    let hero = cell(world.hero.position);
    let tile_ahead = |distance: u16| {
        let distance = i32::from(distance);
        object_at(
            world,
            (hero.0 + facing.0 * distance, hero.1 + facing.1 * distance),
        )
    };
    let behind = tile_ahead(step);
    if weapon.frames[ITEM_FRAME] == Some(weapon::FORCE) {
        return if behind.is_some_and(|tile| is_person(game, tile)) {
            Shot::Stops
        } else {
            Shot::Shows
        };
    }
    match tile_ahead(step + 1) {
        Some(tile) if is_person(game, tile) => {
            if facing.0 == 0 {
                Shot::Hidden
            } else {
                Shot::Shows
            }
        }
        tile if tile.or(behind).is_some_and(stops_shots) => Shot::Stops,
        _ => Shot::Shows,
    }
}

/// Whether the shot of the last step shows in the cell after the ones that it hit.
pub(crate) fn shot_shows(
    world: &World,
    game: &GameData,
    weapon: &Character,
    step: u16,
    facing: Cell,
) -> bool {
    shot(world, game, weapon, step, facing) == Shot::Shows
}

fn is_in_zone(world: &World, (x, y): Cell) -> bool {
    position((x, y)).is_some_and(|at| world.current_zone().cell(at.x, at.y).is_some())
}

/// Does the next step of the swing. Returns the "use item on" check that the step starts, if
/// any.
pub(crate) fn step(world: &mut World, game: &GameData, events: &mut Vec<Event>) -> Option<Trigger> {
    let swing = world.swing?;
    let facing = direction(swing.facing);
    world.swing = Some(Swing {
        step: swing.step + 1,
        ..swing
    })
    .filter(|next| next.step < SWING_STEPS);
    let weapon = game.characters.get(&world.weapon?)?;
    let item = weapon.frames[ITEM_FRAME]?;
    if swing.step == 0 {
        use_charge(world, item, weapon, events);
    }
    let shoots = !weapon::is_saber(item) && shot_frame(weapon, (-1, 0)).is_some();
    let hero = cell(world.hero.position);
    let next_cell = i32::from(swing.step) + 1;
    if shoots
        && swing.step + 1 < SWING_STEPS
        && is_in_zone(
            world,
            (hero.0 + facing.0 * next_cell, hero.1 + facing.1 * next_cell),
        )
        && shot(world, game, weapon, swing.step, facing) == Shot::Stops
        && let Some(next) = &mut world.swing
    {
        next.step += STOPPED;
    }
    let trigger = (swing.step > 0 && (shoots || weapon::is_saber(item))).then(|| {
        let target = if shoots {
            let distance = i32::from(swing.step);
            (hero.0 + facing.0 * distance, hero.1 + facing.1 * distance)
        } else {
            saber_target(hero, facing, swing.step)
        };
        let damage = damage(weapon, world.difficulty());
        if item == weapon::FORCE {
            stun(world, game, target, damage, events);
        } else {
            hit(world, game, target, damage, events);
        }
        Trigger {
            used_item: position(target).zip(Some(item)),
            ..Trigger::default()
        }
    });
    if world.weapon_charge(game).is_some_and(|(left, _)| left == 0) {
        drop_empty_weapon(world, game, item, events);
    }
    trigger
}

/// The cell ahead and to one side, the cell ahead, and the cell ahead and to the other side.
fn saber_target(hero: Cell, (dx, dy): Cell, step: u16) -> Cell {
    let side = i32::from(step) - 2;
    if dy == 0 {
        (hero.0 + dx, hero.1 + side)
    } else {
        (hero.0 + side, hero.1 + dy)
    }
}

fn use_charge(world: &mut World, item: u16, weapon: &Character, events: &mut Vec<Event>) {
    if !weapon::is_saber(item)
        && let Some(yoda) = &mut world.yoda
    {
        let left = yoda
            .charges
            .entry(item)
            .or_insert(weapon::full_charge(item));
        if *left == 0 {
            return;
        }
        *left -= 1;
    }
    events.extend(weapon.reference.map(|sound| Event::Sound { sound }));
}

/// The program does not test that the hero has the light saber.
fn drop_empty_weapon(world: &mut World, game: &GameData, item: u16, events: &mut Vec<Event>) {
    let weapon = world.weapon.take();
    crate::items::remove(world, item, events);
    if world.inventory.contains(&item) {
        hold(world, weapon, item, events);
        return;
    }
    let games_won = world.yoda.as_ref().map_or(0, |yoda| yoda.games_won);
    let saber = if games_won > GAMES_FOR_SECOND_SABER {
        weapon::SECOND_SABER
    } else {
        weapon::SABER
    };
    if let Some(number) = crate::items::weapon_of(game, saber) {
        hold(world, Some(number), saber, events);
    }
}

/// The first enabled, living character at `at`, when an enemy tile shows there.
fn enemy_at(world: &World, game: &GameData, at: Cell) -> Option<(usize, Position)> {
    let tile = object_at(world, at)?;
    let is_enemy = game
        .tiles
        .get(usize::from(tile))
        .is_some_and(|tile| tile.has(flags::ENEMY));
    let place = position(at).filter(|_| is_enemy)?;
    let index = world.zone_state().characters.iter().position(|placed| {
        placed.enabled && placed.position == place && placed.character.is_some()
    })?;
    Some((index, place))
}

fn death_sound(game: &GameData) -> Event {
    Event::Sound {
        sound: Rules::of(game.kind).sounds.death,
    }
}

/// Damages the enemy at `at`. A dead one can leave an item (0x422860).
pub(super) fn hit(
    world: &mut World,
    game: &GameData,
    at: Cell,
    damage: u16,
    events: &mut Vec<Event>,
) {
    let Some((index, place)) = enemy_at(world, game, at) else {
        return;
    };
    let mut placed = world.zone_state().characters[index];
    let Some(character) = placed.character.and_then(|n| game.characters.get(&n)) else {
        return;
    };
    let health = character.health.cast_signed();
    if health == -1 {
        return;
    }
    placed.damage = placed.damage.wrapping_add(damage);
    let dies = health <= placed.damage.cast_signed();
    if dies {
        events.push(death_sound(game));
        if let Some(weapon) = character
            .reference
            .and_then(|weapon| game.characters.get(&weapon))
        {
            hide_shot(world, &placed, weapon);
        }
        placed.character = None;
        set_object(world, at, None);
    }
    world.zone_state_mut().characters[index] = placed;
    if dies {
        leave_item(world, game, index, place);
    }
}

fn leave_item(world: &mut World, game: &GameData, index: usize, at: Position) {
    let left = game
        .zone_extras
        .get(usize::from(world.zone))
        .and_then(|extras| extras.characters.get(index))
        .and_then(da_formats::zone_extras::CharacterPlacement::left_item);
    let state = world.zone_state_mut();
    let item = match left {
        Some(LeftItem::Item(item)) => Some(item),
        Some(LeftItem::OfZone) => state
            .hotspots
            .iter()
            .filter(|hotspot| hotspot.kind == ZONE_ITEM_KIND)
            .find_map(|hotspot| hotspot.argument.filter(|&item| item > 0)),
        None => None,
    };
    if let (Some(item), Ok(x), Ok(y)) = (item, u16::try_from(at.x), u16::try_from(at.y)) {
        state.hotspots.push(Hotspot {
            kind: LEFT_ITEM_KIND,
            x,
            y,
            enabled: 1,
            argument: Some(item),
        });
    }
}

/// The Force holds the enemy at `at` for `ticks` (0x422B20).
fn stun(world: &mut World, game: &GameData, at: Cell, ticks: u16, events: &mut Vec<Event>) {
    let Some((index, _)) = enemy_at(world, game, at) else {
        return;
    };
    let mut placed = world.zone_state().characters[index];
    placed.mind.wait = ticks.cast_signed();
    events.push(death_sound(game));
    if let Some(weapon) = placed
        .character
        .and_then(|number| game.characters.get(&number)?.reference)
        .and_then(|weapon| game.characters.get(&weapon))
    {
        hide_shot(world, &placed, weapon);
    }
    world.zone_state_mut().characters[index] = placed;
}
