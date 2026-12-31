//! The sections of `YODESK.DTA` that are different from `DESKTOP.DAW`. The section of the zones
//! has all data of the zones, also the scripts.

use da_formats::GameData;
use da_formats::action::Command;
use da_formats::daw::Tag;
use da_formats::yoda::{NameForm, condition, instruction};
use da_formats::zone_extras::{CharacterPlacement, WAY_POINT_COUNT, ZoneExtras};

use super::{Bytes, NONE};

/// The class of the second item of a puzzle, which our reader does not keep.
pub(super) const CLASS_NOT_READ: u32 = u32::MAX;
/// A tile (none) and a number after the movement of a character, which our reader does not
/// keep. In the original files, two characters have other values.
pub(super) const CHARACTER_FIELDS_NOT_READ: [u8; 6] = [0xFF, 0xFF, 0, 0, 0, 0];

const OPCODES: std::ops::Range<u16> = 0..38;

pub(super) fn sections(game: &GameData) -> Vec<(Tag, Vec<u8>)> {
    let mut sections = vec![
        (Tag::STARTUP_IMAGE, game.startup_image.pixels.clone()),
        (Tag::SOUNDS, super::sounds(&game.sounds)),
        (Tag::TILES, super::tiles(game)),
        (Tag::ZONES, zones(game)),
        (Tag::PUZZLES, super::puzzles(game)),
        (Tag::CHARACTERS, super::characters(game)),
        (Tag::CHARACTER_WEAPONS, super::character_weapons(game)),
        (Tag::CHARACTER_AUX, super::character_damage(game)),
        (Tag::TILE_NAMES, super::tile_names(game)),
    ];
    if !game.name_forms.is_empty() {
        sections.push((Tag::TILE_GENDERS, name_forms(game)));
    }
    sections
}

fn zones(game: &GameData) -> Vec<u8> {
    let mut data = Bytes::of(game);
    data.count(game.zones.len());
    for (number, extras) in (0..).zip(&game.zone_extras) {
        let mut zone = data.empty();
        zone.u16(number);
        map(game, number, &mut zone);
        super::hotspot_list(
            game.hotspots.get(&number).map_or(&[], Vec::as_slice),
            &mut zone,
        );
        auxiliary(extras, &mut zone);
        scripts(game, number, &mut zone);
        data.u16(extras.planet);
        data.length(zone.0.len());
        data.raw(&zone.0);
    }
    data.0
}

/// A marker, and the length of the content with `counted` more bytes.
fn block(data: &mut Bytes, marker: [u8; 4], counted: usize, content: &Bytes) {
    data.raw(&marker);
    data.length(counted + content.0.len());
    data.raw(&content.0);
}

const MARKER_AND_LENGTH: usize = 8;

fn map(game: &GameData, number: u16, data: &mut Bytes) {
    let zone = &game.zones[usize::from(number)];
    let mut content = data.empty();
    content.count(zone.width);
    content.count(zone.height);
    content.u32(u32::from(zone.kind));
    content.u16(NONE);
    content.u16(game.zone_extras[usize::from(number)].planet);
    super::cells(&zone.cells, &mut content);
    block(data, *b"IZON", MARKER_AND_LENGTH, &content);
}

fn auxiliary(extras: &ZoneExtras, data: &mut Bytes) {
    let mut content = data.empty();
    content.u16(extras.zaux_flag);
    content.count(extras.characters.len());
    for placed in &extras.characters {
        placement(placed, &mut content);
    }
    content.list(&extras.zaux_items);
    content.list(&extras.goal_items);
    block(data, *b"IZAX", MARKER_AND_LENGTH, &content);
    for (marker, items) in [
        (*b"IZX2", &extras.zax2_items),
        (*b"IZX3", &extras.zax3_npcs),
    ] {
        let mut content = data.empty();
        content.list(items);
        block(data, marker, MARKER_AND_LENGTH, &content);
    }
    let mut content = data.empty();
    content.u16(extras.zax4_value);
    block(data, *b"IZX4", 0, &content);
}

fn placement(placed: &CharacterPlacement, data: &mut Bytes) {
    data.u16(placed.character);
    data.u16(placed.x);
    data.u16(placed.y);
    data.u16(placed.item_plus_one.cast_unsigned());
    data.u32(placed.drops_item);
    let points: [_; WAY_POINT_COUNT] = placed.way_points;
    for point in points {
        let (x, y) = point.map_or((u32::MAX, u32::MAX), |(x, y)| (x.into(), y.into()));
        data.u32(x);
        data.u32(y);
    }
}

fn scripts(game: &GameData, zone: u16, data: &mut Bytes) {
    let actions = game.actions.get(&zone).map_or(&[][..], Vec::as_slice);
    data.count(actions.len());
    for action in actions {
        let mut content = data.empty();
        commands(&action.conditions, condition, &mut content);
        commands(&action.instructions, instruction, &mut content);
        block(data, *b"IACT", 0, &content);
    }
}

/// The commands with the numbers of the file. Two of the shared numbers have two numbers in
/// the file; this takes the first one.
fn commands(commands: &[Command], shared: impl Fn(u16) -> Option<u16>, data: &mut Bytes) {
    let in_file = |command: &Command| Command {
        opcode: OPCODES
            .into_iter()
            .find(|&number| shared(number) == Some(command.opcode))
            .unwrap_or_else(|| panic!("the game does not have the command {command:?}")),
        ..command.clone()
    };
    let commands: Vec<_> = commands.iter().map(in_file).collect();
    super::commands(&commands, data);
}

fn name_forms(game: &GameData) -> Vec<u8> {
    let mut data = Bytes::default();
    for number in (0..).take(game.tiles.len()) {
        data.u16(match game.name_forms.get(&number) {
            None => 0,
            Some(NameForm::Feminine) => 1,
            Some(NameForm::NeuterOrPlural) => 2,
        });
    }
    data.0
}
