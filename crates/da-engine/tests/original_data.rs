//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::path::Path;

use da_engine::{Buttons, Direction, Event, GameState, InputScript, Position, Step, World};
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
        let came_through = world.clone().walk(game, direction) == Step::ChangedZone;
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
            assert_eq!(world.walk(&game, direction), Step::ChangedZone);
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
                .find(|&d| world.clone().walk(&game, d) == Step::Moved)
            else {
                continue;
            };
            world.walk(&game, step_off);
            assert_eq!(
                world.walk(&game, opposite(step_off)),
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

/// Zone 1: the set-up script makes one of five rocks pushable, by random choice. Pushing
/// it away makes bananas (tile 1133) appear in its cell, under the hero, who follows the
/// rock. After a step back, bumping into them makes them blink, and the action button
/// takes them. The first 6 ticks are the entry checks of the start zone.
/// With seed 6 the pushable rock is at (11, 10), right of the hero after two steps.
#[test]
#[ignore = "needs the original game files in binary/"]
fn pushing_the_right_rock_reveals_the_bananas() {
    const BANANAS: u16 = 1133;
    let game = load();
    let script = InputScript::parse(
        "seed 6\nzone 1\n6 -\n1 down\n1 right\n1 push+right\n1 left\n1 right\n1 action\n",
    )
    .unwrap();
    let start = script.start(&game).unwrap();
    assert_eq!(
        start
            .step(&game, Buttons::NONE)
            .state
            .world
            .zone_state()
            .random,
        4
    );
    let ticks = start.run(&game, script.per_tick());

    let rock = Position { x: 11, y: 10 };
    let pushed = ticks
        .iter()
        .find(|tick| {
            tick.events.contains(&Event::Pushed {
                from: rock,
                to: Position { x: 12, y: 10 },
            })
        })
        .unwrap();
    assert_eq!(pushed.state.world.hero.position, rock);
    assert_eq!(pushed.state.world.zone_state().tile(rock, 1), Some(BANANAS));
    assert_eq!(pushed.state.world.inventory, []);

    let last = &ticks.last().unwrap().state;
    assert_eq!(last.world.inventory, [BANANAS]);
    assert_eq!(
        last.world.zone_state().tile(rock, 1),
        None,
        "taken from the cell"
    );
}

/// Starts in every zone and plays random input. Checks that nothing panics, and prints
/// how often scripts used instructions that the engine does not have yet.
#[test]
#[ignore = "needs the original game files in binary/"]
fn every_zone_runs_with_random_input() {
    let game = load();
    let mut not_implemented = std::collections::BTreeMap::<u16, usize>::new();
    let (mut started, mut actions) = (0, 0);
    for zone in 0..u16::try_from(game.zones.len()).unwrap() {
        let script = InputScript::random(u64::from(zone), zone, 300);
        let Some(start) = GameState::new(&game, zone, script.seed) else {
            continue;
        };
        started += 1;
        for event in start
            .run(&game, script.per_tick())
            .iter()
            .flat_map(|tick| &tick.events)
        {
            match event {
                Event::NotImplemented { opcode } => {
                    *not_implemented.entry(*opcode).or_default() += 1;
                }
                Event::ActionStarted { .. } => actions += 1,
                _ => {}
            }
        }
    }
    println!("{started} zones, {actions} actions run, not implemented: {not_implemented:?}");
    assert!(started > 300);
}

/// Zone 8 has three huts. Their doors are under a door tile on the object layer, and the
/// bump scripts only play sound 8 (`NOGO.WAV`). The original game uses a door hotspot only
/// when the object layer of its cell is empty, so the hero stays outside. The set-up of
/// zone 8 does "roll random 3", and variant 3 opens a door; the random number 0 gives
/// variant 1 (0 % 3 + 1), where the doors stay closed.
#[test]
#[ignore = "needs the original game files in binary/"]
fn closed_hut_door_says_no_go() {
    const NOGO: u16 = 8;
    let game = load();
    let script =
        InputScript::parse("random sequence 0\nzone 8\n6 -\n4 right\n6 down\n2 left\n2 up\n")
            .unwrap();
    let start = script.start(&game).unwrap();
    let ticks = start.run(&game, script.per_tick());
    let events: Vec<&Event> = ticks.iter().flat_map(|tick| &tick.events).collect();
    assert!(events.contains(&&Event::Sound { sound: NOGO }));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Event::ChangedZone { .. }))
    );
    let last = &ticks.last().unwrap().state;
    assert_eq!(
        (last.world.zone, last.world.hero.position),
        (8, Position { x: 11, y: 14 })
    );
}
