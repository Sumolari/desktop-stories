//! An emulator of the Yamaha YM3812 (OPL2), the FM chip of the Ad Lib card and of the
//! Sound Blaster. A program writes its registers ([`Opl2::write`]) and takes one sample
//! at a time ([`Opl2::sample`]) at [`RATE`].
//!
//! The chip has 9 channels of 2 operators. An operator reads a quarter sine from a table
//! of logarithms, adds its attenuation (envelope, total level, key scale level and
//! tremolo) in the same logarithmic units, and changes the sum back with a table of
//! powers of 2. The units of the envelope are 0.1875 dB. In the rhythm mode (register
//! `0xBD` bit 5), channels 6 to 8 give 5 drums: bass drum, snare, tom, cymbal and hi-hat.
//! This code follows the published descriptions of the chip; it is not a copy of an
//! existing emulator.

use std::f64::consts::PI;
use std::sync::OnceLock;

/// Samples a second: the clock of 3.579545 MHz divided by 72.
pub const RATE: u32 = 49_716;

const CHANNELS: usize = 9;
const OPERATORS: usize = 18;
/// The largest attenuation of an envelope (silence).
const SILENT: i32 = 0x1FF;

/// The operator of each register offset 0x00..0x15 (`None` for the gaps).
const OPERATOR_OF_OFFSET: [Option<usize>; 0x16] = [
    Some(0),
    Some(1),
    Some(2),
    Some(3),
    Some(4),
    Some(5),
    None,
    None,
    Some(6),
    Some(7),
    Some(8),
    Some(9),
    Some(10),
    Some(11),
    None,
    None,
    Some(12),
    Some(13),
    Some(14),
    Some(15),
    Some(16),
    Some(17),
];

/// The first operator (modulator) of each channel; the second is 3 after it.
const MODULATOR_OF_CHANNEL: [usize; CHANNELS] = [0, 1, 2, 6, 7, 8, 12, 13, 14];

/// The frequency multiple, times 2 (the value 0 is a half).
const MULTIPLE_X2: [u32; 16] = [1, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 20, 24, 24, 30, 30];

/// The key scale level of the 4 high bits of the frequency number, in 0.75 dB steps for
/// block 8.
const KEY_SCALE_LEVEL: [i32; 16] = [
    0, 32, 40, 45, 48, 51, 53, 55, 56, 58, 59, 60, 61, 62, 63, 64,
];

/// The right shift of the key scale level for its 2-bit setting (0: none, 1: 3 dB an
/// octave, 2: 1.5 dB, 3: 6 dB).
const KEY_SCALE_SHIFT: [u32; 4] = [8, 1, 2, 0];

/// The envelope increments of the rates below 48, by the 2 low bits of the rate.
const SLOW_STEPS: [[i32; 8]; 4] = [
    [0, 1, 0, 1, 0, 1, 0, 1],
    [0, 1, 0, 1, 1, 1, 0, 1],
    [0, 1, 1, 1, 0, 1, 1, 1],
    [0, 1, 1, 1, 1, 1, 1, 1],
];

/// The envelope increments of the rates 48 to 51; faster rates double them.
const FAST_STEPS: [[i32; 8]; 4] = [
    [1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 2, 1, 1, 1, 2],
    [1, 2, 1, 2, 1, 2, 1, 2],
    [1, 2, 2, 2, 1, 2, 2, 2],
];

/// `-log2(sin)` of the first quarter of a sine, in units of 1/256 octave.
fn log_sine() -> &'static [u16; 256] {
    static TABLE: OnceLock<[u16; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0; 256];
        for (index, value) in table.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let angle = (index as f64 + 0.5) * PI / 512.0;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                *value = (-angle.sin().log2() * 256.0).round() as u16;
            }
        }
        table
    })
}

/// `(2^(i/256) - 1) * 1024`: the fraction part of the power of 2.
fn power() -> &'static [u16; 256] {
    static TABLE: OnceLock<[u16; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0; 256];
        for (index, value) in table.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let fraction = index as f64 / 256.0;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                *value = ((fraction.exp2() - 1.0) * 1024.0).round() as u16;
            }
        }
        table
    })
}

/// The linear value of an attenuation in units of 1/256 octave: 4088 at 0.
fn linear(attenuation: u32) -> i32 {
    let fraction = (attenuation & 0xFF) as usize;
    let shift = attenuation >> 8;
    if shift >= 13 {
        return 0;
    }
    ((i32::from(power()[255 - fraction]) + 1024) * 2) >> shift
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Attack,
    Decay,
    Sustain,
    Release,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "one field for each bit of the operator registers"
)]
#[derive(Debug, Clone, Copy)]
struct Operator {
    // Register 0x20.
    tremolo: bool,
    vibrato: bool,
    sustained: bool,
    key_scale_rate: bool,
    multiple: u8,
    // Register 0x40.
    key_scale_level: u8,
    total_level: u8,
    // Registers 0x60 and 0x80.
    attack: u8,
    decay: u8,
    sustain_level: u8,
    release: u8,
    // Register 0xE0.
    waveform: u8,

    /// 19 bits: the 10 high bits are the place in the wave of 1024 steps.
    phase: u32,
    envelope: i32,
    stage: Stage,
    /// Keyed by its channel (register 0xB0) or by the rhythm bits.
    keyed: u8,
    /// The last two outputs, for the feedback of a modulator.
    outputs: [i32; 2],
}

impl Default for Operator {
    fn default() -> Self {
        Self {
            tremolo: false,
            vibrato: false,
            sustained: false,
            key_scale_rate: false,
            multiple: 0,
            key_scale_level: 0,
            total_level: 0,
            attack: 0,
            decay: 0,
            sustain_level: 0,
            release: 0,
            waveform: 0,
            phase: 0,
            envelope: SILENT,
            stage: Stage::Release,
            keyed: 0,
            outputs: [0; 2],
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Channel {
    frequency: u16,
    block: u8,
    feedback: u8,
    additive: bool,
}

impl Channel {
    /// The key code of the rate scaling: the block and the high bit of the frequency
    /// number (bit 9, or bit 8 with the note select bit of register 0x08).
    fn key_code(self, note_select: bool) -> u32 {
        let bit = if note_select {
            (self.frequency >> 8) & 1
        } else {
            (self.frequency >> 9) & 1
        };
        u32::from(self.block) * 2 + u32::from(bit)
    }
}

/// The rhythm instruments, in the order of their bits in register 0xBD (bit 4 is the
/// bass drum).
const KEY_CHANNEL: u8 = 1;
const KEY_RHYTHM: u8 = 2;

#[expect(
    clippy::struct_excessive_bools,
    reason = "one field for each bit of the chip registers"
)]
#[derive(Debug, Clone)]
pub struct Opl2 {
    operators: [Operator; OPERATORS],
    channels: [Channel; CHANNELS],
    waveforms_on: bool,
    note_select: bool,
    deep_tremolo: bool,
    deep_vibrato: bool,
    rhythm: bool,
    rhythm_keys: u8,
    /// Counts the samples, for the envelope steps and the low frequency oscillators.
    counter: u32,
    tremolo_place: u32,
    vibrato_place: u32,
    /// The 23-bit noise of the rhythm mode.
    noise: u32,
}

impl Default for Opl2 {
    fn default() -> Self {
        Self::new()
    }
}

impl Opl2 {
    #[must_use]
    pub fn new() -> Self {
        Self {
            operators: [Operator::default(); OPERATORS],
            channels: [Channel::default(); CHANNELS],
            waveforms_on: false,
            note_select: false,
            deep_tremolo: false,
            deep_vibrato: false,
            rhythm: false,
            rhythm_keys: 0,
            counter: 0,
            tremolo_place: 0,
            vibrato_place: 0,
            noise: 1,
        }
    }

    /// Writes `value` to register `register`, as a program writes to ports 0x388 and
    /// 0x389.
    pub fn write(&mut self, register: u8, value: u8) {
        let offset = usize::from(register & 0x1F);
        let operator = OPERATOR_OF_OFFSET.get(offset).copied().flatten();
        match register & 0xE0 {
            0x20 if register >= 0x20 => {
                if let Some(index) = operator {
                    let operator = &mut self.operators[index];
                    operator.tremolo = value & 0x80 != 0;
                    operator.vibrato = value & 0x40 != 0;
                    operator.sustained = value & 0x20 != 0;
                    operator.key_scale_rate = value & 0x10 != 0;
                    operator.multiple = value & 0x0F;
                }
            }
            0x40 => {
                if let Some(index) = operator {
                    self.operators[index].key_scale_level = value >> 6;
                    self.operators[index].total_level = value & 0x3F;
                }
            }
            0x60 => {
                if let Some(index) = operator {
                    self.operators[index].attack = value >> 4;
                    self.operators[index].decay = value & 0x0F;
                }
            }
            0x80 => {
                if let Some(index) = operator {
                    self.operators[index].sustain_level = value >> 4;
                    self.operators[index].release = value & 0x0F;
                }
            }
            0xA0 => {
                let channel = usize::from(register & 0x0F);
                if register == 0xBD {
                    self.deep_tremolo = value & 0x80 != 0;
                    self.deep_vibrato = value & 0x40 != 0;
                    self.rhythm = value & 0x20 != 0;
                    let keys = if self.rhythm { value & 0x1F } else { 0 };
                    self.key_rhythm(keys);
                } else if channel < CHANNELS {
                    let state = &mut self.channels[channel];
                    if register < 0xB0 {
                        state.frequency = (state.frequency & 0x300) | u16::from(value);
                    } else {
                        state.frequency = (state.frequency & 0xFF) | (u16::from(value & 3) << 8);
                        state.block = (value >> 2) & 7;
                        self.key_channel(channel, value & 0x20 != 0);
                    }
                }
            }
            0xC0 if register < 0xC9 => {
                let channel = usize::from(register & 0x0F);
                self.channels[channel].feedback = (value >> 1) & 7;
                self.channels[channel].additive = value & 1 != 0;
            }
            0xE0 => {
                if let Some(index) = operator {
                    self.operators[index].waveform = value & 3;
                }
            }
            0x00 => match register {
                0x01 => self.waveforms_on = value & 0x20 != 0,
                0x08 => self.note_select = value & 0x40 != 0,
                _ => {}
            },
            _ => {}
        }
    }

    fn key_channel(&mut self, channel: usize, on: bool) {
        let modulator = MODULATOR_OF_CHANNEL[channel];
        for index in [modulator, modulator + 3] {
            self.key(index, KEY_CHANNEL, on);
        }
    }

    /// Bits 4 to 0 of register 0xBD: bass drum (both operators of channel 6), snare
    /// (operator 16), tom (operator 14), cymbal (operator 17), hi-hat (operator 13).
    fn key_rhythm(&mut self, keys: u8) {
        let changed = keys ^ self.rhythm_keys;
        self.rhythm_keys = keys;
        let operators: [(u8, &[usize]); 5] = [
            (0x10, &[12, 15]),
            (0x08, &[16]),
            (0x04, &[14]),
            (0x02, &[17]),
            (0x01, &[13]),
        ];
        for (bit, indices) in operators {
            if changed & bit != 0 {
                for &index in indices {
                    self.key(index, KEY_RHYTHM, keys & bit != 0);
                }
            }
        }
    }

    fn key(&mut self, index: usize, source: u8, on: bool) {
        let operator = &mut self.operators[index];
        let was = operator.keyed != 0;
        if on {
            operator.keyed |= source;
        } else {
            operator.keyed &= !source;
        }
        let now = operator.keyed != 0;
        if now && !was {
            operator.phase = 0;
            operator.stage = Stage::Attack;
        } else if !now && was {
            operator.stage = Stage::Release;
        }
    }

    /// The next sample, about from -32768 to 32767 for the 9 channels at full level.
    pub fn sample(&mut self) -> i32 {
        self.counter = self.counter.wrapping_add(1);
        if self.counter.is_multiple_of(64) {
            self.tremolo_place = (self.tremolo_place + 1) % 210;
        }
        if self.counter.is_multiple_of(1024) {
            self.vibrato_place = (self.vibrato_place + 1) % 8;
        }
        let noise_bit = ((self.noise ^ (self.noise >> 14)) & 1) << 22;
        self.noise = (self.noise >> 1) | noise_bit;

        for index in 0..OPERATORS {
            self.step_envelope(index);
        }
        let mut sum = 0;
        let melodic = if self.rhythm { 6 } else { CHANNELS };
        for channel in 0..melodic {
            sum += self.channel_output(channel);
        }
        if self.rhythm {
            sum += self.rhythm_output();
        }
        for index in 0..OPERATORS {
            self.step_phase(index);
        }
        sum
    }

    fn channel_of(index: usize) -> usize {
        MODULATOR_OF_CHANNEL
            .iter()
            .position(|&modulator| index == modulator || index == modulator + 3)
            .unwrap_or(0)
    }

    fn channel_output(&mut self, channel: usize) -> i32 {
        let modulator = MODULATOR_OF_CHANNEL[channel];
        let state = self.channels[channel];
        let feedback = self.feedback(modulator, state.feedback);
        let first = self.operator_output(modulator, self.phase_of(modulator), feedback);
        self.operators[modulator].outputs = [first, self.operators[modulator].outputs[0]];
        let carrier = modulator + 3;
        if state.additive {
            first + self.operator_output(carrier, self.phase_of(carrier), 0)
        } else {
            self.operator_output(carrier, self.phase_of(carrier), first)
        }
    }

    fn feedback(&self, index: usize, feedback: u8) -> i32 {
        if feedback == 0 {
            return 0;
        }
        let [last, before] = self.operators[index].outputs;
        (last + before) >> (9 - feedback)
    }

    /// The bass drum is channel 6 at double level. The other four drums take their phase
    /// from bits of the hi-hat and cymbal phases and from the noise.
    fn rhythm_output(&mut self) -> i32 {
        let bass = self.channel_output(6) * 2;
        let hi_hat_phase = self.phase_of(13);
        let cymbal_phase = self.phase_of(17);
        let bit = |phase: u32, number: u32| (phase >> number) & 1;
        let mixed = (bit(hi_hat_phase, 2) ^ bit(hi_hat_phase, 7))
            | (bit(hi_hat_phase, 3) ^ bit(cymbal_phase, 5))
            | (bit(cymbal_phase, 3) ^ bit(cymbal_phase, 5));
        let noise = self.noise & 1;
        let hi_hat = (mixed << 9) | if mixed ^ noise != 0 { 0xD0 } else { 0x34 };
        let snare = (bit(hi_hat_phase, 8) << 9) | ((bit(hi_hat_phase, 8) ^ noise) << 8);
        let cymbal = (mixed << 9) | 0x80;
        let tom = self.phase_of(14);
        let outputs = self.operator_output(13, hi_hat, 0)
            + self.operator_output(16, snare, 0)
            + self.operator_output(14, tom, 0)
            + self.operator_output(17, cymbal, 0);
        bass + outputs * 2
    }

    fn phase_of(&self, index: usize) -> u32 {
        (self.operators[index].phase >> 9) & 0x3FF
    }

    /// The output of an operator at 10-bit `phase` plus `modulation`.
    fn operator_output(&self, index: usize, phase: u32, modulation: i32) -> i32 {
        let operator = &self.operators[index];
        #[allow(clippy::cast_sign_loss)]
        let phase = (phase.cast_signed() + modulation).cast_unsigned() & 0x3FF;
        let attenuation = self.attenuation(index);
        if attenuation >= SILENT {
            return 0;
        }
        let waveform = if self.waveforms_on {
            operator.waveform
        } else {
            0
        };
        let negative = phase & 0x200 != 0;
        let quarter = phase & 0x100 != 0;
        let silent = match waveform {
            1 => negative,
            3 => quarter,
            _ => false,
        };
        if silent {
            return 0;
        }
        let place = if quarter {
            0xFF - (phase & 0xFF)
        } else {
            phase & 0xFF
        };
        #[allow(clippy::cast_sign_loss)]
        let total = u32::from(log_sine()[place as usize]) + ((attenuation as u32) << 3);
        let value = linear(total);
        if negative && waveform == 0 {
            -value
        } else {
            value
        }
    }

    /// The attenuation of an operator in envelope units: the envelope, the total level,
    /// the key scale level and the tremolo.
    fn attenuation(&self, index: usize) -> i32 {
        let operator = &self.operators[index];
        let channel = self.channels[Self::channel_of(index)];
        let scale = (KEY_SCALE_LEVEL[usize::from(channel.frequency >> 6)] << 2)
            - ((8 - i32::from(channel.block)) << 5);
        let key_scale = scale.max(0) >> KEY_SCALE_SHIFT[usize::from(operator.key_scale_level)];
        let tremolo = if operator.tremolo {
            #[allow(clippy::cast_possible_wrap)]
            let place = self.tremolo_place as i32;
            let level = if place < 105 { place } else { 210 - place };
            level >> if self.deep_tremolo { 2 } else { 4 }
        } else {
            0
        };
        (operator.envelope + (i32::from(operator.total_level) << 2) + key_scale + tremolo)
            .min(SILENT)
    }

    fn step_phase(&mut self, index: usize) {
        let channel = self.channels[Self::channel_of(index)];
        let operator = &mut self.operators[index];
        let mut frequency = i32::from(channel.frequency);
        if operator.vibrato {
            let mut range = (frequency >> 7) & 7;
            let place = self.vibrato_place;
            if place.is_multiple_of(4) {
                range = 0;
            } else if place & 1 != 0 {
                range >>= 1;
            }
            if !self.deep_vibrato {
                range >>= 1;
            }
            if place & 4 != 0 {
                range = -range;
            }
            frequency += range;
        }
        #[allow(clippy::cast_sign_loss)]
        let base = ((frequency.max(0) as u32) << channel.block) >> 1;
        let step = (base * MULTIPLE_X2[usize::from(operator.multiple)]) >> 1;
        operator.phase = (operator.phase + step) & 0x7FFFF;
    }

    fn step_envelope(&mut self, index: usize) {
        let channel = self.channels[Self::channel_of(index)];
        let key_code = channel.key_code(self.note_select);
        let counter = self.counter;
        let operator = &mut self.operators[index];
        let rate = match operator.stage {
            Stage::Attack => operator.attack,
            Stage::Decay => operator.decay,
            Stage::Sustain if operator.sustained => 0,
            Stage::Sustain | Stage::Release => operator.release,
        };
        let increment = envelope_increment(rate, key_code, operator.key_scale_rate, counter);
        match operator.stage {
            Stage::Attack => {
                if rate == 15 {
                    operator.envelope = 0;
                } else if increment > 0 {
                    operator.envelope += (!operator.envelope * increment) >> 3;
                }
                if operator.envelope <= 0 {
                    operator.envelope = 0;
                    operator.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                operator.envelope += increment;
                let level = if operator.sustain_level == 15 {
                    0x1F0
                } else {
                    i32::from(operator.sustain_level) << 4
                };
                if operator.envelope >= level {
                    operator.envelope = level;
                    operator.stage = Stage::Sustain;
                }
            }
            Stage::Sustain | Stage::Release => {
                operator.envelope = (operator.envelope + increment).min(SILENT);
            }
        }
    }
}

/// The envelope change at sample `counter` for the 4-bit `rate` of a stage.
fn envelope_increment(rate: u8, key_code: u32, key_scale_rate: bool, counter: u32) -> i32 {
    if rate == 0 {
        return 0;
    }
    let scaling = if key_scale_rate {
        key_code
    } else {
        key_code >> 2
    };
    let rate = (u32::from(rate) * 4 + scaling).min(63);
    let high = rate >> 2;
    let low = (rate & 3) as usize;
    if high < 12 {
        let shift = 12 - high;
        if counter & ((1 << shift) - 1) != 0 {
            return 0;
        }
        SLOW_STEPS[low][((counter >> shift) & 7) as usize]
    } else if high == 15 {
        8
    } else {
        FAST_STEPS[low][(counter & 7) as usize] << (high - 12)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Channel 0 as one sine (additive, multiple 1, fast attack, no decay) at
    /// `frequency` and `block`.
    fn sine(frequency: u16, block: u8) -> Opl2 {
        let mut chip = Opl2::new();
        for (register, value) in [
            (0x20, 0x21), // sustained, multiple 1 (modulator)
            (0x23, 0x21), // carrier
            (0x40, 0x3F), // modulator silent
            (0x43, 0x00), // carrier at full level
            (0x60, 0x00), // the modulator never starts: silent
            (0x63, 0xF0),
            (0x80, 0x00),
            (0x83, 0x00),
            (0xC0, 0x01), // additive
        ] {
            chip.write(register, value);
        }
        #[allow(clippy::cast_possible_truncation)]
        chip.write(0xA0, frequency as u8);
        #[allow(clippy::cast_possible_truncation)]
        chip.write(0xB0, 0x20 | (block << 2) | (frequency >> 8) as u8);
        chip
    }

    fn zero_crossings(samples: &[i32]) -> usize {
        samples
            .windows(2)
            .filter(|pair| (pair[0] < 0) != (pair[1] < 0))
            .count()
    }

    #[test]
    fn a_keyed_channel_gives_its_frequency() {
        // f = number * 49716 / 2^(20 - block).
        let (number, block) = (0x241_u16, 4_u8);
        let mut chip = sine(number, block);
        let samples: Vec<i32> = (0..RATE).map(|_| chip.sample()).collect();
        let expected = f64::from(number) * f64::from(RATE) / f64::from(1 << (20 - block));
        #[allow(clippy::cast_precision_loss)]
        let measured = zero_crossings(&samples) as f64 / 2.0;
        assert!(
            (measured - expected).abs() < 2.0,
            "{measured} Hz, not {expected}"
        );
        let peak = samples.iter().map(|sample| sample.abs()).max().unwrap();
        assert!((4000..=4088).contains(&peak), "full level: {peak}");
    }

    #[test]
    fn a_released_key_becomes_silent_and_the_total_level_lowers_the_level() {
        let mut chip = sine(0x241, 4);
        chip.write(0x83, 0x0F); // fastest release
        for _ in 0..1000 {
            chip.sample();
        }
        chip.write(0x43, 0x08); // 6 dB down
        let peak = (0..2000).map(|_| chip.sample().abs()).max().unwrap();
        assert!((2000..=2100).contains(&peak), "6 dB down: {peak}");
        chip.write(0xB0, 0x00);
        for _ in 0..RATE / 10 {
            chip.sample();
        }
        assert_eq!((0..1000).map(|_| chip.sample().abs()).max(), Some(0));
    }

    #[test]
    fn the_rhythm_mode_plays_the_snare_with_noise() {
        let mut chip = Opl2::new();
        for (register, value) in [
            (0x34, 0x01),
            (0x54, 0x00),
            (0x74, 0xF0),
            (0x94, 0x00),
            (0xA7, 0x41),
            (0xB7, 0x09),
            (0xBD, 0x28),
        ] {
            chip.write(register, value);
        }
        let samples: Vec<i32> = (0..RATE / 10).map(|_| chip.sample()).collect();
        assert!(samples.iter().any(|sample| sample.abs() > 1000));
        let loud = |sample: &i32| sample.abs() > 1000;
        let changes = samples
            .windows(2)
            .filter(|pair| loud(&pair[0]) != loud(&pair[1]))
            .count();
        assert!(
            changes > 100,
            "the noise changes the level often: {changes}"
        );
    }
}
