//! The folders of the program in the folders of the system.

use std::fs;
use std::path::{Path, PathBuf};

pub const NAME: &str = "Desktop Stories";

const OLD_NAME: &str = "DeskAdv";

/// The folder of the program in `base`. The folder of an earlier version gets the new name.
pub fn in_folder(base: &Path) -> PathBuf {
    take_over(&base.join(OLD_NAME), base.join(NAME))
}

/// The folder of the options and the game files, which SDL gives as `new`. An earlier version
/// had it one level deeper.
pub fn of_options(new: PathBuf) -> PathBuf {
    let Some(old_parent) = new.parent().map(|base| base.join(OLD_NAME)) else {
        return new;
    };
    let folder = take_over(&old_parent.join(OLD_NAME), new);
    // Only an empty folder goes.
    fs::remove_dir(old_parent).ok();
    folder
}

/// Gives `new`, with the content of `old` when `new` has none. When `old` cannot move, the
/// program goes on with it, so that the player loses nothing.
fn take_over(old: &Path, new: PathBuf) -> PathBuf {
    if !old.is_dir() {
        return new;
    }
    // Only an empty folder goes.
    fs::remove_dir(&new).ok();
    if new.exists() {
        return new;
    }
    match fs::rename(old, &new) {
        Ok(()) => new,
        Err(error) => {
            eprintln!(
                "{} cannot move to {}: {error}",
                old.display(),
                new.display()
            );
            old.to_path_buf()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("da-viewer-{name}-{}", std::process::id()));
        fs::remove_dir_all(&base).ok();
        fs::create_dir_all(&base).expect("a folder for the test");
        base
    }

    fn write(folder: &Path, text: &str) {
        fs::create_dir_all(folder).expect("a folder");
        fs::write(folder.join("save"), text).expect("a file");
    }

    fn read(folder: &Path) -> String {
        fs::read_to_string(folder.join("save")).expect("the file")
    }

    #[test]
    fn the_old_folder_gets_the_new_name() {
        let base = base("old");
        write(&base.join(OLD_NAME), "mine");
        let folder = in_folder(&base);
        assert_eq!(folder, base.join(NAME));
        assert_eq!(read(&folder), "mine");
        assert!(!base.join(OLD_NAME).exists());
        assert_eq!(in_folder(&base), folder);
        fs::remove_dir_all(base).expect("the folder of the test");
    }

    #[test]
    fn the_old_options_move_to_the_empty_folder_of_sdl() {
        let base = base("options");
        write(&base.join(OLD_NAME).join(OLD_NAME), "mine");
        let new = base.join(NAME);
        fs::create_dir(&new).expect("the folder of SDL");
        assert_eq!(of_options(new.join("")), new);
        assert_eq!(read(&new), "mine");
        assert!(!base.join(OLD_NAME).exists());
        fs::remove_dir_all(base).expect("the folder of the test");
    }

    #[test]
    fn the_data_of_both_names_stay() {
        let base = base("both");
        write(&base.join(OLD_NAME), "old");
        write(&base.join(NAME), "new");
        let folder = in_folder(&base);
        assert_eq!(read(&folder), "new");
        assert_eq!(read(&base.join(OLD_NAME)), "old");
        fs::remove_dir_all(base).expect("the folder of the test");
    }

    #[test]
    fn a_first_start_has_only_the_new_folder() {
        let base = base("first");
        assert_eq!(in_folder(&base), base.join(NAME));
        assert!(!base.join(OLD_NAME).exists());
        fs::remove_dir_all(base).expect("the folder of the test");
    }
}
