//! Plays the made-up game files.

mod common;

use std::collections::BTreeSet;
use std::fmt::Write;
use std::sync::Mutex;

use da_engine::generator::{self, GeneratedWorld, History, Options, Point, ZoneMemory};
use da_engine::{CRand, GameState, Random, world_file};
use da_formats::{GameData, opcode};
use da_test_files::indy;

fn game() -> GameData {
    GameData::from_bytes(&indy::data_file(), &indy::program_file()).unwrap()
}

/// The original takes a new seed until a world works, so a game without enough zones would
/// not start. Each world here gets the history of the world before it.
#[test]
fn the_generator_makes_many_worlds_of_each_size() {
    const WORLDS: i32 = 40;
    const SEEDS_FOR_EACH_WORLD: i32 = 5;
    let game = game();
    for world_size in 1..=3 {
        let mut history = History::default();
        for number in 0..WORLDS {
            let options = Options {
                world_size,
                history,
                ..Options::default()
            };
            let first = number * SEEDS_FOR_EACH_WORLD;
            let seeds = first..first + SEEDS_FOR_EACH_WORLD;
            let mut zones = ZoneMemory::new(&game);
            let world = generator::generate(&game, &mut zones, &options, seeds)
                .unwrap_or_else(|| panic!("no world {number} of size {world_size}"));
            let empty = world.cells.iter().zip(world.plan);
            let missing =
                empty.filter(|(cell, mark)| !matches!(mark, 0 | 305) && cell.zone.is_none());
            assert_eq!(missing.count(), 0, "world {number} of size {world_size}");
            assert_eq!(world.start_zone(), Some(indy::START_ZONE));
            history = world.history;
        }
    }
}

/// The worlds that the original program made from the same data file (`DESKADV.EXE` in
/// Windows 3.11, read from the memory of the machine on 2026-12-31). For each world:
/// - its seed and size,
/// - for each cell with a zone: x, y, zone, kind, gate, needed item, given item and person,
/// - the history lines that the program wrote to `DESKADV.INI`.
///
/// The first world of each size has an empty history. The next one continues from it. The
/// record must be made again when the made-up game gets other zones, hotspots, items or
/// puzzles.
const WORLDS_OF_THE_ORIGINAL: &str = include_str!("records/made_up_worlds.txt");

#[test]
fn the_worlds_are_those_of_the_original_program() {
    let game = game();
    let mut zones = ZoneMemory::new(&game);
    let mut size_before = None;
    let mut history = History::default();
    let mut count = 0;
    for record in WORLDS_OF_THE_ORIGINAL.split_inclusive("world ").skip(1) {
        let record = record.trim_end_matches("world ");
        let mut heading = record.split_whitespace();
        let seed: i32 = heading.next().unwrap().parse().unwrap();
        let world_size: u16 = heading.nth(1).unwrap().parse().unwrap();
        if size_before == Some(world_size) {
            zones.reload(&game);
        } else {
            zones = ZoneMemory::new(&game);
            history = History::default();
        }
        size_before = Some(world_size);
        let options = Options {
            world_size,
            history,
            ..Options::default()
        };
        let world = generator::attempt(&game, &mut zones, &options, seed).unwrap();
        assert_eq!(world_text(&world, world_size), record);
        history = world.history;
        count += 1;
    }
    assert_eq!(count, 6);
}

/// The world in the form of [`WORLDS_OF_THE_ORIGINAL`].
fn world_text(world: &GeneratedWorld, size: u16) -> String {
    let mut text = format!("{} size {size}\n", world.seed);
    for (index, cell) in world.cells.iter().enumerate() {
        let Some(zone) = cell.zone else {
            continue;
        };
        let Point { x, y } = Point::from_index(index);
        write!(text, "{x} {y} {zone}").unwrap();
        let gate = cell.gate.map(|gate| u16::try_from(gate).unwrap());
        for value in [
            cell.kind,
            gate,
            cell.needed_item,
            cell.given_item,
            cell.hotspot_item,
        ] {
            match value {
                Some(value) => write!(text, " {value}").unwrap(),
                None => text.push_str(" -"),
            }
        }
        text.push('\n');
    }
    for (key, value) in History::entries(world) {
        writeln!(text, "{key}={value}").unwrap();
    }
    text
}

/// The plays in `made_up_plays/`. The original program (`DESKADV.EXE` in Windows 3.11) got
/// the same input on 2026-12-31, and after each tick its state was the same as the state of
/// the engine: random numbers, hero, tiles, hotspots, scripts, characters, items, health,
/// world map, sounds and texts. A play has a part of the state for one tick in 50. Like the
/// worlds, the plays must be made again when the made-up game changes.
#[test]
fn the_plays_go_as_in_the_original_program() {
    let game = game();
    let scripts = Mutex::new(BTreeSet::new());
    common::for_each_play("made_up_plays", |name, play| {
        let mut lines = play.lines();
        let mut numbers = |heading: &str| -> Vec<i32> {
            let line = lines.next().and_then(|line| line.strip_prefix(heading));
            line.unwrap_or_else(|| panic!("{name}: no {heading}"))
                .split(',')
                .map(|number| number.parse().unwrap())
                .collect()
        };
        let world = numbers("world ");
        let items = |numbers: Vec<i32>| -> Vec<u16> {
            let numbers = numbers.into_iter().map(u16::try_from);
            numbers.collect::<Result<_, _>>().unwrap()
        };
        let options = Options {
            world_size: u16::try_from(world[0]).unwrap(),
            history: History {
                used_zones: items(numbers("used zones ")),
                recent_goals: items(numbers("recent goals ")),
            },
            ..Options::default()
        };
        let mut zones = ZoneMemory::new(&game);
        let world = generator::attempt(&game, &mut zones, &options, world[1]).unwrap();
        let start = common::start(&game, &world, &zones);
        let ran = common::replay(&game, start, name, lines, |state| {
            assert_saves_and_opens(&game, name, state);
            let world = &state.world;
            let items: Vec<String> = world.inventory.iter().map(u16::to_string).collect();
            format!(
                "state {} zone {} at {},{} health {},{} items {}",
                state.random.clone().rand(),
                world.zone,
                world.hero.position.x,
                world.hero.position.y,
                world.health.level,
                world.health.points,
                items.join(",")
            )
        });
        scripts.lock().unwrap().extend(ran);
    });
    assert_all_commands_ran(&game, &scripts.into_inner().unwrap());
}

/// The world file of a state gives a state with the same world file.
fn assert_saves_and_opens(game: &GameData, name: &str, state: &GameState) {
    if !world_file::can_save(state) {
        return;
    }
    let file = world_file::save(state, game).unwrap();
    let again = world_file::load(&file, game, Random::from(CRand::new(1))).unwrap();
    let second = world_file::save(&again, game).unwrap();
    assert!(file == second, "{name}, tick {}: other file", state.tick);
}

/// The scripts of the plays use each command of Indiana Jones that can run. "Clicked on" is
/// always false in the engine. "Game lost" is always false in the original too, because the
/// scripts of the zone for a lost game do not run. The numbers 7 and 8 have no known use.
fn assert_all_commands_ran(game: &GameData, scripts: &BTreeSet<(u16, usize)>) {
    let (mut conditions, mut instructions) = (BTreeSet::new(), BTreeSet::new());
    for (zone, action) in scripts {
        let action = &game.actions[zone][*action];
        conditions.extend(action.conditions.iter().map(|command| command.opcode));
        instructions.extend(action.instructions.iter().map(|command| command.opcode));
    }
    let missing = |last: u16, ran: &BTreeSet<u16>| -> Vec<u16> {
        (0..=last).filter(|opcode| !ran.contains(opcode)).collect()
    };
    let never = [
        opcode::conditions::CLICKED_ON,
        7,
        opcode::conditions::GAME_LOST,
    ];
    assert_eq!(
        missing(opcode::conditions::HEALTH_BELOW, &conditions),
        never
    );
    assert_eq!(
        missing(opcode::instructions::NO_DROP_SOUND, &instructions),
        [7, 8]
    );
}
