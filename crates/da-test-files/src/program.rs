//! Writes a Windows program that has only the parts that the reader looks for: the resources
//! with the string tables, the palette, and for Indiana Jones the text of the bananas. It has
//! no code, so Windows cannot start it.

use std::collections::BTreeMap;

use da_formats::GameData;
use da_formats::ne::STRING_TABLE;
use da_formats::palette::Palette;
use da_formats::text::CodePage;

use crate::write::{Bytes, encode};

const HEADER_LEN: usize = 0x40;
const NE_OFFSET_FIELD: usize = 0x3C;
const RESOURCE_TABLE_FIELD: usize = 0x24;
const STRINGS_PER_BLOCK: u16 = 16;
const NUMBER_FLAG: u16 = 0x8000;
/// In the resources of a 32-bit program: the offset of a directory, not of data.
const DIRECTORY_FLAG: u32 = 0x8000_0000;
/// The place of the resources in memory.
const RESOURCES_ADDRESS: u32 = 0x1000;
/// The places in the resource table are in units of `1 << SHIFT` bytes.
const SHIFT: u16 = 4;

/// The 16-bit program file for the palette, the strings and the bananas text of `game`.
///
/// # Panics
/// Panics when a text is too long, or has a character that the code page does not have.
#[must_use]
pub fn indy(game: &GameData) -> Vec<u8> {
    let mut file = vec![0; HEADER_LEN * 2];
    file[..2].copy_from_slice(b"MZ");
    file[NE_OFFSET_FIELD] = u8::try_from(HEADER_LEN).expect("a small header");
    file[HEADER_LEN..HEADER_LEN + 2].copy_from_slice(b"NE");
    file[HEADER_LEN + RESOURCE_TABLE_FIELD] = u8::try_from(HEADER_LEN).expect("a small header");

    let blocks = string_blocks(&game.strings, with_a_length_byte);
    let table_len = 2 + 8 + 12 * blocks.len() + 2;
    let mut at = units(file.len() + table_len);
    let mut table = Bytes::default();
    table.u16(SHIFT);
    table.u16(STRING_TABLE | NUMBER_FLAG);
    table.count(blocks.len());
    table.u32(0);
    for (number, block) in &blocks {
        let len = units(block.len());
        table.count(at);
        table.count(len);
        table.u16(0);
        table.u16(number | NUMBER_FLAG);
        table.u32(0);
        at += len;
    }
    table.u16(0);
    file.extend(table.0);
    pad(&mut file);
    for block in blocks.values() {
        file.extend(block);
        pad(&mut file);
    }

    file.extend(palette(&game.palette));
    if let Some(text) = &game.bananas_text {
        file.extend(b"play %s from 1\0\0%d\0\0");
        file.extend(encode(text, CodePage::Windows1252));
        file.push(0);
    }
    file
}

/// The 32-bit program file for the palette and the strings of `game`, in the language with
/// the Windows number `language`.
///
/// # Panics
/// Panics when a text is too long.
#[must_use]
pub fn yoda(game: &GameData, language: u16) -> Vec<u8> {
    const FIELDS_TO_OPTIONAL_HEADER_LEN: usize = 12;
    const REST_OF_THE_SECTION_HEADER: usize = 16;
    let resources = resources(&game.strings, language);
    let mut file = Bytes::default();
    file.0.resize(HEADER_LEN, 0);
    file.0[..2].copy_from_slice(b"MZ");
    file.0[NE_OFFSET_FIELD] = u8::try_from(HEADER_LEN).expect("a small header");
    file.raw(b"PE\0\0");
    file.u16(0);
    file.u16(1);
    file.raw(&[0; FIELDS_TO_OPTIONAL_HEADER_LEN]);
    file.u32(0);
    file.raw(b".rsrc\0\0\0");
    file.length(resources.len());
    file.u32(RESOURCES_ADDRESS);
    file.length(resources.len());
    file.length(file.0.len() + size_of::<u32>() + REST_OF_THE_SECTION_HEADER);
    file.raw(&[0; REST_OF_THE_SECTION_HEADER]);
    file.raw(&resources);
    file.raw(&palette(&game.palette));
    file.0
}

/// The resource tree: the type of the string tables, the blocks, and one language for each
/// block. Then the places of the data, and the data.
fn resources(strings: &BTreeMap<u16, String>, language: u16) -> Vec<u8> {
    const DIRECTORY_LEN: usize = 16;
    const ENTRY_LEN: usize = 8;
    const PLACE_LEN: usize = 16;
    let directory = |tree: &mut Bytes, entries: &[(u16, u32)]| {
        tree.raw(&[0; DIRECTORY_LEN - size_of::<u16>()]);
        tree.count(entries.len());
        for &(number, offset) in entries {
            tree.u32(number.into());
            tree.u32(offset);
        }
    };
    let offset = |at: usize| u32::try_from(at).expect("less than 4 GiB");
    let blocks = string_blocks(strings, |text| {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut bytes = Bytes::default();
        bytes.count(units.len());
        for unit in units {
            bytes.u16(unit);
        }
        bytes.0
    });
    let one_entry = DIRECTORY_LEN + ENTRY_LEN;
    let languages = one_entry + DIRECTORY_LEN + ENTRY_LEN * blocks.len();
    let places = languages + one_entry * blocks.len();
    let data = places + PLACE_LEN * blocks.len();

    let mut tree = Bytes::default();
    directory(
        &mut tree,
        &[(STRING_TABLE, offset(one_entry) | DIRECTORY_FLAG)],
    );
    let entries: Vec<_> = (0..)
        .zip(blocks.keys())
        .map(|(at, &block)| (block, offset(languages + one_entry * at) | DIRECTORY_FLAG))
        .collect();
    directory(&mut tree, &entries);
    for at in 0..blocks.len() {
        directory(&mut tree, &[(language, offset(places + PLACE_LEN * at))]);
    }
    let mut at = data;
    for block in blocks.values() {
        tree.u32(RESOURCES_ADDRESS + offset(at));
        tree.length(block.len());
        tree.raw(&[0; PLACE_LEN / 2]);
        at += block.len();
    }
    for block in blocks.values() {
        tree.raw(block);
    }
    tree.0
}

fn units(len: usize) -> usize {
    len.div_ceil(1 << SHIFT)
}

fn pad(file: &mut Vec<u8>) {
    file.resize(units(file.len()) << SHIFT, 0);
}

/// The string tables by block number: 16 strings each, in the form of `counted`.
fn string_blocks(
    strings: &BTreeMap<u16, String>,
    counted: impl Fn(&str) -> Vec<u8>,
) -> BTreeMap<u16, Vec<u8>> {
    let mut blocks = BTreeMap::new();
    for first in strings.keys().map(|number| number / STRINGS_PER_BLOCK) {
        blocks.entry(first + 1).or_insert_with(|| {
            (0..STRINGS_PER_BLOCK)
                .flat_map(|index| {
                    let number = first * STRINGS_PER_BLOCK + index;
                    counted(strings.get(&number).map_or("", String::as_str))
                })
                .collect()
        });
    }
    blocks
}

/// A text with a length byte before it.
fn with_a_length_byte(text: &str) -> Vec<u8> {
    let text = encode(text, CodePage::Windows1252);
    let len = u8::try_from(text.len()).expect("a string of at most 255 bytes");
    std::iter::once(len).chain(text).collect()
}

fn palette(palette: &Palette) -> Vec<u8> {
    palette
        .0
        .iter()
        .flat_map(|color| [color.b, color.g, color.r, 0])
        .collect()
}
