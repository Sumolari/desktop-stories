//! A packed form of SoundFont 2 files with no loss, for the bundled SoundFont. The 16-bit
//! samples of the `smpl` chunk become the errors of a fixed linear predictor (order 0 to
//! 3, the best for each block, as the fixed predictors of FLAC) in Rice codes. The other
//! bytes of the file stay as they are.
//!
//! Layout (numbers little-endian):
//! - [`MAGIC`], then the start of the sample data in the SoundFont file, the sample count
//!   and the length of the SoundFont file (each `u32`);
//! - the bytes of the SoundFont file before the samples, then the bytes after them;
//! - the blocks of 1024 samples (the last can be shorter), as one bit stream with the
//!   high bit first: the order (2 bits), the Rice parameter k (5 bits), then each error
//!   in zigzag form (0, -1, 1, -2, … as 0, 1, 2, 3, …): the value >> k as that many 0 bits
//!   and a 1 bit, then the low k bits.

use crate::Error;
use crate::soundfont::sample_data_range;

/// The first bytes of a packed SoundFont.
pub const MAGIC: &[u8; 8] = b"DASF2PK1";
const HEADER: usize = MAGIC.len() + 12;
/// The samples of each block.
const BLOCK: usize = 1024;
const ORDER_BITS: u32 = 2;
const K_BITS: u32 = 5;
/// The largest Rice parameter that the encoder tries: the errors of 16-bit samples with
/// order 3 are less than 2^19.
const MAX_K: u32 = 20;
/// A longer run of 0 bits is not from [`pack`].
const MAX_QUOTIENT: u32 = 1 << 20;

/// Whether `bytes` are a packed SoundFont.
#[must_use]
pub fn is_packed(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// The packed form of a SoundFont 2 file.
///
/// # Errors
/// Returns an error when the data is not a SoundFont 2 file with one `smpl` chunk, or is
/// larger than 4 GiB.
pub fn pack(sf2: &[u8]) -> Result<Vec<u8>, Error> {
    let range = sample_data_range(sf2)?;
    let samples: Vec<i32> = sf2[range.clone()]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| i32::from(i16::from_le_bytes(pair)))
        .collect();
    let number = |value: usize| {
        u32::try_from(value)
            .map(u32::to_le_bytes)
            .map_err(|_| Error::Unsupported("SoundFont larger than 4 GiB".to_owned()))
    };
    let mut out = MAGIC.to_vec();
    out.extend(number(range.start)?);
    out.extend(number(samples.len())?);
    out.extend(number(sf2.len())?);
    out.extend_from_slice(&sf2[..range.start]);
    // An odd last byte of the chunk is not a sample: it stays with the bytes after them.
    out.extend_from_slice(&sf2[range.start + samples.len() * 2..]);
    let mut bits = BitWriter::new(out);
    for start in (0..samples.len()).step_by(BLOCK) {
        let end = (start + BLOCK).min(samples.len());
        let (order, k, errors) = (0..=3)
            .map(|order| {
                let errors: Vec<u32> = (start..end)
                    .map(|index| zigzag(samples[index] - predict(&samples, index, order)))
                    .collect();
                let (k, cost) = best_k(&errors);
                (cost, order, k, errors)
            })
            .min_by_key(|candidate| candidate.0)
            .map_or_else(Default::default, |(_, order, k, errors)| (order, k, errors));
        bits.write(u64::try_from(order).unwrap_or(0), ORDER_BITS);
        bits.write(u64::from(k), K_BITS);
        for error in errors {
            bits.unary(error >> k);
            bits.write(u64::from(error) & ((1 << k) - 1), k);
        }
    }
    Ok(bits.finish())
}

/// The SoundFont 2 file of a packed SoundFont.
///
/// # Errors
/// Returns an error when the data is not a packed SoundFont, or is damaged.
pub fn unpack(packed: &[u8]) -> Result<Vec<u8>, Error> {
    const KIND: &str = "packed SoundFont";
    if !is_packed(packed) {
        return Err(Error::NotThisKind(KIND));
    }
    let field = |at: usize| {
        packed
            .get(at..at + 4)
            .and_then(|bytes| bytes.try_into().ok())
            .map(|bytes| u32::from_le_bytes(bytes) as usize)
            .ok_or(Error::Truncated(KIND))
    };
    let sample_start = field(MAGIC.len())?;
    let count = field(MAGIC.len() + 4)?;
    let length = field(MAGIC.len() + 8)?;
    let other = count
        .checked_mul(2)
        .and_then(|bytes| length.checked_sub(bytes))
        .filter(|&other| other >= sample_start)
        .ok_or_else(|| Error::Unsupported(format!("{KIND} header")))?;
    let stream_start = HEADER + other;
    let bytes_around = packed
        .get(HEADER..stream_start)
        .ok_or(Error::Truncated(KIND))?;
    let mut out = Vec::with_capacity(length);
    out.extend_from_slice(&bytes_around[..sample_start]);
    let mut bits = BitReader::new(&packed[stream_start..]);
    // The last three samples, for the prediction of `predict`; 0 before the first.
    let (mut last, mut second, mut third) = (0_i32, 0_i32, 0_i32);
    let mut done = 0;
    while done < count {
        let order = bits.read(ORDER_BITS)?;
        let k = bits.read(K_BITS)?;
        let end = (done + BLOCK).min(count);
        while done < end {
            let value = (bits.unary()? << k) | bits.read(k)?;
            let predicted = match order {
                1 => last,
                2 => 2 * last - second,
                3 => 3 * last - 3 * second + third,
                _ => 0,
            };
            let sample = i16::try_from(predicted + unzigzag(value))
                .map_err(|_| Error::Unsupported(format!("{KIND} data")))?;
            (third, second, last) = (second, last, i32::from(sample));
            out.extend(sample.to_le_bytes());
            done += 1;
        }
    }
    out.extend_from_slice(&bytes_around[sample_start..]);
    Ok(out)
}

/// The prediction of the sample at `index` from the samples before it (0 before the
/// first): order 0 is 0, 1 the last sample, 2 the line through the last two, 3 the
/// parabola through the last three.
fn predict(samples: &[i32], index: usize, order: usize) -> i32 {
    let before = |back: usize| {
        index
            .checked_sub(back)
            .and_then(|at| samples.get(at))
            .copied()
            .unwrap_or(0)
    };
    match order {
        1 => before(1),
        2 => 2 * before(1) - before(2),
        3 => 3 * before(1) - 3 * before(2) + before(3),
        _ => 0,
    }
}

fn zigzag(value: i32) -> u32 {
    value.cast_unsigned().wrapping_shl(1) ^ (value >> 31).cast_unsigned()
}

fn unzigzag(value: u32) -> i32 {
    (value >> 1).cast_signed() ^ -(value & 1).cast_signed()
}

/// The Rice parameter with the fewest bits for `errors`, and that bit count.
fn best_k(errors: &[u32]) -> (u32, u64) {
    (0..=MAX_K)
        .map(|k| {
            let bits: u64 = errors
                .iter()
                .map(|&error| u64::from(error >> k) + 1 + u64::from(k))
                .sum();
            (k, bits)
        })
        .min_by_key(|&(_, bits)| bits)
        .unwrap_or((0, 0))
}

struct BitWriter {
    out: Vec<u8>,
    /// The bits not yet written, at the low end.
    pending: u64,
    count: u32,
}

impl BitWriter {
    fn new(out: Vec<u8>) -> Self {
        Self {
            out,
            pending: 0,
            count: 0,
        }
    }

    /// Writes the low `bits` bits of `value` (at most 32).
    fn write(&mut self, value: u64, bits: u32) {
        self.pending = (self.pending << bits) | value;
        self.count += bits;
        while self.count >= 8 {
            self.count -= 8;
            #[allow(clippy::cast_possible_truncation)]
            self.out.push((self.pending >> self.count) as u8);
        }
        self.pending &= (1 << self.count) - 1;
    }

    /// Writes `zeros` 0 bits and a 1 bit.
    fn unary(&mut self, mut zeros: u32) {
        while zeros >= 32 {
            self.write(0, 32);
            zeros -= 32;
        }
        self.write(1, zeros + 1);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            let fill = 8 - self.count;
            self.write(0, fill);
        }
        self.out
    }
}

struct BitReader<'a> {
    bytes: &'a [u8],
    /// The next bits, at the high end; the bits after `count` are 0.
    cache: u64,
    count: u32,
}

impl<'a> BitReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            cache: 0,
            count: 0,
        }
    }

    fn refill(&mut self) {
        while self.count <= 56
            && let Some((&byte, rest)) = self.bytes.split_first()
        {
            self.cache |= u64::from(byte) << (56 - self.count);
            self.count += 8;
            self.bytes = rest;
        }
    }

    /// Reads `bits` bits (at most 32).
    fn read(&mut self, bits: u32) -> Result<u32, Error> {
        if bits == 0 {
            return Ok(0);
        }
        if self.count < bits {
            self.refill();
            if self.count < bits {
                return Err(Error::Truncated("packed SoundFont"));
            }
        }
        let value = self.cache >> (64 - bits);
        self.cache <<= bits;
        self.count -= bits;
        #[allow(clippy::cast_possible_truncation)]
        Ok(value as u32)
    }

    /// Reads 0 bits up to a 1 bit, and gives their count.
    fn unary(&mut self) -> Result<u32, Error> {
        let mut zeros = 0;
        loop {
            if self.cache == 0 {
                zeros += self.count;
                self.count = 0;
                self.refill();
                if self.count == 0 {
                    return Err(Error::Truncated("packed SoundFont"));
                }
            } else {
                let run = self.cache.leading_zeros();
                zeros += run;
                self.cache = self.cache.checked_shl(run + 1).unwrap_or(0);
                self.count -= run + 1;
                return Ok(zeros);
            }
            if zeros > MAX_QUOTIENT {
                return Err(Error::Unsupported("packed SoundFont data".to_owned()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small SoundFont 2 file with `samples` in its `smpl` chunk.
    fn sound_font(samples: &[i16]) -> Vec<u8> {
        let chunk = |id: &[u8; 4], data: &[u8]| {
            let mut out = id.to_vec();
            out.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
            out.extend_from_slice(data);
            out
        };
        let smpl: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut sdta = b"sdta".to_vec();
        sdta.extend(chunk(b"smpl", &smpl));
        let mut info = b"INFO".to_vec();
        info.extend(chunk(b"ifil", &[2, 0, 1, 0]));
        let mut form = b"sfbk".to_vec();
        form.extend(chunk(b"LIST", &info));
        form.extend(chunk(b"LIST", &sdta));
        chunk(b"RIFF", &form)
    }

    #[test]
    fn unpack_gives_the_same_bytes() {
        let mut samples: Vec<i16> = (0..10_000_i32)
            .map(|i| i16::try_from((i * 37) % 2000 - 1000).unwrap())
            .collect();
        samples.extend([i16::MIN, i16::MAX, i16::MIN, 0, i16::MAX, -1]);
        samples.extend((0..5000).map(|i| i16::try_from(i * 13 % 60_001 - 30_000).unwrap()));
        let sf2 = sound_font(&samples);
        let packed = pack(&sf2).unwrap();
        assert!(is_packed(&packed));
        assert!(packed.len() < sf2.len(), "{} {}", packed.len(), sf2.len());
        assert_eq!(unpack(&packed).unwrap(), sf2);
        assert_eq!(
            unpack(&pack(&sound_font(&[])).unwrap()).unwrap(),
            sound_font(&[])
        );
    }

    /// Silence with spikes of many sizes gives long codes that end at each place of the
    /// read cache.
    #[test]
    fn spikes_give_the_same_bytes() {
        let samples: Vec<i16> = (0..200_000_i32)
            .map(|i| i16::try_from(if i % 200 == 0 { 300 + i / 200 % 307 } else { 0 }).unwrap())
            .collect();
        let sf2 = sound_font(&samples);
        assert_eq!(unpack(&pack(&sf2).unwrap()).unwrap(), sf2);
    }

    #[test]
    fn damaged_data_gives_an_error() {
        let packed = pack(&sound_font(&[5; 100])).unwrap();
        assert!(unpack(&packed[..packed.len() - 2]).is_err());
        assert!(unpack(&packed[..HEADER - 1]).is_err());
        assert!(unpack(b"RIFF").is_err());
        let mut zeros = packed.clone();
        let stream = zeros.len() - 20;
        zeros[stream..].fill(0);
        assert!(unpack(&zeros).is_err());
    }

    #[test]
    fn zigzag_turns_back() {
        for value in [0, 1, -1, 2, -2, 65535, -65536, i32::MAX, i32::MIN] {
            assert_eq!(unzigzag(zigzag(value)), value);
        }
        assert_eq!([0, -1, 1, -2].map(zigzag), [0, 1, 2, 3]);
    }
}
