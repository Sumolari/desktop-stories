//! Gives recorded plays to the engine.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use da_engine::generator::{GeneratedWorld, ZoneMemory};
use da_engine::{Buttons, Command, Event, GameState, MouseAction, MouseEvent, Point};
use da_formats::GameData;

/// Runs `check` with the name and the text of each play in `tests/<folder>`, all at the same
/// time.
pub fn for_each_play(folder: &str, check: impl Fn(&str, &str) + Sync) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(folder);
    let plays: Vec<_> = std::fs::read_dir(folder)
        .expect("the folder of the plays")
        .map(|entry| entry.expect("a play").path())
        .collect();
    assert_ne!(plays.len(), 0);
    std::thread::scope(|scope| {
        for play in &plays {
            let check = &check;
            scope.spawn(move || {
                let text = std::fs::read_to_string(play).expect("a play");
                check(&play.display().to_string(), &text);
            });
        }
    });
}

/// The start of a play in `world`, with the clock of the recorded plays.
pub fn start(game: &GameData, world: &GeneratedWorld, zones: &ZoneMemory) -> GameState {
    let mut state = GameState::start_world(game, world, zones).expect("a start state");
    state.set_tick_length(Duration::from_millis(140));
    state.controls.repeat_delay = Duration::ZERO;
    state
}

/// Gives the input of `lines` to the game, and compares each "state" line with the text of
/// `describe` for the state at that time. Returns the zone and the place of each script that
/// ran.
pub fn replay<'a>(
    game: &GameData,
    mut state: GameState,
    name: &str,
    lines: impl Iterator<Item = &'a str>,
    describe: impl Fn(&GameState) -> String,
) -> BTreeSet<(u16, usize)> {
    let mut scripts = BTreeSet::new();
    let mut give = |state: &GameState, command| {
        let outcome = state.apply(game, command);
        scripts.extend(outcome.events.iter().filter_map(|event| match event {
            Event::ActionStarted { zone, action } => Some((*zone, *action)),
            _ => None,
        }));
        outcome.state
    };
    for line in lines {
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
                    state = give(&state, Command::Tick(buttons));
                }
            }
            "press" => state = give(&state, mouse(MouseAction::LeftDown)),
            "release" => state = give(&state, mouse(MouseAction::LeftUp)),
            "move" => state = give(&state, mouse(MouseAction::Move)),
            "scroll" => {
                state.controls.inventory_scroll = u16::try_from(number(1)).expect("a row");
            }
            "leave" => state.controls.cursor = None,
            "state" => assert_eq!(describe(&state), line, "{name}, tick {}", state.tick),
            other => panic!("{name}: {other} is not a line of a play"),
        }
    }
    scripts
}
