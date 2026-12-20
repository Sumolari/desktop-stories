//! The sound: SDL asks for samples on its own thread, and the game mixes them.

use std::mem::ManuallyDrop;
use std::sync::{Arc, Mutex, TryLockError};

use da_frontend::{AUDIO_RATE, Play};
use sdl3::audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback};

/// The samples that wait in the stream (50 ms): a frame that waits for the screen refresh
/// holds the game, and the sound must not stop then.
const AHEAD: usize = AUDIO_RATE as usize / 20;

struct Mixer {
    play: Arc<Mutex<Play>>,
    samples: Vec<f32>,
}

impl AudioCallback<f32> for Mixer {
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        let needed = usize::try_from(requested).unwrap_or(0);
        let queued = usize::try_from(stream.queued_bytes().unwrap_or(0)).unwrap_or(0) / 4;
        let count = needed.max(AHEAD.saturating_sub(queued));
        if count == 0 {
            return;
        }
        let mut play = if needed > 0 {
            crate::lock(&self.play)
        } else {
            match self.play.try_lock() {
                Ok(play) => play,
                Err(TryLockError::Poisoned(error)) => error.into_inner(),
                Err(TryLockError::WouldBlock) => return,
            }
        };
        self.samples.clear();
        self.samples.resize(count, 0.0);
        play.mix_audio(&mut self.samples);
        drop(play);
        if let Err(error) = stream.put_data_f32(&self.samples) {
            eprintln!("sound: {error}");
        }
    }
}

/// The sound output. It plays until the program ends: a drop of the SDL stream frees the
/// mixer before it stops the thread that calls it (`sdl3` 0.23).
pub struct Sound(ManuallyDrop<AudioStreamWithCallback<Mixer>>);

impl Sound {
    /// Plays on the default device; `None`, with a message, when there is none.
    pub fn start(sdl: &sdl3::Sdl, play: &Arc<Mutex<Play>>) -> Option<Self> {
        let open = || -> Result<Self, Box<dyn std::error::Error>> {
            let spec = AudioSpec::new(
                Some(i32::try_from(AUDIO_RATE)?),
                Some(1),
                Some(AudioFormat::f32_sys()),
            );
            let mixer = Mixer {
                play: Arc::clone(play),
                samples: Vec::new(),
            };
            let stream = sdl
                .audio()?
                .default_playback_device()
                .open_playback_stream_with_callback(&spec, mixer)?;
            let sound = Self(ManuallyDrop::new(stream));
            sound.0.resume()?;
            Ok(sound)
        };
        open()
            .inspect_err(|error| eprintln!("no sound: {error}"))
            .ok()
    }

    /// Silences all the output (the sound button of the UI), or gives it back.
    pub fn set_muted(&self, muted: bool) {
        if let Err(error) = self.0.set_gain(if muted { 0.0 } else { 1.0 }) {
            eprintln!("sound: {error}");
        }
    }
}
