//! An MCP server on standard input and output, to play and examine the game: start a
//! game from an input script, apply commands, read the state, see a picture.

use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use base64::Engine as _;
use clap::Parser;
use da_control::{ControlError, Controller, trace};
use da_formats::GameData;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;

const INSTRUCTIONS: &str = "Plays a reimplementation of the 1996 LucasArts game \
\"Indiana Jones y sus Aventuras de Despacho\". Start with new_game, then send commands \
with act, and look with get_state and screenshot. Commands are input script lines: \
\"4 up\" holds Up for 4 ticks; buttons are up, down, left, right, action (closes texts, \
takes items), push, attack, joined with +; \"-\" holds nothing; \"drop 696\" drops item \
696 on the hero. Each result line is: the command, the state after it (tick, zone, hero \
cell and facing, health from 300 = full down to 1, inventory items), then the events.";

/// Starts the MCP server for the game files.
#[derive(Parser)]
#[command(name = "da-mcp", version, about)]
struct Cli {
    /// The data file, `desktop.daw` or `desktop.da_`.
    daw: PathBuf,
    /// The program, `deskadv.exe` or `deskadv.ex_`.
    exe: PathBuf,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct NewGame {
    /// An input script: optional start lines (seed N, zone N, tick MS, difficulty N,
    /// weapon ITEM, item ITEM, random c|splitmix|sequence N...), then optional command
    /// lines. Example: "zone 69\nitem 1038\n7 -\n".
    script: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Act {
    /// Command lines of an input script, one for each line, for example "4 up\n1 action\n
    /// drop 696\n".
    commands: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct GetState {
    /// Give the full state as JSON (large: every visited zone with all cells) instead of
    /// a summary.
    #[serde(default)]
    full: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Screenshot {
    /// Add a status bar below the zone with the tick, input, zone, hero cell and health.
    #[serde(default)]
    status_bar: bool,
}

#[derive(Debug, Clone)]
struct Game {
    controller: Arc<Mutex<Controller>>,
    tool_router: ToolRouter<Self>,
}

fn text(text: impl Into<String>) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(text)])
}

fn failed(error: &ControlError) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(error.to_string())])
}

#[tool_router]
impl Game {
    fn new(game: GameData) -> Self {
        Self {
            controller: Arc::new(Mutex::new(Controller::new(game))),
            tool_router: Self::tool_router(),
        }
    }

    fn controller(&self) -> MutexGuard<'_, Controller> {
        // A panic in another call cannot leave the controller half changed: each change
        // replaces whole values. So the lock stays usable.
        self.controller
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Starts a new game from an input script, and applies its command lines. Gives one
    /// line for the start and one for each command.
    #[tool]
    async fn new_game(&self, Parameters(request): Parameters<NewGame>) -> CallToolResult {
        let mut controller = self.controller();
        match controller.new_game(&request.script) {
            Ok(outcomes) => {
                let start = trace::start_line(controller.state().expect("a game started"));
                let lines: Vec<String> = std::iter::once(start)
                    .chain(outcomes.iter().map(trace::outcome_line))
                    .collect();
                text(lines.join("\n"))
            }
            Err(error) => failed(&error),
        }
    }

    /// Applies command lines to the current game. Gives one line for each command.
    #[tool]
    async fn act(&self, Parameters(request): Parameters<Act>) -> CallToolResult {
        match self.controller().apply_script(&request.commands) {
            Ok(outcomes) => {
                let lines: Vec<String> = outcomes.iter().map(trace::outcome_line).collect();
                text(lines.join("\n"))
            }
            Err(error) => failed(&error),
        }
    }

    /// Gives the current state: a summary with item and weapon names and the text on the
    /// screen, or with full = true the whole state as JSON.
    #[tool(annotations(read_only_hint = true))]
    async fn get_state(&self, Parameters(request): Parameters<GetState>) -> CallToolResult {
        let controller = self.controller();
        let state = match controller.state() {
            Ok(state) => state,
            Err(error) => return failed(&error),
        };
        if request.full {
            let json = serde_json::to_string(&da_stream::state_to_schema(state))
                .unwrap_or_else(|error| error.to_string());
            text(json)
        } else {
            text(trace::summary(controller.game(), state))
        }
    }

    /// Gives a PNG picture of the screen.
    #[tool(annotations(read_only_hint = true))]
    async fn screenshot(&self, Parameters(request): Parameters<Screenshot>) -> CallToolResult {
        match self.controller().png(request.status_bar) {
            Ok(png) => CallToolResult::success(vec![ContentBlock::image(
                base64::engine::general_purpose::STANDARD.encode(png),
                "image/png",
            )]),
            Err(error) => failed(&error),
        }
    }
}

#[allow(
    clippy::unused_async_trait_impl,
    reason = "the rmcp tool_handler macro makes async functions without await"
)]
#[tool_handler(router = self.tool_router)]
impl ServerHandler for Game {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions(INSTRUCTIONS)
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let cli = Cli::parse();
    let read =
        |path: &PathBuf| fs::read(path).map_err(|error| format!("{}: {error}", path.display()));
    let game = GameData::from_bytes(&read(&cli.daw)?, &read(&cli.exe)?)?;
    Game::new(game)
        .serve(rmcp::transport::stdio())
        .await?
        .waiting()
        .await?;
    Ok(())
}
