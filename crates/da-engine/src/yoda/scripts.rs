//! The script conditions that only Yoda Stories has (0x4238D0). `da_formats` gives them
//! numbers from [`conditions::FIRST_YODA`].

use da_formats::action::Command;
use da_formats::opcode::conditions as c;
use da_formats::zone_extras::Hotspot;

use crate::script::{Place, item_tile, layer, position, word};
use crate::world::{Position, World};

use super::{HINT_ITEM, weapon};

/// The cell and the item of a "use item on" check.
type UsedItem = Option<(Position, u16)>;

/// The hotspots where the generator puts the item that a zone gives.
const ZONE_ITEM_KIND: u32 = 0;

/// Items that are never a wrong item: the weapons and the hint item.
fn is_never_wrong(item: u16) -> bool {
    weapon::is_saber(item)
        || (weapon::FORCE..=weapon::DETONATOR).contains(&item)
        || weapon::UNUSED.contains(&item)
        || item == HINT_ITEM
}

/// The item that the condition wants: −1 is the item that the world cell needs.
fn wanted(argument: i16, place: Place) -> i16 {
    if argument == -1 {
        word(place.cell.and_then(|cell| cell.needed_item))
    } else {
        argument
    }
}

/// "Use item on": tile −1 is any tile, and a cell that needs no item accepts none.
pub(crate) fn uses_item_on(command: &Command, used: UsedItem, place: Place) -> bool {
    let [x, y, on_layer, tile, item] = command.arguments;
    used.is_some_and(|(target, used)| {
        position(x, y) == Some(target)
            && (tile == -1
                || layer(on_layer)
                    .is_some_and(|layer| place.state.tile(target, layer) == item_tile(tile)))
            && item_tile(wanted(item, place)) == Some(used)
    })
}

fn uses_wrong_item_on(command: &Command, used: UsedItem, place: Place) -> bool {
    let [x, y, on_layer, tile, item] = command.arguments;
    used.is_some_and(|(target, used)| {
        let here = layer(on_layer).and_then(|layer| place.state.tile(target, layer));
        position(x, y) == Some(target)
            && (here.is_none() || here == item_tile(tile))
            && !is_never_wrong(used)
            && item_tile(wanted(item, place)).is_some_and(|wanted| wanted != used)
    })
}

/// Whether a condition of [`c::FIRST_YODA`] or more is true.
pub(crate) fn holds(command: &Command, used: UsedItem, world: &World, place: Place) -> bool {
    let Place { state, cell, .. } = place;
    let [a0, a1, ..] = command.arguments;
    let games_won = || {
        world
            .yoda
            .as_ref()
            .map_or(0, |yoda| yoda.games_won.cast_signed())
    };
    let holds_item = |hotspot: &Hotspot| {
        hotspot.kind == ZONE_ITEM_KIND
            && hotspot.enabled == 1
            && position(a0, a1)
                == Some(Position {
                    x: usize::from(hotspot.x),
                    y: usize::from(hotspot.y),
                })
    };
    match command.opcode {
        c::HEALTH_ABOVE => world.health.value() > a0,
        c::ALWAYS => true,
        c::GIVEN_ITEM_IS => cell.is_some_and(|cell| word(cell.given_item) == a0),
        c::USE_WRONG_ITEM_ON => uses_wrong_item_on(command, used, place),
        c::HERO_IS_AT => position(a0, a1) == Some(world.hero.position),
        c::SECTOR_COUNTER_IS => state.sector_counter == a0,
        c::SECTOR_COUNTER_BELOW => state.sector_counter < a0,
        c::SECTOR_COUNTER_ABOVE => state.sector_counter > a0,
        c::SECTOR_COUNTER_IS_NOT => state.sector_counter != a0,
        c::GAMES_WON_IS => games_won() == a0,
        c::GAMES_WON_ABOVE => games_won() > a0,
        c::HOTSPOT_HOLDS_ITEM => state.hotspots.iter().any(holds_item),
        c::HAS_ANY_REQUIRED_ITEM => cell.is_some_and(|cell| {
            [cell.needed_item, cell.second_needed_item]
                .into_iter()
                .flatten()
                .any(|item| world.inventory.contains(&item))
        }),
        c::COUNTER_IS_NOT => state.counter != a0,
        c::RANDOM_IS_NOT => state.random != a0,
        _ => false,
    }
}
