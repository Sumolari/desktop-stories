//! Per-zone data outside the `ZONE` section: hotspots (`HTSP`) and the
//! auxiliary sections `ZAUX`, `ZAX2`, `ZAX3` and `ZAX4`.
//!
//! `HTSP`: for each zone that has hotspots: `u16` zone, `u16` count, then
//! 12-byte records (`u32` kind, `u16` x, `u16` y, `u16` enabled, `u16` argument,
//! `0xFFFF` for none). After the last zone: `0xFFFF`.
//!
//! The auxiliary sections have one record for each zone, in zone order. Each
//! record has a 4-byte marker and a `u32` length. In `ZAUX`, `ZAX2` and `ZAX3`
//! the length includes the 8-byte header; in `ZAX4` it does not.
//!
//! | Section | Marker | Content                                                                      |
//! |---------|--------|------------------------------------------------------------------------------|
//! | `ZAUX`  | `IZAX` | `u16` flag, `u16` count, (`u16` character, `u16` x, `u16` y) × count, tile list |
//! | `ZAX2`  | `IZX2` | tile list                                                                    |
//! | `ZAX3`  | `IZX3` | tile list                                                                    |
//! | `ZAX4`  | `IZX4` | `u16` value                                                                  |
//!
//! A tile list is a `u16` count followed by that many `u16` tile numbers.

use std::collections::BTreeMap;
use std::fmt;

use crate::bytes::{read_u16_le, read_u32_le};

const NONE: u16 = 0xFFFF;
const RECORD_HEADER_LEN: usize = 8;

/// Hotspot kinds with a known meaning.
pub mod hotspot_kind {
    /// Entrance to the zone in the argument. Confirmed: the town doors lead to the buildings.
    pub const DOOR_IN: u32 = 9;
    /// Exit back to the zone that the hero came from. No argument. 163 of the 164 zones
    /// that a door leads to have exactly one.
    pub const DOOR_OUT: u32 = 10;
    /// Tunnel entrance, in the A zone of a tunnel. The argument is the B zone. Confirmed
    /// in `DESKADV.EXE` (code segment 4, 0x2BF0): the hero comes out on the first
    /// [`TUNNEL_EXIT`] of the B zone.
    pub const TUNNEL_ENTRANCE: u32 = 3;
    /// Tunnel exit, in the B zone of a tunnel. The argument is the A zone. The hero goes
    /// back to the first [`TUNNEL_ENTRANCE`] of the A zone.
    pub const TUNNEL_EXIT: u32 = 4;
    /// Teleporter. With the locator as the first item, a step onto it opens the world map
    /// (`seg4:0x807E`), and a click on a kind 1 cell with a teleporter takes the hero to
    /// the first enabled teleporter of that zone (`seg4:0x532A`).
    pub const TELEPORTER: u32 = 13;
    /// Kinds that hold an item tile in the argument. The original game gives the item when
    /// the hero walks onto the cell, or bumps into a tile there that is not an object or a
    /// character. Confirmed in `DESKADV.EXE` (code segment 4, jump tables at 0x757C and
    /// 0x7E10). All arguments of these kinds in the original data are item or weapon
    /// tiles.
    pub const GIVES_ITEM: [u32; 6] = [0, 2, 5, 6, 8, 11];
}

/// The item that a character leaves in its cell when it dies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftItem {
    Item(u16),
    /// The item of the first hotspot of kind 0 of the zone that has one.
    OfZone,
}

impl CharacterPlacement {
    #[must_use]
    pub fn left_item(&self) -> Option<LeftItem> {
        if self.drops_item == 0 {
            return None;
        }
        match u16::try_from(self.item_plus_one).ok()? {
            0 => Some(LeftItem::OfZone),
            number => Some(LeftItem::Item(number - 1)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotspot {
    /// Raw kind. See [`hotspot_kind`] for the values that are known.
    pub kind: u32,
    pub x: u16,
    pub y: u16,
    /// Not the word of the file, which is always 1: the programs do not use it. At the start,
    /// the kind tells whether the hotspot is enabled and whether it has an argument
    /// (`seg3:0x1526`, Yoda Stories 0x422140). The places of the items (kinds 0, 1, 2 and 5)
    /// wait for the world generator or a script.
    pub enabled: u16,
    /// Depends on the kind; for some kinds it is a zone number.
    pub argument: Option<u16>,
}

pub const WAY_POINT_COUNT: usize = 4;
pub(crate) const HOTSPOT_LEN: usize = 12;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CharacterPlacement {
    /// Number of an entry in the `CHAR` section.
    pub character: u16,
    pub x: u16,
    pub y: u16,
    /// Yoda Stories only: 1 + the item that the character leaves when it dies, 0 for the item
    /// of the zone, and -1 for none.
    pub item_plus_one: i16,
    /// Yoda Stories only: 1 when the character leaves an item.
    pub drops_item: u32,
    /// Yoda Stories only: the cells of the round of a character that walks one.
    pub way_points: [Option<(u16, u16)>; WAY_POINT_COUNT],
}

/// The auxiliary data of one zone. The fields have the names of their sections,
/// because their purpose in the game is not confirmed yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZoneExtras {
    /// Yoda Stories only: the planet of the zone.
    pub planet: u16,
    /// 0 or 1 in the original data.
    pub zaux_flag: u16,
    pub characters: Vec<CharacterPlacement>,
    /// Item tiles.
    pub zaux_items: Vec<u16>,
    /// Yoda Stories only: item tiles for the goal.
    pub goal_items: Vec<u16>,
    /// Item tiles.
    pub zax2_items: Vec<u16>,
    /// Tiles of non-enemy characters.
    pub zax3_npcs: Vec<u16>,
    /// 1 for every zone in the original data, except one zone of Yoda Stories for the
    /// Netherlands. The engine does not use it.
    pub zax4_value: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Truncated {
        section: &'static str,
        offset: usize,
    },
    MissingMarker {
        section: &'static str,
        zone: usize,
    },
    LengthMismatch {
        section: &'static str,
        zone: usize,
    },
    CountMismatch {
        section: &'static str,
        records: usize,
        zones: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { section, offset } => write!(f, "{section}: data ends at {offset}"),
            Self::MissingMarker { section, zone } => {
                write!(f, "{section}: zone {zone} has no record marker")
            }
            Self::LengthMismatch { section, zone } => write!(
                f,
                "{section}: the record length of zone {zone} does not match its content"
            ),
            Self::CountMismatch {
                section,
                records,
                zones,
            } => write!(f, "{section}: {records} records for {zones} zones"),
        }
    }
}

impl std::error::Error for Error {}

/// Reads `HTSP`: the hotspots, by zone number. Zones without hotspots are not in the map.
///
/// # Errors
/// Returns an error when the data ends before the end marker.
pub fn parse_hotspots(data: &[u8]) -> Result<BTreeMap<u16, Vec<Hotspot>>, Error> {
    let mut reader = Reader::new("HTSP", data);
    let mut zones = BTreeMap::new();
    loop {
        let zone = reader.u16()?;
        if zone == NONE {
            return Ok(zones);
        }
        let count = reader.u16()?;
        let hotspots = reader.hotspots(usize::from(count))?;
        zones.insert(zone, hotspots);
    }
}

/// The four auxiliary sections, as they are in the game data file.
#[derive(Debug, Clone, Copy)]
pub struct AuxSections<'a> {
    pub zaux: &'a [u8],
    pub zax2: &'a [u8],
    pub zax3: &'a [u8],
    pub zax4: &'a [u8],
}

/// Reads the auxiliary sections. Each section must have one record for each zone.
///
/// # Errors
/// Returns an error when a record is damaged or a section does not have `zone_count` records.
pub fn parse_zone_extras(
    sections: AuxSections<'_>,
    zone_count: usize,
) -> Result<Vec<ZoneExtras>, Error> {
    let zaux = records("ZAUX", sections.zaux, *b"IZAX", true, zone_count)?;
    let zax2 = records("ZAX2", sections.zax2, *b"IZX2", true, zone_count)?;
    let zax3 = records("ZAX3", sections.zax3, *b"IZX3", true, zone_count)?;
    let zax4 = records("ZAX4", sections.zax4, *b"IZX4", false, zone_count)?;

    (0..zone_count)
        .map(|zone| {
            let mut extras = ZoneExtras::default();

            let mut reader = Reader::new("ZAUX", zaux[zone]);
            extras.zaux_flag = reader.u16()?;
            let count = reader.u16()?;
            extras.characters = (0..count)
                .map(|_| {
                    Ok(CharacterPlacement {
                        character: reader.u16()?,
                        x: reader.u16()?,
                        y: reader.u16()?,
                        ..CharacterPlacement::default()
                    })
                })
                .collect::<Result<_, Error>>()?;
            extras.zaux_items = reader.tile_list()?;
            reader.expect_end(zone)?;

            let mut reader = Reader::new("ZAX2", zax2[zone]);
            extras.zax2_items = reader.tile_list()?;
            reader.expect_end(zone)?;

            let mut reader = Reader::new("ZAX3", zax3[zone]);
            extras.zax3_npcs = reader.tile_list()?;
            reader.expect_end(zone)?;

            let mut reader = Reader::new("ZAX4", zax4[zone]);
            extras.zax4_value = reader.u16()?;
            reader.expect_end(zone)?;

            Ok(extras)
        })
        .collect()
}

/// Splits a section into the content of its records.
fn records<'a>(
    section: &'static str,
    data: &'a [u8],
    marker: [u8; 4],
    length_includes_header: bool,
    zone_count: usize,
) -> Result<Vec<&'a [u8]>, Error> {
    let mut contents = Vec::with_capacity(zone_count);
    let mut offset = 0;
    while offset < data.len() {
        let zone = contents.len();
        if data.get(offset..offset + marker.len()) != Some(&marker[..]) {
            return Err(Error::MissingMarker { section, zone });
        }
        let length =
            read_u32_le(data, offset + 4).ok_or(Error::Truncated { section, offset })? as usize;
        let start = offset + RECORD_HEADER_LEN;
        let end = if length_includes_header {
            offset + length
        } else {
            start + length
        };
        if end < start {
            return Err(Error::LengthMismatch { section, zone });
        }
        contents.push(
            data.get(start..end)
                .ok_or(Error::Truncated { section, offset })?,
        );
        offset = end;
    }
    if contents.len() != zone_count {
        return Err(Error::CountMismatch {
            section,
            records: contents.len(),
            zones: zone_count,
        });
    }
    Ok(contents)
}

pub(crate) struct Reader<'a> {
    section: &'static str,
    data: &'a [u8],
    pub(crate) offset: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(section: &'static str, data: &'a [u8]) -> Self {
        Self {
            section,
            data,
            offset: 0,
        }
    }

    fn truncated(&self) -> Error {
        Error::Truncated {
            section: self.section,
            offset: self.offset,
        }
    }

    pub(crate) fn bytes(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let bytes = self
            .data
            .get(self.offset..self.offset + len)
            .ok_or_else(|| self.truncated())?;
        self.offset += len;
        Ok(bytes)
    }

    pub(crate) fn u16(&mut self) -> Result<u16, Error> {
        let value = read_u16_le(self.data, self.offset).ok_or_else(|| self.truncated())?;
        self.offset += 2;
        Ok(value)
    }

    pub(crate) fn u32(&mut self) -> Result<u32, Error> {
        let value = read_u32_le(self.data, self.offset).ok_or_else(|| self.truncated())?;
        self.offset += 4;
        Ok(value)
    }

    pub(crate) fn hotspots(&mut self, count: usize) -> Result<Vec<Hotspot>, Error> {
        (0..count)
            .map(|_| {
                let kind = self.u32()?;
                let (x, y) = (self.u16()?, self.u16()?);
                let _enabled = self.u16()?;
                let argument = Some(self.u16()?).filter(|&value| value != NONE);
                let has_argument =
                    !matches!(kind, hotspot_kind::DOOR_OUT | hotspot_kind::TELEPORTER | 11);
                Ok(Hotspot {
                    kind,
                    x,
                    y,
                    enabled: u16::from(!matches!(kind, 0 | 1 | 2 | 5)),
                    argument: argument.filter(|_| has_argument),
                })
            })
            .collect()
    }

    pub(crate) fn tile_list(&mut self) -> Result<Vec<u16>, Error> {
        let count = self.u16()?;
        (0..count).map(|_| self.u16()).collect()
    }

    fn expect_end(&self, zone: usize) -> Result<(), Error> {
        if self.offset == self.data.len() {
            Ok(())
        } else {
            Err(Error::LengthMismatch {
                section: self.section,
                zone,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16s(values: &[u16]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    fn record(marker: [u8; 4], content: &[u8], length_includes_header: bool) -> Vec<u8> {
        let length = content.len() + if length_includes_header { 8 } else { 0 };
        let mut data = marker.to_vec();
        data.extend_from_slice(&u32::try_from(length).unwrap().to_le_bytes());
        data.extend_from_slice(content);
        data
    }

    #[test]
    fn reads_hotspots_by_zone() {
        let mut data = u16s(&[2, 2]);
        data.extend(3_u32.to_le_bytes());
        data.extend(u16s(&[7, 2, 1, 3]));
        data.extend(12_u32.to_le_bytes());
        data.extend(u16s(&[7, 8, 1, NONE, NONE]));
        let zones = parse_hotspots(&data).unwrap();
        assert_eq!(zones.len(), 1);
        assert_eq!(
            zones[&2],
            [
                Hotspot {
                    kind: 3,
                    x: 7,
                    y: 2,
                    enabled: 1,
                    argument: Some(3)
                },
                Hotspot {
                    kind: 12,
                    x: 7,
                    y: 8,
                    enabled: 1,
                    argument: None
                },
            ]
        );
    }

    #[test]
    fn the_kind_of_a_hotspot_gives_its_state_at_the_start() {
        let read = |kind: u32| {
            let mut data = u16s(&[0, 1]);
            data.extend(kind.to_le_bytes());
            data.extend(u16s(&[4, 1, 1, 451, NONE]));
            let hotspot = parse_hotspots(&data).unwrap()[&0][0];
            (hotspot.enabled, hotspot.argument)
        };
        for kind in [0, 1, 2, 5] {
            assert_eq!(read(kind), (0, Some(451)), "kind {kind}");
        }
        for kind in [3, 4, 6, 7, 8, 9, 12] {
            assert_eq!(read(kind), (1, Some(451)), "kind {kind}");
        }
        for kind in [10, 11, 13] {
            assert_eq!(read(kind), (1, None), "kind {kind}");
        }
    }

    #[test]
    fn hotspots_need_end_marker() {
        assert!(matches!(
            parse_hotspots(&u16s(&[0, 0])),
            Err(Error::Truncated { .. })
        ));
    }

    fn sections_for_one_zone() -> [Vec<u8>; 4] {
        [
            record(*b"IZAX", &u16s(&[1, 1, 17, 7, 11, 2, 645, 1075]), true),
            record(*b"IZX2", &u16s(&[1, 67]), true),
            record(*b"IZX3", &u16s(&[0]), true),
            record(*b"IZX4", &u16s(&[1]), false),
        ]
    }

    fn aux(sections: &[Vec<u8>; 4]) -> AuxSections<'_> {
        AuxSections {
            zaux: &sections[0],
            zax2: &sections[1],
            zax3: &sections[2],
            zax4: &sections[3],
        }
    }

    #[test]
    fn reads_zone_extras() {
        let sections = sections_for_one_zone();
        let extras = parse_zone_extras(aux(&sections), 1).unwrap();
        assert_eq!(
            extras,
            [ZoneExtras {
                zaux_flag: 1,
                characters: vec![CharacterPlacement {
                    character: 17,
                    x: 7,
                    y: 11,
                    ..CharacterPlacement::default()
                }],
                zaux_items: vec![645, 1075],
                zax2_items: vec![67],
                zax3_npcs: vec![],
                zax4_value: 1,
                ..ZoneExtras::default()
            }]
        );
    }

    #[test]
    fn rejects_wrong_record_count() {
        let sections = sections_for_one_zone();
        assert_eq!(
            parse_zone_extras(aux(&sections), 2).unwrap_err(),
            Error::CountMismatch {
                section: "ZAUX",
                records: 1,
                zones: 2
            }
        );
    }

    #[test]
    fn rejects_content_longer_than_its_fields() {
        let mut sections = sections_for_one_zone();
        sections[1] = record(*b"IZX2", &u16s(&[1, 67, 99]), true);
        assert_eq!(
            parse_zone_extras(aux(&sections), 1).unwrap_err(),
            Error::LengthMismatch {
                section: "ZAX2",
                zone: 0
            }
        );
    }
}
