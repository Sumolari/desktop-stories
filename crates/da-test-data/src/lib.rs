//! The original game files in `binary/`. They are not in the repository. Each game and
//! language has its folder there, with the files of the original disk.

use std::io;
use std::path::{Path, PathBuf};

/// One release of a game: its folder and the names of its two main files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edition {
    folder: &'static str,
    /// The data file.
    pub data: &'static str,
    /// The program.
    pub program: &'static str,
    /// The help file.
    pub help: &'static str,
}

const fn indy(folder: &'static str) -> Edition {
    Edition {
        folder,
        data: "desktop.da_",
        program: "deskadv.ex_",
        help: "deskadv.hl_",
    }
}

const fn yoda(folder: &'static str) -> Edition {
    Edition {
        folder,
        data: "yodesk.dta",
        program: "yodesk.exe",
        help: "yodesk.hlp",
    }
}

pub const INDY_ENGLISH: Edition = indy("Desktop Adventures - EN");
pub const INDY_SPANISH: Edition = indy("Desktop Adventures - ES");
pub const YODA_SPANISH: Edition = yoda("Star Wars - Yoda Stories - ES - Installed");
pub const YODA_JAPANESE: Edition = yoda("Star Wars - Yoda Stories - JP/YODA");
pub const YODA_ENGLISH: Edition = yoda("Star Wars - Yoda Stories - EN");
pub const YODA_GERMAN: Edition = yoda("Star Wars - Yoda Stories - DE/YODA");
pub const YODA_FRENCH: Edition = yoda("Star Wars - Yoda Stories - FR/YODA");
pub const YODA_DUTCH: Edition = yoda("Star Wars - Yoda Stories - NL/Yoda");
pub const YODA_PORTUGUESE: Edition = yoda("Star Wars - Yoda Stories - BR/YODA");

pub const INDY: [Edition; 2] = [INDY_ENGLISH, INDY_SPANISH];
pub const YODA: [Edition; 7] = [
    YODA_SPANISH,
    YODA_JAPANESE,
    YODA_ENGLISH,
    YODA_GERMAN,
    YODA_FRENCH,
    YODA_DUTCH,
    YODA_PORTUGUESE,
];

impl Edition {
    #[must_use]
    pub fn folder(&self) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../binary")
            .join(self.folder)
    }

    /// The bytes of the file `name` of the folder, with its letters in any case.
    ///
    /// # Errors
    /// Returns an error when the file is not there or cannot be read.
    pub fn try_read(&self, name: &str) -> io::Result<Vec<u8>> {
        let folder = self.folder();
        let describe = |error: io::Error| {
            io::Error::new(
                error.kind(),
                format!("{}: {error}", folder.join(name).display()),
            )
        };
        let entry = std::fs::read_dir(&folder)
            .map_err(describe)?
            .filter_map(Result::ok)
            .find(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|other| other.eq_ignore_ascii_case(name))
            })
            .ok_or_else(|| describe(io::ErrorKind::NotFound.into()))?;
        std::fs::read(entry.path()).map_err(describe)
    }

    /// The bytes of the file `name` of the folder, with its letters in any case.
    ///
    /// # Panics
    /// Panics when the file is not there or cannot be read.
    #[must_use]
    pub fn read(&self, name: &str) -> Vec<u8> {
        self.try_read(name)
            .unwrap_or_else(|error| panic!("original game file {error}"))
    }
}
