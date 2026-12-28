//! The world map as data, for a front end that draws its own map. Each part comes from
//! the rules of the original locator in [`map_view`]: the icon of each cell, and the text
//! that a click on the cell shows.

use da_formats::GameData;

use crate::generator::{self, Cell};
use crate::map_view::{self, MapClick};
use crate::state::GameState;
use crate::talk;
use crate::world::{Direction, World};

/// The world map of a generated world.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MapOverview {
    /// [`generator::CELLS`] cells, row by row from the top left.
    pub cells: Vec<MapCell>,
    /// The cell of the current zone, where the locator blinks the hero marker.
    pub hero: generator::Point,
    /// The locator is the first item. The original opens the map only then.
    pub has_map: bool,
}

/// One cell of the world map.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MapCell {
    /// The zone of the cell; `None` for a cell without a zone.
    pub zone: Option<u16>,
    /// The zone kind that the generator asked for.
    pub kind: Option<u16>,
    /// The hero came into the zone of the cell, or the hero is in the cell now (see
    /// [`overview`]).
    pub visited: bool,
    /// The mark of the locator icon of the cell, with the visit of [`Self::visited`];
    /// `None` for no icon.
    pub mark: Option<CellMark>,
    /// The tile that the locator shows now (see [`map_view::icons`]).
    pub locator_tile: Option<u16>,
    /// The text that a click on the cell shows on the locator. It can be empty. `None`
    /// when the click shows no text: a cell that is not visited, or a cell kind without
    /// a text.
    pub text: Option<String>,
    /// For kind 16: the item that the text names, while the cell is not solved.
    pub needed_item: Option<u16>,
    /// The character tiles that talk to the hero in the zone. The list does not depend
    /// on a visit.
    pub people: Vec<u16>,
}

/// The meaning of a locator icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CellMark {
    /// An icon without a mark.
    Plain,
    /// The start cell (kind 11).
    Town,
    /// A cell that has an item to find or a puzzle (kinds 1, 15, 16 and 17).
    Puzzle { solved: bool },
    /// The end of a tunnel (kinds 6 and 7).
    Passage { open: bool },
    /// The start of a line of the plan (kinds 2 to 5). `direction` is the direction in
    /// which the line continues: kind 2 up, 3 down, 4 right, 5 left.
    Edge { direction: Direction, open: bool },
    /// The goal (kind 10).
    Goal { done: bool },
    /// A cell that the hero did not visit.
    Unvisited,
    /// A kind 1 cell with an enabled teleporter.
    Teleporter,
    /// A kind 1 cell with an enabled teleporter, while a teleporter opened the map.
    TeleportTarget,
}

impl CellMark {
    /// The mark of the icon number of [`map_view::icon`].
    fn of_icon(icon: usize) -> Option<Self> {
        let edge = |direction, open| Self::Edge { direction, open };
        Some(match icon {
            0 => Self::Plain,
            1 => Self::Town,
            2 => Self::Puzzle { solved: false },
            3 => Self::Puzzle { solved: true },
            4 => Self::Passage { open: false },
            5 => Self::Passage { open: true },
            6 => edge(Direction::Up, false),
            7 => edge(Direction::Down, false),
            8 => edge(Direction::Left, false),
            9 => edge(Direction::Right, false),
            10 => edge(Direction::Up, true),
            11 => edge(Direction::Down, true),
            12 => edge(Direction::Left, true),
            13 => edge(Direction::Right, true),
            14 => Self::Goal { done: true },
            16 => Self::Goal { done: false },
            17 => Self::Unvisited,
            18 => Self::TeleportTarget,
            19 => Self::Teleporter,
            _ => return None,
        })
    }
}

/// The world map of `state`; `None` for a game that started in a zone.
///
/// The cell of the hero is visited on this map, also at the game start, when the game
/// data does not yet have the visit of the start cell. Only this map has this rule: the
/// game state does not change, and [`MapCell::locator_tile`] stays the tile of the
/// original locator.
///
/// With `reveal` (a debug tool), each cell with a zone is visited on this map, with the
/// same rule.
#[must_use]
pub fn overview(game: &GameData, state: &GameState, reveal: bool) -> Option<MapOverview> {
    let world = &state.world;
    let map = world.map.as_ref()?;
    let teleport = state.controls.map_teleport;
    let tiles = map_view::icons(game, world, teleport);
    let hero = map.current.index();
    let cells = map
        .cells
        .iter()
        .zip(tiles)
        .enumerate()
        .map(|(index, (&cell, locator_tile))| {
            let cell = Cell {
                visited: cell.visited || index == hero || (reveal && cell.zone.is_some()),
                ..cell
            };
            MapCell {
                zone: cell.zone,
                kind: cell.kind,
                visited: cell.visited,
                mark: map_view::icon(game, world, &cell, teleport).and_then(CellMark::of_icon),
                locator_tile,
                text: text(game, world, index, &cell),
                needed_item: needed_item(&cell),
                people: talk::speakers(game, &cell),
            }
        })
        .collect();
    Some(MapOverview {
        cells,
        hero: map.current,
        has_map: map_view::has_map(game, world),
    })
}

/// The text of a click on the icon of the cell `index`, which has the data `cell`. The
/// click is not a teleport, so a kind 1 cell shows no text.
fn text(game: &GameData, world: &World, index: usize, cell: &Cell) -> Option<String> {
    let point = generator::Point {
        x: index % generator::SIDE,
        y: index / generator::SIDE,
    };
    if !cell.visited {
        return None;
    }
    match map_view::visited_cell_click(game, world, point, cell, false) {
        MapClick::Text { text, .. } => Some(text),
        MapClick::Close | MapClick::Teleport { .. } | MapClick::Nothing => None,
    }
}

/// The item that the text of a kind 16 cell names: the cell is visited and not solved.
fn needed_item(cell: &Cell) -> Option<u16> {
    cell.needed_item
        .filter(|_| cell.kind == Some(16) && cell.visited && !cell.solved)
}

#[cfg(test)]
mod tests {
    use da_formats::GameKind;

    use super::*;
    use crate::Rules;
    use crate::state::ready;
    use crate::test_game::game;
    use crate::world::WorldMap;

    const LUCASIO: &str = "Lucasio";
    const NEEDS: &str = "necesita ";
    const ITEM_NAME: &str = "Máscara";
    const ITEM: u16 = 441;
    const GATE_CHARACTER: u16 = 790;

    fn cell(kind: u16, visited: bool) -> Cell {
        Cell {
            zone: Some(0),
            kind: Some(kind),
            visited,
            ..Cell::default()
        }
    }

    fn game_with_texts() -> GameData {
        let mut game = game();
        game.strings.insert(0xE013, LUCASIO.to_owned());
        game.strings.insert(0xE00E, NEEDS.to_owned());
        game.tile_names.insert(ITEM, ITEM_NAME.to_owned());
        game
    }

    fn state_with(game: &GameData, cells: &[(usize, Cell)]) -> GameState {
        let mut state = ready(game, 0, 0);
        let mut map = WorldMap {
            seed: 0,
            cells: [Cell::default(); generator::CELLS],
            current: generator::Point { x: 3, y: 4 },
            goal: 0,
            goal_item: None,
            gate_puzzles: Vec::new(),
            score_weight: 0,
            yoda: None,
        };
        for &(index, cell) in cells {
            map.cells[index] = cell;
        }
        state.world.map = Some(map);
        state
    }

    #[test]
    fn a_game_without_a_world_map_has_no_overview() {
        let game = game();
        let mut state = ready(&game, 0, 0);
        state.world.map = None;
        assert_eq!(overview(&game, &state, false), None);
    }

    #[test]
    fn the_marks_are_the_icons_of_the_locator() {
        let game = game();
        let solved = |kind| Cell {
            solved: true,
            finished: true,
            ..cell(kind, true)
        };
        let state = state_with(
            &game,
            &[
                (0, cell(11, false)),
                (1, cell(2, false)),
                (2, cell(2, true)),
                (3, solved(5)),
                (4, cell(6, true)),
                (5, solved(10)),
                (6, cell(1, true)),
            ],
        );
        let map = overview(&game, &state, false).unwrap();
        let marks: Vec<_> = map.cells[..8].iter().map(|cell| cell.mark).collect();
        assert_eq!(
            marks,
            [
                Some(CellMark::Town),
                Some(CellMark::Unvisited),
                Some(CellMark::Edge {
                    direction: Direction::Up,
                    open: false
                }),
                Some(CellMark::Edge {
                    direction: Direction::Left,
                    open: true
                }),
                Some(CellMark::Passage { open: false }),
                Some(CellMark::Goal { done: true }),
                Some(CellMark::Plain),
                None,
            ]
        );
        let tiles = map_view::icons(&game, &state.world, false);
        assert!(
            map.cells
                .iter()
                .zip(tiles)
                .all(|(cell, tile)| cell.locator_tile == tile)
        );
        assert_eq!(map.cells.len(), generator::CELLS);
        assert_eq!(map.hero, generator::Point { x: 3, y: 4 });
    }

    #[test]
    fn the_texts_are_the_texts_of_a_click_on_the_locator() {
        let game = game_with_texts();
        let needs_mask = Cell {
            needed_item: Some(ITEM),
            ..cell(16, true)
        };
        let state = state_with(
            &game,
            &[
                (0, cell(11, true)),
                (1, cell(11, false)),
                (2, needs_mask),
                (3, cell(1, true)),
            ],
        );
        let map = overview(&game, &state, false).unwrap();
        assert_eq!(map.cells[0].text.as_deref(), Some(LUCASIO));
        assert_eq!(map.cells[1].text, None);
        assert_eq!(
            map.cells[2].text.as_deref(),
            Some(format!("{NEEDS}{ITEM_NAME}...").as_str())
        );
        assert_eq!(map.cells[2].needed_item, Some(ITEM));
        assert_eq!(map.cells[3].text, None);
    }

    #[test]
    fn the_people_are_marcus_in_the_start_cell_and_the_gate_characters() {
        let game = game();
        let gate_cell = Cell {
            gate: Some(0),
            hotspot_item: Some(GATE_CHARACTER),
            ..cell(15, false)
        };
        let state = state_with(
            &game,
            &[(0, cell(11, true)), (1, gate_cell), (2, cell(1, true))],
        );
        let map = overview(&game, &state, false).unwrap();
        let people: Vec<_> = map.cells[..3]
            .iter()
            .map(|cell| cell.people.clone())
            .collect();
        assert_eq!(people, [vec![791], vec![GATE_CHARACTER], vec![]]);
    }

    #[test]
    fn the_map_is_there_only_with_the_locator_first() {
        let game = game();
        let mut state = state_with(&game, &[]);
        state.world.inventory = vec![1, Rules::of(GameKind::Indy).locator];
        assert!(!overview(&game, &state, false).unwrap().has_map);
        state.world.inventory = vec![Rules::of(GameKind::Indy).locator, 1];
        assert!(overview(&game, &state, false).unwrap().has_map);
    }

    #[test]
    fn a_revealed_map_shows_each_cell_with_a_zone_as_visited() {
        let game = game_with_texts();
        let empty = Cell {
            zone: None,
            ..cell(2, false)
        };
        let state = state_with(
            &game,
            &[(0, cell(11, false)), (1, cell(2, false)), (2, empty)],
        );
        let map = overview(&game, &state, true).unwrap();
        assert!(map.cells[0].visited && map.cells[1].visited);
        assert!(!map.cells[2].visited);
        assert_eq!(map.cells[0].text.as_deref(), Some(LUCASIO));
        assert_eq!(
            map.cells[1].mark,
            Some(CellMark::Edge {
                direction: Direction::Up,
                open: false
            })
        );
        let tiles = map_view::icons(&game, &state.world, false);
        assert_eq!(
            map.cells[1].locator_tile, tiles[1],
            "the locator does not change"
        );
        let cells = &state.world.map.as_ref().unwrap().cells;
        assert!(!cells[1].visited, "the game state does not change");
    }

    /// At the game start the game data does not have the visit of the start cell.
    #[test]
    fn the_cell_of_the_hero_is_visited_on_the_map_also_at_the_game_start() {
        let game = game_with_texts();
        let hero = generator::Point { x: 3, y: 4 }.index();
        let state = state_with(&game, &[(hero, cell(11, false)), (0, cell(2, false))]);
        let map = overview(&game, &state, false).unwrap();
        let cell_of_hero = &map.cells[hero];
        assert!(cell_of_hero.visited);
        assert_eq!(cell_of_hero.mark, Some(CellMark::Town));
        assert_eq!(cell_of_hero.text.as_deref(), Some(LUCASIO));
        assert!(!map.cells[0].visited);
        assert_eq!(map.cells[0].mark, Some(CellMark::Unvisited));
        let cells = &state.world.map.as_ref().unwrap().cells;
        assert!(!cells[hero].visited, "the game state does not change");

        let state = state_with(&game, &[(hero, cell(2, false))]);
        let map = overview(&game, &state, false).unwrap();
        assert_eq!(
            map.cells[hero].mark,
            Some(CellMark::Edge {
                direction: Direction::Up,
                open: false
            })
        );
    }
}
