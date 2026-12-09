//! Bitmap fonts in place of the Windows fonts of the original, which are not free. They
//! are Helvetica bitmap fonts of X.Org (`fonts/*.bdf`, license in
//! `fonts/COPYING.adobe-75dpi`), with the same ascent as the font that they replace.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use da_formats::image::IndexedImage;

/// The font of the inventory names: the original asks Windows for "MS Sans Serif" with a
/// character height of 14 pixels (`seg4:0x34B4`).
pub static ITEM_NAMES: LazyLock<Font> =
    LazyLock::new(|| Font::parse(include_str!("../fonts/helvR14.bdf"), 13));
/// The font of the text bubbles: the font of their dialog is MS Sans Serif 8 bold, 13
/// pixels high.
pub static BUBBLE: LazyLock<Font> =
    LazyLock::new(|| Font::parse(include_str!("../fonts/helvB12.bdf"), 11));
/// The font of the score: the Windows "System" font of Windows 3.11 (`VGASYS.FON`) is
/// bold, 16 pixels high, with an ascent of 13 pixels.
pub static SCORE: LazyLock<Font> =
    LazyLock::new(|| Font::parse(include_str!("../fonts/helvB14.bdf"), 13));

pub struct Font {
    /// The pixels from the top of the character cell to the baseline.
    ascent: i32,
    glyphs: BTreeMap<char, Glyph>,
}

struct Glyph {
    /// The pixels from this character to the next one.
    advance: i32,
    width: i32,
    /// The pixels from the pen to the left column of the bitmap.
    left: i32,
    /// The pixels from the baseline up to the bottom row of the bitmap.
    bottom: i32,
    /// One entry for each row, top first; bit `31 - x` is column `x`.
    rows: Vec<u32>,
}

impl Font {
    /// The glyphs of a BDF file, by character. Glyphs with a code that is not a character
    /// are left out.
    fn parse(source: &str, ascent: i32) -> Self {
        let mut glyphs = BTreeMap::new();
        let mut lines = source.lines();
        while let Some(line) = lines.next() {
            if !line.starts_with("STARTCHAR") {
                continue;
            }
            let mut code = None;
            let mut advance = 0;
            let mut bounds = [0; 4];
            for line in lines.by_ref() {
                let mut words = line.split_whitespace();
                let numbers = |words: std::str::SplitWhitespace<'_>| -> Vec<i32> {
                    words.filter_map(|word| word.parse().ok()).collect()
                };
                match words.next() {
                    Some("ENCODING") => code = numbers(words).first().copied(),
                    Some("DWIDTH") => advance = numbers(words).first().copied().unwrap_or(0),
                    Some("BBX") => {
                        if let Ok(read) = <[i32; 4]>::try_from(numbers(words)) {
                            bounds = read;
                        }
                    }
                    Some("BITMAP") => break,
                    _ => {}
                }
            }
            let [width, height, left, bottom] = bounds;
            let rows = lines
                .by_ref()
                .take_while(|line| *line != "ENDCHAR")
                .take(usize::try_from(height).unwrap_or(0))
                .map(|row| {
                    let bits = u32::from_str_radix(row, 16).unwrap_or(0);
                    let shift = 32 - 4 * u32::try_from(row.len()).unwrap_or(8);
                    bits << shift
                })
                .collect();
            if let Some(character) = code
                .and_then(|code| u32::try_from(code).ok())
                .and_then(char::from_u32)
            {
                glyphs.insert(
                    character,
                    Glyph {
                        advance,
                        width,
                        left,
                        bottom,
                        rows,
                    },
                );
            }
        }
        Self { ascent, glyphs }
    }

    /// Draws `text` in `color` with the top left corner of its first character cell at
    /// (`x`, `y`). Pixels out of `image` and characters that the font does not have are left
    /// out.
    pub fn draw(&self, image: &mut IndexedImage, x: i32, y: i32, text: &str, color: u8) {
        let baseline = y + self.ascent;
        let mut pen = x;
        for character in text.chars() {
            let Some(glyph) = self.glyphs.get(&character) else {
                continue;
            };
            let height = i32::try_from(glyph.rows.len()).unwrap_or(0);
            let top = baseline - glyph.bottom - height;
            for (row_y, &row) in (top..).zip(&glyph.rows) {
                for column in 0..glyph.width {
                    if row & (1 << (31 - column)) != 0 {
                        put(image, pen + glyph.left + column, row_y, color);
                    }
                }
            }
            pen += glyph.advance;
        }
    }

    /// The pixels from the start of `text` to the place of the next character.
    pub fn width(&self, text: &str) -> i32 {
        text.chars()
            .filter_map(|character| self.glyphs.get(&character))
            .map(|glyph| glyph.advance)
            .sum()
    }
}

fn put(image: &mut IndexedImage, x: i32, y: i32, color: u8) {
    let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
        return;
    };
    if x < image.width && y < image.height {
        image.pixels[y * image.width + x] = color;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_has_the_letters_of_the_spanish_item_names() {
        for character in "AZaz09 ¡¿áéíóúñüÁÉÍÓÚÑÜ".chars() {
            for font in [&ITEM_NAMES, &BUBBLE] {
                assert!(font.glyphs.contains_key(&character), "{character:?}");
            }
        }
    }

    #[test]
    fn a_letter_sits_on_the_baseline_below_the_cell_top() {
        let mut image = IndexedImage {
            width: 20,
            height: 20,
            pixels: vec![0; 400],
        };
        ITEM_NAMES.draw(&mut image, 2, 1, "I", 9);
        let lit_rows: Vec<usize> = (0..20)
            .filter(|&y| image.pixels[y * 20..y * 20 + 20].contains(&9))
            .collect();
        let capital_height = 11;
        assert_eq!(lit_rows.first(), Some(&(1 + 13 - capital_height)));
        assert_eq!(lit_rows.last(), Some(&13));
    }
}
