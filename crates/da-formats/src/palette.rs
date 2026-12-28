//! The 256-color palette. It is not in the `.DAW` file but in the game
//! executable, as 256 entries of blue, green, red and a zero byte.

use std::collections::HashSet;
use std::fmt;

pub const COLORS: usize = 256;
const ENTRY_LEN: usize = 4;
pub const PALETTE_LEN: usize = COLORS * ENTRY_LEN;
/// A real palette has many different colors; zero-filled or repeated data does not.
const MIN_DISTINCT_COLORS: usize = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette(pub [Rgb; COLORS]);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NotFound,
    Ambiguous { offsets: Vec<usize> },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "no palette found in the executable"),
            Self::Ambiguous { offsets } => {
                write!(f, "more than one possible palette, at offsets {offsets:?}")
            }
        }
    }
}

impl std::error::Error for Error {}

impl Palette {
    #[must_use]
    pub fn from_bgrx(bytes: &[u8; PALETTE_LEN]) -> Self {
        Self(std::array::from_fn(|i| {
            let entry = &bytes[i * ENTRY_LEN..];
            Rgb {
                r: entry[2],
                g: entry[1],
                b: entry[0],
            }
        }))
    }

    /// Finds the palette in the game executable.
    ///
    /// # Errors
    /// Returns an error when no block, or more than one block, has the shape of a palette.
    pub fn find_in_executable(exe: &[u8]) -> Result<(usize, Self), Error> {
        let quick = QuickCheck::new(exe);
        let mut candidates: Vec<(usize, &[u8; PALETTE_LEN])> = exe
            .windows(PALETTE_LEN)
            .enumerate()
            .filter(|(offset, _)| quick.can_be_palette(*offset))
            .filter_map(|(offset, block)| Some((offset, block.first_chunk::<PALETTE_LEN>()?)))
            .filter(|(_, block)| looks_like_palette(block))
            .collect();
        if candidates.len() > 1 {
            candidates.retain(|(_, block)| is_from_black_to_white(block));
        }
        match candidates.as_slice() {
            [] => Err(Error::NotFound),
            [(offset, block)] => Ok((*offset, Self::from_bgrx(block))),
            _ => Err(Error::Ambiguous {
                offsets: candidates.iter().map(|(offset, _)| *offset).collect(),
            }),
        }
    }

    #[must_use]
    pub fn color(&self, index: u8) -> Rgb {
        self.0[usize::from(index)]
    }
}

/// Two tables that reject most offsets before [`looks_like_palette`], with the same
/// result: the check of each offset with a set of 256 colors took 62 ms on the Apple TV HD.
struct QuickCheck {
    /// At each byte: the bytes from it, in steps of [`ENTRY_LEN`], that are zero.
    zeros: Vec<usize>,
    /// At each byte: the entries up to it, in steps of [`ENTRY_LEN`], whose color differs
    /// from the entry before.
    changes: Vec<usize>,
}

impl QuickCheck {
    fn new(exe: &[u8]) -> Self {
        let mut zeros = vec![0; exe.len() + ENTRY_LEN];
        for at in (0..exe.len()).rev() {
            if exe[at] == 0 {
                zeros[at] = zeros[at + ENTRY_LEN] + 1;
            }
        }
        let mut changes = vec![0; exe.len()];
        for at in ENTRY_LEN..exe.len().saturating_sub(2) {
            let differs = exe[at..at + 3] != exe[at - ENTRY_LEN..at - ENTRY_LEN + 3];
            changes[at] = changes[at - ENTRY_LEN] + usize::from(differs);
        }
        Self { zeros, changes }
    }

    /// False when the block at `offset` cannot pass [`looks_like_palette`]: an entry has no
    /// zero byte, or the block has fewer color changes than [`MIN_DISTINCT_COLORS`] - 1 (a
    /// block has at most one more color than changes).
    fn can_be_palette(&self, offset: usize) -> bool {
        let last = offset + PALETTE_LEN - ENTRY_LEN;
        self.zeros[offset + 3] >= COLORS
            && self.changes[last] - self.changes[offset] + 1 >= MIN_DISTINCT_COLORS
    }
}

/// The first and the last color of a Windows palette. A 32-bit program has other data with
/// the shape of a palette, but not with these two colors.
fn is_from_black_to_white(block: &[u8; PALETTE_LEN]) -> bool {
    block.starts_with(&[0; ENTRY_LEN]) && block.ends_with(&[0xFF, 0xFF, 0xFF, 0])
}

fn looks_like_palette(block: &[u8; PALETTE_LEN]) -> bool {
    let (entries, _) = block.as_chunks::<ENTRY_LEN>();
    if entries.iter().any(|entry| entry[3] != 0) {
        return false;
    }
    let distinct: HashSet<&[u8]> = entries.iter().map(|entry| &entry[..3]).collect();
    distinct.len() >= MIN_DISTINCT_COLORS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette_bytes() -> Vec<u8> {
        (0..COLORS)
            .flat_map(|i| {
                let i = u8::try_from(i).unwrap();
                [i, i.wrapping_add(1), i.wrapping_add(2), 0]
            })
            .collect()
    }

    #[test]
    fn reads_blue_green_red_order() {
        let palette = Palette::from_bgrx(palette_bytes().as_slice().try_into().unwrap());
        assert_eq!(
            palette.color(10),
            Rgb {
                r: 12,
                g: 11,
                b: 10
            }
        );
    }

    #[test]
    fn finds_palette_between_other_data() {
        let mut exe = vec![0xAA; 100];
        exe.extend(palette_bytes());
        exe.extend([0xAA; 100]);
        let (offset, palette) = Palette::find_in_executable(&exe).unwrap();
        assert_eq!(offset, 100);
        assert_eq!(palette.color(0), Rgb { r: 2, g: 1, b: 0 });
    }

    #[test]
    fn of_two_blocks_the_palette_is_from_black_to_white() {
        let mut palette = palette_bytes();
        palette[..ENTRY_LEN].fill(0);
        palette[PALETTE_LEN - ENTRY_LEN..].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0]);
        let mut exe = palette_bytes();
        exe.extend([0xAA; 100]);
        exe.extend(palette);
        let (offset, _) = Palette::find_in_executable(&exe).unwrap();
        assert_eq!(offset, PALETTE_LEN + 100);
    }

    #[test]
    fn accepts_input_shorter_than_a_palette() {
        assert_eq!(
            Palette::find_in_executable(&[0; 10]).unwrap_err(),
            Error::NotFound
        );
    }

    #[test]
    fn reports_missing_palette() {
        assert_eq!(
            Palette::find_in_executable(&[0; 4096]).unwrap_err(),
            Error::NotFound
        );
    }
}
