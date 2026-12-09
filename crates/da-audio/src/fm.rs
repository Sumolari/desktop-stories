//! MIDI files on the OPL2 chip ([`crate::opl`]), as an FM driver of Windows plays them.
//!
//! A [`Bank`] gives the register values of each General MIDI program and  key. Two
//! formats load:
//! - The DMX `GENMIDI` format. [`Bank::freedoom`] is the bank of the Freedoom project
//!   (BSD license, see `banks/README.md`): 2-operator voices, one or two for each note,
//!   and the s as melodic voices with a fixed note.
//! - The Ad Lib `BNK` format with a drum map: the resources 256 and 257 of the Windows 3.1
//!   driver `MSADLIB.DRV` ([`Bank::from_adlib`]). Its drums use the rhythm mode of the
//!   chip, so 6 channels stay for the melodic notes.
//!
//! The driver gives each note a free chip channel (the one free for the longest time), or
//! takes the channel of the oldest note. The velocity, the volume (controller 7) and the
//! expression (controller 11) lower the level of the carrier (and of the modulator of an
//! additive voice) with the General MIDI curve of 40 log10. Pan and modulation have no
//! effect: the chip has one output.

use std::collections::BTreeMap;

use crate::midi::{self, Arrangement, Kind, Role};
use crate::opl::{self, Opl2};
use crate::{Error, Pcm};

/// The Freedoom bank in the DMX format.
pub const FREEDOOM_GENMIDI: &[u8] = include_bytes!("../banks/freedoom-genmidi.op2");

const GENMIDI_HEADER: &[u8] = b"#OPL_II#";
const GENMIDI_INSTRUMENTS: usize = 175;
const GENMIDI_RECORD: usize = 36;
const BNK_SIGNATURE: &[u8] = b"ADLIB-";
const BNK_RECORD: usize = 30;
const FIRST_DRUM_KEY: u8 = 35;

/// The register offset of the modulator of each channel; the carrier is 3 after it.
const MODULATOR_OFFSET: [u8; 9] = [0x00, 0x01, 0x02, 0x08, 0x09, 0x0A, 0x10, 0x11, 0x12];

/// The chip level of one full voice in [`Pcm`] samples.
const OUTPUT_SCALE: f32 = 1.0 / 16_000.0;
/// The longest time that the notes ring after the last event of a file.
const TAIL_SECONDS: f64 = 3.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct OperatorRegisters {
    /// Register 0x20: tremolo, vibrato, sustain, key scale rate, multiple.
    character: u8,
    /// Register 0x40: key scale level and total level.
    level: u8,
    /// Register 0x60.
    attack_decay: u8,
    /// Register 0x80.
    sustain_release: u8,
    /// Register 0xE0.
    waveform: u8,
}

impl OperatorRegisters {
    fn write(self, chip: &mut Opl2, offset: u8, attenuation: u8) {
        chip.write(0x20 + offset, self.character);
        chip.write(0x40 + offset, lowered(self.level, attenuation));
        chip.write(0x60 + offset, self.attack_decay);
        chip.write(0x80 + offset, self.sustain_release);
        chip.write(0xE0 + offset, self.waveform);
    }
}

/// `level` (register 0x40) lowered by `attenuation` steps of 0.75 dB.
fn lowered(level: u8, attenuation: u8) -> u8 {
    (level & 0xC0) | (level & 0x3F).saturating_add(attenuation).min(0x3F)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Voice {
    modulator: OperatorRegisters,
    carrier: OperatorRegisters,
    /// Register 0xC0: feedback and connection (bit 0 set: additive).
    feedback_connection: u8,
    /// Semitones added to the note.
    note_offset: i16,
    /// 1/32 semitones added to the note.
    detune: i16,
}

impl Voice {
    fn additive(self) -> bool {
        self.feedback_connection & 1 != 0
    }
}

/// The drums of the rhythm mode, with their bits in register 0xBD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drum {
    Bass,
    Snare,
    Tom,
    Cymbal,
    HiHat,
}

impl Drum {
    fn from_voice(voice: u8) -> Option<Self> {
        Some(match voice {
            6 => Self::Bass,
            7 => Self::Snare,
            8 => Self::Tom,
            9 => Self::Cymbal,
            10 => Self::HiHat,
            _ => return None,
        })
    }

    fn bit(self) -> u8 {
        match self {
            Self::Bass => 0x10,
            Self::Snare => 0x08,
            Self::Tom => 0x04,
            Self::Cymbal => 0x02,
            Self::HiHat => 0x01,
        }
    }

    /// The chip channel that gives the frequency.
    fn channel(self) -> u8 {
        match self {
            Self::Bass => 6,
            Self::Snare | Self::HiHat => 7,
            Self::Tom | Self::Cymbal => 8,
        }
    }

    /// The register offset of the operator of a one-operator drum.
    fn offset(self) -> u8 {
        match self {
            Self::Bass => 0x10,
            Self::HiHat => 0x11,
            Self::Tom => 0x12,
            Self::Snare => 0x14,
            Self::Cymbal => 0x15,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Instrument {
    voices: Vec<Voice>,
    fixed_note: Option<u8>,
    drum: Option<Drum>,
}

/// The instruments of the 128 General MIDI programs and of the drum keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bank {
    melodic: Vec<Instrument>,
    drums: BTreeMap<u8, Instrument>,
}

impl Bank {
    /// The bank of the Freedoom project.
    ///
    /// # Panics
    /// Never: a test reads the bundled bank.
    #[must_use]
    pub fn freedoom() -> Self {
        Self::from_genmidi(FREEDOOM_GENMIDI).unwrap_or_else(|error| panic!("{error}"))
    }

    /// Reads a bank in the DMX `GENMIDI` format.
    ///
    /// # Errors
    /// Returns an error when the data is not such a bank.
    pub fn from_genmidi(bytes: &[u8]) -> Result<Self, Error> {
        if !bytes.starts_with(GENMIDI_HEADER) {
            return Err(Error::NotThisKind("GENMIDI"));
        }
        let records = bytes
            .get(GENMIDI_HEADER.len()..GENMIDI_HEADER.len() + GENMIDI_INSTRUMENTS * GENMIDI_RECORD)
            .ok_or(Error::Truncated("GENMIDI bank"))?;
        let instruments: Vec<Instrument> = records
            .as_chunks::<GENMIDI_RECORD>()
            .0
            .iter()
            .map(|record| genmidi_instrument(record))
            .collect();
        let (melodic, drums) = instruments.split_at(128);
        Ok(Self {
            melodic: melodic.to_vec(),
            drums: (FIRST_DRUM_KEY..).zip(drums.iter().cloned()).collect(),
        })
    }

    /// Reads an Ad Lib `BNK` bank and its drum map: the resources 256 and 257 of the
    /// Windows 3.1 driver `MSADLIB.DRV`. The melodic instruments have the names `001` to
    /// `128`. The drum map has 3 bytes for each key: the key, the record of its
    /// instrument and the note to play; a key of 0 ends it.
    ///
    /// # Errors
    /// Returns an error when the data is not such a bank.
    pub fn from_adlib(bank: &[u8], drum_map: &[u8]) -> Result<Self, Error> {
        if bank.get(2..8) != Some(BNK_SIGNATURE) {
            return Err(Error::NotThisKind("BNK"));
        }
        let header = bank.get(10..20).ok_or(Error::Truncated("BNK header"))?;
        let count = usize::from(u16::from_le_bytes([header[0], header[1]]));
        let names = u32_at(header, 2);
        let data = u32_at(header, 6);
        let record = |index: usize| {
            let start = data.checked_add(index.checked_mul(BNK_RECORD)?)?;
            bank.get(start..start + BNK_RECORD).map(bnk_instrument)
        };
        let mut melodic = vec![None; 128];
        for entry in 0..count {
            let start = names + entry * 12;
            let name = bank
                .get(start..start + 12)
                .ok_or(Error::Truncated("BNK names"))?;
            let index = usize::from(u16::from_le_bytes([name[0], name[1]]));
            let text: String = name[3..]
                .iter()
                .take_while(|&&byte| byte != 0)
                .map(|&byte| char::from(byte))
                .collect();
            if name[2] != 0
                && text.len() == 3
                && let Ok(program @ 1..=128) = text.parse::<usize>()
            {
                melodic[program - 1] = record(index);
            }
        }
        let mut drums = BTreeMap::new();
        for &[key, index, note] in drum_map.as_chunks::<3>().0 {
            if key == 0 {
                break;
            }
            if let Some(mut instrument) = record(usize::from(index)) {
                instrument.fixed_note = Some(note);
                drums.insert(key, instrument);
            }
        }
        let silent = Instrument {
            voices: vec![Voice::default()],
            fixed_note: None,
            drum: None,
        };
        Ok(Self {
            melodic: melodic
                .into_iter()
                .map(|instrument| instrument.unwrap_or_else(|| silent.clone()))
                .collect(),
            drums,
        })
    }

    fn uses_rhythm(&self) -> bool {
        self.drums
            .values()
            .chain(&self.melodic)
            .any(|instrument| instrument.drum.is_some())
    }
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    let value = u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn genmidi_instrument(record: &[u8]) -> Instrument {
    let flags = u16::from_le_bytes([record[0], record[1]]);
    let fine_tuning = i16::from(record[2]);
    let operator = |bytes: &[u8]| OperatorRegisters {
        character: bytes[0],
        attack_decay: bytes[1],
        sustain_release: bytes[2],
        waveform: bytes[3],
        level: bytes[4] | (bytes[5] & 0x3F),
    };
    let voice = |bytes: &[u8], detune: i16| Voice {
        modulator: operator(&bytes[0..6]),
        feedback_connection: bytes[6],
        carrier: operator(&bytes[7..13]),
        note_offset: i16::from_le_bytes([bytes[14], bytes[15]]),
        detune,
    };
    let mut voices = vec![voice(&record[4..20], 0)];
    if flags & 4 != 0 {
        voices.push(voice(&record[20..36], fine_tuning / 2 - 64));
    }
    Instrument {
        voices,
        fixed_note: (flags & 1 != 0).then_some(record[3]),
        drum: None,
    }
}

/// An Ad Lib instrument record: mode, voice, two operators of 13 values (key scale level,
/// multiple, feedback, attack, sustain level, sustain, decay, release, total level,
/// tremolo, vibrato, key scale rate, FM connection) and two waveforms.
fn bnk_instrument(record: &[u8]) -> Instrument {
    let operator = |values: &[u8], waveform: u8| OperatorRegisters {
        character: (values[9] & 1) << 7
            | (values[10] & 1) << 6
            | u8::from(values[5] != 0) << 5
            | (values[11] & 1) << 4
            | (values[1] & 0x0F),
        level: (values[0] & 3) << 6 | (values[8] & 0x3F),
        attack_decay: (values[3] & 0x0F) << 4 | (values[6] & 0x0F),
        sustain_release: (values[4] & 0x0F) << 4 | (values[7] & 0x0F),
        waveform: waveform & 3,
    };
    let first = &record[2..15];
    let voice = Voice {
        modulator: operator(first, record[28]),
        carrier: operator(&record[15..28], record[29]),
        feedback_connection: (first[2] & 7) << 1 | u8::from(first[12] == 0),
        note_offset: 0,
        detune: 0,
    };
    Instrument {
        voices: vec![voice],
        fixed_note: None,
        drum: if record[0] == 0 {
            None
        } else {
            Drum::from_voice(record[1])
        },
    }
}

/// The frequency number and block of a note in semitones (69 is A at 440 Hz).
fn frequency(note: f64) -> (u16, u8) {
    let hertz = 440.0 * ((note - 69.0) / 12.0).exp2();
    for block in 0..8_u8 {
        let number = hertz * f64::from(1_u32 << (20 - block)) / f64::from(opl::RATE);
        if number < 1023.5 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            return (number.round().max(0.0) as u16, block);
        }
    }
    (1023, 7)
}

/// Steps of 0.75 dB for a MIDI value with the General MIDI curve (40 log10).
fn attenuation(values: &[u8]) -> u8 {
    let decibels: f64 = values
        .iter()
        .map(|&value| {
            if value == 0 {
                f64::INFINITY
            } else {
                -40.0 * (f64::from(value) / 127.0).log10()
            }
        })
        .sum();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = (decibels / 0.75).round().min(63.0) as u8;
    steps
}

#[derive(Debug, Clone, Copy)]
struct ChannelState {
    program: u8,
    volume: u8,
    expression: u8,
}

impl Default for ChannelState {
    fn default() -> Self {
        Self {
            program: 0,
            volume: 100,
            expression: 127,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct ChipChannel {
    /// The MIDI channel and key of the note that sounds on it.
    owner: Option<(u8, u8)>,
    /// When the note started or ended: the smallest is the oldest.
    order: u64,
    voice: Voice,
    velocity: u8,
    frequency: (u16, u8),
}

struct Player {
    chip: Opl2,
    arrangement: Arrangement,
    channels: [ChannelState; 16],
    chip_channels: Vec<ChipChannel>,
    rhythm: bool,
    rhythm_keys: u8,
    order: u64,
}

impl Player {
    fn new(bank: &Bank, arrangement: Arrangement) -> Self {
        let mut chip = Opl2::new();
        chip.write(0x01, 0x20);
        let rhythm = bank.uses_rhythm();
        if rhythm {
            chip.write(0xBD, 0x20);
        }
        Self {
            chip,
            arrangement,
            channels: [ChannelState::default(); 16],
            chip_channels: vec![ChipChannel::default(); if rhythm { 6 } else { 9 }],
            rhythm,
            rhythm_keys: 0,
            order: 0,
        }
    }

    fn next_order(&mut self) -> u64 {
        self.order += 1;
        self.order
    }

    fn apply(&mut self, bank: &Bank, kind: Kind) {
        match kind {
            Kind::NoteOn {
                channel,
                key,
                velocity,
            } => match self.arrangement.role(channel) {
                Some(Role::Melodic) => {
                    let program = usize::from(self.channels[usize::from(channel)].program);
                    if let Some(instrument) = bank.melodic.get(program) {
                        self.note_on(channel, key, velocity, instrument);
                    }
                }
                Some(Role::Drums) => {
                    if let Some(instrument) = bank.drums.get(&key) {
                        self.note_on(channel, key, velocity, instrument);
                    }
                }
                None => {}
            },
            Kind::NoteOff { channel, key } => self.note_off(|owner| owner == (channel, key)),
            Kind::Program { channel, program } => {
                self.channels[usize::from(channel)].program = program;
            }
            Kind::Controller {
                channel,
                number,
                value,
            } => {
                let state = &mut self.channels[usize::from(channel)];
                match number {
                    7 => state.volume = value,
                    11 => state.expression = value,
                    121 => {
                        *state = ChannelState {
                            program: state.program,
                            ..ChannelState::default()
                        }
                    }
                    120 | 123 => self.note_off(|(owner, _)| owner == channel),
                    _ => return,
                }
                self.update_levels(channel);
            }
            Kind::Tempo(_) => {}
        }
    }

    fn channel_attenuation(&self, channel: u8, velocity: u8) -> u8 {
        let state = self.channels[usize::from(channel)];
        attenuation(&[velocity, state.volume, state.expression])
    }

    fn note_on(&mut self, channel: u8, key: u8, velocity: u8, instrument: &Instrument) {
        let note = instrument.fixed_note.unwrap_or(key);
        let attenuation = self.channel_attenuation(channel, velocity);
        if let (Some(drum), true) = (instrument.drum, self.rhythm) {
            self.drum_on(drum, note, attenuation, instrument.voices[0]);
            return;
        }
        for &voice in &instrument.voices {
            let index = self.free_channel();
            let note = if instrument.fixed_note.is_some() {
                f64::from(note)
            } else {
                f64::from(note) + f64::from(voice.note_offset)
            } + f64::from(voice.detune) / 32.0;
            let frequency = frequency(note);
            let order = self.next_order();
            self.chip_channels[index] = ChipChannel {
                owner: Some((channel, key)),
                order,
                voice,
                velocity,
                frequency,
            };
            #[allow(clippy::cast_possible_truncation)]
            let chip_channel = index as u8;
            self.load(chip_channel, voice, attenuation);
            self.key(chip_channel, frequency, true);
        }
    }

    /// The chip channel that is free for the longest time, or else the oldest note.
    fn free_channel(&mut self) -> usize {
        let free = self
            .chip_channels
            .iter()
            .enumerate()
            .filter(|(_, state)| state.owner.is_none())
            .min_by_key(|(_, state)| state.order)
            .map(|(index, _)| index);
        if let Some(index) = free {
            return index;
        }
        let oldest = self
            .chip_channels
            .iter()
            .enumerate()
            .min_by_key(|(_, state)| state.order)
            .map_or(0, |(index, _)| index);
        let frequency = self.chip_channels[oldest].frequency;
        #[allow(clippy::cast_possible_truncation)]
        self.key(oldest as u8, frequency, false);
        oldest
    }

    fn load(&mut self, channel: u8, voice: Voice, attenuation: u8) {
        let offset = MODULATOR_OFFSET[usize::from(channel)];
        let modulator_attenuation = if voice.additive() { attenuation } else { 0 };
        voice
            .modulator
            .write(&mut self.chip, offset, modulator_attenuation);
        voice.carrier.write(&mut self.chip, offset + 3, attenuation);
        self.chip.write(0xC0 + channel, voice.feedback_connection);
    }

    fn key(&mut self, channel: u8, (number, block): (u16, u8), on: bool) {
        #[allow(clippy::cast_possible_truncation)]
        self.chip.write(0xA0 + channel, number as u8);
        #[allow(clippy::cast_possible_truncation)]
        let high = (number >> 8) as u8 & 3;
        self.chip
            .write(0xB0 + channel, u8::from(on) << 5 | block << 2 | high);
    }

    fn drum_on(&mut self, drum: Drum, note: u8, attenuation: u8, voice: Voice) {
        let channel = drum.channel();
        if drum == Drum::Bass {
            self.load(channel, voice, attenuation);
        } else {
            voice
                .modulator
                .write(&mut self.chip, drum.offset(), attenuation);
        }
        self.key(channel, frequency(f64::from(note)), false);
        self.rhythm_keys &= !drum.bit();
        self.chip.write(0xBD, 0x20 | self.rhythm_keys);
        self.rhythm_keys |= drum.bit();
        self.chip.write(0xBD, 0x20 | self.rhythm_keys);
    }

    fn note_off(&mut self, ends: impl Fn((u8, u8)) -> bool) {
        for index in 0..self.chip_channels.len() {
            let state = self.chip_channels[index];
            if state.owner.is_some_and(&ends) {
                let order = self.next_order();
                self.chip_channels[index].owner = None;
                self.chip_channels[index].order = order;
                #[allow(clippy::cast_possible_truncation)]
                self.key(index as u8, state.frequency, false);
            }
        }
    }

    fn update_levels(&mut self, channel: u8) {
        for index in 0..self.chip_channels.len() {
            let state = self.chip_channels[index];
            if state.owner.is_some_and(|(owner, _)| owner == channel) {
                let attenuation = self.channel_attenuation(channel, state.velocity);
                let offset = MODULATOR_OFFSET[index];
                if state.voice.additive() {
                    self.chip.write(
                        0x40 + offset,
                        lowered(state.voice.modulator.level, attenuation),
                    );
                }
                self.chip.write(
                    0x43 + offset,
                    lowered(state.voice.carrier.level, attenuation),
                );
            }
        }
    }
}

/// The samples of a MIDI file at `rate` samples a second, through the OPL2 chip with
/// `bank`, for the channels of `arrangement`.
///
/// # Errors
/// Returns an error when the data is not a MIDI file with ticks per quarter note.
pub fn render(
    bytes: &[u8],
    rate: u32,
    bank: &Bank,
    arrangement: Arrangement,
) -> Result<Pcm, Error> {
    let events = midi::timed(bytes)?;
    let mut player = Player::new(bank, arrangement);
    let chip_rate = f64::from(opl::RATE);
    let mut chip_samples: Vec<i32> = Vec::new();
    for event in &events {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let due = (event.time * chip_rate).round() as usize;
        while chip_samples.len() < due {
            chip_samples.push(player.chip.sample());
        }
        player.apply(bank, event.kind);
    }
    player.note_off(|_| true);
    player.rhythm_keys = 0;
    player
        .chip
        .write(0xBD, if player.rhythm { 0x20 } else { 0 });
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let tail = (TAIL_SECONDS * chip_rate) as usize;
    let quiet_run = opl::RATE as usize / 20;
    let mut quiet = 0;
    for _ in 0..tail {
        let sample = player.chip.sample();
        chip_samples.push(sample);
        quiet = if sample == 0 { quiet + 1 } else { 0 };
        if quiet >= quiet_run {
            break;
        }
    }
    Ok(Pcm {
        rate,
        samples: resample(&chip_samples, rate),
    })
}

/// Linear interpolation from the chip rate to `rate`, scaled to [`Pcm`] samples.
fn resample(chip_samples: &[i32], rate: u32) -> Vec<f32> {
    let step = f64::from(opl::RATE) / f64::from(rate);
    #[allow(clippy::cast_precision_loss)]
    let count = (chip_samples.len() as f64 / step).floor();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = count as usize;
    (0..count)
        .map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let place = index as f64 * step;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let first = place as usize;
            #[allow(clippy::cast_possible_truncation)]
            let part = (place - place.floor()) as f32;
            #[allow(clippy::cast_precision_loss)]
            let value = |at: usize| chip_samples.get(at).copied().unwrap_or(0) as f32;
            let sample = value(first) * (1.0 - part) + value(first + 1) * part;
            (sample * OUTPUT_SCALE).clamp(-1.0, 1.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_freedoom_bank_has_all_programs_and_drum_keys() {
        let bank = Bank::freedoom();
        assert_eq!(bank.melodic.len(), 128);
        assert_eq!(
            bank.drums.keys().copied().collect::<Vec<_>>(),
            (35..=81).collect::<Vec<_>>()
        );
        assert!(!bank.uses_rhythm());
    }

    #[test]
    fn a_note_frequency_fits_ten_bits() {
        assert_eq!(frequency(69.0), (580, 4));
        let (number, block) = frequency(127.0);
        assert!(number < 1024 && block <= 7);
    }

    #[test]
    fn the_general_midi_curve_lowers_by_steps_of_three_quarter_decibels() {
        assert_eq!(attenuation(&[127, 127]), 0);
        // 64/127: 40 log10 gives about 11.9 dB.
        assert_eq!(attenuation(&[64]), 16);
        assert_eq!(attenuation(&[0]), 63);
    }

    /// A format 0 file, 480 ticks a quarter note at 0.5 s: one note of 1 s on `channel`.
    fn one_note(channel: u8, key: u8) -> Vec<u8> {
        let track: Vec<u8> = vec![
            0x00,
            0xC0 | channel,
            0, // program 0
            0x00,
            0x90 | channel,
            key,
            100,
            0x87,
            0x40,
            0x80 | channel,
            key,
            0, // 960 ticks later
            0x00,
            0xFF,
            0x2F,
            0x00,
        ];
        let mut bytes = b"MThd".to_vec();
        bytes.extend(6_u32.to_be_bytes());
        bytes.extend([0, 0, 0, 1, 0x01, 0xE0]);
        bytes.extend(b"MTrk");
        bytes.extend(u32::try_from(track.len()).unwrap().to_be_bytes());
        bytes.extend(track);
        bytes
    }

    fn peak(pcm: &Pcm) -> f32 {
        pcm.samples
            .iter()
            .fold(0.0, |peak, sample| peak.max(sample.abs()))
    }

    #[test]
    fn only_the_channels_of_the_arrangement_sound() {
        let bank = Bank::freedoom();
        let base = one_note(12, 60);
        let extended = one_note(0, 60);
        let render = |bytes: &[u8], arrangement| render(bytes, 11_025, &bank, arrangement).unwrap();
        assert!(peak(&render(&base, Arrangement::Base)) > 0.05);
        assert_eq!(peak(&render(&base, Arrangement::Extended)), 0.0);
        assert!(peak(&render(&extended, Arrangement::Extended)) > 0.05);
        assert_eq!(peak(&render(&extended, Arrangement::Base)), 0.0);
        let drums = render(&one_note(15, 38), Arrangement::Base);
        assert!(peak(&drums) > 0.05, "the snare on channel 16");
    }

    #[test]
    fn a_note_lasts_its_time_and_then_its_release() {
        let bank = Bank::freedoom();
        let pcm = render(&one_note(12, 60), 11_025, &bank, Arrangement::Base).unwrap();
        #[allow(clippy::cast_precision_loss)]
        let seconds = pcm.samples.len() as f64 / 11_025.0;
        assert!((1.0..1.0 + TAIL_SECONDS).contains(&seconds), "{seconds} s");
        assert!(pcm.samples[5_000].abs() > 0.0 || pcm.samples[5_001].abs() > 0.0);
    }

    #[test]
    fn an_adlib_bank_reads_its_names_and_drum_map() {
        let mut bank = vec![1, 0];
        bank.extend(BNK_SIGNATURE);
        bank.extend(2_u16.to_le_bytes()); // used
        bank.extend(2_u16.to_le_bytes()); // count
        bank.extend(28_u32.to_le_bytes()); // names
        bank.extend(52_u32.to_le_bytes()); // data
        bank.extend([0; 8]);
        bank.extend([0, 0, 1]);
        bank.extend(*b"001\0\0\0\0\0\0");
        bank.extend([1, 0, 1]);
        bank.extend(*b"00038\0\0\0\0");
        let mut piano = vec![0, 0];
        piano.extend([1, 1, 3, 15, 5, 0, 1, 1, 15, 0, 0, 0, 1]);
        piano.extend([0, 1, 0, 13, 4, 0, 2, 3, 0, 0, 0, 1, 1]);
        piano.extend([0, 0]);
        let mut snare = vec![1, 7];
        snare.extend([0, 0, 0, 15, 0, 0, 5, 5, 0, 0, 0, 0, 0]);
        snare.extend([0; 13]);
        snare.extend([0, 0]);
        bank.extend(piano);
        bank.extend(snare);
        let parsed = Bank::from_adlib(&bank, &[38, 1, 60, 0]).unwrap();
        let piano = parsed.melodic[0].voices[0];
        assert_eq!(piano.modulator.character, 0x01);
        assert_eq!(piano.modulator.level, 0x4F);
        assert_eq!(piano.carrier.attack_decay, 0xD2);
        assert_eq!(piano.feedback_connection, 0x06, "feedback 3, FM");
        let snare = &parsed.drums[&38];
        assert_eq!(
            (snare.drum, snare.fixed_note),
            (Some(Drum::Snare), Some(60))
        );
        assert!(parsed.uses_rhythm());
        let pcm = render(&one_note(15, 38), 11_025, &parsed, Arrangement::Base).unwrap();
        assert!(peak(&pcm) > 0.05, "the snare of the rhythm mode");
    }
}
