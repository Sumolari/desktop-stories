//! Music samples that are made while they play: a [`Track`] asks its [`Source`] for the
//! next samples only when the mixer comes near them. In a browser, all the samples of a
//! music file at once stop the page for seconds; a small part for each frame does not.

use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::Pcm;

/// A synthesizer that plays one music file from its start.
pub trait Source: Send {
    /// Adds the next `count` samples to `out`. Gives false at the end of the music: then it
    /// can add fewer samples, and it adds none in later calls.
    fn render(&mut self, out: &mut Vec<f32>, count: usize) -> bool;
}

/// The samples of a music file, made while it plays and then kept.
pub struct Track {
    rate: u32,
    state: Mutex<State>,
}

struct State {
    samples: Vec<f32>,
    /// `None` at the end of the music.
    source: Option<Box<dyn Source>>,
}

/// The fewest samples that a [`Source`] makes at a time.
const CHUNK: usize = 1024;

impl State {
    /// Makes the samples up to `len`, or up to the end of the music.
    fn fill_to(&mut self, len: usize) {
        while self.samples.len() < len {
            let Some(source) = self.source.as_mut() else {
                return;
            };
            let count = (len - self.samples.len()).max(CHUNK);
            if !source.render(&mut self.samples, count) {
                self.source = None;
            }
        }
    }
}

impl Track {
    /// A track with all its samples.
    #[must_use]
    pub fn whole(pcm: Pcm) -> Self {
        Self {
            rate: pcm.rate,
            state: Mutex::new(State {
                samples: pcm.samples,
                source: None,
            }),
        }
    }

    /// A track that `source` makes while it plays, at `rate` samples a second.
    #[must_use]
    pub fn made_while_playing(rate: u32, source: Box<dyn Source>) -> Self {
        Self {
            rate,
            state: Mutex::new(State {
                samples: Vec::new(),
                source: Some(source),
            }),
        }
    }

    #[must_use]
    pub const fn rate(&self) -> u32 {
        self.rate
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The samples from the start up to `len` (fewer at the end of the music), and whether
    /// the music ended there.
    pub(crate) fn with_samples<T>(&self, len: usize, read: impl FnOnce(&[f32], bool) -> T) -> T {
        let mut state = self.state();
        state.fill_to(len);
        read(&state.samples, state.source.is_none())
    }

    /// The count of samples that were made.
    #[must_use]
    pub fn made(&self) -> usize {
        self.state().samples.len()
    }

    /// The place of the first sample above `level`; 0 when all are below it.
    #[must_use]
    pub fn first_sound(&self, level: f32) -> usize {
        let mut state = self.state();
        let mut from = 0;
        loop {
            if let Some(index) = state.samples[from..]
                .iter()
                .position(|sample| sample.abs() > level)
            {
                return from + index;
            }
            from = state.samples.len();
            if state.source.is_none() {
                return 0;
            }
            state.fill_to(from + CHUNK);
        }
    }

    /// All the samples: the rest of them are made now.
    #[must_use]
    pub fn to_pcm(&self) -> Pcm {
        let mut state = self.state();
        while state.source.is_some() {
            let len = state.samples.len() + CHUNK * 64;
            state.fill_to(len);
        }
        Pcm {
            rate: self.rate,
            samples: state.samples.clone(),
        }
    }
}

impl fmt::Debug for Track {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Track")
            .field("rate", &self.rate)
            .field("state", &*self.state())
            .finish()
    }
}

/// The samples are too many to show: only their count.
impl fmt::Debug for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("State")
            .field("samples", &self.samples.len())
            .field("source", &self.source.as_ref().map(|_| "playing"))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts up from 1, `len` samples in all.
    struct Count {
        next: usize,
        len: usize,
    }

    impl Source for Count {
        fn render(&mut self, out: &mut Vec<f32>, count: usize) -> bool {
            let end = (self.next + count).min(self.len);
            #[allow(clippy::cast_precision_loss)]
            out.extend((self.next..end).map(|value| (value + 1) as f32));
            self.next = end;
            end < self.len
        }
    }

    fn track(len: usize) -> Track {
        Track::made_while_playing(100, Box::new(Count { next: 0, len }))
    }

    #[test]
    fn a_track_makes_its_samples_only_when_they_are_read() {
        let track = track(5000);
        assert_eq!(track.made(), 0);
        let (first, ended) = track.with_samples(10, |samples, ended| (samples[9], ended));
        assert_eq!((first, ended), (10.0, false));
        assert_eq!(track.made(), CHUNK, "one chunk at a time");
        assert_eq!(track.to_pcm().samples.len(), 5000);
        assert!(track.with_samples(6000, |samples, ended| samples.len() == 5000 && ended));
    }

    #[test]
    fn the_first_sound_is_found_also_after_the_first_chunk() {
        struct Late;
        impl Source for Late {
            fn render(&mut self, out: &mut Vec<f32>, count: usize) -> bool {
                let start = out.len();
                out.extend((start..start + count).map(|at| if at >= 3000 { 0.5 } else { 0.0 }));
                start + count < 4000
            }
        }
        let track = Track::made_while_playing(100, Box::new(Late));
        assert_eq!(track.first_sound(0.1), 3000);
        assert_eq!(track.first_sound(0.9), 0, "nothing above the level");
    }
}
