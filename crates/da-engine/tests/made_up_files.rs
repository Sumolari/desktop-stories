//! Plays the made-up game files.

mod common;

use std::collections::BTreeSet;
use std::fmt::Write;
use std::sync::Mutex;

use da_engine::generator::{self, GeneratedWorld, History, Options, Point, ZoneMemory};
use da_engine::yoda::{Chain, FIRST_ZONE, PLANETS};
use da_engine::{CRand, GameState, Random, world_file};
use da_formats::{GameData, opcode};
use da_test_files::{indy, yoda};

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

fn yoda_game() -> GameData {
    GameData::from_bytes(&yoda::data_file(), &yoda::program_file()).unwrap()
}

/// As [`the_generator_makes_many_worlds_of_each_size`], for the planets of Yoda Stories. The
/// number of won games decides which goals of the second planet can come.
#[test]
fn the_generator_makes_many_worlds_of_each_planet() {
    const WORLDS: i32 = 14;
    const SEEDS_FOR_EACH_WORLD: i32 = 8;
    let game = yoda_game();
    for (planet, world_size) in PLANETS.flat_map(|planet| (1..=3).map(move |size| (planet, size))) {
        let mut history = History::default();
        for number in 0..WORLDS {
            let options = Options {
                planet,
                world_size,
                history,
                games_won: u16::try_from(number).unwrap(),
                ..Options::default()
            };
            let first = number * SEEDS_FOR_EACH_WORLD;
            let seeds = first..first + SEEDS_FOR_EACH_WORLD;
            let mut zones = ZoneMemory::new(&game);
            let world = generator::generate(&game, &mut zones, &options, seeds)
                .unwrap_or_else(|| panic!("no world {number} of size {world_size} on {planet}"));
            assert_eq!(world.start_zone(), Some(FIRST_ZONE));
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
            state_text(state)
        });
        scripts.lock().unwrap().extend(ran);
    });
    // "Clicked on" is always false in the engine. "Game lost" is always false in the
    // original too, because the scripts of the zone for a lost game do not run.
    assert_all_commands_ran(
        &game,
        &scripts.into_inner().unwrap(),
        (
            0..=opcode::conditions::HEALTH_BELOW,
            0..=opcode::instructions::NO_DROP_SOUND,
        ),
        [
            &[
                opcode::conditions::CLICKED_ON,
                NO_KNOWN_USE[0],
                opcode::conditions::GAME_LOST,
            ],
            &NO_KNOWN_USE,
        ],
    );
}

/// The worlds that the original Yoda Stories made from the same data file (`YODESK.EXE` in
/// Windows 95, read from its memory on 2026-12-31). For each world:
/// - the planet, the size, the number of won games, the seed, and the goals before it,
/// - the goal, the two lists of puzzles, and each cell of the planet (P) and of Dagobah (D),
/// - the goals to write to the history, and the state of the random numbers.
const YODA_WORLDS_OF_THE_ORIGINAL: &str = include_str!("records/made_up_yoda_worlds.txt");

#[test]
fn the_yoda_worlds_are_those_of_the_original_program() {
    let game = yoda_game();
    let records: Vec<_> = YODA_WORLDS_OF_THE_ORIGINAL
        .split("world ")
        .skip(1)
        .collect();
    assert_eq!(records.len(), 9);
    for record in records {
        let (heading, record) = record.split_once('\n').unwrap();
        let (world, _) = yoda_world(&game, heading);
        assert_eq!(yoda_world_text(&world), record, "world {heading}");
    }
}

/// The world for the planet, the size, the number of won games, the seed, and the goals
/// before it.
fn yoda_world(game: &GameData, heading: &str) -> (GeneratedWorld, ZoneMemory) {
    let numbers: Vec<u16> = heading.split(',').map(|n| n.parse().unwrap()).collect();
    let options = Options {
        planet: numbers[0],
        world_size: numbers[1],
        games_won: numbers[2],
        history: History {
            recent_goals: numbers[4..].to_vec(),
            ..History::default()
        },
        ..Options::default()
    };
    let mut zones = ZoneMemory::new(game);
    let world = generator::attempt(game, &mut zones, &options, numbers[3].into()).unwrap();
    (world, zones)
}

/// The world in the form of [`YODA_WORLDS_OF_THE_ORIGINAL`].
fn yoda_world_text(world: &GeneratedWorld) -> String {
    let yoda = world.yoda.as_ref().unwrap();
    let list = |puzzles: &[Option<u16>]| -> Vec<i32> {
        puzzles.iter().map(|&puzzle| number(puzzle)).collect()
    };
    let mut text = format!(
        "seed {}\ngoal {} item {} score {}\nA {:?}\nB {:?}\n",
        world.seed,
        world.goal,
        number(world.goal_item),
        world.score_weight,
        list(&world.gate_puzzles),
        list(&yoda.second_puzzles),
    );
    for (name, cells) in [("P", &yoda.planet_cells[..]), ("D", &world.cells[..])] {
        for (index, cell) in cells
            .iter()
            .enumerate()
            .filter(|(_, cell)| cell.zone.is_some())
        {
            let chain = match cell.chain {
                None => -1,
                Some(Chain::First) => 1,
                Some(Chain::Second) => 0,
            };
            // The original has no kinds in the cells of Dagobah.
            let kind = if name == "P" { number(cell.kind) } else { 0 };
            writeln!(
                text,
                "{name} {index} zone {} kind {kind} gate {} {} need {} {} give {} {} char {} chain {chain}",
                number(cell.zone),
                number(cell.gate),
                number(cell.second_gate),
                number(cell.needed_item),
                number(cell.second_needed_item),
                number(cell.given_item),
                number(cell.second_given_item),
                number(cell.hotspot_item),
            )
            .unwrap();
        }
    }
    let (goals, random) = (&world.history.recent_goals, world.random.state());
    writeln!(text, "recent {goals:?}\nrand {random}").unwrap();
    text
}

/// The number of the original: -1 for none.
fn number<T: TryInto<i32>>(value: Option<T>) -> i32 {
    value.map_or(-1, |value| value.try_into().ok().unwrap())
}

/// As [`the_plays_go_as_in_the_original_program`], for `YODESK.EXE` in Windows 95 on
/// 2026-12-31. The first line of a play is the heading of a world of
/// [`YODA_WORLDS_OF_THE_ORIGINAL`].
#[test]
fn the_yoda_plays_go_as_in_the_original_program() {
    let game = yoda_game();
    let scripts = Mutex::new(BTreeSet::new());
    common::for_each_play("made_up_yoda_plays", |name, play| {
        let mut lines = play.lines();
        let heading = lines.next().and_then(|line| line.strip_prefix("world "));
        let (world, zones) = yoda_world(&game, heading.expect("the world of the play"));
        let start = common::start(&game, &world, &zones);
        let ran = common::replay(&game, start, name, lines, |state| {
            assert_saves_and_opens(&game, name, state);
            state_text(state)
        });
        scripts.lock().unwrap().extend(ran);
    });
    let conditions = (0..=opcode::conditions::HEALTH_BELOW)
        .chain(opcode::conditions::FIRST_YODA..=opcode::conditions::GAMES_WON_ABOVE);
    let instructions = (0..=opcode::instructions::NO_DROP_SOUND)
        .chain(opcode::instructions::FIRST_YODA..=opcode::instructions::ADD_HEALTH);
    // Yoda Stories has no "random rolled" and no "redraw zone".
    assert_all_commands_ran(
        &game,
        &scripts.into_inner().unwrap(),
        (conditions, instructions),
        [
            &[
                opcode::conditions::CLICKED_ON,
                NO_KNOWN_USE[0],
                opcode::conditions::GAME_LOST,
                opcode::conditions::RANDOM_ROLLED,
            ],
            &[
                NO_KNOWN_USE[0],
                NO_KNOWN_USE[1],
                opcode::instructions::REDRAW_ZONE,
            ],
        ],
    );
}

fn state_text(state: &GameState) -> String {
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

/// The numbers of commands that no script of the games uses.
const NO_KNOWN_USE: [u16; 2] = [7, 8];

/// The scripts of the plays use all `commands` (conditions and instructions) that are not in
/// `never`.
fn assert_all_commands_ran<C, I>(
    game: &GameData,
    scripts: &BTreeSet<(u16, usize)>,
    (all_conditions, all_instructions): (C, I),
    never: [&[u16]; 2],
) where
    C: Iterator<Item = u16>,
    I: Iterator<Item = u16>,
{
    let (mut conditions, mut instructions) = (BTreeSet::new(), BTreeSet::new());
    for (zone, action) in scripts {
        let action = &game.actions[zone][*action];
        conditions.extend(action.conditions.iter().map(|command| command.opcode));
        instructions.extend(action.instructions.iter().map(|command| command.opcode));
    }
    let missing: Vec<u16> = all_conditions
        .filter(|code| !conditions.contains(code))
        .collect();
    assert_eq!(missing, never[0], "conditions");
    let missing: Vec<u16> = all_instructions
        .filter(|code| !instructions.contains(code))
        .collect();
    assert_eq!(missing, never[1], "instructions");
}
