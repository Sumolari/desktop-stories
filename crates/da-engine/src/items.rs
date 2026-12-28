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
//!   sound 0. Bananas dropped on the hero at cell (3, 4) of zone 113 first show
//!   [`GameData::bananas_text`] with a sound of the program. The original heals after the
//!   player closes that text; the engine heals at once.
//! - [`flags::HARMFUL`]: the original removes the item, damages the hero by 35 (scaled by
//!   the difficulty, as all damage), and plays sound 4 (`INDYHURT.WAV`).
//! - Else sound 8.
//!
//! The side panel has two more places to drop an item on: a box that equips a weapon
//! and a box that heals or damages the hero. The engine does not have them.

use da_formats::character::ITEM_FRAME;
use da_formats::tile::flags;
use da_formats::zone_extras::Hotspot;
use da_formats::{GameData, GameKind};

use crate::controls::Point;
use crate::rules::Rules;
use crate::script::Message;
use crate::state::Event;
use crate::world::{Health, OBJECT_LAYER, Position, World, cell_center, cell_number};
use crate::yoda::{self, weapon};

const BANANAS: u16 = 1133;
const BANANA_ZONE: u16 = 113;
const BANANA_CELL: Position = Position { x: 3, y: 4 };
/// The `WAVE` resource of `DESKADV.EXE` that the original plays with
/// [`GameData::bananas_text`].
pub const BANANA_WAVE: u16 = 102;

/// The anchor of the bananas text: the original forgets the view origin there
/// (`seg4:0x4066`), so the bubble points at the zone pixel of the hero cell.
fn bananas_anchor(hero: Position) -> Point {
    cell_center(cell_number(hero.x), cell_number(hero.y))
}

/// Drops `item` on the hero. Returns the text that the hero then says, if any.
pub(crate) fn drop_on_hero(
    world: &mut World,
    game: &GameData,
    item: u16,
    events: &mut Vec<Event>,
) -> Option<Message> {
    let tile = game.tiles.get(usize::from(item))?;
    let rules = Rules::of(game.kind);
    let sound = |sound: u16| Event::Sound { sound };
    if tile.has(flags::WEAPON) {
        if game.kind == GameKind::Yoda {
            yoda::equip(world, game, item, events);
            return None;
        }
        let weapon = weapon_of(game, item);
        if weapon.is_some() && weapon != world.weapon {
            events.push(sound(rules.sounds.item_used));
        }
        world.weapon = weapon;
        return None;
    }
    if tile.has(flags::HEALING) {
        if world.health == Health::FULL {
            events.push(sound(rules.sounds.no_go));
            return None;
        }
        let bananas = game.kind == GameKind::Indy
            && item == BANANAS
            && world.zone == BANANA_ZONE
            && world.hero.position == BANANA_CELL;
        let text = game.bananas_text.as_deref().filter(|_| bananas);
        let message = text.map(|text| {
            events.push(Event::ProgramWave {
                resource: BANANA_WAVE,
            });
            events.push(Event::Said { text: text.into() });
            Message {
                anchor: bananas_anchor(world.hero.position),
                text: text.into(),
                game_dialog: true,
                gives: None,
            }
        });
        world.change_health(rules.healing_amount(item), events);
        remove(world, item, events);
        events.push(sound(rules.sounds.item_used));
        return message;
    }
    if tile.has(flags::HARMFUL) {
        world.change_health(-rules.harmful_on_hero, events);
        remove(world, item, events);
        events.push(sound(rules.sounds.hurt));
        return None;
    }
    events.push(sound(rules.sounds.no_go));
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
    let sounds = Rules::of(game.kind).sounds;
    let no_go = Event::Sound {
        sound: sounds.no_go,
    };
    if !game
        .tiles
        .get(usize::from(item))
        .is_some_and(|tile| tile.has(flags::WEAPON))
    {
        events.push(no_go);
        return;
    }
    if game.kind == GameKind::Yoda {
        if !yoda::equip(world, game, item, events) {
            events.push(no_go);
        }
        return;
    }
    let weapon = weapon_of(game, item);
    if weapon.is_none() {
        events.push(no_go);
    } else if weapon != world.weapon {
        events.push(Event::Sound {
            sound: sounds.item_used,
        });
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
    let rules = Rules::of(game.kind);
    let sound = |sound: u16| Event::Sound { sound };
    if tile.has(flags::HEALING) {
        if world.health == Health::FULL {
            events.push(sound(rules.sounds.no_go));
            return true;
        }
        world.change_health(rules.healing_amount(item), events);
        events.push(sound(rules.sounds.item_used));
        remove(world, item, events);
        return true;
    }
    if tile.has(flags::HARMFUL) {
        world.change_health(-rules.harmful_on_meter, events);
        events.push(sound(rules.sounds.hurt));
        remove(world, item, events);
        return true;
    }
    false
}

/// The hotspot kind where the generator puts the item that a zone needs (`seg3:0x6124`).
const NEEDED_ITEM_KIND: u32 = 12;
/// The hotspot kind where the generator puts the item that a zone gives (`seg3:0x627A`).
const GIVEN_ITEM_KIND: u32 = 0;
/// The item class of keys (tile flags `+0x406` bit 0). A drop next to the hero does not
/// take a key from the inventory.
const KEY_CLASS: u32 = 0x1_0000;

/// Where a carried item lands, from the zone cell under the button (`seg4:0x3F04`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DropPlace {
    Hero,
    /// One of the 8 cells around the hero.
    Near(Position),
    Far,
}

impl DropPlace {
    pub(crate) fn of(hero: Position, cell: Option<Position>) -> Self {
        match cell {
            Some(cell) if cell == hero => Self::Hero,
            Some(cell) if cell.x.abs_diff(hero.x) <= 1 && cell.y.abs_diff(hero.y) <= 1 => {
                Self::Near(cell)
            }
            _ => Self::Far,
        }
    }
}

/// What a drop next to the hero gives: the sound for the end of the "use item" check,
/// the text that the character at the cell says first, and the item that then shows at
/// the cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NearDrop {
    pub sound: u16,
    pub message: Option<Message>,
    pub found: Option<(u16, Position)>,
}

/// A carried item dropped on `target`, one of the 8 cells around the hero
/// (`seg4:0x41EA`). The current world cell decides; without a world map nothing happens.
/// - A gate cell that is not solved, with the item that it needs: by the kind of the gate
///   puzzle. Kind 0, when the object tile at `target` is the character item of the cell
///   and an enabled hotspot is there: if the cell gives an item, the hero loses the item,
///   the cell is solved and finished, the character says the "thanks" text of the puzzle,
///   and the given item shows. Kind 1, when an enabled hotspot of kind 12 is there: the
///   cell is solved, the hero loses the item unless it is a key, and the given item shows
///   when an enabled hotspot of kind 0 at `target` holds it (the cell is then finished).
/// - Another cell, with the item that it needs: when the first enabled hotspot at
///   `target` has kind 12, the cell is solved and the hero loses the item unless it is a
///   key.
///
/// The sound is 0 when one of these happens, else 8. Kind 0 with no given item plays
/// sound 0 and changes nothing.
pub(crate) fn drop_near(
    world: &mut World,
    game: &GameData,
    item: u16,
    target: Position,
    events: &mut Vec<Event>,
) -> NearDrop {
    let sounds = Rules::of(game.kind).sounds;
    let mut drop = NearDrop {
        sound: sounds.no_go,
        message: None,
        found: None,
    };
    let Some(map) = world.map.as_ref() else {
        return drop;
    };
    let cell = *map.current_cell();
    let gate_puzzle = cell
        .gate
        .filter(|_| !cell.solved)
        .map(|gate| map.puzzles(&cell).get(gate).copied().flatten());
    if cell.needed_item != Some(item) {
        return drop;
    }
    let state = world.zone_state();
    let at_target = |hotspot: &&Hotspot| {
        usize::from(hotspot.x) == target.x && usize::from(hotspot.y) == target.y
    };
    let first_enabled = state
        .hotspots
        .iter()
        .filter(at_target)
        .find(|hotspot| hotspot.enabled == 1)
        .copied();
    let enabled_of_kind = |kind: u32, argument: Option<Option<u16>>| {
        state.hotspots.iter().filter(at_target).any(|hotspot| {
            hotspot.enabled != 0
                && hotspot.kind == kind
                && argument.is_none_or(|argument| hotspot.argument == argument)
        })
    };
    let object = state.tile(target, OBJECT_LAYER);
    let has_switch = enabled_of_kind(NEEDED_ITEM_KIND, None);
    let gives_here = enabled_of_kind(GIVEN_ITEM_KIND, Some(cell.given_item));
    let is_key = game
        .tiles
        .get(usize::from(item))
        .is_some_and(|tile| tile.has(KEY_CLASS));
    let mut lose_item = false;
    let mut solved = false;
    let mut finished = false;
    match gate_puzzle {
        Some(puzzle) => {
            let Some(puzzle) = puzzle.and_then(|puzzle| game.puzzles.get(&puzzle)) else {
                return drop;
            };
            match puzzle.kind {
                0 if cell.hotspot_item == object && first_enabled.is_some() => {
                    drop.sound = sounds.item_used;
                    if let Some(given) = cell.given_item {
                        lose_item = true;
                        solved = true;
                        finished = true;
                        drop.message = Some(Message {
                            anchor: world.cell_anchor(cell_number(target.x), cell_number(target.y)),
                            text: puzzle.thanks.clone(),
                            game_dialog: true,
                            gives: None,
                        });
                        drop.found = Some((given, target));
                    }
                }
                1 if has_switch => {
                    drop.sound = sounds.item_used;
                    lose_item = !is_key;
                    solved = true;
                    if let Some(given) = cell.given_item.filter(|_| gives_here) {
                        finished = true;
                        drop.found = Some((given, target));
                    }
                }
                _ => {}
            }
        }
        None => {
            if first_enabled.is_some_and(|hotspot| hotspot.kind == NEEDED_ITEM_KIND) {
                drop.sound = sounds.item_used;
                lose_item = !is_key;
                solved = true;
            }
        }
    }
    if let Some(map) = world.map.as_mut() {
        let cell = map.current_cell_mut();
        cell.solved |= solved;
        cell.finished |= finished;
    }
    if lose_item {
        remove(world, item, events);
    }
    drop
}

/// The character whose item frame is `item`: the weapon that the item equips.
pub(crate) fn weapon_of(game: &GameData, item: u16) -> Option<u16> {
    game.characters
        .iter()
        .find(|(_, character)| character.frames[ITEM_FRAME] == Some(item))
        .map(|(number, _)| *number)
}

/// The item has exactly the flags of the locator: a click on it in the inventory opens
/// the world map (`seg4:0x5AAC`).
pub(crate) fn is_locator(game: &GameData, item: u16) -> bool {
    game.tiles
        .get(usize::from(item))
        .is_some_and(|tile| tile.flags == LOCATOR_FLAGS)
}

/// The item that opens the world map.
#[must_use]
pub fn locator(game: &GameData) -> Option<u16> {
    (0..u16::try_from(game.tiles.len()).ok()?).find(|&item| is_locator(game, item))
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
    if !world.yoda.as_ref().is_some_and(|yoda| yoda.silent_items) {
        events.push(Event::Sound {
            sound: Rules::of(game.kind).sounds.pick_up,
        });
    }
    let index = if item_flags == LOCATOR_FLAGS {
        0
    } else {
        NEW_ITEM_INDEX.min(world.inventory.len())
    };
    world.inventory.insert(index, item);
    events.push(Event::ItemAdded { item });
}

/// The tile flags of the items that the hero takes on a hotspot of `kind`
/// ([`hotspot_pass`]); one of the flags is enough. None for other kinds.
const fn taken_flags(kind: u32) -> Option<u32> {
    match kind {
        0 | 2 | 6 | 8 => Some(flags::ITEM | flags::WEAPON),
        5 => Some(flags::ITEM | flags::MAP),
        _ => None,
    }
}

/// The hero takes the tile on the object layer of `cell` when he walks onto it: an enabled
/// item hotspot is there and the tile has a flag that the hotspot takes ([`hotspot_pass`]).
#[must_use]
pub fn takes_item_at(world: &World, game: &GameData, cell: Position) -> bool {
    let state = world.zone_state();
    let Some(tile) = state
        .tile(cell, OBJECT_LAYER)
        .and_then(|tile| game.tiles.get(usize::from(tile)))
    else {
        return false;
    };
    state.hotspots.iter().any(|hotspot| {
        hotspot.enabled != 0
            && usize::from(hotspot.x) == cell.x
            && usize::from(hotspot.y) == cell.y
            && taken_flags(hotspot.kind).is_some_and(|wanted| tile.flags & wanted != 0)
    })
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
        let wanted = match (hotspot.kind, taken_flags(hotspot.kind)) {
            (_, Some(wanted)) => wanted,
            (WORLD_ITEM_KIND, None) => {
                let item = world
                    .map
                    .as_ref()
                    .and_then(|map| map.current_cell().hotspot_item);
                if tile.is_none() && item.is_some() {
                    world.zone_state_mut().set_tile(cell, OBJECT_LAYER, item);
                }
                continue;
            }
            (_, None) => continue,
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

/// Removes the first `item` of the inventory, as `seg4:0xB1EA` does. Without its first light
/// saber, the hero of Yoda Stories has no weapon in the hand (0x412740).
pub(crate) fn remove(world: &mut World, item: u16, events: &mut Vec<Event>) {
    if let Some(index) = world.inventory.iter().position(|&held| held == item) {
        world.inventory.remove(index);
        events.push(Event::ItemRemoved { item });
        if world.yoda.is_some() && item == weapon::SABER {
            world.weapon = None;
        }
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

    const INDY: crate::Sounds = Rules::of(GameKind::Indy).sounds;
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
        assert_eq!(sounds(&events), [INDY.no_go]);
        assert_eq!(state.world.inventory.len(), 6, "the item stays");

        state.world.hurt(200);
        let hurt = state.world.health.value();
        let events = state.drop_item_on_hero(&game, MINT);
        assert_eq!(state.world.health.value(), hurt + 50);
        assert_eq!(sounds(&events), [INDY.item_used]);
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
        expected.hurt(35);
        let events = state.drop_item_on_hero(&game, TEQUILA);
        assert_eq!(state.world.health, expected.health);
        assert_eq!(sounds(&events), [INDY.hurt]);
        assert!(!state.world.inventory.contains(&TEQUILA));
    }

    #[test]
    fn a_weapon_item_equips_its_weapon_and_others_do_nothing() {
        let (game, mut state) = game_and_state();
        assert_eq!(
            sounds(&state.drop_item_on_hero(&game, WHIP)),
            [INDY.item_used]
        );
        assert_eq!(state.world.weapon, Some(1));
        assert_eq!(sounds(&state.drop_item_on_hero(&game, WHIP)), []);
        assert_eq!(state.world.inventory.len(), 6, "a weapon stays");
        assert_eq!(
            sounds(&state.drop_item_on_hero(&game, ROCK_ITEM)),
            [INDY.no_go]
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
        let text = game.bananas_text.clone().unwrap();
        let events = state.drop_item_on_hero(&game, BANANAS);
        assert_eq!(
            events[..2],
            [
                Event::ProgramWave {
                    resource: BANANA_WAVE
                },
                Event::Said {
                    text: text.as_str().into()
                }
            ]
        );
        assert_eq!(state.message.as_ref().unwrap().text, text.as_str());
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
                    sound: INDY.pick_up
                },
                Event::ItemAdded {
                    item: test_game::ITEM
                }
            ]
        );
    }

    /// A weapon in the data has only [`flags::WEAPON`]; the hero takes it on a hotspot of
    /// kind 8 as an item. With the hotspot off, the tile is only a part of the scene.
    #[test]
    fn the_hero_takes_a_weapon_only_tile_on_an_item_hotspot() {
        let mut game = test_game::game();
        game.hotspots.clear();
        game.tiles[usize::from(test_game::ITEM)].flags = flags::OBJECT | flags::WEAPON;
        let mut world = World::new(&game, 0).unwrap();
        let cell = Position { x: 0, y: 2 };
        world.zone_state_mut().hotspots.push(Hotspot {
            kind: 8,
            x: 0,
            y: 2,
            enabled: 1,
            argument: Some(test_game::ITEM),
        });
        hotspot_pass(&mut world, &game, &mut Vec::new());
        assert!(takes_item_at(&world, &game, cell));
        assert!(!takes_item_at(&world, &game, Position { x: 1, y: 2 }));
        world.zone_state_mut().hotspots[0].enabled = 0;
        assert!(!takes_item_at(&world, &game, cell));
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
        let mut world = state.world.clone();
        world.score = before.world.score;
        assert_eq!(world, before.world, "the carry mode stops the game");
        let events = run(&game, &mut state, &[click(400, 272)]);
        assert_eq!(sounds(&events), [INDY.item_used]);
        assert_eq!(state.world.weapon, Some(1));
        assert_eq!(state.controls.carried, None);
        run(&game, &mut state, &[row(4)]);
        let events = run(&game, &mut state, &[click(400, 272)]);
        assert_eq!(sounds(&events), [INDY.no_go], "the rock is no weapon");
        assert_eq!(state.world.weapon, Some(1));
    }

    #[test]
    fn the_health_meter_takes_healing_and_harmful_items_and_gives_others_to_the_zone() {
        let (game, mut state) = game_and_state();
        let events = run(&game, &mut state, &[row(3), click(459, 272)]);
        assert_eq!(sounds(&events), [INDY.hurt]);
        assert!(!state.world.inventory.contains(&TEQUILA));
        let events = run(&game, &mut state, &[row(0), click(459, 272)]);
        assert!(events.contains(&Event::ItemRemoved { item: MINT }));
        // The rock, now in row 2, goes to zone cell (13, 8), which is far from the hero.
        let events = run(&game, &mut state, &[row(2), click(459, 272)]);
        assert_eq!(sounds(&events), [INDY.no_go]);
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
        assert_eq!(sounds(&events), [INDY.item_used]);
        let events = run(&game, &mut state, &[row(0), click(200, 200)]);
        assert_eq!(sounds(&events), [INDY.no_go]);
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
        run(&game, &mut state, &[[moved, Command::Tick(Buttons::NONE)]]);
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

    const CHARACTER_TILE: u16 = test_game::ROCK;
    const GIVEN: u16 = MINT;
    const GATE_PUZZLE: u16 = 5;
    const TARGET: Position = Position { x: 2, y: 1 };

    /// The window pixel at the center of zone cell `cell` (the zone has the width 9).
    fn cell_click(cell: Position) -> [Command; 2] {
        let center = |cell: usize| i32::try_from(cell).unwrap() * 32 + 16 + 12;
        click(center(cell.x), center(cell.y))
    }

    /// A gate cell that needs the rock and gives a mint, with its character tile on
    /// [`TARGET`], next to the hero, and an enabled hotspot of `kind` there.
    fn gate(puzzle_kind: u32, hotspot_kind: u32) -> (GameData, GameState) {
        let (mut game, mut state) = game_and_state();
        game.puzzles.insert(
            GATE_PUZZLE,
            da_formats::puzzle::Puzzle {
                kind: puzzle_kind,
                item_class: 0,
                unknown_mask: 0,
                request: String::new(),
                thanks: "Gracias".into(),
                offer: String::new(),
                extra: String::new(),
                fifth_text: String::new(),
                item: ROCK_ITEM,
                second_item: None,
            },
        );
        let mut cells = [crate::generator::Cell::default(); crate::generator::CELLS];
        cells[0] = crate::generator::Cell {
            gate: Some(0),
            needed_item: Some(ROCK_ITEM),
            given_item: Some(GIVEN),
            hotspot_item: Some(CHARACTER_TILE),
            ..crate::generator::Cell::default()
        };
        state.world.map = Some(crate::world::WorldMap {
            seed: 0,
            cells,
            current: crate::generator::Point { x: 0, y: 0 },
            goal: 0,
            goal_item: None,
            gate_puzzles: vec![Some(GATE_PUZZLE)],
            score_weight: 0,
            yoda: None,
        });
        let zone = state.world.zone_state_mut();
        zone.set_tile(TARGET, OBJECT_LAYER, Some(CHARACTER_TILE));
        zone.hotspots.push(Hotspot {
            kind: hotspot_kind,
            x: 2,
            y: 1,
            enabled: 1,
            argument: Some(GIVEN),
        });
        (game, state)
    }

    fn current_cell(state: &GameState) -> crate::generator::Cell {
        *state.world.map.as_ref().unwrap().current_cell()
    }

    #[test]
    fn the_needed_item_next_to_the_hero_gets_thanks_and_the_given_item() {
        let (game, mut state) = gate(0, 1);
        let events = run(&game, &mut state, &[row(4), cell_click(TARGET)]);
        assert!(events.contains(&Event::ItemRemoved { item: ROCK_ITEM }));
        assert_eq!(
            state.message,
            Some(Message {
                anchor: Point {
                    x: 2 * 32 + 16,
                    y: 32 + 16
                },
                text: "Gracias".into(),
                game_dialog: true,
                gives: None,
            })
        );
        let cell = current_cell(&state);
        assert!(cell.solved && cell.finished);
        let events = run(
            &game,
            &mut state,
            &[[Command::Tick(Buttons::ACTION), Command::Tick(Buttons::NONE)]],
        );
        assert!(events.contains(&Event::ItemShown {
            item: GIVEN,
            at: TARGET
        }));
        assert_eq!(sounds(&events), [INDY.item_used]);
        assert_eq!(state.found_item, Some((GIVEN, TARGET)));
    }

    #[test]
    fn another_item_or_another_place_next_to_the_hero_says_no() {
        let (game, mut state) = gate(0, 1);
        let events = run(&game, &mut state, &[row(5), cell_click(TARGET)]);
        assert_eq!(sounds(&events), [INDY.no_go], "the whip is not needed");
        let events = run(
            &game,
            &mut state,
            &[row(4), cell_click(Position { x: 1, y: 2 })],
        );
        assert_eq!(sounds(&events), [INDY.no_go], "no character there");
        assert!(state.world.inventory.contains(&ROCK_ITEM));
        assert!(!current_cell(&state).solved);
    }

    #[test]
    fn a_kind_1_gate_takes_the_item_on_its_kind_12_hotspot() {
        let (game, mut state) = gate(1, NEEDED_ITEM_KIND);
        let events = run(&game, &mut state, &[row(4), cell_click(TARGET)]);
        assert_eq!(sounds(&events), [INDY.item_used]);
        assert!(!state.world.inventory.contains(&ROCK_ITEM));
        let cell = current_cell(&state);
        assert!(
            cell.solved && !cell.finished,
            "no kind 0 hotspot holds the mint"
        );
        assert_eq!(state.message, None);
        assert_eq!(state.found_item, None);
    }

    #[test]
    fn the_use_item_check_replaces_or_stops_the_sound_of_the_drop() {
        use da_formats::opcode::instructions::{NO_DROP_SOUND, PLAY_SOUND};
        let (mut game, mut state) = game_and_state();
        let rock = i16::try_from(CHARACTER_TILE).unwrap();
        let item = i16::try_from(ROCK_ITEM).unwrap();
        let command = |opcode, arguments: [i16; 5]| da_formats::action::Command {
            opcode,
            arguments,
            text: String::new(),
        };
        game.actions.insert(
            0,
            vec![da_formats::action::Action {
                conditions: vec![command(
                    da_formats::opcode::conditions::USE_ITEM_ON,
                    [2, 1, 1, rock, item],
                )],
                instructions: vec![command(PLAY_SOUND, [5, 0, 0, 0, 0])],
            }],
        );
        let zone = state.world.zone_state_mut();
        zone.actions_enabled = vec![true];
        zone.set_tile(TARGET, OBJECT_LAYER, Some(CHARACTER_TILE));
        let events = run(&game, &mut state, &[row(4), cell_click(TARGET)]);
        assert_eq!(sounds(&events), [5]);
        let events = run(&game, &mut state, &[row(5), cell_click(TARGET)]);
        assert_eq!(sounds(&events), [INDY.no_go], "the check needs the rock");
        if let Some(actions) = game.actions.get_mut(&0) {
            actions[0].instructions = vec![command(NO_DROP_SOUND, [0; 5])];
        }
        let events = run(&game, &mut state, &[row(4), cell_click(TARGET)]);
        assert_eq!(sounds(&events), []);
    }

    #[test]
    fn a_weapon_item_without_a_character_takes_the_weapon_away() {
        const NO_CHARACTER: u16 = 450;
        let (mut game, mut state) = game_and_state();
        add_weapon_tile(&mut game, NO_CHARACTER);
        state.world.inventory.push(NO_CHARACTER);
        state.drop_item_on_hero(&game, WHIP);
        assert_eq!(state.world.weapon, Some(1));
        let events = state.drop_item_on_hero(&game, NO_CHARACTER);
        assert_eq!(state.world.weapon, None, "seg4:0x41AA");
        assert_eq!(sounds(&events), []);

        state.drop_item_on_hero(&game, WHIP);
        let events = run(&game, &mut state, &[row(6), click(400, 272)]);
        assert_eq!(state.world.weapon, None, "seg4:0x5CDE");
        assert_eq!(sounds(&events), [INDY.no_go]);
    }
}
