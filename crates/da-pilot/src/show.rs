use std::path::PathBuf;
use std::time::Duration;

use da_formats::GameKind;
use da_frontend::Play;
use da_ui_host::UiHost;

use crate::plan::name_of_game;
use crate::{Demo, DemoOptions, LiveReplay};

/// What an app plays by itself, for people who look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    /// Worlds one after the other; with a folder, a record of each.
    Demo {
        record: Option<PathBuf>,
        options: DemoOptions,
    },
    /// The play of this folder again.
    Replay(PathBuf),
}

/// A [`Program`] that runs. The host gives it no input of a player.
pub struct Show {
    kind: Kind,
    told: bool,
}

enum Kind {
    Demo(Box<Demo>),
    Replay(Box<LiveReplay>),
}

/// What the host does after a frame of a [`Show`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    /// Load this game, the other one, and start the program again in it.
    Game(GameKind),
    End,
}

impl Program {
    /// The game that the host loads first. `games` are the games that have their files.
    ///
    /// # Errors
    /// Tells why the plan of a record cannot be read, or that the game of the options has no
    /// files. With no `games`, the host finds the game: [`Self::start`] checks it.
    pub fn first_game(&self, games: &[GameKind]) -> std::io::Result<Option<GameKind>> {
        match self {
            Self::Demo { options, .. } => match options.game {
                Some(game) if !games.is_empty() && !games.contains(&game) => Err(no_files(game)),
                Some(game) if !games.is_empty() => Ok(Some(game)),
                _ => Ok(crate::random_game(games)),
            },
            Self::Replay(folder) => LiveReplay::plan(folder).map(|plan| Some(plan.game)),
        }
    }

    /// Starts in `play`, a new game with the default options: the player uses the default
    /// keys, and a record holds no options.
    ///
    /// # Errors
    /// Tells why the files of the record cannot be read or written, or that `play` is not the
    /// game of the options.
    pub fn start(
        &self,
        play: &mut Play,
        games: Vec<GameKind>,
        now: Duration,
    ) -> std::io::Result<Show> {
        let kind = match self {
            Self::Demo { record, options } => {
                if let Some(game) = options.game.filter(|&game| game != play.game().kind) {
                    return Err(no_files(game));
                }
                let demo = Demo::start(play, games, record.as_deref(), options.clone(), now)?;
                Kind::Demo(Box::new(demo))
            }
            Self::Replay(folder) => Kind::Replay(Box::new(LiveReplay::start(folder, play, now)?)),
        };
        Ok(Show { kind, told: false })
    }
}

fn no_files(game: GameKind) -> std::io::Error {
    let text = format!(
        "--demo-game {}: the files of that game are not there",
        name_of_game(game)
    );
    std::io::Error::new(std::io::ErrorKind::NotFound, text)
}

impl Show {
    /// One frame of the host, in place of [`UiHost::frame`].
    pub fn frame(&mut self, host: &mut UiHost, play: &mut Play, now: Duration) -> bool {
        match &mut self.kind {
            Kind::Demo(demo) => demo.frame(host, play, now),
            Kind::Replay(replay) => replay.frame(host, play, now),
        }
    }

    pub fn take_log(&mut self) -> Vec<String> {
        match &mut self.kind {
            Kind::Demo(demo) => demo.take_log(),
            Kind::Replay(replay) => replay.take_log(),
        }
    }

    /// What the host does now. It gives each answer once.
    pub fn after(&mut self) -> Option<After> {
        if self.told {
            return None;
        }
        let after = match &self.kind {
            Kind::Demo(demo) => demo.next_game().map(After::Game),
            Kind::Replay(replay) => replay.done().then_some(After::End),
        };
        self.told = after.is_some();
        after
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_demo_starts_with_the_game_of_its_options() {
        const BOTH: [GameKind; 2] = [GameKind::Indy, GameKind::Yoda];
        let first = |game, games: &[GameKind]| {
            let options = DemoOptions {
                game,
                ..DemoOptions::default()
            };
            let record = None;
            Program::Demo { record, options }.first_game(games).ok()
        };
        for _ in 0..20 {
            assert_eq!(
                first(Some(GameKind::Yoda), &BOTH),
                Some(Some(GameKind::Yoda))
            );
        }
        assert_eq!(first(Some(GameKind::Yoda), &BOTH[..1]), None, "no files");
        assert_eq!(
            first(Some(GameKind::Yoda), &[]),
            Some(None),
            "the host finds it"
        );
        assert_eq!(first(None, &BOTH[..1]), Some(Some(GameKind::Indy)));
    }

    #[test]
    fn a_demo_of_the_other_game_does_not_start() {
        let mut play = Play::new(da_engine::test_game::game(), 0);
        let options = DemoOptions {
            game: Some(GameKind::Yoda),
            ..DemoOptions::default()
        };
        let record = None;
        let show = Program::Demo { record, options }.start(&mut play, Vec::new(), Duration::ZERO);
        assert!(show.is_err());
    }
}
