//! Turns a run of the engine (a start state and its ticks) into things a person can check:
//! a text trace with one line for each tick, and a video with a status bar.

mod font;

use std::fmt::{self, Write as _};
use std::io::Write;
use std::path::Path;
use std::process::{self, Stdio};

use da_engine::{Buttons, Command, Event, GameEnd, GameState, Outcome, Scene};
use da_formats::GameData;
use da_formats::image::IndexedImage;
use da_formats::render::{self, MissingTile, TRANSPARENT_INDEX};
use da_formats::tile::TILE_SIZE;

/// The largest zone is 18 × 18 cells. Smaller zones are put in the centre.
pub const CANVAS_SIZE: usize = 18 * TILE_SIZE;

/// The picture of a state: the current zone with the hero, centred on a
/// `CANVAS_SIZE` × `CANVAS_SIZE` canvas.
///
/// # Errors
/// Returns an error when the zone refers to a tile that does not exist.
pub fn frame(game: &GameData, state: &GameState) -> Result<IndexedImage, MissingTile> {
    scene_frame(game, &Scene::new(game, state))
}

/// The picture of a scene, as [`frame`] draws it.
///
/// # Errors
/// Returns an error when the scene refers to a tile that does not exist.
pub fn scene_frame(game: &GameData, scene: &Scene) -> Result<IndexedImage, MissingTile> {
    let zone = render::render_cells(
        scene.width,
        &scene.cells,
        &game.tiles,
        &scene.sprites,
        &scene.overlays,
    )?;
    let mut canvas = IndexedImage {
        width: CANVAS_SIZE,
        height: CANVAS_SIZE,
        pixels: vec![TRANSPARENT_INDEX; CANVAS_SIZE * CANVAS_SIZE],
    };
    let left = CANVAS_SIZE.saturating_sub(zone.width) / 2;
    let top = CANVAS_SIZE.saturating_sub(zone.height) / 2;
    for (y, row) in zone.pixels.chunks(zone.width).take(CANVAS_SIZE).enumerate() {
        let start = (top + y) * CANVAS_SIZE + left;
        let width = row.len().min(CANVAS_SIZE - left);
        canvas.pixels[start..start + width].copy_from_slice(&row[..width]);
    }
    Ok(canvas)
}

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

/// Height of the status bar below the zone in the videos: two lines of text.
pub const BAR_HEIGHT: usize = 48;
const TEXT_SCALE: usize = 2;
const TEXT_MARGIN: usize = 8;
const LINE_SPACING: usize = 18;
const TEXT_COLOR: [u8; 3] = [255, 255, 255];
/// Quality of the AV1 encoder: lower is better and larger. 0–63 for SVT-AV1.
const VIDEO_QUALITY: &str = "30";
/// One keyframe for each 30 seconds at 20 ticks per second, so that a player can seek.
/// Shorter intervals make the file much larger: the zones change little between frames.
const KEYFRAME_INTERVAL: &str = "600";
/// `scm=1`: screen content mode, for computer pictures with sharp edges and few colours.
/// It made a 400-tick test run about 25 % smaller.
const SVT_AV1_PARAMETERS: &str = "scm=1";

/// An image with 3 bytes (red, green, blue) for each pixel, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// The two lines of the status bar.
#[must_use]
pub fn status_lines(state: &GameState, input: Buttons) -> [String; 2] {
    let hero = state.world.hero.position;
    [
        format!("tick {}  input {input}", state.tick),
        format!(
            "zone {}  hero {},{}  health {}{}",
            state.world.zone,
            hero.x,
            hero.y,
            state.world.health.value(),
            if state.message.is_some() {
                "  message"
            } else {
                ""
            }
        ),
    ]
}

/// The picture of a state as in the videos: the zone, and below it a black bar with the
/// tick number and the buttons held during that tick (`-` for none).
///
/// # Errors
/// Returns an error when the zone refers to a tile that does not exist.
pub fn video_frame(
    game: &GameData,
    state: &GameState,
    input: Buttons,
) -> Result<RgbImage, MissingTile> {
    let zone = frame(game, state)?;
    let width = zone.width;
    let mut pixels: Vec<u8> = zone
        .pixels
        .iter()
        .flat_map(|&index| {
            let color = game.palette.color(index);
            [color.r, color.g, color.b]
        })
        .collect();
    pixels.resize(width * (zone.height + BAR_HEIGHT) * 3, 0);
    for (line, text) in status_lines(state, input).iter().enumerate() {
        let top = zone.height + TEXT_MARGIN + line * LINE_SPACING;
        for (x, y) in font::lit_pixels(text, TEXT_SCALE) {
            let x = TEXT_MARGIN + x;
            if x < width {
                let start = ((top + y) * width + x) * 3;
                pixels[start..start + 3].copy_from_slice(&TEXT_COLOR);
            }
        }
    }
    Ok(RgbImage {
        width,
        height: zone.height + BAR_HEIGHT,
        pixels,
    })
}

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
        let frames =
            std::iter::once((start, Buttons::NONE)).chain(ticks.iter().filter_map(|tick| {
                match tick.command {
                    Command::Tick(buttons) => Some((&tick.state, buttons)),
                    Command::DropItemOnHero { .. } => None,
                }
            }));
        for (state, buttons) in frames {
            input.write_all(&video_frame(game, state, buttons)?.pixels)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_text_has_only_characters_of_the_font() {
        let all = Buttons::UP
            .with(Buttons::DOWN)
            .with(Buttons::LEFT)
            .with(Buttons::RIGHT)
            .with(Buttons::ACTION);
        let text = format!(
            "tick 1234567890  input {all} {}  zone 0  hero 1,2  message",
            Buttons::NONE
        );
        let missing: Vec<char> = text.chars().filter(|&c| font::glyph(c).is_none()).collect();
        assert_eq!(missing, []);
    }
}
