//! The steps of the hero that differ from Indiana Jones (0x40D310, 0x408130), and the flight
//! between a planet and Dagobah (0x407CA0).

use da_formats::GameData;
use da_formats::zone_extras::{Hotspot, hotspot_kind};

use crate::controls::Heading;
use crate::world::{Position, Step, World, WorldMap};

/// The hotspots of the place of a character: a step onto them does nothing.
const CHARACTER_KINDS: [u32; 2] = [1, 7];
/// The ship on Dagobah and the ship on a planet. The argument is the zone of the other one.
const SHIP_ON_DAGOBAH: u32 = 14;
const SHIP_ON_PLANET: u32 = 15;
pub const SHIP_KINDS: [u32; 2] = [SHIP_ON_DAGOBAH, SHIP_ON_PLANET];
/// The kind of the world cell at the far end of a vehicle: the arrival solves it.
const FAR_END_KIND: u16 = 7;

/// The hero does not step onto a hotspot of this kind (0x40DD32, 0x40E57C).
#[must_use]
pub fn hero_stays_out_of(kind: u32) -> bool {
    CHARACTER_KINDS.contains(&kind) || hotspot_kind::GIVES_ITEM.contains(&kind)
}

/// At the end of a zone change with frames (0x402AF0).
pub(crate) fn solve_on_arrival(map: &mut WorldMap) {
    if map.yoda.is_some() && map.current_cell().kind == Some(FAR_END_KIND) {
        map.current_cell_mut().solved = true;
    }
}

impl World {
    /// A step onto a hotspot that the hero stays out of: the hero turns to an item and
    /// finds it.
    pub(crate) fn reach_for_item(
        &mut self,
        game: &GameData,
        kind: u32,
        heading: Heading,
        target: Position,
    ) -> Step {
        if CHARACTER_KINDS.contains(&kind) {
            return Step::Blocked;
        }
        self.hero.pose.heading = heading;
        match self.find_item(game, target) {
            Some(item) => Step::FoundItem { item, at: target },
            None => Step::Blocked,
        }
    }

    /// Takes the hero through the ship hotspot under it. Returns true when the hero went
    /// into another zone.
    pub(crate) fn fly(&mut self, game: &GameData) -> bool {
        let hero = self.hero.position;
        let ship = self
            .zone_state()
            .hotspots
            .iter()
            .rev()
            .find(|hotspot| {
                hotspot.enabled != 0 && SHIP_KINDS.contains(&hotspot.kind) && place(hotspot) == hero
            })
            .copied();
        let Some((ship, zone)) = ship.and_then(|ship| Some((ship, ship.argument?))) else {
            return false;
        };
        let other_end = if ship.kind == SHIP_ON_PLANET {
            SHIP_ON_DAGOBAH
        } else {
            SHIP_ON_PLANET
        };
        let Some(arrival) = self
            .zone_hotspots(game, zone, |hotspots| {
                hotspots
                    .iter()
                    .find(|hotspot| hotspot.kind == other_end)
                    .map(place)
            })
            .flatten()
        else {
            return false;
        };
        if ship.kind == SHIP_ON_PLANET {
            self.draw_items_before_set_up(game, zone);
        }
        if !self.enter(game, zone, Some(arrival)) {
            return false;
        }
        if let Some(map) = &mut self.map {
            map.change_map();
        }
        true
    }
}

fn place(hotspot: &Hotspot) -> Position {
    Position {
        x: usize::from(hotspot.x),
        y: usize::from(hotspot.y),
    }
}
