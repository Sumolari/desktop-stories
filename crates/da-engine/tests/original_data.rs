//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::path::Path;

use da_engine::{Buttons, Direction, Event, GameState, Position, Step, World};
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

mod generator {
    use da_engine::generator::{self, GeneratedWorld, Options, ZoneMemory};
    use da_formats::GameData;

    fn options(world_size: u16) -> Options {
        Options {
            world_size,
            ..Options::default()
        }
    }

    fn world(data: &GameData, world_size: u16, seed: i32) -> Option<GeneratedWorld> {
        generator::attempt(data, &mut ZoneMemory::new(data), &options(world_size), seed)
    }

    #[test]
    #[ignore = "needs the original game files"]
    fn the_same_seed_gives_the_same_world() {
        let data = super::load();
        let first = generator::generate(&data, &mut ZoneMemory::new(&data), &options(2), 1..);
        let second = generator::generate(&data, &mut ZoneMemory::new(&data), &options(2), 1..);
        assert!(first.is_some());
        assert_eq!(first, second);
    }

    /// The Rust generator gave this world for seed 1 when it was written. It is not
    /// compared with the original game (no Windows 3.1 runner here); the test finds
    /// changes of the generator.
    #[test]
    #[ignore = "needs the original game files"]
    fn seed_1_gives_the_recorded_world() {
        let data = super::load();
        let world = world(&data, 2, 1).unwrap();
        assert_eq!(world.goal, 111);
        assert_eq!(
            world.gate_puzzles,
            [45, 24, 114, 4, 69, 20, 128, 111].map(Some)
        );
        assert_eq!(world.cells[world.center.index()].zone, Some(120));
        assert_eq!(world.history_keys, [160, 166]);
    }

    #[test]
    #[ignore = "needs the original game files"]
    fn each_zone_has_the_kind_that_its_cell_asked_for_and_the_gates_lead_to_the_goal() {
        let data = super::load();
        let mut made = [0; 4];
        for world_size in 1..=3 {
            for seed in 1..=200 {
                let Some(world) = world(&data, world_size, seed) else {
                    continue;
                };
                made[usize::from(world_size)] += 1;
                for cell in world.cells.iter().filter(|cell| cell.has_zone_pointer) {
                    let zone = &data.zones[usize::from(cell.zone.unwrap())];
                    let asked = cell.kind.unwrap();
                    assert!(
                        zone.kind == asked || (asked == 17 && zone.kind == 18),
                        "seed {seed}: zone kind {} in a cell of kind {asked}",
                        zone.kind
                    );
                }
                let mut gates: Vec<_> = world
                    .cells
                    .iter()
                    .filter(|cell| cell.gate.is_some())
                    .collect();
                gates.sort_by_key(|cell| cell.gate);
                assert_eq!(gates.len() + 1, world.gate_puzzles.len(), "seed {seed}");
                for pair in gates.windows(2) {
                    assert_eq!(pair[0].given_item, pair[1].needed_item, "seed {seed}");
                }
                assert_eq!(
                    gates.last().unwrap().given_item,
                    world.goal_item,
                    "seed {seed}"
                );
            }
        }
        println!("worlds made from 200 seeds, by size: {:?}", &made[1..]);
        assert!(made[1..].iter().all(|&count| count > 0));
    }
}

mod world_start {
    use da_engine::generator::{self, Options, ZoneMemory};
    use da_engine::{GameState, OBJECT_LAYER, Position};

    /// The game starts in zone 120, the only kind 11 zone, at cell (11, 5), in front of its
    /// door at (11, 4). The game data does not change: the zone with the map gets the map
    /// on a hotspot when the hero enters it, and on the object layer when that cell was
    /// empty.
    #[test]
    #[ignore = "needs the original game files"]
    fn a_new_world_starts_in_the_center_zone_with_its_items() {
        let data = super::load();
        let mut zones = ZoneMemory::new(&data);
        let world = generator::generate(&data, &mut zones, &Options::default(), 1..).unwrap();
        let mut state = GameState::start_world(&data, &world, &zones).unwrap();
        assert_eq!(state.world.zone, 120);
        assert_eq!(state.world.hero.position, Position { x: 11, y: 5 });
        let map = state.world.map.as_ref().unwrap();
        assert_eq!(
            (map.seed, map.current, map.goal),
            (world.seed, world.center, world.goal)
        );
        assert_eq!(map.current_cell().zone, Some(120));
        assert_eq!(data.zones[120].cell(11, 5).unwrap()[OBJECT_LAYER], None);

        let map_zone = world
            .cells
            .iter()
            .find(|cell| cell.given_item == Some(443))
            .and_then(|cell| cell.zone)
            .unwrap();
        assert!(state.world.enter(&data, map_zone, None));
        let zone = state.world.zone_state();
        let hotspot = zone
            .hotspots
            .iter()
            .find(|hotspot| hotspot.argument == Some(443))
            .expect("the map is on a hotspot of its zone");
        let position = Position {
            x: usize::from(hotspot.x),
            y: usize::from(hotspot.y),
        };
        let before = data.zones[usize::from(map_zone)]
            .cell(position.x, position.y)
            .unwrap()[OBJECT_LAYER];
        assert_eq!(zone.tile(position, OBJECT_LAYER), before.or(Some(443)));
        assert!(
            data.hotspots[&map_zone]
                .iter()
                .all(|hotspot| hotspot.argument != Some(443))
        );
    }
}

/// The first hotspot of `kind` in `zone`, as a cell.
fn first_hotspot(game: &GameData, zone: u16, kind: u32) -> Position {
    let hotspot = game.hotspots[&zone]
        .iter()
        .find(|hotspot| hotspot.kind == kind)
        .expect("a tunnel hotspot");
    Position {
        x: usize::from(hotspot.x),
        y: usize::from(hotspot.y),
    }
}

/// World 1 has the tunnel `Tunnel4A` (zone 73) to `Tunnel4B` (zone 74). The hero who
/// stands on the tunnel hotspot of one end comes out on the tunnel hotspot of the other
/// end.
#[test]
#[ignore = "needs the original game files in binary/"]
fn standing_on_a_tunnel_hotspot_takes_the_hero_to_the_other_end() {
    const A: u16 = 73;
    const B: u16 = 74;
    let game = load();
    let mut zones = da_engine::generator::ZoneMemory::new(&game);
    let world = da_engine::generator::generate(
        &game,
        &mut zones,
        &da_engine::generator::Options::default(),
        1..,
    )
    .expect("world 1");
    let entrance = first_hotspot(&game, A, hotspot_kind::TUNNEL_ENTRANCE);
    let exit = first_hotspot(&game, B, hotspot_kind::TUNNEL_EXIT);
    for (from, at, to, comes_out) in [(A, entrance, B, exit), (B, exit, A, entrance)] {
        let mut state = GameState::start_world(&game, &world, &zones).expect("start");
        while state.script.is_some() || state.wait > 0 {
            state = state.step(&game, Buttons::NONE).state;
        }
        assert!(state.world.enter(&game, from, Some(at)));
        let tick = state.step(&game, Buttons::NONE);
        assert!(
            tick.events.contains(&Event::ChangedZone { from, to }),
            "zone {from} to {to}: {:?}",
            tick.events
        );
        assert_eq!(tick.state.world.hero.position, comes_out);
    }
}

/// The texts of a click on the map of world 1, with every cell visited. The tunnel cell
/// (6, 2) needs "Escudo Azteca", a valuable; the kind 16 cell (1, 2) needs "Collar"; the
/// start cell (4, 5) is kind 11; a kind 1 cell closes the map.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_click_on_the_map_shows_the_text_of_the_cell() {
    use da_engine::map_view::{self, MapClick};
    let game = load();
    let mut zones = da_engine::generator::ZoneMemory::new(&game);
    let world = da_engine::generator::generate(
        &game,
        &mut zones,
        &da_engine::generator::Options::default(),
        1..,
    )
    .expect("world 1");
    let mut state = GameState::start_world(&game, &world, &zones).expect("start");
    for cell in &mut state.world.map.as_mut().expect("a world map").cells {
        cell.visited = true;
    }
    let click = |x: i32, y: i32| {
        map_view::click(
            &game,
            &state.world,
            da_engine::Point {
                x: 4 + 28 * x + 14,
                y: 4 + 28 * y + 14,
            },
            false,
        )
    };
    let text = |text: &str| MapClick::Text(text.to_owned());
    assert_eq!(click(6, 2), text("necesita un valioso..."));
    assert_eq!(click(1, 2), text("necesita Collar..."));
    assert_eq!(click(4, 5), text("Lucasio"));
    assert_eq!(click(3, 0), MapClick::Close);
}
