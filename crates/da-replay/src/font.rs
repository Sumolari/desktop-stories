//! A 5 × 7 pixel font for the status bar of the videos. It has only the characters
//! that the status bar uses.

pub const GLYPH_WIDTH: usize = 5;
pub const GLYPH_HEIGHT: usize = 7;

/// Each glyph is 7 rows of 5 columns; `#` is a lit pixel.
const GLYPHS: &[(char, [&str; GLYPH_HEIGHT])] = &[
    (
        ' ',
        [
            ".....", ".....", ".....", ".....", ".....", ".....", ".....",
        ],
    ),
    (
        '0',
        [
            ".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###.",
        ],
    ),
    (
        '1',
        [
            "..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###.",
        ],
    ),
    (
        '2',
        [
            ".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####",
        ],
    ),
    (
        '3',
        [
            "####.", "....#", "....#", ".###.", "....#", "....#", "####.",
        ],
    ),
    (
        '4',
        [
            "...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#.",
        ],
    ),
    (
        '5',
        [
            "#####", "#....", "####.", "....#", "....#", "#...#", ".###.",
        ],
    ),
    (
        '6',
        [
            "..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###.",
        ],
    ),
    (
        '7',
        [
            "#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#...",
        ],
    ),
    (
        '8',
        [
            ".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###.",
        ],
    ),
    (
        '9',
        [
            ".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##..",
        ],
    ),
    (
        'c',
        [
            ".....", ".....", ".###.", "#....", "#....", "#...#", ".###.",
        ],
    ),
    (
        'd',
        [
            "....#", "....#", ".##.#", "#..##", "#...#", "#...#", ".####",
        ],
    ),
    (
        'e',
        [
            ".....", ".....", ".###.", "#...#", "#####", "#....", ".###.",
        ],
    ),
    (
        'f',
        [
            "..##.", ".#..#", ".#...", "###..", ".#...", ".#...", ".#...",
        ],
    ),
    (
        'g',
        [
            ".....", ".....", ".####", "#...#", ".####", "....#", ".###.",
        ],
    ),
    (
        'h',
        [
            "#....", "#....", "#.##.", "##..#", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'i',
        [
            "..#..", ".....", ".##..", "..#..", "..#..", "..#..", ".###.",
        ],
    ),
    (
        'k',
        [
            "#....", "#....", "#..#.", "#.#..", "##...", "#.#..", "#..#.",
        ],
    ),
    (
        'l',
        [
            ".##..", "..#..", "..#..", "..#..", "..#..", "..#..", ".###.",
        ],
    ),
    (
        'n',
        [
            ".....", ".....", "#.##.", "##..#", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'o',
        [
            ".....", ".....", ".###.", "#...#", "#...#", "#...#", ".###.",
        ],
    ),
    (
        'p',
        [
            ".....", ".....", "####.", "#...#", "####.", "#....", "#....",
        ],
    ),
    (
        'r',
        [
            ".....", ".....", "#.##.", "##..#", "#....", "#....", "#....",
        ],
    ),
    (
        't',
        [
            ".#...", ".#...", "####.", ".#...", ".#...", ".#..#", "..##.",
        ],
    ),
    (
        'u',
        [
            ".....", ".....", "#...#", "#...#", "#...#", "#..##", ".##.#",
        ],
    ),
    (
        'w',
        [
            ".....", ".....", "#...#", "#...#", "#.#.#", "#.#.#", ".#.#.",
        ],
    ),
    (
        'z',
        [
            ".....", ".....", "#####", "...#.", "..#..", ".#...", "#####",
        ],
    ),
    (
        '+',
        [
            ".....", "..#..", "..#..", "#####", "..#..", "..#..", ".....",
        ],
    ),
    (
        '-',
        [
            ".....", ".....", ".....", "#####", ".....", ".....", ".....",
        ],
    ),
    (
        ',',
        [
            ".....", ".....", ".....", ".....", ".##..", "..#..", ".#...",
        ],
    ),
];

/// The rows of the glyph for `character`, or `None` if the font does not have it.
#[must_use]
pub fn glyph(character: char) -> Option<&'static [&'static str; GLYPH_HEIGHT]> {
    GLYPHS
        .iter()
        .find(|(known, _)| *known == character)
        .map(|(_, rows)| rows)
}

/// The lit pixels of `text` at `scale`, as (x, y) offsets from the top left of the text.
/// Characters that the font does not have show as empty space.
pub fn lit_pixels(text: &str, scale: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
    let advance = (GLYPH_WIDTH + 1) * scale;
    text.chars()
        .enumerate()
        .flat_map(move |(index, character)| {
            glyph(character).into_iter().flat_map(move |rows| {
                rows.iter().enumerate().flat_map(move |(row, line)| {
                    line.bytes()
                        .enumerate()
                        .filter(|(_, pixel)| *pixel == b'#')
                        .flat_map(move |(column, _)| {
                            let x = index * advance + column * scale;
                            let y = row * scale;
                            (0..scale)
                                .flat_map(move |dy| (0..scale).map(move |dx| (x + dx, y + dy)))
                        })
                })
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_has_the_right_size() {
        for (character, rows) in GLYPHS {
            assert!(
                rows.iter().all(|row| row.len() == GLYPH_WIDTH),
                "glyph {character:?}"
            );
        }
    }

    #[test]
    fn scales_and_advances() {
        let pixels: Vec<(usize, usize)> = lit_pixels(" -", 2).collect();
        let advance = (GLYPH_WIDTH + 1) * 2;
        assert_eq!(pixels.len(), 5 * 2 * 2);
        assert!(pixels.contains(&(advance, 6)));
        assert!(pixels.contains(&(advance + 9, 7)));
    }
}
