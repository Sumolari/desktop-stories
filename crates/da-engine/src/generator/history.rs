//! The history in `DESKADV.INI`, section `GameData`. The original reads it at the start
//! of each world (`seg4:0xEB1E` for the zones, `seg4:0xE79E` for the goals) and writes it
//! at the end of a world (`seg5:0x380`, `seg5:0x0`).
//!
//! Each key holds `S,K,N,v1,…,vN`: the seed of the world, a key `K` (`rand() % 255 + 1`),
//! a count, and the numbers with `K` added. The zones are in the keys `Hawaii0`,
//! `Hawaii1`, …, the goals in `Wyoming0`, … The reader reads the keys in order until a
//! value starts with `0`, the default text of a missing key.
//!
//! The original writes 10 numbers in each key, and no key for the rest when the count is
//! a multiple of 10 (seen in QEMU with 10 and 20 zones). What it writes for an empty list
//! is not known; no world was seen with less than 6 used zones, and an empty goal list
//! gets goal 134 before the write.
//!
//! Mistake of the original that [`HistoryProfile`] copies: the writer does not remove the
//! keys that it does not write. When the last world wrote `Hawaii0` and `Hawaii1` and the
//! new world writes only `Hawaii0`, the old `Hawaii1` stays, and the next world reads its
//! zones as used zones too (seen in QEMU: a world of size 1 after the start world).

use std::fmt::Write;

use super::{GeneratedWorld, History};

const SECTION: &str = "GameData";
const ZONE_KEY: &str = "Hawaii";
const GOAL_KEY: &str = "Wyoming";
const NUMBERS_PER_KEY: usize = 10;

impl History {
    /// The history in the text of a `DESKADV.INI` file.
    #[must_use]
    pub fn from_profile(text: &str) -> Self {
        HistoryProfile::from_text(text).history()
    }

    /// The keys and values of section `GameData` that the original writes for this
    /// history, with the seed of the world and the two keys of the writer.
    #[must_use]
    pub fn profile_keys(&self, seed: i32, keys: [u16; 2]) -> Vec<(String, String)> {
        let mut entries = write_list(ZONE_KEY, &self.used_zones, seed, keys[0]);
        entries.extend(write_list(GOAL_KEY, &self.recent_goals, seed, keys[1]));
        entries
    }
}

/// Section `GameData` of `DESKADV.INI`, which the original reads at the start of each world
/// and writes at its end.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryProfile {
    entries: Vec<(String, String)>,
}

impl HistoryProfile {
    /// The section in the text of a `DESKADV.INI` file.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        Self {
            entries: profile_section(text, SECTION),
        }
    }

    /// The history that the next world reads.
    #[must_use]
    pub fn history(&self) -> History {
        History {
            used_zones: read_list(&self.entries, ZONE_KEY),
            recent_goals: read_list(&self.entries, GOAL_KEY),
        }
    }

    /// Writes the history of `world`. A key that the world does not write keeps its value.
    pub fn write(&mut self, world: &GeneratedWorld) {
        for (key, value) in world.history.profile_keys(world.seed, world.history_keys) {
            match self
                .entries
                .iter_mut()
                .find(|(entry, _)| entry.eq_ignore_ascii_case(&key))
            {
                Some(entry) => entry.1 = value,
                None => self.entries.push((key, value)),
            }
        }
    }
}

/// The keys and values of a section. Windows compares section and key names without
/// case.
fn profile_section(text: &str, name: &str) -> Vec<(String, String)> {
    let mut in_section = false;
    let mut entries = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            in_section = header.trim().eq_ignore_ascii_case(name);
        } else if in_section && let Some((key, value)) = line.split_once('=') {
            entries.push((key.trim().to_owned(), value.trim().to_owned()));
        }
    }
    entries
}

fn read_list(section: &[(String, String)], name: &str) -> Vec<u16> {
    let mut numbers = Vec::new();
    for index in 0.. {
        let key = format!("{name}{index}");
        let value = section
            .iter()
            .find(|(entry, _)| entry.eq_ignore_ascii_case(&key))
            .map_or("0", |(_, value)| value.as_str());
        if value.starts_with('0') {
            break;
        }
        let mut fields = value
            .split(',')
            .map(|field| field.trim().parse::<i32>().unwrap_or(0));
        let _seed = fields.next();
        let key = fields.next().unwrap_or(0);
        let count = usize::try_from(fields.next().unwrap_or(0)).unwrap_or(0);
        numbers.extend(
            fields
                .take(count)
                .map(|number| u16::try_from(number.wrapping_sub(key) & 0xFFFF).unwrap_or(0)),
        );
    }
    numbers
}

fn write_list(name: &str, numbers: &[u16], seed: i32, key: u16) -> Vec<(String, String)> {
    numbers
        .chunks(NUMBERS_PER_KEY)
        .enumerate()
        .map(|(index, chunk)| {
            let mut value = format!("{seed},{key},{}", chunk.len());
            for &number in chunk {
                write!(value, ",{}", i32::from(number) + i32::from(key))
                    .expect("writing to a String");
            }
            (format!("{name}{index}"), value)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `DESKADV.INI` of the original after the world of its start.
    const START_PROFILE: &str = "[GameData]\r\n\
        Hawaii0=-114236220,86,10,156,97,282,189,450,438,170,247,440,310\r\n\
        Hawaii1=-114236220,86,3,167,119,410\r\n\
        Wyoming0=-114236220,251,4,385,357,387,300\r\n\
        \r\n\
        [OPTIONS]\r\n\
        WorldSize=2\r\n";

    #[test]
    fn the_reader_takes_away_the_key_of_each_list() {
        assert_eq!(
            History::from_profile(START_PROFILE),
            History {
                used_zones: vec![70, 11, 196, 103, 364, 352, 84, 161, 354, 224, 81, 33, 324],
                recent_goals: vec![134, 106, 136, 49],
            }
        );
    }

    #[test]
    fn the_writer_puts_ten_numbers_in_each_key() {
        let history = History::from_profile(START_PROFILE);
        let written: Vec<String> = history
            .profile_keys(-114_236_220, [86, 251])
            .into_iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        let original: Vec<&str> = START_PROFILE.lines().skip(1).take(3).collect();
        assert_eq!(written, original);
    }

    #[test]
    fn the_reader_stops_at_a_missing_key_or_a_value_that_starts_with_0() {
        let text = "[gamedata]\nhawaii0=5,1,2,3,4\nHawaii2=5,1,1,9\nWyoming0=0,1,1,9\n";
        assert_eq!(
            History::from_profile(text),
            History {
                used_zones: vec![2, 3],
                recent_goals: vec![],
            }
        );
    }
}
