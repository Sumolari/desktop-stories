//! Sound for the front ends, without a device: the front end asks the [`Mixer`] for
//! samples and gives them to its audio output.
//!
//! The original plays its WAV files with `WaveMix` (`WAVEMIX.DLL`, 8 channels) and its MIDI
//! files with the MCI sequencer of Windows, which plays them with the synthesizer of the
//! sound card. This crate decodes the WAV files ([`wave`]), makes samples from the MIDI
//! files ([`midi`]: a small additive synthesizer; [`fm`]: an FM driver on an OPL2 chip
//! emulator, [`opl`], as the Windows 3.1 and Windows 95 drivers; [`soundfont`]: a SoundFont
//! synthesizer), and mixes both ([`Mixer`]). The music is made while it plays ([`Track`]).

pub mod fm;
pub mod midi;
mod mixer;
pub mod opl;
pub mod sf2_pack;
pub mod sf2_subset;
pub mod soundfont;
mod track;
pub mod wave;

use std::fmt;

pub use mixer::{Gains, Mixer, WAVE_CHANNELS};
pub use track::{Source, Track};

/// Mono samples from -1 to 1 at `rate` samples a second.
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub samples: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The data does not start as a file of this kind.
    NotThisKind(&'static str),
    /// The file uses a part of its format that this crate does not read.
    Unsupported(String),
    /// The data ends in the middle of a part.
    Truncated(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotThisKind(kind) => write!(f, "not a {kind} file"),
            Self::Unsupported(what) => write!(f, "not supported: {what}"),
            Self::Truncated(what) => write!(f, "the data ends in the {what}"),
        }
    }
}

impl std::error::Error for Error {}
