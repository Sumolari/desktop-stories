//! Bitmaps of a 16-bit Windows program (`RT_BITMAP` resources): a `BITMAPINFOHEADER`, a
//! palette of `RGBQUAD` entries, and the image with its rows from the bottom up, each row
//! padded to 4 bytes.

use std::collections::BTreeMap;

use crate::bytes::{read_u16_le, read_u32_le};
use crate::ne::{Error, Id, Resource};
use crate::palette::Rgb;

pub const BITMAP: u16 = 2;

const INFO_WIDTH: usize = 4;
const INFO_HEIGHT: usize = 8;
const INFO_BITS: usize = 14;
const INFO_COLORS_USED: usize = 32;
const RGBQUAD_LEN: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    /// Row by row from the top left.
    pub pixels: Vec<Rgb>,
}

/// The bitmaps that have a name, by name. Bitmaps with other than 1, 4 or 8 bits for each
/// pixel are left out.
///
/// # Errors
/// Returns an error when a bitmap ends too early.
pub fn bitmaps(resources: &[Resource<'_>]) -> Result<BTreeMap<String, Bitmap>, Error> {
    resources
        .iter()
        .filter_map(|resource| match (&resource.kind, &resource.id) {
            (Id::Number(BITMAP), Id::Name(name)) => Some((name, resource.data)),
            _ => None,
        })
        .filter_map(|(name, data)| {
            Some(
                bitmap(data)
                    .transpose()?
                    .map(|bitmap| (name.clone(), bitmap)),
            )
        })
        .collect()
}

fn bitmap(data: &[u8]) -> Result<Option<Bitmap>, Error> {
    let truncated = |offset| Error::Truncated {
        what: "bitmap",
        offset,
    };
    let field = |at| read_u32_le(data, at).ok_or(truncated(at));
    let header_len = to_usize(field(0)?);
    let width = to_usize(field(INFO_WIDTH)?);
    let height = to_usize(field(INFO_HEIGHT)?);
    let bits = usize::from(read_u16_le(data, INFO_BITS).ok_or(truncated(INFO_BITS))?);
    if !matches!(bits, 1 | 4 | 8) {
        return Ok(None);
    }
    let colors = match to_usize(field(INFO_COLORS_USED)?) {
        0 => 1 << bits,
        used => used,
    };
    let image_start = header_len + colors * RGBQUAD_LEN;
    let row_len = (width * bits).div_ceil(32) * 4;
    let end = image_start + row_len * height;
    if data.len() < end {
        return Err(truncated(data.len()));
    }
    let color = |index: usize| {
        let at = header_len + index.min(colors - 1) * RGBQUAD_LEN;
        Rgb {
            r: data[at + 2],
            g: data[at + 1],
            b: data[at],
        }
    };
    let pixels = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let row = image_start + row_len * (height - 1 - y);
            let bit = x * bits;
            let shift = 8 - bits - bit % 8;
            color(usize::from(data[row + bit / 8] >> shift) & ((1 << bits) - 1))
        })
        .collect();
    Ok(Some(Bitmap {
        width,
        height,
        pixels,
    }))
}

fn to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 3 × 2 bitmap with 4 bits per pixel and 2 palette colors: the bottom row is
    /// stored first.
    fn bitmap_data() -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&40u32.to_le_bytes());
        data.extend_from_slice(&3u32.to_le_bytes());
        data.extend_from_slice(&2u32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&4u16.to_le_bytes());
        data.extend_from_slice(&[0; 16]);
        data.extend_from_slice(&2u32.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&[0, 0, 0, 0, 255, 255, 255, 0]);
        data.extend_from_slice(&[0x10, 0x10, 0, 0]);
        data.extend_from_slice(&[0x01, 0x00, 0, 0]);
        data
    }

    #[test]
    fn reads_the_rows_from_the_bottom_up() {
        let data = bitmap_data();
        let resources = [Resource {
            kind: Id::Number(BITMAP),
            id: Id::Name("TEST".into()),
            data: &data,
        }];
        let bitmaps = bitmaps(&resources).unwrap();
        let black = Rgb { r: 0, g: 0, b: 0 };
        let white = Rgb {
            r: 255,
            g: 255,
            b: 255,
        };
        assert_eq!(
            bitmaps["TEST"],
            Bitmap {
                width: 3,
                height: 2,
                pixels: vec![black, white, black, white, black, white],
            }
        );
    }

    #[test]
    fn a_bitmap_that_ends_too_early_is_an_error() {
        let mut data = bitmap_data();
        data.pop();
        data.pop();
        data.pop();
        data.pop();
        assert!(bitmap(&data).is_err());
    }
}
