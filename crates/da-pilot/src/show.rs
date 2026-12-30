use std::path::PathBuf;
use std::time::Duration;

use da_formats::GameKind;
use da_frontend::Play;
use da_ui_host::UiHost;

use crate::{Demo, LiveReplay};

/// What an app plays by itself, for people who look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    /// Random worlds, one after the other; with a folder, a record of each.
    Demo { record: Option<PathBuf> },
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
    /// Tells why the plan of a record cannot be read.
    pub fn first_game(&self, games: &[GameKind]) -> std::io::Result<Option<GameKind>> {
        match self {
            Self::Demo { .. } => Ok(crate::random_game(games)),
            Self::Replay(folder) => LiveReplay::plan(folder).map(|plan| Some(plan.game)),
        }
    }

    /// Starts in `play`, a new game with the default options: the player uses the default
    /// keys, and a record holds no options.
    ///
    /// # Errors
    /// Tells why the files of the record cannot be read or written.
    pub fn start(
        &self,
        play: &mut Play,
        games: Vec<GameKind>,
        now: Duration,
    ) -> std::io::Result<Show> {
        let kind = match self {
            Self::Demo { record } => {
                Kind::Demo(Box::new(Demo::start(play, games, record.as_deref(), now)?))
            }
            Self::Replay(folder) => Kind::Replay(Box::new(LiveReplay::start(folder, play, now)?)),
        };
        Ok(Show { kind, told: false })
    }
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
