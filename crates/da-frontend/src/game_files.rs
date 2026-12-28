//! The check of the files that a player gives, before a front end keeps them.

use da_formats::{GameData, GameKind, help, szdd};

use crate::audio::DRIVER_FILES;

/// The names of the files of a game, in lowercase and unpacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileNames {
    pub data: &'static str,
    pub program: &'static str,
    pub help: &'static str,
}

impl FileNames {
    pub const INDY: Self = Self {
        data: "desktop.daw",
        program: "deskadv.exe",
        help: "deskadv.hlp",
    };
    pub const YODA: Self = Self {
        data: "yodesk.dta",
        program: "yodesk.exe",
        help: "yodesk.hlp",
    };
    pub const ALL: [Self; 2] = [Self::INDY, Self::YODA];

    #[must_use]
    pub const fn of(game: GameKind) -> Self {
        match game {
            GameKind::Indy => Self::INDY,
            GameKind::Yoda => Self::YODA,
        }
    }

    const fn parts(self) -> [&'static str; 3] {
        [self.data, self.program, self.help]
    }
}

/// Whether `name` (in any case) is the file `file` of [`FileNames`], unpacked or packed: the
/// packed form has `_` as its last character.
#[must_use]
pub fn is_file(name: &str, file: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let stem = &file[..file.len() - 1];
    name == file || name.strip_suffix('_') == Some(stem)
}

/// Whether `name` is the game data or the program of `game`.
fn is_main_file(name: &str, game: FileNames) -> bool {
    is_file(name, game.data) || is_file(name, game.program)
}

/// What a front end does with files that the player gave ([`arrange`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arranged {
    /// Two complete games: the player must choose one, and no file is kept until then. Empty
    /// when there is nothing to choose.
    pub choice: Vec<GivenFiles>,
    /// The places of the files to keep in the list of the new files.
    pub keep: Vec<usize>,
    /// The names of the kept files that go away, unpacked and packed.
    pub remove: Vec<String>,
    /// A file of a game that is not the game of the kept files (its lowercase name).
    pub not_used: Option<String>,
}

/// Sorts files that the player gave, with the files of one or of two games. `kept` has the
/// names of the files that the front end keeps already, and `new` the paths of the new files
/// (with `/` or `\`) that the game can read. `chosen` is the answer of the player to
/// [`Arranged::choice`].
///
/// - A complete game wins, and the files of the other game are not used.
/// - The game data of one game and the program of the other both stay: [`GivenFiles::mixed`].
/// - The games have sounds with the same names, so a sound goes with the game data or the
///   program that is nearest in the folders.
#[must_use]
pub fn arrange(kept: &[String], new: &[String], chosen: Option<GameKind>) -> Arranged {
    let new_names: Vec<String> = new.iter().map(|path| file_name(path)).collect();
    let all: Vec<String> = kept.iter().chain(&new_names).cloned().collect();
    let complete = |names: &[String]| -> Vec<GameKind> {
        GAMES
            .into_iter()
            .filter(|&game| {
                let files = FileNames::of(game);
                [files.data, files.program]
                    .iter()
                    .all(|file| names.iter().any(|name| is_file(name, file)))
            })
            .collect()
    };
    let files_of = |game: GameKind| -> Vec<usize> {
        (0..new.len())
            .filter(|&index| belongs(&new_names[index], &new[index], game, new))
            .collect()
    };
    let in_new = complete(&new_names);
    if chosen.is_none() && in_new.len() > 1 {
        let given = |game| {
            let names: Vec<String> = files_of(game)
                .into_iter()
                .map(|index| new_names[index].clone())
                .collect();
            GivenFiles::of(&names)
        };
        return Arranged {
            choice: in_new.into_iter().map(given).collect(),
            ..Arranged::default()
        };
    }
    let game = chosen
        .or_else(|| in_new.first().copied())
        .or_else(|| complete(&all).first().copied());
    let Some(game) = game else {
        return arrange_parts(&new_names);
    };
    let other = |name: &String| game_of_file(name).is_some_and(|found| found != game);
    Arranged {
        choice: Vec::new(),
        keep: files_of(game),
        remove: GAMES
            .into_iter()
            .filter(|&found| found != game)
            .flat_map(|found| FileNames::of(found).parts())
            .flat_map(both_forms)
            .collect(),
        not_used: match chosen {
            Some(_) => None,
            None => new_names.iter().find(|name| other(name)).cloned(),
        },
    }
}

/// [`arrange`] when no game is complete: the front end keeps one file for each part (game data,
/// program, help), and a new one takes the place of the one of the other game.
fn arrange_parts(new: &[String]) -> Arranged {
    let mut arranged = Arranged::default();
    let mut found: [Option<GameKind>; 3] = [None; 3];
    for (index, name) in new.iter().enumerate() {
        let place = GAMES.into_iter().find_map(|game| {
            let parts = FileNames::of(game).parts();
            let part = parts.iter().position(|file| is_file(name, file))?;
            Some((game, part))
        });
        if let Some((game, part)) = place {
            if *found[part].get_or_insert(game) != game {
                arranged.not_used.get_or_insert_with(|| name.clone());
                continue;
            }
            let others = GAMES.into_iter().filter(|&other| other != game);
            arranged
                .remove
                .extend(others.flat_map(|other| both_forms(FileNames::of(other).parts()[part])));
        }
        arranged.keep.push(index);
    }
    arranged
}

const GAMES: [GameKind; 2] = [GameKind::Indy, GameKind::Yoda];

/// The game that has a file `name` as its game data, program or help.
#[must_use]
pub fn game_of_file(name: &str) -> Option<GameKind> {
    GAMES.into_iter().find(|&game| {
        let mut parts = FileNames::of(game).parts().into_iter();
        parts.any(|file| is_file(name, file))
    })
}

/// Whether the file `path` with the name `name` is for `game`, among the files `all`.
fn belongs(name: &str, path: &str, game: GameKind, all: &[String]) -> bool {
    if let Some(found) = game_of_file(name) {
        return found == game;
    }
    let near = |game: GameKind| {
        all.iter()
            .filter(|other| is_main_file(&file_name(other), FileNames::of(game)))
            .map(|other| {
                folders(path)
                    .zip(folders(other))
                    .take_while(|(a, b)| a == b)
                    .count()
            })
            .max()
            .unwrap_or(0)
    };
    GAMES
        .into_iter()
        .all(|other| other == game || near(other) <= near(game))
}

fn folders(path: &str) -> impl Iterator<Item = &str> {
    let end = path.rfind(['/', '\\']).unwrap_or(0);
    path[..end].split(['/', '\\'])
}

fn file_name(path: &str) -> String {
    let start = path.rfind(['/', '\\']).map_or(0, |place| place + 1);
    path[start..].to_ascii_lowercase()
}

/// A file name, and the name of its packed form.
fn both_forms(file: &str) -> [String; 2] {
    [file.to_owned(), format!("{}_", &file[..file.len() - 1])]
}

/// The files that go away when a front end keeps the file `name`: with the game data or the
/// program of one game, the needed files and the help of the other games, unpacked and packed.
#[must_use]
pub fn replaced_files(name: &str) -> Vec<String> {
    let others = FileNames::ALL.into_iter().filter(|&game| {
        !is_main_file(name, game)
            && FileNames::ALL
                .into_iter()
                .any(|game| is_main_file(name, game))
    });
    others
        .flat_map(FileNames::parts)
        .flat_map(both_forms)
        .collect()
}

/// The files that the player gave: the game, the names of the game data, the program and the
/// help, and the counts of the sounds and the music.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GivenFiles {
    /// The game of the needed files, also when one of them is not there. `None` for the game
    /// data of one game and the program of the other ([`Self::mixed`]).
    pub game: Option<GameKind>,
    pub data: Option<String>,
    pub program: Option<String>,
    pub sounds: usize,
    pub music: usize,
    pub help: Option<String>,
}

impl GivenFiles {
    /// The files with `names`, which the game can read.
    #[must_use]
    pub fn of(names: &[String]) -> Self {
        let find = |file: &str| {
            names
                .iter()
                .find(|name| is_file(name, file))
                .map(|name| name.to_lowercase())
        };
        let count = |kind| names.iter().filter(|name| has_kind(name, kind)).count();
        let part = |part: fn(FileNames) -> &'static str| {
            GAMES
                .into_iter()
                .find_map(|game| Some((game, find(part(FileNames::of(game)))?)))
        };
        let (data, program) = (part(|names| names.data), part(|names| names.program));
        let complete = GAMES.into_iter().find(|&game| {
            let files = FileNames::of(game);
            find(files.data).is_some() && find(files.program).is_some()
        });
        if let (None, Some((_, data)), Some((_, program))) = (complete, &data, &program) {
            return Self {
                game: None,
                data: Some(data.clone()),
                program: Some(program.clone()),
                sounds: count("wav"),
                music: count("mid"),
                help: part(|names| names.help).map(|(_, name)| name),
            };
        }
        let game = complete.or_else(|| data.or(program).map(|(game, _)| game));
        let file = |part: fn(FileNames) -> &'static str| {
            game.and_then(|game| find(part(FileNames::of(game))))
        };
        Self {
            game,
            data: file(|names| names.data),
            program: file(|names| names.program),
            sounds: count("wav"),
            music: count("mid"),
            help: match game {
                Some(_) => file(|names| names.help),
                None => FileNames::ALL
                    .into_iter()
                    .find_map(|names| find(names.help)),
            },
        }
    }

    /// The game can start: both needed files are there.
    #[must_use]
    pub const fn ready(&self) -> bool {
        self.game.is_some() && self.data.is_some() && self.program.is_some()
    }

    /// The game data is from one game and the program from the other.
    #[must_use]
    pub const fn mixed(&self) -> bool {
        self.game.is_none() && self.data.is_some() && self.program.is_some()
    }
}

/// Whether `name` has the extension `kind` (in any case), unpacked or packed.
fn has_kind(name: &str, kind: &str) -> bool {
    name.to_ascii_lowercase()
        .rsplit_once('.')
        .is_some_and(|(_, extension)| {
            extension == kind || extension.strip_suffix('_') == Some(&kind[..kind.len() - 1])
        })
}

/// Whether the game can read `bytes` as its file `name` (in any case, packed or not). `None`
/// when the game has no use for a file with this name. Sounds and music can have any name.
#[must_use]
pub fn check_game_file(name: &str, bytes: &[u8]) -> Option<bool> {
    let name = name.to_ascii_lowercase();
    let is = |file: &str| is_file(&name, file);
    let is_any = |part: fn(FileNames) -> &'static str| FileNames::ALL.map(part).into_iter().any(is);

    let check: fn(&[u8]) -> bool = if is_any(|names| names.data) {
        |bytes| GameData::check_data(bytes).is_ok()
    } else if is_any(|names| names.program) {
        |bytes| GameData::check_program(bytes).is_ok()
    } else if is_any(|names| names.help) {
        |bytes| help::read(bytes).is_ok()
    } else if has_kind(&name, "wav") {
        |bytes| da_audio::wave::decode(bytes).is_ok()
    } else if has_kind(&name, "mid") {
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
            "YODESK.DTA",
            "yodesk.exe",
            "yodesk.hlp",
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

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    #[test]
    fn the_names_of_the_files_tell_the_game() {
        let yoda = GivenFiles::of(&names(&["YODESK.DTA", "push.wav", "yodesk.hlp"]));
        assert_eq!(yoda.game, Some(GameKind::Yoda));
        assert_eq!(yoda.data.as_deref(), Some("yodesk.dta"));
        assert_eq!((yoda.sounds, yoda.music), (1, 0));
        assert_eq!(yoda.help.as_deref(), Some("yodesk.hlp"));
        assert!(!yoda.ready());
        let indy = GivenFiles::of(&names(&["desktop.da_", "deskadv.ex_", "theme.mi_"]));
        assert_eq!(indy.game, Some(GameKind::Indy));
        assert_eq!((indy.ready(), indy.music), (true, 1));
        assert_eq!(GivenFiles::of(&names(&["push.wav"])).game, None);
    }

    #[test]
    fn the_needed_files_of_one_game_replace_those_of_the_other() {
        let replaced = replaced_files("YODESK.EXE");
        assert_eq!(replaced, replaced_files("yodesk.dta"));
        assert_eq!(replaced.len(), 6);
        assert!(replaced.contains(&"desktop.da_".to_owned()));
        assert_eq!(replaced_files("push.wav"), [] as [std::string::String; 0]);
        assert_eq!(replaced_files("yodesk.hlp"), [] as [std::string::String; 0]);
    }

    const INDY: [&str; 4] = [
        "cd/INDY/DESKTOP.DAW",
        "cd/INDY/DESKADV.EXE",
        "cd/INDY/DESKADV.HLP",
        "cd/INDY/PUSH.WAV",
    ];
    const YODA: [&str; 3] = [
        "cd/YODA/YODESK.DTA",
        "cd/YODA/YODESK.EXE",
        "cd/YODA/SFX/PUSH.WAV",
    ];

    #[test]
    fn two_complete_games_give_a_choice_with_the_sounds_of_each_folder() {
        let new = names(&[&INDY[..], &YODA[..], &["cd/theme.mid"]].concat());
        let arranged = arrange(&[], &new, None);
        assert_eq!(arranged.keep, [0; 0]);
        let games: Vec<_> = arranged
            .choice
            .iter()
            .map(|given| {
                (
                    given.game,
                    given.ready(),
                    given.sounds,
                    given.help.is_some(),
                )
            })
            .collect();
        assert_eq!(
            games,
            [
                (Some(GameKind::Indy), true, 1, true),
                (Some(GameKind::Yoda), true, 1, false)
            ]
        );
        let chosen = arrange(&[], &new, Some(GameKind::Yoda));
        assert_eq!((chosen.keep, chosen.not_used), (vec![4, 5, 6, 7], None));
        assert!(chosen.remove.contains(&"desktop.da_".to_owned()));
    }

    #[test]
    fn a_complete_game_wins_over_a_file_of_the_other() {
        let new = names(&[&YODA[..], &["cd/DESKADV.EXE"]].concat());
        let arranged = arrange(&[], &new, None);
        assert_eq!(arranged.keep, [0, 1, 2]);
        assert_eq!(arranged.not_used.as_deref(), Some("deskadv.exe"));
        let kept = names(&["yodesk.dta", "yodesk.exe"]);
        let later = arrange(&kept, &names(&["DESKADV.EXE"]), None);
        assert_eq!(later.keep, [0; 0], "the kept game stays");
        assert_eq!(later.not_used.as_deref(), Some("deskadv.exe"));
        let other_game = arrange(&kept, &names(&INDY), None);
        assert_eq!((other_game.keep.len(), other_game.not_used), (4, None));
        assert!(other_game.remove.contains(&"yodesk.dta".to_owned()));
    }

    #[test]
    fn the_data_of_one_game_and_the_program_of_the_other_stay_until_one_game_is_complete() {
        let both = names(&["DESKTOP.DAW", "YODESK.EXE", "push.wav"]);
        assert_eq!(arrange(&[], &both, None).keep, [0, 1, 2]);
        let kept = names(&["desktop.daw"]);
        let arranged = arrange(&kept, &names(&["YODESK.EXE"]), None);
        assert_eq!(arranged.keep, [0]);
        assert!(!arranged.remove.contains(&"desktop.daw".to_owned()));
        let given = GivenFiles::of(&names(&["desktop.daw", "yodesk.exe"]));
        assert!(given.mixed() && !given.ready());
        let kept = names(&["desktop.daw", "yodesk.exe"]);
        let complete = arrange(&kept, &names(&["yodesk.dta"]), None);
        assert_eq!((complete.keep, complete.not_used), (vec![0], None));
        assert!(complete.remove.contains(&"desktop.daw".to_owned()));
    }

    #[test]
    fn new_game_data_takes_the_place_of_the_other_game_data() {
        let kept = names(&["desktop.daw"]);
        let arranged = arrange(&kept, &names(&["yodesk.dta"]), None);
        assert_eq!(arranged.keep, [0]);
        assert_eq!(arranged.remove, ["desktop.daw", "desktop.da_"]);
        let two = arrange(&[], &names(&["desktop.daw", "yodesk.dta"]), None);
        assert_eq!(
            (two.keep, two.not_used.as_deref()),
            (vec![0], Some("yodesk.dta"))
        );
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
