use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use da_formats::GameKind;
use da_pilot::{Speed, Style, game_of_name};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub game: GameKind,
    pub out: PathBuf,
    pub app: Option<PathBuf>,
    pub speed: Speed,
    pub time: Option<Duration>,
    pub count: u32,
    pub first_seed: i32,
    pub jobs: usize,
    pub tick_limit: u64,
    pub keep_all: bool,
    /// The styles of the plays of each world.
    pub styles: Vec<Style>,
}

impl Options {
    pub fn read(words: &[&str]) -> Result<Self, String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs());
        let mut options = Self {
            game: GameKind::Indy,
            out: PathBuf::from(format!("target/playtest/{now}")),
            app: None,
            speed: Speed::Fast,
            time: None,
            count: 40,
            first_seed: 1,
            jobs: 0,
            tick_limit: 40_000,
            keep_all: false,
            styles: vec![Style::Solve, Style::Roam],
        };
        let mut words = words.iter();
        while let Some(&name) = words.next() {
            let mut value = || {
                words
                    .next()
                    .copied()
                    .ok_or_else(|| format!("{name} needs a value"))
            };
            match name {
                "--game" => {
                    let game = value()?;
                    options.game =
                        game_of_name(game).ok_or_else(|| format!("{name}: no game {game}"))?;
                }
                "--out" => options.out = PathBuf::from(value()?),
                "--app" => options.app = Some(PathBuf::from(value()?)),
                "--real-time" => options.speed = Speed::Real,
                "--keep-all" => options.keep_all = true,
                "--hours" => {
                    let hours: f64 = number(name, value()?)?;
                    let time = Duration::try_from_secs_f64(hours * 3600.0);
                    options.time = Some(time.map_err(|error| format!("{name}: {error}"))?);
                }
                "--count" => options.count = number(name, value()?)?,
                "--first-seed" => options.first_seed = number(name, value()?)?,
                "--jobs" => options.jobs = number(name, value()?)?,
                "--tick-limit" => options.tick_limit = number(name, value()?)?,
                "--styles" => {
                    options.styles = match value()? {
                        "solve" => vec![Style::Solve],
                        "roam" => vec![Style::Roam],
                        "both" => vec![Style::Solve, Style::Roam],
                        other => return Err(format!("{name}: no style {other}")),
                    }
                }
                _ => return Err(format!("no option {name}")),
            }
        }
        if options.jobs == 0 {
            options.jobs = if options.app.is_some() { 1 } else { 8 };
        }
        Ok(options)
    }
}

fn number<T: std::str::FromStr>(name: &str, value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("{name}: {value} is not a number"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_have_values_and_defaults() {
        let options = Options::read(&["--hours", "0.5", "--out", "x", "--app", "a"]);
        let options = options.expect("good options");
        assert_eq!(options.time, Some(Duration::from_mins(30)));
        assert_eq!((options.jobs, options.speed), (1, Speed::Fast));
        assert_eq!(Options::read(&[]).map(|options| options.jobs), Ok(8));
        let roam = Options::read(&["--styles", "roam"]).map(|options| options.styles);
        assert_eq!(roam, Ok(vec![Style::Roam]));
        let yoda = Options::read(&["--game", "yoda"]).map(|options| options.game);
        assert_eq!(yoda, Ok(GameKind::Yoda));
    }

    #[test]
    fn a_wrong_option_is_an_error() {
        for words in [
            &["--count"][..],
            &["--count", "x"],
            &["--x"],
            &["--hours", "-1"],
            &["--styles", "fast"],
            &["--game", "chess"],
        ] {
            assert!(Options::read(words).is_err(), "{words:?}");
        }
    }
}
