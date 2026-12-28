use std::collections::BTreeMap;
use std::fmt;

use crate::action::{self, Action};
use crate::bitmap::{self, Bitmap};
use crate::character::{self, Character};
use crate::daw::{self, Container, Tag};
use crate::icon::{self, Icon};
use crate::image::{IndexedImage, WrongSize};
use crate::language::TextLanguage;
use crate::names;
use crate::ne;
use crate::palette::{self, Palette};
use crate::pe;
use crate::puzzle::{self, Puzzle};
use crate::szdd;
use crate::text::CodePage;
use crate::tile::{self, Tile};
use crate::yoda::{self, NameForm};
use crate::zone::{self, Zone};
use crate::zone_extras::{self, AuxSections, Hotspot, ZoneExtras};

/// The game that a data file or a program is of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GameKind {
    /// Indiana Jones and his Desktop Adventures.
    #[default]
    Indy,
    /// Star Wars: Yoda Stories.
    Yoda,
}

/// The decoded contents of the game data file and the parts of the executable that the engine needs.
#[derive(Debug, Clone)]
pub struct GameData {
    pub kind: GameKind,
    /// The language of the texts. `None` when the texts of the program do not tell it.
    pub language: Option<TextLanguage>,
    pub palette: Palette,
    pub startup_image: IndexedImage,
    pub tiles: Vec<Tile>,
    pub zones: Vec<Zone>,
    /// Item names, by tile number. Only some tiles have a name.
    pub tile_names: BTreeMap<u16, String>,
    /// The names of tiles that are not masculine, by tile number. Yoda Stories only.
    pub name_forms: BTreeMap<u16, NameForm>,
    /// Internal names, by zone number. Yoda Stories has none for zones, puzzles and actions.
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
    /// What the hero says when he eats the bananas at one cell of Indiana Jones: a text in
    /// the data of the executable, not in its string table.
    pub bananas_text: Option<String>,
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
    Yoda(yoda::Error),
    /// The data file and the program are of different games.
    Mixed,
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
            Self::Yoda(error) => error.fmt(f),
            Self::Mixed => write!(f, "the data file and the program are of different games"),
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
    yoda::Error => Yoda,
);

/// The parts of the executable in [`GameData`].
struct ProgramParts {
    kind: GameKind,
    language: Option<TextLanguage>,
    palette: Palette,
    strings: BTreeMap<u16, String>,
    dialogs: BTreeMap<u16, ne::Dialog>,
    icons: BTreeMap<u16, Icon>,
    bitmaps: BTreeMap<String, Bitmap>,
    bananas_text: Option<String>,
}

/// The text of the bananas in `DESKADV.EXE`: the constant after these two, which are
/// not for the player.
fn bananas_text(exe_file: &[u8]) -> Option<String> {
    const BEFORE: &[u8] = b"play %s from 1\0\0%d\0\0";
    let place = exe_file
        .windows(BEFORE.len())
        .position(|window| window == BEFORE)?;
    let text = exe_file[place + BEFORE.len()..]
        .split(|&byte| byte == 0)
        .next()?;
    Some(CodePage::default().decode(text))
}

impl ProgramParts {
    fn read(exe_file: &[u8]) -> Result<Self, LoadError> {
        let exe_file = szdd::expand_if_packed(exe_file)?;
        let (_, palette) = Palette::find_in_executable(&exe_file)?;
        let (kind, resources, strings, dialogs, language) = if pe::is_program(&exe_file) {
            let resources = pe::resources(&exe_file)?;
            let strings = pe::strings(&resources.list)?;
            let dialogs = pe::dialogs(&resources.list)?;
            let language = TextLanguage::from_windows_id(resources.language);
            (GameKind::Yoda, resources.list, strings, dialogs, language)
        } else {
            let resources = ne::resources(&exe_file)?;
            let strings = ne::strings(&resources)?;
            let dialogs = ne::dialogs(&resources)?;
            (GameKind::Indy, resources, strings, dialogs, None)
        };
        Ok(Self {
            kind,
            language: TextLanguage::of_strings(&strings).or(language),
            palette,
            strings,
            dialogs,
            icons: icon::icons(&resources)?,
            bitmaps: bitmap::bitmaps(&resources)?,
            bananas_text: (kind == GameKind::Indy)
                .then(|| bananas_text(&exe_file))
                .flatten(),
        })
    }

    fn empty() -> Self {
        Self {
            kind: GameKind::default(),
            language: None,
            palette: Palette::from_bgrx(&[0; palette::PALETTE_LEN]),
            strings: BTreeMap::new(),
            dialogs: BTreeMap::new(),
            icons: BTreeMap::new(),
            bitmaps: BTreeMap::new(),
            bananas_text: None,
        }
    }
}

/// The code page of the texts in the data file that belongs to the program `exe_file`. All
/// programs of the first game are in languages of one code page.
fn code_page(exe_file: &[u8]) -> CodePage {
    pe::resources(exe_file)
        .ok()
        .and_then(|resources| TextLanguage::from_windows_id(resources.language))
        .map_or_else(CodePage::default, CodePage::of)
}

impl GameData {
    /// Reads the game data file (`DESKTOP.DAW` or `YODESK.DTA`) and the executable
    /// (`DESKADV.EXE` or `YODESK.EXE`). Both can be packed (SZDD) or unpacked.
    ///
    /// # Errors
    /// Returns an error when a file cannot be unpacked or decoded, or when the two files are
    /// of different games.
    pub fn from_bytes(daw_file: &[u8], exe_file: &[u8]) -> Result<Self, LoadError> {
        // The two files do not depend on each other: the executable goes to another core
        // (on the Apple TV HD the two took 20 and 9 ms at the start). No threads on the web.
        let page = code_page(exe_file);
        if cfg!(target_arch = "wasm32") {
            return Self::read(daw_file, page)?.with_program(ProgramParts::read(exe_file)?);
        }
        std::thread::scope(|scope| {
            let program = scope.spawn(|| ProgramParts::read(exe_file));
            let data = Self::read(daw_file, page);
            let program = program
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
            data?.with_program(program)
        })
    }

    /// The game of the game data file.
    ///
    /// # Errors
    /// Returns an error when the file cannot be unpacked or decoded.
    pub fn check_data(daw_file: &[u8]) -> Result<GameKind, LoadError> {
        Self::read(daw_file, CodePage::default()).map(|data| data.kind)
    }

    /// The game of the executable.
    ///
    /// # Errors
    /// Returns an error when the file cannot be unpacked or decoded.
    pub fn check_program(exe_file: &[u8]) -> Result<GameKind, LoadError> {
        ProgramParts::read(exe_file).map(|program| program.kind)
    }

    fn with_program(self, program: ProgramParts) -> Result<Self, LoadError> {
        if self.kind != program.kind {
            return Err(LoadError::Mixed);
        }
        Ok(Self {
            language: program.language,
            palette: program.palette,
            strings: program.strings,
            dialogs: program.dialogs,
            icons: program.icons,
            bitmaps: program.bitmaps,
            bananas_text: program.bananas_text,
            ..self
        })
    }

    /// The game data file, with the parts of the executable empty.
    fn read(daw_file: &[u8], page: CodePage) -> Result<Self, LoadError> {
        let daw_file = szdd::expand_if_packed(daw_file)?;
        let container = Container::parse(&daw_file)?;
        let section = |tag| container.section(tag).map(|section| section.data);
        let game = container.game;
        let program = ProgramParts::empty();
        let names = match game {
            GameKind::Indy => InternalNames::read(&container)?,
            GameKind::Yoda => InternalNames::default(),
        };
        let yoda::Zones {
            zones,
            hotspots,
            extras,
            actions,
        } = match game {
            GameKind::Indy => indy_zones(&container)?,
            GameKind::Yoda => yoda::parse_zones(section(Tag::ZONES)?, page)?,
        };
        Ok(Self {
            kind: game,
            language: program.language,
            palette: program.palette,
            startup_image: IndexedImage::startup(section(Tag::STARTUP_IMAGE)?)?,
            tiles: tile::parse_tiles(section(Tag::TILES)?)?,
            zones,
            hotspots,
            zone_extras: extras,
            actions,
            characters: character::parse_characters(
                section(Tag::CHARACTERS)?,
                section(Tag::CHARACTER_WEAPONS)?,
                section(Tag::CHARACTER_AUX)?,
                game,
                page,
            )?,
            sounds: character::parse_sounds(section(Tag::SOUNDS)?)?,
            puzzles: puzzle::parse_puzzles(section(Tag::PUZZLES)?, game, page)?,
            tile_names: names::parse_numbered_names(section(Tag::TILE_NAMES)?, game, page)?,
            name_forms: match game {
                GameKind::Indy => BTreeMap::new(),
                GameKind::Yoda => section(Tag::TILE_GENDERS)
                    .map_or_else(|_| BTreeMap::new(), yoda::parse_name_forms),
            },
            zone_names: names.zones,
            puzzle_names: names.puzzles,
            action_names: names.actions,
            strings: program.strings,
            dialogs: program.dialogs,
            icons: program.icons,
            bitmaps: program.bitmaps,
            bananas_text: program.bananas_text,
        })
    }
}

/// The names that the developers gave to the zones, puzzles and actions.
#[derive(Default)]
struct InternalNames {
    zones: BTreeMap<u16, String>,
    puzzles: Vec<String>,
    actions: BTreeMap<u16, BTreeMap<u16, String>>,
}

impl InternalNames {
    fn read(container: &Container<'_>) -> Result<Self, LoadError> {
        let section = |tag| container.section(tag).map(|section| section.data);
        let page = CodePage::default();
        Ok(Self {
            zones: names::parse_numbered_names(section(Tag::ZONE_NAMES)?, GameKind::Indy, page)?,
            puzzles: names::parse_puzzle_names(section(Tag::PUZZLE_NAMES)?)?,
            actions: names::parse_action_names(section(Tag::ACTION_NAMES)?)?,
        })
    }
}

/// The zones of `DESKTOP.DAW`, whose data are in many sections.
fn indy_zones(container: &Container<'_>) -> Result<yoda::Zones, LoadError> {
    let section = |tag| container.section(tag).map(|section| section.data);
    let zones = zone::parse_zones(section(Tag::ZONES)?)?;
    let aux_sections = AuxSections {
        zaux: section(Tag::ZONE_AUX)?,
        zax2: section(Tag::ZONE_AUX_2)?,
        zax3: section(Tag::ZONE_AUX_3)?,
        zax4: section(Tag::ZONE_AUX_4)?,
    };
    Ok(yoda::Zones {
        hotspots: zone_extras::parse_hotspots(section(Tag::HOTSPOTS)?)?,
        extras: zone_extras::parse_zone_extras(aux_sections, zones.len())?,
        actions: action::parse_actions(section(Tag::ACTIONS)?)?,
        zones,
    })
}
