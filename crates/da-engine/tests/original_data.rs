//! Checks with the original game files. They are not in the repository, so these tests
//! are ignored by default. Put the files in `binary/` and run `cargo test -- --ignored`.

use std::path::Path;

use da_engine::{Buttons, Direction, Event, GameState, Heading, Position, Step, World};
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

/// A cell of a world: (x, y, zone, kind).
type ZoneCell = (usize, usize, u16, u16);

/// The cells of the world of size 1 that the original made with seed 5 after its start
/// world.
const SIZE_1_CELLS: &[ZoneCell] = &[
    (2, 6, 259, 10),
    (3, 5, 139, 1),
    (3, 6, 137, 1),
    (4, 4, 23, 1),
    (4, 5, 334, 17),
    (4, 6, 9, 1),
    (5, 3, 150, 17),
    (5, 4, 120, 11),
    (5, 5, 360, 1),
    (5, 6, 322, 17),
    (5, 7, 359, 1),
    (5, 8, 68, 1),
    (5, 9, 96, 16),
    (6, 1, 95, 15),
    (6, 2, 240, 2),
    (6, 3, 118, 1),
    (6, 4, 77, 1),
    (6, 6, 143, 1),
    (6, 7, 1, 1),
    (7, 4, 101, 16),
    (7, 7, 32, 1),
];

/// The cells of the world of size 3, as [`SIZE_1_CELLS`].
const SIZE_3_CELLS: &[ZoneCell] = &[
    (0, 1, 351, 16),
    (0, 4, 8, 16),
    (1, 1, 143, 1),
    (1, 3, 193, 16),
    (1, 4, 329, 1),
    (1, 8, 133, 16),
    (2, 0, 57, 10),
    (2, 1, 359, 1),
    (2, 2, 204, 15),
    (2, 3, 44, 1),
    (2, 4, 31, 1),
    (2, 8, 125, 1),
    (3, 1, 216, 15),
    (3, 2, 136, 1),
    (3, 4, 53, 1),
    (3, 5, 32, 1),
    (3, 6, 302, 17),
    (3, 7, 41, 1),
    (3, 8, 145, 1),
    (3, 9, 167, 16),
    (4, 0, 176, 16),
    (4, 1, 46, 1),
    (4, 2, 164, 15),
    (4, 3, 38, 1),
    (4, 4, 77, 1),
    (4, 5, 97, 17),
    (4, 6, 185, 1),
    (4, 7, 218, 15),
    (4, 8, 67, 1),
    (4, 9, 35, 1),
    (5, 0, 18, 1),
    (5, 1, 89, 1),
    (5, 3, 170, 15),
    (5, 4, 120, 11),
    (5, 5, 360, 1),
    (5, 6, 26, 1),
    (5, 7, 327, 1),
    (5, 8, 111, 1),
    (5, 9, 126, 15),
    (6, 3, 20, 1),
    (6, 4, 321, 17),
    (6, 6, 12, 1),
    (7, 1, 139, 1),
    (7, 2, 118, 1),
    (7, 3, 93, 15),
    (7, 6, 45, 4),
    (8, 3, 37, 1),
    (8, 6, 349, 16),
];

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

/// A door in puts the item of each enabled item hotspot of the room on its empty object
/// layer before the first entry (`seg5:0x7AE`), for example item 1009 of `Ending1B`.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_door_in_puts_the_items_of_the_room_before_its_first_entry() {
    const OBJECT_LAYER: usize = 1;
    const ITEM_KINDS: [u32; 7] = [0, 1, 2, 5, 6, 7, 8];
    let game = load();
    let mut checked = 0;
    for (&zone, hotspots) in &game.hotspots {
        for door in hotspots.iter().filter(|h| h.kind == hotspot_kind::DOOR_IN) {
            let room = door.argument.unwrap();
            let items: Vec<(Position, u16)> = game
                .hotspots
                .get(&room)
                .into_iter()
                .flatten()
                .filter(|h| h.enabled == 1 && ITEM_KINDS.contains(&h.kind))
                .filter_map(|h| {
                    let at = Position {
                        x: usize::from(h.x),
                        y: usize::from(h.y),
                    };
                    let empty =
                        game.zones[usize::from(room)].cell(at.x, at.y)?[OBJECT_LAYER].is_none();
                    empty.then_some((at, h.argument?))
                })
                .collect();
            let position = Position {
                x: usize::from(door.x),
                y: usize::from(door.y),
            };
            if items.is_empty() {
                continue;
            }
            let Some((mut world, direction)) = in_front_of(&game, zone, position) else {
                continue;
            };
            world.walk(&game, direction.into(), 1, false);
            assert_eq!(world.zone, room);
            for (at, item) in items {
                assert_eq!(
                    world.zone_state().tile(at, OBJECT_LAYER),
                    Some(item),
                    "zone {room} at {at:?}"
                );
            }
            checked += 1;
        }
    }
    println!("checked {checked} doors");
    assert!(checked > 0);
}

mod generator {
    use da_engine::generator::{self, GeneratedWorld, History, Options, ZoneMemory};
    use da_formats::GameData;
    use da_formats::profile::Profile;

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
    /// it wrote to `DESKADV.INI`, and the cells in its memory: (x, y, zone, kind), and
    /// (x, y, gate, needed item, given item, character) for the cells with items.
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
        let cells: Vec<_> = cell_rows(&world)
            .into_iter()
            .map(|(x, y, zone, kind, ..)| (x, y, zone, kind))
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
        let items: Vec<_> = cell_rows(&world)
            .into_iter()
            .map(|(x, y, _, _, gate, needs, gives, character)| {
                (x, y, gate, needs, gives, character)
            })
            .filter(|&(_, _, gate, needs, gives, character)| {
                gate.is_some() || needs.is_some() || gives.is_some() || character.is_some()
            })
            .collect();
        assert_eq!(
            items,
            [
                (3, 1, None, Some(513), None, None),
                (4, 1, None, None, Some(513), None),
                (7, 1, None, Some(695), None, None),
                (5, 2, None, None, Some(695), None),
                (6, 3, None, None, Some(438), None),
                (9, 3, Some(3), Some(441), Some(518), Some(491)),
                (4, 4, None, None, Some(443), None),
                (9, 4, None, Some(513), None, None),
                (1, 5, Some(0), Some(1088), Some(644), None),
                (3, 5, None, Some(524), None, None),
                (4, 5, None, None, Some(524), None),
                (6, 5, None, None, Some(531), None),
                (4, 6, None, None, Some(359), None),
                (7, 6, None, Some(531), None, None),
                (8, 6, Some(1), Some(644), Some(509), None),
                (4, 7, None, Some(359), None, None),
                (4, 8, Some(2), Some(509), Some(441), Some(154)),
                (6, 9, None, Some(695), None, None),
                (8, 9, Some(4), Some(518), Some(456), None),
            ]
        );
    }

    /// The cells of a world: (x, y, zone, kind, gate, needed item, given item, character).
    type CellRow = (
        usize,
        usize,
        u16,
        u16,
        Option<usize>,
        Option<u16>,
        Option<u16>,
        Option<u16>,
    );

    fn cell_rows(world: &GeneratedWorld) -> Vec<CellRow> {
        world
            .cells
            .iter()
            .enumerate()
            .filter_map(|(index, cell)| {
                Some((
                    index % 10,
                    index / 10,
                    cell.zone?,
                    cell.kind?,
                    cell.gate,
                    cell.needed_item,
                    cell.given_item,
                    cell.hotspot_item,
                ))
            })
            .collect()
    }

    /// The original game made two worlds after its start world: A (seed 13034 for
    /// `srand`), then B. World B is made from the history and the zone changes that A
    /// left. The test compares B with the `DESKADV.INI` lines and the cells in the memory
    /// of the original. (B from fresh zone data is the same world, so this pair checks the
    /// history chain, not the zone changes.)
    #[test]
    #[ignore = "needs the original game files"]
    fn a_world_after_a_world_is_the_world_of_the_original() {
        let data = super::load();
        let mut zones = ZoneMemory::new(&data);
        let mut options = Options {
            world_size: 2,
            history: generator::History::from_profile(super::ORIGINAL_START_PROFILE),
            ..Options::default()
        };
        let first = generator::attempt(&data, &mut zones, &options, 13034).expect("world A");
        options.history = first.history;
        let second =
            generator::attempt(&data, &mut zones, &options, 2_030_595_980).expect("world B");
        let written: Vec<String> = second
            .history
            .profile_keys(second.seed, second.history_keys)
            .into_iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        assert_eq!(
            written,
            [
                "Hawaii0=2030595980,189,10,202,206,434,313,292,385,539,200,217,360",
                "Hawaii1=2030595980,189,7,315,285,411,333,524,511,276",
                "Wyoming0=2030595980,62,6,196,168,198,111,187,173",
            ]
        );
        assert_eq!(
            cell_rows(&second),
            [
                (0, 0, 144, 16, Some(0), Some(518), Some(1083), Some(459)),
                (1, 0, 36, 1, None, None, None, None),
                (2, 0, 359, 1, None, None, None, None),
                (3, 0, 17, 7, None, Some(531), None, None),
                (5, 2, 245, 10, Some(11), Some(528), Some(1048), None),
                (7, 2, 87, 17, None, None, Some(531), None),
                (8, 2, 118, 1, None, None, None, None),
                (9, 2, 11, 15, Some(6), Some(1039), Some(1125), None),
                (4, 3, 361, 1, None, None, None, None),
                (5, 3, 125, 1, None, None, None, None),
                (6, 3, 41, 1, None, None, None, None),
                (7, 3, 18, 1, None, None, None, None),
                (2, 4, 1, 1, None, None, None, None),
                (3, 4, 35, 1, None, None, None, None),
                (4, 4, 120, 11, None, None, None, None),
                (5, 4, 322, 17, None, None, Some(515), None),
                (7, 4, 124, 16, Some(10), Some(514), Some(528), Some(489)),
                (8, 4, 44, 1, None, None, None, None),
                (9, 4, 96, 16, Some(2), Some(540), Some(883), Some(534)),
                (3, 5, 89, 1, None, None, None, None),
                (4, 5, 335, 17, None, None, Some(443), None),
                (5, 5, 23, 1, None, None, None, None),
                (6, 5, 71, 1, None, None, None, None),
                (7, 5, 13, 6, None, Some(531), None, None),
                (2, 6, 103, 15, Some(9), Some(1042), Some(514), None),
                (3, 6, 46, 1, None, None, None, None),
                (4, 6, 358, 1, None, None, None, None),
                (5, 6, 143, 1, None, None, None, None),
                (6, 6, 16, 1, None, None, None, None),
                (0, 7, 126, 15, Some(3), Some(883), Some(516), None),
                (1, 7, 20, 1, None, None, None, None),
                (2, 7, 12, 1, None, None, None, None),
                (3, 7, 49, 1, None, None, None, None),
                (4, 7, 196, 16, Some(8), Some(524), Some(1042), Some(893)),
                (6, 7, 350, 16, Some(7), Some(1125), Some(524), Some(460)),
                (2, 8, 137, 1, None, None, None, None),
                (4, 8, 47, 1, None, None, None, None),
                (6, 8, 360, 1, None, None, None, None),
                (7, 8, 207, 1, None, None, None, None),
                (2, 9, 28, 16, Some(5), Some(455), Some(1039), Some(492)),
                (4, 9, 171, 16, Some(4), Some(516), Some(455), Some(491)),
                (6, 9, 55, 1, None, None, None, None),
                (7, 9, 222, 15, Some(1), Some(1083), Some(540), None),
            ]
        );
    }

    /// The original game failed with seed 797 (gdb wrote the seed into the state of its
    /// `rand`) and then made a world with seed 1. The world of seed 1 keeps the hotspot
    /// changes of the failed attempt. The test compares the `DESKADV.INI` lines (with the
    /// clock seed that the original wrote) and the hotspots of the zones that the failed
    /// attempt changed, from the memory of the original: (zone, kind, x, y, argument).
    #[test]
    #[ignore = "needs the original game files"]
    fn a_failed_attempt_leaves_its_hotspots_for_the_next_attempt() {
        let data = super::load();
        let mut zones = ZoneMemory::new(&data);
        let options = Options {
            world_size: 2,
            history: generator::History::from_profile(super::ORIGINAL_START_PROFILE),
            ..Options::default()
        };
        assert!(generator::attempt(&data, &mut zones, &options, 797).is_none());
        let world = generator::attempt(&data, &mut zones, &options, 1).expect("the world");
        let written: Vec<String> = world
            .history
            .profile_keys(1_054_636_890, world.history_keys)
            .into_iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        assert_eq!(
            written,
            [
                "Hawaii0=1054636890,74,10,253,254,147,148,131,427,325,269,102,157",
                "Hawaii1=1054636890,74,9,375,247,409,420,180,156,224,209,152",
                "Wyoming0=1054636890,225,5,359,331,361,274,330",
            ]
        );
        let hotspots: Vec<(u16, u32, u16, u16, Option<u16>)> = [182, 250, 334, 349, 365]
            .iter()
            .flat_map(|zone| {
                zones.hotspots[zone].iter().map(move |hotspot| {
                    (*zone, hotspot.kind, hotspot.x, hotspot.y, hotspot.argument)
                })
            })
            .collect();
        assert_eq!(
            hotspots,
            [
                (182, 1, 9, 7, Some(486)),
                (182, 0, 8, 7, None),
                (250, 10, 4, 8, None),
                (250, 7, 5, 0, None),
                (250, 0, 7, 1, Some(1048)),
                (334, 5, 9, 5, Some(443)),
                (334, 5, 13, 4, None),
                (334, 5, 7, 8, None),
                (334, 5, 4, 10, None),
                (334, 5, 12, 12, None),
                (349, 1, 12, 3, Some(533)),
                (349, 1, 12, 10, None),
                (365, 0, 13, 7, Some(528)),
                (365, 12, 13, 7, Some(357)),
            ]
        );
    }

    /// The zone and kind of the cells of a world, ordered by x, then y.
    fn zones_by_column(world: &GeneratedWorld) -> Vec<(usize, usize, u16, u16)> {
        let mut cells: Vec<_> = cell_rows(world)
            .into_iter()
            .map(|(x, y, zone, kind, ..)| (x, y, zone, kind))
            .collect();
        cells.sort_unstable();
        cells
    }

    /// The original game made worlds of size 1 and 3 with seed 5 after its start world (gdb
    /// changed the world size word `+0x109E` and the state of `rand`). The writer keeps
    /// the old `Hawaii1` of the start world when a world writes only `Hawaii0`, so the
    /// next world reads 3 more used zones (mistake of the original, in `History::write`).
    #[test]
    #[ignore = "needs the original game files"]
    fn the_world_sizes_1_and_3_are_the_worlds_of_the_original() {
        let data = super::load();
        let original: [(u16, i32, [&str; 3], &[super::ZoneCell]); 2] = [
            (
                1,
                -1_784_176_753,
                [
                    "Hawaii0=-1784176753,236,8,495,337,332,331,476,570,558,386",
                    "Hawaii1=-114236220,86,3,167,119,410",
                    "Wyoming0=-1784176753,7,5,141,113,143,56,22",
                ],
                super::SIZE_1_CELLS,
            ),
            (
                3,
                -1_581_896_512,
                [
                    "Hawaii0=-1581896512,149,10,206,500,365,242,313,342,282,367,353,157",
                    "Hawaii1=-1581896512,149,9,316,275,325,319,498,194,246,470,451",
                    "Wyoming0=-1581896512,223,5,357,329,359,272,328",
                ],
                super::SIZE_3_CELLS,
            ),
        ];
        for (world_size, clock_seed, original_keys, cells) in original {
            let mut profile = Profile::parse(super::ORIGINAL_START_PROFILE);
            let options = Options {
                world_size,
                history: History::read(&profile),
                ..Options::default()
            };
            let mut world = generator::attempt(&data, &mut ZoneMemory::new(&data), &options, 5)
                .expect("the world");
            assert_eq!(zones_by_column(&world), cells, "world size {world_size}");
            world.seed = clock_seed;
            History::write(&mut profile, &world);
            let text = format!("[GameData]\n{}\n", original_keys.join("\n"));
            assert_eq!(
                History::read(&profile),
                History::from_profile(&text),
                "world size {world_size}"
            );
        }
    }

    /// The original game in QEMU (2026-12-07) started with a `DESKADV.INI` without
    /// `[GameData]` and made a world with this clock seed (world size 2, no games won). It
    /// wrote these keys, and the generator writes the same text.
    #[test]
    #[ignore = "needs the original game files"]
    fn the_history_of_a_world_after_an_empty_history_is_the_text_of_the_original() {
        let data = super::load();
        let mut zones = ZoneMemory::new(&data);
        let world =
            generator::attempt(&data, &mut zones, &options(2), 1_229_314_317).expect("the world");
        let mut profile = Profile::parse("[OPTIONS]\r\nPlayMusic=0\r\n");
        History::write(&mut profile, &world);
        assert_eq!(
            profile.text(),
            "[OPTIONS]\r\n\
             PlayMusic=0\r\n\
             \r\n\
             [GameData]\r\n\
             Hawaii0=1229314317,32,10,211,212,345,397,382,244,173,381,39,125\r\n\
             Hawaii1=1229314317,32,4,40,129,354,124\r\n\
             Wyoming0=1229314317,149,2,283,258\r\n"
        );
    }

    /// The original game wrote 10 zones (size 1, seed 26) and 20 zones (size 2, seed 6)
    /// after its start world: 10 numbers in each key and no key with 0 numbers, so the old
    /// `Hawaii1` of the start world stays after the world of 10 zones.
    #[test]
    #[ignore = "needs the original game files"]
    fn a_count_of_10_or_20_writes_no_empty_key() {
        let data = super::load();
        let original = [
            (
                1,
                26,
                -1_906_982_916,
                [
                    "Hawaii0=-1906982916,166,10,479,337,181,310,350,339,251,486,271,244",
                    "Hawaii1=-114236220,86,3,167,119,410",
                    "Wyoming0=-1906982916,126,5,260,232,262,175,235",
                ],
            ),
            (
                2,
                6,
                736_210_471,
                [
                    "Hawaii0=736210471,199,10,399,400,512,421,292,425,549,207,403,564",
                    "Hawaii1=736210471,199,10,548,426,375,363,340,333,296,520,281,334",
                    "Wyoming0=736210471,198,5,332,304,334,247,307",
                ],
            ),
        ];
        for (world_size, seed, clock_seed, original_keys) in original {
            let mut profile = Profile::parse(super::ORIGINAL_START_PROFILE);
            let options = Options {
                world_size,
                history: History::read(&profile),
                ..Options::default()
            };
            let mut world = generator::attempt(&data, &mut ZoneMemory::new(&data), &options, seed)
                .expect("the world");
            world.seed = clock_seed;
            let written: Vec<String> = world
                .history
                .profile_keys(world.seed, world.history_keys)
                .into_iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect();
            let expected: Vec<&str> = original_keys
                .iter()
                .copied()
                .filter(|line| !line.starts_with("Hawaii1=-114236220"))
                .collect();
            assert_eq!(written, expected, "world size {world_size}");
            History::write(&mut profile, &world);
            for line in original_keys {
                let (key, value) = line.split_once('=').expect("a key");
                assert_eq!(
                    profile.string("GameData", key),
                    Some(value),
                    "world size {world_size}"
                );
            }
        }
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
    let text = |text: &str, x: i32, y: i32| MapClick::Text {
        text: text.to_owned(),
        anchor: da_engine::Point { x, y },
    };
    assert_eq!(click(3, 1), text("necesita un valioso...", 98, 56));
    assert_eq!(click(9, 3), text("necesita Máscara Demonio...", 266, 112));
    assert_eq!(click(5, 4), text("Lucasio", 154, 140));
    assert_eq!(click(3, 0), MapClick::Close);
}

/// The debug world: the hero walks right from the start zone into the goal zone, and the
/// goal cell is the only gate.
#[test]
#[ignore = "needs the original game files"]
fn the_debug_world_has_the_goal_zone_right_of_the_start() {
    use da_engine::generator::{self, CELLS, Options, ZoneMemory};
    let data = load();
    let mut zones = ZoneMemory::new(&data);
    let options = Options {
        world_size: 1,
        ..Options::default()
    };
    let world = generator::debug_world(&data, &mut zones, &options, 1).expect("a debug world");
    let start = world.center.index();
    let with_zone: Vec<usize> = (0..CELLS)
        .filter(|&index| world.cells[index].zone.is_some())
        .collect();
    assert_eq!(with_zone, [start, start + 1]);
    let goal = world.cells[start + 1];
    assert_eq!((goal.gate, goal.given_item), (Some(0), world.goal_item));
    assert_eq!(world.gate_puzzles.last(), Some(&Some(world.goal)));
    let mut state = GameState::start_world(&data, &world, &zones).expect("the start");
    let start_zone = state.world.zone;
    let mut zone_now = start_zone;
    for _ in 0..200 {
        state = state.step(&data, Buttons::RIGHT).state;
        if state.message.is_some() {
            state = state.step(&data, Buttons::ACTION).state;
        }
        zone_now = state.world.zone;
        if Some(zone_now) == goal.zone {
            break;
        }
    }
    assert_eq!(Some(zone_now), goal.zone, "from zone {start_zone}");
}

/// A new game marks its start cell visited before the hero can move, as the original: a
/// save of the QEMU snapshot `game-start` with no move has only the start cell visited
/// (2026-12-21).
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_new_game_has_only_its_start_cell_visited() {
    use da_engine::world_file;
    let data = load();
    let (world, zones) = original_world(&data);
    let mut state = GameState::start_world(&data, &world, &zones).expect("the start");
    while !world_file::can_save(&state) {
        state = state.step(&data, Buttons::NONE).state;
    }
    let map = state.world.map.as_ref().expect("a world map");
    let visited: Vec<_> = (0..map.cells.len())
        .filter(|&index| map.cells[index].visited)
        .collect();
    assert_eq!(visited, [map.current.index()]);
}

/// A world file of a game in play loads as the same game, and gives the same file again.
/// Bytes after the last field do not change the game, as in the original. (The world file that the original wrote at its start, `SAVEGAME.WLD` of the QEMU
/// snapshot `game-start`, also gives the same file again, except the play time: see
/// `docs/gaps.md`.)
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_saved_world_loads_as_the_same_game() {
    use da_engine::world_file;
    let data = load();
    let (world, zones) = original_world(&data);
    let mut state = GameState::start_world(&data, &world, &zones).expect("the start");
    let walk = [Buttons::RIGHT, Buttons::DOWN, Buttons::LEFT, Buttons::UP];
    for tick in 0..600 {
        state = state.step(&data, walk[(tick / 40) % walk.len()]).state;
        if state.message.is_some() {
            state = state.step(&data, Buttons::ACTION).state;
        }
    }
    for _ in 0..100 {
        if world_file::can_save(&state) {
            break;
        }
        state = state.step(&data, Buttons::NONE).state;
    }
    let saved = world_file::save(&state, &data).expect("a world file");
    let loaded = world_file::load(&saved, &data, state.random.clone()).expect("the game");
    assert_eq!(world_file::save(&loaded, &data).as_ref(), Some(&saved));
    let mut longer = saved.clone();
    longer.extend_from_slice(b"bytes after the last field");
    let loaded_longer = world_file::load(&longer, &data, state.random.clone()).expect("game");
    assert_eq!(
        world_file::save(&loaded_longer, &data).as_ref(),
        Some(&saved)
    );

    let (before, after) = (state.world.to_parts(), loaded.world.to_parts());
    assert_eq!(after.zone, before.zone);
    assert_eq!(after.hero.position, before.hero.position);
    assert_eq!(after.inventory, before.inventory);
    assert_eq!(after.health, before.health);
    assert_eq!(after.weapon, before.weapon);
    assert_eq!(loaded.world.doors_back(), state.world.doors_back());
    assert_eq!(after.zones[&after.zone], before.zones[&before.zone]);
    let cells = |parts: &da_engine::WorldParts| {
        parts.map.as_ref().expect("a map").cells.map(|cell| {
            (
                cell.zone,
                cell.kind,
                cell.needed_item,
                cell.given_item,
                cell.visited,
                cell.finished,
            )
        })
    };
    assert_eq!(cells(&after), cells(&before));
    let visited = cells(&before).iter().filter(|cell| cell.4).count();
    println!("zone {}, {visited} cells visited", before.zone);
    assert!(visited > 1, "the walk leaves the start cell");

    // The start frames of a loaded game run no entry checks (replay flag `+0x10C6`).
    assert!(loaded.replay);
    let mut started = loaded.clone();
    for _ in 0..20 {
        if !started.replay {
            break;
        }
        started = started.step(&data, Buttons::NONE).state;
    }
    assert!(
        !started.replay,
        "the end of the start frames clears the flag"
    );
    assert_eq!(started.world.hero.position, loaded.world.hero.position);
}

/// A diagonal step over an edge (the D-pad of the UI gives the diagonal heading) goes into
/// the zone on the side of that edge, and the edge slide goes toward that side. Before, the
/// slide took the diagonal heading: a step down and to the right over the bottom edge went
/// into the zone below and slid the picture to the right.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_diagonal_step_over_an_edge_slides_toward_that_edge() {
    let data = load();
    let (world, zones) = original_world(&data);
    let start = GameState::start_world(&data, &world, &zones).expect("the start");
    let map = start.world.map.clone().expect("a world map");
    let mut crossed = 0;
    for (index, cell) in map.cells.iter().enumerate() {
        let Some(zone) = cell.zone else { continue };
        let mut world = start.world.clone();
        if !world.enter(&data, zone, None) {
            continue;
        }
        let (width, height) = (world.current_zone().width, world.current_zone().height);
        let sides = [
            (Heading::DOWN, Heading::DOWN_RIGHT, (width / 2, height - 1)),
            (Heading::UP, Heading::UP_LEFT, (width / 2, 0)),
            (Heading::RIGHT, Heading::UP_RIGHT, (width - 1, height / 2)),
            (Heading::LEFT, Heading::DOWN_LEFT, (0, height / 2)),
        ];
        for (side, diagonal, (x, y)) in sides {
            let mut walker = world.clone();
            if let Some(map) = &mut walker.map {
                map.current = da_engine::generator::Point {
                    x: index % da_engine::generator::SIDE,
                    y: index / da_engine::generator::SIDE,
                };
            }
            walker.hero.position = Position { x, y };
            if let Step::CrossedEdge { side: went } = walker.walk(&data, diagonal, 1, false) {
                assert_eq!(went, side, "zone {zone}, diagonal {diagonal:?}");
                crossed += 1;
            }
        }
    }
    println!("{crossed} diagonal steps crossed an edge");
    assert!(crossed > 0, "no diagonal step crosses an edge");
}

/// A walk over the edge of the zone slides the play area in 18 steps of 50 ms inside
/// one tick (`seg4:0x47B8`): 16 pixels a step, the hero hidden in the new zone.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_walk_over_the_edge_slides_the_play_area() {
    let data = load();
    let (world, zones) = original_world(&data);
    let mut state = GameState::start_world(&data, &world, &zones).expect("the start");
    let walk = [Buttons::RIGHT, Buttons::DOWN, Buttons::LEFT, Buttons::UP];
    for tick in 0..600 {
        let outcome = state.step(&data, walk[(tick / 40) % walk.len()]);
        let slides: Vec<_> = outcome
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Wait { time, state } => state.edge_slide.map(|slide| (*time, slide)),
                _ => None,
            })
            .collect();
        if let Some(&(_, first)) = slides.first() {
            assert_eq!(
                slides
                    .iter()
                    .map(|(_, slide)| slide.step)
                    .collect::<Vec<_>>(),
                (1..=da_engine::EDGE_SLIDE_STEPS).collect::<Vec<_>>()
            );
            assert!(
                slides
                    .iter()
                    .all(|(time, _)| *time >= std::time::Duration::from_millis(50))
            );
            assert_ne!(first.from, outcome.state.world.zone);
            assert!(outcome.state.edge_slide.is_none());
            let Some(Event::Wait { state: shown, .. }) = outcome
                .events
                .iter()
                .find(|event| matches!(event, Event::Wait { state, .. } if state.edge_slide.is_some_and(|slide| slide.step == 9)))
            else {
                unreachable!()
            };
            let scene = da_engine::Scene::new(&data, shown);
            assert!(
                scene.sprites.is_empty(),
                "the hero is hidden in the new zone"
            );
            let slide = scene.slide.expect("the old picture");
            assert_eq!(slide.shift, 144);
            assert!(!slide.sprites.is_empty(), "the old picture has the hero");
            return;
        }
        state = outcome.state;
        if state.message.is_some() {
            state = state.step(&data, Buttons::ACTION).state;
        }
    }
    panic!("the walk crosses no edge");
}
