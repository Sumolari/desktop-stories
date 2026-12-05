//! Icons of a 16-bit Windows program (`RT_GROUP_ICON` and `RT_ICON` resources).
//!
//! A group icon holds a 6-byte header (reserved, type, count) and then one 14-byte entry
//! for each image: width, height, colors, reserved, planes, bits per pixel, size and the
//! number of its `RT_ICON` resource. An `RT_ICON` is a `BITMAPINFOHEADER` (with the
//! height of the color image and the mask together), a palette of `RGBQUAD` entries, the
//! color image and then a 1-bit mask (the "AND" mask). Both images have their rows from
//! the bottom up, each row padded to 4 bytes. Windows draws a pixel with mask 0 in its
//! color; a pixel with mask 1 changes the screen pixel by an exclusive or with its color,
//! so black keeps the screen.

use std::collections::BTreeMap;

use crate::bytes::{read_u16_le, read_u32_le};
use crate::ne::{Error, Id, Resource};
use crate::palette::Rgb;

pub const ICON: u16 = 3;
pub const GROUP_ICON: u16 = 14;

const GROUP_HEADER_LEN: usize = 6;
const GROUP_ENTRY_ID: usize = 12;
const INFO_WIDTH: usize = 4;
const INFO_HEIGHT: usize = 8;
const INFO_BITS: usize = 14;
const RGBQUAD_LEN: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconPixel {
    Color(Rgb),
    /// The screen pixel, changed by an exclusive or with this color.
    Screen(Rgb),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub width: usize,
    pub height: usize,
    /// Row by row from the top left.
    pub pixels: Vec<IconPixel>,
}

/// The first image of each group icon with a number, by the group number.
///
/// # Errors
/// Returns an error when a group names an icon that does not exist, or an icon ends too
/// early.
pub fn icons(resources: &[Resource<'_>]) -> Result<BTreeMap<u16, Icon>, Error> {
    let images: BTreeMap<u16, &[u8]> = resources
        .iter()
        .filter_map(|resource| match (&resource.kind, &resource.id) {
            (Id::Number(ICON), Id::Number(id)) => Some((*id, resource.data)),
            _ => None,
        })
        .collect();
    let mut icons = BTreeMap::new();
    for resource in resources {
        let (Id::Number(GROUP_ICON), Id::Number(group)) = (&resource.kind, &resource.id) else {
            continue;
        };
        let truncated = |offset| Error::Truncated {
            what: "group icon",
            offset,
        };
        let entry_id = GROUP_HEADER_LEN + GROUP_ENTRY_ID;
        let id = read_u16_le(resource.data, entry_id).ok_or(truncated(entry_id))?;
        let image = images.get(&id).ok_or(truncated(entry_id))?;
        icons.insert(*group, icon(image)?);
    }
    Ok(icons)
}

fn icon(data: &[u8]) -> Result<Icon, Error> {
    let truncated = |offset| Error::Truncated {
        what: "icon",
        offset,
    };
    let field = |at| read_u32_le(data, at).ok_or(truncated(at));
    let header_len = to_usize(field(0)?);
    let width = to_usize(field(INFO_WIDTH)?);
    let height = to_usize(field(INFO_HEIGHT)?) / 2;
    let bits = usize::from(read_u16_le(data, INFO_BITS).ok_or(truncated(INFO_BITS))?);
    let palette_start = header_len;
    let image_start = palette_start + (1 << bits) * RGBQUAD_LEN;
    let row_len = |bits_per_pixel: usize| (width * bits_per_pixel).div_ceil(32) * 4;
    let mask_start = image_start + row_len(bits) * height;
    let end = mask_start + row_len(1) * height;
    if data.len() < end {
        return Err(truncated(data.len()));
    }
    let color = |index: usize| {
        let at = palette_start + index * RGBQUAD_LEN;
        Rgb {
            r: data[at + 2],
            g: data[at + 1],
            b: data[at],
        }
    };
    let value = |start: usize, bits_per_pixel: usize, x: usize, y: usize| {
        let row = start + row_len(bits_per_pixel) * (height - 1 - y);
        let bit = x * bits_per_pixel;
        let byte = data[row + bit / 8];
        let shift = 8 - bits_per_pixel - bit % 8;
        usize::from(byte >> shift) & ((1 << bits_per_pixel) - 1)
    };
    let pixels = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let rgb = color(value(image_start, bits, x, y));
            if value(mask_start, 1, x, y) == 0 {
                IconPixel::Color(rgb)
            } else {
                IconPixel::Screen(rgb)
            }
        })
        .collect();
    Ok(Icon {
        width,
        height,
        pixels,
    })
}

fn to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2 × 2 icon with 1 bit per pixel: palette black and white; the color image has
    /// white at the top left; the mask has the bottom right set.
    fn icon_data() -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&40u32.to_le_bytes());
        data.extend_from_slice(&2u32.to_le_bytes());
        data.extend_from_slice(&4u32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.resize(40, 0);
        data.extend_from_slice(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0]);
        // Color rows, bottom up: row 1 then row 0.
        data.extend_from_slice(&[0x00, 0, 0, 0, 0x80, 0, 0, 0]);
        // Mask rows, bottom up.
        data.extend_from_slice(&[0x40, 0, 0, 0, 0x00, 0, 0, 0]);
        data
    }

    #[test]
    fn a_group_gives_its_icon_with_the_mask_and_the_rows_from_the_top() {
        let image = icon_data();
        let mut group = vec![0, 0, 1, 0, 1, 0];
        group.extend_from_slice(&[2, 2, 2, 0, 1, 0, 1, 0]);
        group.extend_from_slice(&u32::try_from(image.len()).unwrap().to_le_bytes());
        group.extend_from_slice(&7u16.to_le_bytes());
        let resources = [
            Resource {
                kind: Id::Number(GROUP_ICON),
                id: Id::Number(200),
                data: &group,
            },
            Resource {
                kind: Id::Number(ICON),
                id: Id::Number(7),
                data: &image,
            },
        ];
        let icons = icons(&resources).unwrap();
        let white = Rgb {
            r: 255,
            g: 255,
            b: 255,
        };
        let black = Rgb { r: 0, g: 0, b: 0 };
        assert_eq!(
            icons[&200],
            Icon {
                width: 2,
                height: 2,
                pixels: vec![
                    IconPixel::Color(white),
                    IconPixel::Color(black),
                    IconPixel::Color(black),
                    IconPixel::Screen(black),
                ],
            }
        );
    }
}
