//! The arguments of the program.

use std::path::PathBuf;
use std::time::Duration;

use da_pilot::{DemoOptions, Program};

pub const USAGE: &str = "usage: da-viewer [options] [game-folder]

game-folder            the folder with the files of the original game
--data-folder FOLDER   keep the options and the copy of the game files in FOLDER
--cpu                  draw with the CPU
--notices              show the licenses of the work of other projects in the program
--demo                 a computer player plays small random worlds of the games, one after
                       the other; the options and the saves do not change
--demo-game GAME       a demo of only this game: indy or yoda
--demo-size SIZE       a demo with worlds of this size: small, medium, large or random
--demo-seed NUMBER     a demo of the world of this seed, again and again
--demo-difficulty N    a demo with this difficulty, from 1 to 100
--demo-ticks NUMBER    a demo that starts the next game after this number of ticks, about
                       7 in a second
--demo-record FOLDER   a demo that keeps a record of each game in FOLDER
--replay FOLDER        show the game of a record (a folder in the FOLDER of --demo-record)
Debug builds only:
--muted                keep the sound off; the sound setting of the game does not change
--snapshot FILE MS     write the frame to the PNG file FILE after MS milliseconds, and end
--keys CODES           press these keys, for example Tab,Enter: one each half second,
                       after the first 2 seconds
--perf                 play a scripted keyboard, log the frame times of each step, and end";

#[expect(clippy::struct_excessive_bools, reason = "independent switches")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub game_folder: Option<PathBuf>,
    pub data_folder: Option<PathBuf>,
    pub cpu: bool,
    pub notices: bool,
    pub muted: bool,
    pub snapshot: Option<(PathBuf, Duration)>,
    pub keys: Vec<String>,
    pub perf: bool,
    pub program: Option<Program>,
    /// The debug mode of the game: only a debug build has it.
    pub debug: bool,
}

impl Options {
    /// Reads the arguments after the program name.
    pub fn read(arguments: impl IntoIterator<Item = String>, debug: bool) -> Result<Self, String> {
        let mut options = Self {
            debug,
            ..Self::default()
        };
        let mut arguments = arguments.into_iter();
        let mut demo = false;
        let mut demo_options: Vec<(String, String)> = Vec::new();
        let mut record = None;
        while let Some(argument) = arguments.next() {
            let mut value = || {
                arguments
                    .next()
                    .ok_or_else(|| format!("{argument} needs a value\n{USAGE}"))
            };
            match argument.as_str() {
                "--data-folder" => options.data_folder = Some(value()?.into()),
                "--cpu" => options.cpu = true,
                "--notices" => options.notices = true,
                "--demo" => demo = true,
                "--demo-record" => record = Some(value()?.into()),
                flag if DemoOptions::FLAGS.contains(&flag) => {
                    let value = value()?;
                    demo_options.push((argument, value));
                }
                "--replay" => options.program = Some(Program::Replay(value()?.into())),
                "--muted" if debug => options.muted = true,
                "--perf" if debug => options.perf = true,
                "--keys" if debug => {
                    options.keys = value()?.split(',').map(str::to_owned).collect();
                }
                "--snapshot" if debug => {
                    let path = value()?.into();
                    let delay = value()?
                        .parse()
                        .map_err(|error| format!("--snapshot: {error}\n{USAGE}"))?;
                    options.snapshot = Some((path, Duration::from_millis(delay)));
                }
                _ if argument.starts_with('-') || options.game_folder.is_some() => {
                    return Err(format!("unknown argument {argument}\n{USAGE}"));
                }
                _ => options.game_folder = Some(argument.into()),
            }
        }
        if demo || record.is_some() || !demo_options.is_empty() {
            let arguments = demo_options.iter().map(|(flag, value)| (&**flag, &**value));
            let demo = Program::Demo {
                record,
                options: DemoOptions::read(arguments)
                    .map_err(|error| format!("{error}\n{USAGE}"))?,
            };
            options.program.get_or_insert(demo);
        }
        // A demo has no debug tools on the screen.
        options.debug &= options.program.is_none();
        Ok(options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(arguments: &[&str], debug: bool) -> Result<Options, String> {
        Options::read(arguments.iter().map(|&text| text.to_owned()), debug)
    }

    #[test]
    fn the_arguments_give_the_options() {
        let options = read(
            &[
                "--data-folder",
                "data",
                "--cpu",
                "--snapshot",
                "a.png",
                "50",
                "game",
            ],
            true,
        )
        .expect("options");
        assert_eq!(options.data_folder, Some("data".into()));
        assert_eq!(options.game_folder, Some("game".into()));
        assert!(options.cpu && options.debug && !options.muted);
        assert_eq!(
            options.snapshot,
            Some(("a.png".into(), Duration::from_millis(50)))
        );
    }

    #[test]
    fn a_demo_is_in_all_builds_and_shows_no_debug_tools() {
        let demo = |record: Option<&str>| {
            let record = record.map(Into::into);
            let options = DemoOptions::default();
            Some(Program::Demo { record, options })
        };
        for debug in [false, true] {
            let options = read(&["--demo"], debug).expect("options");
            assert_eq!((options.program, options.debug), (demo(None), false));
        }
        for arguments in [
            &["--demo", "--demo-record", "games"][..],
            &["--demo-record", "games", "--demo"],
        ] {
            let options = read(arguments, false).expect("options");
            assert_eq!(options.program, demo(Some("games")));
        }
        let options = read(&["--replay", "games/0001"], false).expect("options");
        assert_eq!(options.program, Some(Program::Replay("games/0001".into())));
        assert!(read(&["--demo-record"], false).is_err());
    }

    #[test]
    fn the_options_of_a_demo_start_it_and_go_with_a_record() {
        let demo = |record: Option<&str>| {
            Some(Program::Demo {
                record: record.map(Into::into),
                options: DemoOptions {
                    game: Some(da_formats::GameKind::Yoda),
                    seed: Some(42),
                    ..DemoOptions::default()
                },
            })
        };
        let list = ["--demo-game", "yoda", "--demo-seed", "42"];
        for (arguments, record) in [
            (&[][..], None),
            (&["--demo"], None),
            (&["--demo-record", "games"], Some("games")),
        ] {
            for arguments in [[&list[..], arguments].concat(), [arguments, &list].concat()] {
                let options = read(&arguments, false).expect("options");
                assert_eq!(options.program, demo(record), "{arguments:?}");
            }
        }
        let error = read(&["--demo-size", "9"], false).expect_err("an error");
        assert!(error.contains("small, medium") && error.contains("usage:"));
        assert!(read(&["--demo-seed"], false).is_err());
    }

    #[test]
    fn a_wrong_argument_shows_the_usage() {
        for wrong in [&["--data-folder"][..], &["--no"], &["game", "other"]] {
            let error = read(wrong, true).expect_err("an error");
            assert!(error.contains("usage:"), "{error}");
        }
    }

    #[test]
    fn a_release_build_has_no_debug_arguments() {
        assert!(read(&["--muted"], false).is_err());
        assert!(read(&["--muted"], true).is_ok_and(|options| options.muted));
        assert!(read(&["--perf"], false).is_err());
        assert!(read(&["--perf"], true).is_ok_and(|options| options.perf));
        assert!(read(&["--keys", "Tab"], false).is_err());
        assert!(
            read(&["--keys", "Tab,Enter"], true)
                .is_ok_and(|options| options.keys == ["Tab", "Enter"])
        );
    }
}
