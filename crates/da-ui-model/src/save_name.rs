//! The names of the files that the game writes (not in the original, which asks for one): the
//! game and the date and time, so that the player can read them and two devices with the same
//! saves in iCloud do not take the same name. The names are the same in all languages.

use da_formats::GameKind;

use crate::saves::civil_from_days;

const EXTENSION: &str = ".WLD";
const AUTOSAVE: &str = " autosave ";
/// The names of the versions before had `AUTO` and 8 hexadecimal digits.
const OLD_AUTOSAVE: &str = "AUTO";
const OLD_DIGITS: usize = 8;
/// A date and time in a name: `0` is a digit.
const STAMP: &str = "0000-00-00 00.00.00";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveKind {
    Manual,
    Automatic,
}

/// The clock of the host: the time now in ms since 1970 UTC, and its time zone.
#[derive(Clone, Copy, Debug)]
pub struct NameClock {
    pub now_ms: fn() -> i64,
    pub utc_offset_minutes: i32,
}

impl Default for NameClock {
    fn default() -> Self {
        Self {
            now_ms: || 0,
            utc_offset_minutes: 0,
        }
    }
}

impl PartialEq for NameClock {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::fn_addr_eq(self.now_ms, other.now_ms)
            && self.utc_offset_minutes == other.utc_offset_minutes
    }
}

impl Eq for NameClock {}

impl NameClock {
    /// The time now in the time zone of the host, in seconds.
    #[must_use]
    pub fn local_seconds(&self) -> i64 {
        (self.now_ms)().div_euclid(1000) + i64::from(self.utc_offset_minutes) * 60
    }
}

/// The name of a new file at `local_seconds`, or at the first second after it whose name is
/// not `taken`.
#[must_use]
pub fn save_name(
    game: GameKind,
    kind: SaveKind,
    local_seconds: i64,
    taken: impl Fn(&str) -> bool,
) -> String {
    let mut seconds = local_seconds;
    loop {
        let name = name_at(game, kind, seconds);
        if !taken(&name) {
            return name;
        }
        seconds += 1;
    }
}

fn name_at(game: GameKind, kind: SaveKind, seconds: i64) -> String {
    let game = match game {
        GameKind::Indy => "Desktop Adventures",
        GameKind::Yoda => "Yoda Stories",
    };
    let kind = match kind {
        SaveKind::Manual => " ",
        SaveKind::Automatic => AUTOSAVE,
    };
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    let in_day = seconds.rem_euclid(86_400);
    let (hour, minute, second) = (in_day / 3600, in_day / 60 % 60, in_day % 60);
    format!(
        "{game}{kind}{year:04}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}{EXTENSION}"
    )
}

/// The name of a save is that of an autosave.
#[must_use]
pub fn is_autosave(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    let Some(stem) = upper.strip_suffix(EXTENSION) else {
        return false;
    };
    let is_old = stem.strip_prefix(OLD_AUTOSAVE).is_some_and(|digits| {
        digits.len() == OLD_DIGITS && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
    });
    is_old
        || stem
            .rsplit_once(&AUTOSAVE.to_ascii_uppercase())
            .is_some_and(|(_, stamp)| is_stamp(stamp))
}

fn is_stamp(text: &str) -> bool {
    text.len() == STAMP.len()
        && text.bytes().zip(STAMP.bytes()).all(|(byte, form)| {
            if form == b'0' {
                byte.is_ascii_digit()
            } else {
                byte == form
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: i64 = 1_798_652_525;

    #[test]
    fn a_name_has_the_game_and_the_date() {
        let name = |game, kind| save_name(game, kind, AT, |_| false);
        assert_eq!(
            name(GameKind::Yoda, SaveKind::Automatic),
            "Yoda Stories autosave 2026-12-30 17.42.05.WLD"
        );
        assert_eq!(
            name(GameKind::Indy, SaveKind::Manual),
            "Desktop Adventures 2026-12-30 17.42.05.WLD"
        );
    }

    #[test]
    fn a_taken_name_gives_the_next_second() {
        let first = save_name(GameKind::Yoda, SaveKind::Manual, AT, |_| false);
        let next = save_name(GameKind::Yoda, SaveKind::Manual, AT, |name| name == first);
        assert_eq!(next, "Yoda Stories 2026-12-30 17.42.06.WLD");
    }

    #[test]
    fn the_clock_gives_the_time_of_its_zone() {
        let clock = NameClock {
            now_ms: || 1_500,
            utc_offset_minutes: 60,
        };
        assert_eq!(clock.local_seconds(), 3601);
    }

    #[test]
    fn autosaves_have_their_own_names() {
        for game in [GameKind::Indy, GameKind::Yoda] {
            let name = |kind| save_name(game, kind, AT, |_| false);
            assert!(is_autosave(&name(SaveKind::Automatic)));
            assert!(is_autosave(&name(SaveKind::Automatic).to_lowercase()));
            assert!(!is_autosave(&name(SaveKind::Manual)));
        }
        assert!(is_autosave("auto0000beef.wld"));
        for name in [
            "SAVE0001.WLD",
            "AUTO1.WLD",
            "AUTO0000000G.WLD",
            "AUTO.WLD",
            "My autosave.WLD",
            "Yoda Stories autosave 2026-12-30 17.42.05 copy.WLD",
        ] {
            assert!(!is_autosave(name), "{name}");
        }
    }
}
