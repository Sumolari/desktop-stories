//! The model of the world maps (`docs/ui-rework/decisions/world-map.md` and
//! `decisions/journal.md`): what each cell shows, the texts of the zone bubble, the map
//! key, the cell geometry, the move of the selected cell, the gamepad direction with its
//! key repeat, and the debug switch of the real zone pictures. No drawing here.
//!
//! The cells come from [`Play::world_map`](da_frontend::Play::world_map). The core already
//! applies answers 33 (the hero cell is visited) and 34 (a cell that is not visited has the
//! mark [`CellMark::Unvisited`], so no puzzle, gate or goal mark shows). The terrain of a
//! zone comes from [`Play::zone_terrain`](da_frontend::Play::zone_terrain).

use std::time::Duration;

use da_frontend::{CellMark, MapCell, MapOverview, Terrain};

use crate::IntRect;

/// The number of cells on each side of the world map.
pub const SIDE: usize = da_engine::generator::SIDE;

/// The smallest cell size of [`fit_cell_size`], in px.
pub const MIN_CELL_SIZE: u32 = 8;

/// The pixels for each tile of the real zone pictures (debug): a 9 × 9 zone is 72 px.
/// Give it to [`Play::zone_miniature`](da_frontend::Play::zone_miniature).
pub const MINIATURE_PIXELS_PER_TILE: usize = 8;

/// The line of the zone bubble on the cell of the hero.
#[must_use]
pub fn here_text() -> &'static str {
    da_i18n::text("map-here")
}

/// The ink symbols of the marks (journal catalog "Map cells and markers").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    Town,
    Puzzle,
    Passage,
    Goal,
    Teleporter,
}

/// A side of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// The band of an edge mark: the side of the cell where the plan line continues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeMark {
    pub side: Side,
    pub open: bool,
}

/// The ground color of a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// The color of the map key tiles.
    Neutral,
    Terrain(Terrain),
}

/// What a cell shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate part of the drawing of the cell"
)]
pub struct CellView {
    /// The cell has a zone; else it is blank paper.
    pub zone: bool,
    /// False: the cell shows hatched.
    pub visited: bool,
    pub ground: Option<Ground>,
    pub symbol: Option<Symbol>,
    /// The symbol is done: solved, open, reached, or a teleport target.
    pub filled: bool,
    pub edge: Option<EdgeMark>,
    /// The "!" seal of a visited zone that needs an item.
    pub seal: bool,
}

/// What `cell` shows. `terrain` is the terrain of its zone.
#[must_use]
pub fn cell_view(cell: &MapCell, terrain: Option<Terrain>) -> CellView {
    let mut view = CellView {
        zone: cell.zone.is_some(),
        visited: cell.visited,
        ground: terrain.map(Ground::Terrain),
        symbol: None,
        filled: false,
        edge: None,
        seal: false,
    };
    if !view.zone {
        return view;
    }
    match cell.mark {
        Some(CellMark::Town) => view.symbol = Some(Symbol::Town),
        Some(CellMark::Puzzle { solved }) => {
            view.symbol = Some(Symbol::Puzzle);
            view.filled = solved;
        }
        Some(CellMark::Passage { open }) => {
            view.symbol = Some(Symbol::Passage);
            view.filled = open;
        }
        Some(CellMark::Goal { done }) => {
            view.symbol = Some(Symbol::Goal);
            view.filled = done;
        }
        Some(CellMark::Teleporter) => view.symbol = Some(Symbol::Teleporter),
        Some(CellMark::TeleportTarget) => {
            view.symbol = Some(Symbol::Teleporter);
            view.filled = true;
        }
        Some(CellMark::Edge { direction, open }) => {
            let side = match direction {
                da_engine::Direction::Up => Side::Top,
                da_engine::Direction::Down => Side::Bottom,
                da_engine::Direction::Left => Side::Left,
                da_engine::Direction::Right => Side::Right,
            };
            view.edge = Some(EdgeMark { side, open });
        }
        Some(CellMark::Plain | CellMark::Unvisited) | None => {}
    }
    view.seal = view.visited && cell.needed_item.is_some();
    view
}

/// The title of the zone bubble: the state of the place, never its coordinates. Empty for
/// a cell without a zone.
#[must_use]
pub fn place_title(view: &CellView) -> &'static str {
    if !view.zone {
        return "";
    }
    if !view.visited {
        return da_i18n::text("map-not-visited-yet");
    }
    if let Some(edge) = view.edge {
        return da_i18n::text(if edge.open {
            "map-way-opened"
        } else {
            "map-blocked-way"
        });
    }
    da_i18n::text(match view.symbol {
        Some(Symbol::Town) => "map-start-town",
        Some(Symbol::Puzzle) if view.filled => "map-done",
        Some(Symbol::Puzzle) => "map-something-to-do",
        Some(Symbol::Passage) => "map-passage",
        Some(Symbol::Goal) if view.filled => "map-goal-reached",
        Some(Symbol::Goal) => "map-goal",
        Some(Symbol::Teleporter) => "map-teleporter",
        None => "map-visited-place",
    })
}

/// A text of the original as a title: with no dots and spaces at its start and no spaces at
/// its end ("...¡resuelto! " is "¡Resuelto!"), and with its first letter in capitals.
#[must_use]
pub fn text_title(text: &str) -> String {
    let text = text
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .trim_end();
    let mut title = String::with_capacity(text.len());
    let mut first = true;
    for c in text.chars() {
        if first && c.is_alphabetic() {
            title.extend(c.to_uppercase());
            first = false;
        } else {
            title.push(c);
        }
    }
    title
}

/// The content of the zone bubble.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BubbleInfo {
    /// The original text as a title ([`text_title`]): for a cell that needs a known item (kind
    /// 16) its first word ("Necesita"), and the bubble shows the item under it. The state of
    /// the place ([`place_title`]) when the original shows no text.
    pub title: String,
    pub view: CellView,
    pub needed_item: Option<u16>,
    /// The character tiles of the zone; only for a visited zone (the core gives them also
    /// before a visit).
    pub people: Vec<u16>,
    /// The hero is in the cell: the bubble shows [`here_text`].
    pub here: bool,
}

/// The zone bubble of `cell`, or `None` for a cell without a zone.
#[must_use]
pub fn bubble_info(
    cell: &MapCell,
    terrain: Option<Terrain>,
    hero_here: bool,
) -> Option<BubbleInfo> {
    let view = cell_view(cell, terrain);
    if !view.zone {
        return None;
    }
    let text = cell
        .text
        .as_ref()
        .filter(|text| view.visited && !text.is_empty())
        .cloned();
    let needed_item = cell.needed_item.filter(|_| view.visited);
    // The original text is the title (W22); for a cell that needs an item, its first word is.
    let title = match (&text, needed_item) {
        (Some(text), Some(_)) => text_title(text.split_whitespace().next().unwrap_or("")),
        (Some(text), None) => text_title(text),
        (None, _) => String::new(),
    };
    let title = if title.is_empty() {
        place_title(&view).to_owned()
    } else {
        title
    };
    Some(BubbleInfo {
        title,
        view,
        needed_item,
        people: if view.visited {
            cell.people.clone()
        } else {
            Vec::new()
        },
        here: hero_here,
    })
}

/// What one entry of the map key shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySample {
    Cell(CellView),
    HeroPin,
}

/// One entry of the map key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEntry {
    pub label: &'static str,
    pub sample: KeySample,
}

/// The rows of the map key. The open and the done mark of a kind share a row. The key
/// tiles use the neutral ground (`decisions/journal.md`).
#[must_use]
pub fn map_key() -> Vec<Vec<KeyEntry>> {
    let visited = CellView {
        zone: true,
        visited: true,
        ground: Some(Ground::Neutral),
        symbol: None,
        filled: false,
        edge: None,
        seal: false,
    };
    let entry = |id, view| KeyEntry {
        label: da_i18n::text(id),
        sample: KeySample::Cell(view),
    };
    let symbol = |symbol, filled| CellView {
        symbol: Some(symbol),
        filled,
        ..visited
    };
    let edge = |open| CellView {
        edge: Some(EdgeMark {
            side: Side::Top,
            open,
        }),
        ..visited
    };
    vec![
        vec![
            entry("map-visited-place", visited),
            entry(
                "map-not-visited",
                CellView {
                    visited: false,
                    ..visited
                },
            ),
        ],
        vec![
            entry("map-something-to-do", symbol(Symbol::Puzzle, false)),
            entry("map-done", symbol(Symbol::Puzzle, true)),
        ],
        vec![
            entry("map-passage-closed", symbol(Symbol::Passage, false)),
            entry("map-passage-open", symbol(Symbol::Passage, true)),
        ],
        vec![
            entry("map-blocked-way", edge(false)),
            entry("map-way-opened", edge(true)),
        ],
        vec![
            entry("map-goal", symbol(Symbol::Goal, false)),
            entry("map-goal-reached", symbol(Symbol::Goal, true)),
        ],
        vec![
            entry("map-start-town", symbol(Symbol::Town, false)),
            entry("map-teleporter", symbol(Symbol::Teleporter, false)),
        ],
        vec![
            entry(
                "map-needs-item",
                CellView {
                    seal: true,
                    ..symbol(Symbol::Puzzle, false)
                },
            ),
            KeyEntry {
                label: da_i18n::text("map-you-are-here"),
                sample: KeySample::HeroPin,
            },
        ],
    ]
}

/// The place in [`MapOverview::cells`] of the hero cell.
#[must_use]
pub fn hero_cell(map: &MapOverview) -> usize {
    map.hero.y * SIDE + map.hero.x
}

// Geometry.

/// The largest whole cell size in px for a map of `side` × `side` cells in a box of
/// `width` × `height` px, at least `min`.
#[must_use]
pub fn fit_cell_size(width: u32, height: u32, side: u32, min: u32) -> u32 {
    (width.min(height) / side.max(1)).max(min)
}

/// The place in the cells of the cell at the point (`x`, `y`) in px from the top left of
/// the map, or `None` outside the map.
#[must_use]
pub fn cell_at(x: f32, y: f32, cell_size: u32, side: usize) -> Option<usize> {
    #[expect(
        clippy::cast_precision_loss,
        reason = "cell sizes are small, so f32 keeps them exact"
    )]
    let px = cell_size.max(1) as f32;
    let column = (x / px).floor();
    let row = (y / px).floor();
    if column < 0.0 || row < 0.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the values are whole and not negative; a too large value fails the side test"
    )]
    let (column, row) = (column as usize, row as usize);
    (column < side && row < side).then(|| row * side + column)
}

/// The rectangle of the cell `index` in px from the top left of the map.
#[must_use]
pub fn cell_rect(index: usize, cell_size: u32, side: usize) -> IntRect {
    let at = |cells: usize| {
        u32::try_from(cells)
            .ok()
            .and_then(|cells| cells.checked_mul(cell_size))
            .and_then(|px| i32::try_from(px).ok())
            .unwrap_or(i32::MAX)
    };
    let side = side.max(1);
    IntRect {
        x: at(index % side),
        y: at(index / side),
        width: cell_size,
        height: cell_size,
    }
}

/// A direction of the selection on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    /// The step in columns and rows.
    #[must_use]
    pub fn step(self) -> (i64, i64) {
        match self {
            Self::Up => (0, -1),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
        }
    }
}

/// The cell that the selection goes to from `index` in `direction`: the nearest cell with
/// a zone on that side. A cell on the same line comes first; each step off the line counts
/// double. When no cell with a zone is on that side, the selection stays.
#[must_use]
pub fn move_focus(map: &MapOverview, index: usize, direction: Direction) -> usize {
    let (dx, dy) = direction.step();
    let position = |cell: usize| {
        let column = i64::try_from(cell % SIDE).unwrap_or(i64::MAX);
        let row = i64::try_from(cell / SIDE).unwrap_or(i64::MAX);
        (column, row)
    };
    let (x0, y0) = position(index);
    let mut best = index;
    let mut best_score = i64::MAX;
    for (other, cell) in map.cells.iter().enumerate() {
        if cell.zone.is_none() || other == index {
            continue;
        }
        let (x, y) = position(other);
        let ahead = (x - x0) * dx + (y - y0) * dy;
        if ahead <= 0 {
            continue;
        }
        let off = ((x - x0) * dy).abs() + ((y - y0) * dx).abs();
        let score = ahead + 2 * off;
        if score < best_score {
            best = other;
            best_score = score;
        }
    }
    best
}

/// A rectangle in px with fractions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The place of the zone bubble, from [`place_bubble`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BubblePlace {
    pub left: f32,
    pub top: f32,
    /// The bubble is below the cell, with the tip up.
    pub below: bool,
    /// The center of the tip from the left of the bubble.
    pub tip_x: f32,
}

/// The height of the bubble tip of [`place_bubble`], in px.
pub const BUBBLE_TIP: f32 = 20.0;

/// The space that [`place_bubble`] keeps free at the sides of `bounds`, in px.
pub const BUBBLE_MARGIN: f32 = 6.0;

/// The nearest that the tip comes to a side of the bubble, in px.
const TIP_INSET: f32 = 18.0;

/// The place of the zone bubble inside `bounds`: above the cell `anchor` with the tip on
/// its center, or below it when the room above is too small. `width` and `height` are the
/// size of the bubble without its tip; `tip` is the height of the tip.
#[must_use]
pub fn place_bubble(
    anchor: Rect,
    width: f32,
    height: f32,
    bounds: Rect,
    tip: f32,
    margin: f32,
) -> BubblePlace {
    let center_x = anchor.x + anchor.width / 2.0;
    let room_above = anchor.y - bounds.y;
    let room_below = bounds.y + bounds.height - (anchor.y + anchor.height);
    let below = room_above < height + tip + margin && room_below > room_above;
    let min_left = bounds.x + margin;
    let max_left = min_left.max(bounds.x + bounds.width - width - margin);
    let left = max_left.min(min_left.max(center_x - width / 2.0));
    let raw_top = if below {
        anchor.y + anchor.height * 0.8 + tip
    } else {
        anchor.y + anchor.height * 0.2 - tip - height
    };
    let top = (bounds.y + bounds.height - height - margin).min((bounds.y + margin).max(raw_top));
    let tip_x = (width - TIP_INSET).min(TIP_INSET.max(center_x - left));
    BubblePlace {
        left,
        top,
        below,
        tip_x,
    }
}

// Input.

/// The gamepad buttons of the standard mapping (W3C Gamepad) that the map reads.
pub mod pad_buttons {
    pub const SOUTH: usize = 0;
    pub const EAST: usize = 1;
    pub const UP: usize = 12;
    pub const DOWN: usize = 13;
    pub const LEFT: usize = 14;
    pub const RIGHT: usize = 15;
}

/// The stick deflection of [`pad_direction`] that selects a direction.
pub const STICK_THRESHOLD: f32 = 0.5;

/// The selection direction of a gamepad, or `None`: the D-pad first, then the left stick
/// past `threshold`, on its larger axis. `pressed` has one value for each button of the
/// standard mapping; `axes` starts with the x and y of the left stick (y down).
#[must_use]
pub fn pad_direction(pressed: &[bool], axes: &[f32], threshold: f32) -> Option<Direction> {
    let is_pressed = |button: usize| pressed.get(button).copied().unwrap_or(false);
    for (button, direction) in [
        (pad_buttons::UP, Direction::Up),
        (pad_buttons::DOWN, Direction::Down),
        (pad_buttons::LEFT, Direction::Left),
        (pad_buttons::RIGHT, Direction::Right),
    ] {
        if is_pressed(button) {
            return Some(direction);
        }
    }
    let x = axes.first().copied().unwrap_or(0.0);
    let y = axes.get(1).copied().unwrap_or(0.0);
    if x.abs().max(y.abs()) < threshold {
        None
    } else if x.abs() > y.abs() {
        Some(if x > 0.0 {
            Direction::Right
        } else {
            Direction::Left
        })
    } else {
        Some(if y > 0.0 {
            Direction::Down
        } else {
            Direction::Up
        })
    }
}

/// The times of a held direction: the first step at once, the next after `delay`, then
/// one each `every`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyRepeat {
    delay: Duration,
    every: Duration,
    held: Option<Direction>,
    next: Duration,
}

impl Default for KeyRepeat {
    fn default() -> Self {
        Self::new(Duration::from_millis(380), Duration::from_millis(130))
    }
}

impl KeyRepeat {
    #[must_use]
    pub fn new(delay: Duration, every: Duration) -> Self {
        Self {
            delay,
            every,
            held: None,
            next: Duration::ZERO,
        }
    }

    /// The held direction is `direction` at the time `now`. True when the selection moves.
    pub fn step(&mut self, direction: Option<Direction>, now: Duration) -> bool {
        if direction != self.held {
            self.held = direction;
            self.next = now + self.delay;
            return direction.is_some();
        }
        if direction.is_none() || now < self.next {
            return false;
        }
        self.next = now + self.every;
        true
    }
}

/// The debug switch of the real zone pictures (answer 42). The host keeps the switch
/// between runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapSettings {
    /// The state of the switch, also outside debug mode.
    pub real_miniatures_wanted: bool,
}

impl MapSettings {
    /// The maps show the real zone pictures in place of the terrain colors: debug mode
    /// and the switch are on.
    #[must_use]
    pub fn real_miniatures(self, debug: bool) -> bool {
        debug && self.real_miniatures_wanted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use da_engine::generator::Point;

    fn cell() -> MapCell {
        MapCell {
            zone: Some(5),
            kind: Some(1),
            visited: true,
            mark: Some(CellMark::Plain),
            locator_tile: None,
            text: None,
            needed_item: None,
            people: Vec::new(),
        }
    }

    fn with_mark(mark: CellMark) -> MapCell {
        MapCell {
            mark: Some(mark),
            ..cell()
        }
    }

    fn unvisited() -> MapCell {
        MapCell {
            visited: false,
            mark: Some(CellMark::Unvisited),
            ..cell()
        }
    }

    fn view(cell: &MapCell) -> CellView {
        cell_view(cell, Some(Terrain::Sand))
    }

    /// A map with a zone at each place of `zones`; the hero is at the first.
    fn map_with(zones: &[usize]) -> MapOverview {
        let cells = (0..SIDE * SIDE)
            .map(|index| {
                if zones.contains(&index) {
                    cell()
                } else {
                    MapCell {
                        zone: None,
                        visited: false,
                        mark: None,
                        ..cell()
                    }
                }
            })
            .collect();
        MapOverview {
            cells,
            hero: Point {
                x: zones[0] % SIDE,
                y: zones[0] / SIDE,
            },
            has_map: true,
        }
    }

    #[test]
    fn a_cell_shows_the_mark_of_the_core_and_no_mark_when_it_is_not_visited() {
        assert_eq!(
            view(&with_mark(CellMark::Puzzle { solved: true })),
            CellView {
                zone: true,
                visited: true,
                ground: Some(Ground::Terrain(Terrain::Sand)),
                symbol: Some(Symbol::Puzzle),
                filled: true,
                edge: None,
                seal: false,
            }
        );
        let not_visited = view(&unvisited());
        assert_eq!(not_visited.symbol, None);
        assert_eq!(not_visited.edge, None);
        assert_eq!(
            view(&with_mark(CellMark::Edge {
                direction: da_engine::Direction::Right,
                open: false
            }))
            .edge,
            Some(EdgeMark {
                side: Side::Right,
                open: false
            })
        );
        assert!(view(&with_mark(CellMark::TeleportTarget)).filled);
        assert!(
            !view(&MapCell {
                zone: None,
                ..cell()
            })
            .zone
        );
    }

    #[test]
    fn the_seal_shows_on_a_visited_zone_that_needs_an_item() {
        let needs = MapCell {
            needed_item: Some(441),
            ..with_mark(CellMark::Puzzle { solved: false })
        };
        assert!(view(&needs).seal);
        let not_visited = MapCell {
            needed_item: Some(441),
            ..unvisited()
        };
        assert!(!view(&not_visited).seal);
    }

    #[test]
    fn the_bubble_title_names_the_state_of_the_place() {
        let title = |cell: MapCell| place_title(&view(&cell));
        let edge = |open| CellMark::Edge {
            direction: da_engine::Direction::Up,
            open,
        };
        assert_eq!(title(with_mark(CellMark::Town)), "Start town");
        assert_eq!(title(with_mark(CellMark::Plain)), "Visited place");
        assert_eq!(title(unvisited()), "Not visited yet");
        assert_eq!(
            title(with_mark(CellMark::Puzzle { solved: false })),
            "Something to do"
        );
        assert_eq!(title(with_mark(CellMark::Puzzle { solved: true })), "Done");
        assert_eq!(title(with_mark(edge(false))), "Blocked way");
        assert_eq!(title(with_mark(edge(true))), "Way opened");
        assert_eq!(
            title(with_mark(CellMark::Goal { done: true })),
            "Goal reached"
        );
        assert_eq!(title(with_mark(CellMark::Teleporter)), "Teleporter");
    }

    #[test]
    fn a_text_title_has_no_leading_dots_and_a_capital_first_letter() {
        assert_eq!(text_title("...¡resuelto! "), "¡Resuelto!");
        assert_eq!(text_title("necesita"), "Necesita");
        assert_eq!(text_title("desconocido.."), "Desconocido..");
        assert_eq!(text_title(" ... "), "");
    }

    #[test]
    fn the_bubble_title_is_the_original_text_and_the_item_shows_under_its_verb() {
        let town = MapCell {
            text: Some("Lucasio".to_owned()),
            people: vec![790],
            ..with_mark(CellMark::Town)
        };
        let plain = bubble_info(&town, None, true).unwrap();
        assert_eq!(plain.title, "Lucasio");
        assert_eq!(plain.people, vec![790]);
        assert!(plain.here);

        let needs = MapCell {
            kind: Some(16),
            text: Some("necesita Máscara Demonio...".to_owned()),
            needed_item: Some(441),
            ..with_mark(CellMark::Puzzle { solved: false })
        };
        let needs = bubble_info(&needs, None, false).unwrap();
        assert_eq!(needs.title, "Necesita");
        assert_eq!(needs.needed_item, Some(441));

        let not_visited = MapCell {
            text: Some("x".to_owned()),
            people: vec![790],
            ..unvisited()
        };
        let not_visited = bubble_info(&not_visited, None, false).unwrap();
        assert_eq!(not_visited.title, "Not visited yet");
        assert_eq!(not_visited.people, Vec::<u16>::new());
        assert_eq!(
            bubble_info(
                &MapCell {
                    zone: None,
                    ..cell()
                },
                None,
                false
            ),
            None
        );
    }

    #[test]
    fn the_key_has_the_open_and_the_done_mark_of_a_kind_on_one_row() {
        let rows = map_key();
        let labels: Vec<&str> = rows[1].iter().map(|entry| entry.label).collect();
        assert_eq!(labels, ["Something to do", "Done"]);
        let entries: Vec<&KeyEntry> = rows.iter().flatten().collect();
        assert!(entries.iter().all(|entry| match entry.sample {
            KeySample::HeroPin => true,
            KeySample::Cell(view) => view.ground == Some(Ground::Neutral),
        }));
        assert!(
            entries
                .iter()
                .any(|entry| entry.sample == KeySample::HeroPin)
        );
    }

    #[test]
    fn the_cell_size_is_a_whole_number_that_fits_the_smaller_side() {
        assert_eq!(fit_cell_size(805, 640, 10, MIN_CELL_SIZE), 64);
        assert_eq!(fit_cell_size(50, 50, 10, MIN_CELL_SIZE), 8);
        assert_eq!(cell_at(130.0, 70.0, 64, 10), Some(12));
        assert_eq!(cell_at(-1.0, 5.0, 64, 10), None);
        assert_eq!(cell_at(640.0, 5.0, 64, 10), None);
        assert_eq!(
            cell_rect(12, 64, 10),
            IntRect {
                x: 128,
                y: 64,
                width: 64,
                height: 64
            }
        );
    }

    #[test]
    fn the_selection_goes_to_the_nearest_zone_on_that_side_and_stays_at_the_edge() {
        // Zones at (2,2) = 22, (5,2) = 25, (3,4) = 43, (2,7) = 72.
        let map = map_with(&[22, 25, 43, 72]);
        assert_eq!(hero_cell(&map), 22);
        assert_eq!(move_focus(&map, 22, Direction::Right), 25, "same row first");
        assert_eq!(
            move_focus(&map, 22, Direction::Down),
            43,
            "one step off the line beats five on it"
        );
        assert_eq!(move_focus(&map, 43, Direction::Down), 72);
        assert_eq!(
            move_focus(&map, 22, Direction::Left),
            22,
            "no zone on the left"
        );
        assert_eq!(move_focus(&map, 22, Direction::Up), 22);
    }

    #[test]
    fn the_gamepad_selects_with_the_d_pad_first_then_the_stick() {
        let none = [false; 17];
        let mut down = none;
        down[pad_buttons::DOWN] = true;
        assert_eq!(
            pad_direction(&down, &[0.9, 0.0], STICK_THRESHOLD),
            Some(Direction::Down)
        );
        assert_eq!(
            pad_direction(&none, &[0.9, 0.2], STICK_THRESHOLD),
            Some(Direction::Right)
        );
        assert_eq!(
            pad_direction(&none, &[0.1, -0.7], STICK_THRESHOLD),
            Some(Direction::Up)
        );
        assert_eq!(pad_direction(&none, &[0.3, 0.3], STICK_THRESHOLD), None);
    }

    #[test]
    fn a_held_direction_moves_once_then_again_after_a_delay() {
        let ms = Duration::from_millis;
        let mut repeat = KeyRepeat::new(ms(300), ms(100));
        let up = Some(Direction::Up);
        assert!(repeat.step(up, ms(0)));
        assert!(!repeat.step(up, ms(200)));
        assert!(repeat.step(up, ms(310)));
        assert!(!repeat.step(up, ms(350)));
        assert!(repeat.step(up, ms(420)));
        assert!(!repeat.step(None, ms(430)));
        assert!(repeat.step(Some(Direction::Left), ms(440)));
    }

    #[test]
    fn the_bubble_goes_above_the_cell_or_below_it_near_the_top_and_stays_inside() {
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 400.0,
        };
        let anchor = |x, y| Rect {
            x,
            y,
            width: 40.0,
            height: 40.0,
        };
        let above = place_bubble(
            anchor(180.0, 200.0),
            200.0,
            100.0,
            bounds,
            20.0,
            BUBBLE_MARGIN,
        );
        assert!(!above.below);
        assert!(above.top + 100.0 + 20.0 <= 208.0 + 0.001);
        assert!((above.tip_x - 100.0).abs() < 1e-4);
        let below = place_bubble(anchor(0.0, 10.0), 200.0, 100.0, bounds, 20.0, BUBBLE_MARGIN);
        assert!(below.below);
        assert!((below.left - 6.0).abs() < 1e-4);
        assert!((below.tip_x - 18.0).abs() < 1e-4);
    }

    #[test]
    fn real_miniatures_show_only_in_debug_mode_with_the_switch_on() {
        let on = MapSettings {
            real_miniatures_wanted: true,
        };
        assert!(on.real_miniatures(true));
        assert!(!on.real_miniatures(false));
        assert!(!MapSettings::default().real_miniatures(true));
    }
}
