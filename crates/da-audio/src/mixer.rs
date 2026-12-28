use std::collections::VecDeque;
use std::sync::Arc;

use crate::Pcm;
use crate::track::Track;

/// The channels that the original opens (`WaveMixOpenChannel(session, 8, WMIX_OPENCOUNT)`,
/// `seg4:0x4D36`).
pub const WAVE_CHANNELS: usize = 8;

/// Mixes the WAV sounds and the music into mono samples at one rate.
///
/// The original plays each WAV sound with `WMIX_USELRUCHANNEL` and without
/// `WMIX_CLEARQUEUE` (`seg3:0xE5D6`): `WaveMix` takes the channel that it used least
/// recently and puts the sound at the end of its queue, so a sound waits when all 8
/// channels are busy. Each music file plays from its start when it plays again, and
/// other music files go on (each is an MCI device of its own).
#[derive(Debug, Clone)]
pub struct Mixer {
    rate: u32,
    channels: [Channel; WAVE_CHANNELS],
    music: Vec<(usize, PlayingTrack)>,
    /// Counts the sounds, for the channel used least recently.
    plays: u64,
    /// False after `WaveMixActivate(FALSE)` (see [`Mixer::activate_waves`]).
    waves_active: bool,
    /// See [`Mixer::set_paused`].
    paused: bool,
    gains: Gains,
}

/// The factors of the music and of the WAV sounds in the mix. At 1 the sounds are as
/// loud as in the original.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gains {
    pub music: f32,
    pub waves: f32,
}

impl Default for Gains {
    fn default() -> Self {
        Self {
            music: 1.0,
            waves: 1.0,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Channel {
    queue: VecDeque<Playing>,
    last_use: u64,
}

#[derive(Debug, Clone)]
struct Playing {
    pcm: Arc<Pcm>,
    is_music: bool,
    /// The position in the samples of `pcm`.
    position: f64,
}

impl Playing {
    fn new(pcm: Arc<Pcm>, is_music: bool) -> Self {
        Self {
            pcm,
            is_music,
            position: 0.0,
        }
    }

    /// Adds the next sample at `rate`, times `gain`; returns false at the end.
    fn add_to(&mut self, out: &mut f32, rate: u32, gain: f32) -> bool {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = self.position as usize;
        let samples = &self.pcm.samples;
        let Some(&first) = samples.get(index) else {
            return false;
        };
        let second = samples.get(index + 1).copied().unwrap_or(first);
        #[allow(clippy::cast_possible_truncation)]
        let part = self.position.fract() as f32;
        *out += (first + (second - first) * part) * gain;
        self.position += f64::from(self.pcm.rate) / f64::from(rate);
        true
    }
}

/// A music file that plays, and its place in the samples of its track.
#[derive(Debug, Clone)]
struct PlayingTrack {
    track: Arc<Track>,
    position: f64,
    ended: bool,
}

impl PlayingTrack {
    /// Adds the next samples at `rate` to `out`, times `gain`; the track makes the samples
    /// that it needs now. At the end of the music it marks `ended`.
    fn add_to(&mut self, out: &mut [f32], rate: u32, gain: f32) {
        let step = f64::from(self.track.rate()) / f64::from(rate);
        #[allow(clippy::cast_precision_loss)]
        let last = self.position + step * out.len() as f64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let needed = last.ceil() as usize + 2;
        let mut position = self.position;
        let ended = self.track.with_samples(needed, |samples, ended| {
            for sample in out.iter_mut() {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let index = position as usize;
                let Some(&first) = samples.get(index) else {
                    return ended;
                };
                let second = samples.get(index + 1).copied().unwrap_or(first);
                #[allow(clippy::cast_possible_truncation)]
                let part = position.fract() as f32;
                *sample += (first + (second - first) * part) * gain;
                position += step;
            }
            #[allow(clippy::cast_precision_loss)]
            let at_end = position >= samples.len() as f64;
            ended && at_end
        });
        self.position = position;
        self.ended = ended;
    }
}

impl Mixer {
    #[must_use]
    pub fn new(rate: u32) -> Self {
        Self {
            rate,
            channels: Default::default(),
            music: Vec::new(),
            plays: 0,
            waves_active: true,
            paused: false,
            gains: Gains::default(),
        }
    }

    pub fn set_gains(&mut self, gains: Gains) {
        self.gains = gains;
    }

    #[must_use]
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Plays a WAV sound on the channel used least recently, after the sounds that wait
    /// there.
    pub fn play_wave(&mut self, pcm: Arc<Pcm>) {
        self.queue_wave(pcm, false);
    }

    /// [`Mixer::play_wave`] for a WAV file with music: it has the gain of the music.
    pub fn play_music_wave(&mut self, pcm: Arc<Pcm>) {
        self.queue_wave(pcm, true);
    }

    /// Ends the WAV sounds of all channels.
    pub fn stop_waves(&mut self) {
        for channel in &mut self.channels {
            channel.queue.clear();
        }
    }

    fn queue_wave(&mut self, pcm: Arc<Pcm>, is_music: bool) {
        if !self.waves_active {
            return;
        }
        self.plays += 1;
        if let Some(channel) = self
            .channels
            .iter_mut()
            .min_by_key(|channel| channel.last_use)
        {
            channel.last_use = self.plays;
            channel.queue.push_back(Playing::new(pcm, is_music));
        }
    }

    /// `WaveMixActivate`: while the waves are not active, the sounds in the channels wait
    /// and go on from the same place later, and a new sound is lost. The music goes on.
    pub fn activate_waves(&mut self, active: bool) {
        self.waves_active = active;
    }

    /// While paused, the mix is silent: the sounds and the music wait and go on from the
    /// same place later. Not in the original (see `da_frontend`, the pause of the game).
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    #[must_use]
    pub const fn paused(&self) -> bool {
        self.paused
    }

    /// Plays music file `id` from its start; the other music files go on.
    pub fn play_music(&mut self, id: usize, track: Arc<Track>) {
        self.play_music_from(id, track, 0.0);
    }

    /// The music files that play, each with the time since its start in seconds.
    #[must_use]
    pub fn music_times(&self) -> Vec<(usize, f64)> {
        self.music
            .iter()
            .map(|(id, playing)| (*id, playing.position / f64::from(playing.track.rate())))
            .collect()
    }

    /// Plays music file `id` with new samples (for example of a new synthesizer) from
    /// `seconds` after its start; the other music files go on.
    pub fn play_music_from(&mut self, id: usize, track: Arc<Track>, seconds: f64) {
        let position = seconds.max(0.0) * f64::from(track.rate());
        self.music.retain(|(playing, _)| *playing != id);
        self.music.push((
            id,
            PlayingTrack {
                track,
                position,
                ended: false,
            },
        ));
    }

    /// Stops all music.
    pub fn stop_music(&mut self) {
        self.music.clear();
    }

    /// Whether a sound or music plays or waits.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        !self.music.is_empty()
            || self
                .channels
                .iter()
                .any(|channel| !channel.queue.is_empty())
    }

    /// Writes the next samples into `out`.
    pub fn mix(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        if self.paused {
            return;
        }
        let rate = self.rate;
        let Gains { music, waves } = self.gains;
        for channel in self.channels.iter_mut().filter(|_| self.waves_active) {
            for sample in out.iter_mut() {
                while let Some(playing) = channel.queue.front_mut() {
                    let gain = if playing.is_music { music } else { waves };
                    if playing.add_to(sample, rate, gain) {
                        break;
                    }
                    channel.queue.pop_front();
                }
            }
        }
        for (_, playing) in &mut self.music {
            playing.add_to(out, rate, music);
        }
        self.music.retain(|(_, playing)| !playing.ended);
        for sample in out.iter_mut() {
            *sample = sample.clamp(-1.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm(samples: &[f32]) -> Arc<Pcm> {
        Arc::new(Pcm {
            rate: 100,
            samples: samples.to_vec(),
        })
    }

    fn track(samples: &[f32]) -> Arc<Track> {
        Arc::new(Track::whole(Pcm {
            rate: 100,
            samples: samples.to_vec(),
        }))
    }

    #[test]
    fn a_pause_keeps_the_place_of_the_sounds_and_the_music() {
        let mut mixer = Mixer::new(100);
        mixer.play_wave(pcm(&[0.1, 0.2]));
        mixer.play_music(0, track(&[0.01, 0.02]));
        let mut out = [0.0; 1];
        mixer.mix(&mut out);
        assert!((out[0] - 0.11).abs() < 1e-6, "{out:?}");
        mixer.set_paused(true);
        mixer.mix(&mut out);
        assert_eq!(out, [0.0]);
        mixer.set_paused(false);
        mixer.mix(&mut out);
        assert!((out[0] - 0.22).abs() < 1e-6, "the next samples: {out:?}");
    }

    #[test]
    fn sounds_add_up_and_a_ninth_sound_waits_for_the_oldest_channel() {
        let mut mixer = Mixer::new(100);
        for _ in 0..WAVE_CHANNELS {
            mixer.play_wave(pcm(&[0.1, 0.1]));
        }
        mixer.play_wave(pcm(&[0.05]));
        let mut out = [0.0; 4];
        mixer.mix(&mut out);
        let expected = [0.8, 0.8, 0.05, 0.0];
        for (value, wanted) in out.iter().zip(expected) {
            assert!((value - wanted).abs() < 1e-5, "{out:?}");
        }
        assert!(!mixer.is_playing());
    }

    #[test]
    fn inactive_waves_wait_and_new_sounds_are_lost_but_the_music_goes_on() {
        let mut mixer = Mixer::new(100);
        mixer.play_wave(pcm(&[0.1, 0.2]));
        let mut out = [0.0; 1];
        mixer.mix(&mut out);
        mixer.activate_waves(false);
        mixer.play_wave(pcm(&[0.4]));
        mixer.play_music(1, track(&[0.5]));
        mixer.mix(&mut out);
        assert_eq!(out, [0.5]);
        mixer.activate_waves(true);
        let mut later = [0.0; 2];
        mixer.mix(&mut later);
        assert_eq!(later, [0.2, 0.0]);
    }

    #[test]
    fn the_gains_scale_the_music_and_the_sounds_apart() {
        let mut mixer = Mixer::new(100);
        mixer.set_gains(Gains {
            music: 0.5,
            waves: 0.25,
        });
        mixer.play_wave(pcm(&[0.4]));
        mixer.play_music(1, track(&[0.4]));
        let mut out = [0.0; 1];
        mixer.mix(&mut out);
        assert!((out[0] - 0.3).abs() < 1e-6, "{out:?}");
    }

    #[test]
    fn a_sound_at_a_lower_rate_is_stretched() {
        let mut mixer = Mixer::new(200);
        mixer.play_wave(pcm(&[0.0, 0.5]));
        let mut out = [0.0; 4];
        mixer.mix(&mut out);
        assert_eq!(out, [0.0, 0.25, 0.5, 0.5]);
    }

    #[test]
    fn music_starts_again_when_it_plays_again_and_stops_on_request() {
        let mut mixer = Mixer::new(100);
        mixer.play_music(1, track(&[0.1, 0.2, 0.3]));
        let mut out = [0.0; 1];
        mixer.mix(&mut out);
        mixer.play_music(1, track(&[0.1, 0.2, 0.3]));
        mixer.play_music(2, track(&[0.5]));
        mixer.mix(&mut out);
        assert!((out[0] - 0.6).abs() < 1e-6);
        mixer.stop_music();
        mixer.mix(&mut out);
        assert_eq!(out, [0.0]);
    }

    #[test]
    fn new_samples_of_a_music_go_on_from_the_same_time() {
        let mut mixer = Mixer::new(100);
        mixer.play_music(1, track(&[0.1, 0.2, 0.3, 0.4]));
        let mut out = [0.0; 2];
        mixer.mix(&mut out);
        assert_eq!(mixer.music_times(), [(1, 0.02)]);
        mixer.play_music_from(1, track(&[0.5, 0.6, 0.7, 0.8]), 0.02);
        let mut out = [0.0; 1];
        mixer.mix(&mut out);
        assert!((out[0] - 0.7).abs() < 1e-6, "{out:?}");
    }
}
