use std::fmt;

use crate::palette::Palette;

/// An image that stores one palette index for each pixel, row by row from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

pub const STARTUP_IMAGE_SIZE: usize = 288;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrongSize {
    pub expected: usize,
    pub actual: usize,
}

impl fmt::Display for WrongSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "expected {} bytes, found {}", self.expected, self.actual)
    }
}

impl std::error::Error for WrongSize {}

impl IndexedImage {
    /// Reads the `STUP` section: the start-up image, 288 × 288 pixels.
    ///
    /// # Errors
    /// Returns an error when the data does not have exactly one byte for each pixel.
    pub fn startup(data: &[u8]) -> Result<Self, WrongSize> {
        let expected = STARTUP_IMAGE_SIZE * STARTUP_IMAGE_SIZE;
        if data.len() != expected {
            return Err(WrongSize {
                expected,
                actual: data.len(),
            });
        }
        Ok(Self {
            width: STARTUP_IMAGE_SIZE,
            height: STARTUP_IMAGE_SIZE,
            pixels: data.to_vec(),
        })
    }

    /// Converts to 4 bytes for each pixel: red, green, blue, alpha (always opaque).
    #[must_use]
    pub fn to_rgba(&self, palette: &Palette) -> Vec<u8> {
        self.pixels
            .iter()
            .flat_map(|&index| {
                let color = palette.color(index);
                [color.r, color.g, color.b, u8::MAX]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{COLORS, Rgb};

    #[test]
    fn converts_indices_to_rgba() {
        let mut colors = [Rgb { r: 0, g: 0, b: 0 }; COLORS];
        colors[5] = Rgb { r: 1, g: 2, b: 3 };
        let image = IndexedImage {
            width: 2,
            height: 1,
            pixels: vec![5, 0],
        };
        assert_eq!(
            image.to_rgba(&Palette(colors)),
            [1, 2, 3, 255, 0, 0, 0, 255]
        );
    }
}
