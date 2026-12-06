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

/// `DESKADV.INI` of the original game after the world that it makes at its start.
const ORIGINAL_START_PROFILE: &str = "[GameData]\r\n\
    Hawaii0=-114236220,86,10,156,97,282,189,450,438,170,247,440,310\r\n\
    Hawaii1=-114236220,86,3,167,119,410\r\n\
    Wyoming0=-114236220,251,4,385,357,387,300\r\n";

/// The seed of a world that the original game made after [`ORIGINAL_START_PROFILE`]
/// ("Nuevo Mundo", world size 2, no games won).
const ORIGINAL_SEED: i32 = 1_120_660_242;

/// The world of [`ORIGINAL_SEED`], made from fresh game data as the original did.
fn original_world(
    data: &GameData,
) -> (
    da_engine::generator::GeneratedWorld,
    da_engine::generator::ZoneMemory,
) {
    use da_engine::generator::{self, History, Options, ZoneMemory};
    let options = Options {
        world_size: 2,
        history: History::from_profile(ORIGINAL_START_PROFILE),
        ..Options::default()
    };
    let mut zones = ZoneMemory::new(data);
    let world = generator::attempt(data, &mut zones, &options, ORIGINAL_SEED).expect("the world");
    (world, zones)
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

    /// The original game in QEMU made this world (tools/qemu/README.md): the history that
    /// it wrote to `DESKADV.INI`, and the zone and kind of each cell in its memory
    /// (x, y, zone, kind).
    #[test]
    #[ignore = "needs the original game files"]
    fn the_seed_of_the_original_gives_its_world() {
        let data = super::load();
        let (world, _) = super::original_world(&data);
        let written: Vec<String> = world
            .history
            .profile_keys(world.seed, world.history_keys)
            .into_iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        assert_eq!(
            written,
            [
                "Hawaii0=1120660242,203,10,232,233,276,277,459,343,299,418,419,207",
                "Hawaii1=1120660242,203,9,286,237,538,524,319,294,290,312,225",
                "Wyoming0=1120660242,212,5,346,318,348,261,345",
            ]
        );
        let cells: Vec<(usize, usize, u16, u16)> = world
            .cells
            .iter()
            .enumerate()
            .filter_map(|(index, cell)| Some((index % 10, index / 10, cell.zone?, cell.kind?)))
            .collect();
        assert_eq!(
            cells,
            [
                (3, 0, 114, 1),
                (7, 0, 118, 1),
                (0, 1, 357, 1),
                (1, 1, 38, 1),
                (2, 1, 46, 1),
                (3, 1, 29, 6),
                (4, 1, 22, 17),
                (5, 1, 43, 1),
                (6, 1, 23, 1),
                (7, 1, 73, 6),
                (8, 1, 31, 1),
                (9, 1, 49, 1),
                (4, 2, 89, 1),
                (5, 2, 109, 17),
                (6, 2, 18, 1),
                (7, 2, 37, 1),
                (4, 3, 75, 1),
                (5, 3, 125, 1),
                (6, 3, 321, 17),
                (9, 3, 140, 16),
                (4, 4, 335, 17),
                (5, 4, 120, 11),
                (6, 4, 50, 1),
                (9, 4, 30, 7),
                (0, 5, 32, 1),
                (1, 5, 216, 15),
                (2, 5, 9, 1),
                (3, 5, 4, 5),
                (4, 5, 87, 17),
                (5, 5, 16, 1),
                (6, 5, 91, 17),
                (4, 6, 116, 17),
                (5, 6, 14, 1),
                (6, 6, 146, 1),
                (7, 6, 83, 4),
                (8, 6, 215, 15),
                (4, 7, 34, 3),
                (4, 8, 96, 16),
                (6, 9, 74, 7),
                (7, 9, 1, 1),
                (8, 9, 256, 10),
            ]
        );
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
    use da_engine::{GameState, OBJECT_LAYER, Position};

    /// The game starts in zone 120, the only kind 11 zone, at cell (11, 5), in front of its
    /// door at (11, 4). The game data does not change: the zone with the map gets the map
    /// on a hotspot when the hero enters it, and on the object layer when that cell was
    /// empty.
    #[test]
    #[ignore = "needs the original game files"]
    fn a_new_world_starts_in_the_center_zone_with_its_items() {
        let data = super::load();
        let (world, zones) = super::original_world(&data);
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
    let (world, zones) = original_world(&game);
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

/// The texts of a click on the map of the world of the original, with every cell visited.
/// The tunnel cell (3, 1) needs "Flauta de Jade", a valuable; the kind 16 cell (9, 3)
/// needs "Máscara Demonio"; the start cell (5, 4) is kind 11; a kind 1 cell closes the map.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_click_on_the_map_shows_the_text_of_the_cell() {
    use da_engine::map_view::{self, MapClick};
    let game = load();
    let (world, zones) = original_world(&game);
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
    assert_eq!(click(3, 1), text("necesita un valioso..."));
    assert_eq!(click(9, 3), text("necesita Máscara Demonio..."));
    assert_eq!(click(5, 4), text("Lucasio"));
    assert_eq!(click(3, 0), MapClick::Close);
}
