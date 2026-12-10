//! The zones next to the current zone, for a front end that shows a ring of tiles around
//! the play area.

use da_formats::GameData;
use da_formats::zone::Zone;

use super::{ROOM_KIND, World, ZoneState};
use crate::generator;

/// The zone on each side of the current zone where a walk over the edge goes, as
/// [`World::side_zones`] finds them. `None` on a side where the hero cannot go over the
/// edge.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SideZones {
    pub up: Option<Zone>,
    pub down: Option<Zone>,
    pub left: Option<Zone>,
    pub right: Option<Zone>,
}

impl World {
    /// The zones of the next world cells, with their current tiles: the zones where a walk
    /// over the edge of the current zone goes (see `cross_edge`). A side has no zone when
    /// the current zone is a room, the world has no map, or the next world cell is out of
    /// the map or has no zone. The zone of a world cell that the hero did not visit shows
    /// the tile changes of the generated world.
    ///
    /// A walk over the edge keeps the other coordinate of the hero cell. So the zone on the
    /// right starts at the top row of the current zone, and the zone above starts at its
    /// left column.
    #[must_use]
    pub fn side_zones(&self, game: &GameData) -> SideZones {
        let Some(map) = &self.map else {
            return SideZones::default();
        };
        if self.current_zone().kind == ROOM_KIND {
            return SideZones::default();
        }
        let generator::Point { x, y } = map.current;
        let zone_at = |x: Option<usize>, y: Option<usize>| -> Option<Zone> {
            let (x, y) = x
                .zip(y)
                .filter(|&(x, y)| x < generator::SIDE && y < generator::SIDE)?;
            let number = map.cells[generator::Point { x, y }.index()].zone?;
            match self.zones.get(&number) {
                Some(state) => Some(state.zone.clone()),
                None => ZoneState::new(game, number, &self.zone_changes).map(|state| state.zone),
            }
        };
        SideZones {
            up: zone_at(Some(x), y.checked_sub(1)),
            down: zone_at(Some(x), y.checked_add(1)),
            left: zone_at(x.checked_sub(1), Some(y)),
            right: zone_at(x.checked_add(1), Some(y)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldMap;
    use crate::test_game::{ROCK, game};

    fn map(zones: &[(generator::Point, u16)]) -> WorldMap {
        let mut map = WorldMap {
            seed: 0,
            cells: [generator::Cell::default(); generator::CELLS],
            current: generator::Point { x: 1, y: 1 },
            goal: 0,
            goal_item: None,
            gate_puzzles: Vec::new(),
            score_weight: 0,
        };
        for &(cell, zone) in zones {
            map.cells[cell.index()].zone = Some(zone);
        }
        map
    }

    #[test]
    fn the_side_zones_are_the_zones_of_the_next_world_cells() {
        let mut game = game();
        let mut world = World::new(&game, 0).unwrap();
        assert_eq!(world.side_zones(&game), SideZones::default(), "no map");
        let point = |x, y| generator::Point { x, y };
        world.map = Some(map(&[
            (point(2, 1), 1),
            (point(1, 0), 0),
            (point(1, 2), 99),
        ]));
        let sides = world.side_zones(&game);
        assert_eq!(sides.right, Some(game.zones[1].clone()));
        assert_eq!(sides.up.as_ref(), Some(world.current_zone()));
        assert_eq!(sides.down, None, "a zone that the game does not have");
        assert_eq!(sides.left, None);

        world.zone_state_mut().zone.cells[0][1] = Some(ROCK);
        let up = world.side_zones(&game).up.unwrap();
        assert_eq!(up.cells[0][1], Some(ROCK), "the tiles of now");

        game.zones[0].kind = ROOM_KIND;
        let room = World {
            map: world.map.clone(),
            ..World::new(&game, 0).unwrap()
        };
        assert_eq!(room.side_zones(&game), SideZones::default(), "a room");
    }
}
