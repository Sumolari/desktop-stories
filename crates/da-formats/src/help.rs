//! `WinHelp` 3.1 help files (`.HLP`), as far as the help of the game needs them: the topics
//! with their text, the jumps between topics, and the pictures. The layout
//! is the one of "The Windows Help file format" by Manfred Winterhoff (the base of the
//! `helpdeco` program); the parts that the help of the game uses were checked against its
//! bytes.
//!
//! - The file starts with the magic `0x00035F3F` and the offset of the directory. Each
//!   internal file starts with a 9-byte header: reserved size, used size, flags.
//! - The directory, `|CONTEXT` and the other indexes are B+ trees (magic `0x293B`).
//! - `|SYSTEM` gives the version (3.1 is 1.21) and the title. With flags 0 the topic text
//!   is not compressed, which is the only form that this module reads.
//! - `|TOPIC` is a chain of records in blocks of 4096 bytes; each block starts with a
//!   12-byte header. A record position is `block × 0x4000 + offset in the block`. A
//!   record of type 2 starts a topic; a record of type `0x20` holds text: format data
//!   (paragraph data and commands up to `0xFF`) and the texts, one zero-ended text before
//!   each command.
//! - A topic offset (the target of a jump, through `|CONTEXT`) is `block × 0x8000` plus
//!   the lengths of the texts of the records that start in that block before the topic.
//! - A picture command names the internal file `|bm<number>` (see `picture_file`). The
//!   help of the game has 16 of them, each with one DIB of 24 bits, packed with runs or
//!   not packed; the sizes of all 16 agree with the layout.

use std::collections::BTreeMap;
use std::fmt;

use crate::bytes::{read_u16_le, read_u32_le};
use crate::text::decode_windows_1252;

const MAGIC: u32 = 0x0003_5F3F;
const BTREE_MAGIC: u16 = 0x293B;
const SYSTEM_MAGIC: u16 = 0x036C;
const FILE_HEADER_LEN: usize = 9;
const BTREE_HEADER_LEN: usize = 38;
const LEAF_HEADER_LEN: usize = 8;
const SYSTEM_HEADER_LEN: usize = 12;
const SYSTEM_TITLE: u16 = 1;
const TOPIC_BLOCK_LEN: usize = 4096;
const TOPIC_BLOCK_HEADER_LEN: usize = 12;
const TOPIC_LINK_LEN: usize = 21;
const TOPIC_HEADER: u8 = 2;
const TEXT: u8 = 0x20;

/// The topic, picture and text parts of a help file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Help {
    pub title: String,
    pub topics: Vec<Topic>,
    /// The pictures of the internal files `|bm<number>`, by number.
    pub pictures: BTreeMap<u16, Picture>,
}

/// A picture of the help, in rows from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 3]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topic {
    pub title: String,
    pub paragraphs: Vec<Paragraph>,
}

/// The parts of a paragraph, in order.
pub type Paragraph = Vec<Span>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    Text(String),
    /// A hotspot: a jump (or with `popup`, a popup) to the topic with this index of
    /// [`Help::topics`]. `None` when `|CONTEXT` has no topic for the hotspot.
    Link {
        text: String,
        topic: Option<usize>,
        popup: bool,
    },
    /// The picture of the internal file `|bm<number>`.
    Picture(u16),
    LineBreak,
    Tab,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotHelp,
    Truncated {
        what: &'static str,
        offset: usize,
    },
    MissingFile(&'static str),
    Unsupported(String),
    /// An error in the `|TOPIC` record at this position.
    InRecord {
        position: usize,
        error: Box<Error>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotHelp => write!(f, "not a WinHelp file"),
            Self::Truncated { what, offset } => write!(f, "{what} ends early at {offset:#x}"),
            Self::MissingFile(name) => write!(f, "no internal file {name}"),
            Self::Unsupported(what) => write!(f, "not supported: {what}"),
            Self::InRecord { position, error } => write!(f, "topic record {position:#x}: {error}"),
        }
    }
}

impl std::error::Error for Error {}

/// Reads a help file (not packed).
///
/// # Errors
/// Returns an error when the file is not a `WinHelp` file, ends too early, or uses a part
/// of the format that this module does not read (compression, tables, unknown commands).
pub fn read(data: &[u8]) -> Result<Help, Error> {
    let files = internal_files(data)?;
    let file = |name: &'static str| files.get(name).copied().ok_or(Error::MissingFile(name));
    let title = system_title(file("|SYSTEM")?)?;
    let contexts = contexts(file("|CONTEXT")?)?;
    let records = records(file("|TOPIC")?)?;

    let mut topics = Vec::new();
    let mut offsets = BTreeMap::new();
    for record in &records {
        if record.kind == TOPIC_HEADER {
            offsets.insert(record.offset, topics.len());
            let title = record.texts.split(|byte| *byte == 0).next().unwrap_or(&[]);
            topics.push(Topic {
                title: decode_windows_1252(title),
                paragraphs: Vec::new(),
            });
        }
    }
    let topic_of = |hash: u32| {
        let offset = contexts.get(&hash)?;
        offsets
            .range(..=offset)
            .next_back()
            .map(|(_, topic)| *topic)
    };
    let mut topic = None;
    for record in &records {
        match record.kind {
            TOPIC_HEADER => topic = Some(topic.map_or(0, |index| index + 1)),
            TEXT => {
                let index = topic
                    .ok_or_else(|| Error::Unsupported("text before the first topic".to_owned()))?;
                let paragraphs =
                    text_record(record, &topic_of).map_err(|error| Error::InRecord {
                        position: record.position,
                        error: Box::new(error),
                    })?;
                topics[index].paragraphs.extend(paragraphs);
            }
            kind => return Err(Error::Unsupported(format!("topic record type {kind:#x}"))),
        }
    }
    Ok(Help {
        title,
        topics,
        pictures: pictures(&files)?,
    })
}

/// The internal files of a help file, by name, without their file headers.
fn internal_files(data: &[u8]) -> Result<BTreeMap<String, &[u8]>, Error> {
    if read_u32_le(data, 0) != Some(MAGIC) {
        return Err(Error::NotHelp);
    }
    let directory = internal_file(data, long(data, 4, "header")?, "directory")?;
    let mut files = BTreeMap::new();
    for (count, entries) in leaves(directory, "directory")? {
        let mut offset = 0;
        for _ in 0..count {
            let name = zero_text(entries, &mut offset, "directory")?;
            let start = long(entries, offset, "directory")?;
            offset += 4;
            files.insert(name, internal_file(data, start, "internal file")?);
        }
    }
    Ok(files)
}

fn internal_file<'a>(data: &'a [u8], start: usize, what: &'static str) -> Result<&'a [u8], Error> {
    let used = long(data, start + 4, what)?;
    let first = start + FILE_HEADER_LEN;
    data.get(first..first + used).ok_or(Error::Truncated {
        what,
        offset: start,
    })
}

/// The leaf pages of a B+ tree, in key order: the count of entries and their bytes.
fn leaves<'a>(tree: &'a [u8], what: &'static str) -> Result<Vec<(usize, &'a [u8])>, Error> {
    let word =
        |data: &[u8], offset| read_u16_le(data, offset).ok_or(Error::Truncated { what, offset });
    if word(tree, 0)? != BTREE_MAGIC {
        return Err(Error::Unsupported(format!("{what}: not a B+ tree")));
    }
    let page_size = usize::from(word(tree, 4)?);
    let page_count = usize::from(word(tree, 30)?);
    let page = |number: u16| {
        let start = BTREE_HEADER_LEN + usize::from(number) * page_size;
        tree.get(start..start + page_size).ok_or(Error::Truncated {
            what,
            offset: start,
        })
    };
    // An index page holds its first child in the place of the previous page of a leaf.
    let mut number = word(tree, 26)?;
    for _ in 1..word(tree, 32)? {
        number = word(page(number)?, 4)?;
    }
    let mut pages = Vec::new();
    // The last leaf has -1 as its next page.
    while number != u16::MAX {
        if pages.len() == page_count {
            return Err(Error::Unsupported(format!("{what}: a loop of pages")));
        }
        let leaf = page(number)?;
        pages.push((usize::from(word(leaf, 2)?), &leaf[LEAF_HEADER_LEN..]));
        number = word(leaf, 6)?;
    }
    Ok(pages)
}

fn system_title(system: &[u8]) -> Result<String, Error> {
    let what = "|SYSTEM";
    let word = |offset| read_u16_le(system, offset).ok_or(Error::Truncated { what, offset });
    if word(0)? != SYSTEM_MAGIC {
        return Err(Error::NotHelp);
    }
    let (minor, flags) = (word(2)?, word(10)?);
    if minor <= 16 || flags != 0 {
        return Err(Error::Unsupported(format!(
            "version 1.{minor} with flags {flags:#x}"
        )));
    }
    let mut offset = SYSTEM_HEADER_LEN;
    while offset < system.len() {
        let (kind, len) = (word(offset)?, usize::from(word(offset + 2)?));
        let mut start = offset + 4;
        if kind == SYSTEM_TITLE {
            return zero_text(system, &mut start, what);
        }
        offset = start + len;
    }
    Ok(String::new())
}

/// The topic offsets of `|CONTEXT`, by context hash.
fn contexts(tree: &[u8]) -> Result<BTreeMap<u32, usize>, Error> {
    let mut contexts = BTreeMap::new();
    for (count, entries) in leaves(tree, "|CONTEXT")? {
        for index in 0..count {
            let hash = read_u32_le(entries, index * 8).ok_or(Error::Truncated {
                what: "|CONTEXT",
                offset: index * 8,
            })?;
            contexts.insert(hash, long(entries, index * 8 + 4, "|CONTEXT")?);
        }
    }
    Ok(contexts)
}

/// A record of `|TOPIC`, with its topic offset.
struct Record {
    position: usize,
    kind: u8,
    offset: usize,
    format: Vec<u8>,
    texts: Vec<u8>,
}

fn records(topic: &[u8]) -> Result<Vec<Record>, Error> {
    let what = "|TOPIC";
    let data_len = TOPIC_BLOCK_LEN - TOPIC_BLOCK_HEADER_LEN;
    let stream: Vec<u8> = topic
        .chunks(TOPIC_BLOCK_LEN)
        .flat_map(|block| {
            block
                .get(TOPIC_BLOCK_HEADER_LEN..)
                .unwrap_or(&[])
                .iter()
                .copied()
        })
        .collect();
    let block_of = |position: usize| position >> 14;
    let index_of = |position: usize| {
        (block_of(position) * data_len + (position & 0x3FFF)).checked_sub(TOPIC_BLOCK_HEADER_LEN)
    };
    let mut records = Vec::new();
    let mut position = long(topic, 4, what)?;
    let (mut block, mut count) = (0, 0);
    while position != u32::MAX as usize {
        if records.len() > stream.len() / TOPIC_LINK_LEN {
            return Err(Error::Unsupported("a loop of topic records".to_owned()));
        }
        let at = index_of(position).ok_or(Error::Truncated {
            what,
            offset: position,
        })?;
        let size = long(&stream, at, what)?;
        let next = long(&stream, at + 12, what)?;
        let format_len = long(&stream, at + 16, what)?;
        let kind = *stream
            .get(at + 20)
            .ok_or(Error::Truncated { what, offset: at })?;
        let part = |range: std::ops::Range<usize>| {
            stream
                .get(range)
                .map(<[u8]>::to_vec)
                .ok_or(Error::Truncated { what, offset: at })
        };
        let format = part(at + TOPIC_LINK_LEN..at + format_len)?;
        let texts = part(at + format_len..at + size)?;
        if block_of(position) != block {
            (block, count) = (block_of(position), 0);
        }
        let offset = (block << 15) + count;
        if kind == TEXT {
            count += texts.len();
        }
        records.push(Record {
            position,
            kind,
            offset,
            format,
            texts,
        });
        position = next;
    }
    Ok(records)
}

/// Reads the numbers of the format data of a text record.
struct Format<'a> {
    data: &'a [u8],
    offset: usize,
}

impl Format<'_> {
    fn truncated(&self) -> Error {
        Error::Truncated {
            what: "text record",
            offset: self.offset,
        }
    }

    fn byte(&mut self) -> Result<u8, Error> {
        let byte = *self.data.get(self.offset).ok_or_else(|| self.truncated())?;
        self.offset += 1;
        Ok(byte)
    }

    fn word(&mut self) -> Result<u16, Error> {
        let word = read_u16_le(self.data, self.offset).ok_or_else(|| self.truncated())?;
        self.offset += 2;
        Ok(word)
    }

    fn long(&mut self) -> Result<u32, Error> {
        let long = read_u32_le(self.data, self.offset).ok_or_else(|| self.truncated())?;
        self.offset += 4;
        Ok(long)
    }

    fn skip(&mut self, count: usize) -> Result<(), Error> {
        if self.offset + count > self.data.len() {
            return Err(self.truncated());
        }
        self.offset += count;
        Ok(())
    }

    fn low_bit(&self) -> Result<bool, Error> {
        let first = *self.data.get(self.offset).ok_or_else(|| self.truncated())?;
        Ok(first & 1 != 0)
    }

    /// A compressed word: one byte when its lowest bit is 0, else two; the value is half.
    fn compressed_word(&mut self) -> Result<u16, Error> {
        if self.low_bit()? {
            Ok(self.word()? >> 1)
        } else {
            Ok(u16::from(self.byte()? >> 1))
        }
    }

    /// A compressed word with a bias: half the value less `0x40` (one byte) or less `0x4000`
    /// (two bytes).
    fn compressed_signed_word(&mut self) -> Result<i16, Error> {
        let (value, bias) = if self.low_bit()? {
            (self.word()? >> 1, 0x4000)
        } else {
            (u16::from(self.byte()? >> 1), 0x40)
        };
        Ok(value.cast_signed() - bias)
    }

    /// A compressed long: two bytes when the lowest bit is 0, else four; the value is half.
    fn compressed_long(&mut self) -> Result<u32, Error> {
        if self.low_bit()? {
            Ok(self.long()? >> 1)
        } else {
            Ok(u32::from(self.word()? >> 1))
        }
    }

    /// A compressed long with a bias: half the value less `0x4000` (two bytes) or less
    /// `0x4000_0000` (four bytes).
    fn compressed_signed_long(&mut self) -> Result<i32, Error> {
        let (value, bias) = if self.low_bit()? {
            (self.long()? >> 1, 0x4000_0000)
        } else {
            (u32::from(self.word()? >> 1), 0x4000)
        };
        Ok(value.cast_signed() - bias)
    }
}

const PARAGRAPH_LONG: u16 = 0x0001;
const PARAGRAPH_SPACINGS: [u16; 6] = [0x0002, 0x0004, 0x0008, 0x0010, 0x0020, 0x0040];
const PARAGRAPH_BORDER: u16 = 0x0100;
const PARAGRAPH_BORDER_LEN: usize = 3;
const PARAGRAPH_TABS: u16 = 0x0200;
const TAB_TYPE_FOLLOWS: u16 = 0x4000;

const FONT: u8 = 0x80;
const FONT_LEN: usize = 2;
const LINE_BREAK: u8 = 0x81;
const PARAGRAPH_END: u8 = 0x82;
const TAB: u8 = 0x83;
const PICTURES: [u8; 3] = [0x86, 0x87, 0x88];
const PICTURE_WITH_HOTSPOTS: u8 = 0x22;
const HOTSPOT_END: u8 = 0x89;
const NON_BREAKING_SPACE: u8 = 0x8B;
const NON_BREAKING_HYPHEN: u8 = 0x8C;
const JUMPS: [u8; 2] = [0xE3, 0xE7];
const POPUPS: [u8; 2] = [0xE2, 0xE6];
const END: u8 = 0xFF;

/// The paragraph data before the commands: a size, the length of the texts, a byte, a
/// biased word, an id, the bits that tell which values follow, and those values.
fn skip_paragraph_data(format: &mut Format<'_>) -> Result<(), Error> {
    format.compressed_signed_long()?;
    format.compressed_word()?;
    format.byte()?;
    format.compressed_signed_word()?;
    format.word()?;
    let bits = format.word()?;
    if bits & PARAGRAPH_LONG != 0 {
        format.compressed_long()?;
    }
    for spacing in PARAGRAPH_SPACINGS {
        if bits & spacing != 0 {
            format.compressed_signed_word()?;
        }
    }
    if bits & PARAGRAPH_BORDER != 0 {
        format.skip(PARAGRAPH_BORDER_LEN)?;
    }
    if bits & PARAGRAPH_TABS != 0 {
        for _ in 0..format.compressed_signed_word()? {
            if format.compressed_word()? & TAB_TYPE_FOLLOWS != 0 {
                format.compressed_word()?;
            }
        }
    }
    Ok(())
}

/// The paragraphs of a text record (type `0x20`).
fn text_record(
    record: &Record,
    topic_of: &impl Fn(u32) -> Option<usize>,
) -> Result<Vec<Paragraph>, Error> {
    let mut format = Format {
        data: &record.format,
        offset: 0,
    };
    skip_paragraph_data(&mut format)?;
    let mut texts = record
        .texts
        .split(|byte| *byte == 0)
        .map(decode_windows_1252);
    let mut paragraphs = Vec::new();
    let mut paragraph = Vec::new();
    let mut link: Option<(String, Option<usize>, bool)> = None;
    loop {
        let text = texts.next().unwrap_or_default();
        match &mut link {
            Some((link_text, _, _)) => link_text.push_str(&text),
            None if !text.is_empty() => push_text(&mut paragraph, &text),
            None => {}
        }
        let command = format.byte()?;
        match command {
            FONT => format.skip(FONT_LEN)?,
            LINE_BREAK => paragraph.push(Span::LineBreak),
            PARAGRAPH_END => paragraphs.push(std::mem::take(&mut paragraph)),
            TAB => paragraph.push(Span::Tab),
            NON_BREAKING_SPACE => push_text(&mut paragraph, "\u{A0}"),
            NON_BREAKING_HYPHEN => push_text(&mut paragraph, "\u{2011}"),
            HOTSPOT_END => {
                if let Some((text, topic, popup)) = link.take() {
                    paragraph.push(Span::Link { text, topic, popup });
                }
            }
            END => break,
            _ if PICTURES.contains(&command) => {
                paragraph.push(Span::Picture(picture(&mut format)?));
            }
            _ if JUMPS.contains(&command) || POPUPS.contains(&command) => {
                let hash = format.long()?;
                link = Some((String::new(), topic_of(hash), POPUPS.contains(&command)));
            }
            _ => {
                return Err(Error::Unsupported(format!("format command {command:#04x}")));
            }
        }
    }
    if format.offset != format.data.len() || texts.next().is_some_and(|rest| !rest.is_empty()) {
        return Err(Error::Unsupported(
            "a text record with more data after its end".to_owned(),
        ));
    }
    if !paragraph.is_empty() {
        paragraphs.push(paragraph);
    }
    Ok(paragraphs)
}

/// A picture command: its type, its size, for type `0x22` a count, then `size` bytes that
/// end with the number of the picture.
fn picture(format: &mut Format<'_>) -> Result<u16, Error> {
    let kind = format.byte()?;
    let size = usize::try_from(format.compressed_signed_long()?)
        .map_err(|_| Error::Unsupported("a picture with a negative size".to_owned()))?;
    if kind == PICTURE_WITH_HOTSPOTS {
        format.compressed_word()?;
    }
    let start = format.offset;
    format.skip(size)?;
    let number_at = (start + size)
        .checked_sub(2)
        .ok_or_else(|| format.truncated())?;
    read_u16_le(format.data, number_at).ok_or_else(|| format.truncated())
}

fn push_text(paragraph: &mut Paragraph, text: &str) {
    if let Some(Span::Text(last)) = paragraph.last_mut() {
        last.push_str(text);
    } else {
        paragraph.push(Span::Text(text.to_owned()));
    }
}

const PICTURE_FILE_MAGIC: u16 = 0x706C;
const PICTURE_FILE_PREFIX: &str = "|bm";
const DIB: u8 = 6;
const NOT_PACKED: u8 = 0;
const RUN_LENGTH: u8 = 1;
const TRUE_COLOR_BITS: u16 = 24;
const PALETTE_BITS: [u16; 3] = [1, 4, 8];
/// The bytes of a color of the palette: blue, green, red and a zero.
const PALETTE_ENTRY: usize = 4;
const RUN_COPIES: u8 = 0x80;

/// The pictures of the internal files `|bm<number>`, by number.
fn pictures(files: &BTreeMap<String, &[u8]>) -> Result<BTreeMap<u16, Picture>, Error> {
    let mut pictures = BTreeMap::new();
    for (name, data) in files {
        if let Some(number) = name
            .strip_prefix(PICTURE_FILE_PREFIX)
            .and_then(|number| number.parse().ok())
        {
            pictures.insert(number, picture_file(data)?);
        }
    }
    Ok(pictures)
}

/// The first picture of a picture file: the magic, the picture count, the offset of each
/// picture; at the picture its kind, its packing, the resolution, the planes, the bits
/// of a pixel, the width, the height, the colors used and important, the packed size, the
/// hotspot size, the offset of the packed data from the picture start and the offset of
/// the hotspots; then the palette when a pixel has 8 bits or less. Only pictures of kind 6
/// (a DIB) are read.
fn picture_file(data: &[u8]) -> Result<Picture, Error> {
    if read_u16_le(data, 0) != Some(PICTURE_FILE_MAGIC) {
        return Err(Error::Unsupported(
            "a picture file without the magic".to_owned(),
        ));
    }
    let start = long(data, 4, "picture file")?;
    let mut format = Format {
        data,
        offset: start,
    };
    let (kind, packing) = (format.byte()?, format.byte()?);
    let _resolution = (format.compressed_long()?, format.compressed_long()?);
    let _planes = format.compressed_word()?;
    let bits = format.compressed_word()?;
    if kind != DIB || !(bits == TRUE_COLOR_BITS || PALETTE_BITS.contains(&bits)) {
        return Err(Error::Unsupported(format!(
            "a picture of kind {kind} with {bits} bits"
        )));
    }
    let width = format.compressed_long()? as usize;
    let height = format.compressed_long()? as usize;
    let colors_used = format.compressed_long()? as usize;
    let _colors_important = format.compressed_long()?;
    let packed_size = format.compressed_long()? as usize;
    let _hotspot_size = format.compressed_long()?;
    let data_start = start + format.long()? as usize;
    let _hotspot_start = format.long()?;
    let palette = if bits == TRUE_COLOR_BITS {
        Vec::new()
    } else {
        let count = match colors_used {
            0 => 1 << bits,
            count => count,
        };
        let from = format.offset;
        format.skip(count * PALETTE_ENTRY)?;
        data[from..format.offset]
            .as_chunks::<PALETTE_ENTRY>()
            .0
            .iter()
            .map(|&[blue, green, red, _]| [red, green, blue])
            .collect()
    };
    let packed = data
        .get(data_start..data_start + packed_size)
        .ok_or(Error::Truncated {
            what: "picture",
            offset: data_start,
        })?;
    let bytes = match packing {
        NOT_PACKED => packed.to_vec(),
        RUN_LENGTH => unpack_runs(packed),
        _ => return Err(Error::Unsupported(format!("picture packing {packing}"))),
    };
    let row_len = (width * usize::from(bits)).div_ceil(8).next_multiple_of(4);
    if bytes.len() != row_len * height {
        return Err(Error::Unsupported(format!(
            "a picture of {} bytes for {width} × {height} pixels",
            bytes.len()
        )));
    }
    let pixels = bytes
        .chunks_exact(row_len)
        .take(height)
        .rev()
        .flat_map(|row| (0..width).map(|x| pixel(row, x, bits, &palette)))
        .collect();
    Ok(Picture {
        width,
        height,
        pixels,
    })
}

/// The color of the pixel `x` of `row`. A number that the palette does not have is black.
fn pixel(row: &[u8], x: usize, bits: u16, palette: &[[u8; 3]]) -> [u8; 3] {
    if bits == TRUE_COLOR_BITS {
        let [blue, green, red] = row.as_chunks::<3>().0[x];
        return [red, green, blue];
    }
    let bits = usize::from(bits);
    let per_byte = 8 / bits;
    let shift = (per_byte - 1 - x % per_byte) * bits;
    let index = usize::from(row[x / per_byte] >> shift) & ((1 << bits) - 1);
    palette.get(index).copied().unwrap_or_default()
}

/// Run-length packing: a byte `n` with bit 7 set is followed by `n & 0x7F` bytes to copy,
/// else by one byte to repeat `n` times.
fn unpack_runs(packed: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut rest = packed;
    while let Some((&count, after)) = rest.split_first() {
        if count & RUN_COPIES == 0 {
            let Some((&byte, after)) = after.split_first() else {
                break;
            };
            bytes.extend(std::iter::repeat_n(byte, usize::from(count)));
            rest = after;
        } else {
            let length = usize::from(count & !RUN_COPIES).min(after.len());
            bytes.extend_from_slice(&after[..length]);
            rest = &after[length..];
        }
    }
    bytes
}

fn long(data: &[u8], offset: usize, what: &'static str) -> Result<usize, Error> {
    read_u32_le(data, offset)
        .map(|value| value as usize)
        .ok_or(Error::Truncated { what, offset })
}

/// A text that ends with a zero byte, in Windows-1252.
fn zero_text(data: &[u8], offset: &mut usize, what: &'static str) -> Result<String, Error> {
    let rest = data.get(*offset..).ok_or(Error::Truncated {
        what,
        offset: *offset,
    })?;
    let end = rest
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(Error::Truncated {
            what,
            offset: *offset,
        })?;
    *offset += end + 1;
    Ok(decode_windows_1252(&rest[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_without_the_magic_is_not_help() {
        assert_eq!(read(&[0; 16]), Err(Error::NotHelp));
    }

    #[test]
    fn pixels_of_a_palette_picture_start_at_the_high_bits() {
        let palette = [[1; 3], [2; 3], [3; 3]];
        let row = [0b0001_0010, 0b1000_0000, 0, 0];
        assert_eq!(pixel(&row, 0, 4, &palette), [2; 3]);
        assert_eq!(pixel(&row, 1, 4, &palette), [3; 3]);
        assert_eq!(pixel(&row, 2, 4, &palette), [0; 3]);
        assert_eq!(pixel(&row, 3, 1, &palette), [2; 3]);
        assert_eq!(pixel(&[2, 1, 0, 0], 1, 8, &palette), [2; 3]);
    }

    #[test]
    fn compressed_numbers_have_two_sizes() {
        let mut format = Format {
            data: &[0x1A, 0x69, 0x01, 0x16, 0x80, 0x19, 0x00, 0x00, 0x80],
            offset: 0,
        };
        assert_eq!(format.compressed_word().unwrap(), 13);
        assert_eq!(format.compressed_word().unwrap(), 180);
        assert_eq!(format.compressed_signed_long().unwrap(), 11);
        assert_eq!(format.compressed_long().unwrap(), 0x4000_000C);
    }
}
