//! Writes a 16-bit Windows program that has only the parts that the reader looks for: the
//! resource table with the string tables, the palette, and the text of the bananas. It has
//! no code, so Windows cannot start it.

use std::collections::BTreeMap;

use da_formats::GameData;
use da_formats::ne::STRING_TABLE;
use da_formats::palette::Palette;

use crate::write::{Bytes, windows_1252};

const HEADER_LEN: usize = 0x40;
const NE_OFFSET_FIELD: usize = 0x3C;
const RESOURCE_TABLE_FIELD: usize = 0x24;
const STRINGS_PER_BLOCK: u16 = 16;
const NUMBER_FLAG: u16 = 0x8000;
/// The places in the resource table are in units of `1 << SHIFT` bytes.
const SHIFT: u16 = 4;

/// The program file for the palette, the strings and the bananas text of `game`.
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

    let blocks = string_blocks(&game.strings);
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
        file.extend(windows_1252(text));
        file.push(0);
    }
    file
}

fn units(len: usize) -> usize {
    len.div_ceil(1 << SHIFT)
}

fn pad(file: &mut Vec<u8>) {
    file.resize(units(file.len()) << SHIFT, 0);
}

/// The string tables by block number: 16 strings each, with a length byte before each.
fn string_blocks(strings: &BTreeMap<u16, String>) -> BTreeMap<u16, Vec<u8>> {
    let mut blocks = BTreeMap::new();
    for first in strings.keys().map(|number| number / STRINGS_PER_BLOCK) {
        blocks.entry(first + 1).or_insert_with(|| {
            (0..STRINGS_PER_BLOCK)
                .flat_map(|index| {
                    let number = first * STRINGS_PER_BLOCK + index;
                    let text = windows_1252(strings.get(&number).map_or("", String::as_str));
                    let len = u8::try_from(text.len()).expect("a string of at most 255 bytes");
                    std::iter::once(len).chain(text)
                })
                .collect()
        });
    }
    blocks
}

fn palette(palette: &Palette) -> Vec<u8> {
    palette
        .0
        .iter()
        .flat_map(|color| [color.b, color.g, color.r, 0])
        .collect()
}
