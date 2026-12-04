//! Control of a live game: start a game from an input script, apply commands, read the
//! state, draw a picture. `da-cli serve` and the MCP server use the same [`Controller`],
//! so they do the same things.

pub mod trace;

use std::fmt;

use da_engine::{Buttons, Command, GameState, Outcome};
use da_formats::GameData;
use da_render::{MissingTile, RgbImage};
use da_script::{InputScript, ParseError};
use da_session::Session;
use da_stream::{DecodeError, command_from_schema, control, outcome_to_schema, state_to_schema};

#[derive(Debug)]
pub enum ControlError {
    /// No game was started yet.
    NoGame,
    Script(ParseError),
    /// A script for commands has lines for the start of a game, such as `zone 8`.
    NotOnlyCommands,
    /// The zone of the script does not exist or has no free cell, or no weapon has the
    /// item of its `weapon` line.
    CannotStart,
    Picture(MissingTile),
    Png(std::io::Error),
    Schema(DecodeError),
    /// A request without a kind.
    EmptyRequest,
}

impl fmt::Display for ControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoGame => f.write_str("no game: start one first"),
            Self::Script(error) => write!(f, "script: {error}"),
            Self::NotOnlyCommands => f.write_str(
                "only command lines here (such as \"4 up\" or \"drop 696\"), no start lines",
            ),
            Self::CannotStart => f.write_str(
                "cannot start: the zone does not exist or has no free cell, or no weapon has \
                 the item",
            ),
            Self::Picture(error) => write!(f, "picture: {error}"),
            Self::Png(error) => write!(f, "PNG: {error}"),
            Self::Schema(error) => write!(f, "request: {error}"),
            Self::EmptyRequest => f.write_str("request: no kind"),
        }
    }
}

impl std::error::Error for ControlError {}

#[derive(Debug)]
pub struct Controller {
    game: GameData,
    session: Option<Session>,
    /// The command of the last outcome, for the status bar of pictures.
    last_command: Command,
}

impl Controller {
    #[must_use]
    pub fn new(game: GameData) -> Self {
        Self {
            game,
            session: None,
            last_command: Command::Tick(Buttons::NONE),
        }
    }

    #[must_use]
    pub fn game(&self) -> &GameData {
        &self.game
    }

    /// Starts a new game from an input script, and applies the commands of the script.
    /// Returns their outcomes.
    ///
    /// # Errors
    /// Returns an error when the script is bad or the game cannot start.
    pub fn new_game(&mut self, script: &str) -> Result<Vec<Outcome>, ControlError> {
        let script = InputScript::parse(script).map_err(ControlError::Script)?;
        let start = script.start(&self.game).ok_or(ControlError::CannotStart)?;
        self.session = Some(Session::new(start));
        self.last_command = Command::Tick(Buttons::NONE);
        self.apply(script.commands())
    }

    /// Applies `commands` in order, and returns their outcomes.
    ///
    /// # Errors
    /// Returns an error when no game was started.
    pub fn apply(
        &mut self,
        commands: impl IntoIterator<Item = Command>,
    ) -> Result<Vec<Outcome>, ControlError> {
        let session = self.session.as_mut().ok_or(ControlError::NoGame)?;
        let outcomes: Vec<Outcome> = commands
            .into_iter()
            .map(|command| session.apply(&self.game, command))
            .collect();
        if let Some(last) = outcomes.last() {
            self.last_command = last.command;
        }
        Ok(outcomes)
    }

    /// Applies the commands of input script lines, such as `4 up` or `drop 696`.
    ///
    /// # Errors
    /// Returns an error when no game was started, or the text is bad or has lines for the
    /// start of a game.
    pub fn apply_script(&mut self, text: &str) -> Result<Vec<Outcome>, ControlError> {
        let script = InputScript::parse(text).map_err(ControlError::Script)?;
        let only_commands = InputScript {
            segments: script.segments.clone(),
            ..InputScript::default()
        };
        if script != only_commands {
            return Err(ControlError::NotOnlyCommands);
        }
        self.apply(script.commands())
    }

    /// # Errors
    /// Returns an error when no game was started.
    pub fn state(&self) -> Result<&GameState, ControlError> {
        self.session
            .as_ref()
            .map(Session::state)
            .ok_or(ControlError::NoGame)
    }

    /// The picture of the current state, with the status bar if `status_bar`.
    ///
    /// # Errors
    /// Returns an error when no game was started or a tile is missing.
    pub fn picture(&self, status_bar: bool) -> Result<RgbImage, ControlError> {
        let session = self.session.as_ref().ok_or(ControlError::NoGame)?;
        let scene = session.scene(&self.game);
        let image = if status_bar {
            da_render::frame_with_status(&self.game, &scene, self.last_command)
        } else {
            da_render::frame(&self.game, &scene).map(|image| {
                RgbImage::from_indexed(&image, &da_render::scene_palette(&self.game, &scene))
            })
        };
        image.map_err(ControlError::Picture)
    }

    /// The PNG file of [`Controller::picture`].
    ///
    /// # Errors
    /// As [`Controller::picture`].
    pub fn png(&self, status_bar: bool) -> Result<Vec<u8>, ControlError> {
        da_media::rgb_png_bytes(&self.picture(status_bar)?).map_err(ControlError::Png)
    }

    /// Does a request of `da-cli serve`. Errors become error responses.
    pub fn handle(&mut self, request: control::Request) -> control::Response {
        use control::response::Kind;
        let kind = match self.handle_kind(request.kind) {
            Ok(kind) => kind,
            Err(error) => Kind::Error(error.to_string()),
        };
        control::Response {
            id: request.id,
            kind: Some(kind),
        }
    }

    fn handle_kind(
        &mut self,
        kind: Option<control::request::Kind>,
    ) -> Result<control::response::Kind, ControlError> {
        use control::request::Kind as Request;
        use control::response::Kind as Response;
        Ok(match kind.ok_or(ControlError::EmptyRequest)? {
            Request::NewGame(script) => {
                let outcomes = self.new_game(&script)?;
                self.applied(&outcomes, false)?
            }
            Request::Apply(apply) => {
                let commands = apply
                    .commands
                    .into_iter()
                    .map(command_from_schema)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(ControlError::Schema)?;
                let mut outcomes = self.apply(commands)?;
                if !apply.script.is_empty() {
                    outcomes.extend(self.apply_script(&apply.script)?);
                }
                self.applied(&outcomes, apply.events_only)?
            }
            Request::GetState(_) => Response::State(state_to_schema(self.state()?)),
            Request::Picture(picture) => Response::Png(self.png(picture.status_bar)?),
        })
    }

    fn applied(
        &self,
        outcomes: &[Outcome],
        events_only: bool,
    ) -> Result<control::response::Kind, ControlError> {
        let outcomes = outcomes
            .iter()
            .map(|outcome| {
                let mut outcome = outcome_to_schema(outcome);
                if events_only {
                    outcome.state = None;
                }
                outcome
            })
            .collect();
        Ok(control::response::Kind::Applied(control::Applied {
            outcomes,
            state: Some(state_to_schema(self.state()?)),
        }))
    }
}

#[cfg(test)]
mod tests {
    use da_engine::test_game;
    use da_stream::schema;

    use super::*;

    fn request(kind: control::request::Kind) -> control::Request {
        control::Request {
            id: 7,
            kind: Some(kind),
        }
    }

    #[test]
    fn a_game_starts_from_a_script_and_takes_commands() {
        let mut controller = Controller::new(test_game::game());
        assert!(matches!(controller.state(), Err(ControlError::NoGame)));
        let outcomes = controller.new_game("zone 0\nitem 3\n2 -\n").unwrap();
        assert_eq!(outcomes.len(), 2);
        assert_eq!(controller.state().unwrap().world.inventory, [3]);
        assert_eq!(controller.apply_script("1 up\n1 -\n").unwrap().len(), 2);
        assert!(matches!(
            controller.apply_script("zone 1\n1 up\n"),
            Err(ControlError::NotOnlyCommands)
        ));
    }

    #[test]
    fn requests_give_responses_with_their_id() {
        use control::request::Kind as Request;
        use control::response::Kind as Response;
        let mut controller = Controller::new(test_game::game());
        let response = controller.handle(request(Request::GetState(control::Empty {})));
        assert_eq!(response.id, 7);
        assert!(matches!(response.kind, Some(Response::Error(_))));

        controller.handle(request(Request::NewGame("zone 0\n".into())));
        let response = controller.handle(request(Request::Apply(control::Apply {
            commands: vec![schema::Command {
                kind: Some(schema::command::Kind::Tick(schema::Buttons {
                    up: true,
                    ..schema::Buttons::default()
                })),
            }],
            script: "2 -\n".into(),
            events_only: true,
        })));
        let Some(Response::Applied(applied)) = response.kind else {
            panic!("{response:?}");
        };
        assert_eq!(applied.outcomes.len(), 3);
        assert!(
            applied
                .outcomes
                .iter()
                .all(|outcome| outcome.state.is_none())
        );
        assert_eq!(
            applied.state.unwrap().tick,
            controller.state().unwrap().tick
        );
    }
}
