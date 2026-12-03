//! Microsoft `COMPRESS.EXE` "SZDD" archives, as used by the original installer.
//!
//! Layout: 14-byte header (8-byte magic, mode byte `'A'`, the replaced last
//! character of the file name, little-endian `u32` expanded size), then an
//! LZSS stream. The stream uses a 4096-byte ring window filled with spaces,
//! with the write position starting at 4096 - 16. Each control byte gives
//! eight flags, least significant bit first: 1 means one literal byte,
//! 0 means a two-byte match with a 12-bit absolute window position and a
//! 4-bit length (stored length + 3).

use std::borrow::Cow;
use std::fmt;

pub const MAGIC: [u8; 8] = *b"SZDD\x88\xf0\x27\x33";
const HEADER_LEN: usize = 14;
const MODE_A: u8 = b'A';
const WINDOW_LEN: usize = 4096;
const WINDOW_MASK: usize = WINDOW_LEN - 1;
const WINDOW_START: usize = WINDOW_LEN - 16;
const MIN_MATCH_LEN: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// The original last character of the file name, which the compressor replaced with `_`.
    pub missing_char: Option<char>,
    pub expanded_len: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotSzdd,
    UnsupportedMode(u8),
    Truncated { expected: u32, produced: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSzdd => write!(f, "not an SZDD file"),
            Self::UnsupportedMode(mode) => write!(f, "unsupported SZDD mode {mode:#04x}"),
            Self::Truncated { expected, produced } => {
                write!(f, "stream ends after {produced} of {expected} bytes")
            }
        }
    }
}

impl std::error::Error for Error {}

#[must_use]
pub fn is_szdd(data: &[u8]) -> bool {
    data.starts_with(&MAGIC)
}

/// # Errors
/// Returns an error when the magic or mode is wrong or the header is incomplete.
pub fn read_header(data: &[u8]) -> Result<Header, Error> {
    if !is_szdd(data) || data.len() < HEADER_LEN {
        return Err(Error::NotSzdd);
    }
    if data[8] != MODE_A {
        return Err(Error::UnsupportedMode(data[8]));
    }
    let missing_char = match data[9] {
        0 => None,
        byte => Some(char::from(byte)),
    };
    let expanded_len = u32::from_le_bytes([data[10], data[11], data[12], data[13]]);
    Ok(Header {
        missing_char,
        expanded_len,
    })
}

/// # Errors
/// Returns an error when the header is not valid or the stream ends before the expanded size.
pub fn expand(data: &[u8]) -> Result<(Header, Vec<u8>), Error> {
    let header = read_header(data)?;
    let expected = header.expanded_len as usize;
    let mut input = data[HEADER_LEN..].iter().copied();
    let mut output = Vec::with_capacity(expected);
    let mut window = Window::new();

    'stream: while output.len() < expected {
        let Some(control) = input.next() else { break };
        for bit in 0..8 {
            if output.len() >= expected {
                break 'stream;
            }
            if control & (1 << bit) != 0 {
                let Some(byte) = input.next() else {
                    break 'stream;
                };
                window.push(byte);
                output.push(byte);
            } else {
                let (Some(low), Some(high)) = (input.next(), input.next()) else {
                    break 'stream;
                };
                let position = usize::from(low) | (usize::from(high & 0xF0) << 4);
                let length = usize::from(high & 0x0F) + MIN_MATCH_LEN;
                for offset in 0..length {
                    let byte = window.get(position + offset);
                    window.push(byte);
                    output.push(byte);
                }
            }
        }
    }

    // A match may run past the expanded size; the size in the header wins.
    output.truncate(expected);
    if output.len() < expected {
        return Err(Error::Truncated {
            expected: header.expanded_len,
            produced: output.len(),
        });
    }
    Ok((header, output))
}

struct Window {
    bytes: [u8; WINDOW_LEN],
    write_pos: usize,
}

impl Window {
    fn new() -> Self {
        Self {
            bytes: [b' '; WINDOW_LEN],
            write_pos: WINDOW_START,
        }
    }

    fn get(&self, position: usize) -> u8 {
        self.bytes[position & WINDOW_MASK]
    }

    fn push(&mut self, byte: u8) {
        self.bytes[self.write_pos] = byte;
        self.write_pos = (self.write_pos + 1) & WINDOW_MASK;
    }
}

/// Unpacks the data when it is an SZDD archive; otherwise returns it unchanged.
///
/// # Errors
/// Returns an error when the data is an SZDD archive that cannot be unpacked.
pub fn expand_if_packed(data: &[u8]) -> Result<Cow<'_, [u8]>, Error> {
    if is_szdd(data) {
        Ok(Cow::Owned(expand(data)?.1))
    } else {
        Ok(Cow::Borrowed(data))
    }
}

/// Restores the original file name, for example `desktop.da_` with `'w'` gives `desktop.daw`.
#[must_use]
pub fn restore_name(compressed_name: &str, header: &Header) -> String {
    match (compressed_name.strip_suffix('_'), header.missing_char) {
        (Some(stem), Some(last)) => format!("{stem}{last}"),
        _ => compressed_name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(missing_char: u8, expanded_len: u32, stream: &[u8]) -> Vec<u8> {
        let mut data = MAGIC.to_vec();
        data.push(MODE_A);
        data.push(missing_char);
        data.extend_from_slice(&expanded_len.to_le_bytes());
        data.extend_from_slice(stream);
        data
    }

    #[test]
    fn reads_header() {
        let data = archive(b'w', 3, &[0xFF, b'a', b'b', b'c']);
        let header = read_header(&data).unwrap();
        assert_eq!(header.missing_char, Some('w'));
        assert_eq!(header.expanded_len, 3);
    }

    #[test]
    fn rejects_other_data() {
        assert_eq!(read_header(b"MZ\x90\x00"), Err(Error::NotSzdd));
    }

    #[test]
    fn expands_literals() {
        let data = archive(0, 3, &[0b0000_0111, b'a', b'b', b'c']);
        assert_eq!(expand(&data).unwrap().1, b"abc");
    }

    #[test]
    fn match_reads_initial_spaces() {
        let data = archive(0, 4, &[0b0000_0000, 0x00, 0x01]);
        assert_eq!(expand(&data).unwrap().1, b"    ");
    }

    #[test]
    fn overlapping_match_repeats_bytes() {
        // Literal 'x' goes to 0xFF0; the match copies 5 bytes starting there.
        let data = archive(0, 6, &[0b0000_0001, b'x', 0xF0, 0xF2]);
        assert_eq!(expand(&data).unwrap().1, b"xxxxxx");
    }

    #[test]
    fn reports_truncated_stream() {
        let data = archive(0, 10, &[0b0000_0011, b'a', b'b']);
        assert_eq!(
            expand(&data),
            Err(Error::Truncated {
                expected: 10,
                produced: 2
            })
        );
    }

    #[test]
    fn expand_if_packed_passes_other_data_through() {
        assert_eq!(&*expand_if_packed(b"MZ").unwrap(), b"MZ");
        let data = archive(0, 1, &[0b0000_0001, b'z']);
        assert_eq!(&*expand_if_packed(&data).unwrap(), b"z");
    }

    #[test]
    fn restores_name() {
        let header = Header {
            missing_char: Some('w'),
            expanded_len: 0,
        };
        assert_eq!(restore_name("desktop.da_", &header), "desktop.daw");
    }
}
