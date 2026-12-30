//! The files of the two games on this device: each game has its own folder, and a note tells
//! the game that the app played last.

use std::io;
use std::path::{Path, PathBuf};

use da_formats::{GameData, GameKind};
use da_frontend::{FileNames, GivenFiles, SaveReader, game_of_file, is_file};

/// The game files in `folder` as the player gave them: only the names count.
fn given(folder: &Path) -> GivenFiles {
    GivenFiles::of(&names(folder))
}

fn names(folder: &Path) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    read.flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect()
}

/// The game of the files in `folder`, also when a needed file is not there.
#[must_use]
pub fn game_in(folder: &Path) -> Option<GameKind> {
    given(folder).game
}

/// The folders of the game files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameFolders {
    indy: PathBuf,
}

impl GameFolders {
    /// `indy`: the folder of Desktop Adventures. The folder of Yoda Stories and the note are
    /// beside it, with the same start of the name.
    #[must_use]
    pub const fn new(indy: PathBuf) -> Self {
        Self { indy }
    }

    fn beside(&self, end: &str) -> PathBuf {
        let mut name = self.indy.file_name().unwrap_or_default().to_owned();
        name.push(end);
        self.indy.with_file_name(name)
    }

    /// The folder for the files of `game`.
    #[must_use]
    pub fn of(&self, game: GameKind) -> PathBuf {
        match game {
            GameKind::Indy => self.indy.clone(),
            GameKind::Yoda => self.beside("-Yoda"),
        }
    }

    /// Whether `game` has its game data and its program.
    #[must_use]
    pub fn has(&self, game: GameKind) -> bool {
        let given = given(&self.of(game));
        given.ready() && given.game == Some(game)
    }

    /// The games that have their game data and their program.
    #[must_use]
    pub fn games(&self) -> Vec<GameKind> {
        [GameKind::Indy, GameKind::Yoda]
            .into_iter()
            .filter(|&game| self.has(game))
            .collect()
    }

    /// Whether both games have their game data and their program.
    #[must_use]
    pub fn has_both(&self) -> bool {
        self.has(GameKind::Indy) && self.has(GameKind::Yoda)
    }

    /// Reads the saves of `game` with its files.
    ///
    /// # Errors
    /// When a needed file is not there, or the game cannot use it.
    pub fn reader(&self, game: GameKind) -> Result<SaveReader, String> {
        let folder = self.of(game);
        let read = |file: &str| {
            let name = names(&folder).into_iter().find(|name| is_file(name, file));
            let name = name.ok_or_else(|| format!("{file} is not there"))?;
            std::fs::read(folder.join(&name)).map_err(|error| format!("{name}: {error}"))
        };
        let files = FileNames::of(game);
        GameData::from_bytes(&read(files.data)?, &read(files.program)?)
            .map(SaveReader::new)
            .map_err(|error| error.to_string())
    }

    /// The game to play at the start: the last one that has its files, else the other one.
    #[must_use]
    pub fn first(&self) -> Option<GameKind> {
        let last = std::fs::read_to_string(self.beside("-played.txt"))
            .ok()
            .filter(|name| name == NOTE_YODA)
            .map_or(GameKind::Indy, |_| GameKind::Yoda);
        [last, GameKind::Indy, GameKind::Yoda]
            .into_iter()
            .find(|&game| self.has(game))
    }

    /// Notes that the app plays `game` now.
    ///
    /// # Errors
    /// When the system cannot write the note.
    pub fn played(&self, game: GameKind) -> io::Result<()> {
        let name = match game {
            GameKind::Indy => "indy",
            GameKind::Yoda => NOTE_YODA,
        };
        std::fs::write(self.beside("-played.txt"), name)
    }

    /// Moves the files of Yoda Stories out of the first folder: earlier versions kept the
    /// files of any game there. A hidden file (the list of a sync) stays. Call it at the start.
    ///
    /// # Errors
    /// When the system cannot move the folder.
    pub fn repair(&self) -> io::Result<()> {
        if game_in(&self.indy) != Some(GameKind::Yoda) || self.has(GameKind::Yoda) {
            return Ok(());
        }
        let yoda = self.of(GameKind::Yoda);
        std::fs::create_dir_all(&yoda)?;
        for name in names(&self.indy) {
            std::fs::rename(self.indy.join(&name), yoda.join(&name))?;
        }
        Ok(())
    }

    /// Puts the files of the folder `new`, a complete game, in place of the files of the same
    /// game, and notes it as played. The files of the other game stay, and the hidden files.
    ///
    /// # Errors
    /// When `new` has no game, or the system cannot move a folder. The old files then stay.
    pub fn replace(&self, new: &Path) -> io::Result<GameKind> {
        let game = given(new).game.ok_or(io::ErrorKind::InvalidInput)?;
        let folder = self.of(game);
        if let Some(parent) = folder.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let before = self.beside("-before");
        remove(&before)?;
        let had_files = folder.exists();
        if had_files {
            std::fs::rename(&folder, &before)?;
        }
        if let Err(error) = std::fs::rename(new, &folder) {
            if had_files {
                std::fs::rename(&before, &folder)?;
            }
            return Err(error);
        }
        for entry in std::fs::read_dir(&before).into_iter().flatten().flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                let _ = std::fs::rename(entry.path(), folder.join(name));
            }
        }
        self.played(game)?;
        // The new files are in place: a rest of the old ones does no harm.
        let _ = remove(&before);
        Ok(game)
    }
}

/// The word of the note for Yoda Stories.
const NOTE_YODA: &str = "yoda";

fn remove(folder: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// What the files `names` are for `game`: a file that only the other game has does not count.
#[must_use]
pub fn files_of(game: GameKind, names: &[String]) -> GivenFiles {
    let own: Vec<String> = names
        .iter()
        .filter(|name| game_of_file(name).is_none_or(|found| found == game))
        .cloned()
        .collect();
    GivenFiles::of(&own)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDY: [&str; 3] = ["desktop.daw", "deskadv.exe", "push.wav"];
    const YODA: [&str; 3] = ["yodesk.dta", "yodesk.exe", "push.wav"];

    fn root(test: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("da-game-folders-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    fn write(folder: &Path, names: &[&str], text: &str) {
        std::fs::create_dir_all(folder).expect("a folder");
        for name in names {
            std::fs::write(folder.join(name), text).expect("a file");
        }
    }

    #[test]
    fn files_that_the_game_cannot_use_give_no_reader() {
        let root = root("reader");
        let games = GameFolders::new(root.join("GameFiles"));
        let error = games.reader(GameKind::Yoda).err();
        assert!(error.is_some_and(|text| text.ends_with("is not there")));
        write(&games.of(GameKind::Yoda), &YODA, "yoda");
        assert!(games.reader(GameKind::Yoda).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn each_game_has_its_own_folder_and_the_last_one_starts() {
        let root = root("own");
        let games = GameFolders::new(root.join("GameFiles"));
        assert_eq!(games.first(), None);
        write(&games.of(GameKind::Yoda), &YODA, "yoda");
        assert_eq!(games.first(), Some(GameKind::Yoda), "the only one");
        write(&games.of(GameKind::Indy), &INDY, "indy");
        assert_eq!(games.first(), Some(GameKind::Indy), "no note yet");
        games.played(GameKind::Yoda).expect("a note");
        assert_eq!(games.first(), Some(GameKind::Yoda));
        std::fs::remove_file(games.of(GameKind::Yoda).join("yodesk.exe")).expect("a file");
        assert_eq!(
            games.first(),
            Some(GameKind::Indy),
            "the last game has no program"
        );
    }

    #[test]
    fn yoda_stories_leaves_the_folder_of_earlier_versions() {
        let root = root("move");
        let games = GameFolders::new(root.join("GameFiles"));
        games.repair().expect("nothing to do");
        write(&root.join("GameFiles"), &YODA, "yoda");
        games.repair().expect("a move");
        assert!(games.has(GameKind::Yoda) && !games.has(GameKind::Indy));
        write(&games.of(GameKind::Indy), &INDY, "indy");
        games.repair().expect("nothing to do");
        assert!(games.has(GameKind::Yoda) && games.has(GameKind::Indy));
    }

    #[test]
    fn a_new_set_replaces_only_its_own_game() {
        let root = root("replace");
        let games = GameFolders::new(root.join("GameFiles"));
        write(&games.of(GameKind::Indy), &INDY, "old");
        write(&games.of(GameKind::Indy), &[".icloud"], "list");
        write(&games.of(GameKind::Yoda), &YODA, "old");
        let new = root.join("NewGameFiles");
        write(&new, &INDY[..2], "new");
        assert_eq!(games.replace(&new).expect("new files"), GameKind::Indy);
        let folder = games.of(GameKind::Indy);
        assert_eq!(
            std::fs::read(folder.join("desktop.daw")).expect("a file"),
            b"new"
        );
        assert!(folder.join(".icloud").exists());
        assert!(!folder.join("push.wav").exists() && !new.exists());
        assert!(games.has(GameKind::Yoda));
        assert!(games.replace(&new).is_err(), "no new files");
        assert!(games.has(GameKind::Indy));
    }

    #[test]
    fn the_files_of_the_other_game_do_not_count() {
        let names = ["desktop.daw", "yodesk.dta", "yodesk.exe"].map(str::to_owned);
        assert!(files_of(GameKind::Yoda, &names).ready());
        assert!(!files_of(GameKind::Indy, &names).ready());
    }
}
