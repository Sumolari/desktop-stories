//! A world for tests of the end of a game; the original game does not make it. It has two
//! cells: the start cell, and the goal cell of a generated world just right of it. The
//! goal cell is the only gate, so Marcus gives the item that it needs, and its puzzle is
//! the only one before the goal.

use da_formats::{GameData, GameKind};

use super::{Cell, GeneratedWorld, Options, Point, SIDE, ZoneMemory, generate};
use crate::world::OBJECT_LAYER;

/// The generated worlds that [`debug_world`] tries before it stops.
const TRIES: usize = 200;

/// The debug world from the first generated world, from seed `first` on, whose goal zone
/// the hero can walk into from the right edge of the start zone. Returns `None` when no
/// try gives one, and in Yoda Stories. The generator changes `zones` at each try, as for a
/// new world.
#[must_use]
pub fn debug_world(
    data: &GameData,
    zones: &mut ZoneMemory,
    options: &Options,
    first: i32,
) -> Option<GeneratedWorld> {
    if data.kind == GameKind::Yoda {
        return None;
    }
    let mut seed = first;
    for _ in 0..TRIES {
        let world = generate(data, zones, options, seed..)?;
        seed = world.seed.wrapping_add(1);
        if let Some(debug) = goal_right_of_start(data, &world) {
            return Some(debug);
        }
    }
    None
}

fn goal_right_of_start(data: &GameData, world: &GeneratedWorld) -> Option<GeneratedWorld> {
    let goal_item = world.goal_item?;
    let goal_cell = *world
        .cells
        .iter()
        .find(|cell| cell.gate.is_some() && cell.given_item == Some(goal_item))?;
    let puzzle = *world.gate_puzzles.get(goal_cell.gate?)?;
    let start = world.center;
    let right = Point {
        x: start.x + 1,
        y: start.y,
    };
    if right.x >= SIDE {
        return None;
    }
    let start_cell = world.cells[start.index()];
    let start_zone = data.zones.get(usize::from(start_cell.zone?))?;
    let goal_zone = data.zones.get(usize::from(goal_cell.zone?))?;
    let free = |zone: &da_formats::zone::Zone, x: usize, y: usize| {
        zone.cells
            .get(y * zone.width + x)
            .is_some_and(|cell| cell[OBJECT_LAYER].is_none())
    };
    let can_cross = (0..start_zone.height.min(goal_zone.height))
        .any(|y| free(start_zone, start_zone.width - 1, y) && free(goal_zone, 0, y));
    if !can_cross {
        return None;
    }
    let mut cells = [Cell::default(); super::CELLS];
    let mut plan = [0; super::CELLS];
    cells[start.index()] = start_cell;
    plan[start.index()] = world.plan[start.index()];
    cells[right.index()] = Cell {
        gate: Some(0),
        ..goal_cell
    };
    let gate_puzzles = vec![puzzle, Some(world.goal)];
    Some(GeneratedWorld {
        cells,
        plan,
        score_weight: u16::try_from(gate_puzzles.len()).unwrap_or(u16::MAX),
        gate_puzzles,
        ..world.clone()
    })
}
