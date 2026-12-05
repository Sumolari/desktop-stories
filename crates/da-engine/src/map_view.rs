//! The world map that the locator shows in the play area (`seg3:0xBC0E`).
//!
//! The play area gets the color [`BACKGROUND`]. Each world cell with an icon gets the
//! top left [`ICON_SIZE`] × [`ICON_SIZE`] pixels of its icon tile, opaque, at
//! ([`MARGIN`] + [`ICON_SIZE`] × x, [`MARGIN`] + [`ICON_SIZE`] × y). When the blink is on,
//! the current cell also gets all of [`MARKER`] at the same place, with color 0
//! transparent. The timer draws the map again every [`BLINK_TICKS`] ticks, with the blink
//! changed.

use da_formats::GameData;
use da_formats::zone_extras::Hotspot;

use crate::controls::Point;
use crate::generator::{self, Cell};
use crate::world::World;

/// The item that opens the map: the original compares the first item with this tile.
pub const LOCATOR: u16 = 443;
/// The palette index of the play area behind the icons.
pub const BACKGROUND: u8 = 0x4C;
/// The pixels from the top left of the play area to the first icon.
pub const MARGIN: usize = 4;
/// The width and height of the part of an icon tile that the map shows.
pub const ICON_SIZE: usize = 28;
/// The tile on the current cell when the blink is on.
pub const MARKER: u16 = 639;
/// The ticks of the map between two changes of the blink (`seg4:0x278E`).
pub const BLINK_TICKS: u8 = 3;

/// The icon tiles by icon number (game `+0x340`, set by `seg3:0x42D7`).
const ICONS: [u16; 20] = [
    377, 375, 363, 364, 365, 366, 367, 371, 373, 369, 368, 372, 374, 370, 376, MARKER, 408, 1138,
    1131, 1139,
];
/// The icon of a cell that the hero has not visited.
const UNVISITED: usize = 17;
/// A hotspot kind that `seg3:0x4048` looks for in kind 1 zones without a given item. The
/// same code gives another icon while the map is open from the walk code (view
/// `+0x64`); guess: a teleporter.
const HOTSPOT_KIND_13: u32 = 13;

/// The icon tile of each world cell, row by row; `None` for no icon.
#[must_use]
pub fn icons(game: &GameData, world: &World) -> Vec<Option<u16>> {
    let Some(map) = &world.map else {
        return vec![None; generator::CELLS];
    };
    map.cells
        .iter()
        .map(|cell| icon(game, world, cell).map(|icon| ICONS[icon]))
        .collect()
}

/// The icon number of a cell (`seg3:0x4048`), from the zone kind that the generator
/// asked for. The original also shows the icons of the cells that are not visited when
/// game `+0xC3E` is set (by `seg5:0x1170`); the engine does not have that flag.
fn icon(game: &GameData, world: &World, cell: &Cell) -> Option<usize> {
    let zone = cell.zone?;
    let kind = cell.kind?;
    let solved_or = |solved: usize, not_solved: usize| {
        if cell.solved { solved } else { not_solved }
    };
    let finished_or = |finished: usize, not_finished: usize| {
        if cell.finished {
            finished
        } else {
            not_finished
        }
    };
    Some(match kind {
        11 => 1,
        1..=7 | 10 | 15..=17 if !cell.visited => UNVISITED,
        1 if cell.given_item.is_some() => finished_or(3, 2),
        1 if has_kind_13_hotspot(game, world, zone) => 19,
        1 | 12 => 0,
        2 => solved_or(10, 6),
        3 => solved_or(11, 7),
        4 => solved_or(13, 9),
        5 => solved_or(12, 8),
        6 | 7 => solved_or(5, 4),
        10 => finished_or(14, 16),
        15 | 16 if cell.gate.is_none() => 0,
        15 | 16 => {
            if cell.solved && cell.finished {
                3
            } else {
                2
            }
        }
        17 if cell.given_item.is_none() => 0,
        17 => finished_or(3, 2),
        _ => return None,
    })
}

/// The zone has a hotspot of kind 13 with the enabled word 1.
fn has_kind_13_hotspot(game: &GameData, world: &World, zone: u16) -> bool {
    world
        .zone_hotspots(game, zone, |hotspots: &[Hotspot]| {
            hotspots
                .iter()
                .any(|hotspot| hotspot.kind == HOTSPOT_KIND_13 && hotspot.enabled == 1)
        })
        .unwrap_or(false)
}

/// The world cell of a click at `at` (`seg4:0x518E`): the original computes it from the
/// window point, and the play area starts at 12 pixels in the window. `None` out of the
/// map.
#[must_use]
pub fn cell_at(at: Point) -> Option<generator::Point> {
    const WINDOW_OFFSET: i32 = 12;
    let step = i32::try_from(ICON_SIZE).unwrap_or(i32::MAX);
    let cell = |pixel: i32| {
        usize::try_from((pixel + 2 * WINDOW_OFFSET) / step - 1)
            .ok()
            .filter(|&cell| cell < generator::SIDE)
    };
    Some(generator::Point {
        x: cell(at.x)?,
        y: cell(at.y)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Command;
    use crate::controls::{MouseAction, MouseEvent};
    use crate::input::Buttons;
    use crate::state::{GameState, ready};
    use crate::test_game::game;
    use crate::world::WorldMap;

    const VISITED_KIND_2: usize = 1;
    const UNVISITED_KIND_2: usize = 2;

    fn cell(kind: u16, visited: bool) -> Cell {
        Cell {
            zone: Some(0),
            kind: Some(kind),
            visited,
            ..Cell::default()
        }
    }

    /// A ready state in a world map with the cells `(index, cell)`, and the locator first.
    fn with_map(cells: &[(usize, Cell)]) -> GameState {
        let mut state = ready(&game(), 0, 0);
        let mut map = WorldMap {
            seed: 0,
            cells: [Cell::default(); generator::CELLS],
            current: generator::Point { x: 0, y: 0 },
            goal: 0,
            goal_item: None,
        };
        for &(index, cell) in cells {
            map.cells[index] = cell;
        }
        state.world.map = Some(map);
        state.world.inventory = vec![LOCATOR];
        state
    }

    fn apply(state: &GameState, command: Command) -> GameState {
        state.apply(&game(), command).state
    }

    fn click(x: i32, y: i32) -> Command {
        Command::Mouse(MouseEvent {
            action: MouseAction::LeftDown,
            at: Point { x, y },
        })
    }

    /// The center of the icon of a world cell.
    fn center(cell: usize) -> i32 {
        i32::try_from(MARGIN + ICON_SIZE * cell + ICON_SIZE / 2).unwrap()
    }

    #[test]
    fn a_click_finds_the_cell_of_the_icon_under_it() {
        let at = |x, y| cell_at(Point { x, y });
        assert_eq!(at(4, 4), Some(generator::Point { x: 0, y: 0 }));
        assert_eq!(at(31, 31), Some(generator::Point { x: 0, y: 0 }));
        assert_eq!(at(32, 60), Some(generator::Point { x: 1, y: 2 }));
        assert_eq!(at(283, 283), Some(generator::Point { x: 9, y: 9 }));
        assert_eq!(at(3, 10), None);
        assert_eq!(at(284, 10), None);
    }

    #[test]
    fn the_icon_comes_from_the_kind_and_the_fields_of_the_cell() {
        let mut solved = cell(2, true);
        solved.solved = true;
        let mut finished_kind_1 = cell(1, true);
        finished_kind_1.given_item = Some(7);
        finished_kind_1.finished = true;
        let state = with_map(&[
            (0, cell(2, true)),
            (1, solved),
            (2, cell(2, false)),
            (3, cell(11, false)),
            (4, cell(8, true)),
            (5, finished_kind_1),
            (
                6,
                Cell {
                    zone: None,
                    ..cell(2, true)
                },
            ),
        ]);
        let icons = icons(&game(), &state.world);
        assert_eq!(
            icons[..7],
            [
                Some(367),
                Some(368),
                Some(1138),
                Some(375),
                None,
                Some(364),
                None
            ]
        );
    }

    #[test]
    fn m_opens_the_map_only_with_the_locator_first_and_closes_it() {
        let state = with_map(&[]);
        let open = apply(&state, Command::Press(Buttons::MAP));
        assert!(open.controls.map_open);
        let closed = apply(
            &apply(&open, Command::Release(Buttons::MAP)),
            Command::Press(Buttons::MAP),
        );
        assert!(!closed.controls.map_open);
        let mut other_first = state.clone();
        other_first.world.inventory.insert(0, 7);
        assert!(
            !apply(&other_first, Command::Press(Buttons::MAP))
                .controls
                .map_open
        );
    }

    #[test]
    fn the_map_stops_the_game_and_blinks_every_third_tick() {
        let pressed = apply(&with_map(&[]), Command::Press(Buttons::MAP));
        let open = apply(&pressed, Command::Release(Buttons::MAP));
        let mut state = open.clone();
        let mut blinks = Vec::new();
        for _ in 0..6 {
            state = state.step(&game(), Buttons::NONE).state;
            blinks.push(state.controls.map_blink);
        }
        assert_eq!(blinks, [false, false, true, true, true, false]);
        assert_eq!(state.palette_step, open.palette_step);
        assert_eq!(state.world, open.world);
    }

    #[test]
    fn a_click_closes_the_map_out_of_it_or_on_a_cell_without_a_text() {
        let state = apply(
            &with_map(&[
                (VISITED_KIND_2, cell(2, true)),
                (UNVISITED_KIND_2, cell(2, false)),
            ]),
            Command::Press(Buttons::MAP),
        );
        let row = center(0);
        assert!(
            apply(&state, click(center(VISITED_KIND_2), row))
                .controls
                .map_open
        );
        assert!(
            !apply(&state, click(center(UNVISITED_KIND_2), row))
                .controls
                .map_open
        );
        assert!(!apply(&state, click(1, 1)).controls.map_open);
    }
}
