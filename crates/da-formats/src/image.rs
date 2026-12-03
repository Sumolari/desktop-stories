use std::fmt;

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
}
