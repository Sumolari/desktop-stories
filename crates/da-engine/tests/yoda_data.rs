//! Checks against the original Yoda Stories files in `binary/`, which are not in the
//! repository. Run them with `cargo test -- --ignored`.

use da_engine::generator::{self, GeneratedWorld, Options, ZoneMemory};
use da_engine::random::RandomGenerator;
use da_engine::yoda::weapon;
use da_engine::{
    Buttons, CRand, Command, Event, GameState, MouseAction, MouseEvent, Point, Random, world_file,
};
use da_formats::GameData;
use std::time::Duration;

fn load() -> GameData {
    let edition = da_test_data::YODA_SPANISH;
    GameData::from_bytes(&edition.read(edition.data), &edition.read(edition.program))
        .expect("the original data file")
}

fn options(world_size: u16, planet: u16, games_won: u16) -> Options {
    Options {
        world_size,
        games_won,
        planet,
        ..Options::default()
    }
}

fn numbers(values: &[Option<u16>]) -> Vec<u16> {
    values.iter().copied().flatten().collect()
}

/// The values of an independent model of the generator, not of the original program.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_worlds_are_those_of_the_model() {
    let data = load();
    let world = |options: &Options, seed| -> GeneratedWorld {
        generator::attempt(&data, &mut ZoneMemory::new(&data), options, seed).expect("a world")
    };
    let zone_with = |world: &GeneratedWorld, kind: u16| {
        let yoda = world.yoda.as_ref().expect("the map of Yoda Stories");
        yoda.planet_cells
            .iter()
            .find(|cell| cell.kind == Some(kind))
            .and_then(|cell| cell.zone)
    };

    let small = world(&options(1, 1, 0), 1);
    assert_eq!(small.random.state(), 3_306_937_994);
    assert_eq!((small.goal, small.score_weight), (201, 15));
    assert_eq!(numbers(&small.gate_puzzles), [17, 50, 122, 201]);
    let yoda = small.yoda.as_ref().expect("the map of Yoda Stories");
    assert_eq!(numbers(&yoda.second_puzzles), [54, 97, 201]);
    assert_eq!(zone_with(&small, 10), Some(265));

    let middle = world(&options(2, 2, 3), 1234);
    assert_eq!(middle.random.state(), 1_944_155_123);
    assert_eq!((middle.goal, middle.score_weight), (108, 11));
    assert_eq!(middle.history.recent_goals, [197, 108]);

    let large = world(&options(3, 3, 12), -98765);
    assert_eq!(large.random.state(), 725_733_231);
    assert_eq!((large.goal, large.score_weight), (198, 13));
    assert_eq!(numbers(&large.gate_puzzles), [79, 66, 71, 87, 35, 190, 198]);
}

#[test]
#[ignore = "needs the original game files in binary/"]
fn a_game_starts_on_dagobah_after_the_title() {
    let data = load();
    let mut zones = ZoneMemory::new(&data);
    let world = generator::attempt(&data, &mut zones, &options(1, 1, 0), 1).expect("a world");
    let mut state = GameState::start_world(&data, &world, &zones).expect("a start state");
    let mut zones_seen = vec![state.world.zone];
    let mut said = Vec::new();
    for _ in 0..40 {
        let outcome = state.apply(&data, Command::Tick(Buttons::default()));
        state = outcome.state;
        said.extend(outcome.events.into_iter().filter_map(|event| match event {
            Event::Said { text } => Some(text),
            _ => None,
        }));
        if zones_seen.last() != Some(&state.world.zone) {
            zones_seen.push(state.world.zone);
        }
    }
    assert_eq!(zones_seen, [0, 93]);
    assert_eq!(state.world.inventory, [weapon::SABER]);
    assert_eq!(said.len(), 1);
    assert!(said[0].contains("Dagobah"), "{said:?}");
}

/// The plays in `yoda_plays/`. The original program got the same input in Windows 95, and
/// after each tick its state was the same as the state of the engine: random numbers, hero,
/// tiles, hotspots, characters, items, health and world map. A play has the next random
/// number, the zone and the cell of the hero for one tick in 250.
#[test]
#[ignore = "needs the original game files in binary/"]
fn the_plays_go_as_in_the_original_program() {
    let data = load();
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/yoda_plays");
    let plays: Vec<_> = std::fs::read_dir(folder)
        .expect("the folder of the plays")
        .map(|entry| entry.expect("a play").path())
        .collect();
    assert_ne!(plays.len(), 0);
    std::thread::scope(|scope| {
        for play in &plays {
            let data = &data;
            scope.spawn(move || {
                let text = std::fs::read_to_string(play).expect("a play");
                replay(data, &play.display().to_string(), &text);
            });
        }
    });
}

fn replay(data: &GameData, name: &str, play: &str) {
    let mut lines = play.lines();
    let world: Vec<i32> = lines
        .next()
        .and_then(|line| line.strip_prefix("world "))
        .expect("the world of the play")
        .split(',')
        .map(|value| value.parse().expect("a number"))
        .collect();
    let value = |index: usize| u16::try_from(world[index]).expect("a world option");
    let mut options = options(value(1), value(0), value(2));
    options.history.recent_goals = (4..world.len()).map(value).collect();
    let mut zones = ZoneMemory::new(data);
    let generated = generator::generate(data, &mut zones, &options, world[3]..).expect("a world");
    let mut state = GameState::start_world(data, &generated, &zones).expect("a start state");
    state.set_tick_length(Duration::from_millis(140));
    state.controls.repeat_delay = Duration::ZERO;

    for (index, line) in lines.enumerate() {
        let words: Vec<&str> = line.split(' ').collect();
        let number = |index: usize| words[index].parse::<i32>().expect("a number");
        let mouse = |action| {
            let at = Point {
                x: number(1),
                y: number(2),
            };
            Command::Mouse(MouseEvent { action, at })
        };
        match words[0] {
            "hold" => {
                let buttons: Buttons = words[1].parse().expect("the names of buttons");
                for _ in 0..number(2) {
                    state = state.apply(data, Command::Tick(buttons)).state;
                }
            }
            "press" => state = state.apply(data, mouse(MouseAction::LeftDown)).state,
            "release" => state = state.apply(data, mouse(MouseAction::LeftUp)).state,
            "move" => state = state.apply(data, mouse(MouseAction::Move)).state,
            "scroll" => {
                state.controls.inventory_scroll = u16::try_from(number(1)).expect("a row");
            }
            "leave" => state.controls.cursor = None,
            "state" => {
                let hero = state.world.hero.position;
                let now = format!(
                    "state {} {} {} {}",
                    state.random.clone().rand(),
                    state.world.zone,
                    hero.x,
                    hero.y
                );
                assert_eq!(now, line, "{name}, line {}", index + 2);
            }
            other => panic!("{name}: {other} is not a line of a play"),
        }
    }
}

/// Random keys in each zone: no rule of the engine stops, and each world file that the game
/// writes on the way gives the same file again after it is read.
#[test]
#[ignore = "needs the original game files in binary/"]
fn random_keys_in_all_zones_keep_the_world_files_equal() {
    const TICKS: u32 = 400;
    let data = load();
    let mut random = CRand::new(7);
    let keys = [
        Buttons::UP,
        Buttons::DOWN,
        Buttons::LEFT,
        Buttons::RIGHT,
        Buttons::PUSH.with(Buttons::UP),
        Buttons::PUSH.with(Buttons::RIGHT),
        Buttons::ATTACK,
        Buttons::NONE,
    ];
    let mut saves = 0;
    for planet in da_engine::yoda::PLANETS {
        let mut zones = ZoneMemory::new(&data);
        let world =
            generator::generate(&data, &mut zones, &options(3, planet, 5), 1..).expect("a world");
        let yoda = world.yoda.as_ref().expect("the map of Yoda Stories");
        let start = GameState::start_world(&data, &world, &zones).expect("a start state");
        let cells = yoda.planet_cells.iter().enumerate();
        for (index, zone) in cells.filter_map(|(index, cell)| Some((index, cell.zone?))) {
            let Some(mut state) = GameState::new(&data, zone, 3) else {
                continue;
            };
            state.world.map.clone_from(&start.world.map);
            let map = state.world.map.as_mut().expect("a map");
            map.current = generator::Point {
                x: index % generator::SIDE,
                y: index / generator::SIDE,
            };
            map.current_cell_mut().visited = true;
            state.world.inventory = vec![421, 18, 511, 512, 513, 514, 794, 1432];

            for tick in 0..TICKS {
                if tick % 40 == 7 {
                    let item = state.world.inventory.first().copied().unwrap_or(18);
                    state = state.apply(&data, Command::DropItemOnHero { item }).state;
                    let items = &mut state.world.inventory;
                    let turn = items.len().min(1);
                    items.rotate_left(turn);
                }
                let input = if state.message.is_some() {
                    Buttons::ACTION
                } else {
                    keys[usize::from(random.rand()) % keys.len()]
                };
                state = state.apply(&data, Command::Tick(input)).state;
                if tick % 100 == 99
                    && world_file::can_save(&state)
                    && let Some(file) = world_file::save(&state, &data)
                {
                    saves += 1;
                    let again = world_file::load(&file, &data, Random::from(CRand::new(1)))
                        .expect("the world file");
                    let second = world_file::save(&again, &data).expect("a world file");
                    let other: Vec<usize> = (0..file.len().max(second.len()))
                        .filter(|&at| file.get(at) != second.get(at))
                        .collect();
                    assert!(
                        other.is_empty(),
                        "zone {zone}: the files differ at {:?}",
                        &other[..other.len().min(20)]
                    );
                }
            }
        }
    }
    assert!(saves > 100, "{saves} world files");
}
