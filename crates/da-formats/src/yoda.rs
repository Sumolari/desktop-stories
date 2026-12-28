//! The parts of `YODESK.DTA` (Yoda Stories) that are not as in `DESKTOP.DAW`.
//!
//! The `ZONE` section has no length. It holds all data of the zones: a `u16` zone count, then
//! one record per zone:
//!
//! | Type  | Field                                                                       |
//! |-------|-----------------------------------------------------------------------------|
//! | `u16` | planet                                                                      |
//! | `u32` | length of the rest of the record                                            |
//! | `u16` | zone number                                                                 |
//! | -     | `IZON`, `u32` length, `u16` width, `u16` height, `u32` kind, `u16` counter (0xFFFF), `u16` planet, cells as in [`crate::zone`] |
//! | -     | `u16` hotspot count, hotspots as in [`crate::zone_extras`]                  |
//! | -     | `IZAX`, `u32` length with header, `u16` flag, `u16` count, characters, tile list (items), tile list (goal items) |
//! | -     | `IZX2`, `IZX3`, `IZX4` as in [`crate::zone_extras`]                         |
//! | -     | `u16` action count, actions as in [`crate::action`]                         |
//!
//! A character is `u16` character, `u16` x, `u16` y, `i16` 1 + item (-1 for none), `u32` flag
//! and 4 way points of `i32` x, `i32` y (-1 for none).
//!
//! `YODESK.EXE` does not use the enabled field of a hotspot: the kind tells whether the hotspot
//! is enabled at the start, and whether it has an argument (0x422140).
//!
//! The scripts have their own opcode numbers. The reader gives the numbers of
//! [`crate::opcode`] to all commands, so that one interpreter runs the scripts of the two games.
//!
//! `TGEN` has a `u16` for each tile: 1 when its name is feminine, and 2 when it is neuter (in
//! German) or plural (in French). The English files and the files for the Netherlands, which
//! are also in English, do not have it.

use std::collections::BTreeMap;
use std::fmt;

use crate::action::{self, Action, Command};
use crate::bytes::{read_u16_le, read_u32_le};
use crate::opcode::{conditions as c, instructions as i};
use crate::text::CodePage;
use crate::zone::{self, CELL_LEN, Zone};
use crate::zone_extras::{
    self, CharacterPlacement, HOTSPOT_LEN, Hotspot, Reader, WAY_POINT_COUNT, ZoneExtras,
    hotspot_kind,
};

const MARKER_LEN: usize = 4;
const RECORD_PLANET: usize = 0;
const RECORD_LEN: usize = 2;
const RECORD_START: usize = 6;
const ZONE_HEADER_LEN: usize = 20;

/// All zones of a data file, with the tables that `DESKTOP.DAW` has in other sections.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zones {
    pub zones: Vec<Zone>,
    pub hotspots: BTreeMap<u16, Vec<Hotspot>>,
    pub extras: Vec<ZoneExtras>,
    pub actions: BTreeMap<u16, Vec<Action>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Truncated { offset: usize },
    WrongNumber { zone: u16, number: u16 },
    MissingMarker { zone: u16, marker: &'static str },
    LengthMismatch { zone: u16 },
    UnknownOpcode { zone: u16, opcode: u16 },
    Extras(zone_extras::Error),
    Action(action::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { offset } => write!(f, "zone data ends at {offset}"),
            Self::WrongNumber { zone, number } => {
                write!(f, "the record of zone {zone} has the number {number}")
            }
            Self::MissingMarker { zone, marker } => write!(f, "zone {zone}: no {marker} marker"),
            Self::LengthMismatch { zone } => {
                write!(
                    f,
                    "zone {zone}: the record length does not match its content"
                )
            }
            Self::UnknownOpcode { zone, opcode } => {
                write!(f, "zone {zone}: unknown script opcode {opcode}")
            }
            Self::Extras(error) => error.fmt(f),
            Self::Action(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<zone_extras::Error> for Error {
    fn from(error: zone_extras::Error) -> Self {
        Self::Extras(error)
    }
}

impl From<action::Error> for Error {
    fn from(error: action::Error) -> Self {
        Self::Action(error)
    }
}

/// The length of the zone data at the start of `data`, if it starts with the zones of a
/// `YODESK.DTA` (the records have a header before the `IZON` marker).
#[must_use]
pub fn zone_data_len(data: &[u8]) -> Option<usize> {
    let count = read_u16_le(data, 0)?;
    let first_marker = 2 + RECORD_START + 2;
    if data.get(first_marker..first_marker + MARKER_LEN) != Some(b"IZON") {
        return None;
    }
    let len = (0..count).try_fold(2_usize, |offset, _| {
        let len = usize::try_from(read_u32_le(data, offset + RECORD_LEN)?).ok()?;
        offset.checked_add(RECORD_START)?.checked_add(len)
    })?;
    (len <= data.len()).then_some(len)
}

/// Reads the zone data, with texts in `page`.
///
/// # Errors
/// Returns an error when a record is damaged or a script has an opcode that is not known.
pub fn parse_zones(data: &[u8], page: CodePage) -> Result<Zones, Error> {
    let count = read_u16_le(data, 0).ok_or(Error::Truncated { offset: 0 })?;
    let mut offset = 2;
    let mut all = Zones::default();
    for zone in 0..count {
        let truncated = Error::Truncated { offset };
        let planet = read_u16_le(data, offset + RECORD_PLANET).ok_or(truncated.clone())?;
        let len = read_u32_le(data, offset + RECORD_LEN).ok_or(truncated.clone())? as usize;
        let start = offset + RECORD_START;
        let record = data.get(start..start + len).ok_or(truncated)?;
        parse_record(record, zone, planet, page, &mut all)?;
        offset = start + len;
    }
    Ok(all)
}

fn parse_record(
    record: &[u8],
    number: u16,
    planet: u16,
    page: CodePage,
    all: &mut Zones,
) -> Result<(), Error> {
    let mut reader = Reader::new("ZONE", record);
    let stored = reader.u16()?;
    if stored != number {
        return Err(Error::WrongNumber {
            zone: number,
            number: stored,
        });
    }
    let zone_start = reader.offset;
    let zone_len = marker(&mut reader, number, "IZON")?;
    let width = usize::from(reader.u16()?);
    let height = usize::from(reader.u16()?);
    let kind = reader.u16()?;
    let unknown = reader.u16()?;
    let expected = ZONE_HEADER_LEN + width * height * CELL_LEN;
    if zone_len != expected {
        return Err(Error::LengthMismatch { zone: number });
    }
    reader.offset = zone_start + ZONE_HEADER_LEN;
    let cells = zone::parse_cells(reader.bytes(expected - ZONE_HEADER_LEN)?);
    all.zones.push(Zone {
        width,
        height,
        kind,
        unknown,
        cells,
    });

    let count = usize::from(reader.u16()?);
    let mut hotspots = Reader::new("ZONE", reader.bytes(count * HOTSPOT_LEN)?);
    if count > 0 {
        let mut hotspots = hotspots.hotspots(count)?;
        hotspots.iter_mut().for_each(set_start_state);
        all.hotspots.insert(number, hotspots);
    }
    all.extras.push(parse_extras(&mut reader, number, planet)?);

    let count = usize::from(reader.u16()?);
    if count > 0 {
        let (mut actions, len) = action::parse_list(&record[reader.offset..], number, count, page)?;
        for action in &mut actions {
            translate(&mut action.conditions, number, condition)?;
            translate(&mut action.instructions, number, instruction)?;
        }
        all.actions.insert(number, actions);
        reader.offset += len;
    }
    if reader.offset != record.len() {
        return Err(Error::LengthMismatch { zone: number });
    }
    Ok(())
}

fn set_start_state(hotspot: &mut Hotspot) {
    hotspot.enabled = u16::from(!matches!(hotspot.kind, 0 | 1 | 2 | 5));
    if matches!(
        hotspot.kind,
        hotspot_kind::DOOR_OUT | hotspot_kind::TELEPORTER | 11
    ) {
        hotspot.argument = None;
    }
}

fn parse_extras(reader: &mut Reader<'_>, zone: u16, planet: u16) -> Result<ZoneExtras, Error> {
    marker(reader, zone, "IZAX")?;
    let zaux_flag = reader.u16()?;
    let count = reader.u16()?;
    let characters = (0..count)
        .map(|_| character(reader))
        .collect::<Result<_, _>>()?;
    let zaux_items = reader.tile_list()?;
    let goal_items = reader.tile_list()?;
    marker(reader, zone, "IZX2")?;
    let zax2_items = reader.tile_list()?;
    marker(reader, zone, "IZX3")?;
    let zax3_npcs = reader.tile_list()?;
    marker(reader, zone, "IZX4")?;
    Ok(ZoneExtras {
        planet,
        zaux_flag,
        characters,
        zaux_items,
        goal_items,
        zax2_items,
        zax3_npcs,
        zax4_value: reader.u16()?,
    })
}

fn character(reader: &mut Reader<'_>) -> Result<CharacterPlacement, zone_extras::Error> {
    let mut placement = CharacterPlacement {
        character: reader.u16()?,
        x: reader.u16()?,
        y: reader.u16()?,
        item_plus_one: reader.u16()?.cast_signed(),
        drops_item: reader.u32()?,
        way_points: [None; WAY_POINT_COUNT],
    };
    for point in &mut placement.way_points {
        let mut coordinate = || Ok(u16::try_from(reader.u32()?.cast_signed()).ok());
        *point = coordinate()?.zip(coordinate()?);
    }
    Ok(placement)
}

/// Reads a marker and gives the length after it.
fn marker(reader: &mut Reader<'_>, zone: u16, marker: &'static str) -> Result<usize, Error> {
    if reader.bytes(MARKER_LEN)? != marker.as_bytes() {
        return Err(Error::MissingMarker { zone, marker });
    }
    Ok(reader.u32()? as usize)
}

fn translate(
    commands: &mut [Command],
    zone: u16,
    shared: impl Fn(u16) -> Option<u16>,
) -> Result<(), Error> {
    for command in commands {
        let opcode = command.opcode;
        command.opcode = shared(opcode).ok_or(Error::UnknownOpcode { zone, opcode })?;
    }
    Ok(())
}

/// The shared number of a condition of `YODESK.EXE` (0x4238D0).
fn condition(opcode: u16) -> Option<u16> {
    Some(match opcode {
        0 => c::ZONE_SET_UP,
        1 => c::ZONE_ENTERED,
        2 => c::BUMP_INTO,
        3 => c::USE_ITEM_ON,
        4 => c::STANDING_ON,
        5 => c::COUNTER_IS,
        6 => c::RANDOM_IS,
        7 => c::RANDOM_ABOVE,
        8 => c::RANDOM_BELOW,
        9 => c::AFTER_ZONE_CHANGE,
        10 | 34 => c::TILE_AT_IS,
        11 => c::CHARACTER_IS_DEAD,
        12 => c::ALL_CHARACTERS_DEAD,
        13 => c::HAS_ITEM,
        14 => c::REQUIRED_ITEM_IS,
        15 => c::MISSION_ITEM_IS,
        16 => c::PUZZLE_SOLVED,
        17 => c::GAME_LOST,
        18 => c::GAME_WON,
        19 => c::HEALTH_BELOW,
        20 => c::HEALTH_ABOVE,
        21 => c::ALWAYS,
        22 => c::GIVEN_ITEM_IS,
        23 => c::USE_WRONG_ITEM_ON,
        24 => c::HERO_IS_AT,
        25 => c::SECTOR_COUNTER_IS,
        26 => c::SECTOR_COUNTER_BELOW,
        27 => c::SECTOR_COUNTER_ABOVE,
        28 => c::GAMES_WON_IS,
        29 => c::HOTSPOT_HOLDS_ITEM,
        30 => c::HAS_ANY_REQUIRED_ITEM,
        31 => c::COUNTER_IS_NOT,
        32 => c::RANDOM_IS_NOT,
        33 => c::SECTOR_COUNTER_IS_NOT,
        35 => c::GAMES_WON_ABOVE,
        _ => return None,
    })
}

/// The shared number of an instruction of `YODESK.EXE` (0x424240).
fn instruction(opcode: u16) -> Option<u16> {
    Some(match opcode {
        0 | 15 => i::PLACE_TILE,
        1 => i::REMOVE_TILE,
        2 => i::MOVE_TILE,
        3 => i::DRAW_TILE_OVER,
        4 => i::HERO_SAYS,
        5 => i::CHARACTER_SAYS,
        6 => i::REDRAW_CELL,
        7 => i::REDRAW_AREA,
        8 => i::UPDATE_SCREEN,
        9 => i::WAIT,
        10 => i::PLAY_SOUND,
        11 => i::NO_DROP_SOUND,
        12 => i::ROLL_RANDOM,
        13 => i::SET_COUNTER,
        14 => i::ADD_TO_COUNTER,
        16 => i::HIDE_HERO,
        17 => i::SHOW_HERO,
        18 => i::MOVE_HERO,
        19 => i::WALK_HERO,
        20 => i::DISABLE_ACTION,
        21 => i::ENABLE_HOTSPOT,
        22 => i::DISABLE_HOTSPOT,
        23 => i::ENABLE_CHARACTER,
        24 => i::DISABLE_CHARACTER,
        25 => i::ENABLE_ALL_CHARACTERS,
        26 => i::DISABLE_ALL_CHARACTERS,
        27 => i::TAKE_ITEM_AT,
        28 => i::ADD_ITEM,
        29 => i::REMOVE_ITEM,
        30 => i::MARK_PUZZLE_SOLVED,
        31 => i::WIN_GAME,
        32 => i::LOSE_GAME,
        33 => i::CHANGE_ZONE,
        34 => i::SET_SECTOR_COUNTER,
        35 => i::ADD_TO_SECTOR_COUNTER,
        36 => i::SET_RANDOM,
        37 => i::ADD_HEALTH,
        _ => return None,
    })
}

/// The form of an item name that is not masculine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameForm {
    Feminine,
    NeuterOrPlural,
}

/// Reads `TGEN`: the names of tiles that are not masculine.
#[must_use]
pub fn parse_name_forms(data: &[u8]) -> BTreeMap<u16, NameForm> {
    let (values, _) = data.as_chunks::<2>();
    (0..)
        .zip(values)
        .filter_map(|(tile, value)| {
            let form = match u16::from_le_bytes(*value) {
                1 => NameForm::Feminine,
                2 => NameForm::NeuterOrPlural,
                _ => return None,
            };
            Some((tile, form))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zone_extras::LeftItem;

    const NONE: u16 = 0xFFFF;

    fn u16s(values: &[u16]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    fn block(marker: [u8; 4], extra_len: usize, content: &[u8]) -> Vec<u8> {
        let mut data = marker.to_vec();
        data.extend(
            u32::try_from(content.len() + extra_len)
                .unwrap()
                .to_le_bytes(),
        );
        data.extend(content);
        data
    }

    /// A data file with one zone of one cell on planet 2: a hotspot, a character with an
    /// item and a way point, and an action with the condition `opcode`.
    fn zones(opcode: u16) -> Vec<u8> {
        let mut record = u16s(&[0]);
        record.extend(block(
            *b"IZON",
            8,
            &u16s(&[1, 1, 9, 0, NONE, 2, 7, NONE, 8]),
        ));
        record.extend(u16s(&[1, 6, 0, 0, 0, 1, 40]));
        let mut character = u16s(&[1, 1, 3, 4, 5, 60, 1, 0]);
        character.extend(u16s(&[6, 0, 7, 0]));
        character.extend(u16s(&[NONE; 12]));
        character.extend(u16s(&[1, 50, 1, 51]));
        record.extend(block(*b"IZAX", 8, &character));
        record.extend(block(*b"IZX2", 8, &u16s(&[1, 52])));
        record.extend(block(*b"IZX3", 8, &u16s(&[1, 53])));
        record.extend(block(*b"IZX4", 0, &u16s(&[1])));
        record.extend(u16s(&[1]));
        let mut commands = u16s(&[1, opcode, 1, 2, 3, 4, 5, 0]);
        commands.extend(u16s(&[1, 4, 0, 0, 0, 0, 0, 2]));
        commands.extend(b"\xA1!");
        let mut action = b"IACT\0\0\0\0".to_vec();
        action.extend(commands);
        record.extend(action);

        let mut data = u16s(&[1, 2]);
        data.extend(u32::try_from(record.len()).unwrap().to_le_bytes());
        data.extend(record);
        data
    }

    #[test]
    fn reads_all_parts_of_a_zone() {
        let data = zones(20);
        assert_eq!(zone_data_len(&data), Some(data.len()));
        let all = parse_zones(&data, CodePage::Windows1252).unwrap();
        assert_eq!(all.zones.len(), 1);
        assert_eq!(all.zones[0].kind, 9);
        assert_eq!(all.zones[0].cells, [[Some(7), None, Some(8)]]);
        assert_eq!(all.hotspots[&0][0].argument, Some(40));
        let extras = &all.extras[0];
        assert_eq!(extras.planet, 2);
        assert_eq!(extras.zaux_items, [50]);
        assert_eq!(extras.goal_items, [51]);
        assert_eq!(extras.zax2_items, [52]);
        assert_eq!(extras.zax3_npcs, [53]);
        assert_eq!(
            extras.characters,
            [CharacterPlacement {
                character: 3,
                x: 4,
                y: 5,
                item_plus_one: 60,
                drops_item: 1,
                way_points: [Some((6, 7)), None, None, None],
            }]
        );
        assert_eq!(extras.characters[0].left_item(), Some(LeftItem::Item(59)));
        let action = &all.actions[&0][0];
        assert_eq!(action.conditions[0].opcode, c::HEALTH_ABOVE);
        assert_eq!(action.conditions[0].arguments, [1, 2, 3, 4, 5]);
        assert_eq!(action.instructions[0].opcode, i::HERO_SAYS);
        assert_eq!(action.instructions[0].text, "¡!");
    }

    #[test]
    fn refuses_an_opcode_that_is_not_known() {
        assert_eq!(
            parse_zones(&zones(99), CodePage::Windows1252),
            Err(Error::UnknownOpcode {
                zone: 0,
                opcode: 99
            })
        );
    }

    #[test]
    fn zones_of_the_other_game_are_not_read() {
        let mut data = u16s(&[1]);
        data.extend(block(*b"IZON", 8, &[0; 16]));
        assert_eq!(zone_data_len(&data), None);
    }

    #[test]
    fn a_record_with_more_data_is_damaged() {
        let mut data = zones(20);
        data.extend([0; 2]);
        data[4] += 2;
        assert_eq!(
            parse_zones(&data, CodePage::Windows1252),
            Err(Error::LengthMismatch { zone: 0 })
        );
    }

    #[test]
    fn reads_the_forms_of_the_names() {
        assert_eq!(
            parse_name_forms(&u16s(&[0x1684, 1, 0, 2])),
            BTreeMap::from([(1, NameForm::Feminine), (3, NameForm::NeuterOrPlural)])
        );
    }
}
