//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::path::Path;

use da_engine::{Direction, Position, Step, World};
use da_formats::GameData;
use da_formats::zone_extras::{Hotspot, hotspot_kind};

const DIRECTIONS: [Direction; 4] = [
    Direction::Up,
    Direction::Down,
    Direction::Left,
    Direction::Right,
];

fn load() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).expect("game data")
}

fn opposite(direction: Direction) -> Direction {
    match direction {
        Direction::Up => Direction::Down,
        Direction::Down => Direction::Up,
        Direction::Left => Direction::Right,
        Direction::Right => Direction::Left,
    }
}

/// The cell from which a step in `direction` reaches `target`.
fn cell_before(target: Position, direction: Direction) -> Option<Position> {
    let Position { x, y } = target;
    Some(match direction {
        Direction::Up => Position { x, y: y + 1 },
        Direction::Down => Position {
            x,
            y: y.checked_sub(1)?,
        },
        Direction::Left => Position { x: x + 1, y },
        Direction::Right => Position {
            x: x.checked_sub(1)?,
            y,
        },
    })
}

/// A world with the hero next to `door`, and the direction that takes the hero through it.
fn in_front_of(game: &GameData, zone: u16, door: Position) -> Option<(World, Direction)> {
    DIRECTIONS.into_iter().find_map(|direction| {
        let mut world = World::new(game, zone)?;
        world.hero.position = cell_before(door, direction)?;
        let came_through =
            world.clone().walk(game, direction.into(), 1, false) == Step::ChangedZone;
        came_through.then_some((world, direction))
    })
}

/// For each door that the hero can reach: walk in, step off the exit, step back on it,
/// and check that the hero is back on the door. Doors under a tile on the object layer
/// open only after a script removes the tile, so this walk does not reach them.
#[test]
#[ignore = "needs the original game files in binary/"]
fn every_reachable_door_leads_in_and_back_out() {
    let game = load();
    let mut checked = 0;
    for (&zone, hotspots) in &game.hotspots {
        // Some cells have more than one door; scripts choose the active one. Without scripts
        // the first hotspot on a cell wins, so only that one is checked.
        let first_on_cell = |door: &&Hotspot| {
            hotspots.iter().find(|h| (h.x, h.y) == (door.x, door.y)) == Some(*door)
        };
        for door in hotspots
            .iter()
            .filter(|h| h.kind == hotspot_kind::DOOR_IN)
            .filter(first_on_cell)
        {
            let door_position = Position {
                x: usize::from(door.x),
                y: usize::from(door.y),
            };
            let Some((mut world, direction)) = in_front_of(&game, zone, door_position) else {
                continue;
            };
            assert_eq!(
                world.walk(&game, direction.into(), 1, false),
                Step::ChangedZone
            );
            assert_eq!(world.zone, door.argument.unwrap(), "door in zone {zone}");

            let destination = world.zone;
            let has_exit = game
                .hotspots
                .get(&destination)
                .is_some_and(|hotspots| hotspots.iter().any(|h| h.kind == hotspot_kind::DOOR_OUT));
            if !has_exit {
                println!("zone {destination} has no exit");
                continue;
            }
            let Some(step_off) = DIRECTIONS
                .into_iter()
                .find(|&d| world.clone().walk(&game, d.into(), 1, false) == Step::Moved)
            else {
                continue;
            };
            world.walk(&game, step_off.into(), 1, false);
            assert_eq!(
                world.walk(&game, opposite(step_off).into(), 1, false),
                Step::ChangedZone,
                "exit of zone {destination}"
            );
            assert_eq!(world.zone, zone);
            assert_eq!(world.hero.position, door_position, "zone {zone}");
            checked += 1;
        }
    }
    println!("checked {checked} doors");
    assert_eq!(checked, 66, "doors checked");
}
