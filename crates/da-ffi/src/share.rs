//! The file server of tvOS for Swift (decision 76): [`FileShare`] for the screen that asks
//! for the game files before a game exists, and the server of Share files, which
//! [`crate::Game`] runs itself for the UI. [`qr_code`] gives the QR code of a link.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use da_engine::world_file;
use da_file_server::{
    Changes, FileServer, Folders, GameFolder, GameStatus, Page, PageGame, StartError,
};
use da_formats::GameKind;
use da_frontend::FileNames;
use da_ui_host::game_folders::{GameFolders, files_of, game_in};
use da_ui_model::Rgba;

use crate::ui::UiGame;
use crate::{GameError, failed};
use da_ui_model::game_icon;
use da_ui_model::skin::Skin;
use da_ui_model::theme::{gold, panel, text as text_color};

/// The folders that the server shares: the saves, their thumbnails and the game files.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ShareFolders {
    pub saves: String,
    pub thumbnails: String,
    /// The folder of Desktop Adventures; the other game is beside it (`GameFolders`).
    pub game: String,
    /// The game files inside the app (debug builds), read only.
    pub bundled_game: Option<String>,
}

impl ShareFolders {
    /// `playing`: the game that runs now.
    pub(crate) fn folders(&self, playing: Option<GameKind>) -> Folders {
        let games = GameFolders::new(PathBuf::from(&self.game));
        let bundled = self.bundled_game.as_ref().map(PathBuf::from);
        let bundled_kind = bundled.as_deref().and_then(game_in);
        Folders {
            saves: PathBuf::from(&self.saves),
            thumbnails: PathBuf::from(&self.thumbnails),
            games: Arc::new(move || {
                GAMES
                    .map(|game| GameFolder {
                        id: id(game),
                        folder: games.of(game),
                        bundled: bundled.clone().filter(|_| bundled_kind == Some(game)),
                        playing: playing == Some(game),
                    })
                    .into()
            }),
            status,
            check: Arc::new(da_frontend::check_game_file),
            game_of_file: |name| da_frontend::game_of_file(name).map(id),
            game_of_save: |bytes| {
                GAMES
                    .into_iter()
                    .find(|&game| world_file::is_of(game, bytes))
                    .map(id)
            },
        }
    }
}

/// A QR code: `size × size` modules, row by row, `true` for a dark module.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct QrCode {
    pub size: u32,
    pub dark: Vec<bool>,
}

/// The QR code of `text`, or `None` when it is too long.
#[must_use]
#[uniffi::export]
pub fn qr_code(text: &str) -> Option<QrCode> {
    let modules = da_ui_model::qr::modules(text)?;
    let size = modules.size;
    Some(QrCode {
        size: u32::try_from(size).ok()?,
        dark: (0..size * size)
            .map(|at| modules.dark(at % size, at / size))
            .collect(),
    })
}

/// The game to play at the start, from the files in the folders of the games, or `None` when no
/// game is complete. `folder`: that of Desktop Adventures ([`GameFolders`]).
#[must_use]
#[uniffi::export]
pub fn stored_game(folder: &str) -> Option<UiGame> {
    let games = GameFolders::new(folder.into());
    if let Err(error) = games.repair() {
        eprintln!("game files: {error}");
    }
    games.first().map(UiGame::from)
}

/// The games that have their needed files. `folder`: as [`stored_game`].
#[must_use]
#[uniffi::export]
pub fn stored_games(folder: &str) -> Vec<UiGame> {
    let games = GameFolders::new(folder.into()).games();
    games.into_iter().map(UiGame::from).collect()
}

/// Whether the folders of both games have their needed files. `folder`: as [`stored_game`].
#[must_use]
#[uniffi::export]
pub fn both_games_stored(folder: &str) -> bool {
    GameFolders::new(folder.into()).has_both()
}

/// Notes that the app plays `game` now: the next start of the app plays it.
///
/// # Errors
/// When the system cannot write the note.
#[uniffi::export]
pub fn note_played_game(folder: &str, game: UiGame) -> Result<(), GameError> {
    GameFolders::new(folder.into())
        .played(game.into())
        .map_err(failed)
}

/// The folder for the files of `game`.
#[must_use]
#[uniffi::export]
pub fn stored_game_folder(folder: &str, game: UiGame) -> String {
    let games = GameFolders::new(folder.into());
    games.of(game.into()).to_string_lossy().into_owned()
}

/// Puts the complete game in the folder `new` in place of the files of the same game, as the
/// game to play.
///
/// # Errors
/// When `new` has no game, or the system cannot move the files.
#[uniffi::export]
pub fn replace_stored_game(folder: &str, new: &str) -> Result<UiGame, GameError> {
    GameFolders::new(folder.into())
        .replace(new.as_ref())
        .map(UiGame::from)
        .map_err(failed)
}

/// Where the server runs: the texts of the page tell the player where to look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShareDevice {
    Tv,
    Hand,
}

impl ShareDevice {
    pub(crate) const HERE: Self = if cfg!(target_os = "ios") {
        Self::Hand
    } else {
        Self::Tv
    };

    const fn name(self) -> &'static str {
        match self {
            Self::Tv => "tv",
            Self::Hand => "hand",
        }
    }
}

const GAMES: [GameKind; 2] = [GameKind::Indy, GameKind::Yoda];

/// The id of a game in the API and in the page.
const fn id(game: GameKind) -> &'static str {
    match game {
        GameKind::Indy => "indy",
        GameKind::Yoda => "yoda",
    }
}

fn status(game: &str, names: &[String]) -> GameStatus {
    let Some(game) = GAMES.into_iter().find(|&kind| id(kind) == game) else {
        return GameStatus::default();
    };
    let files = files_of(game, names);
    GameStatus {
        ready: files.ready(),
        data: files.data,
        program: files.program,
        help: files.help,
        sounds: files.sounds,
        music: files.music,
        music_in_sounds: game == GameKind::Yoda,
    }
}

/// The page of the server in the language of the UI now, with the look of the game that runs
/// (`playing`); graphite when none runs.
pub(crate) fn page(playing: Option<GameKind>, device: ShareDevice) -> Page {
    let skin = playing.map_or(Skin::Neutral, Skin::of);
    let css = |color: Rgba| format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
    let colors = [
        ("page", panel::P0),
        ("well", panel::P1),
        ("line", panel::LINE),
        ("line-strong", panel::LINE_STRONG),
        ("dashed", panel::LINE_DASHED),
        ("title", gold::LIGHT),
        ("gold", gold::GOLD),
        ("text", text_color::LIGHT),
        ("muted", text_color::MUTED),
        ("ink", panel::P0),
    ];
    Page {
        lang: da_i18n::current().code().to_owned(),
        texts: page_texts(device),
        colors: colors
            .map(|(name, color)| (name, css(skin.color(color))))
            .into(),
        hologram: skin == Skin::DeepSpace,
        games: GAMES
            .map(|game| {
                let files = FileNames::of(game);
                let [name, short_name] = match game {
                    GameKind::Indy => ["apple-files-game-indy", "web-share-tab-indy"],
                    GameKind::Yoda => ["apple-files-game-yoda", "web-share-tab-yoda"],
                };
                PageGame {
                    id: id(game),
                    name: da_i18n::text(name).to_owned(),
                    short_name: da_i18n::text(short_name).to_owned(),
                    icon: game_icon::shapes(game)
                        .iter()
                        .map(|shape| shape.path)
                        .collect(),
                    colored_icon: game_icon::colored(game)
                        .into_iter()
                        .map(|(shape, color)| (shape.path, css(color)))
                        .collect(),
                    files: vec![files.data, files.program, files.help],
                }
            })
            .into(),
        assets: vec![
            ("text.ttf", da_ui_rendering::text::JOSEFIN_SANS),
            ("mono.ttf", da_ui_rendering::text::MONO),
            (
                "cube.png",
                include_bytes!("../../da-ui-rendering/art/holocron-cube.png"),
            ),
        ],
    }
}

/// The texts of the page by their ids there; the places as `{file}` stay for the page.
fn page_texts(device: ShareDevice) -> Vec<(String, String)> {
    /// The ids in the page and their texts.
    const TEXTS: [(&str, &str); 37] = [
        ("title", "web-share-title"),
        ("intro", "web-share-intro"),
        ("code-prompt", "web-share-code-prompt"),
        ("code-hint", "web-share-code-hint"),
        ("code-wrong", "web-share-code-wrong"),
        ("locked", "web-share-locked"),
        ("game-files", "web-share-game-files"),
        ("saves", "web-share-saves"),
        ("tab-saves", "web-share-tab-saves"),
        ("add-saves", "web-share-add-saves"),
        ("add-folder", "web-share-add-folder"),
        ("add-files", "web-share-add-files"),
        ("show-files", "web-share-show-files"),
        ("no-saves", "web-share-no-saves"),
        ("playing", "web-share-playing"),
        ("ready", "web-share-ready"),
        ("incomplete", "web-share-incomplete"),
        ("no-files", "web-share-no-files"),
        ("download", "web-share-download"),
        ("delete", "web-share-delete"),
        ("cancel", "web-share-cancel"),
        ("delete-ask", "web-share-delete-ask"),
        ("sending", "web-share-sending"),
        ("sent", "web-share-sent"),
        ("nothing", "web-share-nothing"),
        ("refused", "web-share-refused"),
        ("failed", "web-share-failed"),
        ("closed", "web-share-closed"),
        ("in-app", "web-share-in-app"),
        ("data", "web-files-data"),
        ("program", "web-files-program"),
        ("sounds", "web-files-sounds"),
        ("music", "web-files-music"),
        ("help", "web-files-help"),
        ("needed", "web-files-needed"),
        ("optional", "web-files-optional"),
        ("found", "web-files-found"),
    ];
    let places = [
        ("device", device.name().into()),
        ("file", "{file}".into()),
        ("files", "{files}".into()),
        ("count", "{count}".into()),
        ("done", "{done}".into()),
    ];
    let mut texts: Vec<(String, String)> = TEXTS
        .iter()
        .map(|&(id, text)| (id.to_owned(), da_i18n::text_with(text, &places)))
        .collect();
    texts.push((
        "in-sounds".to_owned(),
        da_i18n::text("apple-files-in-sounds").to_owned(),
    ));
    texts
}

/// The text of a server that cannot start, for the player.
pub(crate) fn start_error(error: &StartError) -> String {
    match error {
        StartError::NoNetwork => da_i18n::text("share-files-no-network").to_owned(),
        StartError::Io(error) => error.to_string(),
    }
}

/// The server of the screen that asks for the game files (tvOS and iOS): it runs from its start to
/// [`FileShare::stop`] or its drop.
#[derive(uniffi::Object)]
pub struct FileShare {
    server: Mutex<Option<FileServer>>,
    error: Option<String>,
}

#[uniffi::export]
impl FileShare {
    /// Starts a server for `folders`, with its page in the language `language` (`en`, `es`;
    /// another code: English). [`FileShare::error`] tells why it did not start.
    #[uniffi::constructor]
    #[must_use]
    pub fn new(folders: &ShareFolders, language: &str) -> Arc<Self> {
        if let Some(language) = da_i18n::Language::from_code(language) {
            da_i18n::set_current(language);
        }
        let (server, error) =
            match FileServer::start(folders.folders(None), page(None, ShareDevice::HERE)) {
                Ok(server) => (Some(server), None),
                Err(error) => (None, Some(start_error(&error))),
            };
        Arc::new(Self {
            server: Mutex::new(server),
            error,
        })
    }

    /// Why the server did not start, for the player.
    #[must_use]
    pub fn error(&self) -> Option<String> {
        self.error.clone()
    }

    /// The address of the page, as `http://192.168.1.20:8080`.
    #[must_use]
    pub fn url(&self) -> Option<String> {
        self.with(|server| server.url().to_owned())
    }

    #[must_use]
    pub fn code(&self) -> Option<String> {
        self.with(|server| server.code().to_owned())
    }

    /// The address with the code, for the QR code.
    #[must_use]
    pub fn link(&self) -> Option<String> {
        self.with(FileServer::link)
    }

    /// Whether the game files changed since the last call.
    #[must_use]
    pub fn take_game_files_changed(&self) -> bool {
        self.with(FileServer::take_changes)
            .is_some_and(|changes: Changes| changes.game_files)
    }

    pub fn stop(&self) {
        let server = self
            .server
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        drop(server);
    }
}

impl FileShare {
    fn with<T>(&self, work: impl FnOnce(&FileServer) -> T) -> Option<T> {
        self.server
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .map(work)
    }
}

#[cfg(test)]
mod tests {
    use super::{GAMES, ShareDevice, page, page_texts, qr_code, status};
    use da_formats::GameKind;

    #[test]
    fn a_qr_code_is_square() {
        let code = qr_code("http://10.0.0.2:8080/?code=123456").expect("a code");
        assert_eq!(code.dark.len(), (code.size * code.size) as usize);
        assert!(code.dark[0], "a finder corner");
    }

    #[test]
    fn the_page_texts_keep_the_places_and_name_the_device() {
        for device in [ShareDevice::Tv, ShareDevice::Hand] {
            let texts = page_texts(device);
            let text = |id: &str| &texts.iter().find(|(found, _)| found == id).expect(id).1;
            assert!(text("delete-ask").contains("{file}"));
            assert!(text("sending").contains("{done}") && text("sending").contains("{count}"));
            assert_eq!(
                text("code-prompt").contains("TV"),
                device == ShareDevice::Tv
            );
            assert!(texts.iter().all(|(_, text)| !text.contains("web-")));
        }
    }

    #[test]
    fn the_page_has_the_look_of_the_game_that_runs() {
        let look = |playing| {
            let page = page(playing, ShareDevice::Tv);
            assert_eq!(page.games.len(), GAMES.len());
            (page.colors[0].1.clone(), page.hologram)
        };
        assert_eq!(look(None), ("#15161a".to_owned(), false));
        assert_eq!(look(Some(GameKind::Indy)), ("#17130f".to_owned(), false));
        assert!(look(Some(GameKind::Yoda)).1);
    }

    #[test]
    fn a_game_is_ready_with_its_own_two_files() {
        let names = ["yodesk.dta", "yodesk.exe", "desktop.daw", "a.wav"].map(str::to_owned);
        assert!(status("yoda", &names).ready);
        let indy = status("indy", &names);
        assert_eq!(
            (indy.ready, indy.data.as_deref()),
            (false, Some("desktop.daw"))
        );
    }
}
