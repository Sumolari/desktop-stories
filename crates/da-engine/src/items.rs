//! Inventory items that the player drops on the hero, as `DESKADV.EXE` does it. The
//! player drags an item from the inventory in normal play, and the left-button-up
//! handler (`seg4:0x593E`) gives a drop on the play area to `seg4:0x3E48`. While the
//! player drags, the timer does not run the characters.
//!
//! A drop on the hero's own cell does the first of these that the item tile allows:
//! - [`flags::WEAPON`]: the item's weapon becomes the equipped weapon, with sound 0 when
//!   it is a different weapon. When no character has the item, no weapon is equipped.
//! - [`flags::HEALING`]: when the hero has full health, sound 8 (`NOGO.WAV`). Else the
//!   original removes the item, heals the hero by the amount of the item, and plays
//!   sound 0. Bananas dropped on the hero at cell (3, 4) of zone 113 first show "Ugh.
//!   Too much fruit!" with a sound of the program. The original heals after the player
//!   closes that text; the engine heals at once.
//! - [`flags::HARMFUL`]: the original removes the item, damages the hero by 35 (scaled by
//!   the difficulty, as all damage), and plays sound 4 (`INDYHURT.WAV`).
//! - Else sound 8.
//!
//! The side panel has two more places to drop an item on: a box that equips a weapon
//! and a box that heals or damages the hero. The engine does not have them.

use da_formats::GameData;
use da_formats::character::ITEM_FRAME;
use da_formats::tile::flags;

use crate::script::Message;
use crate::state::{Event, HURT_SOUND};
use crate::world::{Health, OBJECT_LAYER, Position, World};

/// `SCHWING.WAV`.
const ITEM_SOUND: u16 = 0;
/// `NOGO.WAV`.
pub(crate) const NO_GO_SOUND: u16 = 8;
/// `SHPOONK.WAV`, when an item goes into the inventory.
const PICK_UP_SOUND: u16 = 3;
/// The damage of a harmful item, before the difficulty scales it.
const HARMFUL_DAMAGE: u16 = 35;
/// The healing items of the original, by tile number: Hierbabuena, Botiquín, Plátanos.
/// Other items with [`flags::HEALING`] heal by 0.
const HEALING_AMOUNTS: [(u16, u16); 3] = [(696, 50), (1085, 75), (1133, 25)];
const BANANAS: u16 = 1133;
const BANANA_ZONE: u16 = 113;
const BANANA_CELL: Position = Position { x: 3, y: 4 };
pub const BANANA_TEXT: &str = "Ugh. Too much fruit!";
/// The `WAVE` resource of `DESKADV.EXE` that the original plays with [`BANANA_TEXT`].
pub const BANANA_WAVE: u16 = 102;

/// Drops `item` on the hero. Returns the text that the hero then says, if any.
pub(crate) fn drop_on_hero(
    world: &mut World,
    game: &GameData,
    item: u16,
    events: &mut Vec<Event>,
) -> Option<Message> {
    let tile = game.tiles.get(usize::from(item))?;
    if tile.has(flags::WEAPON) {
        let weapon = weapon_of(game, item);
        if weapon.is_some() && weapon != world.weapon {
            events.push(Event::Sound { sound: ITEM_SOUND });
        }
        world.weapon = weapon;
        return None;
    }
    if tile.has(flags::HEALING) {
        if world.health == Health::FULL {
            events.push(Event::Sound { sound: NO_GO_SOUND });
            return None;
        }
        let message =
            (item == BANANAS && world.zone == BANANA_ZONE && world.hero.position == BANANA_CELL)
                .then(|| {
                    events.push(Event::ProgramWave {
                        resource: BANANA_WAVE,
                    });
                    events.push(Event::Said {
                        text: BANANA_TEXT.into(),
                    });
                    Message {
                        speaker: None,
                        text: BANANA_TEXT.into(),
                    }
                });
        world.heal(healing_amount(item));
        remove(world, item, events);
        events.push(Event::Sound { sound: ITEM_SOUND });
        return message;
    }
    if tile.has(flags::HARMFUL) {
        world.hurt(HARMFUL_DAMAGE);
        remove(world, item, events);
        events.push(Event::Sound { sound: HURT_SOUND });
        return None;
    }
    events.push(Event::Sound { sound: NO_GO_SOUND });
    None
}

/// A carried item dropped on the weapon box (`seg4:0x5CDE`). An item without
/// [`flags::WEAPON`] plays sound 8. A weapon item becomes the equipped weapon, with sound 0
/// when it is a different weapon; when no character has the item, sound 8 and no weapon
/// is equipped.
pub(crate) fn drop_on_weapon_box(
    world: &mut World,
    game: &GameData,
    item: u16,
    events: &mut Vec<Event>,
) {
    if !game
        .tiles
        .get(usize::from(item))
        .is_some_and(|tile| tile.has(flags::WEAPON))
    {
        events.push(Event::Sound { sound: NO_GO_SOUND });
        return;
    }
    let weapon = weapon_of(game, item);
    if weapon.is_none() {
        events.push(Event::Sound { sound: NO_GO_SOUND });
    } else if weapon != world.weapon {
        events.push(Event::Sound { sound: ITEM_SOUND });
    }
    world.weapon = weapon;
}

/// A carried item dropped on the health meter (`seg4:0x5E6C`): a healing item or a harmful
/// item has the same effect as on the hero, without the text of the bananas. Returns false
/// for other items: then the original drops the item at the zone cell under the cursor.
pub(crate) fn drop_on_health(
    world: &mut World,
    game: &GameData,
    item: u16,
    events: &mut Vec<Event>,
) -> bool {
    let Some(tile) = game.tiles.get(usize::from(item)) else {
        return false;
    };
    if tile.has(flags::HEALING) {
        if world.health == Health::FULL {
            events.push(Event::Sound { sound: NO_GO_SOUND });
            return true;
        }
        world.heal(healing_amount(item));
        events.push(Event::Sound { sound: ITEM_SOUND });
        remove(world, item, events);
        return true;
    }
    if tile.has(flags::HARMFUL) {
        world.hurt(HARMFUL_DAMAGE);
        events.push(Event::Sound { sound: HURT_SOUND });
        remove(world, item, events);
        return true;
    }
    false
}

/// What a carried item dropped at zone cell `cell` does (`seg4:0x3E48`), or at no cell
/// for a point above or left of the zone. Returns the text that the hero then says, if
/// any.
/// - On the hero cell: [`drop_on_hero`].
/// - On one of the 8 cells around the hero: not in the engine yet; nothing happens.
/// - Farther: sound 8.
pub(crate) fn drop_at(
    world: &mut World,
    game: &GameData,
    item: u16,
    cell: Option<Position>,
    events: &mut Vec<Event>,
) -> Option<Message> {
    let hero = world.hero.position;
    match cell {
        Some(cell) if cell == hero => drop_on_hero(world, game, item, events),
        Some(cell) if cell.x.abs_diff(hero.x) <= 1 && cell.y.abs_diff(hero.y) <= 1 => None,
        _ => {
            events.push(Event::Sound { sound: NO_GO_SOUND });
            None
        }
    }
}

/// The character whose item frame is `item`: the weapon that the item equips.
fn weapon_of(game: &GameData, item: u16) -> Option<u16> {
    game.characters
        .iter()
        .find(|(_, character)| character.frames[ITEM_FRAME] == Some(item))
        .map(|(number, _)| *number)
}

fn healing_amount(item: u16) -> u16 {
    HEALING_AMOUNTS
        .iter()
        .find(|(tile, _)| *tile == item)
        .map_or(0, |(_, amount)| *amount)
}

/// The item has exactly the flags of the locator: a click on it in the inventory opens
/// the world map (`seg4:0x5AAC`).
pub(crate) fn is_locator(game: &GameData, item: u16) -> bool {
    game.tiles
        .get(usize::from(item))
        .is_some_and(|tile| tile.flags == LOCATOR_FLAGS)
}

/// The hotspot kind whose item comes from the current world cell.
const WORLD_ITEM_KIND: u32 = 1;
/// The exact flags of the locator item. The original puts such an item at the top of the
/// inventory.
const LOCATOR_FLAGS: u32 = flags::MAP | flags::ITEM | flags::TRANSPARENT;
/// The position where the original puts a new item when the inventory has more than one.
const NEW_ITEM_INDEX: usize = 2;

/// Adds `item` to the inventory, as `seg4:0xAFBA` does: with sound 3 (`SHPOONK.WAV`), and
/// not a second time when the item has [`flags::MAP`]. The player takes a found item,
/// the hero takes an item from a hotspot, and scripts add items, all with this routine.
///
/// The position in the list: the locator goes first; with more than one item in the
/// inventory, a new item goes to position 2; else it goes last.
pub(crate) fn add(world: &mut World, game: &GameData, item: u16, events: &mut Vec<Event>) {
    let item_flags = game
        .tiles
        .get(usize::from(item))
        .map_or(0, |tile| tile.flags);
    if item_flags & flags::MAP != 0 && world.inventory.contains(&item) {
        return;
    }
    events.push(Event::Sound {
        sound: PICK_UP_SOUND,
    });
    let index = if item_flags == LOCATOR_FLAGS {
        0
    } else {
        NEW_ITEM_INDEX.min(world.inventory.len())
    };
    world.inventory.insert(index, item);
    events.push(Event::ItemAdded { item });
}

/// The pass over the item hotspots of the zone (`seg4:0x3198`). The original runs it in
/// each tick of the standing mode, before each walk step, and after a push. For each
/// enabled hotspot, in order:
/// - Kinds 0, 2, 6 and 8: with the hero on the cell, the hero takes a tile there that has
///   [`flags::ITEM`] or [`flags::WEAPON`], and the hotspot turns off; an empty cell or
///   another tile ends the pass. With the hero elsewhere, an empty object layer gets the
///   item of the hotspot, so the item becomes visible.
/// - Kind 5: the same, but the hero takes a tile with [`flags::ITEM`] or [`flags::MAP`],
///   and the pass goes on in the other cases.
/// - Kind 1: an empty object layer gets the item of the current world cell (`+0x0A`, its
///   `hotspot_item`), also with the hero on the cell (`seg4:0x32D6`).
/// - Other kinds: nothing.
pub(crate) fn hotspot_pass(world: &mut World, game: &GameData, events: &mut Vec<Event>) {
    let hero = world.hero.position;
    let has = |tile: u16, wanted: u32| {
        game.tiles
            .get(usize::from(tile))
            .is_some_and(|tile| tile.flags & wanted != 0)
    };
    for index in 0..world.zone_state().hotspots.len() {
        let state = world.zone_state();
        let hotspot = state.hotspots[index];
        let cell = Position {
            x: usize::from(hotspot.x),
            y: usize::from(hotspot.y),
        };
        if hotspot.enabled == 0 {
            continue;
        }
        let tile = state.tile(cell, OBJECT_LAYER);
        let wanted = match hotspot.kind {
            0 | 2 | 6 | 8 => flags::ITEM | flags::WEAPON,
            5 => flags::ITEM | flags::MAP,
            WORLD_ITEM_KIND => {
                let item = world
                    .map
                    .as_ref()
                    .and_then(|map| map.current_cell().hotspot_item);
                if tile.is_none() && item.is_some() {
                    world.zone_state_mut().set_tile(cell, OBJECT_LAYER, item);
                }
                continue;
            }
            _ => continue,
        };
        if cell != hero {
            if tile.is_none() {
                world
                    .zone_state_mut()
                    .set_tile(cell, OBJECT_LAYER, hotspot.argument);
            }
            continue;
        }
        match tile {
            Some(tile) if has(tile, wanted) => {
                let state = world.zone_state_mut();
                state.set_tile(cell, OBJECT_LAYER, None);
                state.hotspots[index].enabled = 0;
                add(world, game, tile, events);
            }
            _ if hotspot.kind == 5 => {}
            _ => return,
        }
    }
}

/// Removes the first `item` of the inventory, as `seg4:0xB1EA` does.
fn remove(world: &mut World, item: u16, events: &mut Vec<Event>) {
    if let Some(index) = world.inventory.iter().position(|&held| held == item) {
        world.inventory.remove(index);
        events.push(Event::ItemRemoved { item });
    }
}

#[cfg(test)]
mod tests {
    use da_formats::zone::Zone;
    use da_formats::zone_extras::Hotspot;

    use super::*;
    use crate::attack::tests::add_weapon_tile;
    use crate::characters::tests::tile;
    use crate::command::Command;
    use crate::input::Buttons;
    use crate::state::{GameState, ready};
    use crate::test_game;

    const MINT: u16 = 696;
    const TEQUILA: u16 = 1038;
    const ROCK_ITEM: u16 = 1100;
    const WHIP: u16 = 449;

    /// The test game with healing and harmful items, a whip, and zones up to
    /// [`BANANA_ZONE`]. The hero has all the items.
    fn game_and_state() -> (GameData, GameState) {
        let mut game = test_game::game();
        game.hotspots.clear();
        game.tiles.resize(usize::from(BANANAS) + 1, tile(0));
        for item in [MINT, BANANAS] {
            game.tiles[usize::from(item)] = tile(flags::HEALING);
        }
        game.tiles[usize::from(TEQUILA)] = tile(flags::HARMFUL);
        add_weapon_tile(&mut game, WHIP);
        let mut whip = game.characters[&0].clone();
        whip.frames = [None; da_formats::character::FRAME_COUNT];
        whip.frames[ITEM_FRAME] = Some(WHIP);
        game.characters.insert(1, whip);
        let room = Zone {
            width: 9,
            height: 9,
            kind: 0,
            unknown: 0,
            cells: vec![[Some(test_game::FLOOR), None, None]; 81],
        };
        game.zones.resize(usize::from(BANANA_ZONE) + 1, room);
        let mut state = ready(&game, 0, 0);
        state.world.inventory = vec![MINT, MINT, BANANAS, TEQUILA, ROCK_ITEM, WHIP];
        (game, state)
    }

    fn sounds(events: &[Event]) -> Vec<u16> {
        events
            .iter()
            .filter_map(|event| match event {
                Event::Sound { sound } => Some(*sound),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_healing_item_heals_only_a_hurt_hero() {
        let (game, mut state) = game_and_state();
        let events = state.drop_item_on_hero(&game, MINT);
        assert_eq!(sounds(&events), [NO_GO_SOUND]);
        assert_eq!(state.world.inventory.len(), 6, "the item stays");

        state.world.hurt(200);
        let hurt = state.world.health.value();
        let events = state.drop_item_on_hero(&game, MINT);
        assert_eq!(state.world.health.value(), hurt + 50);
        assert_eq!(sounds(&events), [ITEM_SOUND]);
        assert!(events.contains(&Event::ItemRemoved { item: MINT }));
        assert_eq!(
            state.world.inventory.iter().filter(|&&i| i == MINT).count(),
            1
        );
    }

    #[test]
    fn a_harmful_item_damages_the_hero_as_other_damage_does() {
        let (game, mut state) = game_and_state();
        let mut expected = state.world.clone();
        expected.hurt(HARMFUL_DAMAGE);
        let events = state.drop_item_on_hero(&game, TEQUILA);
        assert_eq!(state.world.health, expected.health);
        assert_eq!(sounds(&events), [HURT_SOUND]);
        assert!(!state.world.inventory.contains(&TEQUILA));
    }

    #[test]
    fn a_weapon_item_equips_its_weapon_and_others_do_nothing() {
        let (game, mut state) = game_and_state();
        assert_eq!(sounds(&state.drop_item_on_hero(&game, WHIP)), [ITEM_SOUND]);
        assert_eq!(state.world.weapon, Some(1));
        assert_eq!(sounds(&state.drop_item_on_hero(&game, WHIP)), []);
        assert_eq!(state.world.inventory.len(), 6, "a weapon stays");
        assert_eq!(
            sounds(&state.drop_item_on_hero(&game, ROCK_ITEM)),
            [NO_GO_SOUND]
        );
    }

    #[test]
    fn no_drop_of_an_item_that_the_hero_does_not_have_or_outside_normal_play() {
        let (game, mut state) = game_and_state();
        state.world.hurt(100);
        let before = state.clone();
        assert_eq!(state.drop_item_on_hero(&game, 1085), []);
        state.wait = 1;
        assert_eq!(state.drop_item_on_hero(&game, MINT), []);
        state.wait = 0;
        assert_eq!(state, before);
    }

    #[test]
    fn bananas_at_one_cell_of_one_zone_are_too_much_fruit() {
        let (game, mut state) = game_and_state();
        state.world.hurt(100);
        assert!(state.world.enter(&game, BANANA_ZONE, Some(BANANA_CELL)));
        let events = state.drop_item_on_hero(&game, BANANAS);
        assert_eq!(
            events[..2],
            [
                Event::ProgramWave {
                    resource: BANANA_WAVE
                },
                Event::Said {
                    text: BANANA_TEXT.into()
                }
            ]
        );
        assert_eq!(state.message.as_ref().unwrap().text, BANANA_TEXT);
        assert!(!state.world.inventory.contains(&BANANAS));
        let waiting = state.step(&game, Buttons::NONE).state;
        assert!(waiting.message.is_some(), "the text waits for the button");
    }

    #[test]
    fn a_drop_in_a_run_is_an_outcome_between_two_ticks() {
        let (game, mut start) = game_and_state();
        start.world.inventory = vec![MINT, TEQUILA];
        let commands = [
            Command::Tick(Buttons::NONE),
            Command::DropItemOnHero { item: TEQUILA },
            Command::Tick(Buttons::NONE),
        ];
        let ticks = start.run(&game, commands);
        assert_eq!(ticks.len(), 3);
        assert_eq!(ticks[0].events, []);
        assert_eq!(ticks[1].command, commands[1]);
        assert_eq!(
            ticks[1].state.tick, ticks[0].state.tick,
            "a drop is not a tick"
        );
        assert_eq!(ticks[1].events[0], Event::ItemRemoved { item: TEQUILA });
        assert_eq!(ticks[2].state.world.inventory, [MINT]);
    }

    #[test]
    fn the_hotspot_pass_shows_an_item_and_the_hero_takes_it_on_its_cell() {
        let mut game = test_game::game();
        game.hotspots.clear();
        game.tiles[usize::from(test_game::ITEM)].flags |= flags::ITEM;
        let mut world = World::new(&game, 0).unwrap();
        let cell = Position { x: 0, y: 2 };
        world.zone_state_mut().hotspots.push(Hotspot {
            kind: 6,
            x: 0,
            y: 2,
            enabled: 1,
            argument: Some(test_game::ITEM),
        });
        let mut events = Vec::new();
        hotspot_pass(&mut world, &game, &mut events);
        assert_eq!(
            world.zone_state().tile(cell, OBJECT_LAYER),
            Some(test_game::ITEM)
        );
        assert_eq!(events, []);

        world.hero.position = cell;
        hotspot_pass(&mut world, &game, &mut events);
        assert_eq!(world.inventory, [test_game::ITEM]);
        assert_eq!(world.zone_state().tile(cell, OBJECT_LAYER), None);
        assert_eq!(world.zone_state().hotspots[0].enabled, 0);
        assert_eq!(
            events,
            [
                Event::Sound {
                    sound: PICK_UP_SOUND
                },
                Event::ItemAdded {
                    item: test_game::ITEM
                }
            ]
        );
    }

    #[test]
    fn the_inventory_holds_a_map_only_once() {
        let mut game = test_game::game();
        game.tiles[usize::from(test_game::ITEM)].flags |= flags::MAP;
        let mut world = World::new(&game, 0).unwrap();
        let mut events = Vec::new();
        add(&mut world, &game, test_game::ITEM, &mut events);
        add(&mut world, &game, test_game::ITEM, &mut events);
        assert_eq!(world.inventory, [test_game::ITEM]);
        game.tiles[usize::from(test_game::ITEM)].flags &= !flags::MAP;
        add(&mut world, &game, test_game::ITEM, &mut events);
        assert_eq!(world.inventory, [test_game::ITEM; 2]);
    }

    #[test]
    fn a_new_item_goes_to_position_2_and_the_locator_goes_first() {
        let mut game = test_game::game();
        let (a, b, c) = (test_game::FLOOR, test_game::WALL, test_game::ROCK);
        game.tiles[usize::from(test_game::ITEM)].flags = LOCATOR_FLAGS;
        let mut world = World::new(&game, 0).unwrap();
        let mut events = Vec::new();
        for item in [a, b, c, test_game::ITEM] {
            add(&mut world, &game, item, &mut events);
        }
        assert_eq!(world.inventory, [test_game::ITEM, a, b, c]);
        add(&mut world, &game, a, &mut events);
        assert_eq!(world.inventory, [test_game::ITEM, a, a, b, c]);
    }

    /// The commands of a press and a release of the left button at window pixel (`x`, `y`).
    fn click(x: i32, y: i32) -> [Command; 2] {
        let at = crate::window::to_play_area(crate::controls::Point { x, y });
        let event = |action| Command::Mouse(crate::controls::MouseEvent { action, at });
        [
            event(crate::controls::MouseAction::LeftDown),
            event(crate::controls::MouseAction::LeftUp),
        ]
    }

    /// A window pixel in the name box of inventory row `row`.
    fn row(row: i32) -> [Command; 2] {
        click(400, 11 + 32 * row + 16)
    }

    fn run(game: &GameData, state: &mut GameState, commands: &[[Command; 2]]) -> Vec<Event> {
        let outcomes = state.run(game, commands.iter().flatten().copied());
        *state = outcomes.last().unwrap().state.clone();
        outcomes
            .into_iter()
            .flat_map(|outcome| outcome.events)
            .collect()
    }

    const TWO_TICKS: [Command; 2] = [Command::Tick(Buttons::NONE), Command::Tick(Buttons::NONE)];

    #[test]
    fn a_click_on_an_item_carries_it_and_a_click_on_the_weapon_box_equips_it() {
        let (game, mut state) = game_and_state();
        run(&game, &mut state, &[row(5)]);
        let carried = state.controls.carried.unwrap();
        assert_eq!((carried.item, carried.index), (WHIP, 5));
        let before = state.clone();
        run(&game, &mut state, &[TWO_TICKS]);
        assert_eq!(state.world, before.world, "the carry mode stops the game");
        let events = run(&game, &mut state, &[click(400, 272)]);
        assert_eq!(sounds(&events), [ITEM_SOUND]);
        assert_eq!(state.world.weapon, Some(1));
        assert_eq!(state.controls.carried, None);
        run(&game, &mut state, &[row(4)]);
        let events = run(&game, &mut state, &[click(400, 272)]);
        assert_eq!(sounds(&events), [NO_GO_SOUND], "the rock is no weapon");
        assert_eq!(state.world.weapon, Some(1));
    }

    #[test]
    fn the_health_meter_takes_healing_and_harmful_items_and_gives_others_to_the_zone() {
        let (game, mut state) = game_and_state();
        let events = run(&game, &mut state, &[row(3), click(459, 272)]);
        assert_eq!(sounds(&events), [HURT_SOUND]);
        assert!(!state.world.inventory.contains(&TEQUILA));
        let events = run(&game, &mut state, &[row(0), click(459, 272)]);
        assert!(events.contains(&Event::ItemRemoved { item: MINT }));
        // The rock, now in row 2, goes to zone cell (13, 8), which is far from the hero.
        let events = run(&game, &mut state, &[row(2), click(459, 272)]);
        assert_eq!(sounds(&events), [NO_GO_SOUND]);
        assert!(state.world.inventory.contains(&ROCK_ITEM));
    }

    #[test]
    fn a_drop_on_the_hero_cell_uses_the_item_and_a_far_cell_says_no() {
        let (game, mut state) = game_and_state();
        state.world.hurt(200);
        let hurt = state.world.health.value();
        let hero = crate::window::from_play_area(crate::controls::Point { x: 48, y: 48 });
        let events = run(&game, &mut state, &[row(0), click(hero.x, hero.y)]);
        assert_eq!(state.world.health.value(), hurt + 50);
        assert_eq!(sounds(&events), [ITEM_SOUND]);
        let events = run(&game, &mut state, &[row(0), click(200, 200)]);
        assert_eq!(sounds(&events), [NO_GO_SOUND]);
        assert!(state.world.inventory.contains(&MINT));
    }

    #[test]
    fn the_carried_item_goes_back_when_the_cursor_goes_right_of_the_inventory() {
        let (game, mut state) = game_and_state();
        run(&game, &mut state, &[row(2)]);
        let at = crate::window::to_play_area(crate::controls::Point { x: 476, y: 100 });
        let moved = Command::Mouse(crate::controls::MouseEvent {
            action: crate::controls::MouseAction::Move,
            at,
        });
        run(
            &game,
            &mut state,
            &[[moved, Command::Tick(Buttons::NONE)]],
        );
        assert!(
            state.controls.carried.is_some(),
            "the last position was in the play area"
        );
        run(&game, &mut state, &[[moved, Command::Tick(Buttons::NONE)]]);
        assert_eq!(state.controls.carried, None);
        assert_eq!(state.world.inventory.len(), 6);
    }

    #[test]
    fn a_click_on_the_locator_opens_the_world_map() {
        let (mut game, mut state) = game_and_state();
        game.tiles[usize::from(ROCK_ITEM)].flags = LOCATOR_FLAGS;
        run(&game, &mut state, &[row(4)]);
        assert!(state.controls.map_open);
        assert_eq!(state.controls.carried, None);
    }

    #[test]
    fn the_scroll_bar_moves_the_rows_of_the_inventory() {
        let (game, mut state) = game_and_state();
        state.world.inventory.extend([MINT, MINT, WHIP]);
        let down_button = click(488, 230);
        run(&game, &mut state, &[down_button, down_button]);
        assert_eq!(state.controls.inventory_scroll, 2);
        run(&game, &mut state, &[click(488, 230)]);
        assert_eq!(
            state.controls.inventory_scroll, 2,
            "9 items show 7 rows from item 2"
        );
        run(&game, &mut state, &[row(0)]);
        assert_eq!(state.controls.carried.unwrap().item, BANANAS);
        run(&game, &mut state, &[click(488, 14)]);
        assert_eq!(state.controls.inventory_scroll, 1);
    }
}
