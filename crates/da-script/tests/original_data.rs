//! Runs of input scripts with the original game files. They are not in the repository,
//! so these tests are ignored by default. Put the files in `binary/` and run
//! `cargo test -- --ignored`.

use std::path::Path;

use da_engine::{Command, Event, GameState, Heading, OBJECT_LAYER, Position, Random};
use da_formats::GameData;
use da_script::InputScript;

fn load() -> GameData {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../binary");
    let read = |name: &str| std::fs::read(root.join(name)).expect("original game file");
    GameData::from_bytes(&read("desktop.da_"), &read("deskadv.ex_")).expect("game data")
}

/// Zone 1: the set-up script makes one of five rocks pushable, by random choice. Pushing
/// it away and then standing still makes bananas (tile 1133) appear in its cell, under the
/// hero, who follows the rock: the original checks the cell under the hero only in the
/// standing mode. After a step back, bumping into them makes them blink, and the attack
/// button (Space) takes them. The first 11 ticks are the frames of the start zone.
/// With seed 6 the pushable rock is at (11, 10), right of the hero after two steps.
#[test]
#[ignore = "needs the original game files in binary/"]
fn pushing_the_right_rock_reveals_the_bananas() {
    const BANANAS: u16 = 1133;
    let game = load();
    let script = InputScript::parse(
        "seed 6\nzone 1\n12 -\n1 down\n1 right\n1 push+right\n1 -\n1 left\n1 right\n1 attack\n",
    )
    .unwrap();
    let start = script.start(&game).unwrap();
    let ticks = start.run(&game, script.commands());
    // The set-up runs at frame 5 of the start, in tick 6.
    assert_eq!(ticks[5].state.world.zone_state().random, 4);

    let rock = Position { x: 11, y: 10 };
    let pushed = ticks
        .iter()
        .position(|tick| {
            tick.events.contains(&Event::Pushed {
                from: rock,
                to: Position { x: 12, y: 10 },
            })
        })
        .unwrap();
    assert_eq!(ticks[pushed].state.world.hero.position, rock);
    assert_eq!(ticks[pushed].state.world.zone_state().tile(rock, 1), None);
    let stood = &ticks[pushed + 1].state;
    assert_eq!(stood.world.zone_state().tile(rock, 1), Some(BANANAS));
    assert_eq!(stood.world.inventory, []);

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
            .run(&game, script.commands())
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
        InputScript::parse("random sequence 0\nzone 8\n12 -\n4 right\n6 down\n2 left\n2 up\n")
            .unwrap();
    let start = script.start(&game).unwrap();
    let ticks = start.run(&game, script.commands());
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

/// Zone 251 has no placed characters, and one step up from the start cell goes through a
/// door into zone 275. In zones with enemies, the enemies stand still in the engine, so
/// they can block a door that the original opens when they move. The first 11 ticks are
/// the frames of the start zone, so the hero walks from tick 12.
const THROUGH_A_DOOR: &str = "seed 1
zone 251
11 -
1 up
12 -
";

#[test]
#[ignore = "needs the original game files in binary/"]
fn scripted_walk_goes_through_a_door() {
    let game = load();
    let script = InputScript::parse(THROUGH_A_DOOR).unwrap();
    let start = script.start(&game).unwrap();
    assert_eq!(start.world.hero.position, Position { x: 8, y: 8 });

    let ticks = start.run(&game, script.commands());
    let entered: Vec<(u64, Event)> = ticks
        .iter()
        .flat_map(|tick| {
            tick.events
                .iter()
                .map(|event| (tick.state.tick, event.clone()))
        })
        .filter(|(_, event)| matches!(event, Event::ChangedZone { .. }))
        .collect();
    assert_eq!(entered, [(12, Event::ChangedZone { from: 251, to: 275 })]);
    let last = &ticks.last().unwrap().state;
    assert_eq!(
        (last.world.zone, last.world.hero.position),
        (275, Position { x: 4, y: 8 })
    );
}

/// A script can start in a generated world: the center zone is always zone 120, with the
/// hero at (11, 5), and one step up goes through its door at (11, 4) into zone 108, at
/// (4, 8). The original game in QEMU starts the hero at pixel (352, 160) and puts it at
/// pixel (128, 256) of zone 108 after the door.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_world_script_starts_in_the_center_zone() {
    let game = load();
    let script = InputScript::parse("world 1\n15 -\n1 up\n").unwrap();
    let start = script.start(&game).unwrap();
    assert_eq!(start.world.zone, 120);
    assert_eq!(start.world.hero.position, Position { x: 11, y: 5 });
    let end = start.run(&game, script.commands()).pop().unwrap().state;
    assert_eq!(end.world.zone, 108);
    assert_eq!(end.world.hero.position, Position { x: 4, y: 8 });
}

/// Runs `script` and returns its outcomes.
fn run(game: &GameData, script: &str) -> Vec<da_engine::Outcome> {
    let script = InputScript::parse(script).unwrap();
    script.start(game).unwrap().run(game, script.commands())
}

/// The outcomes of the ticks of `script`, without the outcomes of its `mouse` lines.
fn tick_outcomes(game: &GameData, script: &str) -> Vec<da_engine::Outcome> {
    run(game, script)
        .into_iter()
        .filter(|outcome| matches!(outcome.command, Command::Tick(_)))
        .collect()
}

/// `NOGO.WAV`, which the original plays when the hero cannot go over an edge.
const NO_GO_SOUND: u16 = 8;

/// In the world of seed 1, the cell to the left of the center (4, 5) holds zone 16. After
/// 11 steps to the left the hero is on the left edge of zone 120; the next step goes into
/// zone 16, on its right edge in the same row, and that cell becomes the current visited
/// cell.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_walk_over_the_left_edge_goes_into_the_next_world_cell() {
    let game = load();
    let outcomes = run(&game, "world 1\n15 -\n12 left\n");
    let last = outcomes.last().unwrap();
    assert!(
        last.events
            .contains(&Event::ChangedZone { from: 120, to: 16 })
    );
    assert_eq!(last.state.world.zone, 16);
    assert_eq!(last.state.world.hero.position, Position { x: 17, y: 5 });
    let map = last.state.world.map.as_ref().unwrap();
    assert_eq!(map.current, da_engine::generator::Point { x: 3, y: 5 });
    assert!(map.current_cell().visited);
}

/// In the world of seed 2, the cell to the right of the center has no zone, so a step over
/// the right edge of zone 120 plays `NOGO.WAV`, and the hero stays.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_walk_over_an_edge_to_a_cell_without_a_zone_says_no_go() {
    let game = load();
    let outcomes = run(&game, "world 2\n15 -\n7 right\n");
    let last = outcomes.last().unwrap();
    assert!(last.events.contains(&Event::Sound { sound: NO_GO_SOUND }));
    assert_eq!(last.state.world.zone, 120);
    assert_eq!(last.state.world.hero.position, Position { x: 17, y: 5 });
}

/// Zone 108, behind the door of zone 120, is a room (kind 8). The door puts the hero on its
/// bottom row, and a step down out of a room plays `NOGO.WAV`.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_walk_out_of_a_room_says_no_go() {
    let game = load();
    let outcomes = run(&game, "world 1\n15 -\n1 up\n15 -\n1 down\n");
    let last = outcomes.last().unwrap();
    assert!(last.events.contains(&Event::Sound { sound: NO_GO_SOUND }));
    assert_eq!(last.state.world.zone, 108);
    assert_eq!(last.state.world.hero.position, Position { x: 4, y: 8 });
}

/// In zone 120 the object at (13, 7) blocks a step to the right from (12, 7), and the cell
/// above it is empty: after the bump check the hero steps up and to the right, onto
/// (13, 6), and keeps its direction. The next step goes right again. The original game in
/// QEMU makes the same steps.
#[test]
#[ignore = "needs the original game files in binary/"]
fn a_bump_into_an_object_steps_the_hero_around_it() {
    let game = load();
    let outcomes = run(&game, "world 1\n15 -\n2 down\n2 -\n3 right\n");
    let cells: Vec<Position> = outcomes[outcomes.len() - 3..]
        .iter()
        .map(|outcome| outcome.state.world.hero.position)
        .collect();
    assert_eq!(
        cells,
        [
            Position { x: 12, y: 7 },
            Position { x: 13, y: 6 },
            Position { x: 14, y: 6 }
        ]
    );
    let hero = &outcomes[outcomes.len() - 2].state.world.hero;
    assert_eq!(hero.heading, Heading::RIGHT);
    assert_eq!(hero.pose.heading, Heading::RIGHT);
}

/// A walk in the world that the original made after its start world (seed 1120660242,
/// with the history of its start `DESKADV.INI`): left over the edge of zone 120 into
/// zone 335, where three enemies walk and one hits the hero, then down, left and up over
/// the top edge. Recorded in QEMU tick by tick: the hero cell and the state of the C
/// library `rand()` at the start of each tick, from tick 1, and again at each change. The
/// original read the clock for the side of the move check, and it counted the character
/// ticks from the program start; for the record, both were set as the engine has them
/// (an even clock, and 4 counted ticks at tick 0).
const ORIGINAL_WALK: &str = "world 1120660242
used-zones 70 11 196 103 364 352 84 161 354 224 81 33 324
recent-goals 134 106 136 49
15 -
3 -
38 left
5 -
15 down
5 -
25 left
5 -
30 up
3 -
";

const ORIGINAL_WALK_TICKS: &[(usize, usize, usize, u32)] = &[
    (1, 11, 5, 4_250_292_570),
    (4, 10, 5, 4_250_292_570),
    (5, 9, 5, 4_250_292_570),
    (6, 8, 5, 4_250_292_570),
    (7, 7, 5, 4_250_292_570),
    (8, 6, 5, 4_250_292_570),
    (9, 5, 5, 4_250_292_570),
    (10, 4, 5, 4_250_292_570),
    (11, 3, 5, 4_250_292_570),
    (12, 2, 5, 4_250_292_570),
    (13, 1, 5, 4_250_292_570),
    (14, 0, 5, 4_250_292_570),
    (15, 17, 5, 4_250_292_570),
    (16, 16, 5, 4_250_292_570),
    (17, 15, 4, 1_033_350_824),
    (18, 14, 4, 1_033_350_824),
    (19, 14, 4, 486_437_318),
    (21, 14, 4, 1_928_438_324),
    (23, 14, 4, 3_057_228_658),
    (25, 14, 4, 1_713_827_072),
    (27, 14, 4, 2_873_506_398),
    (29, 14, 4, 2_157_517_580),
    (31, 14, 4, 931_920_522),
    (33, 14, 4, 941_684_824),
    (35, 14, 4, 1_275_578_358),
    (37, 14, 4, 3_734_671_588),
    (39, 14, 4, 2_684_893_917),
    (41, 14, 4, 2_238_301_354),
    (43, 14, 4, 2_382_882_585),
    (45, 14, 4, 401_302_460),
    (47, 14, 4, 942_166_275),
    (49, 14, 4, 3_019_306_504),
    (51, 14, 4, 4_088_947_423),
    (53, 14, 5, 1_060_434_836),
    (55, 14, 5, 3_429_655_885),
    (57, 14, 6, 2_948_692_442),
    (58, 14, 7, 2_948_692_442),
    (59, 13, 8, 4_050_037_385),
    (60, 14, 9, 4_050_037_385),
    (61, 14, 10, 3_070_848_383),
    (63, 14, 10, 1_749_773_317),
    (65, 14, 10, 4_146_956_187),
    (67, 13, 10, 1_799_742_913),
    (69, 13, 10, 1_662_603_255),
    (71, 13, 10, 3_902_641_085),
    (73, 13, 10, 2_373_771_923),
    (75, 13, 10, 2_482_123_257),
    (77, 13, 10, 4_015_430_511),
    (79, 13, 10, 3_015_162_997),
    (81, 13, 10, 772_740_747),
    (83, 13, 10, 3_874_647_857),
    (85, 13, 10, 1_339_371_495),
    (87, 13, 10, 1_597_163_053),
    (89, 13, 10, 4_198_105_987),
    (91, 13, 10, 1_255_243_113),
    (93, 13, 10, 386_723_167),
    (95, 13, 10, 1_802_211_557),
    (97, 14, 9, 2_071_431_547),
    (98, 13, 8, 2_071_431_547),
    (99, 13, 7, 345_914_529),
    (100, 13, 6, 345_914_529),
    (101, 12, 5, 1_834_595_287),
    (102, 12, 4, 1_834_595_287),
    (103, 12, 3, 251_853_981),
    (104, 12, 2, 251_853_981),
    (105, 12, 1, 585_468_019),
    (106, 12, 0, 585_468_019),
    (107, 12, 17, 460_033_241),
    (108, 12, 16, 460_033_241),
    (109, 12, 15, 460_033_241),
];

/// The last tick of [`ORIGINAL_WALK_TICKS`].
const ORIGINAL_WALK_LAST_TICK: usize = 129;
/// The ticks of the script before tick 1 of the record: the original was at tick 0
/// when the engine is at tick 15.
const ORIGINAL_WALK_OFFSET: usize = 15;

/// A tick of the original, the health level and points, and the enemy cells.
type EnemyTick = (usize, i16, i16, &'static [(usize, usize)]);

/// Health (level, points) and the cells of the enemies of the current zone in the same record,
/// at each tick where one of them changes. The original tick ends at 128 in this record.
const ORIGINAL_WALK_ENEMIES: &[EnemyTick] = &[
    (1, 1, 1, &[]),
    (15, 1, 1, &[(7, 14), (11, 7), (5, 7)]),
    (17, 1, 1, &[(7, 14), (12, 7), (4, 8)]),
    (19, 1, 1, &[(7, 13), (13, 8), (5, 7)]),
    (21, 1, 1, &[(7, 12), (14, 7), (6, 7)]),
    (23, 1, 1, &[(7, 11), (14, 6), (7, 7)]),
    (25, 1, 1, &[(7, 12), (14, 7), (7, 8)]),
    (27, 1, 1, &[(7, 12), (13, 8), (7, 9)]),
    (29, 1, 1, &[(7, 13), (14, 7), (7, 8)]),
    (31, 1, 1, &[(8, 14), (15, 6), (7, 9)]),
    (33, 1, 1, &[(7, 14), (16, 5), (8, 9)]),
    (35, 1, 1, &[(7, 13), (16, 4), (9, 9)]),
    (37, 1, 1, &[(7, 12), (15, 4), (8, 9)]),
    (39, 1, 2, &[(7, 13), (15, 4), (9, 9)]),
    (41, 1, 2, &[(7, 12), (14, 5), (9, 9)]),
    (43, 1, 3, &[(7, 12), (14, 5), (8, 8)]),
    (45, 1, 4, &[(7, 11), (14, 5), (7, 7)]),
    (47, 1, 6, &[(7, 11), (14, 5), (8, 7)]),
    (48, 1, 7, &[(7, 11), (14, 5), (8, 7)]),
    (49, 1, 9, &[(7, 12), (14, 5), (9, 6)]),
    (50, 1, 10, &[(7, 12), (14, 5), (9, 6)]),
    (51, 1, 12, &[(7, 13), (14, 5), (10, 7)]),
    (52, 1, 13, &[(7, 13), (14, 5), (10, 7)]),
    (53, 1, 13, &[(7, 12), (14, 6), (11, 7)]),
    (54, 1, 14, &[(7, 12), (14, 6), (11, 7)]),
    (55, 1, 16, &[(7, 13), (14, 6), (12, 7)]),
    (56, 1, 17, &[(7, 13), (14, 6), (12, 7)]),
    (57, 1, 17, &[(7, 12), (15, 6), (11, 6)]),
    (59, 1, 18, &[(7, 12), (15, 6), (10, 7)]),
    (61, 1, 18, &[(7, 12), (14, 6), (9, 7)]),
    (63, 1, 18, &[(7, 11), (15, 7), (8, 8)]),
    (65, 1, 18, &[(7, 12), (16, 7), (9, 9)]),
    (67, 1, 18, &[(7, 13), (15, 7), (8, 9)]),
    (69, 1, 18, &[(7, 12), (15, 7), (7, 9)]),
    (71, 1, 18, &[(7, 12), (15, 7), (7, 8)]),
    (73, 1, 18, &[(7, 12), (15, 7), (7, 9)]),
    (75, 1, 18, &[(7, 12), (14, 7), (7, 8)]),
    (77, 1, 18, &[(7, 13), (15, 7), (8, 9)]),
    (79, 1, 18, &[(7, 12), (15, 6), (8, 8)]),
    (81, 1, 18, &[(7, 12), (16, 6), (7, 8)]),
    (83, 1, 18, &[(7, 11), (17, 5), (8, 9)]),
    (85, 1, 18, &[(7, 11), (17, 5), (7, 9)]),
    (87, 1, 18, &[(7, 10), (16, 6), (7, 9)]),
    (89, 1, 18, &[(7, 10), (17, 5), (7, 8)]),
    (91, 1, 18, &[(7, 9), (16, 6), (7, 7)]),
    (93, 1, 18, &[(8, 9), (16, 5), (7, 8)]),
    (95, 1, 18, &[(8, 8), (16, 4), (8, 7)]),
    (97, 1, 18, &[(7, 9), (17, 4), (7, 8)]),
    (99, 1, 18, &[(7, 10), (16, 4), (8, 8)]),
    (101, 1, 18, &[(7, 11), (16, 3), (8, 7)]),
    (103, 1, 18, &[(7, 10), (17, 3), (7, 8)]),
    (105, 1, 18, &[(7, 9), (17, 2), (8, 9)]),
    (107, 1, 18, &[]),
];

/// The last tick of [`ORIGINAL_WALK_ENEMIES`].
const ORIGINAL_WALK_ENEMIES_LAST_TICK: usize = 128;

#[test]
#[ignore = "needs the original game files in binary/"]
fn a_walk_with_enemies_is_the_walk_of_the_original() {
    check_walk(ORIGINAL_WALK, ORIGINAL_WALK_TICKS, ORIGINAL_WALK_LAST_TICK);
}

/// Compares the hero cell and the state of the C library `rand()` with `expected` (tick,
/// x, y, state, at each change), from original tick 1 to `last_tick`.
fn check_walk(script: &str, expected: &[(usize, usize, usize, u32)], last_tick: usize) {
    let game = load();
    let outcomes = tick_outcomes(&game, script);
    let mut expected = expected.iter().peekable();
    let mut now = (0, 0, 0);
    for tick in 1..=last_tick {
        if let Some(&(_, x, y, random)) = expected.next_if(|entry| entry.0 == tick) {
            now = (x, y, random);
        }
        let state = &outcomes[tick + ORIGINAL_WALK_OFFSET - 1].state;
        let Random::CLibrary(random) = &state.random else {
            panic!("a world uses the C library rand()");
        };
        assert_eq!(
            (
                state.world.hero.position.x,
                state.world.hero.position.y,
                random.state()
            ),
            now,
            "tick {tick}"
        );
    }
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_enemies_and_the_health_in_a_walk_are_those_of_the_original() {
    check_enemies(
        ORIGINAL_WALK,
        ORIGINAL_WALK_ENEMIES,
        ORIGINAL_WALK_ENEMIES_LAST_TICK,
    );
}

/// Compares the health and the cells of the living enemies of the current zone with
/// `expected`, from original tick 1 to `last_tick`.
fn check_enemies(script: &str, expected: &[EnemyTick], last_tick: usize) {
    let game = load();
    let outcomes = run(&game, script);
    let mut expected = expected.iter().peekable();
    let mut now = (0, 0, Vec::new());
    for tick in 1..=last_tick {
        if let Some(&(_, level, points, cells)) = expected.next_if(|entry| entry.0 == tick) {
            now = (level, points, cells.to_vec());
        }
        let world = &outcomes[tick + ORIGINAL_WALK_OFFSET - 1].state.world;
        let cells = world
            .zone_state()
            .characters
            .iter()
            .filter(|placed| placed.character.is_some())
            .map(|placed| (placed.position.x, placed.position.y))
            .collect();
        assert_eq!(
            (world.health.level, world.health.points, cells),
            now,
            "tick {tick}"
        );
    }
}

/// A walk to the pushable object (tile 873) at (14, 11) of the start zone of the world of
/// [`ORIGINAL_WALK`], three pushes to the right until the object is at the edge, a bump
/// into it there, three pulls back to the left and a walk up, recorded in the original.
const ORIGINAL_PUSH: &str = "world 1120660242
used-zones 70 11 196 103 364 352 84 161 354 224 81 33 324
recent-goals 134 106 136 49
15 -
3 -
6 down
2 -
2 right
2 -
1 push
7 push+right
4 push
3 push+left
2 push
2 -
3 up
3 -
";

/// The tile that can be pushed in [`ORIGINAL_PUSH`].
const PUSHED_TILE: u16 = 873;

/// The original tick, the hero cell and the column of [`PUSHED_TILE`] in row 11, at each
/// tick where one of them changes, until tick 39.
const ORIGINAL_PUSH_TICKS: &[(usize, usize, usize, usize)] = &[
    (1, 11, 5, 14),
    (4, 11, 6, 14),
    (5, 11, 7, 14),
    (6, 11, 8, 14),
    (7, 11, 9, 14),
    (8, 11, 10, 14),
    (9, 11, 11, 14),
    (12, 12, 11, 14),
    (13, 13, 11, 14),
    (17, 14, 11, 15),
    (18, 15, 11, 16),
    (19, 16, 11, 17),
    (28, 15, 11, 16),
    (29, 14, 11, 15),
    (30, 13, 11, 14),
    (35, 12, 10, 14),
    (36, 12, 9, 14),
    (37, 11, 8, 14),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn a_push_and_a_pull_are_those_of_the_original() {
    let game = load();
    let outcomes = run(&game, ORIGINAL_PUSH);
    let mut expected = ORIGINAL_PUSH_TICKS.iter().peekable();
    let mut now = (0, 0, 0);
    for tick in 1..=39 {
        if let Some(&(_, x, y, column)) = expected.next_if(|entry| entry.0 == tick) {
            now = (x, y, column);
        }
        let world = &outcomes[tick + ORIGINAL_WALK_OFFSET - 1].state.world;
        let columns: Vec<usize> = (0..18)
            .filter(|&x| {
                world.zone_state().tile(Position { x, y: 11 }, OBJECT_LAYER) == Some(PUSHED_TILE)
            })
            .collect();
        assert_eq!(
            (world.hero.position.x, world.hero.position.y, columns),
            (now.0, now.1, vec![now.2]),
            "tick {tick}"
        );
    }
}

/// With the whip, the walk of [`ORIGINAL_WALK`] into zone 335, one tick of Down to face the
/// enemy below the hero, and the attack key held: the first swing kills the enemy at tick 44.
/// In the original, the record equips the whip at tick 0 (game `+0xC2E` and `+0xC32`).
const ORIGINAL_ATTACK: &str = "world 1120660242
weapon 449
used-zones 70 11 196 103 364 352 84 161 354 224 81 33 324
recent-goals 134 106 136 49
15 -
3 -
16 left
21 -
1 down
1 -
19 attack
3 -
";

/// Health and the cells of the living enemies in [`ORIGINAL_ATTACK`], as in
/// [`ORIGINAL_WALK_ENEMIES`].
const ORIGINAL_ATTACK_ENEMIES: &[EnemyTick] = &[
    (1, 1, 1, &[]),
    (15, 1, 1, &[(7, 14), (11, 7), (5, 7)]),
    (17, 1, 1, &[(7, 14), (12, 7), (4, 8)]),
    (19, 1, 1, &[(7, 13), (13, 8), (5, 7)]),
    (21, 1, 1, &[(7, 12), (14, 7), (6, 7)]),
    (23, 1, 1, &[(7, 11), (14, 6), (7, 7)]),
    (25, 1, 1, &[(7, 12), (14, 7), (7, 8)]),
    (27, 1, 1, &[(7, 12), (13, 8), (7, 9)]),
    (29, 1, 1, &[(7, 13), (14, 7), (7, 8)]),
    (31, 1, 1, &[(8, 14), (15, 6), (7, 9)]),
    (33, 1, 1, &[(7, 14), (16, 5), (8, 9)]),
    (35, 1, 1, &[(7, 13), (16, 4), (9, 9)]),
    (37, 1, 1, &[(7, 12), (15, 4), (8, 9)]),
    (39, 1, 2, &[(7, 13), (15, 4), (9, 9)]),
    (41, 1, 3, &[(7, 12), (14, 5), (9, 9)]),
    (43, 1, 4, &[(7, 12), (14, 5), (8, 8)]),
    (44, 1, 4, &[(7, 12), (8, 8)]),
    (45, 1, 4, &[(7, 11), (9, 7)]),
    (47, 1, 4, &[(7, 12), (8, 8)]),
    (49, 1, 4, &[(7, 11), (9, 9)]),
    (51, 1, 4, &[(7, 11), (8, 9)]),
    (53, 1, 4, &[(7, 11), (9, 9)]),
    (55, 1, 4, &[(7, 12), (8, 9)]),
    (57, 1, 4, &[(7, 11), (9, 9)]),
    (59, 1, 4, &[(7, 10), (9, 9)]),
    (61, 1, 4, &[(8, 9), (10, 8)]),
    (63, 1, 4, &[(8, 8), (11, 8)]),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn an_attack_with_the_whip_is_that_of_the_original() {
    check_enemies(ORIGINAL_ATTACK, ORIGINAL_ATTACK_ENEMIES, 63);
}

/// With the whip, a walk down into zone 16 (below the start zone), one tick of Left to face
/// the bandit (character 12, health 8) at (10, 4), and the attack key held. The bandits shoot
/// the hero; the whip adds 2 damage to the bandit in each hit, and the fourth hit kills it at
/// tick 37. In the original, the record equips the whip at tick 0, as in [`ORIGINAL_ATTACK`].
const ORIGINAL_FIGHT: &str = "world 1120660242
weapon 449
used-zones 70 11 196 103 364 352 84 161 354 224 81 33 324
recent-goals 134 106 136 49
15 -
3 -
17 down
1 -
1 left
1 -
33 attack
8 -
";

/// A living enemy: its cell, its damage, and the cell and ticks of its shot (all 0 when it
/// has no shot).
type Fighter = (usize, usize, u16, usize, usize, u16);

/// A tick of the original, the health level and points, and the living enemies.
type FightTick = (usize, i16, i16, &'static [Fighter]);

/// [`ORIGINAL_FIGHT`] in the original, at each tick where a value changes, until tick 63.
const ORIGINAL_FIGHT_TICKS: &[FightTick] = &[
    (1, 1, 1, &[]),
    (
        16,
        1,
        1,
        &[
            (8, 6, 0, 0, 0, 0),
            (14, 2, 0, 0, 0, 0),
            (3, 15, 0, 0, 0, 0),
            (2, 3, 0, 0, 0, 0),
            (15, 14, 0, 0, 0, 0),
        ],
    ),
    (
        17,
        1,
        1,
        &[
            (9, 5, 0, 0, 0, 0),
            (14, 3, 0, 14, 2, 0),
            (4, 15, 0, 0, 0, 0),
            (1, 4, 0, 0, 0, 0),
            (15, 13, 0, 0, 0, 0),
        ],
    ),
    (
        18,
        1,
        1,
        &[
            (9, 5, 0, 0, 0, 0),
            (14, 3, 0, 14, 3, 0),
            (4, 15, 0, 0, 0, 0),
            (1, 4, 0, 0, 0, 0),
            (15, 13, 0, 0, 0, 0),
        ],
    ),
    (
        19,
        1,
        1,
        &[
            (10, 4, 0, 9, 5, 0),
            (15, 4, 0, 14, 3, 0),
            (5, 14, 0, 0, 0, 0),
            (0, 3, 0, 0, 0, 0),
            (16, 12, 0, 0, 0, 0),
        ],
    ),
    (
        20,
        1,
        1,
        &[
            (10, 4, 0, 10, 4, 0),
            (15, 4, 0, 14, 3, 0),
            (5, 14, 0, 0, 0, 0),
            (0, 3, 0, 0, 0, 0),
            (16, 12, 0, 0, 0, 0),
        ],
    ),
    (
        21,
        1,
        3,
        &[
            (10, 4, 0, 10, 4, 0),
            (14, 4, 0, 14, 3, 0),
            (4, 14, 0, 0, 0, 0),
            (0, 3, 0, 0, 0, 0),
            (15, 12, 0, 0, 0, 0),
        ],
    ),
    (
        22,
        1,
        5,
        &[
            (10, 4, 0, 10, 4, 0),
            (14, 4, 0, 13, 4, 1),
            (4, 14, 0, 0, 0, 0),
            (0, 3, 0, 0, 0, 0),
            (15, 12, 0, 0, 0, 0),
        ],
    ),
    (
        23,
        1,
        5,
        &[
            (9, 5, 0, 10, 4, 0),
            (15, 4, 0, 12, 4, 2),
            (3, 13, 0, 0, 0, 0),
            (1, 3, 0, 0, 0, 0),
            (16, 12, 0, 0, 0, 0),
        ],
    ),
    (
        24,
        1,
        6,
        &[
            (9, 5, 0, 9, 5, 0),
            (15, 4, 0, 15, 4, 0),
            (3, 13, 0, 0, 0, 0),
            (1, 3, 0, 0, 0, 0),
            (16, 12, 0, 0, 0, 0),
        ],
    ),
    (
        25,
        1,
        6,
        &[
            (10, 4, 2, 9, 5, 0),
            (15, 3, 0, 15, 4, 0),
            (4, 14, 0, 0, 0, 0),
            (2, 2, 0, 0, 0, 0),
            (16, 13, 0, 0, 0, 0),
        ],
    ),
    (
        26,
        1,
        6,
        &[
            (10, 4, 2, 10, 4, 0),
            (15, 3, 0, 15, 4, 0),
            (4, 14, 0, 0, 0, 0),
            (2, 2, 0, 0, 0, 0),
            (16, 13, 0, 0, 0, 0),
        ],
    ),
    (
        27,
        1,
        6,
        &[
            (9, 5, 2, 10, 4, 0),
            (14, 4, 0, 15, 4, 0),
            (4, 15, 0, 0, 0, 0),
            (1, 2, 0, 0, 0, 0),
            (15, 14, 0, 0, 0, 0),
        ],
    ),
    (
        28,
        1,
        6,
        &[
            (9, 5, 2, 9, 5, 0),
            (14, 4, 0, 13, 4, 1),
            (4, 15, 0, 0, 0, 0),
            (1, 2, 0, 0, 0, 0),
            (15, 14, 0, 0, 0, 0),
        ],
    ),
    (
        29,
        1,
        6,
        &[
            (8, 6, 2, 9, 5, 0),
            (13, 4, 0, 12, 4, 2),
            (4, 14, 0, 0, 0, 0),
            (2, 3, 0, 0, 0, 0),
            (16, 15, 0, 0, 0, 0),
        ],
    ),
    (
        30,
        1,
        7,
        &[
            (8, 6, 2, 8, 6, 0),
            (13, 4, 0, 13, 4, 0),
            (4, 14, 0, 0, 0, 0),
            (2, 3, 0, 0, 0, 0),
            (16, 15, 0, 0, 0, 0),
        ],
    ),
    (
        31,
        1,
        7,
        &[
            (9, 5, 2, 8, 6, 0),
            (13, 4, 0, 12, 4, 1),
            (4, 15, 0, 0, 0, 0),
            (1, 2, 0, 0, 0, 0),
            (16, 16, 0, 0, 0, 0),
        ],
    ),
    (
        32,
        1,
        8,
        &[
            (9, 5, 2, 9, 5, 0),
            (13, 4, 0, 13, 4, 0),
            (4, 15, 0, 0, 0, 0),
            (1, 2, 0, 0, 0, 0),
            (16, 16, 0, 0, 0, 0),
        ],
    ),
    (
        33,
        1,
        8,
        &[
            (10, 4, 4, 9, 5, 0),
            (14, 4, 0, 13, 4, 0),
            (3, 15, 0, 0, 0, 0),
            (0, 1, 0, 0, 0, 0),
            (17, 15, 0, 0, 0, 0),
        ],
    ),
    (
        34,
        1,
        8,
        &[
            (10, 4, 4, 10, 4, 0),
            (14, 4, 0, 14, 4, 0),
            (3, 15, 0, 0, 0, 0),
            (0, 1, 0, 0, 0, 0),
            (17, 15, 0, 0, 0, 0),
        ],
    ),
    (
        35,
        1,
        8,
        &[
            (10, 4, 6, 10, 4, 0),
            (14, 4, 0, 14, 4, 0),
            (4, 14, 0, 0, 0, 0),
            (1, 2, 0, 0, 0, 0),
            (17, 15, 0, 0, 0, 0),
        ],
    ),
    (
        37,
        1,
        8,
        &[
            (15, 4, 0, 14, 4, 0),
            (3, 14, 0, 0, 0, 0),
            (1, 3, 0, 0, 0, 0),
            (17, 15, 0, 0, 0, 0),
        ],
    ),
    (
        39,
        1,
        8,
        &[
            (16, 5, 0, 14, 4, 0),
            (4, 15, 0, 0, 0, 0),
            (0, 4, 0, 0, 0, 0),
            (17, 16, 0, 0, 0, 0),
        ],
    ),
    (
        41,
        1,
        8,
        &[
            (16, 6, 0, 14, 4, 0),
            (5, 15, 0, 0, 0, 0),
            (0, 4, 0, 0, 0, 0),
            (17, 16, 0, 0, 0, 0),
        ],
    ),
    (
        43,
        1,
        8,
        &[
            (16, 5, 0, 14, 4, 0),
            (6, 14, 0, 0, 0, 0),
            (0, 4, 0, 0, 0, 0),
            (17, 15, 0, 0, 0, 0),
        ],
    ),
    (
        45,
        1,
        8,
        &[
            (16, 4, 0, 14, 4, 0),
            (5, 15, 0, 0, 0, 0),
            (1, 4, 0, 0, 0, 0),
            (17, 15, 0, 0, 0, 0),
        ],
    ),
    (
        47,
        1,
        8,
        &[
            (17, 5, 0, 14, 4, 0),
            (6, 16, 0, 0, 0, 0),
            (2, 3, 0, 0, 0, 0),
            (17, 15, 0, 0, 0, 0),
        ],
    ),
    (
        49,
        1,
        8,
        &[
            (17, 5, 0, 14, 4, 0),
            (6, 15, 0, 0, 0, 0),
            (1, 3, 0, 0, 0, 0),
            (17, 15, 0, 0, 0, 0),
        ],
    ),
    (
        51,
        1,
        8,
        &[
            (17, 6, 0, 14, 4, 0),
            (5, 15, 0, 0, 0, 0),
            (2, 3, 0, 0, 0, 0),
            (16, 16, 0, 0, 0, 0),
        ],
    ),
    (
        53,
        1,
        8,
        &[
            (16, 6, 0, 14, 4, 0),
            (6, 15, 0, 0, 0, 0),
            (3, 2, 0, 0, 0, 0),
            (16, 15, 0, 0, 0, 0),
        ],
    ),
    (
        55,
        1,
        8,
        &[
            (16, 5, 0, 14, 4, 0),
            (5, 16, 0, 0, 0, 0),
            (4, 3, 0, 0, 0, 0),
            (16, 16, 0, 0, 0, 0),
        ],
    ),
    (
        57,
        1,
        8,
        &[
            (17, 5, 0, 14, 4, 0),
            (4, 16, 0, 0, 0, 0),
            (3, 4, 0, 0, 0, 0),
            (15, 15, 0, 0, 0, 0),
        ],
    ),
    (
        59,
        1,
        8,
        &[
            (17, 6, 0, 14, 4, 0),
            (3, 16, 0, 0, 0, 0),
            (3, 3, 0, 0, 0, 0),
            (15, 15, 0, 0, 0, 0),
        ],
    ),
    (
        61,
        1,
        8,
        &[
            (16, 7, 0, 14, 4, 0),
            (4, 17, 0, 0, 0, 0),
            (3, 4, 0, 0, 0, 0),
            (15, 15, 0, 0, 0, 0),
        ],
    ),
    (
        63,
        1,
        8,
        &[
            (17, 8, 0, 14, 4, 0),
            (3, 16, 0, 0, 0, 0),
            (4, 3, 0, 0, 0, 0),
            (15, 14, 0, 0, 0, 0),
        ],
    ),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn a_fight_with_shots_and_damage_is_that_of_the_original() {
    let game = load();
    let outcomes = run(&game, ORIGINAL_FIGHT);
    let mut expected = ORIGINAL_FIGHT_TICKS.iter().peekable();
    let mut now = (0, 0, Vec::new());
    for tick in 1..=63 {
        if let Some(&(_, level, points, fighters)) = expected.next_if(|entry| entry.0 == tick) {
            now = (level, points, fighters.to_vec());
        }
        let world = &outcomes[tick + ORIGINAL_WALK_OFFSET - 1].state.world;
        let fighters = world
            .zone_state()
            .characters
            .iter()
            .filter(|placed| placed.character.is_some())
            .map(|placed| {
                (
                    placed.position.x,
                    placed.position.y,
                    placed.damage,
                    placed.shot.position.x,
                    placed.shot.position.y,
                    placed.shot.ticks,
                )
            })
            .collect();
        assert_eq!(
            (world.health.level, world.health.points, fighters),
            now,
            "tick {tick}"
        );
    }
}

/// A mouse walk in the world of [`ORIGINAL_WALK`]: the pointer moves to pixel (60, 250) of
/// the play area, down and to the left of the hero, and the left button is held. The hero
/// walks down and to the left, then down, bumps into Bonifacio, and his text opens. In the
/// original, the press came between the prints of ticks 18 and 19 (the mouse of the
/// virtual machine is late by about one tick), so the script presses after engine tick 34.
const ORIGINAL_MOUSE_WALK: &str = "world 1120660242
used-zones 70 11 196 103 364 352 84 161 354 224 81 33 324
recent-goals 134 106 136 49
15 -
3 -
mouse move 60 250
16 -
mouse left-down 60 250
11 -
mouse left-up 60 250
10 -
";

/// The original tick, the hero cell and whether a text is open, at each tick where one of
/// them changes, until tick 31.
const ORIGINAL_MOUSE_WALK_TICKS: &[(usize, usize, usize, bool)] = &[
    (1, 11, 5, false),
    (20, 10, 6, false),
    (21, 10, 7, false),
    (22, 10, 8, false),
    (23, 10, 8, true),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn a_mouse_walk_is_that_of_the_original() {
    let game = load();
    let ticks: Vec<_> = run(&game, ORIGINAL_MOUSE_WALK)
        .into_iter()
        .filter(|outcome| matches!(outcome.command, Command::Tick(_)))
        .collect();
    let mut expected = ORIGINAL_MOUSE_WALK_TICKS.iter().peekable();
    let mut now = (0, 0, false);
    for tick in 1..=31 {
        if let Some(&(_, x, y, text)) = expected.next_if(|entry| entry.0 == tick) {
            now = (x, y, text);
        }
        let state = &ticks[tick + ORIGINAL_WALK_OFFSET - 1].state;
        assert_eq!(
            (
                state.world.hero.position.x,
                state.world.hero.position.y,
                state.message.is_some()
            ),
            now,
            "tick {tick}"
        );
    }
}

/// In the world of [`ORIGINAL_WALK`], a step up through the door of zone 120 into zone 108,
/// a walk up in the room, and a walk down back through its door into zone 120. Each door
/// starts a zone change of 11 frames, one in each tick (mode 6 in the original); the hero
/// waits until the frames end.
const ORIGINAL_DOORS: &str = "world 1120660242
used-zones 70 11 196 103 364 352 84 161 354 224 81 33 324
recent-goals 134 106 136 49
15 -
3 -
2 up
6 -
8 up
2 -
10 down
14 -
";

/// The original tick, the hero cell and whether a zone change is in progress, at each
/// tick where one of them changes, until tick 44.
const ORIGINAL_DOORS_TICKS: &[(usize, usize, usize, bool)] = &[
    (1, 11, 5, false),
    (4, 4, 8, true),
    (15, 4, 8, false),
    (16, 4, 7, false),
    (17, 4, 6, false),
    (18, 4, 5, false),
    (19, 4, 4, false),
    (22, 4, 5, false),
    (23, 4, 6, false),
    (24, 4, 7, false),
    (25, 11, 4, true),
    (36, 11, 4, false),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_frames_of_a_door_are_those_of_the_original() {
    let game = load();
    let outcomes = run(&game, ORIGINAL_DOORS);
    let mut expected = ORIGINAL_DOORS_TICKS.iter().peekable();
    let mut now = (0, 0, false);
    for tick in 1..=44 {
        if let Some(&(_, x, y, frames)) = expected.next_if(|entry| entry.0 == tick) {
            now = (x, y, frames);
        }
        let state = &outcomes[tick + ORIGINAL_WALK_OFFSET - 1].state;
        let frames = state.wait > 0
            || state
                .script
                .as_ref()
                .is_some_and(|script| script.entry.is_some());
        assert_eq!(
            (
                state.world.hero.position.x,
                state.world.hero.position.y,
                frames
            ),
            now,
            "tick {tick}"
        );
    }
}

/// In the world of [`ORIGINAL_WALK`], a walk left and up through the door of zone 120 into
/// zone 107, and back out. The entry check of zone 107 does "roll random 10" at frame 5 of
/// the zone change: the `rand()` state changes in tick 17, as in the original.
const ORIGINAL_ROLL_AT_A_DOOR: &str = "world 1120660242
used-zones 70 11 196 103 364 352 84 161 354 224 81 33 324
recent-goals 134 106 136 49
15 -
3 -
6 left
1 -
1 up
15 -
1 up
2 -
1 down
26 -
";

/// [`ORIGINAL_ROLL_AT_A_DOOR`] in the original, as [`ORIGINAL_WALK_TICKS`], until tick 55.
const ORIGINAL_ROLL_AT_A_DOOR_TICKS: &[(usize, usize, usize, u32)] = &[
    (1, 11, 5, 4_250_292_570),
    (4, 10, 5, 4_250_292_570),
    (5, 9, 5, 4_250_292_570),
    (6, 8, 5, 4_250_292_570),
    (7, 7, 5, 4_250_292_570),
    (8, 6, 5, 4_250_292_570),
    (9, 5, 5, 4_250_292_570),
    (11, 4, 8, 4_250_292_570),
    (17, 4, 8, 3_922_563_765),
    (27, 4, 7, 3_922_563_765),
    (30, 5, 4, 3_922_563_765),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn a_roll_at_frame_5_of_a_door_is_that_of_the_original() {
    check_walk(ORIGINAL_ROLL_AT_A_DOOR, ORIGINAL_ROLL_AT_A_DOOR_TICKS, 55);
}

/// The tile of the hero that the original draws in [`ORIGINAL_ROLL_AT_A_DOOR`] (view `+0x10AE`,
/// the result of `seg3:0x76E`), at each tick where it changes, until tick 55. The record
/// clears the direction of the hero (game `+0x9A` and `+0x9C`) before tick 1: a new game
/// of the original keeps the direction of the game before it, and the engine starts with
/// none.
const ORIGINAL_HERO_FRAME_TILES: &[(usize, u16)] = &[
    (1, 93),
    (4, 383),
    (5, 95),
    (6, 384),
    (7, 95),
    (8, 383),
    (9, 95),
    (11, 382),
    (23, 94),
    (30, 379),
    (42, 93),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_hero_frames_in_a_walk_through_a_door_are_those_of_the_original() {
    let game = load();
    let outcomes = tick_outcomes(&game, ORIGINAL_ROLL_AT_A_DOOR);
    let mut expected = ORIGINAL_HERO_FRAME_TILES.iter().peekable();
    let mut now = 0;
    for tick in 1..=55 {
        if let Some(&(_, tile)) = expected.next_if(|entry| entry.0 == tick) {
            now = tile;
        }
        let world = &outcomes[tick + ORIGINAL_WALK_OFFSET - 1].state.world;
        assert_eq!(
            world.sprites(&game).first().map(|sprite| sprite.tile),
            Some(now),
            "tick {tick}"
        );
    }
}

/// A living enemy of [`ORIGINAL_FIGHT`] and its frame: its cell and the object tile there.
type EnemyFrame = (usize, usize, u16);

/// The living enemies of [`ORIGINAL_FIGHT`] in the original, with the object tile in the
/// cell of each (zone tile `+2`), at each tick where one changes, until tick 63. The bandit
/// (character 12) shows 493, 494 and 496, and the gunmen (character 17) 898, 900, 1049 and
/// 1050.
const ORIGINAL_FIGHT_FRAMES: &[(usize, &[EnemyFrame])] = &[
    (
        16,
        &[
            (8, 6, 493),
            (14, 2, 900),
            (3, 15, 900),
            (2, 3, 900),
            (15, 14, 900),
        ],
    ),
    (
        17,
        &[
            (9, 5, 494),
            (14, 3, 900),
            (4, 15, 898),
            (1, 4, 900),
            (15, 13, 1049),
        ],
    ),
    (
        18,
        &[
            (9, 5, 494),
            (14, 3, 1049),
            (4, 15, 1049),
            (1, 4, 1049),
            (15, 13, 1049),
        ],
    ),
    (
        19,
        &[
            (10, 4, 494),
            (15, 4, 900),
            (5, 14, 1049),
            (0, 3, 1049),
            (16, 12, 1049),
        ],
    ),
    (
        20,
        &[
            (10, 4, 494),
            (15, 4, 1049),
            (5, 14, 1049),
            (0, 3, 898),
            (16, 12, 1049),
        ],
    ),
    (
        21,
        &[
            (10, 4, 496),
            (14, 4, 1050),
            (4, 14, 1050),
            (0, 3, 900),
            (15, 12, 1050),
        ],
    ),
    (
        22,
        &[
            (10, 4, 496),
            (14, 4, 1050),
            (4, 14, 1049),
            (0, 3, 900),
            (15, 12, 1049),
        ],
    ),
    (
        23,
        &[
            (9, 5, 493),
            (15, 4, 898),
            (3, 13, 1049),
            (1, 3, 898),
            (16, 12, 898),
        ],
    ),
    (
        24,
        &[
            (9, 5, 494),
            (15, 4, 1050),
            (3, 13, 1049),
            (1, 3, 900),
            (16, 12, 1049),
        ],
    ),
    (
        25,
        &[
            (10, 4, 494),
            (15, 3, 1049),
            (4, 14, 900),
            (2, 2, 1049),
            (16, 13, 900),
        ],
    ),
    (
        26,
        &[
            (10, 4, 496),
            (15, 3, 900),
            (4, 14, 1049),
            (2, 2, 900),
            (16, 13, 1049),
        ],
    ),
    (
        27,
        &[
            (9, 5, 493),
            (14, 4, 900),
            (4, 15, 900),
            (1, 2, 1050),
            (15, 14, 900),
        ],
    ),
    (
        28,
        &[
            (9, 5, 494),
            (14, 4, 1050),
            (4, 15, 1049),
            (1, 2, 900),
            (15, 14, 1049),
        ],
    ),
    (
        29,
        &[
            (8, 6, 493),
            (13, 4, 1050),
            (4, 14, 1049),
            (2, 3, 900),
            (16, 15, 900),
        ],
    ),
    (
        30,
        &[
            (8, 6, 494),
            (13, 4, 1050),
            (4, 14, 1049),
            (2, 3, 900),
            (16, 15, 1049),
        ],
    ),
    (
        31,
        &[
            (9, 5, 494),
            (13, 4, 1050),
            (4, 15, 900),
            (1, 2, 1049),
            (16, 16, 900),
        ],
    ),
    (
        32,
        &[
            (9, 5, 494),
            (13, 4, 1050),
            (4, 15, 1049),
            (1, 2, 900),
            (16, 16, 1049),
        ],
    ),
    (
        33,
        &[
            (10, 4, 494),
            (14, 4, 898),
            (3, 15, 1050),
            (0, 1, 1049),
            (17, 15, 1049),
        ],
    ),
    (
        34,
        &[
            (10, 4, 496),
            (14, 4, 1050),
            (3, 15, 1049),
            (0, 1, 900),
            (17, 15, 1049),
        ],
    ),
    (
        35,
        &[
            (10, 4, 496),
            (14, 4, 1050),
            (4, 14, 1049),
            (1, 2, 900),
            (17, 15, 1049),
        ],
    ),
    (
        37,
        &[(15, 4, 898), (3, 14, 1050), (1, 3, 900), (17, 15, 1049)],
    ),
    (
        38,
        &[(15, 4, 1050), (3, 14, 1049), (1, 3, 900), (17, 15, 1049)],
    ),
    (
        39,
        &[(16, 5, 900), (4, 15, 900), (0, 4, 900), (17, 16, 900)],
    ),
    (
        40,
        &[(16, 5, 1049), (4, 15, 1049), (0, 4, 898), (17, 16, 1049)],
    ),
    (
        41,
        &[(16, 6, 900), (5, 15, 898), (0, 4, 898), (17, 16, 1049)],
    ),
    (
        42,
        &[(16, 6, 1049), (5, 15, 1049), (0, 4, 898), (17, 16, 1049)],
    ),
    (
        43,
        &[(16, 5, 1049), (6, 14, 1049), (0, 4, 1050), (17, 15, 1049)],
    ),
    (
        44,
        &[(16, 5, 1049), (6, 14, 1049), (0, 4, 898), (17, 15, 1049)],
    ),
    (
        45,
        &[(16, 4, 1049), (5, 15, 900), (1, 4, 898), (17, 15, 1049)],
    ),
    (
        46,
        &[(16, 4, 1050), (5, 15, 1049), (1, 4, 898), (17, 15, 1049)],
    ),
    (
        47,
        &[(17, 5, 900), (6, 16, 900), (2, 3, 1049), (17, 15, 1049)],
    ),
    (
        48,
        &[(17, 5, 1049), (6, 16, 1049), (2, 3, 900), (17, 15, 1049)],
    ),
    (
        49,
        &[(17, 5, 1049), (6, 15, 1049), (1, 3, 1050), (17, 15, 1049)],
    ),
    (
        50,
        &[(17, 5, 1049), (6, 15, 1049), (1, 3, 900), (17, 15, 1049)],
    ),
    (
        51,
        &[(17, 6, 900), (5, 15, 1050), (2, 3, 898), (16, 16, 900)],
    ),
    (
        52,
        &[(17, 6, 1049), (5, 15, 1049), (2, 3, 900), (16, 16, 1049)],
    ),
    (
        53,
        &[(16, 6, 1050), (6, 15, 898), (3, 2, 1049), (16, 15, 1049)],
    ),
    (
        54,
        &[(16, 6, 1049), (6, 15, 1049), (3, 2, 900), (16, 15, 1049)],
    ),
    (
        55,
        &[(16, 5, 1049), (5, 16, 900), (4, 3, 900), (16, 16, 900)],
    ),
    (
        56,
        &[(16, 5, 1049), (5, 16, 1049), (4, 3, 900), (16, 16, 1049)],
    ),
    (
        57,
        &[(17, 5, 898), (4, 16, 1050), (3, 4, 900), (15, 15, 1049)],
    ),
    (
        58,
        &[(17, 5, 1049), (4, 16, 1049), (3, 4, 898), (15, 15, 1049)],
    ),
    (
        59,
        &[(17, 6, 900), (3, 16, 1050), (3, 3, 1049), (15, 15, 1049)],
    ),
    (
        60,
        &[(17, 6, 1049), (3, 16, 1049), (3, 3, 900), (15, 15, 1049)],
    ),
    (
        61,
        &[(16, 7, 900), (4, 17, 900), (3, 4, 900), (15, 15, 1049)],
    ),
    (
        62,
        &[(16, 7, 1049), (4, 17, 1049), (3, 4, 898), (15, 15, 1049)],
    ),
    (
        63,
        &[(17, 8, 900), (3, 16, 1049), (4, 3, 1049), (15, 14, 1049)],
    ),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_enemy_frames_in_a_fight_are_those_of_the_original() {
    let game = load();
    let outcomes = run(&game, ORIGINAL_FIGHT);
    let mut expected = ORIGINAL_FIGHT_FRAMES.iter().peekable();
    let mut now: &[EnemyFrame] = &[];
    for tick in 1..=63 {
        if let Some(&(_, frames)) = expected.next_if(|entry| entry.0 == tick) {
            now = frames;
        }
        let zone = outcomes[tick + ORIGINAL_WALK_OFFSET - 1]
            .state
            .world
            .zone_state();
        let frames: Vec<EnemyFrame> = zone
            .characters
            .iter()
            .filter(|placed| placed.character.is_some())
            .map(|placed| {
                let tile = zone.tile(placed.position, OBJECT_LAYER).unwrap_or(u16::MAX);
                (placed.position.x, placed.position.y, tile)
            })
            .collect();
        assert_eq!(frames, now, "tick {tick}");
    }
}

/// Each object cell of zone 16 that changes in [`ORIGINAL_FIGHT`] in the original, from
/// tick 17 (the tick after the zone change) to tick 63: the tick, the cell and the new
/// object tile (-1 for none), in the order of the rows and then the cells of a row. Enemy
/// frames, shots and the cells they leave are all in it. The record also showed that
/// the full object layer is the same as in the engine in each of the 64 ticks.
const ORIGINAL_FIGHT_OBJECT_CHANGES: &[(usize, usize, usize, i32)] = &[
    (17, 14, 2, -1),
    (17, 2, 3, -1),
    (17, 14, 3, 900),
    (17, 1, 4, 900),
    (17, 9, 5, 494),
    (17, 8, 6, -1),
    (17, 15, 13, 1049),
    (17, 15, 14, -1),
    (17, 3, 15, -1),
    (17, 4, 15, 898),
    (18, 14, 3, 1049),
    (18, 1, 4, 1049),
    (18, 4, 15, 1049),
    (19, 0, 3, 1049),
    (19, 14, 3, -1),
    (19, 1, 4, -1),
    (19, 10, 4, 494),
    (19, 15, 4, 900),
    (19, 9, 5, -1),
    (19, 16, 12, 1049),
    (19, 15, 13, -1),
    (19, 5, 14, 1049),
    (19, 4, 15, -1),
    (20, 0, 3, 898),
    (20, 15, 4, 1049),
    (21, 0, 3, 900),
    (21, 10, 4, 496),
    (21, 14, 4, 1050),
    (21, 15, 4, -1),
    (21, 15, 12, 1050),
    (21, 16, 12, -1),
    (21, 4, 14, 1050),
    (21, 5, 14, -1),
    (22, 13, 4, 483),
    (22, 15, 12, 1049),
    (22, 4, 14, 1049),
    (23, 0, 3, -1),
    (23, 1, 3, 898),
    (23, 10, 4, -1),
    (23, 12, 4, 483),
    (23, 13, 4, -1),
    (23, 14, 4, -1),
    (23, 15, 4, 898),
    (23, 9, 5, 493),
    (23, 15, 12, -1),
    (23, 16, 12, 898),
    (23, 3, 13, 1049),
    (23, 4, 14, -1),
    (24, 1, 3, 900),
    (24, 12, 4, -1),
    (24, 15, 4, 1050),
    (24, 9, 5, 494),
    (24, 16, 12, 1049),
    (25, 2, 2, 1049),
    (25, 1, 3, -1),
    (25, 15, 3, 1049),
    (25, 10, 4, 494),
    (25, 15, 4, -1),
    (25, 9, 5, -1),
    (25, 16, 12, -1),
    (25, 3, 13, -1),
    (25, 16, 13, 900),
    (25, 4, 14, 900),
    (26, 2, 2, 900),
    (26, 15, 3, 900),
    (26, 10, 4, 496),
    (26, 16, 13, 1049),
    (26, 4, 14, 1049),
    (27, 1, 2, 1050),
    (27, 2, 2, -1),
    (27, 15, 3, -1),
    (27, 10, 4, -1),
    (27, 14, 4, 900),
    (27, 9, 5, 493),
    (27, 16, 13, -1),
    (27, 4, 14, -1),
    (27, 15, 14, 900),
    (27, 4, 15, 900),
    (28, 1, 2, 900),
    (28, 13, 4, 483),
    (28, 14, 4, 1050),
    (28, 9, 5, 494),
    (28, 15, 14, 1049),
    (28, 4, 15, 1049),
    (29, 1, 2, -1),
    (29, 2, 3, 900),
    (29, 12, 4, 483),
    (29, 13, 4, 1050),
    (29, 14, 4, -1),
    (29, 9, 5, -1),
    (29, 8, 6, 493),
    (29, 4, 14, 1049),
    (29, 15, 14, -1),
    (29, 4, 15, -1),
    (29, 16, 15, 900),
    (30, 12, 4, -1),
    (30, 8, 6, 494),
    (30, 16, 15, 1049),
    (31, 1, 2, 1049),
    (31, 2, 3, -1),
    (31, 12, 4, 483),
    (31, 9, 5, 494),
    (31, 8, 6, -1),
    (31, 4, 14, -1),
    (31, 4, 15, 900),
    (31, 16, 15, -1),
    (31, 16, 16, 900),
    (32, 1, 2, 900),
    (32, 12, 4, -1),
    (32, 4, 15, 1049),
    (32, 16, 16, 1049),
    (33, 0, 1, 1049),
    (33, 1, 2, -1),
    (33, 10, 4, 494),
    (33, 13, 4, -1),
    (33, 14, 4, 898),
    (33, 9, 5, -1),
    (33, 3, 15, 1050),
    (33, 4, 15, -1),
    (33, 17, 15, 1049),
    (33, 16, 16, -1),
    (34, 0, 1, 900),
    (34, 10, 4, 496),
    (34, 14, 4, 1050),
    (34, 3, 15, 1049),
    (35, 0, 1, -1),
    (35, 1, 2, 900),
    (35, 4, 14, 1049),
    (35, 3, 15, -1),
    (37, 1, 2, -1),
    (37, 1, 3, 900),
    (37, 10, 4, -1),
    (37, 14, 4, -1),
    (37, 15, 4, 898),
    (37, 3, 14, 1050),
    (37, 4, 14, -1),
    (38, 15, 4, 1050),
    (38, 3, 14, 1049),
    (39, 1, 3, -1),
    (39, 0, 4, 900),
    (39, 15, 4, -1),
    (39, 16, 5, 900),
    (39, 3, 14, -1),
    (39, 4, 15, 900),
    (39, 17, 15, -1),
    (39, 17, 16, 900),
    (40, 0, 4, 898),
    (40, 16, 5, 1049),
    (40, 4, 15, 1049),
    (40, 17, 16, 1049),
    (41, 16, 5, -1),
    (41, 16, 6, 900),
    (41, 4, 15, -1),
    (41, 5, 15, 898),
    (42, 16, 6, 1049),
    (42, 5, 15, 1049),
    (43, 0, 4, 1050),
    (43, 16, 5, 1049),
    (43, 16, 6, -1),
    (43, 6, 14, 1049),
    (43, 5, 15, -1),
    (43, 17, 15, 1049),
    (43, 17, 16, -1),
    (44, 0, 4, 898),
    (45, 0, 4, -1),
    (45, 1, 4, 898),
    (45, 16, 4, 1049),
    (45, 16, 5, -1),
    (45, 6, 14, -1),
    (45, 5, 15, 900),
    (46, 16, 4, 1050),
    (46, 5, 15, 1049),
    (47, 2, 3, 1049),
    (47, 1, 4, -1),
    (47, 16, 4, -1),
    (47, 17, 5, 900),
    (47, 5, 15, -1),
    (47, 6, 16, 900),
    (48, 2, 3, 900),
    (48, 17, 5, 1049),
    (48, 6, 16, 1049),
    (49, 1, 3, 1050),
    (49, 2, 3, -1),
    (49, 6, 15, 1049),
    (49, 6, 16, -1),
    (50, 1, 3, 900),
    (51, 1, 3, -1),
    (51, 2, 3, 898),
    (51, 17, 5, -1),
    (51, 17, 6, 900),
    (51, 5, 15, 1050),
    (51, 6, 15, -1),
    (51, 17, 15, -1),
    (51, 16, 16, 900),
    (52, 2, 3, 900),
    (52, 17, 6, 1049),
    (52, 5, 15, 1049),
    (52, 16, 16, 1049),
    (53, 3, 2, 1049),
    (53, 2, 3, -1),
    (53, 16, 6, 1050),
    (53, 17, 6, -1),
    (53, 5, 15, -1),
    (53, 6, 15, 898),
    (53, 16, 15, 1049),
    (53, 16, 16, -1),
    (54, 3, 2, 900),
    (54, 16, 6, 1049),
    (54, 6, 15, 1049),
    (55, 3, 2, -1),
    (55, 4, 3, 900),
    (55, 16, 5, 1049),
    (55, 16, 6, -1),
    (55, 6, 15, -1),
    (55, 16, 15, -1),
    (55, 5, 16, 900),
    (55, 16, 16, 900),
    (56, 5, 16, 1049),
    (56, 16, 16, 1049),
    (57, 4, 3, -1),
    (57, 3, 4, 900),
    (57, 16, 5, -1),
    (57, 17, 5, 898),
    (57, 15, 15, 1049),
    (57, 4, 16, 1050),
    (57, 5, 16, -1),
    (57, 16, 16, -1),
    (58, 3, 4, 898),
    (58, 17, 5, 1049),
    (58, 4, 16, 1049),
    (59, 3, 3, 1049),
    (59, 3, 4, -1),
    (59, 17, 5, -1),
    (59, 17, 6, 900),
    (59, 3, 16, 1050),
    (59, 4, 16, -1),
    (60, 3, 3, 900),
    (60, 17, 6, 1049),
    (60, 3, 16, 1049),
    (61, 3, 3, -1),
    (61, 3, 4, 900),
    (61, 17, 6, -1),
    (61, 16, 7, 900),
    (61, 3, 16, -1),
    (61, 4, 17, 900),
    (62, 3, 4, 898),
    (62, 16, 7, 1049),
    (62, 4, 17, 1049),
    (63, 4, 3, 1049),
    (63, 3, 4, -1),
    (63, 16, 7, -1),
    (63, 17, 8, 900),
    (63, 15, 14, 1049),
    (63, 15, 15, -1),
    (63, 3, 16, 1049),
    (63, 4, 17, -1),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_object_changes_in_a_fight_are_those_of_the_original() {
    let game = load();
    let outcomes = run(&game, ORIGINAL_FIGHT);
    let object = |tick: usize, x, y| {
        outcomes[tick + ORIGINAL_WALK_OFFSET - 1]
            .state
            .world
            .zone_state()
            .tile(Position { x, y }, OBJECT_LAYER)
            .map_or(-1, i32::from)
    };
    let mut changes = Vec::new();
    for tick in 17..=63 {
        for y in 0..18 {
            for x in 0..18 {
                let tile = object(tick, x, y);
                if tile != object(tick - 1, x, y) {
                    changes.push((tick, x, y, tile));
                }
            }
        }
    }
    assert_eq!(changes, ORIGINAL_FIGHT_OBJECT_CHANGES);
}

/// Each object cell of zone 332 (`Ending9C`, the only zone with the rolling rock, character 23)
/// that changes in the original after a "change zone" to it from tick 0 of the world of
/// [`ORIGINAL_WALK`], with no input. The record sets the target zone (game `+0x90`) and timer
/// mode 6 with gdb; the zone switch is at frame 5 (tick 6), and the list starts at tick 7.
/// The rock shows the frames of up, down, left and down-left (98, 1143, 1143, 98).
const ORIGINAL_ROCK_OBJECT_CHANGES: &[(usize, usize, usize, i32)] = &[
    (12, 8, 0, -1),
    (12, 16, 0, 1057),
    (12, 6, 1, 1057),
    (12, 8, 1, 98),
    (12, 10, 1, 1057),
    (12, 16, 1, -1),
    (12, 10, 3, 1057),
    (12, 6, 4, 506),
    (12, 10, 4, -1),
    (12, 10, 5, 1049),
    (12, 4, 6, -1),
    (12, 5, 6, 506),
    (12, 10, 6, -1),
    (12, 5, 7, -1),
    (12, 5, 8, 900),
    (12, 6, 8, 1057),
    (12, 15, 9, 1057),
    (12, 4, 10, 505),
    (12, 5, 10, -1),
    (12, 15, 10, -1),
    (12, 3, 12, -1),
    (12, 3, 13, 1058),
    (12, 1, 15, -1),
    (12, 1, 16, 1058),
    (12, 15, 16, 505),
    (12, 16, 16, -1),
    (13, 16, 0, 505),
    (13, 6, 1, 506),
    (13, 8, 1, 1143),
    (13, 10, 1, 506),
    (13, 10, 3, 506),
    (13, 10, 5, 898),
    (13, 5, 6, 1057),
    (13, 5, 8, 1049),
    (13, 4, 10, 1057),
    (13, 3, 13, 1057),
    (13, 1, 16, 1057),
    (13, 15, 16, 1057),
    (14, 15, 0, 505),
    (14, 16, 0, -1),
    (14, 5, 1, 505),
    (14, 6, 1, -1),
    (14, 8, 1, -1),
    (14, 8, 2, 1143),
    (14, 10, 3, -1),
    (14, 10, 4, 1058),
    (14, 10, 5, -1),
    (14, 5, 6, 506),
    (14, 10, 6, 900),
    (14, 5, 8, -1),
    (14, 16, 8, 1057),
    (14, 5, 9, 900),
    (14, 15, 9, -1),
    (14, 4, 10, -1),
    (14, 4, 11, 1058),
    (14, 4, 12, 1057),
    (14, 3, 13, -1),
    (14, 15, 16, -1),
    (14, 16, 16, 506),
    (15, 5, 1, 506),
    (15, 8, 2, 98),
    (15, 10, 4, 506),
    (15, 5, 6, 1057),
    (15, 10, 6, 1049),
    (15, 5, 9, 1049),
    (15, 4, 11, 1057),
    (15, 16, 16, 1057),
    (16, 14, 0, 505),
    (16, 15, 0, -1),
    (16, 5, 1, 505),
    (16, 10, 1, 1057),
    (16, 8, 2, -1),
    (16, 8, 3, 98),
    (16, 11, 3, 1057),
    (16, 6, 4, -1),
    (16, 7, 4, 506),
    (16, 10, 4, -1),
    (16, 5, 6, 506),
    (16, 10, 6, -1),
    (16, 10, 7, 900),
    (16, 5, 8, 505),
    (16, 6, 8, -1),
    (16, 5, 9, -1),
    (16, 5, 10, 900),
    (16, 4, 11, -1),
    (16, 5, 11, 506),
    (16, 1, 15, 1057),
    (16, 1, 16, -1),
    (16, 15, 16, 505),
    (16, 16, 16, -1),
    (17, 5, 1, 506),
    (17, 10, 1, 506),
    (17, 8, 3, 1143),
    (17, 11, 3, 1058),
    (17, 5, 6, 1057),
    (17, 10, 7, 1049),
    (17, 5, 8, 1057),
    (17, 5, 10, 1049),
    (17, 5, 11, 1057),
    (17, 15, 16, 1057),
    (18, 14, 0, -1),
    (18, 5, 1, 505),
    (18, 10, 1, -1),
    (18, 11, 1, 506),
    (18, 15, 1, 506),
    (18, 8, 3, -1),
    (18, 10, 3, 505),
    (18, 11, 3, -1),
    (18, 6, 4, 505),
    (18, 7, 4, -1),
    (18, 8, 4, 1143),
    (18, 5, 6, 506),
    (18, 5, 8, -1),
    (18, 5, 9, 1058),
    (18, 4, 11, 1057),
    (18, 4, 12, -1),
    (18, 1, 15, -1),
    (18, 16, 15, 1057),
    (18, 2, 16, 506),
    (18, 15, 16, -1),
    (19, 5, 1, 506),
    (19, 11, 1, 1058),
    (19, 15, 1, 505),
    (19, 10, 3, 506),
    (19, 6, 4, 506),
    (19, 8, 4, 98),
    (19, 5, 6, 1057),
    (19, 5, 9, 1057),
    (19, 2, 16, 1057),
    (20, 5, 1, 505),
    (20, 11, 1, 1057),
    (20, 15, 1, -1),
    (20, 14, 2, 505),
    (20, 6, 4, -1),
    (20, 7, 4, 506),
    (20, 8, 4, -1),
    (20, 8, 5, 98),
    (20, 4, 6, 505),
    (20, 5, 6, -1),
    (20, 6, 8, 1057),
    (20, 5, 9, 1049),
    (20, 4, 10, 1057),
    (20, 5, 10, -1),
    (20, 4, 11, 505),
    (20, 5, 11, -1),
    (20, 16, 15, -1),
    (20, 15, 16, 505),
    (21, 5, 1, 506),
    (21, 11, 1, 1058),
    (21, 8, 5, 1143),
    (21, 4, 6, 1057),
    (21, 4, 11, 1057),
    (21, 15, 16, 1057),
    (22, 11, 1, 1057),
    (22, 14, 2, -1),
    (22, 14, 3, 1058),
    (22, 7, 4, -1),
    (22, 8, 4, 506),
    (22, 4, 5, 1057),
    (22, 8, 5, -1),
    (22, 4, 6, -1),
    (22, 8, 6, 1143),
    (22, 16, 8, -1),
    (22, 5, 9, -1),
    (22, 15, 9, 505),
    (22, 4, 10, 900),
    (22, 5, 10, 1057),
    (22, 4, 11, -1),
    (22, 5, 11, 506),
    (23, 11, 1, 1058),
    (23, 14, 3, 505),
    (23, 4, 5, 506),
    (23, 8, 6, 98),
    (23, 15, 9, 1057),
    (23, 4, 10, 1049),
    (23, 5, 11, 1057),
    (24, 5, 1, 505),
    (24, 11, 1, 506),
    (24, 10, 3, -1),
    (24, 13, 3, 505),
    (24, 14, 3, -1),
    (24, 4, 4, 1057),
    (24, 7, 4, 505),
    (24, 8, 4, -1),
    (24, 11, 4, 506),
    (24, 4, 5, -1),
    (24, 8, 6, -1),
    (24, 8, 7, 98),
    (24, 10, 7, -1),
    (24, 11, 7, 898),
    (24, 5, 8, 505),
    (24, 6, 8, -1),
    (24, 5, 9, 1057),
    (24, 4, 10, -1),
    (24, 5, 10, -1),
    (24, 4, 11, 505),
    (24, 5, 11, 900),
    (24, 1, 15, 1057),
    (24, 16, 15, 1057),
    (24, 2, 16, -1),
    (24, 15, 16, -1),
    (25, 5, 1, 506),
    (25, 11, 1, 1058),
    (25, 4, 4, 506),
    (25, 7, 4, 506),
    (25, 11, 4, 1058),
    (25, 8, 7, 1143),
    (25, 11, 7, 1049),
    (25, 5, 8, 1057),
    (25, 4, 11, 1057),
    (25, 5, 11, 1049),
    (26, 5, 1, 1057),
    (26, 11, 1, 506),
    (26, 11, 3, 1057),
    (26, 13, 3, -1),
    (26, 7, 4, -1),
    (26, 11, 4, -1),
    (26, 13, 4, 1058),
    (26, 8, 5, 506),
    (26, 8, 7, -1),
    (26, 10, 7, 1050),
    (26, 11, 7, -1),
    (26, 5, 8, -1),
    (26, 6, 8, 506),
    (26, 8, 8, 1143),
    (26, 5, 9, -1),
    (26, 4, 10, 505),
    (26, 4, 11, -1),
    (26, 4, 12, 1058),
    (26, 1, 14, 1057),
    (26, 15, 14, 1057),
    (26, 1, 15, -1),
    (26, 16, 15, -1),
    (27, 5, 1, 506),
    (27, 11, 1, 1058),
    (27, 11, 3, 1058),
    (27, 13, 4, 505),
    (27, 10, 7, 1049),
    (27, 6, 8, 1057),
    (27, 8, 8, 98),
    (27, 4, 10, 1057),
    (27, 4, 12, 1057),
    (28, 5, 1, 505),
    (28, 11, 1, 506),
    (28, 4, 3, 1057),
    (28, 4, 4, -1),
    (28, 7, 4, 1057),
    (28, 13, 4, -1),
    (28, 8, 5, -1),
    (28, 14, 5, 506),
    (28, 10, 7, -1),
    (28, 11, 7, 898),
    (28, 8, 8, -1),
    (28, 8, 9, 98),
    (28, 15, 9, -1),
    (28, 4, 10, -1),
    (28, 5, 10, 1049),
    (28, 15, 10, 1058),
    (28, 4, 11, 1058),
    (28, 5, 11, -1),
    (28, 3, 12, 505),
    (28, 4, 12, -1),
    (28, 1, 13, 1057),
    (28, 1, 14, -1),
    (29, 5, 1, 506),
    (29, 11, 1, 1058),
    (29, 4, 3, 506),
    (29, 7, 4, 506),
    (29, 14, 5, 505),
    (29, 11, 7, 1049),
    (29, 8, 9, 1143),
    (29, 15, 10, 1057),
    (29, 4, 11, 1057),
    (29, 3, 12, 1057),
    (30, 5, 1, 505),
    (30, 11, 1, 505),
    (30, 11, 3, -1),
    (30, 7, 4, -1),
    (30, 12, 4, 506),
    (30, 8, 5, 506),
    (30, 14, 5, -1),
    (30, 15, 6, 506),
    (30, 10, 7, 1050),
    (30, 11, 7, -1),
    (30, 6, 8, -1),
    (30, 5, 9, 505),
    (30, 8, 9, -1),
    (30, 15, 9, 1057),
    (30, 5, 10, -1),
    (30, 8, 10, 1143),
    (30, 15, 10, -1),
    (30, 4, 11, 505),
    (30, 5, 11, 900),
    (30, 1, 13, -1),
    (30, 1, 14, 1058),
    (30, 15, 14, -1),
    (30, 16, 15, 506),
    (31, 5, 1, 506),
    (31, 11, 1, 1058),
    (31, 12, 4, 505),
    (31, 15, 6, 1057),
    (31, 10, 7, 1049),
    (31, 5, 9, 1057),
    (31, 8, 10, 98),
    (31, 4, 11, 1057),
    (31, 5, 11, 1049),
    (31, 1, 14, 1057),
    (31, 16, 15, 1057),
    (32, 5, 1, 505),
    (32, 11, 1, 1057),
    (32, 8, 4, 1057),
    (32, 11, 4, 505),
    (32, 12, 4, -1),
    (32, 8, 5, -1),
    (32, 14, 6, 505),
    (32, 15, 6, -1),
    (32, 10, 7, -1),
    (32, 11, 7, 898),
    (32, 6, 8, 1057),
    (32, 5, 9, -1),
    (32, 15, 9, -1),
    (32, 4, 10, 1057),
    (32, 5, 10, 1049),
    (32, 8, 10, -1),
    (32, 15, 10, 1058),
    (32, 4, 11, -1),
    (32, 5, 11, -1),
    (32, 8, 11, 98),
    (32, 16, 15, -1),
    (32, 16, 16, 1058),
    (33, 5, 1, 506),
    (33, 11, 1, 1058),
    (33, 8, 4, 506),
    (33, 11, 4, 1058),
    (33, 14, 6, 1057),
    (33, 11, 7, 1049),
    (33, 15, 10, 1057),
    (33, 8, 11, 1143),
    (33, 16, 16, 1057),
    (34, 5, 1, 1057),
    (34, 11, 1, 1057),
    (34, 4, 3, -1),
    (34, 4, 4, 1058),
    (34, 7, 4, 505),
    (34, 8, 4, -1),
    (34, 11, 4, -1),
    (34, 10, 5, 505),
    (34, 14, 6, -1),
    (34, 15, 6, 506),
    (34, 10, 7, 1050),
    (34, 11, 7, -1),
    (34, 5, 9, 1049),
    (34, 15, 9, 1057),
    (34, 5, 10, -1),
    (34, 15, 10, -1),
    (34, 8, 11, -1),
    (34, 3, 12, -1),
    (34, 8, 12, 1143),
    (34, 1, 13, 1057),
    (34, 3, 13, 1058),
    (34, 1, 14, -1),
    (34, 15, 16, 505),
    (34, 16, 16, -1),
    (35, 5, 1, 506),
    (35, 11, 1, 1058),
    (35, 4, 4, 506),
    (35, 7, 4, 506),
    (35, 10, 5, 506),
    (35, 15, 6, 1057),
    (35, 10, 7, 1049),
    (35, 8, 12, 98),
    (35, 3, 13, 1057),
    (35, 15, 16, 1057),
    (36, 5, 1, 505),
    (36, 11, 1, 1057),
    (36, 4, 3, 1057),
    (36, 8, 3, 1057),
    (36, 4, 4, -1),
    (36, 7, 4, -1),
    (36, 10, 5, -1),
    (36, 10, 6, 1058),
    (36, 15, 6, -1),
    (36, 16, 6, 506),
    (36, 10, 7, -1),
    (36, 11, 7, 898),
    (36, 5, 8, 1049),
    (36, 16, 8, 1057),
    (36, 5, 9, -1),
    (36, 15, 9, -1),
    (36, 4, 10, 505),
    (36, 1, 12, 1057),
    (36, 8, 12, -1),
    (36, 1, 13, -1),
    (36, 3, 13, -1),
    (36, 8, 13, 98),
    (36, 3, 14, 1058),
    (36, 15, 16, -1),
    (36, 16, 16, 506),
    (37, 5, 1, 506),
    (37, 11, 1, 1058),
    (37, 4, 3, 506),
    (37, 8, 3, 506),
    (37, 10, 6, 1057),
    (37, 16, 6, 1057),
    (37, 11, 7, 1049),
    (37, 4, 10, 1057),
    (37, 8, 13, 1143),
    (37, 3, 14, 1057),
    (37, 16, 16, 1057),
    (38, 11, 1, 505),
    (38, 8, 2, 1057),
    (38, 4, 3, -1),
    (38, 8, 3, -1),
    (38, 4, 4, 1058),
    (38, 10, 5, 1057),
    (38, 10, 6, -1),
    (38, 15, 6, 505),
    (38, 16, 6, -1),
    (38, 10, 7, 1050),
    (38, 11, 7, -1),
    (38, 4, 10, 505),
    (38, 3, 13, 1057),
    (38, 8, 13, -1),
    (38, 3, 14, -1),
    (38, 8, 14, 1143),
    (39, 11, 1, 1058),
    (39, 8, 2, 506),
    (39, 4, 4, 506),
    (39, 10, 5, 506),
    (39, 15, 6, 1057),
    (39, 10, 7, 1049),
    (39, 4, 10, 1057),
    (39, 8, 14, 98),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_object_changes_after_a_change_to_the_rock_zone_are_those_of_the_original() {
    let game = load();
    let states = after_change_zone(&game, 332, None, "39 -");
    assert_eq!(object_changes(&states, 7), ORIGINAL_ROCK_OBJECT_CHANGES);
}

/// The states after the ticks of the commands of `input` (an input script), in the world of
/// [`ORIGINAL_WALK`] after a "change zone" to `zone` at tick 0, as the records that set game
/// `+0x90` (target zone) and timer mode 6 with gdb. These records also equip the whip at
/// tick 0 (game `+0xC2E` and `+0xC32`). The hero goes to `hero` first, if given (view
/// `+0x10A2` and `+0x10A4`).
fn after_change_zone(
    game: &GameData,
    zone: u16,
    hero: Option<Position>,
    input: &str,
) -> Vec<GameState> {
    let script = "world 1120660242
weapon 449
used-zones 70 11 196 103 364 352 84 161 354 224 81 33 324
recent-goals 134 106 136 49
15 -
";
    let mut state = run(game, script).pop().unwrap().state;
    if let Some(hero) = hero {
        state.world.hero.position = hero;
    }
    assert!(state.change_zone(game, zone, &mut Vec::new()));
    let mut states = Vec::new();
    for command in InputScript::parse(input).unwrap().commands() {
        state = state.apply(game, command).state;
        if matches!(command, Command::Tick(_)) {
            states.push(state.clone());
        }
    }
    states
}

/// Each object cell of an 18 × 18 zone that changes in `states` (the states after ticks 1,
/// 2, ...) from `first_tick` on: the tick, the cell and the new tile (-1 for none), in
/// the order of the rows and then the cells of a row.
fn object_changes(states: &[GameState], first_tick: usize) -> Vec<(usize, usize, usize, i32)> {
    let object = |tick: usize, x, y| {
        states[tick - 1]
            .world
            .zone_state()
            .tile(Position { x, y }, OBJECT_LAYER)
            .map_or(-1, i32::from)
    };
    let mut changes = Vec::new();
    for tick in first_tick..=states.len() {
        for y in 0..18 {
            for x in 0..18 {
                let tile = object(tick, x, y);
                if tile != object(tick - 1, x, y) {
                    changes.push((tick, x, y, tile));
                }
            }
        }
    }
    changes
}

/// Checks the hero cell and the state of the C library `rand()` in `states` (the states
/// after ticks 1, 2, ...) against `expected`: (tick, x, y, state) at each change.
fn check_hero_and_random(states: &[GameState], expected: &[(usize, usize, usize, u32)]) {
    let mut expected = expected.iter().peekable();
    let mut now = (0, 0, 0);
    for (state, tick) in states.iter().zip(1..) {
        if let Some(&(_, x, y, random)) = expected.next_if(|entry| entry.0 == tick) {
            now = (x, y, random);
        }
        let Random::CLibrary(random) = &state.random else {
            panic!("a world uses the C library rand()");
        };
        let hero = state.world.hero.position;
        assert_eq!((hero.x, hero.y, random.state()), now, "tick {tick}");
    }
}

/// Zone 17 (`Tunnel2B`), action 2 `StepOnEnter` ("after zone change"): hide hero, move hero
/// to (4, 4), tile 379, wait 2, move hero to (4, 5), tile 93, wait 2, show hero. After a
/// "change zone" to it (see [`after_change_zone`]), the original: at frame 5 (tick 6)
/// "move hero" ends the action; at frame 10 (tick 11) the action runs in full in that one
/// tick, because a wait stops the original program and its timer. The hero cell and the
/// state of the C library `rand()` at each change, until tick 49.
const ORIGINAL_WAIT_TICKS: &[(usize, usize, usize, u32)] = &[
    (1, 11, 5, 4_250_292_570),
    (6, 4, 4, 4_250_292_570),
    (11, 4, 5, 4_250_292_570),
    (12, 4, 5, 2_494_947_697),
    (14, 4, 5, 3_057_228_658),
    (16, 4, 5, 1_424_943_017),
    (18, 4, 5, 931_920_522),
    (20, 4, 5, 2_232_327_905),
    (22, 4, 5, 4_694_572),
    (24, 4, 5, 2_382_882_585),
    (26, 4, 5, 3_897_274),
    (28, 4, 5, 575_774_801),
    (30, 4, 5, 2_511_397_596),
    (32, 4, 5, 4_050_037_385),
    (34, 4, 5, 335_851_188),
    (36, 4, 5, 1_799_742_913),
    (38, 4, 5, 3_912_315_138),
    (40, 4, 5, 2_482_123_257),
    (42, 4, 5, 3_411_275_290),
    (44, 4, 5, 3_335_238_335),
    (46, 4, 5, 3_140_354_552),
    (48, 4, 5, 3_983_945_015),
];

/// The object changes of the record of [`ORIGINAL_WAIT_TICKS`] from tick 7 (see
/// [`object_changes`]): the enemies of zone 17 start to move in tick 11, as soon as the
/// action of frame 10 ends.
const ORIGINAL_WAIT_OBJECT_CHANGES: &[(usize, usize, usize, i32)] = &[
    (12, 1, 1, -1),
    (12, 0, 2, 547),
    (12, 14, 2, -1),
    (12, 15, 2, 544),
    (12, 14, 8, -1),
    (12, 15, 8, 504),
    (12, 6, 11, 507),
    (12, 7, 12, -1),
    (12, 4, 14, -1),
    (12, 1, 15, -1),
    (12, 4, 15, 547),
    (12, 2, 16, 508),
    (13, 0, 2, 544),
    (13, 15, 2, 547),
    (13, 15, 8, 501),
    (13, 4, 15, 546),
    (14, 0, 2, 545),
    (14, 15, 2, -1),
    (14, 14, 3, 547),
    (14, 14, 7, 501),
    (14, 15, 8, -1),
    (14, 6, 10, 1059),
    (14, 6, 11, -1),
    (14, 2, 15, 1059),
    (14, 4, 15, -1),
    (14, 2, 16, -1),
    (14, 3, 16, 547),
    (15, 0, 2, 544),
    (15, 6, 10, 507),
    (15, 2, 15, 508),
    (15, 3, 16, 546),
    (16, 1, 1, 546),
    (16, 0, 2, -1),
    (16, 14, 3, -1),
    (16, 14, 4, 547),
    (16, 14, 7, -1),
    (16, 15, 8, 504),
    (16, 6, 10, -1),
    (16, 7, 11, 508),
    (16, 2, 15, -1),
    (16, 3, 15, 508),
    (16, 3, 16, -1),
    (16, 3, 17, 547),
    (17, 1, 1, 544),
    (17, 15, 8, 501),
    (17, 7, 11, 507),
    (17, 3, 17, 546),
    (18, 2, 0, 546),
    (18, 1, 1, -1),
    (18, 13, 4, 545),
    (18, 14, 4, -1),
    (18, 14, 7, 501),
    (18, 15, 8, -1),
    (18, 7, 11, -1),
    (18, 7, 12, 1060),
    (18, 4, 14, 508),
    (18, 3, 15, -1),
    (19, 2, 0, 544),
    (19, 13, 4, 547),
    (19, 7, 12, 507),
    (19, 4, 14, 1059),
    (20, 1, 0, 545),
    (20, 2, 0, -1),
    (20, 14, 3, 546),
    (20, 13, 4, -1),
    (20, 14, 7, -1),
    (20, 14, 8, 503),
    (20, 8, 11, 508),
    (20, 7, 12, -1),
    (20, 4, 14, -1),
    (20, 3, 15, 507),
    (20, 2, 17, 545),
    (20, 3, 17, -1),
    (21, 1, 0, 544),
    (21, 14, 3, 547),
    (21, 14, 8, 501),
    (21, 8, 11, 507),
    (21, 3, 15, 508),
    (21, 2, 17, 546),
    (22, 1, 0, -1),
    (22, 2, 0, 544),
    (22, 14, 2, 546),
    (22, 14, 3, -1),
    (22, 14, 8, -1),
    (22, 15, 9, 504),
    (22, 8, 11, -1),
    (22, 7, 12, 507),
    (22, 3, 15, -1),
    (22, 3, 16, 1060),
    (22, 1, 17, 545),
    (22, 2, 17, -1),
    (23, 14, 2, 547),
    (23, 15, 9, 501),
    (23, 3, 16, 508),
    (23, 1, 17, 546),
    (24, 2, 0, -1),
    (24, 3, 0, 544),
    (24, 14, 2, -1),
    (24, 14, 3, 547),
    (24, 14, 8, 501),
    (24, 15, 9, -1),
    (24, 6, 11, 507),
    (24, 7, 12, -1),
    (24, 0, 16, 545),
    (24, 2, 16, 507),
    (24, 3, 16, -1),
    (24, 1, 17, -1),
    (25, 0, 16, 546),
    (25, 2, 16, 508),
    (26, 3, 0, -1),
    (26, 4, 0, 544),
    (26, 15, 2, 546),
    (26, 14, 3, -1),
    (26, 13, 7, 501),
    (26, 14, 8, -1),
    (26, 6, 11, -1),
    (26, 5, 12, 507),
    (26, 1, 15, 546),
    (26, 0, 16, -1),
    (26, 2, 16, -1),
    (26, 3, 17, 508),
    (27, 4, 0, 547),
    (27, 15, 2, 547),
    (28, 4, 0, -1),
    (28, 5, 0, 544),
    (28, 15, 1, 546),
    (28, 15, 2, -1),
    (28, 12, 6, 501),
    (28, 13, 7, -1),
    (28, 4, 12, 507),
    (28, 5, 12, -1),
    (28, 1, 15, -1),
    (28, 2, 16, 544),
    (29, 5, 0, 547),
    (29, 15, 1, 547),
    (29, 4, 12, 1059),
    (29, 2, 16, 546),
    (30, 5, 0, -1),
    (30, 6, 0, 544),
    (30, 15, 1, -1),
    (30, 15, 2, 547),
    (30, 12, 6, -1),
    (30, 13, 7, 504),
    (30, 4, 12, -1),
    (30, 4, 13, 1060),
    (30, 2, 15, 546),
    (30, 2, 16, -1),
    (31, 6, 0, 547),
    (31, 13, 7, 501),
    (31, 4, 13, 1059),
    (32, 5, 0, 545),
    (32, 6, 0, -1),
    (32, 16, 1, 546),
    (32, 15, 2, -1),
    (32, 12, 6, 501),
    (32, 13, 7, -1),
    (32, 4, 13, -1),
    (32, 3, 14, 507),
    (32, 2, 15, -1),
    (32, 2, 16, 547),
    (32, 3, 16, 1059),
    (32, 3, 17, -1),
    (33, 5, 0, 547),
    (33, 16, 1, 547),
    (33, 3, 14, 508),
    (33, 2, 16, 546),
    (33, 3, 16, 508),
    (34, 4, 0, 545),
    (34, 5, 0, -1),
    (34, 15, 1, 545),
    (34, 16, 1, -1),
    (34, 11, 6, 501),
    (34, 12, 6, -1),
    (34, 4, 13, 508),
    (34, 3, 14, -1),
    (34, 1, 15, 545),
    (34, 2, 16, -1),
    (34, 3, 16, -1),
    (34, 4, 16, 508),
    (35, 4, 0, 547),
    (35, 15, 1, 547),
    (35, 4, 13, 1059),
    (35, 1, 15, 546),
    (35, 4, 16, 1059),
    (36, 3, 0, 545),
    (36, 4, 0, -1),
    (36, 15, 1, -1),
    (36, 15, 2, 547),
    (36, 10, 5, 501),
    (36, 11, 6, -1),
    (36, 4, 13, -1),
    (36, 3, 14, 507),
    (36, 1, 15, -1),
    (36, 2, 16, 544),
    (36, 4, 16, -1),
    (36, 3, 17, 507),
    (37, 3, 0, 544),
    (37, 3, 14, 508),
    (37, 2, 16, 546),
    (37, 3, 17, 508),
    (38, 15, 2, -1),
    (38, 15, 3, 547),
    (38, 9, 5, 501),
    (38, 10, 5, -1),
    (38, 3, 14, -1),
    (38, 4, 14, 508),
    (38, 1, 15, 545),
    (38, 2, 16, -1),
    (38, 2, 17, 507),
    (38, 3, 17, -1),
    (39, 4, 14, 1059),
    (39, 1, 15, 546),
    (39, 2, 17, 508),
    (40, 2, 0, 545),
    (40, 3, 0, -1),
    (40, 14, 3, 545),
    (40, 15, 3, -1),
    (40, 3, 13, 507),
    (40, 4, 14, -1),
    (40, 1, 15, -1),
    (40, 0, 16, 547),
    (40, 1, 17, 507),
    (40, 2, 17, -1),
    (41, 2, 0, 544),
    (41, 14, 3, 547),
    (41, 3, 13, 508),
    (41, 0, 16, 546),
    (41, 1, 17, 508),
    (42, 2, 0, -1),
    (42, 3, 0, 544),
    (42, 14, 3, -1),
    (42, 15, 3, 544),
    (42, 8, 5, 501),
    (42, 9, 5, -1),
    (42, 3, 13, -1),
    (42, 2, 14, 507),
    (42, 0, 16, -1),
    (42, 0, 17, 547),
    (43, 15, 3, 547),
    (43, 2, 14, 508),
    (43, 0, 17, 546),
    (44, 2, 0, 545),
    (44, 3, 0, -1),
    (44, 15, 3, -1),
    (44, 14, 4, 547),
    (44, 7, 5, 501),
    (44, 8, 5, -1),
    (44, 3, 13, 508),
    (44, 2, 14, -1),
    (44, 0, 16, 507),
    (44, 1, 17, -1),
    (45, 2, 0, 544),
    (45, 0, 16, 508),
    (46, 1, 0, 545),
    (46, 2, 0, -1),
    (46, 15, 3, 546),
    (46, 14, 4, -1),
    (46, 6, 5, 501),
    (46, 7, 5, -1),
    (46, 2, 12, 507),
    (46, 3, 13, -1),
    (46, 0, 16, -1),
    (46, 1, 17, 508),
    (47, 1, 0, 544),
    (47, 15, 3, 547),
    (47, 2, 12, 508),
    (48, 15, 2, 546),
    (48, 15, 3, -1),
    (48, 7, 4, 502),
    (48, 6, 5, -1),
    (48, 2, 12, -1),
    (48, 1, 13, 507),
    (48, 0, 16, 546),
    (48, 0, 17, 507),
    (48, 1, 17, -1),
    (49, 15, 2, 547),
    (49, 7, 4, 503),
    (49, 1, 13, 508),
    (49, 0, 17, 508),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_waits_of_a_zone_change_take_no_ticks_as_in_the_original() {
    let game = load();
    let states = after_change_zone(&game, 17, None, "49 -");
    check_hero_and_random(&states, ORIGINAL_WAIT_TICKS);
    assert_eq!(object_changes(&states, 7), ORIGINAL_WAIT_OBJECT_CHANGES);
}

/// Zone 15 (`Interior16A`) rolls 1 or 2 at its set-up; with 2, a bump into the loose rocks
/// at (10, 12) starts action 5 `RevealDoor2`: enable hotspot, hero says, three tiles, sound
/// and wait 4. The record puts the hero at (10, 14) before a "change zone" to it (see
/// [`after_change_zone`]), holds Up in ticks 1 to 13 (the bandit at (10, 13) goes away, the
/// hero steps up in tick 12 and bumps in tick 13) and presses Enter in tick 20. The text is
/// a dialog in the original: when it closes, the rest of the action runs with its wait,
/// and in that tick the hero and the characters do not act. The hero cell and the state
/// of the C library `rand()` at each change, until tick 40.
const ORIGINAL_TEXT_AND_WAIT_TICKS: &[(usize, usize, usize, u32)] = &[
    (1, 10, 14, 4_250_292_570),
    (6, 10, 14, 3_922_563_765),
    (12, 10, 13, 1_033_350_824),
    (21, 10, 13, 4_000_310_252),
    (23, 10, 13, 3_227_411_315),
    (25, 10, 13, 1_618_326_328),
    (26, 10, 13, 1_007_183_131),
    (27, 10, 13, 3_065_685_825),
    (28, 10, 13, 1_713_827_072),
    (29, 10, 13, 2_873_506_398),
    (30, 10, 13, 769_510_344),
    (31, 10, 13, 1_649_828_326),
    (32, 10, 13, 4_040_593_681),
    (33, 10, 13, 2_847_108_436),
    (34, 10, 13, 210_798_190),
    (35, 10, 13, 1_899_443_356),
    (36, 10, 13, 1_275_578_358),
    (37, 10, 13, 3_734_671_588),
    (38, 10, 13, 3_772_991_102),
    (39, 10, 13, 3_923_649_030),
    (40, 10, 13, 2_846_347_441),
];

/// The object changes of the record of [`ORIGINAL_TEXT_AND_WAIT_TICKS`] from tick 7 (see
/// [`object_changes`]).
const ORIGINAL_TEXT_AND_WAIT_OBJECT_CHANGES: &[(usize, usize, usize, i32)] = &[
    (12, 14, 12, 1049),
    (12, 4, 13, -1),
    (12, 13, 13, -1),
    (12, 5, 14, 900),
    (12, 9, 14, 496),
    (13, 14, 12, 900),
    (13, 5, 14, 1049),
    (13, 9, 14, 494),
    (20, 10, 12, 829),
    (21, 4, 14, 1050),
    (21, 5, 14, -1),
    (22, 4, 14, 1049),
    (23, 5, 13, 1049),
    (23, 4, 14, -1),
    (23, 9, 14, 493),
    (24, 5, 13, 898),
    (24, 9, 14, 494),
    (25, 5, 13, -1),
    (25, 9, 13, 494),
    (25, 4, 14, 900),
    (25, 9, 14, -1),
    (26, 9, 13, 496),
    (26, 4, 14, 1049),
    (27, 14, 12, 898),
    (27, 8, 13, 495),
    (27, 9, 13, -1),
    (27, 3, 14, 1050),
    (27, 4, 14, -1),
    (28, 14, 12, 900),
    (28, 8, 13, 496),
    (28, 3, 14, 1049),
    (29, 14, 12, -1),
    (29, 7, 13, 495),
    (29, 8, 13, -1),
    (29, 13, 13, 900),
    (29, 3, 14, -1),
    (29, 4, 14, 898),
    (30, 7, 13, 496),
    (30, 13, 13, 1050),
    (30, 4, 14, 1049),
    (31, 7, 13, -1),
    (31, 8, 13, 496),
    (31, 13, 13, -1),
    (31, 4, 14, -1),
    (31, 5, 14, 898),
    (31, 12, 14, 900),
    (32, 5, 14, 1049),
    (32, 12, 14, 1049),
    (33, 8, 13, -1),
    (33, 9, 13, 496),
    (33, 13, 13, 1049),
    (33, 4, 14, 1050),
    (33, 5, 14, -1),
    (33, 12, 14, -1),
    (34, 13, 13, 1050),
    (34, 4, 14, 1049),
    (35, 12, 13, 1050),
    (35, 13, 13, -1),
    (35, 4, 14, -1),
    (35, 5, 14, 898),
    (36, 11, 13, 483),
    (36, 5, 14, 1049),
    (37, 8, 13, 495),
    (37, 9, 13, -1),
    (37, 11, 13, 1050),
    (37, 12, 13, -1),
    (37, 4, 14, 1050),
    (37, 5, 14, -1),
    (38, 8, 13, 496),
    (38, 4, 14, 1049),
    (39, 7, 13, 495),
    (39, 8, 13, -1),
    (39, 9, 13, 483),
    (39, 4, 14, -1),
    (39, 5, 14, 898),
    (40, 7, 13, 496),
    (40, 9, 13, -1),
    (40, 5, 14, 1049),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn a_text_and_a_wait_after_a_bump_are_those_of_the_original() {
    let game = load();
    let input = "13 up\n6 -\n1 action\n20 -";
    let states = after_change_zone(&game, 15, Some(Position { x: 10, y: 14 }), input);
    check_hero_and_random(&states, ORIGINAL_TEXT_AND_WAIT_TICKS);
    for (state, tick) in states.iter().zip(1..) {
        assert_eq!(
            state.message.is_some(),
            (13..20).contains(&tick),
            "text, tick {tick}"
        );
    }
    assert_eq!(
        object_changes(&states, 7),
        ORIGINAL_TEXT_AND_WAIT_OBJECT_CHANGES
    );
}

/// Zone 328 (`Ending14F`), action 4: a bump into the barrel at (5, 11) shows an explosion
/// in three steps with three waits of 200 ms, enables character 3 and puts tile 1 at
/// (0, 0) of layer 0. Then action 3 `Spook1` shows a text in the next check. The record
/// puts the hero at (5, 13) before a "change zone" to it (see [`after_change_zone`]),
/// holds Up in ticks 1 to 13 (step up in tick 12, bump in tick 13) and presses Enter in
/// tick 30. The waits take no tick; the text opens in tick 14 and closes in tick 30. The
/// hero cell and the state of the C library `rand()` at each change, until tick 50.
const ORIGINAL_EXPLOSION_TICKS: &[(usize, usize, usize, u32)] = &[
    (1, 5, 13, 4_250_292_570),
    (12, 5, 12, 4_250_292_570),
    (34, 5, 12, 3_240_574_679),
    (36, 5, 12, 3_857_120_830),
    (38, 5, 12, 2_763_267_081),
    (40, 5, 12, 3_167_810_146),
    (46, 5, 12, 2_569_380_607),
    (48, 5, 12, 486_437_318),
    (50, 5, 12, 3_227_411_315),
];

/// The object changes of the record of [`ORIGINAL_EXPLOSION_TICKS`] from tick 7 (see
/// [`object_changes`]): the barrel goes away in tick 13, and character 3 is there from
/// tick 14.
const ORIGINAL_EXPLOSION_OBJECT_CHANGES: &[(usize, usize, usize, i32)] = &[
    (13, 5, 11, -1),
    (14, 5, 11, 1062),
    (34, 5, 11, -1),
    (34, 6, 12, 1064),
    (35, 6, 12, 1065),
    (36, 6, 12, -1),
    (36, 7, 12, 1064),
    (37, 7, 12, 1065),
    (38, 8, 11, 1063),
    (38, 7, 12, -1),
    (39, 8, 11, 1065),
    (40, 7, 11, 1065),
    (40, 8, 11, -1),
    (42, 7, 11, -1),
    (42, 6, 12, 1065),
    (46, 6, 12, -1),
    (46, 7, 13, 1064),
    (47, 7, 13, 1063),
    (48, 7, 13, -1),
    (48, 8, 14, 1064),
    (49, 8, 14, 1063),
    (50, 7, 14, 1065),
    (50, 8, 14, -1),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn the_waits_of_an_explosion_after_a_bump_are_those_of_the_original() {
    let game = load();
    let input = "13 up\n16 -\n1 action\n20 -";
    let states = after_change_zone(&game, 328, Some(Position { x: 5, y: 13 }), input);
    check_hero_and_random(&states, ORIGINAL_EXPLOSION_TICKS);
    for (state, tick) in states.iter().zip(1..) {
        assert_eq!(
            state.message.is_some(),
            (14..30).contains(&tick),
            "text, tick {tick}"
        );
    }
    assert_eq!(
        object_changes(&states, 7),
        ORIGINAL_EXPLOSION_OBJECT_CHANGES
    );
}

/// Zone 321 (`Weapon2`), with the whip, after a "change zone" to it (see
/// [`after_change_zone`]) with the hero at (6, 5). In this world the zone has the machete
/// (item 438) on its weapon hotspot at (5, 5), and an enemy (character 18) stands there.
/// The record presses Left (the hero turns to the enemy), then Space for the whip (hits in
/// steps 1 and 3 kill the enemy in tick 21, and action 14 puts the machete at (5, 5)),
/// Left (a bump shows the found item), Space (the hero takes it), a click on inventory row
/// 0 (carry mode 4 from tick 30), a click on the weapon box (the machete becomes the
/// weapon) and Space again.
/// The record sends each key and button just after the print of a tick, so after the
/// start of the timer of that tick: what the timer does with it shows two ticks later, so
/// the input script holds it from that tick. The take of the found item and the drop on
/// the weapon box run in the message handler, so the original shows them one tick before
/// the engine (prints 25 and 40, engine ticks 26 and 41). The hero cell and the state of
/// the C library `rand()` at each change, until tick 59.
const ORIGINAL_WEAPON_TICKS: &[(usize, usize, usize, u32)] = &[
    (1, 6, 5, 4_250_292_570),
    (12, 6, 5, 2_646_356_683),
    (13, 6, 5, 3_167_810_146),
    (14, 6, 5, 3_227_411_315),
    (15, 6, 5, 4_224_647_274),
    (16, 6, 5, 1_007_183_131),
    (17, 6, 5, 3_057_228_658),
    (18, 6, 5, 3_953_514_435),
    (19, 6, 5, 3_519_931_258),
    (20, 6, 5, 3_288_750_955),
    (21, 6, 5, 1_989_998_722),
    (22, 6, 5, 3_747_508_112),
    (26, 6, 5, 210_798_190),
    (28, 6, 5, 1_899_443_356),
    (30, 6, 5, 310_527_386),
    (42, 6, 5, 3_973_069_032),
    (44, 6, 5, 3_923_649_030),
    (46, 6, 5, 2_552_006_772),
    (48, 6, 5, 2_086_750_130),
    (50, 6, 5, 3_463_343_936),
    (52, 6, 5, 2_248_549_022),
    (54, 6, 5, 575_774_801),
    (56, 6, 5, 1_403_535_022),
    (58, 6, 5, 3_823_789_615),
];

/// The object changes of the record of [`ORIGINAL_WEAPON_TICKS`] from tick 7 (see
/// [`object_changes`]).
const ORIGINAL_WEAPON_OBJECT_CHANGES: &[(usize, usize, usize, i32)] = &[
    (12, 13, 3, 495),
    (12, 5, 5, 898),
    (12, 15, 5, -1),
    (12, 16, 5, 898),
    (12, 8, 6, 494),
    (12, 8, 7, -1),
    (12, 13, 8, -1),
    (12, 13, 9, 900),
    (12, 7, 11, 1049),
    (12, 12, 13, 1049),
    (13, 16, 5, 1050),
    (13, 13, 9, 1049),
    (14, 15, 5, 1050),
    (14, 16, 5, -1),
    (14, 13, 9, 900),
    (15, 13, 9, 1049),
    (16, 14, 5, 1050),
    (16, 15, 5, -1),
    (16, 13, 8, 1049),
    (16, 13, 9, -1),
    (18, 14, 5, -1),
    (18, 15, 5, 898),
    (18, 13, 8, -1),
    (18, 14, 8, 898),
    (18, 7, 11, -1),
    (18, 8, 11, 898),
    (19, 15, 5, 1050),
    (19, 14, 8, 1049),
    (19, 8, 11, 1049),
    (20, 15, 5, -1),
    (20, 16, 5, 898),
    (20, 14, 8, -1),
    (20, 15, 8, 898),
    (20, 9, 10, 1049),
    (20, 8, 11, -1),
    (21, 5, 5, -1),
    (21, 16, 5, 1050),
    (21, 15, 8, 1049),
    (22, 16, 4, 1049),
    (22, 5, 5, 438),
    (22, 16, 5, -1),
    (22, 14, 7, 1049),
    (22, 15, 8, -1),
    (22, 9, 10, -1),
    (22, 10, 10, 898),
    (23, 16, 4, 900),
    (23, 5, 5, -1),
    (23, 10, 10, 1049),
    (26, 17, 3, 1049),
    (26, 16, 4, -1),
    (26, 14, 7, -1),
    (26, 14, 8, 900),
    (26, 9, 10, 1050),
    (26, 10, 10, -1),
    (27, 17, 3, 900),
    (27, 14, 8, 1049),
    (27, 9, 10, 1049),
    (28, 17, 2, 1049),
    (28, 17, 3, -1),
    (28, 14, 8, -1),
    (28, 15, 8, 898),
    (28, 9, 10, -1),
    (28, 10, 10, 898),
    (29, 17, 2, 900),
    (29, 15, 8, 1049),
    (29, 10, 10, 1049),
    (30, 17, 1, 1049),
    (30, 17, 2, -1),
    (30, 15, 8, -1),
    (30, 16, 9, 900),
    (30, 9, 10, 1050),
    (30, 10, 10, -1),
    (41, 17, 1, 900),
    (41, 16, 9, 1049),
    (41, 9, 10, 1049),
    (42, 9, 10, -1),
    (42, 10, 10, 898),
    (43, 10, 10, 1049),
    (44, 16, 0, 1049),
    (44, 17, 1, -1),
    (44, 16, 9, -1),
    (44, 17, 10, 900),
    (45, 16, 0, 900),
    (45, 17, 10, 1049),
    (46, 16, 0, -1),
    (46, 17, 0, 898),
    (46, 10, 10, -1),
    (46, 11, 10, 898),
    (46, 17, 10, -1),
    (46, 17, 11, 900),
    (47, 17, 0, 900),
    (47, 11, 10, 1049),
    (47, 17, 11, 1049),
    (48, 17, 0, -1),
    (48, 17, 1, 900),
    (48, 10, 10, 1050),
    (48, 11, 10, -1),
    (48, 17, 10, 1049),
    (48, 17, 11, -1),
    (49, 10, 10, 1049),
    (50, 16, 9, 1049),
    (50, 10, 10, -1),
    (50, 11, 10, 898),
    (50, 17, 10, -1),
    (51, 11, 10, 1049),
    (52, 17, 0, 1049),
    (52, 17, 1, -1),
    (53, 17, 0, 900),
    (54, 16, 0, 1050),
    (54, 17, 0, -1),
    (54, 8, 6, -1),
    (54, 9, 7, 493),
    (54, 16, 8, 1049),
    (54, 16, 9, -1),
    (55, 16, 0, 900),
    (55, 9, 7, 494),
    (56, 16, 0, -1),
    (56, 17, 1, 900),
    (56, 9, 7, -1),
    (56, 10, 7, 496),
    (56, 15, 8, 1050),
    (56, 16, 8, -1),
    (57, 10, 7, 494),
    (57, 15, 8, 1049),
    (58, 10, 7, -1),
    (58, 11, 8, 493),
    (58, 15, 8, -1),
    (58, 16, 9, 900),
    (58, 10, 10, 1050),
    (58, 11, 10, -1),
    (59, 11, 8, 494),
    (59, 16, 9, 1049),
    (59, 10, 10, 1049),
];

#[test]
#[ignore = "needs the original game files in binary/"]
fn a_weapon_found_and_dropped_on_the_weapon_box_is_that_of_the_original() {
    const WHIP: u16 = 1;
    const MACHETE: u16 = 14;
    let game = load();
    let input = "15 -
1 left
1 -
4 action+attack
1 -
1 left
2 -
1 action+attack
3 -
mouse move 380 15
mouse left-down 380 15
1 -
mouse left-up 380 15
9 -
mouse move 388 260
mouse left-down 388 260
1 -
mouse left-up 388 260
5 -
4 action+attack
10 -";
    let states = after_change_zone(&game, 321, Some(Position { x: 6, y: 5 }), input);
    check_hero_and_random(&states, ORIGINAL_WEAPON_TICKS);
    assert_eq!(object_changes(&states, 7), ORIGINAL_WEAPON_OBJECT_CHANGES);
    for (state, tick) in states.iter().zip(1..) {
        let weapon = if tick < 41 { WHIP } else { MACHETE };
        assert_eq!(state.world.weapon, Some(weapon), "tick {tick}");
        assert_eq!(
            state.world.inventory.is_empty(),
            tick < 26,
            "inventory, tick {tick}"
        );
    }
}
