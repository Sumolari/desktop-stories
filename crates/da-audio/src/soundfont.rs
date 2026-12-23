//! A SoundFont synthesizer for the MIDI files ([`render`], with `rustysynth`), and the tool
//! that makes the bundled SoundFont smaller ([`resample_sf2`]).

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

pub use rustysynth::SoundFont;
use rustysynth::{Synthesizer, SynthesizerSettings};

use crate::midi::{self, Arrangement, Kind};
use crate::track::{Source, Track};
use crate::{Error, Pcm};

/// The file name of the SoundFont of the project, in `banks/`: FluidR3Mono GM 2.315 (MIT
/// license), resampled to 22050 Hz by [`resample_sf2`], with only the presets that the
/// music of the game plays ([`crate::sf2_subset`]), and packed by [`crate::sf2_pack`].
/// See `banks/README.md`.
pub const FLUID_FILE_NAME: &str = "fluidr3mono-gm-22050-game.sf2pack";

/// The packed SoundFont of the project ([`FLUID_FILE_NAME`]), in the program with the
/// feature `bundled-soundfont`.
#[cfg(feature = "bundled-soundfont")]
pub const FLUID_PACKED: &[u8] = include_bytes!("../banks/fluidr3mono-gm-22050-game.sf2pack");

/// [`FLUID_PACKED`] unpacked by the build script (`build.rs`): the form for the program,
/// which reads it with no unpack.
#[cfg(feature = "bundled-soundfont")]
pub const FLUID: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fluid.sf2"));

/// The license and the copyright notices of the SoundFont of the project. Programs that contain the
/// SoundFont must show them.
#[must_use]
pub fn fluid_license() -> &'static str {
    include_str!("../banks/FLUIDR3MONO-LICENSE.md")
}

/// Reads a SoundFont 2 file, packed by [`crate::sf2_pack`] or not.
///
/// # Errors
/// Returns an error when the data is not a SoundFont 2 file that `rustysynth` reads.
pub fn load(bytes: &[u8]) -> Result<Arc<SoundFont>, Error> {
    if crate::sf2_pack::is_packed(bytes) {
        return load(&crate::sf2_pack::unpack(bytes)?);
    }
    let mut reader = bytes;
    SoundFont::new(&mut reader)
        .map(Arc::new)
        .map_err(|error| Error::Unsupported(format!("SoundFont: {error}")))
}

/// The longest time that the notes ring after the last event of a file.
const TAIL_SECONDS: f64 = 3.0;
/// Rendered samples below this level count as silence at the end.
const SILENCE: f32 = 1e-4;

/// The samples of a MIDI file at `rate` samples a second (16000 to 192000), with the
/// General MIDI arrangement (channels 1 to 10, drums on 10) and `sound_font`. The two
/// outputs of the synthesizer are mixed to one.
///
/// # Errors
/// Returns an error when the data is not a MIDI file with ticks per quarter note, or when
/// the rate is out of range.
pub fn render(bytes: &[u8], rate: u32, sound_font: &Arc<SoundFont>) -> Result<Pcm, Error> {
    Ok(Track::made_while_playing(rate, source(bytes, rate, sound_font)?).to_pcm())
}

/// The synthesizer of [`render`], which makes the samples while they play.
///
/// # Errors
/// As [`render`].
pub fn source(
    bytes: &[u8],
    rate: u32,
    sound_font: &Arc<SoundFont>,
) -> Result<Box<dyn Source>, Error> {
    let events = midi::timed(bytes)?;
    let sample_rate =
        i32::try_from(rate).map_err(|_| Error::Unsupported(format!("rate {rate}")))?;
    let settings = SynthesizerSettings::new(sample_rate);
    let synthesizer = Synthesizer::new(sound_font, &settings)
        .map_err(|error| Error::Unsupported(format!("synthesizer: {error}")))?;
    Ok(Box::new(SoundFontSource {
        synthesizer,
        events,
        next: 0,
        made: 0,
        rate,
        tail: None,
        ready: VecDeque::new(),
    }))
}

struct SoundFontSource {
    synthesizer: Synthesizer,
    events: Vec<midi::Timed>,
    /// The next event of `events`.
    next: usize,
    /// The count of samples of the synthesizer, in `ready` or given.
    made: usize,
    rate: u32,
    /// After the last event: the place where the tail ends.
    tail: Option<usize>,
    /// Samples of the tail, made a step at a time to find its silent end.
    ready: VecDeque<f32>,
}

impl SoundFontSource {
    fn synthesize(&mut self, count: usize, out: &mut impl Extend<f32>) {
        let mut left = vec![0.0; count];
        let mut right = vec![0.0; count];
        self.synthesizer.render(&mut left, &mut right);
        out.extend(left.iter().zip(&right).map(|(l, r)| (l + r) / 2.0));
        self.made += count;
    }
}

impl Source for SoundFontSource {
    fn render(&mut self, out: &mut Vec<f32>, count: usize) -> bool {
        let goal = out.len() + count;
        while out.len() < goal {
            if let Some(event) = self.events.get(self.next) {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let due = (event.time * f64::from(self.rate)).round() as usize;
                if due <= self.made {
                    if let Some((channel, command, first, second)) = message(event.kind) {
                        self.synthesizer
                            .process_midi_message(channel, command, first, second);
                    }
                    self.next += 1;
                } else {
                    let count = (due - self.made).min(goal - out.len());
                    self.synthesize(count, out);
                }
                continue;
            }
            if let Some(sample) = self.ready.pop_front() {
                out.push(sample);
                continue;
            }
            let tail_end = *self.tail.get_or_insert_with(|| {
                self.synthesizer.note_off_all(false);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let tail = (TAIL_SECONDS * f64::from(self.rate)) as usize;
                self.made + tail
            });
            if self.made >= tail_end {
                return false;
            }
            let step = (self.rate / 20) as usize;
            let mut ready = std::mem::take(&mut self.ready);
            self.synthesize(step, &mut ready);
            let silent = ready.iter().all(|sample| sample.abs() < SILENCE);
            self.ready = ready;
            if silent {
                // The silent step is the last: the original keeps it.
                self.tail = Some(self.made);
            }
        }
        true
    }
}

/// The MIDI message of an event of the General MIDI arrangement: channel, command, data.
fn message(kind: Kind) -> Option<(i32, i32, i32, i32)> {
    let (channel, command, first, second) = match kind {
        Kind::NoteOn {
            channel,
            key,
            velocity,
        } => (channel, 0x90, key, velocity),
        Kind::NoteOff { channel, key } => (channel, 0x80, key, 0),
        Kind::Controller {
            channel,
            number,
            value,
        } => (channel, 0xB0, number, value),
        Kind::Program { channel, program } => (channel, 0xC0, program, 0),
        Kind::Tempo(_) => return None,
    };
    Arrangement::Extended.role(channel)?;
    Some((
        i32::from(channel),
        command,
        i32::from(first),
        i32::from(second),
    ))
}

/// The zero samples that the SoundFont 2 format puts after each sample.
pub(crate) const SAMPLE_GAP: usize = 46;
pub(crate) const SAMPLE_HEADER: usize = 46;
/// The half length of the low-pass filter of [`resample`], in output samples.
const FILTER_HALF_TAPS: i64 = 24;

/// A SoundFont 2 file with each sample above `max_rate` resampled to about `max_rate`.
/// The `sm24` chunk (the low 8 bits of 24-bit samples) is dropped. The loop length of a
/// looped sample stays a whole number of samples: the new rate of the sample comes from
/// it, so that the pitch of the loop does not change.
///
/// # Errors
/// Returns an error when the data is not a SoundFont 2 file with one `smpl` chunk.
pub fn resample_sf2(bytes: &[u8], max_rate: u32) -> Result<Vec<u8>, Error> {
    let chunks = riff_lists(bytes)?;
    let find = |list: &str, id: &[u8; 4]| {
        chunks
            .iter()
            .find(|chunk| chunk.list == list && &chunk.id == id)
            .map(|chunk| chunk.data)
    };
    let smpl = find("sdta", b"smpl").ok_or(Error::NotThisKind("SoundFont 2"))?;
    let shdr = find("pdta", b"shdr").ok_or(Error::NotThisKind("SoundFont 2"))?;
    let samples: Vec<i16> = smpl
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| i16::from_le_bytes(pair))
        .collect();
    let mut new_samples: Vec<i16> = Vec::new();
    let mut new_shdr = Vec::with_capacity(shdr.len());
    let mut done: HashMap<[u32; 5], [u32; 5]> = HashMap::new();
    let headers = shdr.as_chunks::<SAMPLE_HEADER>().0;
    for (index, header) in headers.iter().enumerate() {
        let mut header = *header;
        let field = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap_or([0; 4]));
        let old = [field(20), field(24), field(28), field(32), field(36)];
        let is_last = index + 1 == headers.len();
        if !is_last {
            let new = if let Some(new) = done.get(&old) {
                *new
            } else {
                let new = resample_one(&samples, old, max_rate, &mut new_samples)?;
                done.insert(old, new);
                new
            };
            for (place, value) in [20, 24, 28, 32, 36].into_iter().zip(new) {
                header[place..place + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        new_shdr.extend_from_slice(&header);
    }
    let new_smpl: Vec<u8> = new_samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    Ok(write_sf2(
        &chunks,
        &[(*b"smpl", &new_smpl), (*b"shdr", &new_shdr)],
    ))
}

/// A SoundFont 2 file with the chunks of `chunks`, where each chunk of `changed` (by its
/// id) has its new data. The `sm24` chunk is dropped: it goes with the old samples.
pub(crate) fn write_sf2(chunks: &[Chunk<'_>], changed: &[([u8; 4], &[u8])]) -> Vec<u8> {
    let mut lists: Vec<(String, Vec<u8>)> = Vec::new();
    for chunk in chunks {
        if chunk.list == "sdta" && &chunk.id == b"sm24" {
            continue;
        }
        let data = changed
            .iter()
            .find(|(id, _)| *id == chunk.id)
            .map_or(chunk.data, |(_, data)| *data);
        if !lists.iter().any(|(list, _)| *list == chunk.list) {
            lists.push((chunk.list.clone(), Vec::new()));
        }
        if let Some((_, body)) = lists.iter_mut().find(|(list, _)| *list == chunk.list) {
            push_chunk(body, chunk.id, data);
        }
    }
    let mut form = b"sfbk".to_vec();
    for (list, body) in lists {
        let mut list_body = list.into_bytes();
        list_body.extend(body);
        push_chunk(&mut form, *b"LIST", &list_body);
    }
    let mut out = Vec::new();
    push_chunk(&mut out, *b"RIFF", &form);
    out
}

/// Resamples the sample with start, end, loop start, loop end and rate `old` to the end
/// of `out`, and gives its new values.
fn resample_one(
    samples: &[i16],
    old: [u32; 5],
    max_rate: u32,
    out: &mut Vec<i16>,
) -> Result<[u32; 5], Error> {
    let [start, end, loop_start, loop_end, rate] = old.map(|value| value as usize);
    let source = samples
        .get(start..end)
        .ok_or(Error::Truncated("SoundFont sample data"))?;
    let new_start = out.len();
    let to_u32 = |value: usize| u32::try_from(value).map_err(|_| Error::Unsupported("size".into()));
    if rate <= max_rate as usize || source.is_empty() {
        out.extend_from_slice(source);
        out.extend([0; SAMPLE_GAP]);
        let shift = |value: usize| to_u32(value + new_start - start);
        return Ok([
            to_u32(new_start)?,
            to_u32(new_start + source.len())?,
            shift(loop_start.clamp(start, end))?,
            shift(loop_end.clamp(start, end))?,
            old[4],
        ]);
    }
    #[allow(clippy::cast_precision_loss)]
    let mut ratio = f64::from(max_rate) / rate as f64;
    let looped = loop_start >= start && loop_end > loop_start && loop_end <= end;
    if looped {
        let length = loop_end - loop_start;
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        let new_length = ((length as f64 * ratio).round() as usize).max(1);
        #[allow(clippy::cast_precision_loss)]
        {
            ratio = new_length as f64 / length as f64;
        }
    }
    let resampled = resample(source, ratio);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let place = |value: usize| ((value - start) as f64 * ratio).round() as usize;
    let count = resampled.len();
    out.extend(resampled);
    out.extend([0; SAMPLE_GAP]);
    // The loop points of a sample that does not loop stay in its data: an instrument can
    // still set a loop mode.
    let new_loop_start = place(loop_start.clamp(start, end)).min(count);
    let new_loop_end = place(loop_end.clamp(start, end)).min(count);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let new_rate = (rate as f64 * ratio).round() as u32;
    Ok([
        to_u32(new_start)?,
        to_u32(new_start + count)?,
        to_u32(new_start + new_loop_start)?,
        to_u32(new_start + new_loop_end)?,
        new_rate,
    ])
}

/// `source` at `ratio` times its rate (below 1), through a windowed-sinc low-pass filter at
/// the new half rate.
fn resample(source: &[i16], ratio: f64) -> Vec<i16> {
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let count = ((source.len() as f64 * ratio).ceil() as usize).max(1);
    #[allow(clippy::cast_precision_loss)]
    let half_width = FILTER_HALF_TAPS as f64 / ratio;
    (0..count)
        .map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let center = index as f64 / ratio;
            #[allow(clippy::cast_possible_truncation)]
            let first = (center - half_width).ceil() as i64;
            #[allow(clippy::cast_possible_truncation)]
            let last = (center + half_width).floor() as i64;
            let mut sum = 0.0;
            for at in first.max(0)..=last {
                let Some(&value) = usize::try_from(at).ok().and_then(|at| source.get(at)) else {
                    break;
                };
                #[allow(clippy::cast_precision_loss)]
                let distance = at as f64 - center;
                sum += f64::from(value)
                    * ratio
                    * sinc(distance * ratio)
                    * window(distance / half_width);
            }
            #[allow(clippy::cast_possible_truncation)]
            let sample = sum.round().clamp(-32768.0, 32767.0) as i16;
            sample
        })
        .collect()
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let angle = std::f64::consts::PI * x;
        angle.sin() / angle
    }
}

/// The Blackman window over -1 to 1.
fn window(x: f64) -> f64 {
    if x.abs() >= 1.0 {
        return 0.0;
    }
    let angle = std::f64::consts::PI * (x + 1.0);
    0.42 - 0.5 * angle.cos() + 0.08 * (2.0 * angle).cos()
}

pub(crate) struct Chunk<'a> {
    pub(crate) list: String,
    pub(crate) id: [u8; 4],
    pub(crate) data: &'a [u8],
}

/// Where the sample data of the `smpl` chunk is in a SoundFont 2 file.
pub(crate) fn sample_data_range(bytes: &[u8]) -> Result<std::ops::Range<usize>, Error> {
    let chunks = riff_lists(bytes)?;
    let smpl = chunks
        .iter()
        .find(|chunk| chunk.list == "sdta" && &chunk.id == b"smpl")
        .ok_or(Error::NotThisKind("SoundFont 2"))?;
    let start = smpl.data.as_ptr().addr() - bytes.as_ptr().addr();
    Ok(start..start + smpl.data.len())
}

/// The chunks inside the `LIST` chunks of a `RIFF sfbk` file, in order.
pub(crate) fn riff_lists(bytes: &[u8]) -> Result<Vec<Chunk<'_>>, Error> {
    if bytes.get(0..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"sfbk") {
        return Err(Error::NotThisKind("SoundFont 2"));
    }
    let mut chunks = Vec::new();
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let (id, body) = chunk_at(bytes, at)?;
        at += 8 + body.len() + body.len() % 2;
        if &id != b"LIST" || body.len() < 4 {
            continue;
        }
        let list = String::from_utf8_lossy(&body[0..4]).into_owned();
        let mut inner = 4;
        while inner + 8 <= body.len() {
            let (id, data) = chunk_at(body, inner)?;
            inner += 8 + data.len() + data.len() % 2;
            chunks.push(Chunk {
                list: list.clone(),
                id,
                data,
            });
        }
    }
    Ok(chunks)
}

fn chunk_at(bytes: &[u8], at: usize) -> Result<([u8; 4], &[u8]), Error> {
    let header = bytes
        .get(at..at + 8)
        .ok_or(Error::Truncated("SoundFont chunk"))?;
    let id = [header[0], header[1], header[2], header[3]];
    let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    let data = bytes
        .get(at + 8..at + 8 + length)
        .ok_or(Error::Truncated("SoundFont chunk"))?;
    Ok((id, data))
}

pub(crate) fn push_chunk(out: &mut Vec<u8>, id: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&id);
    out.extend(u32::try_from(data.len()).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_looped_sample_keeps_a_whole_loop_and_its_pitch() {
        let samples: Vec<i16> = (0..1000)
            .map(|index| {
                let phase = f64::from(index) * std::f64::consts::TAU / 100.0;
                #[allow(clippy::cast_possible_truncation)]
                let value = (phase.sin() * 10_000.0) as i16;
                value
            })
            .collect();
        let mut out = vec![7; 3];
        let [start, end, loop_start, loop_end, rate] =
            resample_one(&samples, [0, 1000, 201, 501, 44_100], 22_050, &mut out).unwrap();
        assert_eq!((start, end), (3, 3 + 500));
        assert_eq!(loop_end - loop_start, 150, "300 samples at half the rate");
        assert_eq!(rate, 22_050);
        assert_eq!(out.len(), 3 + 500 + SAMPLE_GAP);
        assert!(out[end as usize..].iter().all(|&sample| sample == 0));
        let peak = out[100..400]
            .iter()
            .map(|sample| sample.unsigned_abs())
            .max();
        assert!(
            peak.is_some_and(|peak| (9_000..=10_500).contains(&peak)),
            "{peak:?}"
        );
    }

    #[test]
    fn a_loop_that_does_not_divide_gives_its_own_rate() {
        let samples = vec![0_i16; 1000];
        let mut out = Vec::new();
        let [_, _, loop_start, loop_end, rate] =
            resample_one(&samples, [0, 1000, 0, 101, 44_100], 22_050, &mut out).unwrap();
        assert_eq!(loop_end - loop_start, 51);
        assert_eq!(rate, 22_268, "44100 times 51 / 101");
    }

    #[test]
    fn a_sample_at_or_below_the_rate_stays_as_it_is() {
        let samples: Vec<i16> = (0..50).collect();
        let mut out = vec![1; 10];
        let new = resample_one(&samples, [5, 45, 10, 30, 22_050], 22_050, &mut out).unwrap();
        assert_eq!(new, [10, 50, 15, 35, 22_050]);
        assert_eq!(&out[10..50], &samples[5..45]);
    }

    #[test]
    fn data_that_is_not_a_soundfont_is_refused() {
        assert!(resample_sf2(b"RIFF\0\0\0\0WAVE", 22_050).is_err());
        assert!(load(b"not a SoundFont").is_err());
    }

    /// A MIDI file with one note of `key` from its start, after a change to `program`.
    #[cfg(feature = "bundled-soundfont")]
    fn one_note(channel: u8, program: u8, key: u8) -> Vec<u8> {
        let track = [
            0x00,
            0xC0 | channel,
            program,
            0x00,
            0x90 | channel,
            key,
            100,
            0x83,
            0x60,
            0x80 | channel,
            key,
            0,
            0x00,
            0xFF,
            0x2F,
            0x00,
        ];
        let mut bytes = b"MThd\0\0\0\x06\0\0\0\x01\x01\xE0MTrk".to_vec();
        bytes.extend(u32::try_from(track.len()).unwrap().to_be_bytes());
        bytes.extend(track);
        bytes
    }

    #[test]
    #[cfg(feature = "bundled-soundfont")]
    fn the_unpacked_soundfont_is_the_packed_one() {
        assert_eq!(crate::sf2_pack::unpack(FLUID_PACKED).unwrap(), FLUID);
        assert!(!crate::sf2_pack::is_packed(FLUID));
    }

    #[test]
    #[cfg(feature = "bundled-soundfont")]
    fn the_bundled_soundfont_plays_the_general_midi_channels_only() {
        let sound_font = load(FLUID).unwrap();
        // Strings (program 48) and the snare drum (key 40) are in the music of the game.
        let peak = |channel: u8, key: u8| {
            let pcm = render(&one_note(channel, 48, key), 22_050, &sound_font).unwrap();
            pcm.samples
                .iter()
                .fold(0.0_f32, |peak, s| peak.max(s.abs()))
        };
        assert!(peak(0, 60) > 0.02, "channel 1");
        assert!(peak(9, 40) > 0.02, "channel 10, drums");
        assert!(peak(12, 60) < 1e-6, "channel 13 is not General MIDI");
        assert!(fluid_license().contains("Frank Wen"));
    }
}
