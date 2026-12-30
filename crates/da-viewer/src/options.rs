//! The arguments of the program.

use std::path::PathBuf;
use std::time::Duration;

use da_pilot::Program;

pub const USAGE: &str = "usage: da-viewer [options] [game-folder]

game-folder            the folder with the files of the original game
--data-folder FOLDER   keep the options and the copy of the game files in FOLDER
--cpu                  draw with the CPU
--notices              show the licenses of the work of other projects in the program
--demo                 a computer player plays random worlds of the games, one after the
                       other; the options and the saves do not change
--demo-record FOLDER   the same, and keep a record of each game in FOLDER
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
                "--demo" => {
                    options
                        .program
                        .get_or_insert(Program::Demo { record: None });
                }
                "--demo-record" => {
                    let record = Some(value()?.into());
                    options.program = Some(Program::Demo { record });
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
            Some(Program::Demo { record })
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
