//! Streams of game states: a header with the start state, then one [`Outcome`] (command,
//! events, full state) for each command. One schema (`proto/da/stream/v1/stream.proto`)
//! defines the stream, in two formats:
//!
//! - [`Format::JsonLines`]: one entry on each line, with the protobuf JSON mapping. People
//!   and tools such as `jq` can read it.
//! - [`Format::Protobuf`]: each entry as a protobuf message with its length before it as
//!   a varint (as `writeDelimitedTo` in other protobuf libraries). Smaller and faster.
//!
//! The `.proto` file lets programs in other languages read both formats.

mod convert;

/// The code that `prost` and `pbjson` make from the schemas. Its modules follow the
/// protobuf packages, because the code of one package refers to the other by them.
#[allow(clippy::all, clippy::pedantic, missing_docs)]
mod generated {
    pub mod da {
        pub mod stream {
            pub mod v1 {
                include!(concat!(env!("OUT_DIR"), "/da.stream.v1.rs"));
                include!(concat!(env!("OUT_DIR"), "/da.stream.v1.serde.rs"));
            }
        }
        pub mod control {
            pub mod v1 {
                include!(concat!(env!("OUT_DIR"), "/da.control.v1.rs"));
                include!(concat!(env!("OUT_DIR"), "/da.control.v1.serde.rs"));
            }
        }
    }
}

/// The messages of `proto/da/control/v1/control.proto`, for `da-cli serve`.
pub use generated::da::control::v1 as control;
/// The messages of `proto/da/stream/v1/stream.proto`.
pub use generated::da::stream::v1 as schema;

use std::fmt;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::str::FromStr;

use da_engine::{GameState, Outcome};
use prost::Message;
use serde::Serialize;
use serde::de::DeserializeOwned;

pub use convert::{
    DecodeError, command_from_schema, command_to_schema, event_from_schema, event_to_schema,
    outcome_from_schema, outcome_to_schema, state_from_schema, state_to_schema,
};

/// The version of the schema that this crate writes and reads.
pub const FORMAT_VERSION: u32 = 21;
/// A protobuf length is a varint of at most 10 bytes.
const MAX_VARINT_BYTES: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    JsonLines,
    Protobuf,
}

impl Format {
    /// The format for a file name: `.jsonl` for JSON Lines, `.binpb` or `.pb` for protobuf.
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Self> {
        path.extension()?.to_str()?.parse().ok()
    }
}

impl FromStr for Format {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "jsonl" | "json-lines" => Ok(Self::JsonLines),
            "binpb" | "pb" | "protobuf" => Ok(Self::Protobuf),
            _ => Err(format!(
                "unknown stream format {text:?}: use jsonl or protobuf"
            )),
        }
    }
}

/// Writes a stream: the header at once, then one outcome for each call to
/// [`Writer::write`].
#[derive(Debug)]
pub struct Writer<W: Write> {
    format: Format,
    output: W,
}

impl<W: Write> Writer<W> {
    /// # Errors
    /// Returns an error when the output fails.
    pub fn new(format: Format, output: W, start: &GameState) -> io::Result<Self> {
        let mut writer = Self { format, output };
        writer.write_entry(&schema::Entry {
            kind: Some(schema::entry::Kind::Header(schema::Header {
                format_version: FORMAT_VERSION,
                start: Some(state_to_schema(start)),
            })),
        })?;
        Ok(writer)
    }

    /// # Errors
    /// Returns an error when the output fails.
    pub fn write(&mut self, outcome: &Outcome) -> io::Result<()> {
        self.write_entry(&schema::Entry {
            kind: Some(schema::entry::Kind::Outcome(outcome_to_schema(outcome))),
        })
    }

    /// Flushes the output and gives it back.
    ///
    /// # Errors
    /// Returns an error when the output fails.
    pub fn finish(mut self) -> io::Result<W> {
        self.output.flush()?;
        Ok(self.output)
    }

    fn write_entry(&mut self, entry: &schema::Entry) -> io::Result<()> {
        write_message(self.format, &mut self.output, entry)
    }
}

#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    Json(serde_json::Error),
    Protobuf(prost::DecodeError),
    Schema(DecodeError),
    /// The stream has a different schema version.
    Version(u32),
    /// The stream does not start with a header.
    NoHeader,
    /// A header after the first entry.
    SecondHeader,
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Json(error) => write!(f, "bad JSON entry: {error}"),
            Self::Protobuf(error) => write!(f, "bad protobuf entry: {error}"),
            Self::Schema(error) => write!(f, "bad entry: {error}"),
            Self::Version(version) => write!(
                f,
                "stream format version {version}; this program reads version {FORMAT_VERSION}"
            ),
            Self::NoHeader => f.write_str("the stream does not start with a header"),
            Self::SecondHeader => f.write_str("a second header in the stream"),
        }
    }
}

impl std::error::Error for ReadError {}

impl From<io::Error> for ReadError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<DecodeError> for ReadError {
    fn from(error: DecodeError) -> Self {
        Self::Schema(error)
    }
}

/// Reads a stream: [`Reader::new`] reads the header, and the reader then gives each
/// outcome in order.
#[derive(Debug)]
pub struct Reader<R: BufRead> {
    format: Format,
    input: R,
    start: GameState,
}

impl<R: BufRead> Reader<R> {
    /// # Errors
    /// Returns an error when the input fails, or the header is missing or bad.
    pub fn new(format: Format, input: R) -> Result<Self, ReadError> {
        let mut input = input;
        let Some(schema::entry::Kind::Header(header)) =
            read_message::<schema::Entry>(format, &mut input)?.and_then(|entry| entry.kind)
        else {
            return Err(ReadError::NoHeader);
        };
        if header.format_version != FORMAT_VERSION {
            return Err(ReadError::Version(header.format_version));
        }
        let start = state_from_schema(header.start.ok_or(ReadError::NoHeader)?)?;
        Ok(Self {
            format,
            input,
            start,
        })
    }

    /// The start state of the header.
    #[must_use]
    pub fn start(&self) -> &GameState {
        &self.start
    }

    fn next_outcome(&mut self) -> Result<Option<Outcome>, ReadError> {
        let Some(entry) = read_message::<schema::Entry>(self.format, &mut self.input)? else {
            return Ok(None);
        };
        match entry.kind {
            Some(schema::entry::Kind::Outcome(outcome)) => Ok(Some(outcome_from_schema(outcome)?)),
            Some(schema::entry::Kind::Header(_)) => Err(ReadError::SecondHeader),
            None => Err(ReadError::Schema(DecodeError {
                field: "entry",
                problem: "missing",
            })),
        }
    }
}

impl<R: BufRead> Iterator for Reader<R> {
    type Item = Result<Outcome, ReadError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_outcome().transpose()
    }
}

/// Writes one message of a schema in `format`: a JSON line, or a protobuf message with
/// its length before it.
///
/// # Errors
/// Returns an error when the output fails.
pub fn write_message<M: Message + Serialize>(
    format: Format,
    output: &mut impl Write,
    message: &M,
) -> io::Result<()> {
    match format {
        Format::JsonLines => {
            serde_json::to_writer(&mut *output, message)?;
            output.write_all(b"\n")
        }
        Format::Protobuf => output.write_all(&message.encode_length_delimited_to_vec()),
    }
}

/// Reads the next message of a schema in `format`, as [`write_message`] writes it. Gives
/// `None` at the end of the input. Empty JSON lines are skipped.
///
/// # Errors
/// Returns an error when the input fails or the message is bad.
pub fn read_message<M: Message + Default + DeserializeOwned>(
    format: Format,
    input: &mut impl BufRead,
) -> Result<Option<M>, ReadError> {
    match format {
        Format::JsonLines => {
            let mut line = String::new();
            loop {
                line.clear();
                if input.read_line(&mut line)? == 0 {
                    return Ok(None);
                }
                if !line.trim().is_empty() {
                    return serde_json::from_str(&line)
                        .map(Some)
                        .map_err(ReadError::Json);
                }
            }
        }
        Format::Protobuf => {
            let Some(length) = read_varint(input)? else {
                return Ok(None);
            };
            let length = usize::try_from(length).map_err(|_| {
                ReadError::Io(io::Error::new(io::ErrorKind::InvalidData, "entry too long"))
            })?;
            let mut bytes = vec![0; length];
            input.read_exact(&mut bytes)?;
            M::decode(bytes.as_slice())
                .map(Some)
                .map_err(ReadError::Protobuf)
        }
    }
}

/// A varint, or `None` at the end of the input before its first byte.
fn read_varint(input: &mut impl BufRead) -> io::Result<Option<u64>> {
    let mut value: u64 = 0;
    for index in 0..MAX_VARINT_BYTES {
        let mut byte = [0];
        if input.read(&mut byte)? == 0 {
            return if index == 0 {
                Ok(None)
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            };
        }
        value |= u64::from(byte[0] & 0x7F) << (7 * index);
        if byte[0] & 0x80 == 0 {
            return Ok(Some(value));
        }
    }
    Err(io::Error::new(io::ErrorKind::InvalidData, "bad length"))
}

#[cfg(test)]
mod tests {
    use da_engine::{Buttons, Command, Message, Position, ScriptRun, Swing, Trigger, test_game};

    use prost::Message as _;

    use super::*;

    /// A run with ticks, a drop and states with optional parts set, so that most fields
    /// of the schema have a value.
    fn run() -> (GameState, Vec<Outcome>) {
        let game = test_game::game();
        let mut start = GameState::new(&game, 0, 7).unwrap();
        let changes = da_engine::ZoneChanges {
            hotspots: [(
                1,
                vec![da_formats::zone_extras::Hotspot {
                    kind: 0,
                    x: 1,
                    y: 2,
                    enabled: 1,
                    argument: Some(3),
                }],
            )]
            .into(),
            object_tiles: [((1, 1, 2), 3)].into(),
        };
        start.world = da_engine::World::with_changes(&game, 0, changes).unwrap();
        start.world.inventory = vec![3, 1038];
        start.world.weapon = Some(0);
        start.world.overlays.push((Position { x: 1, y: 2 }, 3));
        let mut cells = [da_engine::generator::Cell::default(); da_engine::generator::CELLS];
        cells[12] = da_engine::generator::Cell {
            zone: Some(1),
            has_zone_pointer: true,
            kind: Some(2),
            gate: Some(0),
            needed_item: Some(3),
            given_item: Some(1038),
            hotspot_item: Some(3),
            visited: true,
            solved: true,
            finished: true,
            ..da_engine::generator::Cell::default()
        };
        start.world.map = Some(da_engine::WorldMap {
            seed: -5,
            cells,
            current: da_engine::generator::Point { x: 2, y: 1 },
            goal: 4,
            goal_item: Some(3),
            gate_puzzles: vec![Some(7), None, Some(4)],
            score_weight: 23,
            yoda: None,
        });
        let commands = [
            Command::Tick(Buttons::UP.with(Buttons::ATTACK)),
            Command::DropItemOnHero { item: 1038 },
            Command::Tick(Buttons::NONE),
            Command::Tick(Buttons::RIGHT),
            Command::Press(Buttons::DOWN_LEFT),
            Command::Release(Buttons::DOWN_LEFT.with(Buttons::PUSH)),
            Command::Mouse(da_engine::MouseEvent {
                action: da_engine::MouseAction::LeftDown,
                at: da_engine::Point { x: -3, y: 40 },
            }),
            Command::Tick(Buttons::UP_RIGHT),
        ];
        let mut outcomes = start.run(&game, commands);
        let last = &mut outcomes.last_mut().unwrap().state;
        last.message = Some(Message {
            anchor: da_engine::Point { x: 80, y: 16 },
            text: "¡Hola!".into(),
            game_dialog: true,
            gives: None,
        });
        last.found_item = Some((3, Position { x: 0, y: 0 }));
        last.world.swing = Some(Swing {
            facing: da_engine::Direction::Left,
            step: 2,
        });
        last.script = Some(ScriptRun::new(
            0,
            Trigger {
                used_item: Some((Position { x: 1, y: 1 }, 3)),
                ..Trigger::default()
            },
        ));
        (start, outcomes)
    }

    fn round_trip(format: Format) -> Vec<u8> {
        let (start, outcomes) = run();
        let mut writer = Writer::new(format, Vec::new(), &start).unwrap();
        for outcome in &outcomes {
            writer.write(outcome).unwrap();
        }
        let bytes = writer.finish().unwrap();
        let reader = Reader::new(format, bytes.as_slice()).unwrap();
        assert_eq!(reader.start(), &start);
        let read: Vec<Outcome> = reader.map(Result::unwrap).collect();
        assert_eq!(read, outcomes);
        bytes
    }

    #[test]
    fn json_lines_give_back_the_same_run() {
        let bytes = round_trip(Format::JsonLines);
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(text.lines().count(), 9, "a header and eight outcomes");
        assert!(text.contains(r#""dropItemOnHero":1038"#), "{text}");
        assert!(
            text.contains(r#""mouse":{"action":"MOUSE_ACTION_LEFT_DOWN","at":{"x":-3,"y":40}}"#),
            "{text}"
        );
    }

    #[test]
    fn protobuf_gives_back_the_same_run() {
        round_trip(Format::Protobuf);
    }

    #[test]
    fn a_stream_without_header_or_with_another_version_is_refused() {
        let (start, outcomes) = run();
        let mut bytes = Vec::new();
        serde_json::to_writer(
            &mut bytes,
            &schema::Entry {
                kind: Some(schema::entry::Kind::Outcome(outcome_to_schema(
                    &outcomes[0],
                ))),
            },
        )
        .unwrap();
        assert!(matches!(
            Reader::new(Format::JsonLines, bytes.as_slice()),
            Err(ReadError::NoHeader)
        ));
        let header = schema::Entry {
            kind: Some(schema::entry::Kind::Header(schema::Header {
                format_version: FORMAT_VERSION + 1,
                start: Some(state_to_schema(&start)),
            })),
        };
        let bytes = header.encode_length_delimited_to_vec();
        assert!(matches!(
            Reader::new(Format::Protobuf, bytes.as_slice()),
            Err(ReadError::Version(_))
        ));
    }

    #[test]
    fn a_state_without_its_current_zone_is_refused() {
        let (start, _) = run();
        let mut state = state_to_schema(&start);
        state.world.as_mut().unwrap().zones.clear();
        assert_eq!(state_from_schema(state).unwrap_err().field, "world.zones");
    }

    #[test]
    fn formats_come_from_names_and_file_extensions() {
        assert_eq!("jsonl".parse(), Ok(Format::JsonLines));
        assert_eq!(
            Format::from_path(Path::new("run.binpb")),
            Some(Format::Protobuf)
        );
        assert_eq!(Format::from_path(Path::new("run.txt")), None);
    }
}
