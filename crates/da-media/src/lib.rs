//! Files of pictures: PNG files, and AV1 videos through `ffmpeg`. Only for native
//! programs: it writes files and starts processes.

use std::fmt;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Duration;

use da_formats::image::IndexedImage;
use da_formats::palette::Palette;
use da_render::RgbImage;

/// Quality of the AV1 encoder: lower is better and larger. 0–63 for SVT-AV1.
const VIDEO_QUALITY: &str = "30";
/// One keyframe for each 30 seconds at 20 ticks per second, so that a player can seek.
/// Shorter intervals make the file much larger: the zones change little between frames.
const KEYFRAME_INTERVAL: &str = "600";
/// `scm=1`: screen content mode, for computer pictures with sharp edges and few colours.
/// It made a 400-tick test run about 25 % smaller.
const SVT_AV1_PARAMETERS: &str = "scm=1";

/// Writes `image` as a PNG file with the colors of `palette`.
///
/// # Errors
/// Returns an error when the file cannot be written.
pub fn write_indexed_png(path: &Path, image: &IndexedImage, palette: &Palette) -> io::Result<()> {
    let rgb: Vec<u8> = palette.0.iter().flat_map(|c| [c.r, c.g, c.b]).collect();
    write_png(path, image.width, image.height, &image.pixels, |encoder| {
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_palette(rgb);
    })
}

/// # Errors
/// Returns an error when the file cannot be written.
pub fn write_rgb_png(path: &Path, image: &RgbImage) -> io::Result<()> {
    encode_rgb_png(BufWriter::new(File::create(path)?), image)
}

/// The bytes of a PNG file of `image`.
///
/// # Errors
/// Returns an error when the image is too large for PNG.
pub fn rgb_png_bytes(image: &RgbImage) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    encode_rgb_png(&mut bytes, image)?;
    Ok(bytes)
}

fn encode_rgb_png(output: impl Write, image: &RgbImage) -> io::Result<()> {
    encode_png(
        output,
        image.width,
        image.height,
        &image.pixels,
        |encoder| {
            encoder.set_color(png::ColorType::Rgb);
        },
    )
}

fn write_png(
    path: &Path,
    width: usize,
    height: usize,
    pixels: &[u8],
    set_up: impl FnOnce(&mut png::Encoder<BufWriter<File>>),
) -> io::Result<()> {
    encode_png(
        BufWriter::new(File::create(path)?),
        width,
        height,
        pixels,
        set_up,
    )
}

fn encode_png<W: Write>(
    output: W,
    width: usize,
    height: usize,
    pixels: &[u8],
    set_up: impl FnOnce(&mut png::Encoder<W>),
) -> io::Result<()> {
    let size = |length: usize| {
        u32::try_from(length).map_err(|_| io::Error::other("image too large for PNG"))
    };
    let mut encoder = png::Encoder::new(output, size(width)?, size(height)?);
    encoder.set_depth(png::BitDepth::Eight);
    set_up(&mut encoder);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(pixels))
        .map_err(io::Error::other)
}

#[derive(Debug)]
pub enum VideoError {
    /// `ffmpeg` could not be started or did not take all frames.
    Ffmpeg(io::Error),
    /// `ffmpeg` stopped with an error; the text is its error output.
    FfmpegFailed(String),
    /// A frame does not have the size of the video.
    WrongSize,
}

impl fmt::Display for VideoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ffmpeg(error) => write!(
                f,
                "cannot run ffmpeg ({error}); the Nix development shell has it"
            ),
            Self::FfmpegFailed(output) => write!(f, "ffmpeg failed: {output}"),
            Self::WrongSize => f.write_str("a frame does not have the size of the video"),
        }
    }
}

impl std::error::Error for VideoError {}

impl From<io::Error> for VideoError {
    fn from(error: io::Error) -> Self {
        Self::Ffmpeg(error)
    }
}

/// An AV1 video in an MP4 file, made by `ffmpeg` with the SVT-AV1 encoder. Give it the
/// frames in order with [`VideoWriter::push`], then call [`VideoWriter::finish`].
#[derive(Debug)]
pub struct VideoWriter {
    ffmpeg: Child,
    input: ChildStdin,
    width: usize,
    height: usize,
}

impl VideoWriter {
    /// A video of `width` × `height` pixels that shows each frame for `frame_length`.
    ///
    /// # Errors
    /// Returns an error when `ffmpeg` cannot start.
    pub fn create(
        path: &Path,
        width: usize,
        height: usize,
        frame_length: Duration,
    ) -> Result<Self, VideoError> {
        let size = format!("{width}x{height}");
        let frame_rate = format!("1000000/{}", frame_length.as_micros().max(1));
        let mut ffmpeg = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &size])
            .args(["-framerate", &frame_rate, "-i", "-"])
            .args(["-c:v", "libsvtav1", "-pix_fmt", "yuv420p"])
            .args(["-crf", VIDEO_QUALITY, "-g", KEYFRAME_INTERVAL])
            .args(["-svtav1-params", SVT_AV1_PARAMETERS])
            .args(["-movflags", "+faststart"])
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let input = ffmpeg
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("no input pipe to ffmpeg"))?;
        Ok(Self {
            ffmpeg,
            input,
            width,
            height,
        })
    }

    /// # Errors
    /// Returns an error when the frame has another size, or `ffmpeg` does not take it.
    pub fn push(&mut self, frame: &RgbImage) -> Result<(), VideoError> {
        if (frame.width, frame.height) != (self.width, self.height) {
            return Err(VideoError::WrongSize);
        }
        Ok(self.input.write_all(&frame.pixels)?)
    }

    /// Waits until `ffmpeg` has written the file.
    ///
    /// # Errors
    /// Returns an error when `ffmpeg` fails.
    pub fn finish(self) -> Result<(), VideoError> {
        drop(self.input);
        let result = self.ffmpeg.wait_with_output()?;
        if result.status.success() {
            Ok(())
        } else {
            Err(VideoError::FfmpegFailed(
                String::from_utf8_lossy(&result.stderr).trim().to_owned(),
            ))
        }
    }
}
