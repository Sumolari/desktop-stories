//! Resources of a 16-bit Windows program ("New Executable", NE), such as `DESKADV.EXE`:
//! menus, string tables and dialogs.
//!
//! Layout: the MZ header holds the offset of the NE header at 0x3C. The NE header holds
//! the offset of the resource table at 0x24, from the NE header. The resource table
//! starts with an alignment shift, then a list of types (a type number with bit 0x8000,
//! or the offset of a type name), each with its resources (offset and length in units of
//! `1 << shift`, flags, and a number with bit 0x8000 or the offset of a name), and ends
//! with type 0. Names are a length byte and the text, from the start of the table.

use std::collections::BTreeMap;
use std::fmt;

use crate::bytes::{read_u16_le, read_u32_le};
use crate::text::decode_windows_1252;

pub const MENU: u16 = 4;
pub const DIALOG: u16 = 5;
pub const STRING_TABLE: u16 = 6;

const NE_OFFSET_FIELD: usize = 0x3C;
const RESOURCE_TABLE_FIELD: usize = 0x24;
const NUMBER_FLAG: u16 = 0x8000;
const RESOURCE_ENTRY_LEN: usize = 12;
pub(crate) const STRINGS_PER_BLOCK: u16 = 16;

/// A number, or a name for resources and types that have one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Id {
    Number(u16),
    Name(String),
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => write!(f, "{number}"),
            Self::Name(name) => write!(f, "{name:?}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource<'a> {
    pub kind: Id,
    pub id: Id,
    pub data: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotNe,
    NotPe,
    Truncated { what: &'static str, offset: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotNe => write!(f, "not a 16-bit Windows program (no NE header)"),
            Self::NotPe => write!(f, "not a 32-bit Windows program (no PE header)"),
            Self::Truncated { what, offset } => write!(f, "{what}: data ends at {offset}"),
        }
    }
}

impl std::error::Error for Error {}

/// Reads values one after the other, and tells what was read when the data ends.
struct Cursor<'a> {
    data: &'a [u8],
    offset: usize,
    what: &'static str,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8], offset: usize, what: &'static str) -> Self {
        Self { data, offset, what }
    }

    fn truncated(&self) -> Error {
        Error::Truncated {
            what: self.what,
            offset: self.offset,
        }
    }

    fn u8(&mut self) -> Result<u8, Error> {
        let value = *self.data.get(self.offset).ok_or_else(|| self.truncated())?;
        self.offset += 1;
        Ok(value)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        let value = read_u16_le(self.data, self.offset).ok_or_else(|| self.truncated())?;
        self.offset += 2;
        Ok(value)
    }

    fn u32(&mut self) -> Result<u32, Error> {
        let value = read_u32_le(self.data, self.offset).ok_or_else(|| self.truncated())?;
        self.offset += 4;
        Ok(value)
    }

    fn bytes(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let bytes = self
            .data
            .get(self.offset..self.offset + len)
            .ok_or_else(|| self.truncated())?;
        self.offset += len;
        Ok(bytes)
    }

    /// A text that ends with a zero byte.
    fn text(&mut self) -> Result<String, Error> {
        let rest = self
            .data
            .get(self.offset..)
            .ok_or_else(|| self.truncated())?;
        let len = rest
            .iter()
            .position(|&byte| byte == 0)
            .ok_or_else(|| self.truncated())?;
        self.offset += len + 1;
        Ok(decode_windows_1252(&rest[..len]))
    }

    /// A text with a length byte first.
    fn counted_text(&mut self) -> Result<String, Error> {
        let len = self.u8()?;
        Ok(decode_windows_1252(self.bytes(usize::from(len))?))
    }

    fn at_end(&self) -> bool {
        self.offset >= self.data.len()
    }
}

/// All resources of the program, in the order of the resource table.
///
/// # Errors
/// Returns an error when the data is not an NE program or a table ends too early.
pub fn resources(program: &[u8]) -> Result<Vec<Resource<'_>>, Error> {
    let ne = usize::try_from(read_u32_le(program, NE_OFFSET_FIELD).ok_or(Error::NotNe)?)
        .map_err(|_| Error::NotNe)?;
    if program.get(ne..ne + 2) != Some(b"NE") {
        return Err(Error::NotNe);
    }
    let table =
        ne + usize::from(read_u16_le(program, ne + RESOURCE_TABLE_FIELD).ok_or(Error::NotNe)?);
    let mut cursor = Cursor::new(program, table, "resource table");
    let shift = cursor.u16()?;
    let id = |value: u16| -> Result<Id, Error> {
        if value & NUMBER_FLAG == 0 {
            Cursor::new(program, table + usize::from(value), "resource name")
                .counted_text()
                .map(Id::Name)
        } else {
            Ok(Id::Number(value & !NUMBER_FLAG))
        }
    };
    let mut resources = Vec::new();
    loop {
        let kind = cursor.u16()?;
        if kind == 0 {
            return Ok(resources);
        }
        let kind = id(kind)?;
        let count = cursor.u16()?;
        cursor.u32()?;
        for _ in 0..count {
            let entry = cursor.bytes(RESOURCE_ENTRY_LEN)?;
            let field = |at| read_u16_le(entry, at).map_or(0, usize::from);
            let start = field(0) << shift;
            let len = field(2) << shift;
            let data = program.get(start..start + len).ok_or(Error::Truncated {
                what: "resource data",
                offset: start,
            })?;
            resources.push(Resource {
                kind: kind.clone(),
                id: id(read_u16_le(entry, 6).unwrap_or(0))?,
                data,
            });
        }
    }
}

/// An item of a menu: a command with its number, a popup with its items, or a separator
/// (a command with number 0 and no text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub text: String,
    /// The command number (`WM_COMMAND`); `None` for a popup.
    pub command: Option<u16>,
    /// The raw `MF_` flags.
    pub flags: u16,
    pub items: Vec<MenuItem>,
}

const MF_POPUP: u16 = 0x10;
const MF_END: u16 = 0x80;

/// Decodes a menu template (`RT_MENU`).
///
/// # Errors
/// Returns an error when the template ends too early.
pub fn menu(data: &[u8]) -> Result<Vec<MenuItem>, Error> {
    let mut cursor = Cursor::new(data, 0, "menu");
    cursor.u16()?;
    let header_len = cursor.u16()?;
    cursor.offset += usize::from(header_len);
    menu_items(&mut cursor)
}

fn menu_items(cursor: &mut Cursor<'_>) -> Result<Vec<MenuItem>, Error> {
    let mut items = Vec::new();
    loop {
        let flags = cursor.u16()?;
        let command = if flags & MF_POPUP == 0 {
            Some(cursor.u16()?)
        } else {
            None
        };
        let text = cursor.text()?;
        let children = if command.is_none() {
            menu_items(cursor)?
        } else {
            Vec::new()
        };
        items.push(MenuItem {
            text,
            command,
            flags,
            items: children,
        });
        if flags & MF_END != 0 || cursor.at_end() {
            return Ok(items);
        }
    }
}

/// The strings of all string table resources, by string number. Block `n` holds the
/// strings `(n − 1) × 16` to `(n − 1) × 16 + 15`, each a length byte and the text; empty
/// strings are left out.
///
/// # Errors
/// Returns an error when a block ends too early.
pub fn strings(resources: &[Resource<'_>]) -> Result<BTreeMap<u16, String>, Error> {
    let mut strings = BTreeMap::new();
    for resource in resources {
        let (Id::Number(STRING_TABLE), Id::Number(block)) = (&resource.kind, &resource.id) else {
            continue;
        };
        let first = block.wrapping_sub(1).wrapping_mul(STRINGS_PER_BLOCK);
        let mut cursor = Cursor::new(resource.data, 0, "string table");
        for index in 0..STRINGS_PER_BLOCK {
            if cursor.at_end() {
                break;
            }
            let text = cursor.counted_text()?;
            if !text.is_empty() {
                strings.insert(first.wrapping_add(index), text);
            }
        }
    }
    Ok(strings)
}

/// The dialog templates of the executable that have a number, by that number.
///
/// # Errors
/// Returns an error when a template ends too early.
pub fn dialogs(resources: &[Resource<'_>]) -> Result<BTreeMap<u16, Dialog>, Error> {
    resources
        .iter()
        .filter_map(|resource| match (&resource.kind, &resource.id) {
            (Id::Number(DIALOG), Id::Number(id)) => {
                Some(dialog(resource.data).map(|dialog| (*id, dialog)))
            }
            _ => None,
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialog {
    pub caption: String,
    pub style: u32,
    pub controls: Vec<Control>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    pub id: u16,
    pub style: u32,
    /// A predefined class (`button`, `edit`, `static`, `listbox`, `scrollbar`,
    /// `combobox`), or the name of a registered class.
    pub class: String,
    pub text: Id,
    /// Position and size in dialog units: x, y, width, height.
    pub rect: [u16; 4],
}

const DS_SETFONT: u32 = 0x40;
const ORDINAL_MARK: u8 = 0xFF;
const PREDEFINED_CLASS_FLAG: u8 = 0x80;
pub(crate) const PREDEFINED_CLASSES: [&str; 6] = [
    "button",
    "edit",
    "static",
    "listbox",
    "scrollbar",
    "combobox",
];

/// Decodes a dialog template (`RT_DIALOG`, 16-bit form).
///
/// # Errors
/// Returns an error when the template ends too early.
pub fn dialog(data: &[u8]) -> Result<Dialog, Error> {
    let mut cursor = Cursor::new(data, 0, "dialog");
    let style = cursor.u32()?;
    let count = cursor.u8()?;
    cursor.bytes(8)?;
    name_or_number(&mut cursor)?;
    cursor.text()?;
    let caption = cursor.text()?;
    if style & DS_SETFONT != 0 {
        cursor.u16()?;
        cursor.text()?;
    }
    let mut controls = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let rect = [cursor.u16()?, cursor.u16()?, cursor.u16()?, cursor.u16()?];
        let id = cursor.u16()?;
        let style = cursor.u32()?;
        let class_byte = *data.get(cursor.offset).ok_or_else(|| cursor.truncated())?;
        let class = if class_byte & PREDEFINED_CLASS_FLAG == 0 {
            cursor.text()?
        } else {
            cursor.u8()?;
            PREDEFINED_CLASSES
                .get(usize::from(class_byte & !PREDEFINED_CLASS_FLAG))
                .map_or_else(
                    || format!("class {class_byte:#04x}"),
                    |name| (*name).to_owned(),
                )
        };
        let text = name_or_number(&mut cursor)?;
        let extra = cursor.u8()?;
        cursor.bytes(usize::from(extra))?;
        controls.push(Control {
            id,
            style,
            class,
            text,
            rect,
        });
    }
    Ok(Dialog {
        caption,
        style,
        controls,
    })
}

/// A text, or 0xFF and a number.
fn name_or_number(cursor: &mut Cursor<'_>) -> Result<Id, Error> {
    let first = *cursor
        .data
        .get(cursor.offset)
        .ok_or_else(|| cursor.truncated())?;
    if first == ORDINAL_MARK {
        cursor.u8()?;
        Ok(Id::Number(cursor.u16()?))
    } else {
        Ok(Id::Name(cursor.text()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program with the MZ and NE headers, a resource table with one menu and one
    /// string block, and their data.
    fn program() -> Vec<u8> {
        let mut file = vec![0u8; 0x40];
        file[0..2].copy_from_slice(b"MZ");
        file[NE_OFFSET_FIELD..NE_OFFSET_FIELD + 4].copy_from_slice(&0x40u32.to_le_bytes());
        let mut ne = vec![0u8; 0x40];
        ne[0..2].copy_from_slice(b"NE");
        ne[RESOURCE_TABLE_FIELD..RESOURCE_TABLE_FIELD + 2].copy_from_slice(&0x40u16.to_le_bytes());
        file.extend(ne);
        let menu: &[u8] = b"\0\0\0\0\x90\0&File\0\x80\0\x65\0&New\tCtrl+N\0";
        let strings: &[u8] = b"\0\x05Hello\0";
        let table_len = 2 + (8 + 12) * 2 + 2;
        let menu_at = 0x80 + table_len;
        let strings_at = menu_at + menu.len();
        let mut table = Vec::new();
        table.extend(0u16.to_le_bytes());
        for (kind, id, at, data) in [
            (MENU, 1, menu_at, menu),
            (STRING_TABLE, 2, strings_at, strings),
        ] {
            table.extend((kind | NUMBER_FLAG).to_le_bytes());
            table.extend(1u16.to_le_bytes());
            table.extend(0u32.to_le_bytes());
            table.extend(u16::try_from(at).unwrap().to_le_bytes());
            table.extend(u16::try_from(data.len()).unwrap().to_le_bytes());
            table.extend(0u16.to_le_bytes());
            table.extend((id | NUMBER_FLAG).to_le_bytes());
            table.extend([0u8; 4]);
        }
        table.extend(0u16.to_le_bytes());
        file.extend(table);
        file.extend(menu);
        file.extend(strings);
        file
    }

    #[test]
    fn reads_a_menu_and_a_string_table() {
        let file = program();
        let resources = resources(&file).unwrap();
        assert_eq!(resources.len(), 2);
        assert_eq!(resources[0].kind, Id::Number(MENU));
        let menu = menu(resources[0].data).unwrap();
        assert_eq!(menu.len(), 1);
        assert_eq!(menu[0].text, "&File");
        assert_eq!(menu[0].command, None);
        assert_eq!(menu[0].items[0].text, "&New\tCtrl+N");
        assert_eq!(menu[0].items[0].command, Some(0x65));
        let strings = strings(&resources).unwrap();
        assert_eq!(strings, BTreeMap::from([(17, "Hello".to_owned())]));
    }

    #[test]
    fn refuses_a_file_without_an_ne_header() {
        assert_eq!(resources(&[0u8; 0x80]), Err(Error::NotNe));
    }
}
