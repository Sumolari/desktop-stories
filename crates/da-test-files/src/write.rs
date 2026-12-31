//! Writes the data file of a game (`DESKTOP.DAW` or `YODESK.DTA`). The layouts are in the
//! modules of `da_formats` that read them.

mod yoda;

use std::collections::BTreeMap;

use da_formats::action::{Action, Command};
use da_formats::character::CharacterKind;
use da_formats::daw::Tag;
use da_formats::text::CodePage;
use da_formats::zone::{Cell, Zone};
use da_formats::zone_extras::{Hotspot, ZoneExtras};
use da_formats::{GameData, GameKind};

const VERSION: u32 = 0x200;
const NONE: u16 = 0xFFFF;
const NAME_LEN: usize = 16;
const YODA_TILE_NAME_LEN: usize = 24;

/// The data file, with the sections in the order of the original.
#[must_use]
pub fn data_file(game: &GameData) -> Vec<u8> {
    container(game.kind, &sections(game))
}

/// Joins sections to a data file. The zones of Yoda Stories have no length.
#[must_use]
pub fn container(game: GameKind, sections: &[(Tag, Vec<u8>)]) -> Vec<u8> {
    let mut file = Bytes::default();
    file.raw(&Tag::VERSION.0);
    file.u32(VERSION);
    for (tag, data) in sections {
        file.raw(&tag.0);
        if game == GameKind::Indy || *tag != Tag::ZONES {
            file.length(data.len());
        }
        file.raw(data);
    }
    file.raw(&Tag::END.0);
    file.u32(0);
    file.0
}

/// The content of each section.
#[must_use]
pub fn sections(game: &GameData) -> Vec<(Tag, Vec<u8>)> {
    match game.kind {
        GameKind::Indy => indy_sections(game),
        GameKind::Yoda => yoda::sections(game),
    }
}

/// The code page of the texts of `game`.
fn page(game: &GameData) -> CodePage {
    game.language.map_or_else(CodePage::default, CodePage::of)
}

fn indy_sections(game: &GameData) -> Vec<(Tag, Vec<u8>)> {
    let extras = &game.zone_extras;
    vec![
        (Tag::STARTUP_IMAGE, game.startup_image.pixels.clone()),
        (Tag::SOUNDS, sounds(&game.sounds)),
        (Tag::TILES, tiles(game)),
        (Tag::ZONES, zones(&game.zones)),
        (Tag::ZONE_AUX, records(extras, *b"IZAX", 8, placements)),
        (
            Tag::ZONE_AUX_2,
            records(extras, *b"IZX2", 8, |zone, data| {
                data.list(&zone.zax2_items);
            }),
        ),
        (
            Tag::ZONE_AUX_3,
            records(extras, *b"IZX3", 8, |zone, data| data.list(&zone.zax3_npcs)),
        ),
        (
            Tag::ZONE_AUX_4,
            records(extras, *b"IZX4", 0, |zone, data| data.u16(zone.zax4_value)),
        ),
        (Tag::HOTSPOTS, hotspots(game)),
        (Tag::ACTIONS, actions(&game.actions)),
        (Tag::PUZZLES, puzzles(game)),
        (Tag::CHARACTERS, characters(game)),
        (Tag::CHARACTER_WEAPONS, character_weapons(game)),
        (Tag::CHARACTER_AUX, character_damage(game)),
        (Tag::TILE_NAMES, tile_names(game)),
        (Tag::ZONE_NAMES, numbered_names(&game.zone_names)),
        (Tag::PUZZLE_NAMES, puzzle_names(&game.puzzle_names)),
        (Tag::ACTION_NAMES, action_names(&game.action_names)),
    ]
}

/// Bytes with the number and text forms of the data file.
#[derive(Default)]
pub(crate) struct Bytes(pub Vec<u8>, CodePage);

impl Bytes {
    fn of(game: &GameData) -> Self {
        Self(Vec::new(), page(game))
    }

    /// No bytes yet, with the same code page.
    fn empty(&self) -> Self {
        Self(Vec::new(), self.1)
    }

    pub fn raw(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    pub fn u16(&mut self, value: u16) {
        self.raw(&value.to_le_bytes());
    }

    pub fn u32(&mut self, value: u32) {
        self.raw(&value.to_le_bytes());
    }

    pub fn length(&mut self, len: usize) {
        self.u32(u32::try_from(len).expect("a section of less than 4 GiB"));
    }

    pub fn count(&mut self, count: usize) {
        self.u16(u16::try_from(count).expect("a count of 16 bits"));
    }

    fn list(&mut self, values: &[u16]) {
        self.count(values.len());
        for &value in values {
            self.u16(value);
        }
    }

    fn text(&mut self, text: &str) {
        let bytes = encode(text, self.1);
        self.count(bytes.len());
        self.raw(&bytes);
    }

    fn name(&mut self, name: &str, len: usize) {
        let mut field = encode(name, self.1);
        assert!(field.len() <= len, "the name {name:?} is too long");
        field.resize(len, 0);
        self.raw(&field);
    }
}

/// The text in the code page of the game files.
///
/// # Panics
/// Panics when the code page does not have a character of the text.
pub(crate) fn encode(text: &str, page: CodePage) -> Vec<u8> {
    let encoding = match page {
        CodePage::Windows1252 => encoding_rs::WINDOWS_1252,
        CodePage::Japanese => encoding_rs::SHIFT_JIS,
    };
    let (bytes, _, has_unknown) = encoding.encode(text);
    assert!(!has_unknown, "{text:?} is not in {}", encoding.name());
    bytes.into_owned()
}

fn sounds(paths: &[String]) -> Vec<u8> {
    let mut data = Bytes::default();
    let count = i16::try_from(paths.len()).expect("a count of 15 bits");
    data.u16((-count).cast_unsigned());
    for path in paths {
        data.text(&format!("{path}\0"));
    }
    data.0
}

fn tiles(game: &GameData) -> Vec<u8> {
    let mut data = Bytes::default();
    for tile in &game.tiles {
        data.u32(tile.flags);
        data.raw(tile.pixels.as_slice());
    }
    data.0
}

fn zones(zones: &[Zone]) -> Vec<u8> {
    const HEADER_LEN: usize = 16;
    let mut data = Bytes::default();
    data.count(zones.len());
    for zone in zones {
        data.raw(b"IZON");
        data.length(HEADER_LEN + zone.cells.as_flattened().len() * 2);
        data.count(zone.width);
        data.count(zone.height);
        data.u16(zone.kind);
        data.u16(zone.unknown);
        cells(&zone.cells, &mut data);
    }
    data.0
}

fn cells(cells: &[Cell], data: &mut Bytes) {
    for tile in cells.as_flattened() {
        data.u16(tile.unwrap_or(NONE));
    }
}

/// One record for each zone. `header_len` is the part of the header that the length counts.
fn records(
    zones: &[ZoneExtras],
    marker: [u8; 4],
    header_len: usize,
    write: impl Fn(&ZoneExtras, &mut Bytes),
) -> Vec<u8> {
    let mut data = Bytes::default();
    for zone in zones {
        let mut content = Bytes::default();
        write(zone, &mut content);
        data.raw(&marker);
        data.length(header_len + content.0.len());
        data.raw(&content.0);
    }
    data.0
}

fn placements(zone: &ZoneExtras, data: &mut Bytes) {
    data.u16(zone.zaux_flag);
    data.count(zone.characters.len());
    for placed in &zone.characters {
        data.u16(placed.character);
        data.u16(placed.x);
        data.u16(placed.y);
    }
    data.list(&zone.zaux_items);
}

fn hotspots(game: &GameData) -> Vec<u8> {
    let mut data = Bytes::default();
    for (&zone, hotspots) in &game.hotspots {
        data.u16(zone);
        hotspot_list(hotspots, &mut data);
    }
    data.u16(NONE);
    data.0
}

fn hotspot_list(hotspots: &[Hotspot], data: &mut Bytes) {
    data.count(hotspots.len());
    for hotspot in hotspots {
        data.u32(hotspot.kind);
        data.u16(hotspot.x);
        data.u16(hotspot.y);
        data.u16(1);
        data.u16(hotspot.argument.unwrap_or(NONE));
    }
}

fn actions(zones: &BTreeMap<u16, Vec<Action>>) -> Vec<u8> {
    let mut data = Bytes::default();
    for (&zone, actions) in zones {
        data.u16(zone);
        data.count(actions.len());
        for action in actions {
            data.raw(b"IACT");
            data.u32(0);
            commands(&action.conditions, &mut data);
            commands(&action.instructions, &mut data);
        }
    }
    data.u16(NONE);
    data.0
}

fn commands(commands: &[Command], data: &mut Bytes) {
    data.count(commands.len());
    for command in commands {
        data.u16(command.opcode);
        for argument in command.arguments {
            data.u16(argument.cast_unsigned());
        }
        data.text(&command.text);
    }
}

fn puzzles(game: &GameData) -> Vec<u8> {
    let mut data = Bytes::of(game);
    for (&number, puzzle) in &game.puzzles {
        let mut content = data.empty();
        content.u32(puzzle.kind);
        content.u32(puzzle.item_class);
        if game.kind == GameKind::Yoda {
            content.u32(yoda::CLASS_NOT_READ);
        }
        content.u16(puzzle.unknown_mask);
        for text in [
            &puzzle.request,
            &puzzle.thanks,
            &puzzle.offer,
            &puzzle.extra,
            &puzzle.fifth_text,
        ] {
            content.text(text);
        }
        content.u16(puzzle.item);
        if game.kind == GameKind::Yoda {
            content.u16(puzzle.second_item.unwrap_or(0));
        }
        data.u16(number);
        data.raw(b"IPUZ");
        data.length(content.0.len());
        data.raw(&content.0);
    }
    data.u16(NONE);
    data.0
}

fn characters(game: &GameData) -> Vec<u8> {
    let mut data = Bytes::of(game);
    for (&number, character) in &game.characters {
        let mut content = data.empty();
        content.name(&character.name, NAME_LEN);
        content.u16(match character.kind {
            CharacterKind::Hero => 1,
            CharacterKind::Enemy => 2,
            CharacterKind::Weapon => 4,
            CharacterKind::Other(kind) => kind,
        });
        content.u16(character.movement);
        if game.kind == GameKind::Yoda {
            content.raw(&yoda::CHARACTER_FIELDS_NOT_READ);
        }
        for frame in character.frames {
            content.u16(frame.unwrap_or(NONE));
        }
        data.u16(number);
        data.raw(b"ICHA");
        data.length(content.0.len());
        data.raw(&content.0);
    }
    data.u16(NONE);
    data.0
}

fn character_weapons(game: &GameData) -> Vec<u8> {
    let mut data = Bytes::default();
    for (&number, character) in &game.characters {
        data.u16(number);
        data.u16(character.reference.unwrap_or(NONE));
        data.u16(character.health);
    }
    data.u16(NONE);
    data.0
}

fn character_damage(game: &GameData) -> Vec<u8> {
    let mut data = Bytes::default();
    for (&number, character) in &game.characters {
        data.u16(number);
        data.u16(character.damage);
    }
    data.u16(NONE);
    data.0
}

fn tile_names(game: &GameData) -> Vec<u8> {
    let mut data = Bytes::of(game);
    let len = match game.kind {
        GameKind::Indy => NAME_LEN,
        GameKind::Yoda => YODA_TILE_NAME_LEN,
    };
    name_list(&game.tile_names, len, &mut data);
    data.0
}

fn numbered_names(names: &BTreeMap<u16, String>) -> Vec<u8> {
    let mut data = Bytes::default();
    name_list(names, NAME_LEN, &mut data);
    data.0
}

fn name_list(names: &BTreeMap<u16, String>, len: usize, data: &mut Bytes) {
    for (&number, name) in names {
        data.u16(number);
        data.name(name, len);
    }
    data.u16(NONE);
}

fn puzzle_names(names: &[String]) -> Vec<u8> {
    let mut data = Bytes::default();
    data.count(names.len());
    for name in names {
        data.name(name, NAME_LEN);
    }
    data.0
}

fn action_names(zones: &BTreeMap<u16, BTreeMap<u16, String>>) -> Vec<u8> {
    let mut data = Bytes::default();
    for (&zone, names) in zones {
        data.u16(zone);
        name_list(names, NAME_LEN, &mut data);
    }
    data.u16(NONE);
    data.0
}
