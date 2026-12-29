//! The extension block of the world files (`*.WLD`) of the port.
//!
//! A world file of the port has two parts:
//!
//! 1. The world file of the original game, with no change (see `da_engine::world_file`).
//! 2. The extension block. It holds the data that the original cannot keep, for example
//!    the journal.
//!
//! The original reads only the fields that it knows, and then closes the file: it does
//! not read the size of the file, and it does not look at the bytes after its last field
//! ("Abrir Mundo", `seg3:0xCC20`: the last `CFile::Read` is at `seg3:0xD52E`, then
//! `CFile::Close` at `seg3:0xD598`). Thus the original opens a world file of the port as
//! a world file of its own. When the original saves the world again, the file has no
//! extension block.
//!
//! The extension block has three parts. All numbers are little-endian.
//!
//! 1. The header: [`START`] (8 bytes), then the block version (16 bits, [`VERSION`]).
//! 2. The chunks, one after the other, until the footer. Each chunk is a [`ChunkId`]
//!    (4 bytes), the length of the payload (32 bits), and the payload.
//! 3. The footer (16 bytes, at the end of the file): the length of the extension block
//!    from the first byte of [`START`] to the end of the file (32 bits), the CRC-32 (ISO
//!    HDLC, as in zip and PNG) of the header and the chunks (32 bits), and [`END`]
//!    (8 bytes).
//!
//! A reader finds the block from the end of the file: [`END`], then the length.
//!
//! Rules to add data to the format:
//! - Put new data in a chunk with a new [`ChunkId`]. Do not change the version for this.
//! - A reader skips the chunks that it does not know.
//! - A chunk id comes one time only in a block. A reader uses the first chunk of an id.
//! - Change [`VERSION`] only when the header, the chunk layout or the footer changes. A
//!   reader does not read a block of a version that it does not know.
//!
//! The chunks of version 1:
//! - [`ChunkId::JOURNAL`]: the journal of the front end, as UTF-8 text (format
//!   `DA-JOURNAL 1`, see `da_frontend::Play::journal_text`).
//! - [`ChunkId::WORLD_SIZE`]: the world size of New game (16 bits). The original does not write
//!   it in its world file.

use std::fmt;

use crate::bytes::{read_u16_le, read_u32_le};

/// The first 8 bytes of the extension block.
pub const START: &[u8; 8] = b"DASAVEXT";
/// The last 8 bytes of a world file with an extension block.
pub const END: &[u8; 8] = b"DASAVEND";
/// The version of the block layout that this module reads and writes.
pub const VERSION: u16 = 1;

const HEADER_LENGTH: usize = START.len() + 2;
const CHUNK_HEAD_LENGTH: usize = 8;
const FOOTER_LENGTH: usize = 8 + END.len();

/// The 4-byte name of a chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChunkId(pub [u8; 4]);

impl ChunkId {
    /// The journal, as UTF-8 text.
    pub const JOURNAL: Self = Self(*b"JRNL");
    /// The world size of New game, 16 bits.
    pub const WORLD_SIZE: Self = Self(*b"SIZE");
}

impl fmt::Display for ChunkId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf8_lossy(&self.0))
    }
}

/// The chunks of an extension block, in file order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extension {
    chunks: Vec<(ChunkId, Vec<u8>)>,
}

impl Extension {
    /// Sets the payload of the chunk `id`. A chunk with the same id gets the new payload.
    pub fn set(&mut self, id: ChunkId, payload: Vec<u8>) {
        match self.chunks.iter_mut().find(|(known, _)| *known == id) {
            Some((_, old)) => *old = payload,
            None => self.chunks.push((id, payload)),
        }
    }

    /// The payload of the first chunk `id`.
    #[must_use]
    pub fn get(&self, id: ChunkId) -> Option<&[u8]> {
        self.chunks
            .iter()
            .find(|(known, _)| *known == id)
            .map(|(_, payload)| payload.as_slice())
    }

    /// All the chunks, in file order. This includes the chunks that this version does not
    /// know.
    pub fn chunks(&self) -> impl Iterator<Item = (ChunkId, &[u8])> {
        self.chunks
            .iter()
            .map(|(id, payload)| (*id, payload.as_slice()))
    }

    /// The world file `original` with this extension block after it. `None` when a part
    /// is longer than a 32-bit length can hold.
    #[must_use]
    pub fn to_file(&self, original: &[u8]) -> Option<Vec<u8>> {
        let mut block = START.to_vec();
        block.extend_from_slice(&VERSION.to_le_bytes());
        for (id, payload) in &self.chunks {
            block.extend_from_slice(&id.0);
            block.extend_from_slice(&u32::try_from(payload.len()).ok()?.to_le_bytes());
            block.extend_from_slice(payload);
        }
        let checksum = crc32(&block);
        let length = u32::try_from(block.len() + FOOTER_LENGTH).ok()?;
        let mut file = original.to_vec();
        file.extend_from_slice(&block);
        file.extend_from_slice(&length.to_le_bytes());
        file.extend_from_slice(&checksum.to_le_bytes());
        file.extend_from_slice(END);
        Some(file)
    }
}

/// Why an extension block is not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionError {
    /// The length in the footer is too small or larger than the file.
    BadLength,
    /// The block does not start with [`START`].
    NoStart,
    /// The block has a version that this module does not know.
    UnknownVersion(u16),
    /// The CRC-32 in the footer is not the CRC-32 of the block.
    BadChecksum,
    /// The chunk at this position in the block goes past the footer.
    ChunkTooLong { offset: usize },
}

impl fmt::Display for ExtensionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadLength => write!(f, "the length of the extension block is not valid"),
            Self::NoStart => write!(f, "the extension block has no start mark"),
            Self::UnknownVersion(version) => {
                write!(f, "the extension block has the unknown version {version}")
            }
            Self::BadChecksum => write!(f, "the checksum of the extension block is not correct"),
            Self::ChunkTooLong { offset } => {
                write!(f, "the chunk at {offset} goes past the extension block")
            }
        }
    }
}

impl std::error::Error for ExtensionError {}

/// A world file, split into its parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split<'a> {
    /// The bytes for the world file reader of the original format. Without a valid
    /// extension block, this is all the file: the reader reads only its fields, as the
    /// original does.
    pub original: &'a [u8],
    /// `Ok(None)` for a file with no [`END`] at its end, for example a world file of the
    /// original game.
    pub extension: Result<Option<Extension>, ExtensionError>,
}

/// Splits a world file into the world file of the original and the extension block.
#[must_use]
pub fn split(file: &[u8]) -> Split<'_> {
    match find_block(file) {
        Ok(Some((start, extension))) => Split {
            original: &file[..start],
            extension: Ok(Some(extension)),
        },
        other => Split {
            original: file,
            extension: other.map(|_| None),
        },
    }
}

/// The start of the block in `file` and its chunks.
fn find_block(file: &[u8]) -> Result<Option<(usize, Extension)>, ExtensionError> {
    if !file.ends_with(END) || file.len() < FOOTER_LENGTH {
        return Ok(None);
    }
    let footer = file.len() - FOOTER_LENGTH;
    let length = read_u32_le(file, footer).ok_or(ExtensionError::BadLength)?;
    let checksum = read_u32_le(file, footer + 4).ok_or(ExtensionError::BadLength)?;
    let start = usize::try_from(length)
        .ok()
        .and_then(|length| file.len().checked_sub(length))
        .filter(|&start| start + HEADER_LENGTH + FOOTER_LENGTH <= file.len())
        .ok_or(ExtensionError::BadLength)?;
    let block = &file[start..footer];
    if !block.starts_with(START) {
        return Err(ExtensionError::NoStart);
    }
    let version = read_u16_le(block, START.len()).ok_or(ExtensionError::BadLength)?;
    if version != VERSION {
        return Err(ExtensionError::UnknownVersion(version));
    }
    if crc32(block) != checksum {
        return Err(ExtensionError::BadChecksum);
    }
    let mut chunks = Vec::new();
    let mut offset = HEADER_LENGTH;
    while offset < block.len() {
        let too_long = ExtensionError::ChunkTooLong { offset };
        let id = block
            .get(offset..)
            .and_then(<[u8]>::first_chunk::<4>)
            .ok_or(too_long)?;
        let length = read_u32_le(block, offset + 4).ok_or(too_long)?;
        let payload_start = offset + CHUNK_HEAD_LENGTH;
        let payload = usize::try_from(length)
            .ok()
            .and_then(|length| block.get(payload_start..payload_start.checked_add(length)?))
            .ok_or(too_long)?;
        chunks.push((ChunkId(*id), payload.to_vec()));
        offset = payload_start + payload.len();
    }
    Ok(Some((start, Extension { chunks })))
}

/// CRC-32/ISO-HDLC: polynomial `0x04C11DB7` in reflected order, start and final XOR
/// `0xFFFFFFFF`.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGINAL: &[u8] = b"INDYSAV44 and the fields of the original";

    fn journal() -> Extension {
        let mut extension = Extension::default();
        extension.set(ChunkId::JOURNAL, b"DA-JOURNAL 1\n".to_vec());
        extension
    }

    #[test]
    fn the_checksum_is_crc_32_iso_hdlc() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn a_file_with_a_block_gives_the_original_bytes_and_the_chunks_again() {
        let file = journal().to_file(ORIGINAL).unwrap();
        assert!(file.starts_with(ORIGINAL));
        assert!(file.ends_with(END));
        let split = split(&file);
        assert_eq!(split.original, ORIGINAL);
        assert_eq!(split.extension, Ok(Some(journal())));
    }

    #[test]
    fn a_block_with_no_chunks_is_valid() {
        let file = Extension::default().to_file(ORIGINAL).unwrap();
        assert_eq!(file.len(), ORIGINAL.len() + HEADER_LENGTH + FOOTER_LENGTH);
        let split = split(&file);
        assert_eq!(split.original, ORIGINAL);
        assert_eq!(split.extension, Ok(Some(Extension::default())));
    }

    #[test]
    fn a_file_without_a_block_is_all_original() {
        let split = split(ORIGINAL);
        assert_eq!(split.original, ORIGINAL);
        assert_eq!(split.extension, Ok(None));
        assert_eq!(super::split(b"").extension, Ok(None));
        assert_eq!(super::split(END).extension, Ok(None));
    }

    #[test]
    fn a_reader_skips_the_chunks_that_it_does_not_know() {
        let mut extension = Extension::default();
        extension.set(ChunkId(*b"NEW1"), vec![1, 2, 3]);
        extension.set(ChunkId::JOURNAL, b"text".to_vec());
        extension.set(ChunkId(*b"NEW2"), Vec::new());
        let file = extension.to_file(ORIGINAL).unwrap();
        let read = split(&file).extension.unwrap().unwrap();
        assert_eq!(read.get(ChunkId::JOURNAL), Some(b"text".as_slice()));
        let ids: Vec<ChunkId> = read.chunks().map(|(id, _)| id).collect();
        assert_eq!(
            ids,
            [ChunkId(*b"NEW1"), ChunkId::JOURNAL, ChunkId(*b"NEW2")]
        );
    }

    #[test]
    fn set_replaces_the_payload_of_a_chunk() {
        let mut extension = journal();
        extension.set(ChunkId::JOURNAL, b"new".to_vec());
        assert_eq!(extension.chunks().count(), 1);
        assert_eq!(extension.get(ChunkId::JOURNAL), Some(b"new".as_slice()));
    }

    #[test]
    fn a_damaged_block_gives_all_the_file_as_original_and_an_error() {
        let file = journal().to_file(ORIGINAL).unwrap();
        let footer = file.len() - FOOTER_LENGTH;
        let start = ORIGINAL.len();
        let changed = |at: usize, value: u8| {
            let mut copy = file.clone();
            copy[at] = value;
            copy
        };
        let cases = [
            (changed(footer - 1, b'X'), ExtensionError::BadChecksum),
            (changed(start, b'X'), ExtensionError::NoStart),
            (
                changed(start + START.len(), 9),
                ExtensionError::UnknownVersion(9),
            ),
            (changed(footer + 3, 0x7F), ExtensionError::BadLength),
            (changed(footer, 0), ExtensionError::BadLength),
        ];
        for (damaged, error) in cases {
            let split = split(&damaged);
            assert_eq!(split.original, damaged.as_slice());
            assert_eq!(split.extension, Err(error));
        }
    }

    #[test]
    fn a_chunk_longer_than_the_block_is_an_error() {
        let mut block = START.to_vec();
        block.extend_from_slice(&VERSION.to_le_bytes());
        block.extend_from_slice(b"JRNL");
        block.extend_from_slice(&100_u32.to_le_bytes());
        block.extend_from_slice(b"short");
        let mut file = ORIGINAL.to_vec();
        file.extend_from_slice(&block);
        let length = u32::try_from(block.len() + FOOTER_LENGTH).unwrap();
        file.extend_from_slice(&length.to_le_bytes());
        file.extend_from_slice(&crc32(&block).to_le_bytes());
        file.extend_from_slice(END);
        assert_eq!(
            split(&file).extension,
            Err(ExtensionError::ChunkTooLong {
                offset: HEADER_LENGTH
            })
        );
    }
}
