//! What a character says when the hero bumps into it, as `DESKADV.EXE` does it
//! (`seg4:0x37EC`). The walk step (`seg4:0x7500`) calls it after the bump check, when the
//! check prevents no push and the bumped object tile is a character that is not an enemy.
//! The texts show in the text dialog of the game (`seg4:0x9E6A`). The current world cell
//! decides:
//! - The bumped tile is the desk of Marcus and the cell has the start kind: when the cell
//!   is not solved, Marcus says the mission (the "extra" text of the goal puzzle). When the
//!   text closes with OK and not with cancel (`IDCANCEL`, 2), the cell is solved and
//!   finished, and the item of the first gate puzzle blinks on the desk until the hero
//!   takes it ([`Message::gives`]). When the cell is solved, Marcus says the "offer" text of the
//!   goal puzzle, or after a won game a text of the program. While Marcus is in his
//!   office, the bubble points 16 pixels above the middle of the desk cell; else it
//!   points at the hero.
//! - The bumped tile is the character item of a gate cell: when the cell is not solved,
//!   the character says the "request" text of the cell's puzzle, a space and the "offer"
//!   text of the next puzzle of the chain; when it is solved, the "thanks" text.

use da_formats::puzzle::Puzzle;
use da_formats::{GameData, GameKind};

use crate::controls::{CELL, Point};
use crate::generator::Cell;
use crate::rules::Rules;
use crate::script::Message;
use crate::world::{GameEnd, OBJECT_LAYER, Position, World, cell_number};

/// "Mesa de Marcus". The program compares the bumped tile with this tile (`seg4:0x3829`).
const MARCUS_DESK: u16 = 794;
/// "Marcus Brody", on the object layer at [`MARCUS_SEAT`] while Marcus is in his office.
const MARCUS_BRODY: u16 = 791;
const MARCUS_SEAT: Position = Position { x: 4, y: 1 };
/// The giver of the goal in Yoda Stories, and the character that takes that place for one
/// goal (0x408990).
const YODA: u16 = 780;
const YODA_IS_AWAY: u16 = 2034;
const GOAL_WITHOUT_YODA: u16 = 189;
/// Strings of the program after a won game: Marcus in his office says the first, else the
/// hero says the second.
const WELL_DONE: u16 = 0xE00B;
const MARCUS_CAN_GO_HOME: u16 = 0xE00C;
/// The text between the request of a gate puzzle and the offer of the next one
/// (`seg3:0x3B30`).
const SEPARATOR: &str = " ";

/// The talk after a bump into the character tile at `cell`, if there is one.
pub(crate) fn talk(world: &World, game: &GameData, cell: Position) -> Option<Message> {
    let tile = world.zone_state().tile(cell, OBJECT_LAYER)?;
    let map = world.map.as_ref()?;
    let current = *map.current_cell();
    let puzzle = |entry: Option<&Option<u16>>| -> Option<&Puzzle> {
        entry
            .copied()
            .flatten()
            .and_then(|number| game.puzzles.get(&number))
    };
    let puzzles = map.puzzles(&current);
    if gives_goal(game, map.goal, tile) {
        if current.kind != Some(Rules::of(game.kind).goal_giver_kind) {
            return None;
        }
        let goal = puzzle(puzzles.last())?;
        let marcus_in_office = game.kind == GameKind::Indy
            && world.zone_state().tile(MARCUS_SEAT, OBJECT_LAYER) == Some(MARCUS_BRODY);
        let anchor = if tile == YODA && game.kind == GameKind::Yoda {
            world.cell_anchor(cell_number(cell.x), cell_number(cell.y))
        } else if marcus_in_office {
            let below = world.cell_anchor(cell_number(cell.x), cell_number(cell.y));
            Point {
                x: below.x,
                y: below.y - CELL,
            }
        } else {
            world.hero_anchor()
        };
        if current.solved {
            let text = if world.ended == Some(GameEnd::Won) {
                let string = if marcus_in_office || game.kind == GameKind::Yoda {
                    WELL_DONE
                } else {
                    MARCUS_CAN_GO_HOME
                };
                game.strings.get(&string).cloned().unwrap_or_default()
            } else {
                goal.offer.clone()
            };
            return Some(game_dialog(anchor, text, None));
        }
        let text = goal.extra.clone();
        let item = puzzle(puzzles.first()).map(|first| first.item);
        return Some(game_dialog(anchor, text, item.map(|item| (item, cell))));
    }
    let gate_index = current.gate?;
    if current.hotspot_item != Some(tile) {
        return None;
    }
    let this = puzzle(puzzles.get(gate_index))?;
    let text = if current.solved {
        this.thanks.clone()
    } else {
        let offer = puzzle(puzzles.get(gate_index + 1)).map_or("", |next| &next.offer);
        format!("{}{SEPARATOR}{offer}", this.request)
    };
    let anchor = world.cell_anchor(cell_number(cell.x), cell_number(cell.y));
    Some(game_dialog(anchor, text, None))
}

/// A bump into `tile` starts the talk about the goal. `goal` is the goal puzzle.
#[must_use]
pub fn gives_goal(game: &GameData, goal: u16, tile: u16) -> bool {
    match game.kind {
        GameKind::Indy => tile == MARCUS_DESK,
        GameKind::Yoda => tile == YODA || (tile == YODA_IS_AWAY && goal == GOAL_WITHOUT_YODA),
    }
}

/// The character tiles that [`talk`] lets speak in the world cell `cell`: the giver of the
/// goal in the start cell, and the character item of a gate cell.
pub(crate) fn speakers(game: &GameData, cell: &Cell) -> Vec<u16> {
    let rules = Rules::of(game.kind);
    let starts_here = match game.kind {
        GameKind::Indy => cell.kind == Some(rules.goal_giver_kind),
        GameKind::Yoda => cell.hotspot_item == Some(rules.goal_giver_face),
    };
    let giver = starts_here.then_some(rules.goal_giver_face);
    let gate_character = cell.gate.and(cell.hotspot_item);
    giver.into_iter().chain(gate_character).collect()
}

fn game_dialog(anchor: Point, text: String, gives: Option<(u16, Position)>) -> Message {
    Message {
        anchor,
        text,
        game_dialog: true,
        gives,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Heading;
    use crate::generator::{self, CELLS, Cell};
    use crate::input::Buttons;
    use crate::state::{Event, GameState, ready};
    use crate::test_game::{FLOOR, ITEM, game};
    use crate::world::WorldMap;
    use da_formats::tile::{TILE_PIXELS, Tile, flags};
    use da_formats::zone::Zone;

    const FIRST_PUZZLE: u16 = 10;
    const GOAL_PUZZLE: u16 = 11;
    const FIRST_ITEM: u16 = ITEM;
    const GATE_CHARACTER: u16 = 790;
    /// The anchors in the zone of [`bump_into`], which the view shows from its top left.
    const HERO_ANCHOR: Point = Point {
        x: 4 * 32 + 16,
        y: 3 * 32 + 16,
    };
    const TARGET_ANCHOR: Point = Point {
        x: 4 * 32 + 16,
        y: 2 * 32 + 16,
    };
    const ABOVE_TARGET: Point = Point {
        x: 4 * 32 + 16,
        y: 2 * 32 - 16,
    };

    fn puzzle(name: &str, item: u16) -> Puzzle {
        Puzzle {
            kind: 0,
            item_class: 0,
            unknown_mask: 0,
            request: format!("{name} request"),
            thanks: format!("{name} thanks"),
            offer: format!("{name} offer"),
            extra: format!("{name} extra"),
            fifth_text: String::new(),
            item,
            second_item: None,
        }
    }

    /// Zone 0 is 9 × 9 with the hero at (4, 3) and `tile` above the hero at (4, 2); the
    /// current world cell is `cell`, and the chain has the first puzzle and the goal.
    fn bump_into(tile: u16, cell: Cell) -> (GameData, GameState, Position) {
        let mut game = game();
        game.zones[0] = Zone {
            width: 9,
            height: 9,
            kind: 0,
            unknown: 0,
            cells: vec![[Some(FLOOR), None, None]; 81],
        };
        game.hotspots.remove(&0);
        let character = || Tile {
            flags: flags::OBJECT | flags::CHARACTER,
            pixels: Box::new([0; TILE_PIXELS]),
        };
        game.tiles
            .resize_with(usize::from(MARCUS_DESK) + 1, character);
        game.puzzles
            .insert(FIRST_PUZZLE, puzzle("first", FIRST_ITEM));
        game.puzzles.insert(GOAL_PUZZLE, puzzle("goal", 0));
        game.strings.insert(WELL_DONE, "well done".into());
        game.strings.insert(MARCUS_CAN_GO_HOME, "go home".into());
        let mut state = ready(&game, 0, 0);
        state.world.hero.position = Position { x: 4, y: 3 };
        let target = Position { x: 4, y: 2 };
        state
            .world
            .zone_state_mut()
            .set_tile(target, OBJECT_LAYER, Some(tile));
        let mut cells = [Cell::default(); CELLS];
        cells[0] = cell;
        state.world.map = Some(WorldMap {
            seed: 0,
            cells,
            current: generator::Point { x: 0, y: 0 },
            goal: 0,
            goal_item: None,
            gate_puzzles: vec![Some(FIRST_PUZZLE), Some(GOAL_PUZZLE)],
            score_weight: 0,
            yoda: None,
        });
        (game, state, target)
    }

    fn start_cell(solved: bool) -> Cell {
        Cell {
            kind: Some(Rules::of(GameKind::Indy).goal_giver_kind),
            solved,
            ..Cell::default()
        }
    }

    fn text(talk: Option<Message>) -> Option<(Point, String)> {
        talk.map(|message| (message.anchor, message.text))
    }

    /// As the original in QEMU: the first bump into the desk shows the mission; after
    /// Return the cell is solved, and the item for the first gate blinks on the desk until
    /// the hero takes it.
    #[test]
    fn marcus_says_the_mission_and_gives_the_item_of_the_first_gate_unless_cancelled() {
        let (game, state, desk) = bump_into(MARCUS_DESK, start_cell(false));
        assert_eq!(Heading::UP.from(state.world.hero.position), Some(desk));
        let outcome = state.step(&game, Buttons::UP);
        let bumped = outcome.state;
        let message = bumped.message.clone().unwrap();
        assert!(outcome.events.contains(&Event::Said {
            text: "goal extra".into()
        }));
        assert_eq!(
            (message.anchor, message.text.as_str()),
            (HERO_ANCHOR, "goal extra")
        );
        assert!(message.game_dialog);
        let cell = |state: &GameState| *state.world.map.as_ref().unwrap().current_cell();
        assert!(!cell(&bumped).solved);
        assert_eq!(bumped.found_item, None);
        let cancelled = bumped.step(&game, Buttons::CANCEL).state;
        assert_eq!(cancelled.message, None);
        let after = cancelled.step(&game, Buttons::NONE).state;
        assert_eq!(after.found_item, None, "Esc: no item");
        assert!(!cell(&after).solved && !cell(&after).finished);
        let closed = bumped.step(&game, Buttons::ACTION).state;
        assert_eq!(closed.message, None);
        assert!(cell(&closed).solved && cell(&closed).finished);
        assert_eq!(closed.found_item, Some((FIRST_ITEM, desk)));
        let shown = |state: &GameState| {
            crate::Scene::new(&game, state)
                .overlays
                .iter()
                .any(|sprite| sprite.tile == FIRST_ITEM)
        };
        let blink: Vec<bool> = std::iter::successors(Some(closed.clone()), |state| {
            Some(state.step(&game, Buttons::NONE).state)
        })
        .take(9)
        .map(|state| shown(&state))
        .collect();
        assert_eq!(
            blink,
            [true, true, true, true, false, false, true, true, false],
            "the flag starts clear and changes every 2 ticks"
        );
        let taken = closed.step(&game, Buttons::ATTACK).state;
        assert_eq!(taken.found_item, None);
        assert!(taken.world.inventory.contains(&FIRST_ITEM));
    }

    #[test]
    fn marcus_repeats_the_offer_of_the_goal_and_after_a_won_game_says_a_text_of_the_program() {
        let (game, mut state, desk) = bump_into(MARCUS_DESK, start_cell(true));
        let talk = talk(&state.world, &game, desk).unwrap();
        assert_eq!(talk.gives, None);
        assert_eq!(text(Some(talk)), Some((HERO_ANCHOR, "goal offer".into())));
        state.world.ended = Some(GameEnd::Won);
        let away = text(super::talk(&state.world, &game, desk));
        assert_eq!(away, Some((HERO_ANCHOR, "go home".into())));
        state
            .world
            .zone_state_mut()
            .set_tile(MARCUS_SEAT, OBJECT_LAYER, Some(MARCUS_BRODY));
        let home = text(super::talk(&state.world, &game, desk));
        assert_eq!(home, Some((ABOVE_TARGET, "well done".into())));
    }

    #[test]
    fn the_desk_of_marcus_out_of_the_start_cell_says_nothing() {
        let cell = Cell {
            kind: Some(1),
            ..Cell::default()
        };
        let (game, state, desk) = bump_into(MARCUS_DESK, cell);
        assert_eq!(talk(&state.world, &game, desk), None);
    }

    #[test]
    fn a_gate_character_asks_for_its_item_with_the_offer_of_the_next_puzzle_then_thanks() {
        let gate_cell = |solved| Cell {
            gate: Some(0),
            hotspot_item: Some(GATE_CHARACTER),
            solved,
            ..Cell::default()
        };
        let (game, state, at) = bump_into(GATE_CHARACTER, gate_cell(false));
        let asks = text(talk(&state.world, &game, at));
        assert_eq!(
            asks,
            Some((TARGET_ANCHOR, "first request goal offer".into()))
        );
        let (game, state, at) = bump_into(GATE_CHARACTER, gate_cell(true));
        let thanks = text(talk(&state.world, &game, at));
        assert_eq!(thanks, Some((TARGET_ANCHOR, "first thanks".into())));
        let (game, state, at) = bump_into(GATE_CHARACTER - 1, gate_cell(false));
        assert_eq!(talk(&state.world, &game, at), None, "another character");
    }
}
