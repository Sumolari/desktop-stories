//! The check of the files that a player gives, before a front end keeps them.

use da_formats::{GameData, help, szdd};

use crate::HELP_FILE;
use crate::audio::{DRIVER_FILES, PROGRAM_FILE};

/// The game data, unpacked.
const DATA_FILE: &str = "desktop.daw";

/// Whether the game can read `bytes` as its file `name` (in any case, packed or not). `None`
/// when the game has no use for a file with this name. Sounds and music can have any name.
#[must_use]
pub fn check_game_file(name: &str, bytes: &[u8]) -> Option<bool> {
    let name = name.to_ascii_lowercase();
    let is = |file: &str| {
        let stem = &file[..file.len() - 1];
        name == file || name.strip_suffix('_') == Some(stem)
    };
    let has_kind = |kind: &str| {
        name.rsplit_once('.').is_some_and(|(_, extension)| {
            extension == kind || extension.strip_suffix('_') == Some(&kind[..kind.len() - 1])
        })
    };
    let check: fn(&[u8]) -> bool = if is(DATA_FILE) {
        |bytes| GameData::check_data(bytes).is_ok()
    } else if is(PROGRAM_FILE) {
        |bytes| GameData::check_program(bytes).is_ok()
    } else if is(HELP_FILE) {
        |bytes| help::read(bytes).is_ok()
    } else if has_kind("wav") {
        |bytes| da_audio::wave::decode(bytes).is_ok()
    } else if has_kind("mid") {
        |bytes| da_audio::midi::notes(bytes).is_ok()
    } else if DRIVER_FILES.into_iter().any(is) {
        // Only debug mode uses the drivers: `Play::add_driver_file` tells their errors.
        |_| true
    } else {
        return None;
    };
    Some(szdd::expand_if_packed(bytes).is_ok_and(|bytes| check(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIDI: &[u8] = b"MThd\0\0\0\x06\0\0\0\0\0\x60";

    #[test]
    fn a_file_must_have_the_contents_that_its_name_tells() {
        for name in [
            "desktop.daw",
            "DESKTOP.DA_",
            "deskadv.exe",
            "deskadv.hlp",
            "push.wav",
            "PUSH.WA_",
            "theme.mid",
        ] {
            assert_eq!(check_game_file(name, b"other data"), Some(false), "{name}");
            assert_eq!(check_game_file(name, b""), Some(false), "{name}");
        }
        assert_eq!(check_game_file("theme.mid", MIDI), Some(true));
        assert_eq!(check_game_file("theme.mi_", MIDI), Some(true));
        assert_eq!(check_game_file("push.wav", MIDI), Some(false));
    }

    #[test]
    fn the_other_files_of_the_disk_have_no_use() {
        for name in [
            "SETUP.EXE",
            "wing.dl_",
            "wingdib.dr_",
            "readme.txt",
            "noextension",
            "_",
            "",
        ] {
            assert_eq!(check_game_file(name, b"other data"), None, "{name}");
        }
        assert_eq!(check_game_file("msadlib.dr_", b"driver"), Some(true));
    }
}
