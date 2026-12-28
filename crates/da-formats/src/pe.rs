//! Resources of a 32-bit Windows program ("Portable Executable", PE), such as
//! `YODESK.EXE`. The resources have the types and numbers of a 16-bit program, but their
//! texts are UTF-16 and dialogs have an other layout.
//!
//! Layout: the MZ header holds the offset of the `PE\0\0` mark at 0x3C. The section
//! `.rsrc` starts with a tree of three levels: type, number or name, language. Each
//! directory has a 16-byte header with the counts of its names and numbers at 12 and 14,
//! then 8-byte entries: number (or the offset of a name, with the high bit), and the
//! offset of a directory (with the high bit) or of a data entry (address, length).

use std::collections::BTreeMap;

use crate::bytes::{read_u16_le, read_u32_le};
use crate::ne::{
    Control, DIALOG, Dialog, Error, Id, PREDEFINED_CLASSES, Resource, STRING_TABLE,
    STRINGS_PER_BLOCK,
};

const HEADER_OFFSET_FIELD: usize = 0x3C;
const MARK: &[u8] = b"PE\0\0";
const SECTION_COUNT: usize = 6;
const OPTIONAL_HEADER_LEN: usize = 20;
const HEADERS_LEN: usize = 24;
const SECTION_LEN: usize = 40;
const DIRECTORY_LEN: usize = 16;
const ENTRY_LEN: usize = 8;
const HIGH_BIT: u32 = 0x8000_0000;

/// The resources of a program, and the language number (`LANGID`) of most of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resources<'a> {
    pub list: Vec<Resource<'a>>,
    pub language: u16,
}

/// Whether `program` is a 32-bit Windows program.
#[must_use]
pub fn is_program(program: &[u8]) -> bool {
    header(program).is_some()
}

fn header(program: &[u8]) -> Option<usize> {
    let at = usize::try_from(read_u32_le(program, HEADER_OFFSET_FIELD)?).ok()?;
    program.get(at..)?.starts_with(MARK).then_some(at)
}

/// The section of the resources: its bytes and its address.
fn resource_section(program: &[u8]) -> Option<(&[u8], usize)> {
    let header = header(program)?;
    let count = usize::from(read_u16_le(program, header + SECTION_COUNT)?);
    let optional = usize::from(read_u16_le(program, header + OPTIONAL_HEADER_LEN)?);
    let sections = header + HEADERS_LEN + optional;
    (0..count).find_map(|index| {
        let section = program.get(sections + index * SECTION_LEN..)?;
        if !section.starts_with(b".rsrc\0") {
            return None;
        }
        let address = to_usize(read_u32_le(section, 12)?);
        let len = to_usize(read_u32_le(section, 16)?);
        let start = to_usize(read_u32_le(section, 20)?);
        Some((program.get(start..start.checked_add(len)?)?, address))
    })
}

/// All resources of the program, in the order of the resource tree. Of a resource in some
/// languages, the first one.
///
/// # Errors
/// Returns an error when the data is not a PE program or a table ends too early.
pub fn resources(program: &[u8]) -> Result<Resources<'_>, Error> {
    if !is_program(program) {
        return Err(Error::NotPe);
    }
    let (section, address) = resource_section(program).ok_or(Error::Truncated {
        what: "resource section",
        offset: 0,
    })?;
    let mut list = Vec::new();
    let mut languages: BTreeMap<u16, usize> = BTreeMap::new();
    for (kind, kinds) in directory(section, 0)? {
        for (id, ids) in directory(section, subdirectory(kinds)?)? {
            let entries = directory(section, subdirectory(ids)?)?;
            let Some((language, entry)) = entries.into_iter().next() else {
                continue;
            };
            if let Id::Number(language) = language {
                *languages.entry(language).or_default() += 1;
            }
            list.push(Resource {
                kind: kind.clone(),
                id,
                data: data(section, address, to_usize(entry))?,
            });
        }
    }
    let language = languages
        .into_iter()
        .max_by_key(|&(_, count)| count)
        .map_or(0, |(language, _)| language);
    Ok(Resources { list, language })
}

fn truncated(what: &'static str, offset: usize) -> Error {
    Error::Truncated { what, offset }
}

/// The entries of the directory at `at`: number or name, and the offset field.
fn directory(section: &[u8], at: usize) -> Result<Vec<(Id, u32)>, Error> {
    let error = || truncated("resource directory", at);
    let names = read_u16_le(section, at + 12).ok_or_else(error)?;
    let numbers = read_u16_le(section, at + 14).ok_or_else(error)?;
    (0..usize::from(names) + usize::from(numbers))
        .map(|index| {
            let entry = at + DIRECTORY_LEN + index * ENTRY_LEN;
            let id = read_u32_le(section, entry).ok_or_else(error)?;
            let offset = read_u32_le(section, entry + 4).ok_or_else(error)?;
            let id = if id & HIGH_BIT == 0 {
                Id::Number(u16::try_from(id).map_err(|_| error())?)
            } else {
                let mut reader = Wide::new(section, to_usize(id & !HIGH_BIT), "resource name");
                Id::Name(reader.counted_text()?)
            };
            Ok((id, offset))
        })
        .collect()
}

fn subdirectory(offset: u32) -> Result<usize, Error> {
    let at = to_usize(offset & !HIGH_BIT);
    if offset & HIGH_BIT == 0 {
        return Err(truncated("resource directory", at));
    }
    Ok(at)
}

fn data(section: &[u8], address: usize, entry: usize) -> Result<&[u8], Error> {
    let field = |at| {
        read_u32_le(section, at)
            .map(to_usize)
            .ok_or(truncated("resource data entry", at))
    };
    let start = field(entry)?;
    let len = field(entry + 4)?;
    start
        .checked_sub(address)
        .and_then(|start| section.get(start..start.checked_add(len)?))
        .ok_or(truncated("resource data", start))
}

/// The strings of all string table resources, by string number (see
/// [`crate::ne::strings`]); each is a `u16` length and that many UTF-16 units.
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
        let mut reader = Wide::new(resource.data, 0, "string table");
        for index in 0..STRINGS_PER_BLOCK {
            if reader.offset >= resource.data.len() {
                break;
            }
            let text = reader.counted_text()?;
            if !text.is_empty() {
                strings.insert(first.wrapping_add(index), text);
            }
        }
    }
    Ok(strings)
}

/// The dialog templates of the program that have a number, by that number.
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

const DS_SETFONT: u32 = 0x40;
const ORDINAL_MARK: u16 = 0xFFFF;
const PREDEFINED_CLASS_FLAG: u16 = 0x80;

/// Decodes a dialog template (`DLGTEMPLATE`, 32-bit form).
fn dialog(data: &[u8]) -> Result<Dialog, Error> {
    let mut reader = Wide::new(data, 0, "dialog");
    let style = reader.u32()?;
    reader.u32()?;
    let count = reader.u16()?;
    reader.rect()?;
    reader.name_or_number()?;
    reader.name_or_number()?;
    let caption = reader.text()?;
    if style & DS_SETFONT != 0 {
        reader.u16()?;
        reader.text()?;
    }
    let controls = (0..count)
        .map(|_| {
            reader.offset = reader.offset.next_multiple_of(4);
            let style = reader.u32()?;
            reader.u32()?;
            let rect = reader.rect()?;
            let id = reader.u16()?;
            let class = match reader.name_or_number()? {
                Id::Number(class) => PREDEFINED_CLASSES
                    .get(usize::from(class & !PREDEFINED_CLASS_FLAG))
                    .map_or_else(|| format!("class {class:#04x}"), |name| (*name).to_owned()),
                Id::Name(name) => name,
            };
            let text = reader.name_or_number()?;
            let extra = reader.u16()?;
            reader.offset += usize::from(extra);
            Ok(Control {
                id,
                style,
                class,
                text,
                rect,
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok(Dialog {
        caption,
        style,
        controls,
    })
}

/// Reads numbers and UTF-16 texts one after the other.
struct Wide<'a> {
    data: &'a [u8],
    offset: usize,
    what: &'static str,
}

impl<'a> Wide<'a> {
    fn new(data: &'a [u8], offset: usize, what: &'static str) -> Self {
        Self { data, offset, what }
    }

    fn truncated(&self) -> Error {
        truncated(self.what, self.offset)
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

    fn rect(&mut self) -> Result<[u16; 4], Error> {
        Ok([self.u16()?, self.u16()?, self.u16()?, self.u16()?])
    }

    /// A text with its length first.
    fn counted_text(&mut self) -> Result<String, Error> {
        let len = self.u16()?;
        let units = (0..len)
            .map(|_| self.u16())
            .collect::<Result<Vec<_>, _>>()?;
        Ok(String::from_utf16_lossy(&units))
    }

    /// A text that ends with a zero.
    fn text(&mut self) -> Result<String, Error> {
        let mut units = Vec::new();
        loop {
            match self.u16()? {
                0 => return Ok(String::from_utf16_lossy(&units)),
                unit => units.push(unit),
            }
        }
    }

    /// A text, or 0xFFFF and a number.
    fn name_or_number(&mut self) -> Result<Id, Error> {
        if read_u16_le(self.data, self.offset) == Some(ORDINAL_MARK) {
            self.offset += 2;
            Ok(Id::Number(self.u16()?))
        } else {
            Ok(Id::Name(self.text()?))
        }
    }
}

fn to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: u32 = 0x3000;

    fn wide(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    /// A program with one resource section: string block 0xE01 with one text, in Spanish.
    fn program() -> Vec<u8> {
        let mut section = Vec::new();
        for (id, offset) in [(6, 24), (0xE01, 48)] {
            section.extend([0; 14]);
            section.extend(1_u16.to_le_bytes());
            section.extend(u32::to_le_bytes(id));
            section.extend((HIGH_BIT | offset).to_le_bytes());
        }
        section.extend([0; 14]);
        section.extend(1_u16.to_le_bytes());
        section.extend(0x40A_u32.to_le_bytes());
        section.extend(72_u32.to_le_bytes());
        let mut block = 5_u16.to_le_bytes().to_vec();
        block.extend(wide("¡Sí!…"));
        section.extend((ADDRESS + 88).to_le_bytes());
        section.extend(u32::try_from(block.len()).unwrap().to_le_bytes());
        section.extend([0; 8]);
        section.extend(block);

        let mut file = vec![0; 0x40];
        file[HEADER_OFFSET_FIELD] = 0x40;
        file.extend(MARK);
        file.extend([0; 2]);
        file.extend(1_u16.to_le_bytes());
        file.extend([0; 16]);
        file.extend(b".rsrc\0\0\0\0\0\0\0");
        file.extend(ADDRESS.to_le_bytes());
        file.extend(u32::try_from(section.len()).unwrap().to_le_bytes());
        file.extend(0x80_u32.to_le_bytes());
        file.extend([0; 16]);
        assert_eq!(file.len(), 0x80);
        file.extend(section);
        file
    }

    #[test]
    fn reads_the_strings_and_their_language() {
        let file = program();
        let resources = resources(&file).unwrap();
        assert_eq!(resources.language, 0x40A);
        assert_eq!(
            strings(&resources.list).unwrap(),
            BTreeMap::from([(0xE000, "¡Sí!…".to_owned())])
        );
    }

    #[test]
    fn refuses_a_16_bit_program() {
        assert_eq!(resources(&[0; 0x80]), Err(Error::NotPe));
    }

    #[test]
    fn reads_a_dialog_with_a_button() {
        let mut data = DS_SETFONT.to_le_bytes().to_vec();
        data.extend([0; 4]);
        data.extend(1_u16.to_le_bytes());
        data.extend([0; 8 + 2 + 2]);
        data.extend(wide("Título\0"));
        data.extend(8_u16.to_le_bytes());
        data.extend(wide("MS\0"));
        data.resize(data.len().next_multiple_of(4), 0);
        data.extend([0; 8]);
        for value in [1, 2, 30, 14, 1, ORDINAL_MARK, PREDEFINED_CLASS_FLAG] {
            data.extend(value.to_le_bytes());
        }
        data.extend(wide("Sí\0"));
        data.extend([0; 2]);
        let dialog = dialog(&data).unwrap();
        assert_eq!(dialog.caption, "Título");
        assert_eq!(dialog.controls.len(), 1);
        assert_eq!(dialog.controls[0].class, "button");
        assert_eq!(dialog.controls[0].text, Id::Name("Sí".to_owned()));
        assert_eq!(dialog.controls[0].rect, [1, 2, 30, 14]);
    }
}
