use std::collections::BTreeMap;
use std::fmt;

use crate::action::{self, Action};
use crate::bitmap::{self, Bitmap};
use crate::character::{self, Character};
use crate::daw::{self, Container, Tag};
use crate::icon::{self, Icon};
use crate::image::{IndexedImage, WrongSize};
use crate::names;
use crate::ne;
use crate::palette::{self, Palette};
use crate::puzzle::{self, Puzzle};
use crate::szdd;
use crate::tile::{self, Tile};
use crate::zone::{self, Zone};
use crate::zone_extras::{self, AuxSections, Hotspot, ZoneExtras};

/// The decoded contents of the game data file and the parts of the executable that the engine needs.
#[derive(Debug, Clone)]
pub struct GameData {
    pub palette: Palette,
    pub startup_image: IndexedImage,
    pub tiles: Vec<Tile>,
    pub zones: Vec<Zone>,
    /// Item names, by tile number. Only some tiles have a name.
    pub tile_names: BTreeMap<u16, String>,
    /// Internal names, by zone number.
    pub zone_names: BTreeMap<u16, String>,
    pub puzzle_names: Vec<String>,
    /// Internal names, by zone number, then by action number.
    pub action_names: BTreeMap<u16, BTreeMap<u16, String>>,
    /// Hotspots, by zone number. Zones without hotspots are not in the map.
    pub hotspots: BTreeMap<u16, Vec<Hotspot>>,
    /// One entry for each zone, in zone order.
    pub zone_extras: Vec<ZoneExtras>,
    /// Characters by number, with the values from `CHWP` and `CAUX`.
    pub characters: BTreeMap<u16, Character>,
    /// Sound file paths, by sound number, as the developers wrote them.
    /// Use [`character::sound_file_name`] to get the file name.
    pub sounds: Vec<String>,
    /// Puzzles by number. The name of puzzle `n` is `puzzle_names[n]`.
    pub puzzles: BTreeMap<u16, Puzzle>,
    /// Scripts by zone number, in stored order. The name of action `n` of zone `z`
    /// is `action_names[z][n]`.
    pub actions: BTreeMap<u16, Vec<Action>>,
    /// The string table of the executable, by string number.
    pub strings: BTreeMap<u16, String>,
    /// The dialog templates of the executable, by dialog number.
    pub dialogs: BTreeMap<u16, ne::Dialog>,
    /// The icons of the executable, by group icon number.
    pub icons: BTreeMap<u16, Icon>,
    /// The named bitmaps of the executable, by name.
    pub bitmaps: BTreeMap<String, Bitmap>,
}

#[derive(Debug)]
pub enum LoadError {
    Action(action::Error),
    Character(character::Error),
    Puzzle(puzzle::Error),
    Packed(szdd::Error),
    Container(daw::Error),
    Palette(palette::Error),
    Size(WrongSize),
    Zone(zone::Error),
    Names(names::Truncated),
    ZoneExtras(zone_extras::Error),
    Program(ne::Error),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Action(error) => error.fmt(f),
            Self::Character(error) => error.fmt(f),
            Self::Puzzle(error) => error.fmt(f),
            Self::Packed(error) => error.fmt(f),
            Self::Container(error) => error.fmt(f),
            Self::Palette(error) => error.fmt(f),
            Self::Size(error) => error.fmt(f),
            Self::Zone(error) => error.fmt(f),
            Self::Names(error) => error.fmt(f),
            Self::ZoneExtras(error) => error.fmt(f),
            Self::Program(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for LoadError {}

macro_rules! from_error {
    ($($source:ty => $variant:ident),+ $(,)?) => {$(
        impl From<$source> for LoadError {
            fn from(error: $source) -> Self {
                Self::$variant(error)
            }
        }
    )+};
}

from_error!(
    action::Error => Action,
    character::Error => Character,
    puzzle::Error => Puzzle,
    szdd::Error => Packed,
    daw::Error => Container,
    palette::Error => Palette,
    WrongSize => Size,
    zone::Error => Zone,
    names::Truncated => Names,
    zone_extras::Error => ZoneExtras,
    ne::Error => Program,
);

/// The parts of the executable in [`GameData`].
struct ProgramParts {
    palette: Palette,
    strings: BTreeMap<u16, String>,
    dialogs: BTreeMap<u16, ne::Dialog>,
    icons: BTreeMap<u16, Icon>,
    bitmaps: BTreeMap<String, Bitmap>,
}

impl ProgramParts {
    fn read(exe_file: &[u8]) -> Result<Self, LoadError> {
        let exe_file = szdd::expand_if_packed(exe_file)?;
        let (_, palette) = Palette::find_in_executable(&exe_file)?;
        let resources = ne::resources(&exe_file)?;
        Ok(Self {
            palette,
            strings: ne::strings(&resources)?,
            dialogs: ne::dialogs(&resources)?,
            icons: icon::icons(&resources)?,
            bitmaps: bitmap::bitmaps(&resources)?,
        })
    }

    fn empty() -> Self {
        Self {
            palette: Palette::from_bgrx(&[0; palette::PALETTE_LEN]),
            strings: BTreeMap::new(),
            dialogs: BTreeMap::new(),
            icons: BTreeMap::new(),
            bitmaps: BTreeMap::new(),
        }
    }
}

impl GameData {
    /// Reads the game data file (`DESKTOP.DAW`) and the executable (`DESKADV.EXE`).
    /// Both can be packed (SZDD) or unpacked.
    ///
    /// # Errors
    /// Returns an error when a file cannot be unpacked or decoded.
    pub fn from_bytes(daw_file: &[u8], exe_file: &[u8]) -> Result<Self, LoadError> {
        // The two files do not depend on each other: the executable goes to another core
        // (on the Apple TV HD the two took 20 and 9 ms at the start). No threads on the web.
        if cfg!(target_arch = "wasm32") {
            return Self::read(daw_file, ProgramParts::read(exe_file)?);
        }
        std::thread::scope(|scope| {
            let program = scope.spawn(|| ProgramParts::read(exe_file));
            let data = Self::read_data(daw_file);
            let program = program
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
            Ok(data?.with_program(program))
        })
    }

    /// Whether the game can read the game data file.
    ///
    /// # Errors
    /// Returns an error when the file cannot be unpacked or decoded.
    pub fn check_data(daw_file: &[u8]) -> Result<(), LoadError> {
        Self::read(daw_file, ProgramParts::empty()).map(drop)
    }

    /// Whether the game can read the executable.
    ///
    /// # Errors
    /// Returns an error when the file cannot be unpacked or decoded.
    pub fn check_program(exe_file: &[u8]) -> Result<(), LoadError> {
        ProgramParts::read(exe_file).map(drop)
    }

    /// The game data file, with the parts of the executable empty.
    fn read_data(daw_file: &[u8]) -> Result<Self, LoadError> {
        Self::read(daw_file, ProgramParts::empty())
    }

    fn with_program(self, program: ProgramParts) -> Self {
        Self {
            palette: program.palette,
            strings: program.strings,
            dialogs: program.dialogs,
            icons: program.icons,
            bitmaps: program.bitmaps,
            ..self
        }
    }

    fn read(daw_file: &[u8], program: ProgramParts) -> Result<Self, LoadError> {
        let daw_file = szdd::expand_if_packed(daw_file)?;
        let container = Container::parse(&daw_file)?;
        let section = |tag| container.section(tag).map(|section| section.data);
        let zones = zone::parse_zones(section(Tag::ZONES)?)?;
        let aux_sections = AuxSections {
            zaux: section(Tag::ZONE_AUX)?,
            zax2: section(Tag::ZONE_AUX_2)?,
            zax3: section(Tag::ZONE_AUX_3)?,
            zax4: section(Tag::ZONE_AUX_4)?,
        };
        Ok(Self {
            palette: program.palette,
            startup_image: IndexedImage::startup(container.section(Tag::STARTUP_IMAGE)?.data)?,
            tiles: tile::parse_tiles(container.section(Tag::TILES)?.data)?,
            hotspots: zone_extras::parse_hotspots(section(Tag::HOTSPOTS)?)?,
            zone_extras: zone_extras::parse_zone_extras(aux_sections, zones.len())?,
            characters: character::parse_characters(
                section(Tag::CHARACTERS)?,
                section(Tag::CHARACTER_WEAPONS)?,
                section(Tag::CHARACTER_AUX)?,
            )?,
            sounds: character::parse_sounds(section(Tag::SOUNDS)?)?,
            puzzles: puzzle::parse_puzzles(section(Tag::PUZZLES)?)?,
            actions: action::parse_actions(section(Tag::ACTIONS)?)?,
            zones,
            tile_names: names::parse_numbered_names(container.section(Tag::TILE_NAMES)?.data)?,
            zone_names: names::parse_numbered_names(container.section(Tag::ZONE_NAMES)?.data)?,
            puzzle_names: names::parse_puzzle_names(container.section(Tag::PUZZLE_NAMES)?.data)?,
            action_names: names::parse_action_names(container.section(Tag::ACTION_NAMES)?.data)?,
            strings: program.strings,
            dialogs: program.dialogs,
            icons: program.icons,
            bitmaps: program.bitmaps,
        })
    }
}
