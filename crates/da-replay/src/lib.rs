//! Turns a run of the engine (a start state and its outcomes) into things a person can
//! check: a text trace with one line for each command, and a video with a status bar.

use std::fmt::{self, Write as _};
use std::io::Write;
use std::path::Path;
use std::process::{self, Stdio};

use da_engine::{Buttons, Command, Event, GameEnd, GameState, Outcome, Scene};
use da_formats::GameData;
use da_render::{BAR_HEIGHT, CANVAS_SIZE, MissingTile};

/// One line for the start state and one for each command: the command, the state after
/// it and the events. Two runs are the same when their traces are the same.
#[must_use]
pub fn trace(start: &GameState, ticks: &[Outcome]) -> String {
    let mut text = String::new();
    let mut line = |args: fmt::Arguments| writeln!(text, "{args}").expect("writing to a String");
    line(format_args!("start {}", state_text(start)));
    for tick in ticks {
        let events: Vec<String> = tick.events.iter().map(event_text).collect();
        line(format_args!(
            "{:<6} {} | {}",
            tick.command.to_string(),
            state_text(&tick.state),
            events.join(", ")
        ));
    }
    text
}

fn state_text(state: &GameState) -> String {
    let hero = &state.world.hero;
    let items: Vec<String> = state.world.inventory.iter().map(u16::to_string).collect();
    let mut text = format!(
        "tick {:5} zone {:3} hero {:2},{:2} {:<5} health {:3} items [{}]",
        state.tick,
        state.world.zone,
        hero.position.x,
        hero.position.y,
        format!("{:?}", hero.facing).to_lowercase(),
        state.world.health.value(),
        items.join(" "),
    );
    if !hero.visible {
        text.push_str(" hidden");
    }
    if state.wait > 0 {
        write!(text, " wait {}", state.wait).expect("writing to a String");
    }
    if state.message.is_some() {
        text.push_str(" message");
    }
    text
}

fn event_text(event: &Event) -> String {
    match event {
        Event::Moved { to } => format!("moved to {},{}", to.x, to.y),
        Event::Blocked { facing } => format!("blocked {facing:?}").to_lowercase(),
        Event::ChangedZone { from, to } => format!("zone {from} -> {to}"),
        Event::ItemShown { item, at } => format!("item {item} shown at {},{}", at.x, at.y),
        Event::Pushed { from, to } => format!("pushed {},{} -> {},{}", from.x, from.y, to.x, to.y),
        Event::ActionStarted { zone, action } => format!("action {zone}/{action}"),
        Event::Said { text } => format!("says {text:?}"),
        Event::Sound { sound } => format!("sound {sound}"),
        Event::ProgramWave { resource } => format!("program wave {resource}"),
        Event::ItemAdded { item } => format!("item +{item}"),
        Event::ItemRemoved { item } => format!("item -{item}"),
        Event::NotImplemented { opcode } => format!("not implemented: instruction {opcode}"),
        Event::GameEnded { end } => format!(
            "game {}",
            match end {
                GameEnd::Won => "won",
                GameEnd::Lost => "lost",
            }
        ),
    }
}

/// Quality of the AV1 encoder: lower is better and larger. 0–63 for SVT-AV1.
const VIDEO_QUALITY: &str = "30";
/// One keyframe for each 30 seconds at 20 ticks per second, so that a player can seek.
/// Shorter intervals make the file much larger: the zones change little between frames.
const KEYFRAME_INTERVAL: &str = "600";
/// `scm=1`: screen content mode, for computer pictures with sharp edges and few colours.
/// It made a 400-tick test run about 25 % smaller.
const SVT_AV1_PARAMETERS: &str = "scm=1";

#[derive(Debug)]
pub enum VideoError {
    Tile(MissingTile),
    /// `ffmpeg` could not be started or did not take all frames.
    Ffmpeg(std::io::Error),
    /// `ffmpeg` stopped with an error; the text is its error output.
    FfmpegFailed(String),
}

impl fmt::Display for VideoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tile(error) => error.fmt(f),
            Self::Ffmpeg(error) => write!(
                f,
                "cannot run ffmpeg ({error}); the Nix development shell has it"
            ),
            Self::FfmpegFailed(output) => write!(f, "ffmpeg failed: {output}"),
        }
    }
}

impl std::error::Error for VideoError {}

impl From<MissingTile> for VideoError {
    fn from(error: MissingTile) -> Self {
        Self::Tile(error)
    }
}

impl From<std::io::Error> for VideoError {
    fn from(error: std::io::Error) -> Self {
        Self::Ffmpeg(error)
    }
}

/// Writes the run as an AV1 video in an MP4 file, one frame for each tick at game speed.
/// The first frame shows the start state. Commands between ticks have no frame: the next
/// tick shows their result. It uses `ffmpeg` with the SVT-AV1 encoder.
///
/// # Errors
/// Returns an error when a frame cannot be drawn, or `ffmpeg` is missing or fails.
pub fn write_video(
    game: &GameData,
    start: &GameState,
    ticks: &[Outcome],
    output: &Path,
) -> Result<(), VideoError> {
    let size = format!("{CANVAS_SIZE}x{}", CANVAS_SIZE + BAR_HEIGHT);
    let frame_rate = format!("1000/{}", start.tick_length().as_millis());
    let mut ffmpeg = process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &size])
        .args(["-framerate", &frame_rate, "-i", "-"])
        .args(["-c:v", "libsvtav1", "-pix_fmt", "yuv420p"])
        .args(["-crf", VIDEO_QUALITY, "-g", KEYFRAME_INTERVAL])
        .args(["-svtav1-params", SVT_AV1_PARAMETERS])
        .args(["-movflags", "+faststart"])
        .arg(output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;

    let written = (|| {
        let mut input = ffmpeg
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("no input pipe to ffmpeg"))?;
        let frames = std::iter::once((start, Command::Tick(Buttons::NONE))).chain(
            ticks
                .iter()
                .filter(|tick| matches!(tick.command, Command::Tick(_)))
                .map(|tick| (&tick.state, tick.command)),
        );
        for (state, command) in frames {
            let scene = Scene::new(game, state);
            input.write_all(&da_render::frame_with_status(game, &scene, command)?.pixels)?;
        }
        Ok::<_, VideoError>(())
    })();

    let result = ffmpeg.wait_with_output()?;
    if !result.status.success() {
        return Err(VideoError::FfmpegFailed(
            String::from_utf8_lossy(&result.stderr).trim().to_owned(),
        ));
    }
    written
}
