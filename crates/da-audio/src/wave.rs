//! WAV files (RIFF `WAVE`) with PCM samples of 8 or 16 bits. The files of the original are
//! mono, 8 bits, 11025 samples a second.

use crate::{Error, Pcm};

const PCM_FORMAT: u16 = 1;

/// The samples of a WAV file. Stereo files become mono.
///
/// # Errors
/// Returns an error when the data is not a PCM WAV file of 8 or 16 bits.
pub fn decode(bytes: &[u8]) -> Result<Pcm, Error> {
    if bytes.get(0..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err(Error::NotThisKind("WAV"));
    }
    let mut format = None;
    let mut data = None;
    let mut at = 12;
    while let Some(header) = bytes.get(at..at + 8) {
        let len = usize::try_from(u32::from_le_bytes([
            header[4], header[5], header[6], header[7],
        ]))
        .unwrap_or(usize::MAX);
        let body = bytes
            .get(at + 8..)
            .map(|rest| &rest[..len.min(rest.len())])
            .ok_or(Error::Truncated("chunk"))?;
        match &header[0..4] {
            b"fmt " => format = Some(Format::read(body)?),
            b"data" => data = Some(body),
            _ => {}
        }
        at = at
            .saturating_add(8)
            .saturating_add(len)
            .saturating_add(len % 2);
    }
    let format = format.ok_or(Error::Truncated("format chunk"))?;
    let data = data.ok_or(Error::Truncated("data chunk"))?;
    Ok(Pcm {
        rate: format.rate,
        samples: format.samples(data),
    })
}

struct Format {
    channels: usize,
    rate: u32,
    bits: u16,
}

impl Format {
    fn read(body: &[u8]) -> Result<Self, Error> {
        let field = |at: usize| {
            body.get(at..at + 2)
                .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
                .ok_or(Error::Truncated("format chunk"))
        };
        let tag = field(0)?;
        if tag != PCM_FORMAT {
            return Err(Error::Unsupported(format!("WAV format tag {tag}")));
        }
        let bits = field(14)?;
        if bits != 8 && bits != 16 {
            return Err(Error::Unsupported(format!("{bits} bits a sample")));
        }
        let channels = usize::from(field(2)?.max(1));
        let rate = u32::from(field(4)?) | (u32::from(field(6)?) << 16);
        Ok(Self {
            channels,
            rate,
            bits,
        })
    }

    fn samples(&self, data: &[u8]) -> Vec<f32> {
        let width = usize::from(self.bits / 8);
        data.chunks_exact(width * self.channels)
            .map(|frame| {
                let sum: f32 = frame
                    .chunks_exact(width)
                    .map(|sample| match *sample {
                        [byte] => (f32::from(byte) - 128.0) / 128.0,
                        [low, high] => f32::from(i16::from_le_bytes([low, high])) / 32768.0,
                        _ => 0.0,
                    })
                    .sum();
                #[allow(clippy::cast_precision_loss)]
                let channels = self.channels as f32;
                sum / channels
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        bytes.extend(16_u32.to_le_bytes());
        bytes.extend(PCM_FORMAT.to_le_bytes());
        bytes.extend(channels.to_le_bytes());
        bytes.extend(11025_u32.to_le_bytes());
        bytes.extend(0_u32.to_le_bytes());
        bytes.extend(0_u16.to_le_bytes());
        bytes.extend(bits.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
        bytes.extend(data);
        bytes
    }

    #[test]
    fn eight_bit_samples_are_unsigned_and_sixteen_bit_samples_are_signed() {
        let pcm = decode(&wave(1, 8, &[128, 255, 0])).unwrap();
        assert_eq!(pcm.rate, 11025);
        assert_eq!(pcm.samples, [0.0, 127.0 / 128.0, -1.0]);
        let pcm = decode(&wave(2, 16, &[0, 0x40, 0, 0xC0, 0, 0x20, 0, 0x20])).unwrap();
        assert_eq!(pcm.samples, [0.0, 0.25]);
    }

    #[test]
    fn other_data_is_not_a_wave() {
        assert_eq!(decode(b"MThd"), Err(Error::NotThisKind("WAV")));
    }
}
