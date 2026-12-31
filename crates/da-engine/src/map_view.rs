//! The world map that the locator shows in the play area (`seg3:0xBC0E`).
//!
//! The play area gets the color [`Rules::map_background`]. Each world cell with an icon gets the
//! top left [`ICON_SIZE`] × [`ICON_SIZE`] pixels of its icon tile, opaque, at
//! ([`MARGIN`] + [`ICON_SIZE`] × x, [`MARGIN`] + [`ICON_SIZE`] × y). When the blink is on,
//! the current cell also gets all of [`Rules::map_marker`] at the same place, with color 0
//! transparent. The timer draws the map again every [`BLINK_TICKS`] ticks, with the blink
//! changed.

use da_formats::tile::flags;
use da_formats::zone_extras::{Hotspot, hotspot_kind};
use da_formats::{GameData, GameKind};

use crate::controls::Point;
use crate::generator::{self, Cell};
use crate::rules::Rules;
use crate::world::{Position, World};
use crate::yoda;

/// The pixels from the top left of the play area to the first icon.
pub const MARGIN: usize = 4;
/// The width and height of the part of an icon tile that the map shows.
pub const ICON_SIZE: usize = 28;

/// The ticks of the map between two changes of the blink (`seg4:0x278E`).
pub const BLINK_TICKS: u8 = 3;

/// The icon of a cell that the hero has not visited.
const UNVISITED: usize = 17;
/// The icon of a kind 1 cell with a teleporter, and the icon while a teleporter opened the
/// map.
const TELEPORTER_ICON: usize = 19;
const TELEPORT_TARGET_ICON: usize = 18;

/// The icon tile of each world cell, row by row; `None` for no icon. In Yoda Stories, a cell
/// with no icon shows [`Rules::map_cell`].
#[must_use]
pub fn icons(game: &GameData, world: &World, teleport: bool) -> Vec<Option<u16>> {
    let Some(map) = &world.map else {
        return vec![None; generator::CELLS];
    };
    let rules = Rules::of(game.kind);
    map.cells
        .iter()
        .map(|cell| {
            icon(game, world, cell, teleport)
                .map(|icon| rules.map_icons[icon])
                .or(rules.map_cell)
        })
        .collect()
}

/// The first item is the locator: the map key and the teleporters need it.
#[must_use]
pub fn has_map(game: &GameData, world: &World) -> bool {
    world.inventory.first() == Some(&Rules::of(game.kind).locator)
}

/// The icon number of a cell (`seg3:0x4048`), from the zone kind that the generator
/// asked for. The original also shows the icons of the cells that are not visited when
/// game `+0xC3E` is set (by `seg5:0x1170`); the engine does not have that flag.
pub(crate) fn icon(game: &GameData, world: &World, cell: &Cell, teleport: bool) -> Option<usize> {
    let zone = cell.zone?;
    if game.kind == GameKind::Yoda && yoda::is_dagobah(zone) {
        return Some(if cell.visited { 0 } else { UNVISITED });
    }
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
        1 if teleporter(game, world, zone).is_some() => {
            if teleport {
                TELEPORT_TARGET_ICON
            } else {
                TELEPORTER_ICON
            }
        }
        1 | 12 => 0,
        2 => solved_or(10, 6),
        3 => solved_or(11, 7),
        4 => solved_or(13, 9),
        5 => solved_or(12, 8),
        6 | 7 => solved_or(5, 4),
        10 if game.kind == GameKind::Yoda && !cell.second_finished => 16,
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

/// The cell of the first teleporter of `zone` with the enabled word 1.
pub(crate) fn teleporter(game: &GameData, world: &World, zone: u16) -> Option<Position> {
    world
        .zone_hotspots(game, zone, |hotspots: &[Hotspot]| {
            hotspots
                .iter()
                .find(|hotspot| hotspot.kind == hotspot_kind::TELEPORTER && hotspot.enabled == 1)
                .map(|hotspot| Position {
                    x: usize::from(hotspot.x),
                    y: usize::from(hotspot.y),
                })
        })
        .flatten()
}

/// What a click on the map does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapClick {
    /// The map closes.
    Close,
    /// The map closes, and the hero goes to `position` in `zone`, which becomes the
    /// current cell `cell`.
    Teleport {
        zone: u16,
        position: Position,
        cell: generator::Point,
    },
    /// A text shows in a bubble, which can be empty, and the map stays. The bubble points
    /// at `anchor` (see [`text_anchor`]).
    Text { text: String, anchor: Point },
    /// Nothing happens, and the map stays.
    Nothing,
}

/// String numbers of the texts in the string table of the program.
mod text {
    pub const SOLVED: u16 = 0xE00D;
    pub const NEEDS: u16 = 0xE00E;
    pub const FINDS: u16 = 0xE00F;
    pub const A_MAP: u16 = 0xE010;
    pub const SOMETHING_USEFUL: u16 = 0xE011;
    pub const A_WEAPON: u16 = 0xE012;
    pub const LUCASIO: u16 = 0xE013;
    pub const YOU_WON: u16 = 0xE014;
    pub const UNKNOWN: u16 = 0xE015;
    pub const A_TOOL: u16 = 0xE016;
    pub const A_PART: u16 = 0xE017;
    pub const A_VALUABLE: u16 = 0xE018;
    pub const A_KEY: u16 = 0xE019;
    pub const OPEN: u16 = 0xE01A;
}

/// Item classes in the tile flags of item tiles, named after the texts of the map.
mod item_class {
    pub const KEY: u32 = 0x1_0000;
    pub const TOOL: u32 = 0x2_0000;
    pub const PART: u32 = 0x4_0000;
    pub const VALUABLE: u32 = 0x8_0000;
}

/// A click at `at` on the map (`seg4:0x518E`): the map closes out of the map, for a cell
/// that is not visited, and for the kinds without a text. Kind 1 closes it too, unless a
/// teleporter opened the map (`teleport`), the locator is still the first item, and the
/// zone has an enabled teleporter.
#[must_use]
pub fn click(game: &GameData, world: &World, at: Point, teleport: bool) -> MapClick {
    let Some((point, cell)) = cell_at(game.kind, at)
        .zip(world.map.as_ref())
        .map(|(point, map)| (point, map.cells[point.index()]))
        .filter(|(_, cell)| cell.visited)
    else {
        return MapClick::Close;
    };
    visited_cell_click(game, world, point, &cell, teleport)
}

/// The part of [`click`] after the test of the visit: a click on the world cell `point`,
/// which has the data `cell`.
pub(crate) fn visited_cell_click(
    game: &GameData,
    world: &World,
    point: generator::Point,
    cell: &Cell,
    teleport: bool,
) -> MapClick {
    if cell.kind == Some(1) {
        let target = cell
            .zone
            .filter(|_| teleport && has_map(game, world))
            .and_then(|zone| Some((zone, teleporter(game, world, zone)?)));
        return target.map_or(MapClick::Close, |(zone, position)| MapClick::Teleport {
            zone,
            position,
            cell: point,
        });
    }
    let string = |number: u16| game.strings.get(&number).cloned().unwrap_or_default();
    let needs = |item: Option<u16>| {
        item.map_or_else(String::new, |item| {
            string(text::NEEDS) + &needed_class(game, item).map_or_else(String::new, string)
        })
    };
    let text = match cell.kind {
        Some(2..=7) if cell.solved => string(text::OPEN),
        Some(15) if cell.solved && cell.finished => string(text::SOLVED),
        Some(2..=7 | 15) => needs(cell.needed_item),
        Some(10) if cell.finished => string(text::YOU_WON),
        Some(10) => string(text::UNKNOWN),
        Some(11) => string(text::LUCASIO),
        Some(16) => {
            let Some(item) = cell.needed_item else {
                return MapClick::Nothing;
            };
            if cell.solved {
                string(text::SOLVED)
            } else {
                let name = game.tile_names.get(&item).map_or("", String::as_str);
                string(text::NEEDS) + name + "..."
            }
        }
        Some(17) if cell.finished => string(text::SOLVED),
        Some(17) => cell.given_item.map_or_else(String::new, |item| {
            string(text::FINDS) + &found_class(game, item).map_or_else(String::new, string)
        }),
        _ => return MapClick::Close,
    };
    MapClick::Text {
        text,
        anchor: text_anchor(point),
    }
}

/// The play-area pixel where the bubble of a text about the world cell `cell` points
/// (`seg4:0x51A9`): the middle of the icon column, and the bottom of the icon row, but 0
/// for the top row. The original does not add the margin of the map.
fn text_anchor(cell: generator::Point) -> Point {
    let step = i32::try_from(ICON_SIZE).unwrap_or(i32::MAX);
    let number = |cell: usize| i32::try_from(cell).unwrap_or(i32::MAX);
    Point {
        x: number(cell.x) * step + step / 2,
        y: if cell.y == 0 {
            0
        } else {
            (number(cell.y) + 1) * step
        },
    }
}

/// The text for the class of an item that a cell needs (`seg4:0x5515`).
fn needed_class(game: &GameData, item: u16) -> Option<u16> {
    let flags = tile_flags(game, item);
    if flags & item_class::TOOL != 0 {
        Some(text::A_TOOL)
    } else if flags & item_class::PART != 0 {
        Some(text::A_PART)
    } else if flags & item_class::VALUABLE != 0 {
        Some(text::A_VALUABLE)
    } else if flags & item_class::KEY == 0 {
        None
    } else if Rules::of(game.kind).keys_that_are_tools.contains(&item) {
        Some(text::A_TOOL)
    } else {
        Some(text::A_KEY)
    }
}

/// The text for the class of an item that a cell gives (`seg4:0x583A`).
fn found_class(game: &GameData, item: u16) -> Option<u16> {
    let flags = tile_flags(game, item);
    if flags & flags::MAP != 0 {
        Some(text::A_MAP)
    } else if flags & flags::WEAPON != 0 {
        Some(text::A_WEAPON)
    } else if flags & flags::ITEM != 0 {
        Some(text::SOMETHING_USEFUL)
    } else {
        None
    }
}

fn tile_flags(game: &GameData, tile: u16) -> u32 {
    game.tiles
        .get(usize::from(tile))
        .map_or(0, |tile| tile.flags)
}

/// The point in the middle of the world cell `cell` on the map: a click there is a click on
/// that cell (see [`cell_at`]).
#[must_use]
pub fn cell_point(game: GameKind, cell: generator::Point) -> Point {
    let [x, y] = Rules::of(game).map_click_offset;
    let step = i32::try_from(ICON_SIZE).unwrap_or(i32::MAX);
    let pixel = |cell: usize, offset: i32| {
        i32::try_from(cell).unwrap_or(i32::MAX).saturating_add(1) * step - offset + step / 2
    };
    Point {
        x: pixel(cell.x, x),
        y: pixel(cell.y, y),
    }
}

/// A click on the world cell `index` of a map that a teleporter opened would teleport the
/// hero (see [`click`]).
#[must_use]
pub fn can_teleport_to(game: &GameData, world: &World, index: usize) -> bool {
    let Some(cell) = world.map.as_ref().and_then(|map| map.cells.get(index)) else {
        return false;
    };
    let point = generator::Point {
        x: index % generator::SIDE,
        y: index / generator::SIDE,
    };
    cell.visited
        && matches!(
            visited_cell_click(game, world, point, cell, true),
            MapClick::Teleport { .. }
        )
}

/// The world cell of a click at `at` (`seg4:0x518E`), or `None` out of the map.
#[must_use]
pub fn cell_at(game: GameKind, at: Point) -> Option<generator::Point> {
    let step = i32::try_from(ICON_SIZE).unwrap_or(i32::MAX);
    let [x, y] = Rules::of(game).map_click_offset;
    let cell = |pixel: i32, offset: i32| {
        usize::try_from((pixel + offset) / step - 1)
            .ok()
            .filter(|&cell| cell < generator::SIDE)
    };
    Some(generator::Point {
        x: cell(at.x, x)?,
        y: cell(at.y, y)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Command;
    use crate::controls::{MouseAction, MouseEvent};
    use crate::input::Buttons;
    use crate::state::{Event, GameState, ready};
    use crate::test_game::game;
    use crate::world::WorldMap;

    #[test]
    fn the_point_of_each_cell_is_in_that_cell() {
        for y in 0..generator::SIDE {
            for x in 0..generator::SIDE {
                let cell = generator::Point { x, y };
                for game in [GameKind::Indy, GameKind::Yoda] {
                    assert_eq!(cell_at(game, cell_point(game, cell)), Some(cell));
                }
            }
        }
    }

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
        with_map_in(&game(), cells)
    }

    fn with_map_in(game: &GameData, cells: &[(usize, Cell)]) -> GameState {
        let mut state = ready(game, 0, 0);
        let mut map = WorldMap {
            seed: 0,
            cells: [Cell::default(); generator::CELLS],
            current: generator::Point { x: 0, y: 0 },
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
        state.world.inventory = vec![Rules::of(GameKind::Indy).locator];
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
        let at = |x, y| cell_at(GameKind::Indy, Point { x, y });
        assert_eq!(at(4, 4), Some(generator::Point { x: 0, y: 0 }));
        assert_eq!(at(31, 31), Some(generator::Point { x: 0, y: 0 }));
        assert_eq!(at(32, 60), Some(generator::Point { x: 1, y: 2 }));
        assert_eq!(at(283, 283), Some(generator::Point { x: 9, y: 9 }));
        assert_eq!(at(3, 10), None);
        assert_eq!(at(284, 10), None);
    }

    #[test]
    fn the_map_of_yoda_stories_starts_at_another_pixel() {
        let at = |x, y| cell_at(GameKind::Yoda, Point { x, y });
        assert_eq!(at(8, 9), Some(generator::Point { x: 0, y: 0 }));
        assert_eq!(at(7, 9), None);
        assert_eq!(at(8, 8), None);
        assert_eq!(at(144, 176), Some(generator::Point { x: 4, y: 5 }));
        assert_eq!(at(144, 177), Some(generator::Point { x: 4, y: 6 }));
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
        let icons = icons(&game(), &state.world, false);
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

    /// A held M closes the map again only when the system repeats it, after
    /// [`crate::controls::KEY_REPEAT_DELAY`]; then each repeat changes it.
    #[test]
    fn a_held_m_closes_the_map_only_after_the_key_repeat_delay() {
        let mut state = apply(&with_map(&[]), Command::Press(Buttons::MAP));
        let mut held = std::time::Duration::ZERO;
        while held + state.tick_length() < crate::controls::KEY_REPEAT_DELAY {
            state = apply(&state, Command::Tick(Buttons::MAP));
            held += state.tick_length();
            assert!(state.controls.map_open, "closed after {held:?}");
        }
        state = apply(&state, Command::Tick(Buttons::MAP));
        assert!(!state.controls.map_open);
        // Each later repeat, one in each tick, opens or closes the map again.
        state = apply(&state, Command::Tick(Buttons::MAP));
        assert!(state.controls.map_open);
    }

    fn blinks_of_open_map(before: &GameState) -> (GameState, GameState, Vec<bool>) {
        let pressed = apply(before, Command::Press(Buttons::MAP));
        let open = apply(&pressed, Command::Release(Buttons::MAP));
        let mut state = open.clone();
        let mut blinks = Vec::new();
        for _ in 0..6 {
            state = state.step(&game(), Buttons::NONE).state;
            blinks.push(state.controls.map_blink);
        }
        (open, state, blinks)
    }

    #[test]
    fn the_map_stops_the_game_and_blinks_every_third_tick() {
        let mut cleared = with_map(&[]);
        cleared.controls.map_ticks = 0;
        let (open, mut state, blinks) = blinks_of_open_map(&cleared);
        assert_eq!(blinks, [false, false, true, true, true, false]);
        assert_eq!(state.palette_step, open.palette_step);
        state.world.score = open.world.score;
        assert_eq!(state.world, open.world);
    }

    /// The zone change frames leave the shared counter `+0x92` at 11, so a map that opens
    /// before anything clears it blinks at its first tick.
    #[test]
    fn the_map_blinks_at_once_after_a_zone_change() {
        let (_, _, blinks) = blinks_of_open_map(&with_map(&[]));
        assert_eq!(blinks, [true, true, true, false, false, false]);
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

    #[test]
    fn a_text_of_the_map_waits_for_the_action_button() {
        const LUCASIO: &str = "Lucasio";
        let mut game = game();
        game.strings.insert(text::LUCASIO, LUCASIO.to_owned());
        let opened = with_map(&[(0, cell(11, true))]).apply(&game, Command::Press(Buttons::MAP));
        let state = opened
            .state
            .apply(&game, Command::Release(Buttons::MAP))
            .state;
        let shown = state.apply(&game, click(center(0), center(0))).state;
        assert_eq!(
            shown.message.as_ref().map(|message| message.text.as_str()),
            Some(LUCASIO)
        );
        let mut waiting = shown.clone();
        for command in [
            Command::Tick(Buttons::NONE),
            Command::Tick(Buttons::NONE),
            Command::Tick(Buttons::NONE),
            Command::Press(Buttons::MAP),
            click(1, 1),
        ] {
            waiting = waiting.apply(&game, command).state;
        }
        assert!(waiting.controls.map_open && waiting.message.is_some());
        assert_eq!(waiting.controls.map_blink, shown.controls.map_blink);
        let closed = waiting.step(&game, Buttons::ACTION).state;
        assert!(closed.controls.map_open && closed.message.is_none());
    }

    #[test]
    fn a_teleporter_opens_the_map_and_a_click_takes_the_hero_to_another_teleporter() {
        let mut game = game();
        let teleporter = |x, y| Hotspot {
            kind: hotspot_kind::TELEPORTER,
            x,
            y,
            enabled: 1,
            argument: None,
        };
        game.hotspots.entry(0).or_default().push(teleporter(0, 1));
        game.hotspots.entry(1).or_default().push(teleporter(1, 1));
        let target = Cell {
            zone: Some(1),
            ..cell(1, true)
        };
        let mut state = with_map_in(&game, &[(0, cell(1, true)), (1, target)]);
        state.world.hero.position = Position { x: 0, y: 0 };

        let step = state.step(&game, Buttons::DOWN);
        assert!(step.events.contains(&Event::Sound { sound: 0 }));
        let opened = step.state.step(&game, Buttons::NONE).state;
        assert!(opened.controls.map_open && opened.controls.map_teleport);
        assert_eq!(
            icons(&game, &opened.world, true)[1],
            Some(Rules::of(GameKind::Indy).map_icons[TELEPORT_TARGET_ICON])
        );

        let teleport = opened.apply(&game, click(center(1), center(0)));
        assert_eq!(teleport.events, [Event::ChangedZone { from: 0, to: 1 }]);
        let arrived = teleport.state;
        assert!(!arrived.controls.map_open && !arrived.controls.map_teleport);
        assert_eq!(arrived.world.hero.position, Position { x: 1, y: 1 });
        let map = arrived.world.map.as_ref().unwrap();
        assert_eq!(map.current, generator::Point { x: 1, y: 0 });

        let by_key = apply(&arrived, Command::Press(Buttons::MAP));
        let closed = by_key.apply(&game, click(center(0), center(0))).state;
        assert!(!closed.controls.map_open);
        assert_eq!(closed.world.zone, 1);
    }

    /// Zone 1 has a disabled teleporter in a kind 1 cell that is not visited, so the map
    /// of a teleporter cannot take the hero there. After the debug tool, it can.
    #[test]
    fn the_debug_tool_makes_each_teleporter_a_teleport_target() {
        let mut game = game();
        let teleporter = |x, y, enabled| Hotspot {
            kind: hotspot_kind::TELEPORTER,
            x,
            y,
            enabled,
            argument: None,
        };
        game.hotspots.insert(0, vec![teleporter(0, 1, 1)]);
        game.hotspots.insert(1, vec![teleporter(1, 1, 0)]);
        let target = Cell {
            zone: Some(1),
            ..cell(1, false)
        };
        let mut state = with_map_in(&game, &[(0, cell(1, true)), (1, target)]);
        state.world.hero.position = Position { x: 0, y: 0 };
        let opened = state
            .step(&game, Buttons::DOWN)
            .state
            .step(&game, Buttons::NONE)
            .state;
        assert!(opened.controls.map_teleport);
        let closed = opened.apply(&game, click(center(1), center(0))).state;
        assert_eq!(closed.world.zone, 0, "the target is blocked");
        assert_eq!(
            icons(&game, &opened.world, true)[1],
            Some(Rules::of(GameKind::Indy).map_icons[UNVISITED])
        );

        let mut unblocked = opened;
        assert_eq!(unblocked.world.unblock_teleporters(&game), (1, 1));
        assert_eq!(unblocked.world.unblock_teleporters(&game), (0, 0));
        assert_eq!(
            icons(&game, &unblocked.world, true)[1],
            Some(Rules::of(GameKind::Indy).map_icons[TELEPORT_TARGET_ICON])
        );
        let teleport = unblocked.apply(&game, click(center(1), center(0)));
        assert_eq!(teleport.events, [Event::ChangedZone { from: 0, to: 1 }]);
        assert_eq!(teleport.state.world.hero.position, Position { x: 1, y: 1 });
        assert_eq!(teleport.state.world.zone_state().hotspots[0].enabled, 1);
    }
}
