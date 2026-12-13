//! MIDI files on the OPL2 chip ([`crate::opl`]), as an FM driver of Windows plays them.
//!
//! A [`Bank`] gives the register values of each General MIDI program and drum key. Three
//! formats load:
//! - The DMX `GENMIDI` format. [`Bank::freedoom`] is the bank of the Freedoom project
//!   (BSD license, see `banks/README.md`): 2-operator voices, one or two for each note,
//!   and the drums as melodic voices with a fixed note.
//! - The Ad Lib `BNK` format with a drum map: the resources 256 and 257 of the Windows 3.1
//!   driver `MSADLIB.DRV` ([`Bank::from_adlib`]). Its drums use the rhythm mode of the
//!   chip, so 6 channels stay for the melodic notes.
//! - The patches and drum map of the Windows 95 driver `SB16.VXD`
//!   ([`Bank::from_sb16_vxd`]).
//!
//! A [`Driver`] gives the rules of the Windows driver: how a note gets a chip channel, and
//! how the velocity (and the channel volume) lower the level of the carrier (and of the
//! modulator of an additive voice). Pan and modulation have no effect: the chip has one
//! output.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use crate::midi::{self, Arrangement, Kind, Role};
use crate::opl::{self, Opl2};
use crate::track::{Source, Track};
use crate::{Error, Pcm};

/// The Freedoom bank in the DMX format.
pub const FREEDOOM_GENMIDI: &[u8] = include_bytes!("../banks/freedoom-genmidi.op2");

/// The license of the Freedoom bank. Programs that contain the bank must show it.
#[must_use]
pub fn freedoom_license() -> &'static str {
    include_str!("../banks/FREEDOOM-COPYING.txt").trim_start_matches('\u{feff}')
}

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
/// The scale of the two chips of [`Driver::Sb16`], for a loudness near that of one chip: the
/// theme does not clip, and the other drivers play it about as loud.
const TWO_CHIP_SCALE: f32 = OUTPUT_SCALE * 0.6;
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
    fn write(self, chip: &mut Opl2, offset: u8, gain: Gain) {
        chip.write(0x20 + offset, self.character);
        chip.write(0x40 + offset, gain.apply(self.level));
        chip.write(0x60 + offset, self.attack_decay);
        chip.write(0x80 + offset, self.sustain_release);
        chip.write(0xE0 + offset, self.waveform);
    }
}

/// How the velocity and the channel controllers change the level of an operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gain {
    /// Steps of 0.75 dB added to the attenuation.
    Steps(u8),
    /// The rule of `MSADLIB.DRV` (`seg1:0x13B`) for a velocity of [`adlib_velocity`]: the
    /// loudness 63 - level times velocity / 127, rounded.
    AdLib(u8),
}

impl Gain {
    /// `level` (register 0x40) with the gain.
    fn apply(self, level: u8) -> u8 {
        let scale = level & 0xC0;
        let attenuation = level & 0x3F;
        match self {
            Self::Steps(steps) => scale | attenuation.saturating_add(steps).min(0x3F),
            Self::AdLib(velocity) => {
                let loudness = u16::from(0x3F - attenuation) * u16::from(velocity.min(127));
                let loudness = (loudness * 2 + 127) / 254;
                #[allow(clippy::cast_possible_truncation)]
                let loudness = loudness as u8;
                scale | (0x3F - loudness.min(0x3F))
            }
        }
    }
}

/// The velocity that `MSADLIB.DRV` gives a MIDI velocity (its table at data offset
/// 0x9E): 0 for 0 and 1, else 64 + velocity / 2. So the softest notes are about half as
/// loud as the loudest.
#[must_use]
pub fn adlib_velocity(velocity: u8) -> u8 {
    if velocity < 2 {
        0
    } else {
        64 + velocity.min(127) / 2
    }
}

/// The rules of the Windows driver that plays the bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Driver {
    /// `MSADLIB.DRV`, the Ad Lib driver of Windows 3.1 (its code read, and checked with
    /// test notes in Windows 3.11): [`adlib_velocity`] and its level rule, no volume or
    /// expression controllers, the transpose table of the bank
    /// ([`Bank::with_adlib_transpose`]), the lowest free channel (else the channel of the
    /// note that started first), and a program change ends the notes of its channel.
    AdLib,
    /// `SB16.VXD`, the FM synthesizer of the Windows 95 Sound Blaster 16 driver (its code
    /// read): the level steps of the bank ([`Bank::from_sb16_vxd`]) for the velocity and
    /// the volume (controller 7, for the next notes only), the octave of the patch, the
    /// F-numbers of the driver, and its voice choice on the 18 channels of an OPL3. No
    /// expression controller, and a program change does not end notes.
    Sb16,
    /// The General MIDI level curve (40 log10) of velocity, volume and expression, and the
    /// voice that is free for the longest time. For drivers whose code was not read.
    Generic,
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
    /// The number of the record in the bank. Drum keys can share a record.
    patch: u16,
    voices: Vec<Voice>,
    fixed_note: Option<u8>,
    drum: Option<Drum>,
}

/// The instruments of the 128 General MIDI programs and of the drum keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bank {
    melodic: Vec<Instrument>,
    drums: BTreeMap<u8, Instrument>,
    /// Semitones added to the keys of each program by [`Driver::AdLib`].
    transpose: [i8; 128],
    /// Steps of 0.75 dB for a velocity or volume / 4, for [`Driver::Sb16`].
    sb16_steps: [u8; 32],
}

/// A 21 log10 curve that is at most 2 steps from the table of `SB16.VXD`, for banks
/// without that table.
fn default_sb16_steps() -> [u8; 32] {
    std::array::from_fn(|index| {
        let value = f64::from(u8::try_from(index).unwrap_or(0)) * 4.0 + 2.0;
        let steps = (-21.0 * (value / 120.0).log10() / 0.75).round();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = steps.clamp(0.0, 40.0) as u8;
        steps
    })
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
            .zip(0..)
            .map(|(record, patch)| genmidi_instrument(patch, record))
            .collect();
        let (melodic, drums) = instruments.split_at(128);
        Ok(Self {
            melodic: melodic.to_vec(),
            drums: (FIRST_DRUM_KEY..).zip(drums.iter().cloned()).collect(),
            transpose: [0; 128],
            sb16_steps: default_sb16_steps(),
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
            bank.get(start..start + BNK_RECORD)
                .map(|record| bnk_instrument(u16::try_from(index).unwrap_or(u16::MAX), record))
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
            patch: u16::MAX,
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
            transpose: [0; 128],
            sb16_steps: default_sb16_steps(),
        })
    }

    /// Reads the bank of the Windows 95 Sound Blaster 16 driver `SB16.VXD` (Creative,
    /// version 4.0, "Internal OPL2/OPL3 FM Synthesis"). The driver holds:
    /// - patch records of 28 bytes: four operators of 5 bytes (registers 0x20, 0x40,
    ///   0x60, 0x80 and 0xE0), then `A0[2]`, `B0[2]`, `C0[2]`, the operator mode (2: one
    ///   voice of two operators) and a pad byte. Records 0 to 127 are the programs; drum
    ///   patches follow from record 128.
    /// - the operator offsets of the 18 OPL3 channels, as 16-bit values, then the drum
    ///   map: for keys 35 to 87, the drum patch (from record 128) and the note to play.
    /// - after the drum map, the F-numbers of the 12 notes and the 32 level steps
    ///   of [`Driver::Sb16`].
    ///
    /// The block of `B0[0]` moves the note by octaves from block 4: the driver plays the
    /// drum patches 42 to 52 (keys 77 to 87) 4 octaves down.
    ///
    /// # Errors
    /// Returns an error when the data has no such bank.
    pub fn from_sb16_vxd(bytes: &[u8]) -> Result<Self, Error> {
        let start = sb16_records_start(bytes).ok_or(Error::NotThisKind("SB16.VXD bank"))?;
        let record = |index: usize| {
            let at = start + index * SB16_RECORD;
            bytes
                .get(at..at + SB16_RECORD)
                .filter(|record| sb16_record_shape(record))
                .map(|record| sb16_instrument(u16::try_from(index).unwrap_or(u16::MAX), record))
        };
        let melodic = (0..128)
            .map(|index| record(index).ok_or(Error::Truncated("SB16.VXD bank")))
            .collect::<Result<Vec<_>, _>>()?;
        let map_start = bytes
            .windows(SB16_SECOND_BANK_OFFSETS.len())
            .position(|window| window == SB16_SECOND_BANK_OFFSETS)
            .ok_or(Error::NotThisKind("SB16.VXD drum map"))?
            + SB16_SECOND_BANK_OFFSETS.len();
        let map = bytes
            .get(map_start..map_start + 2 * SB16_DRUM_KEYS)
            .ok_or(Error::Truncated("SB16.VXD drum map"))?;
        let mut drums = BTreeMap::new();
        for (key, &[patch, note]) in (FIRST_DRUM_KEY..).zip(map.as_chunks::<2>().0) {
            if let Some(mut instrument) = record(128 + usize::from(patch)) {
                let shift = instrument.voices[0].note_offset;
                instrument.fixed_note = Some(u8::try_from(i16::from(note) + shift).unwrap_or(0));
                drums.insert(key, instrument);
            }
        }
        Ok(Self {
            melodic,
            drums,
            transpose: [0; 128],
            sb16_steps: sb16_steps(&bytes[map_start + map.len()..])
                .ok_or(Error::NotThisKind("SB16.VXD level steps"))?,
        })
    }

    /// The bank with the transpose table of the Windows 3.1 driver `MSADLIB.DRV` (the whole
    /// file): 128 signed semitones, one for each program, just after the velocity table of
    /// [`adlib_velocity`] in the data segment of the driver (offsets 0x9E and 0x11E).
    ///
    /// # Errors
    /// Returns an error when the file has no velocity table.
    pub fn with_adlib_transpose(mut self, driver: &[u8]) -> Result<Self, Error> {
        let velocities: Vec<u8> = (0..=127).map(adlib_velocity).collect();
        let start = driver
            .windows(velocities.len())
            .position(|window| window == velocities)
            .ok_or(Error::NotThisKind("MSADLIB.DRV velocity table"))?;
        let table = driver
            .get(start + 128..start + 256)
            .ok_or(Error::Truncated("MSADLIB.DRV transpose table"))?;
        for (place, &value) in self.transpose.iter_mut().zip(table) {
            *place = value.cast_signed();
        }
        Ok(self)
    }

    fn uses_rhythm(&self) -> bool {
        self.drums
            .values()
            .chain(&self.melodic)
            .any(|instrument| instrument.drum.is_some())
    }
}

/// The first 32 bytes, in the next 256, that fall from 32 or more to 0: the level steps of
/// `SB16.VXD` for a velocity or volume / 4 (`0x106A5B` and the controller 7 code, as
/// loaded with the objects at 0x100000 times their number).
fn sb16_steps(bytes: &[u8]) -> Option<[u8; 32]> {
    bytes
        .get(..bytes.len().min(256))?
        .windows(32)
        .find(|window| {
            window[0] >= 32 && window[31] == 0 && window.windows(2).all(|pair| pair[0] >= pair[1])
        })
        .and_then(|window| window.try_into().ok())
}

const SB16_RECORD: usize = 28;
/// The drum keys 35 to 87 of the drum map of `SB16.VXD`.
const SB16_DRUM_KEYS: usize = 53;
/// The modulator and carrier offsets of OPL3 channels 9 to 17 (register bank 0x100), as
/// 16-bit values: the end of the channel table of `SB16.VXD`, just before its drum map.
const SB16_SECOND_BANK_OFFSETS: [u8; 36] = [
    0x00, 0x01, 0x03, 0x01, 0x01, 0x01, 0x04, 0x01, 0x02, 0x01, 0x05, 0x01, 0x08, 0x01, 0x0B, 0x01,
    0x09, 0x01, 0x0C, 0x01, 0x0A, 0x01, 0x0D, 0x01, 0x10, 0x01, 0x13, 0x01, 0x11, 0x01, 0x14, 0x01,
    0x12, 0x01, 0x15, 0x01,
];

/// Whether 28 bytes have the shape of a patch record of two operators: `C0[1]` is 0, the
/// operator mode is 2, and the pad byte is 0.
fn sb16_record_shape(record: &[u8]) -> bool {
    record[25] == 0 && record[26] == 2 && record[27] == 0
}

/// The start of the first run of 128 patch records.
fn sb16_records_start(bytes: &[u8]) -> Option<usize> {
    let span = 128 * SB16_RECORD;
    (0..bytes.len().checked_sub(span)?).find(|&start| {
        bytes[start..start + span]
            .as_chunks::<SB16_RECORD>()
            .0
            .iter()
            .all(|record| sb16_record_shape(record))
    })
}

fn sb16_instrument(patch: u16, record: &[u8]) -> Instrument {
    let operator = |bytes: &[u8]| OperatorRegisters {
        character: bytes[0],
        level: bytes[1],
        attack_decay: bytes[2],
        sustain_release: bytes[3],
        waveform: bytes[4],
    };
    Instrument {
        patch,
        voices: vec![Voice {
            modulator: operator(&record[0..5]),
            carrier: operator(&record[5..10]),
            // The high bits select the OPL3 outputs; an OPL2 has one output.
            feedback_connection: record[24] & 0x0F,
            note_offset: (i16::from(record[22] >> 2 & 7) - 4) * 12,
            detune: 0,
        }],
        fixed_note: None,
        drum: None,
    }
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    let value = u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn genmidi_instrument(patch: u16, record: &[u8]) -> Instrument {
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
        patch,
        voices,
        fixed_note: (flags & 1 != 0).then_some(record[3]),
        drum: None,
    }
}

/// An Ad Lib instrument record: mode, voice, two operators of 13 values (key scale level,
/// multiple, feedback, attack, sustain level, sustain, decay, release, total level,
/// tremolo, vibrato, key scale rate, FM connection) and two waveforms.
fn bnk_instrument(patch: u16, record: &[u8]) -> Instrument {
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
        patch,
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
    /// The steps that [`Driver::Sb16`] adds for the volume.
    sb16_volume: u8,
}

impl Default for ChannelState {
    fn default() -> Self {
        Self {
            program: 0,
            volume: 100,
            expression: 127,
            sb16_volume: 4,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct ChipChannel {
    /// The MIDI channel and key of the note that sounds on it.
    owner: Option<(u8, u8)>,
    /// When the note started or ended: the smallest is the oldest.
    order: u64,
    /// When the last note started.
    started: u64,
    /// The count of note-ons at the last note-on or note-off; 0 if never used
    /// ([`Driver::Sb16`]).
    stamp: u64,
    /// The bank record of the last note.
    patch: u16,
    voice: Voice,
    velocity: u8,
    frequency: (u16, u8),
}

struct Player {
    chip: Opl2,
    /// The second register bank of the OPL3 of [`Driver::Sb16`], in its mode of two
    /// operators: as a second OPL2 (no patch of the driver uses the waveforms 4 to 7).
    second: Option<Opl2>,
    arrangement: Arrangement,
    driver: Driver,
    channels: [ChannelState; 16],
    chip_channels: Vec<ChipChannel>,
    rhythm: bool,
    rhythm_keys: u8,
    order: u64,
    /// The count of note-ons, from 1.
    note_ons: u64,
    sb16_steps: [u8; 32],
}

impl Player {
    fn new(bank: &Bank, arrangement: Arrangement, driver: Driver) -> Self {
        let new_chip = || {
            let mut chip = Opl2::new();
            chip.write(0x01, 0x20);
            chip
        };
        let mut chip = new_chip();
        // `SB16.VXD` always takes an OPL3 and its 18 channels (`0x10645F`).
        let second = (driver == Driver::Sb16).then(new_chip);
        let rhythm = bank.uses_rhythm();
        if rhythm {
            chip.write(0xBD, 0x20);
        }
        let count = match (rhythm, &second) {
            (true, _) => 6,
            (false, Some(_)) => 18,
            (false, None) => 9,
        };
        Self {
            chip,
            second,
            arrangement,
            driver,
            channels: [ChannelState::default(); 16],
            chip_channels: vec![ChipChannel::default(); count],
            rhythm,
            rhythm_keys: 0,
            order: 0,
            note_ons: 1,
            sb16_steps: bank.sb16_steps,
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
                        let note = match self.driver {
                            Driver::AdLib => adlib_note(key, bank.transpose[program]),
                            Driver::Sb16 | Driver::Generic => key,
                        };
                        self.note_on(channel, key, note, velocity, instrument);
                    }
                }
                Some(Role::Drums) => {
                    if let Some(instrument) = bank.drums.get(&key) {
                        let owner_key = self.drum_owner_key(bank, key);
                        self.note_on(channel, owner_key, key, velocity, instrument);
                    }
                }
                None => {}
            },
            Kind::NoteOff { channel, key } => {
                if self.driver == Driver::Sb16 {
                    let key = match self.arrangement.role(channel) {
                        Some(Role::Drums) => self.drum_owner_key(bank, key),
                        _ => key,
                    };
                    self.note_off_first((channel, key));
                } else {
                    self.note_off(|owner| owner == (channel, key));
                }
            }
            Kind::Program { channel, program } => {
                if self.driver == Driver::AdLib
                    && self.arrangement.role(channel) == Some(Role::Melodic)
                {
                    self.note_off(|(owner, _)| owner == channel);
                }
                self.channels[usize::from(channel)].program = program;
            }
            Kind::Controller {
                channel,
                number,
                value,
            } => match self.driver {
                Driver::AdLib => {
                    if number >= 123 {
                        self.note_off(|_| true);
                    }
                }
                Driver::Sb16 => match number {
                    7 => {
                        self.channels[usize::from(channel)].sb16_volume =
                            self.sb16_steps[usize::from(value.min(127) >> 2)];
                    }
                    120 | 123..=127 => self.note_off(|(owner, _)| owner == channel),
                    _ => {}
                },
                Driver::Generic => {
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
            },
            Kind::Tempo(_) => {}
        }
    }

    /// The key that a drum note of [`Driver::Sb16`] keeps: the note of the drum map (the
    /// driver ends a note by its played note, `0x1074E0`).
    fn drum_owner_key(&self, bank: &Bank, key: u8) -> u8 {
        match (self.driver, bank.drums.get(&key)) {
            (Driver::Sb16, Some(instrument)) => instrument.fixed_note.unwrap_or(key),
            _ => key,
        }
    }

    fn gain(&self, channel: u8, velocity: u8) -> Gain {
        match self.driver {
            Driver::AdLib => Gain::AdLib(adlib_velocity(velocity)),
            Driver::Sb16 => Gain::Steps(
                self.sb16_steps[usize::from(velocity.min(127) >> 2)]
                    + self.channels[usize::from(channel)].sb16_volume,
            ),
            Driver::Generic => {
                let state = self.channels[usize::from(channel)];
                Gain::Steps(attenuation(&[velocity, state.volume, state.expression]))
            }
        }
    }

    /// Plays `key` of `channel` as `note` (both are the same but for the transpose of
    /// [`Driver::AdLib`]).
    fn note_on(&mut self, channel: u8, key: u8, note: u8, velocity: u8, instrument: &Instrument) {
        let note = instrument.fixed_note.unwrap_or(note);
        let gain = self.gain(channel, velocity);
        if let (Some(drum), true) = (instrument.drum, self.rhythm) {
            self.drum_on(drum, note, gain, instrument.voices[0]);
            return;
        }
        for &voice in &instrument.voices {
            let index = self.free_channel((channel, key), instrument.patch);
            let semitones = if instrument.fixed_note.is_some() {
                i16::from(note)
            } else {
                i16::from(note) + voice.note_offset
            };
            let frequency = if self.driver == Driver::Sb16 {
                sb16_frequency(
                    u8::try_from(semitones.clamp(0, 127)).unwrap_or(0),
                    voice.detune,
                )
            } else {
                frequency(f64::from(semitones) + f64::from(voice.detune) / 32.0)
            };
            let order = self.next_order();
            let stamp = self.note_ons;
            self.note_ons += 1;
            self.chip_channels[index] = ChipChannel {
                owner: Some((channel, key)),
                order,
                started: order,
                stamp,
                patch: instrument.patch,
                voice,
                velocity,
                frequency,
            };
            #[allow(clippy::cast_possible_truncation)]
            let chip_channel = index as u8;
            self.load(chip_channel, voice, gain);
            self.key(chip_channel, frequency, true);
        }
    }

    /// The chip channel for a new note of `owner`, after the key-off of the note that it
    /// had:
    /// - [`Driver::AdLib`] (`seg1:0x931`, `seg1:0x9C4`): the channel that plays the same
    ///   key of the same MIDI channel, else the free channel with the lowest number, else
    ///   the channel of the note that started first;
    /// - [`Driver::Sb16`] (`0x106D16`): the free channel with the oldest stamp (one never
    ///   used first), else the channel with the same patch and the oldest stamp, else the
    ///   channel with the oldest stamp;
    /// - [`Driver::Generic`]: the channel that is free for the longest time, else the
    ///   oldest note.
    fn free_channel(&mut self, owner: (u8, u8), patch: u16) -> usize {
        let channels = self.chip_channels.iter().enumerate();
        let chosen = match self.driver {
            Driver::AdLib => {
                let same = channels
                    .clone()
                    .find(|(_, state)| state.owner == Some(owner));
                let free = channels.clone().find(|(_, state)| state.owner.is_none());
                same.or(free)
                    .or_else(|| channels.min_by_key(|(_, state)| state.started))
                    .map_or(0, |(index, _)| index)
            }
            Driver::Sb16 => channels
                .clone()
                .filter(|(_, state)| state.owner.is_none())
                .min_by_key(|(_, state)| state.stamp)
                .or_else(|| {
                    channels
                        .clone()
                        .filter(|(_, state)| state.patch == patch)
                        .min_by_key(|(_, state)| state.stamp)
                })
                .or_else(|| channels.min_by_key(|(_, state)| state.stamp))
                .map_or(0, |(index, _)| index),
            Driver::Generic => channels
                .clone()
                .filter(|(_, state)| state.owner.is_none())
                .min_by_key(|(_, state)| state.order)
                .or_else(|| channels.min_by_key(|(_, state)| state.order))
                .map_or(0, |(index, _)| index),
        };
        let state = self.chip_channels[chosen];
        if state.owner.is_some() {
            #[allow(clippy::cast_possible_truncation)]
            self.key(chosen as u8, state.frequency, false);
        }
        chosen
    }

    /// The chip of a chip channel, and the channel on that chip.
    fn chip_of(&mut self, channel: u8) -> (&mut Opl2, u8) {
        match (channel.checked_sub(9), self.second.as_mut()) {
            (Some(high), Some(second)) => (second, high),
            _ => (&mut self.chip, channel),
        }
    }

    fn load(&mut self, channel: u8, voice: Voice, gain: Gain) {
        let (chip, channel) = self.chip_of(channel);
        let offset = MODULATOR_OFFSET[usize::from(channel)];
        let modulator_gain = if voice.additive() {
            gain
        } else {
            Gain::Steps(0)
        };
        voice.modulator.write(chip, offset, modulator_gain);
        voice.carrier.write(chip, offset + 3, gain);
        chip.write(0xC0 + channel, voice.feedback_connection);
    }

    fn key(&mut self, channel: u8, (number, block): (u16, u8), on: bool) {
        let (chip, channel) = self.chip_of(channel);
        #[allow(clippy::cast_possible_truncation)]
        chip.write(0xA0 + channel, number as u8);
        #[allow(clippy::cast_possible_truncation)]
        let high = (number >> 8) as u8 & 3;
        chip.write(0xB0 + channel, u8::from(on) << 5 | block << 2 | high);
    }

    fn drum_on(&mut self, drum: Drum, note: u8, gain: Gain, voice: Voice) {
        let channel = drum.channel();
        if drum == Drum::Bass {
            self.load(channel, voice, gain);
        } else {
            voice.modulator.write(&mut self.chip, drum.offset(), gain);
        }
        self.key(channel, frequency(f64::from(note)), false);
        self.rhythm_keys &= !drum.bit();
        self.chip.write(0xBD, 0x20 | self.rhythm_keys);
        self.rhythm_keys |= drum.bit();
        self.chip.write(0xBD, 0x20 | self.rhythm_keys);
    }

    fn note_off(&mut self, mut ends: impl FnMut((u8, u8)) -> bool) {
        for index in 0..self.chip_channels.len() {
            let state = self.chip_channels[index];
            if state.owner.is_some_and(&mut ends) {
                let order = self.next_order();
                self.chip_channels[index].owner = None;
                self.chip_channels[index].order = order;
                self.chip_channels[index].stamp = self.note_ons;
                #[allow(clippy::cast_possible_truncation)]
                self.key(index as u8, state.frequency, false);
            }
        }
    }

    /// Ends the note of `owner` on the chip channel with the lowest number, as
    /// [`Driver::Sb16`] does (`0x1074E0`): a second note of the same key sounds on.
    fn note_off_first(&mut self, owner: (u8, u8)) {
        let mut done = false;
        self.note_off(|playing| {
            let first = !done && playing == owner;
            done |= first;
            first
        });
    }

    fn sample(&mut self) -> i32 {
        self.chip.sample() + self.second.as_mut().map_or(0, Opl2::sample)
    }

    fn update_levels(&mut self, channel: u8) {
        for index in 0..self.chip_channels.len() {
            let state = self.chip_channels[index];
            if state.owner.is_some_and(|(owner, _)| owner == channel) {
                let gain = self.gain(channel, state.velocity);
                #[allow(clippy::cast_possible_truncation)]
                let (chip, local) = self.chip_of(index as u8);
                let offset = MODULATOR_OFFSET[usize::from(local)];
                if state.voice.additive() {
                    chip.write(0x40 + offset, gain.apply(state.voice.modulator.level));
                }
                chip.write(0x43 + offset, gain.apply(state.voice.carrier.level));
            }
        }
    }
}

/// The note that `MSADLIB.DRV` plays for a melodic `key`: the transpose of the program
/// when the result is a MIDI key (`seg1:0x6A3`), then the range of its F-number table,
/// keys 12 to 107 (`seg1:0x2B3`, `seg1:0x73`).
fn adlib_note(key: u8, transpose: i8) -> u8 {
    let moved = i16::from(key) + i16::from(transpose);
    let key = u8::try_from(moved)
        .ok()
        .filter(|&moved| moved <= 127)
        .unwrap_or(key);
    key.clamp(12, 107)
}

/// The F-number and block that `SB16.VXD` plays for `note` (`0x1071ED`, `0x10699A`): the
/// F-number of its pitch class times 8 for octave 5, moved by octaves, then halved until
/// it is less than 1024, from block 1. Block 7 is the highest, so the notes from key 115
/// (G8) up fall by octaves. The driver table of C is 2743, and the other notes are at most 1 from
/// 2743 times 2 ^ (semitone / 12): its notes are about 10 cents low.
fn sb16_frequency(note: u8, detune: i16) -> (u16, u8) {
    let class = f64::from(note % 12) + f64::from(detune) / 32.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mut number = (2743.0 * (class / 12.0).exp2()).round() as u32;
    let octave = note / 12;
    number = if octave > 5 {
        number << (octave - 5)
    } else {
        number >> (5 - octave)
    };
    let mut block = 1;
    while number >= 0x400 {
        number >>= 1;
        block += 1;
    }
    #[allow(clippy::cast_possible_truncation)]
    let number = number as u16;
    (number, block.min(7))
}

/// The samples of a MIDI file at `rate` samples a second, through the OPL2 chip (two for
/// [`Driver::Sb16`]) with `bank`, for the channels of `arrangement`, with the rules of
/// `driver`.
///
/// # Errors
/// Returns an error when the data is not a MIDI file with ticks per quarter note.
pub fn render(
    bytes: &[u8],
    rate: u32,
    bank: &Bank,
    arrangement: Arrangement,
    driver: Driver,
) -> Result<Pcm, Error> {
    let source = source(bytes, rate, Arc::new(bank.clone()), arrangement, driver)?;
    Ok(Track::made_while_playing(rate, source).to_pcm())
}

/// The synthesizer of [`render`], which makes the samples while they play.
///
/// # Errors
/// As [`render`].
pub fn source(
    bytes: &[u8],
    rate: u32,
    bank: Arc<Bank>,
    arrangement: Arrangement,
    driver: Driver,
) -> Result<Box<dyn Source>, Error> {
    let events = midi::timed(bytes)?;
    let player = Player::new(&bank, arrangement, driver);
    let scale = if player.second.is_some() {
        TWO_CHIP_SCALE
    } else {
        OUTPUT_SCALE
    };
    Ok(Box::new(FmSource {
        player,
        bank,
        events,
        next: 0,
        phase: Phase::Events,
        chip: VecDeque::new(),
        chip_base: 0,
        chip_made: 0,
        given: 0,
        step: f64::from(opl::RATE) / f64::from(rate),
        scale,
    }))
}

/// Where the chip is in the file.
enum Phase {
    Events,
    /// After the last event: the samples of the tail that are left, and the count of zero
    /// samples in a row.
    Tail {
        left: usize,
        quiet: usize,
    },
    Ended,
}

struct FmSource {
    player: Player,
    bank: Arc<Bank>,
    events: Vec<midi::Timed>,
    next: usize,
    phase: Phase,
    /// The chip samples from `chip_base` on that the output still needs.
    chip: VecDeque<i32>,
    chip_base: usize,
    chip_made: usize,
    /// The count of output samples.
    given: usize,
    /// Chip samples for each output sample.
    step: f64,
    scale: f32,
}

impl FmSource {
    /// The next chip sample, or `None` at the end of the file and its tail.
    fn chip_sample(&mut self) -> Option<i32> {
        loop {
            match &mut self.phase {
                Phase::Events => {
                    let Some(event) = self.events.get(self.next) else {
                        let player = &mut self.player;
                        player.note_off(|_| true);
                        player.rhythm_keys = 0;
                        let rhythm = if player.rhythm { 0x20 } else { 0 };
                        player.chip.write(0xBD, rhythm);
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let left = (TAIL_SECONDS * f64::from(opl::RATE)) as usize;
                        self.phase = Phase::Tail { left, quiet: 0 };
                        continue;
                    };
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let due = (event.time * f64::from(opl::RATE)).round() as usize;
                    if self.chip_made < due {
                        return Some(self.player.sample());
                    }
                    let kind = event.kind;
                    self.player.apply(&self.bank, kind);
                    self.next += 1;
                }
                Phase::Tail { left, quiet } => {
                    if *left == 0 || *quiet >= opl::RATE as usize / 20 {
                        self.phase = Phase::Ended;
                        return None;
                    }
                    let sample = self.player.sample();
                    *left -= 1;
                    *quiet = if sample == 0 { *quiet + 1 } else { 0 };
                    return Some(sample);
                }
                Phase::Ended => return None,
            }
        }
    }

    /// Makes chip samples up to place `index`; gives false when the file ends first.
    fn chip_to(&mut self, index: usize) -> bool {
        while self.chip_made <= index {
            let Some(sample) = self.chip_sample() else {
                return false;
            };
            self.chip.push_back(sample);
            self.chip_made += 1;
        }
        true
    }

    #[allow(clippy::cast_precision_loss)]
    fn chip_value(&self, at: usize) -> f32 {
        at.checked_sub(self.chip_base)
            .and_then(|offset| self.chip.get(offset))
            .copied()
            .unwrap_or(0) as f32
    }
}

impl Source for FmSource {
    /// Linear interpolation from the chip rate to the output rate, times the scale.
    fn render(&mut self, out: &mut Vec<f32>, count: usize) -> bool {
        for _ in 0..count {
            #[allow(clippy::cast_precision_loss)]
            let place = self.given as f64 * self.step;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let first = place as usize;
            // Output sample `given` is there only when the chip gave (given + 1) × step samples.
            #[allow(clippy::cast_precision_loss)]
            let whole = ((self.given + 1) as f64 * self.step).ceil();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let whole = whole as usize;
            self.chip_to((first + 1).max(whole.saturating_sub(1)));
            if matches!(self.phase, Phase::Ended) {
                #[allow(clippy::cast_precision_loss)]
                let total = (self.chip_made as f64 / self.step).floor();
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                if self.given >= total as usize {
                    return false;
                }
            }
            #[allow(clippy::cast_possible_truncation)]
            let part = (place - place.floor()) as f32;
            let sample = self.chip_value(first) * (1.0 - part) + self.chip_value(first + 1) * part;
            out.push((sample * self.scale).clamp(-1.0, 1.0));
            self.given += 1;
            while self.chip_base < first {
                self.chip.pop_front();
                self.chip_base += 1;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_freedoom_license_is_the_bsd_text_without_a_byte_order_mark() {
        let license = freedoom_license();
        assert!(license.starts_with("Copyright"), "{license}");
        assert!(license.contains("Redistributions in binary form must reproduce"));
    }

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
        let render = |bytes: &[u8], arrangement| {
            render(bytes, 11_025, &bank, arrangement, Driver::Generic).unwrap()
        };
        assert!(peak(&render(&base, Arrangement::Base)) > 0.05);
        assert_eq!(peak(&render(&base, Arrangement::Extended)), 0.0);
        assert!(peak(&render(&extended, Arrangement::Extended)) > 0.05);
        assert_eq!(peak(&render(&extended, Arrangement::Base)), 0.0);
        let drums = render(&one_note(15, 38), Arrangement::Base);
        assert!(peak(&drums) > 0.05, "the snare on channel 16");
    }

    #[test]
    fn all_channels_sound_on_windows_95_with_drums_only_on_channel_10() {
        let bank = Bank::freedoom();
        let render =
            |bytes: &[u8]| render(bytes, 11_025, &bank, Arrangement::All, Driver::Generic).unwrap();
        for channel in [0, 12, 15] {
            assert!(
                peak(&render(&one_note(channel, 60))) > 0.05,
                "channel {channel}"
            );
        }
        assert_eq!(Arrangement::All.role(9), Some(Role::Drums));
        assert_eq!(Arrangement::All.role(15), Some(Role::Melodic));
    }

    /// A made-up driver image: other bytes, 130 patch records (the last two are drum
    /// patches; the last is one octave down), the second half of the OPL3 channel table,
    /// the drum map, F-numbers and level steps.
    fn sb16_image() -> Vec<u8> {
        let mut bytes = vec![0x55; 37];
        for index in 0..130_u8 {
            let mut record = [0_u8; SB16_RECORD];
            record[..10].copy_from_slice(&[
                0x01,
                index & 0x3F,
                0xF2,
                0xF4,
                0,
                0x01,
                0,
                0xF2,
                0xF7,
                0,
            ]);
            record[22] = if index == 129 { 0x0C } else { 0x10 };
            record[24] = 0x30 | 0x08;
            record[26] = 2;
            bytes.extend(record);
        }
        bytes.extend([0xAA; 11]);
        bytes.extend(SB16_SECOND_BANK_OFFSETS);
        for key in 35..88_u8 {
            bytes.extend([u8::from(key == 38), key + 10]);
        }
        bytes.extend([0; 6]);
        for number in 0..12_u32 {
            bytes.extend((2743 + number * 220).to_le_bytes());
        }
        bytes.extend((0..32).map(|index| 62 - 2 * index));
        bytes
    }

    #[test]
    fn a_sound_blaster_16_driver_gives_its_programs_and_drum_map() {
        let bank = Bank::from_sb16_vxd(&sb16_image()).unwrap();
        assert_eq!(bank.melodic.len(), 128);
        let voice = bank.melodic[5].voices[0];
        assert_eq!(
            (voice.modulator.level, voice.carrier.sustain_release),
            (5, 0xF7)
        );
        assert_eq!(
            voice.feedback_connection, 0x08,
            "without the OPL3 output bits"
        );
        let snare = &bank.drums[&38];
        assert_eq!(
            snare.voices[0].modulator.level, 1,
            "record 129: level 129 and 0x3F"
        );
        assert_eq!(snare.fixed_note, Some(36), "map note 48, block 3");
        assert_eq!(bank.sb16_steps[..3], [62, 60, 58]);
        assert_eq!(bank.drums[&35].fixed_note, Some(45));
        assert_eq!(bank.drums.len(), 53, "keys 35 to 87");
        assert!(!bank.uses_rhythm());
        assert!(Bank::from_sb16_vxd(&[0; 4000]).is_err());
    }

    #[test]
    fn a_note_lasts_its_time_and_then_its_release() {
        let bank = Bank::freedoom();
        let pcm = render(
            &one_note(12, 60),
            11_025,
            &bank,
            Arrangement::Base,
            Driver::AdLib,
        )
        .unwrap();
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
        let pcm = render(
            &one_note(15, 38),
            11_025,
            &parsed,
            Arrangement::Base,
            Driver::AdLib,
        )
        .unwrap();
        assert!(peak(&pcm) > 0.05, "the snare of the rhythm mode");
    }

    #[test]
    fn the_ad_lib_velocity_and_level_rule_are_those_of_msadlib() {
        assert_eq!(
            [0, 1, 2, 3, 64, 126, 127].map(adlib_velocity),
            [0, 0, 65, 65, 96, 127, 127]
        );
        assert_eq!(Gain::AdLib(127).apply(0x40), 0x40);
        assert_eq!(Gain::AdLib(96).apply(0x80), 0x80 | 15);
        assert_eq!(Gain::AdLib(0).apply(10), 63);
        assert_eq!(Gain::AdLib(127).apply(63), 63);
        assert_eq!(Gain::Steps(10).apply(0xC0 | 0x3C), 0xFF);
    }

    #[test]
    fn the_ad_lib_transpose_comes_after_the_velocity_table_and_keeps_keys_in_range() {
        let mut driver = vec![7; 300];
        driver.extend((0..=127).map(adlib_velocity));
        driver.extend((0..128).map(|program| if program == 1 { 0xF4 } else { 12 }));
        let bank = Bank::freedoom().with_adlib_transpose(&driver).unwrap();
        assert_eq!(bank.transpose[..3], [12, -12, 12]);
        assert!(Bank::freedoom().with_adlib_transpose(&[1, 2, 3]).is_err());
        assert_eq!(adlib_note(60, -12), 48);
        assert_eq!(adlib_note(5, -12), 12);
        assert_eq!(adlib_note(120, 12), 107);
        assert_eq!(adlib_note(4, -24), 12);
    }

    fn notes_of(player: &Player) -> Vec<Option<(u8, u8)>> {
        player
            .chip_channels
            .iter()
            .map(|state| state.owner)
            .collect()
    }

    #[test]
    fn the_ad_lib_driver_takes_the_lowest_free_channel_and_a_program_ends_the_notes() {
        let bank = Bank::freedoom();
        let note = |key| Kind::NoteOn {
            channel: 12,
            key,
            velocity: 100,
        };
        for driver in [Driver::AdLib, Driver::Sb16, Driver::Generic] {
            let mut player = Player::new(&bank, Arrangement::Base, driver);
            player.apply(&bank, note(60));
            player.apply(&bank, note(62));
            player.apply(
                &bank,
                Kind::NoteOff {
                    channel: 12,
                    key: 60,
                },
            );
            player.apply(&bank, note(64));
            let lowest = notes_of(&player)
                .iter()
                .position(|owner| *owner == Some((12, 64)));
            assert_eq!(
                lowest == Some(0),
                driver == Driver::AdLib,
                "{driver:?} {lowest:?}"
            );
            player.apply(
                &bank,
                Kind::Program {
                    channel: 12,
                    program: 3,
                },
            );
            let sounding = notes_of(&player).iter().flatten().count();
            assert_eq!(
                sounding == 0,
                driver == Driver::AdLib,
                "{driver:?} {sounding}"
            );
        }
    }

    #[test]
    fn the_ad_lib_driver_ignores_the_channel_volume() {
        let bank = Bank::freedoom();
        let quiet = |driver| {
            let mut bytes = one_note(12, 60);
            let track = bytes.len() - 16;
            bytes.splice(track..track, [0x00, 0xBC, 7, 10]);
            let length = u32::try_from(bytes.len() - 22).unwrap();
            bytes[18..22].copy_from_slice(&length.to_be_bytes());
            peak(&render(&bytes, 11_025, &bank, Arrangement::Base, driver).unwrap())
        };
        let full = peak(
            &render(
                &one_note(12, 60),
                11_025,
                &bank,
                Arrangement::Base,
                Driver::AdLib,
            )
            .unwrap(),
        );
        assert!((quiet(Driver::AdLib) - full).abs() < 1e-6);
        assert!(quiet(Driver::Generic) < full / 4.0);
    }

    #[test]
    fn the_sound_blaster_16_pitch_and_default_steps_are_those_of_the_driver() {
        assert_eq!(sb16_frequency(60, 0), (685, 3));
        assert_eq!(sb16_frequency(69, 0), (576, 4), "A at about 437 Hz");
        assert_eq!(sb16_frequency(114, 0), (969, 7));
        assert_eq!(sb16_frequency(115, 0), (513, 7), "one octave low");
        assert_eq!(sb16_frequency(12, 0), (171, 1));
        let steps = default_sb16_steps();
        assert_eq!((steps[0], steps[31]), (40, 0));
        assert!(steps.windows(2).all(|pair| pair[0] >= pair[1]));
    }

    #[test]
    fn the_sound_blaster_16_driver_takes_the_oldest_free_voice_then_the_same_patch() {
        let bank = Bank::from_sb16_vxd(&sb16_image()).unwrap();
        let mut player = Player::new(&bank, Arrangement::All, Driver::Sb16);
        assert_eq!(player.chip_channels.len(), 18);
        let on = |player: &mut Player, channel, key| {
            player.apply(
                &bank,
                Kind::NoteOn {
                    channel,
                    key,
                    velocity: 100,
                },
            );
        };
        let off = |player: &mut Player, key| player.apply(&bank, Kind::NoteOff { channel: 0, key });
        let owner = |player: &Player, index: usize| player.chip_channels[index].owner;
        player.apply(
            &bank,
            Kind::Program {
                channel: 3,
                program: 30,
            },
        );
        on(&mut player, 3, 40);
        for key in 41..58 {
            on(&mut player, 0, key);
        }
        off(&mut player, 47);
        off(&mut player, 48);
        on(&mut player, 1, 70);
        assert_eq!(
            owner(&player, 7),
            Some((1, 70)),
            "the same stamp: the lowest"
        );
        off(&mut player, 42);
        on(&mut player, 1, 71);
        assert_eq!(owner(&player, 8), Some((1, 71)), "the oldest stamp");
        on(&mut player, 1, 72);
        assert_eq!(owner(&player, 2), Some((1, 72)));
        on(&mut player, 1, 73);
        assert_eq!(
            owner(&player, 1),
            Some((1, 73)),
            "all held: program 0, oldest"
        );
        player.apply(
            &bank,
            Kind::Program {
                channel: 4,
                program: 50,
            },
        );
        on(&mut player, 4, 74);
        assert_eq!(
            owner(&player, 0),
            Some((4, 74)),
            "no voice of program 50: oldest"
        );
    }

    #[test]
    fn the_sound_blaster_16_volume_is_for_next_notes_and_a_note_off_ends_one_voice() {
        let bank = Bank::from_sb16_vxd(&sb16_image()).unwrap();
        let mut player = Player::new(&bank, Arrangement::All, Driver::Sb16);
        let note = Kind::NoteOn {
            channel: 0,
            key: 60,
            velocity: 127,
        };
        assert_eq!(
            player.gain(0, 127),
            Gain::Steps(4),
            "volume steps 4 at the start"
        );
        assert_eq!(player.gain(0, 1), Gain::Steps(66));
        player.apply(&bank, note);
        player.apply(&bank, note);
        let control = |number, value| Kind::Controller {
            channel: 0,
            number,
            value,
        };
        player.apply(&bank, control(7, 127));
        player.apply(&bank, control(11, 0));
        assert_eq!(player.gain(0, 127), Gain::Steps(0), "no expression");
        player.apply(
            &bank,
            Kind::NoteOff {
                channel: 0,
                key: 60,
            },
        );
        let playing = player
            .chip_channels
            .iter()
            .filter(|state| state.owner == Some((0, 60)))
            .count();
        assert_eq!(playing, 1);
    }
}
