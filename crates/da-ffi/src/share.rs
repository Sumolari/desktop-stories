//! The file server of tvOS for Swift (decision 76): [`FileShare`] for the screen that asks
//! for the game files before a game exists, and the server of Share files, which
//! [`crate::Game`] runs itself for the UI. [`qr_code`] gives the QR code of a link.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use da_file_server::{Changes, FileServer, Folders, PageTexts, StartError};

/// The folders that the server shares: the saves, their thumbnails and the game files.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ShareFolders {
    pub saves: String,
    pub thumbnails: String,
    pub game: String,
    /// The game files inside the app (debug builds), read only.
    pub bundled_game: Option<String>,
}

impl ShareFolders {
    pub(crate) fn folders(&self) -> Folders {
        Folders {
            saves: PathBuf::from(&self.saves),
            thumbnails: PathBuf::from(&self.thumbnails),
            game: PathBuf::from(&self.game),
            bundled_game: self.bundled_game.as_ref().map(PathBuf::from),
            check: Arc::new(da_frontend::check_game_file),
            replaced: da_frontend::replaced_files,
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

/// The texts of the page of the server, in the language of the UI now.
pub(crate) fn page_texts() -> PageTexts {
    const PLAIN: [&str; 12] = [
        "web-share-title",
        "web-share-code-prompt",
        "web-share-code-wrong",
        "web-share-saves",
        "web-share-game-files",
        "web-share-drop",
        "web-share-choose",
        "web-share-download",
        "web-share-delete",
        "web-share-empty",
        "web-share-closed",
        "web-share-in-app",
    ];
    const WITH_FILE: [&str; 4] = [
        "web-share-delete-ask",
        "web-share-sent",
        "web-share-refused",
        "web-share-failed",
    ];
    let short = |id: &str| id.trim_start_matches("web-share-").to_owned();
    let mut texts: Vec<(String, String)> = PLAIN
        .iter()
        .map(|&id| (short(id), da_i18n::text(id).to_owned()))
        .collect();
    texts.extend(WITH_FILE.iter().map(|&id| {
        (
            short(id),
            da_i18n::text_with(id, &[("file", "{file}".into())]),
        )
    }));
    PageTexts {
        lang: da_i18n::current().code().to_owned(),
        texts,
    }
}

/// The text of a server that cannot start, for the player.
pub(crate) fn start_error(error: &StartError) -> String {
    match error {
        StartError::NoNetwork => da_i18n::text("share-files-no-network").to_owned(),
        StartError::Io(error) => error.to_string(),
    }
}

/// The server of the screen that asks for the game files (tvOS): it runs from its start to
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
        let (server, error) = match FileServer::start(folders.folders(), page_texts()) {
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
    use super::{page_texts, qr_code};

    #[test]
    fn a_qr_code_is_square() {
        let code = qr_code("http://10.0.0.2:8080/?code=123456").expect("a code");
        assert_eq!(code.dark.len(), (code.size * code.size) as usize);
        assert!(code.dark[0], "a finder corner");
    }

    #[test]
    fn the_page_texts_keep_the_place_of_the_file_name() {
        let texts = page_texts();
        let sent = texts
            .texts
            .iter()
            .find(|(id, _)| id == "sent")
            .expect("the text");
        assert!(sent.1.contains("{file}"), "{}", sent.1);
        assert!(texts.texts.iter().all(|(id, text)| id != text));
    }
}
