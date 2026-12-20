//! The files of the original game and the profile. The program does not have the game
//! files: they are in the folder of the program or in the folder that the player chose,
//! from which the program keeps a copy in its own folder.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use da_formats::GameData;
use da_frontend::{DRIVER_FILES, HELP_FILE, Play, check_game_file};
use da_ui_model::screens::files::Given;

/// The game data and the program, unpacked or packed.
const DATA: &str = "desktop.daw";
const PROGRAM: &str = "deskadv.exe";
/// The kinds of the files that the game can use, unpacked; the last letter of a packed
/// file is `_`.
const KINDS: [&str; 7] = ["daw", "exe", "wav", "mid", "hlp", "drv", "vxd"];
/// The folders in a folder of the player that the program searches (a CD has few).
const DEPTH: usize = 4;

/// The files of one folder by their lowercase names.
pub struct GameFiles(HashMap<String, PathBuf>);

impl GameFiles {
    /// The files of `folder` when it has the game data and the program.
    pub fn find(folder: &Path) -> Option<Self> {
        let files = Self::in_folder(folder);
        (files.path(DATA).is_some() && files.path(PROGRAM).is_some()).then_some(files)
    }

    fn in_folder(folder: &Path) -> Self {
        Self(
            entries(folder)
                .filter(|path| path.is_file())
                .filter_map(|path| Some((lowercase_name(&path)?, path)))
                .collect(),
        )
    }

    /// The path of the file `name` (lowercase, unpacked), or of its packed form.
    fn path(&self, name: &str) -> Option<&PathBuf> {
        self.0.get(name).or_else(|| self.0.get(&packed(name)))
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path(name)?).ok()
    }

    /// The game, with its sounds, music and help. `debug` is the debug mode of the build.
    pub fn load(&self, profile: &str, debug: bool) -> Result<Play, String> {
        use std::hash::{BuildHasher, RandomState};
        let bytes = |name| {
            self.read(name)
                .ok_or_else(|| format!("{name} cannot be read"))
        };
        let game = GameData::from_bytes(&bytes(DATA)?, &bytes(PROGRAM)?)
            .map_err(|error| error.to_string())?;
        let mut play = Play::new(game, 0);
        play.set_debug_mode(debug);
        // RandomState has random keys of the system.
        let entropy = RandomState::new().hash_one(0_u8);
        play.set_world_seed(da_frontend::random_world_seed(entropy));
        play.load_profile(profile);
        let log = |result: Result<(), String>| {
            if let Err(error) = result {
                eprintln!("game files: {error}");
            }
        };
        if debug {
            for name in DRIVER_FILES {
                if let Some(bytes) = self.read(name) {
                    log(play.add_driver_file(name, &bytes));
                }
            }
        }
        for name in play.sound_files() {
            if let Some(bytes) = self.read(&name) {
                log(play.add_sound_file(&name, &bytes));
            }
        }
        if let Some(bytes) = self.read(HELP_FILE) {
            log(play.add_help_file(&bytes));
        }
        Ok(play)
    }
}

/// The files in `folder` that the game can read, for the checklist of the files screen.
pub fn given(folder: &Path) -> Given {
    let mut files = GameFiles::in_folder(folder);
    files.0.retain(|name, path| check(name, path) == Some(true));
    let name = |name| files.path(name).and_then(|path| lowercase_name(path));
    let count = |kind: &str| files.0.values().filter(|path| has_kind(path, kind)).count();
    Given {
        data: name(DATA),
        program: name(PROGRAM),
        sounds: count("wav"),
        music: count("mid"),
        help: name(HELP_FILE),
    }
}

/// The kinds of the game files for a filter of a file box.
pub fn patterns() -> String {
    KINDS
        .iter()
        .flat_map(|kind| [(*kind).to_owned(), packed(kind)])
        .collect::<Vec<_>>()
        .join(";")
}

pub fn cannot_read(error: &str) -> String {
    da_i18n::text_with(
        "apple-files-cannot-read",
        &[("error", da_i18n::Value::Text(error))],
    )
}

/// What [`store`] did with the files that the player gave.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Stored {
    pub copied: usize,
    /// The names of the files that the game cannot read.
    pub refused: Vec<String>,
}

impl Stored {
    /// What the player must know, if anything.
    pub fn problem(&self) -> Option<String> {
        const SHOWN: usize = 3;
        if self.refused.is_empty() {
            return (self.copied == 0).then(|| da_i18n::text("apple-files-none").to_owned());
        }
        let mut names = self.refused[..self.refused.len().min(SHOWN)].join(", ");
        if self.refused.len() > SHOWN {
            names.push('…');
        }
        Some(da_i18n::text_with(
            "apple-files-refused",
            &[("files", da_i18n::Value::Text(&names))],
        ))
    }
}

/// Copies the game files in `from` into `to`: files, and the files in folders and in their
/// folders. The files that the game cannot read stay out.
/// The files that are in `to` already stay: a copy onto itself makes a file empty.
pub fn store(from: &[PathBuf], to: &Path) -> io::Result<Stored> {
    std::fs::create_dir_all(to)?;
    let to = to.canonicalize()?;
    let mut stored = Stored::default();
    let files = from.iter().flat_map(|path| {
        if path.is_dir() {
            game_files(path, DEPTH)
        } else {
            Vec::from_iter(is_game_file(path).then(|| path.clone()))
        }
    });
    for file in files {
        let Some(name) = lowercase_name(&file) else {
            continue;
        };
        match check(&name, &file) {
            Some(true) => {
                if file.canonicalize()?.parent() != Some(&to) {
                    std::fs::copy(&file, to.join(name))?;
                }
                stored.copied += 1;
            }
            Some(false) => stored.refused.push(name),
            None => {}
        }
    }
    stored.refused.sort();
    stored.refused.dedup();
    Ok(stored)
}

/// As [`check_game_file`]; the game cannot use a file that the system cannot read.
fn check(name: &str, path: &Path) -> Option<bool> {
    check_game_file(name, &std::fs::read(path).unwrap_or_default())
}

/// Puts the folder `new` in place of the folder `old`.
pub fn replace(old: &Path, new: &Path) -> io::Result<()> {
    let before = old.with_extension("old");
    remove(&before)?;
    let had_files = old.exists();
    if had_files {
        std::fs::rename(old, &before)?;
    }
    if let Err(error) = std::fs::rename(new, old) {
        if had_files {
            std::fs::rename(&before, old)?;
        }
        return Err(error);
    }
    // The new files are in place: a rest of the old ones does no harm.
    if let Err(error) = remove(&before) {
        eprintln!("{}: {error}", before.display());
    }
    Ok(())
}

/// Removes a folder of the program with its files, if it is there.
pub fn remove(folder: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn game_files(folder: &Path, depth: usize) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for path in entries(folder) {
        // Not a link: it could go back to a folder above.
        if path.is_dir() && !path.is_symlink() {
            if depth > 0 {
                files.extend(game_files(&path, depth - 1));
            }
        } else if is_game_file(&path) {
            files.push(path);
        }
    }
    files
}

fn is_game_file(path: &Path) -> bool {
    KINDS.iter().any(|kind| has_kind(path, kind))
}

/// Whether `path` has the extension `kind`, or its packed form.
fn has_kind(path: &Path, kind: &str) -> bool {
    path.extension().is_some_and(|extension| {
        let extension = extension.to_string_lossy().to_ascii_lowercase();
        extension == kind || extension == packed(kind)
    })
}

/// The packed form of a file name or of an extension: its last letter is `_`.
fn packed(name: &str) -> String {
    let mut name = name.to_owned();
    name.pop();
    name.push('_');
    name
}

fn lowercase_name(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_str()?.to_ascii_lowercase())
}

/// The paths in `folder`; none when it cannot be read.
fn entries(folder: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
}

/// The profile of the original (`DESKADV.INI`), which keeps the options.
pub struct Profile {
    path: PathBuf,
    saved_changes: u64,
}

impl Profile {
    pub fn new(folder: &Path) -> Self {
        Self {
            path: folder.join("DESKADV.INI"),
            saved_changes: 0,
        }
    }

    /// The text of the profile; empty when there is none.
    pub fn read(&self) -> String {
        std::fs::read(&self.path)
            .map_or_default(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The profile of `play` is the one in the file now.
    pub fn loaded(&mut self, play: &Play) {
        self.saved_changes = play.profile_changes();
    }

    pub fn save_if_changed(&mut self, play: &Play) {
        if play.profile_changes() != self.saved_changes {
            self.save(play);
        }
    }

    /// Writes a new file and then puts it in place of the old one, so that a stop of the
    /// computer during the write keeps the old profile.
    pub fn save(&mut self, play: &Play) {
        self.saved_changes = play.profile_changes();
        let new = self.path.with_extension("new");
        let written = std::fs::write(&new, play.profile_text())
            .and_then(|()| std::fs::rename(&new, &self.path));
        if let Err(error) = written {
            eprintln!("{}: {error}", self.path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty folder for one test.
    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("da-viewer-{}-{name}", std::process::id()));
        std::fs::remove_dir_all(&folder).ok();
        std::fs::create_dir_all(&folder).expect("a folder");
        folder
    }

    #[test]
    fn a_folder_with_the_data_and_the_program_has_the_game() {
        let folder = folder("find");
        assert!(GameFiles::find(&folder).is_none());
        std::fs::write(folder.join("DESKTOP.DA_"), "data").expect("a file");
        assert!(GameFiles::find(&folder).is_none(), "no program");
        std::fs::write(folder.join("Deskadv.exe"), "program").expect("a file");
        let files = GameFiles::find(&folder).expect("the game");
        assert_eq!(files.read(DATA).as_deref(), Some(&b"data"[..]));
        assert_eq!(files.read(PROGRAM).as_deref(), Some(&b"program"[..]));
        assert_eq!(files.read("push.wav"), None);
        assert!(files.load("", false).is_err(), "not the real files");
        std::fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn the_store_keeps_only_game_files_also_of_folders() {
        let folder = folder("store");
        let (from, to) = (folder.join("cd"), folder.join("kept"));
        std::fs::create_dir_all(from.join("SOUND")).expect("a folder");
        for name in ["DESKTOP.DAW", "SETUP.EXE", "README.TXT", "NOKIND"] {
            std::fs::write(from.join(name), name).expect("a file");
        }
        for name in ["THEME.MID", "SOUND/EERIE.MI_"] {
            std::fs::write(from.join(name), b"MThd\0\0\0\x06\0\0\0\0\0\x60").expect("a file");
        }
        let store = |from: PathBuf| {
            let stored = store(&[from], &to).expect("the copies");
            (stored.copied, stored.problem())
        };
        let refused = da_i18n::text_with(
            "apple-files-refused",
            &[("files", da_i18n::Value::Text("desktop.daw"))],
        );
        assert_eq!(store(from.clone()), (2, Some(refused.clone())));
        let mut names: Vec<_> = entries(&to)
            .filter_map(|path| lowercase_name(&path))
            .collect();
        names.sort();
        assert_eq!(names, ["eerie.mi_", "theme.mid"]);
        let none = da_i18n::text("apple-files-none").to_owned();
        assert_eq!(store(from.join("none")), (0, Some(none)));
        assert_eq!(store(folder.clone()), (4, Some(refused)));
        let kept = std::fs::read(to.join("theme.mid")).expect("the copy");
        assert!(!kept.is_empty(), "a copy onto itself does not empty it");
        assert_eq!(store(from.join("SOUND/EERIE.MI_")), (1, None));
        std::fs::write(to.join("deskadv.exe"), "from an earlier version").expect("a file");
        let given = given(&to);
        assert_eq!(given.program, None, "the game cannot read it");
        assert_eq!((given.sounds, given.music), (0, 2));
        std::fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn the_problem_names_at_most_three_files() {
        let stored = Stored {
            copied: 1,
            refused: ["a.wav", "b.wav", "c.wav", "d.wav"]
                .map(str::to_owned)
                .to_vec(),
        };
        let problem = stored.problem().expect("a problem");
        assert!(problem.contains("a.wav, b.wav, c.wav…"), "{problem}");
    }

    #[test]
    fn a_new_set_replaces_all_the_old_files() {
        let folder = folder("replace");
        let (old, new) = (folder.join("GameFiles"), folder.join("NewGameFiles"));
        let write = |folder: &Path, name: &str| {
            std::fs::create_dir_all(folder).expect("a folder");
            std::fs::write(folder.join(name), name).expect("a file");
        };
        let names = |folder: &Path| {
            entries(folder)
                .filter_map(|path| lowercase_name(&path))
                .collect::<Vec<_>>()
        };
        write(&new, "desktop.daw");
        replace(&old, &new).expect("no files before");
        assert_eq!(names(&old), ["desktop.daw"]);
        write(&new, "desktop.da_");
        replace(&old, &new).expect("the new files");
        assert_eq!(names(&old), ["desktop.da_"]);
        assert!(replace(&old, &new).is_err(), "no new files");
        assert_eq!(names(&old), ["desktop.da_"], "the old files stay");
        assert_eq!(entries(&folder).count(), 1);
        std::fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn the_file_box_takes_packed_files_too() {
        let patterns = patterns();
        let kinds: Vec<_> = patterns.split(';').collect();
        assert!(
            ["daw", "da_", "wav", "wa_"]
                .iter()
                .all(|kind| kinds.contains(kind))
        );
    }
}
