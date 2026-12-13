//! Standard MIDI files (format 0 or 1, ticks per quarter note) and a small synthesizer
//! that makes their samples at once. It knows note on and off, program change, the
//! volume and expression controllers and the tempo; each General MIDI family of programs
//! gets a simple sound of added sine waves, and channel 10 gets simple drums.

use std::f32::consts::TAU;

use crate::track::{Source, Track};
use crate::{Error, Pcm};

/// The channels that a player plays from a MIDI file of the Microsoft dual format (the
/// authoring rules of the Windows MIDI Mapper). A file has two arrangements; a player
/// plays one of them, or all channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arrangement {
    /// Channels 13 to 15, drums on 16: for FM chips. Windows 3.11 with the "Ad Lib" setup
    /// of the MIDI Mapper plays only these (measured in QEMU).
    Base,
    /// Channels 1 to 9, drums on 10: General MIDI.
    Extended,
    /// All 16 channels, drums only on 10. Windows 95 with its MIDI output "Internal
    /// OPL2/OPL3 FM Synthesis" as a single instrument plays both arrangements at once,
    /// and channel 16 plays its drum keys as melodic notes (measured in QEMU).
    All,
}

/// What a channel plays in an [`Arrangement`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Melodic,
    Drums,
}

impl Arrangement {
    /// The role of the 0-based `channel`, or `None` when the arrangement leaves it out.
    #[must_use]
    pub fn role(self, channel: u8) -> Option<Role> {
        match (self, channel) {
            (Self::Base, 15) | (Self::Extended | Self::All, 9) => Some(Role::Drums),
            (Self::Base, 12..=14) | (Self::Extended, 0..=8) | (Self::All, _) => Some(Role::Melodic),
            _ => None,
        }
    }
}

/// The tempo when the file gives none: 120 quarter notes a minute.
const DEFAULT_TEMPO: u32 = 500_000;
/// The channel of the drums in [`Arrangement::Extended`]; [`render`] moves the drums of
/// the other arrangement to it.
const DRUM_CHANNEL: u8 = 9;
/// The loudness of one note at full velocity and volume; many notes add up.
const NOTE_GAIN: f32 = 0.08;

/// One note of the file, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub start: f64,
    pub end: f64,
    pub channel: u8,
    pub key: u8,
    pub program: u8,
    /// From 0 to 1: the velocity, the volume and the expression of the channel.
    pub loudness: f32,
}

/// The notes of a MIDI file, in the order of their start.
///
/// # Errors
/// Returns an error when the data is not a MIDI file with ticks per quarter note.
pub fn notes(bytes: &[u8]) -> Result<Vec<Note>, Error> {
    Ok(play(&timed(bytes)?))
}

/// An event of a MIDI file at its time in seconds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timed {
    pub time: f64,
    pub kind: Kind,
}

/// The events of a MIDI file in order, with their times in seconds from the tempo changes.
///
/// # Errors
/// Returns an error when the data is not a MIDI file with ticks per quarter note.
pub(crate) fn timed(bytes: &[u8]) -> Result<Vec<Timed>, Error> {
    let mut reader = Reader { bytes, at: 0 };
    if reader.take(4)? != b"MThd" {
        return Err(Error::NotThisKind("MIDI"));
    }
    let header_len = reader.u32()?;
    let _format = reader.u16()?;
    let tracks = reader.u16()?;
    let division = reader.u16()?;
    reader.skip(usize::try_from(header_len).unwrap_or(0).saturating_sub(6))?;
    if division & 0x8000 != 0 {
        return Err(Error::Unsupported("SMPTE time".into()));
    }
    let mut events = Vec::new();
    for track in 0..tracks {
        if reader.at >= bytes.len() {
            break;
        }
        let tag = reader.take(4)?;
        let len = usize::try_from(reader.u32()?).unwrap_or(usize::MAX);
        let body = reader.take(len.min(bytes.len() - reader.at))?;
        if tag == b"MTrk" {
            read_track(body, track, &mut events)?;
        }
    }
    events.sort_by_key(|event| (event.tick, event.track, event.order));
    let division = f64::from(division.max(1));
    let mut tempo = DEFAULT_TEMPO;
    let mut time = 0.0;
    let mut tick = 0;
    let mut timed = Vec::with_capacity(events.len());
    for event in events {
        #[allow(clippy::cast_precision_loss)]
        let ticks = (event.tick - tick) as f64;
        time += ticks * f64::from(tempo) / 1_000_000.0 / division;
        tick = event.tick;
        if let Kind::Tempo(value) = event.kind {
            tempo = value.max(1);
        }
        timed.push(Timed {
            time,
            kind: event.kind,
        });
    }
    Ok(timed)
}

/// The samples of a MIDI file at `rate` samples a second, for the channels of
/// `arrangement`.
///
/// # Errors
/// Returns an error when the data is not a MIDI file with ticks per quarter note.
pub fn render(bytes: &[u8], rate: u32, arrangement: Arrangement) -> Result<Pcm, Error> {
    Ok(Track::made_while_playing(rate, source(bytes, rate, arrangement)?).to_pcm())
}

/// The synthesizer of [`render`], which makes the samples while they play.
///
/// # Errors
/// As [`render`].
pub fn source(bytes: &[u8], rate: u32, arrangement: Arrangement) -> Result<Box<dyn Source>, Error> {
    let notes: Vec<Note> = notes(bytes)?
        .into_iter()
        .filter_map(|note| match arrangement.role(note.channel)? {
            Role::Melodic => Some(note),
            Role::Drums => Some(Note {
                channel: DRUM_CHANNEL,
                ..note
            }),
        })
        .collect();
    let rate_f = f64::from(rate);
    let end = notes
        .iter()
        .map(|note| note.end + voice(note).release())
        .fold(0.0, f64::max);
    Ok(Box::new(NotesSource {
        len: seconds_to_samples(end, rate_f) + 1,
        notes,
        rate: rate_f,
        made: 0,
    }))
}

struct NotesSource {
    notes: Vec<Note>,
    rate: f64,
    /// The count of samples of the file.
    len: usize,
    made: usize,
}

impl Source for NotesSource {
    fn render(&mut self, out: &mut Vec<f32>, count: usize) -> bool {
        let count = count.min(self.len - self.made);
        let mut samples = vec![0.0; count];
        for note in &self.notes {
            add_note(&mut samples, self.made, note, self.rate);
        }
        out.extend(samples.iter().map(|sample| sample.tanh()));
        self.made += count;
        self.made < self.len
    }
}

#[derive(Debug, Clone, Copy)]
struct Event {
    tick: u64,
    track: u16,
    order: usize,
    kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    NoteOn { channel: u8, key: u8, velocity: u8 },
    NoteOff { channel: u8, key: u8 },
    Controller { channel: u8, number: u8, value: u8 },
    Program { channel: u8, program: u8 },
    Tempo(u32),
}

fn read_track(body: &[u8], track: u16, events: &mut Vec<Event>) -> Result<(), Error> {
    let mut reader = Reader { bytes: body, at: 0 };
    let mut tick = 0_u64;
    let mut running = 0_u8;
    while reader.at < body.len() {
        tick += u64::from(reader.variable()?);
        let mut status = reader.u8()?;
        let first = if status < 0x80 {
            let data = status;
            status = running;
            Some(data)
        } else {
            None
        };
        let data = |reader: &mut Reader| first.map_or_else(|| reader.u8(), Ok);
        let channel = status & 0x0F;
        let kind = match status & 0xF0 {
            0x80 => {
                let key = data(&mut reader)?;
                reader.u8()?;
                Some(Kind::NoteOff { channel, key })
            }
            0x90 => {
                let key = data(&mut reader)?;
                let velocity = reader.u8()?;
                Some(if velocity == 0 {
                    Kind::NoteOff { channel, key }
                } else {
                    Kind::NoteOn {
                        channel,
                        key,
                        velocity,
                    }
                })
            }
            0xA0 | 0xE0 => {
                data(&mut reader)?;
                reader.u8()?;
                None
            }
            0xB0 => {
                let number = data(&mut reader)?;
                let value = reader.u8()?;
                Some(Kind::Controller {
                    channel,
                    number,
                    value,
                })
            }
            0xC0 => Some(Kind::Program {
                channel,
                program: data(&mut reader)?,
            }),
            0xD0 => {
                data(&mut reader)?;
                None
            }
            0xF0 => match status {
                0xF0 | 0xF7 => {
                    let len = reader.variable()?;
                    reader.skip(usize::try_from(len).unwrap_or(usize::MAX))?;
                    None
                }
                0xFF => {
                    let kind = reader.u8()?;
                    let len = usize::try_from(reader.variable()?).unwrap_or(usize::MAX);
                    let body = reader.take(len)?;
                    match (kind, body) {
                        (0x2F, _) => break,
                        (0x51, &[a, b, c]) => Some(Kind::Tempo(u32::from_be_bytes([0, a, b, c]))),
                        _ => None,
                    }
                }
                _ => None,
            },
            _ => return Err(Error::Unsupported(format!("MIDI status {status:#x}"))),
        };
        if status < 0xF0 {
            running = status;
        }
        if let Some(kind) = kind {
            events.push(Event {
                tick,
                track,
                order: events.len(),
                kind,
            });
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
struct Channel {
    program: u8,
    volume: u8,
    expression: u8,
}

fn play(events: &[Timed]) -> Vec<Note> {
    let mut channels = [Channel {
        program: 0,
        volume: 100,
        expression: 127,
    }; 16];
    let mut time = 0.0;
    let mut sounding: Vec<Note> = Vec::new();
    let mut notes = Vec::new();
    for event in events {
        time = event.time;
        match event.kind {
            Kind::Tempo(_) => {}
            Kind::Program { channel, program } => channels[usize::from(channel)].program = program,
            Kind::Controller {
                channel,
                number,
                value,
            } => match number {
                7 => channels[usize::from(channel)].volume = value,
                11 => channels[usize::from(channel)].expression = value,
                // All notes off, all sound off.
                120 | 123 => end_notes(&mut sounding, &mut notes, time, |note| {
                    note.channel == channel
                }),
                _ => {}
            },
            Kind::NoteOn {
                channel,
                key,
                velocity,
            } => {
                end_notes(&mut sounding, &mut notes, time, |note| {
                    note.channel == channel && note.key == key
                });
                let state = channels[usize::from(channel)];
                sounding.push(Note {
                    start: time,
                    end: time,
                    channel,
                    key,
                    program: state.program,
                    loudness: f32::from(velocity) / 127.0 * f32::from(state.volume) / 127.0
                        * f32::from(state.expression)
                        / 127.0,
                });
            }
            Kind::NoteOff { channel, key } => {
                end_notes(&mut sounding, &mut notes, time, |note| {
                    note.channel == channel && note.key == key
                });
            }
        }
    }
    end_notes(&mut sounding, &mut notes, time, |_| true);
    notes.sort_by(|a, b| a.start.total_cmp(&b.start));
    notes
}

fn end_notes(
    sounding: &mut Vec<Note>,
    notes: &mut Vec<Note>,
    time: f64,
    ends: impl Fn(&Note) -> bool,
) {
    sounding.retain(|note| {
        if ends(note) {
            notes.push(Note { end: time, ..*note });
            false
        } else {
            true
        }
    });
}

/// How a note sounds: the strength of its harmonics and its envelope, in seconds.
#[derive(Debug, Clone, Copy)]
struct Voice {
    harmonics: &'static [f32],
    attack: f64,
    /// The time in which a held note falls to 1/e; `None` keeps it.
    decay: Option<f64>,
    release: f64,
}

impl Voice {
    fn release(&self) -> f64 {
        self.release
    }
}

fn voice(note: &Note) -> Voice {
    if note.channel == DRUM_CHANNEL {
        return Voice {
            harmonics: &[],
            attack: 0.0,
            decay: None,
            release: drum(note.key).length,
        };
    }
    let (harmonics, attack, decay, release): (&'static [f32], f64, Option<f64>, f64) =
        match note.program / 8 {
            // Piano, chromatic percussion, guitar.
            0 | 1 | 3 => (&[1.0, 0.5, 0.25, 0.12], 0.005, Some(0.9), 0.15),
            // Organ.
            2 => (&[1.0, 0.6, 0.4, 0.2], 0.01, None, 0.08),
            // Bass.
            4 => (&[1.0, 0.35, 0.1], 0.005, Some(1.5), 0.1),
            // Strings and ensembles.
            5 | 6 => (&[1.0, 0.5, 0.33, 0.25, 0.2, 0.16], 0.08, None, 0.25),
            // Brass.
            7 => (&[1.0, 0.6, 0.4, 0.3, 0.2, 0.15], 0.03, None, 0.15),
            // Reeds: mostly odd harmonics.
            8 => (&[1.0, 0.1, 0.4, 0.05, 0.2], 0.04, None, 0.12),
            // Pipes.
            9 => (&[1.0, 0.15, 0.05], 0.05, None, 0.12),
            // Synthesizer leads: a square wave.
            10 => (&[1.0, 0.0, 0.33, 0.0, 0.2, 0.0, 0.14], 0.01, None, 0.1),
            // Synthesizer pads.
            11 => (&[1.0, 0.3, 0.1], 0.3, None, 0.4),
            _ => (&[1.0, 0.3, 0.1], 0.01, Some(0.6), 0.15),
        };
    Voice {
        harmonics,
        attack,
        decay,
        release,
    }
}

/// A drum sound: a falling tone and noise.
#[derive(Debug, Clone, Copy)]
struct Drum {
    /// The tone at the start and at the end, in hertz; 0 for no tone.
    tone: (f32, f32),
    /// The part of the sound that is noise, from 0 to 1.
    noise: f32,
    /// Noise without its low part (cymbals).
    bright: bool,
    length: f64,
}

fn drum(key: u8) -> Drum {
    let drum = |tone, noise, bright, length| Drum {
        tone,
        noise,
        bright,
        length,
    };
    match key {
        35 | 36 => drum((120.0, 45.0), 0.05, false, 0.25),
        38 | 40 => drum((190.0, 160.0), 0.7, false, 0.2),
        41 | 43 => drum((110.0, 80.0), 0.1, false, 0.3),
        45 | 47 => drum((150.0, 110.0), 0.1, false, 0.3),
        48 | 50 => drum((200.0, 150.0), 0.1, false, 0.3),
        42 | 44 => drum((0.0, 0.0), 1.0, true, 0.06),
        46 => drum((0.0, 0.0), 1.0, true, 0.3),
        49 | 52 | 55 | 57 => drum((0.0, 0.0), 1.0, true, 1.2),
        51 | 53 | 59 => drum((0.0, 0.0), 1.0, true, 0.6),
        _ => drum((0.0, 0.0), 1.0, false, 0.1),
    }
}

/// Adds `note` to `samples`, which are the samples of the file from place `from` on.
fn add_note(samples: &mut [f32], from: usize, note: &Note, rate: f64) {
    let start = seconds_to_samples(note.start, rate);
    if start >= from + samples.len() {
        return;
    }
    let gain = note.loudness * NOTE_GAIN;
    if note.channel == DRUM_CHANNEL {
        add_drum(samples, from, start, drum(note.key), gain, rate, note.key);
        return;
    }
    let voice = voice(note);
    let held = (note.end - note.start).max(0.02);
    let length = seconds_to_samples(held + voice.release, rate);
    let frequency = 440.0 * 2_f64.powf((f64::from(note.key) - 69.0) / 12.0);
    let nyquist = rate / 2.0;
    let skip = from.saturating_sub(start);
    let first = start.saturating_sub(from);
    for (offset, sample) in samples
        .iter_mut()
        .skip(first)
        .take(length.saturating_sub(skip))
        .enumerate()
    {
        #[allow(clippy::cast_precision_loss)]
        let t = (offset + skip) as f64 / rate;
        let envelope = envelope(&voice, t, held);
        if envelope <= 0.0 {
            continue;
        }
        let mut value = 0.0;
        for (index, strength) in voice.harmonics.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let harmonic = frequency * (index + 1) as f64;
            if harmonic >= nyquist || *strength == 0.0 {
                continue;
            }
            #[allow(clippy::cast_possible_truncation)]
            let phase = ((harmonic * t).fract() as f32) * TAU;
            value += strength * phase.sin();
        }
        #[allow(clippy::cast_possible_truncation)]
        let envelope = envelope as f32;
        *sample += value * envelope * gain;
    }
}

fn envelope(voice: &Voice, t: f64, held: f64) -> f64 {
    let level = |t: f64| {
        let attack = if voice.attack > 0.0 {
            (t / voice.attack).min(1.0)
        } else {
            1.0
        };
        attack * voice.decay.map_or(1.0, |decay| (-t / decay).exp())
    };
    if t < held {
        level(t)
    } else {
        let released = (t - held) / voice.release.max(0.001);
        level(held) * (1.0 - released).max(0.0)
    }
}

/// Adds a drum that starts at place `start` to `samples`, the samples of the file from
/// place `from` on. Its noise and its tone go on from its start, so the drum runs from there.
fn add_drum(
    samples: &mut [f32],
    from: usize,
    start: usize,
    drum: Drum,
    gain: f32,
    rate: f64,
    key: u8,
) {
    let length = seconds_to_samples(drum.length, rate);
    let mut voice = DrumVoice::new(key);
    for offset in 0..length {
        let value = voice.next(drum, offset, rate);
        // Before the samples the noise and the tone go on; after them the drum stops.
        let Some(at) = (start + offset).checked_sub(from) else {
            continue;
        };
        let Some(sample) = samples.get_mut(at) else {
            break;
        };
        *sample += value * gain * 1.5;
    }
}

/// The noise and the tone of a drum, from its start.
struct DrumVoice {
    noise_state: u32,
    last_noise: f32,
    phase: f32,
}

impl DrumVoice {
    /// A fixed noise for each key, so that a file always gives the same samples.
    fn new(key: u8) -> Self {
        Self {
            noise_state: 0x9E37_79B9_u32 ^ u32::from(key).wrapping_mul(0x85EB_CA6B),
            last_noise: 0.0,
            phase: 0.0,
        }
    }

    /// The sample at `offset` from the start of the drum, with its envelope.
    fn next(&mut self, drum: Drum, offset: usize, rate: f64) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let t = offset as f64 / rate;
        let fall = t / drum.length;
        #[allow(clippy::cast_possible_truncation)]
        let envelope = ((-5.0 * fall).exp() * (1.0 - fall)) as f32;
        self.noise_state ^= self.noise_state << 13;
        self.noise_state ^= self.noise_state >> 17;
        self.noise_state ^= self.noise_state << 5;
        #[allow(clippy::cast_precision_loss)]
        let white = self.noise_state as f32 / u32::MAX as f32 * 2.0 - 1.0;
        let noise = if drum.bright {
            let high = white - self.last_noise;
            self.last_noise = white;
            high * 0.5
        } else {
            white
        };
        #[allow(clippy::cast_possible_truncation)]
        let frequency = drum.tone.0 + (drum.tone.1 - drum.tone.0) * fall.min(1.0) as f32;
        #[allow(clippy::cast_possible_truncation)]
        let step = frequency / rate as f32;
        self.phase = (self.phase + step).fract();
        let tone = (self.phase * TAU).sin();
        (tone * (1.0 - drum.noise) + noise * drum.noise) * envelope
    }
}

fn seconds_to_samples(seconds: f64, rate: f64) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let samples = (seconds.max(0.0) * rate).round() as usize;
    samples
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let part = self
            .bytes
            .get(self.at..self.at.saturating_add(len))
            .ok_or(Error::Truncated("MIDI file"))?;
        self.at += len;
        Ok(part)
    }

    fn skip(&mut self, len: usize) -> Result<(), Error> {
        self.take(len).map(|_| ())
    }

    fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, Error> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, Error> {
        let bytes = self.take(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// A number of 7 bits in each byte; the high bit tells that a byte follows.
    fn variable(&mut self) -> Result<u32, Error> {
        let mut value = 0_u32;
        for _ in 0..4 {
            let byte = self.u8()?;
            value = (value << 7) | u32::from(byte & 0x7F);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(Error::Unsupported(
            "a variable number of more than 4 bytes".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A format 0 file, 96 ticks a quarter note: a tempo of 1 second a quarter note,
    /// program 40 on channel 0, then notes 60 and 64 (running status), and a drum.
    fn file() -> Vec<u8> {
        let track: &[u8] = &[
            0x00, 0xFF, 0x51, 0x03, 0x0F, 0x42, 0x40, // tempo 1 000 000
            0x00, 0xC0, 40, // program 40
            0x00, 0x90, 60, 127, // note on 60
            0x60, 64, 64, // 96 ticks later, running status: note on 64
            0x00, 60, 0, // note on 60 with velocity 0: off
            0x81, 0x40, 0x80, 64, 0, // 192 ticks later: note off 64
            0x00, 0x99, 36, 100, // drum 36
            0x00, 0xFF, 0x2F, 0x00,
        ];
        let mut bytes = b"MThd".to_vec();
        bytes.extend(6_u32.to_be_bytes());
        bytes.extend([0, 0, 0, 1, 0, 96]);
        bytes.extend(b"MTrk");
        bytes.extend(u32::try_from(track.len()).unwrap().to_be_bytes());
        bytes.extend(track);
        bytes
    }

    #[test]
    fn notes_have_the_times_of_the_tempo_and_running_status() {
        let notes = notes(&file()).unwrap();
        let times: Vec<_> = notes
            .iter()
            .map(|note| (note.channel, note.key, note.program, note.start, note.end))
            .collect();
        assert_eq!(
            times,
            [
                (0, 60, 40, 0.0, 1.0),
                (0, 64, 40, 1.0, 3.0),
                (9, 36, 0, 3.0, 3.0)
            ]
        );
        assert!((notes[1].loudness - 64.0 / 127.0 * 100.0 / 127.0).abs() < 1e-6);
    }

    #[test]
    fn the_samples_last_until_the_end_of_the_last_sound_and_stay_in_range() {
        let pcm = render(&file(), 8000, Arrangement::Extended).unwrap();
        assert_eq!(pcm.rate, 8000);
        assert_eq!(pcm.samples.len(), 8000 * 3 + 2000 + 1);
        assert!(pcm.samples.iter().all(|sample| sample.abs() <= 1.0));
        assert!(pcm.samples[4000].abs() > 0.0, "the first note sounds");
    }

    #[test]
    fn other_data_is_not_midi() {
        assert_eq!(notes(b"RIFF"), Err(Error::NotThisKind("MIDI")));
    }
}
