//! The `ACTN` section: the scripts of each zone. Their names are in `ANAM`.
//!
//! For each zone that has scripts: `u16` zone, `u16` action count, then the actions.
//! After the last zone: `0xFFFF`.
//!
//! An action is `IACT`, a `u32` length (0 in every action of the original data, so
//! the reader does not use it), a `u16` count and that many conditions, then a `u16`
//! count and that many instructions.
//!
//! A condition and an instruction have the same layout: `u16` opcode, 5 × `i16`
//! arguments, `u16` text length and that many Windows-1252 bytes. Each opcode uses
//! only its first arguments; the others contain random values in the original data.

use std::collections::BTreeMap;
use std::fmt;

use crate::bytes::read_u16_le;
use crate::text::CodePage;

const NONE: u16 = 0xFFFF;
const MARKER: &[u8; 4] = b"IACT";
pub const ARGUMENT_COUNT: usize = 5;

/// A condition or an instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub opcode: u16,
    /// All five stored arguments, also the unused ones.
    pub arguments: [i16; ARGUMENT_COUNT],
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Action {
    pub conditions: Vec<Command>,
    pub instructions: Vec<Command>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Truncated { offset: usize },
    MissingMarker { zone: u16, action: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { offset } => write!(f, "ACTN: data ends at {offset}"),
            Self::MissingMarker { zone, action } => {
                write!(f, "ACTN: action {action} of zone {zone} has no IACT marker")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Reads `ACTN`: the actions of each zone, by zone number, in their stored order.
///
/// # Errors
/// Returns an error when an action has no marker or the data ends before the end marker.
pub fn parse_actions(data: &[u8]) -> Result<BTreeMap<u16, Vec<Action>>, Error> {
    let mut reader = Reader::new(data, CodePage::Windows1252);
    let mut zones = BTreeMap::new();
    loop {
        let zone = reader.u16()?;
        if zone == NONE {
            return Ok(zones);
        }
        let count = usize::from(reader.u16()?);
        let actions = (0..count)
            .map(|action| reader.action(zone, action))
            .collect::<Result<_, _>>()?;
        zones.insert(zone, actions);
    }
}

/// Reads `count` actions of `zone` from the start of `data`. Gives also their length.
///
/// # Errors
/// Returns an error when an action has no marker or the data ends too early.
pub(crate) fn parse_list(
    data: &[u8],
    zone: u16,
    count: usize,
    page: CodePage,
) -> Result<(Vec<Action>, usize), Error> {
    let mut reader = Reader::new(data, page);
    let actions = (0..count)
        .map(|action| reader.action(zone, action))
        .collect::<Result<_, _>>()?;
    Ok((actions, reader.offset))
}

struct Reader<'a> {
    data: &'a [u8],
    offset: usize,
    page: CodePage,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], page: CodePage) -> Self {
        Self {
            data,
            offset: 0,
            page,
        }
    }

    fn action(&mut self, zone: u16, action: usize) -> Result<Action, Error> {
        if self.bytes(MARKER.len())? != MARKER {
            return Err(Error::MissingMarker { zone, action });
        }
        self.bytes(4)?;
        Ok(Action {
            conditions: self.commands()?,
            instructions: self.commands()?,
        })
    }

    fn truncated(&self) -> Error {
        Error::Truncated {
            offset: self.offset,
        }
    }

    fn bytes(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let bytes = self
            .data
            .get(self.offset..self.offset + len)
            .ok_or_else(|| self.truncated())?;
        self.offset += len;
        Ok(bytes)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        let value = read_u16_le(self.data, self.offset).ok_or_else(|| self.truncated())?;
        self.offset += 2;
        Ok(value)
    }

    fn commands(&mut self) -> Result<Vec<Command>, Error> {
        let count = self.u16()?;
        (0..count)
            .map(|_| {
                let opcode = self.u16()?;
                let mut arguments = [0; ARGUMENT_COUNT];
                for argument in &mut arguments {
                    *argument = self.u16()?.cast_signed();
                }
                let text_len = usize::from(self.u16()?);
                let text = self.page.decode(self.bytes(text_len)?);
                Ok(Command {
                    opcode,
                    arguments,
                    text,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(opcode: u16, arguments: [i16; ARGUMENT_COUNT], text: &[u8]) -> Vec<u8> {
        let mut data = opcode.to_le_bytes().to_vec();
        for argument in arguments {
            data.extend(argument.to_le_bytes());
        }
        data.extend(u16::try_from(text.len()).unwrap().to_le_bytes());
        data.extend_from_slice(text);
        data
    }

    fn action(conditions: &[Vec<u8>], instructions: &[Vec<u8>]) -> Vec<u8> {
        let mut data = MARKER.to_vec();
        data.extend(0_u32.to_le_bytes());
        for list in [conditions, instructions] {
            data.extend(u16::try_from(list.len()).unwrap().to_le_bytes());
            for command in list {
                data.extend(command);
            }
        }
        data
    }

    #[test]
    fn reads_actions_by_zone() {
        let mut data = 7_u16.to_le_bytes().to_vec();
        data.extend(2_u16.to_le_bytes());
        data.extend(action(
            &[command(4, [0, 1, 6, 8, -23094], b"")],
            &[command(5, [0; 5], b"\xA1Hola!")],
        ));
        data.extend(action(&[], &[]));
        data.extend(NONE.to_le_bytes());

        let zones = parse_actions(&data).unwrap();
        let actions = &zones[&7];
        assert_eq!(actions.len(), 2);
        assert_eq!(
            actions[0].conditions,
            [Command {
                opcode: 4,
                arguments: [0, 1, 6, 8, -23094],
                text: String::new()
            }]
        );
        assert_eq!(actions[0].instructions[0].text, "¡Hola!");
        assert_eq!(actions[1], Action::default());
    }

    #[test]
    fn rejects_missing_marker() {
        let mut data = 7_u16.to_le_bytes().to_vec();
        data.extend(1_u16.to_le_bytes());
        data.extend(b"XACT\0\0\0\0\0\0\0\0");
        assert_eq!(
            parse_actions(&data).unwrap_err(),
            Error::MissingMarker { zone: 7, action: 0 }
        );
    }

    #[test]
    fn needs_end_marker() {
        let data = [7, 0, 0, 0];
        assert_eq!(
            parse_actions(&data).unwrap_err(),
            Error::Truncated { offset: 4 }
        );
    }
}
