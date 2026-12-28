//! Plays whole games of the program, again and again, and reports the problems. See
//! `README.md` of this crate.

mod options;
mod play;
mod report;
mod run;
mod watch;

use std::path::Path;
use std::process::ExitCode;

const HELP: &str = "\
da-playtest run [OPTIONS]     play many worlds, and write a report
  --game G            indy (default) or yoda
  --out FOLDER        the folder of the results (default: target/playtest/<time>)
  --app FILE          play in this app (the program file in the .app), not without a window
  --real-time         play at the speed of a player (default: as fast as possible)
  --hours N           stop after N hours (default: play --count worlds)
  --count N           the number of worlds (default: 40)
  --styles S          solve, roam or both (default): each world is played to win it
                      (solve), and with random choices (roam, a shorter play)
  --first-seed N      the seed of the first world (default: 1)
  --jobs N            the plays at the same time (default: 8 without a window, 1 in an app)
  --tick-limit N      stop a play that solves after N ticks of the game, about 27 ms each
                      (default: 40000); a play that roams stops after N / 4
  --keep-all          keep the files of all the plays, also of the good ones
da-playtest replay FOLDER [ZONE...]
                              play the record of a play again, compare, and show the last
                              state, also a map of these zones
da-playtest play FOLDER       play the plan in FOLDER (the run command uses it)
";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match words.as_slice() {
        ["run", rest @ ..] => options::Options::read(rest).and_then(|options| run::run(&options)),
        ["play", folder] => play::play(Path::new(folder)),
        ["replay", folder, zones @ ..] => play::replay(Path::new(folder), zones),
        _ => Err(HELP.to_owned()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
