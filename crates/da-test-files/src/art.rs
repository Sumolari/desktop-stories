//! The pictures: one color for each group of tiles, with the tile number on it.

use da_formats::image::{IndexedImage, STARTUP_IMAGE_SIZE};
use da_formats::palette::{COLORS, Palette, Rgb};
use da_formats::tile::{TILE_PIXELS, TILE_SIZE};

pub const TRANSPARENT: u8 = 0;
pub const WHITE: u8 = 255;
/// The first color of a 6 × 6 × 6 color cube.
const CUBE: u8 = 16;
const DIGIT_WIDTH: usize = 3;
const DIGIT_HEIGHT: usize = 5;
const DIGIT_SCALE: usize = 2;
/// The rows of each digit, 3 bits each.
const DIGITS: [[u8; DIGIT_HEIGHT]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// The palette index of a color with parts from 0 to 5.
pub const fn color(r: u8, g: u8, b: u8) -> u8 {
    CUBE + r * 36 + g * 6 + b
}

/// Black, 15 dark blues, the color cube, and grays up to white.
pub fn palette() -> Palette {
    let mut colors = [Rgb { r: 0, g: 0, b: 0 }; COLORS];
    for (index, entry) in (0..=u8::MAX).zip(&mut colors) {
        *entry = match index {
            0..CUBE => Rgb {
                r: 0,
                g: 0,
                b: index * 4,
            },
            CUBE..=231 => {
                let cube = index - CUBE;
                Rgb {
                    r: cube / 36 * 51,
                    g: cube / 6 % 6 * 51,
                    b: cube % 6 * 51,
                }
            }
            _ => {
                let gray = u8::MAX - (u8::MAX - index) * 10;
                Rgb {
                    r: gray,
                    g: gray,
                    b: gray,
                }
            }
        };
    }
    Palette(colors)
}

/// A square with a border and the tile number. Outside the square the picture is
/// transparent when `margin` is not 0.
pub fn tile(number: u16, fill: u8, margin: usize) -> Box<[u8; TILE_PIXELS]> {
    let mut pixels = Box::new([TRANSPARENT; TILE_PIXELS]);
    let inside = margin..TILE_SIZE - margin;
    for y in inside.clone() {
        for x in inside.clone() {
            let on_border = [x, y]
                .iter()
                .any(|&at| at == inside.start || at + 1 == inside.end);
            pixels[y * TILE_SIZE + x] = if on_border && margin > 0 { WHITE } else { fill };
        }
    }
    let text = number.to_string();
    let advance = (DIGIT_WIDTH + 1) * DIGIT_SCALE;
    let left = (TILE_SIZE + DIGIT_SCALE - text.len() * advance) / 2;
    let top = (TILE_SIZE - DIGIT_HEIGHT * DIGIT_SCALE) / 2;
    for (place, digit) in text.bytes().enumerate() {
        let rows = DIGITS[usize::from(digit - b'0')];
        for y in 0..DIGIT_HEIGHT * DIGIT_SCALE {
            for x in 0..DIGIT_WIDTH * DIGIT_SCALE {
                if rows[y / DIGIT_SCALE] >> (DIGIT_WIDTH - 1 - x / DIGIT_SCALE) & 1 == 1 {
                    pixels[(top + y) * TILE_SIZE + left + place * advance + x] = WHITE;
                }
            }
        }
    }
    pixels
}

/// Squares, one in the other.
pub fn startup_image() -> IndexedImage {
    const STEP: usize = 24;
    let last = STARTUP_IMAGE_SIZE - 1;
    let ring = |x: usize, y: usize| x.min(y).min(last - x).min(last - y) / STEP;
    IndexedImage {
        width: STARTUP_IMAGE_SIZE,
        height: STARTUP_IMAGE_SIZE,
        pixels: (0..STARTUP_IMAGE_SIZE.pow(2))
            .map(|at| {
                let ring = ring(at % STARTUP_IMAGE_SIZE, at / STARTUP_IMAGE_SIZE);
                u8::try_from(ring).map_or(WHITE, |ring| color(ring % 6, 1, 5 - ring % 6))
            })
            .collect(),
    }
}
