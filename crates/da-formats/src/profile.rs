//! A Windows profile file (`.INI`), read and written as the profile functions of Windows
//! 3.1 do it, for example `DESKADV.INI` of the original game.
//!
//! What the original game showed in QEMU (2026-12-07):
//! - A key that is in the file keeps its place when it gets a new value.
//! - A new key goes after the last key of its section.
//! - A new section goes at the end of the file, after an empty line.
//! - Lines and sections that the program does not know stay (for example the
//!   `[Recent File List]` section of MFC).
//! - A number with a minus sign reads as a negative number (`MIDILoad=-1`).
//!
//! Windows compares section and key names without case.

/// The lines of a profile file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    lines: Vec<String>,
}

impl Profile {
    /// The profile in `text`. Lines can end with CR LF or with LF.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        Self {
            lines: text
                .lines()
                .map(|line| line.strip_suffix('\r').unwrap_or(line).to_owned())
                .collect(),
        }
    }

    /// The text of the file, with CR LF at the end of each line.
    #[must_use]
    pub fn text(&self) -> String {
        self.lines.iter().fold(String::new(), |mut text, line| {
            text.push_str(line);
            text.push_str("\r\n");
            text
        })
    }

    /// The value of `key` in `section`, as `GetPrivateProfileString` gives it.
    #[must_use]
    pub fn string(&self, section: &str, key: &str) -> Option<&str> {
        let range = self.section(section)?;
        self.lines[range]
            .iter()
            .find_map(|line| key_value(line).filter(|(name, _)| name.eq_ignore_ascii_case(key)))
            .map(|(_, value)| value)
    }

    /// The number of `key` in `section`, as `GetPrivateProfileInt` gives it: `default` when
    /// the key is not there, else the decimal number at the start of the value, with an
    /// optional minus sign. A value that does not start with a number gives 0 (not checked
    /// in Windows 3.1).
    #[must_use]
    pub fn int(&self, section: &str, key: &str, default: i32) -> i32 {
        self.string(section, key).map_or(default, leading_number)
    }

    /// Sets `key` in `section` to `value`, as `WritePrivateProfileString` does.
    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let Some(range) = self.section(section) else {
            if self
                .lines
                .last()
                .is_some_and(|line| !line.trim().is_empty())
            {
                self.lines.push(String::new());
            }
            self.lines.push(format!("[{section}]"));
            self.lines.push(format!("{key}={value}"));
            return;
        };
        let existing = range.clone().find(|&index| {
            key_value(&self.lines[index]).is_some_and(|(name, _)| name.eq_ignore_ascii_case(key))
        });
        if let Some(index) = existing {
            let name = key_value(&self.lines[index]).map_or(key, |(name, _)| name);
            self.lines[index] = format!("{name}={value}");
            return;
        }
        let after_last_line = range
            .clone()
            .rev()
            .find(|&index| !self.lines[index].trim().is_empty())
            .map_or(range.start, |index| index + 1);
        self.lines.insert(after_last_line, format!("{key}={value}"));
    }

    /// Sets `key` in `section` to the decimal text of `value`, as MFC `WriteProfileInt`
    /// does.
    pub fn set_int(&mut self, section: &str, key: &str, value: i32) {
        self.set(section, key, &value.to_string());
    }

    /// Removes `key` from `section`, as `WritePrivateProfileString` does with no value.
    /// The section stays, also when it has no keys after this.
    pub fn remove(&mut self, section: &str, key: &str) {
        let Some(range) = self.section(section) else {
            return;
        };
        let existing = range.clone().find(|&index| {
            key_value(&self.lines[index]).is_some_and(|(name, _)| name.eq_ignore_ascii_case(key))
        });
        if let Some(index) = existing {
            self.lines.remove(index);
        }
    }

    /// The lines after the header of `name`, up to the next header.
    fn section(&self, name: &str) -> Option<std::ops::Range<usize>> {
        let header = self.lines.iter().position(|line| {
            section_name(line).is_some_and(|found| found.eq_ignore_ascii_case(name))
        })?;
        let start = header + 1;
        let end = self.lines[start..]
            .iter()
            .position(|line| section_name(line).is_some())
            .map_or(self.lines.len(), |offset| start + offset);
        Some(start..end)
    }
}

fn section_name(line: &str) -> Option<&str> {
    let line = line.trim();
    line.strip_prefix('[')?
        .split_once(']')
        .map(|(name, _)| name.trim())
}

fn key_value(line: &str) -> Option<(&str, &str)> {
    if section_name(line).is_some() {
        return None;
    }
    line.split_once('=')
        .map(|(key, value)| (key.trim(), value.trim()))
}

fn leading_number(value: &str) -> i32 {
    let value = value.trim_start();
    let (negative, digits) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    let magnitude = digits
        .bytes()
        .take_while(u8::is_ascii_digit)
        .fold(0_i32, |number, digit| {
            number
                .wrapping_mul(10)
                .wrapping_add(i32::from(digit - b'0'))
        });
    if negative {
        magnitude.wrapping_neg()
    } else {
        magnitude
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file that the original wrote in QEMU, from a file with only `[OPTIONS]`,
    /// `PlayMusic=1` and `MIDILoad=-1`.
    const WRITTEN: &str = "[OPTIONS]\r\n\
        PlayMusic=0\r\n\
        MIDILoad=-1\r\n\
        PlaySound=0\r\n\
        Difficulty=50\r\n\
        GameSpeed=140\r\n\
        WorldSize=2\r\n\
        Count=0\r\n\
        \r\n\
        [GameData]\r\n\
        Hawaii0=1229314317,32,10,211,212,345,397,382,244,173,381,39,125\r\n";

    #[test]
    fn new_keys_go_after_the_last_key_and_new_sections_at_the_end() {
        let mut profile = Profile::parse("[OPTIONS]\r\nPlayMusic=1\r\nMIDILoad=-1\r\n");
        profile.set_int("OPTIONS", "PlayMusic", 0);
        for (key, value) in [
            ("PlaySound", 0),
            ("Difficulty", 50),
            ("GameSpeed", 140),
            ("WorldSize", 2),
            ("Count", 0),
        ] {
            profile.set_int("OPTIONS", key, value);
        }
        profile.set(
            "GameData",
            "Hawaii0",
            "1229314317,32,10,211,212,345,397,382,244,173,381,39,125",
        );
        assert_eq!(profile.text(), WRITTEN);
    }

    #[test]
    fn a_new_key_goes_before_the_empty_line_of_its_section() {
        let mut profile = Profile::parse(WRITTEN);
        profile.set("options", "midiload", "1");
        profile.set("OPTIONS", "Extra", "7");
        let text = profile.text();
        assert!(text.contains("MIDILoad=1\r\n"), "{text}");
        assert!(
            text.contains("Count=0\r\nExtra=7\r\n\r\n[GameData]"),
            "{text}"
        );
    }

    #[test]
    fn a_removed_key_goes_away_and_the_section_stays() {
        let mut profile = Profile::parse(WRITTEN);
        profile.remove("options", "gamespeed");
        profile.remove("OPTIONS", "Missing");
        profile.remove("Missing", "Count");
        assert_eq!(profile.string("OPTIONS", "GameSpeed"), None);
        assert_eq!(profile.text(), WRITTEN.replace("GameSpeed=140\r\n", ""));
    }

    #[test]
    fn numbers_read_as_get_private_profile_int() {
        let profile = Profile::parse("[A]\nminus=-1\nspaces=  140 ms\nword=on\nempty=\n");
        assert_eq!(profile.int("a", "MINUS", 5), -1);
        assert_eq!(profile.int("A", "spaces", 5), 140);
        assert_eq!(profile.int("A", "word", 5), 0);
        assert_eq!(profile.int("A", "empty", 5), 0);
        assert_eq!(profile.int("A", "missing", 5), 5);
        assert_eq!(profile.int("B", "minus", 5), 5);
    }

    #[test]
    fn unknown_lines_and_sections_stay() {
        let text = "; note\r\n[Recent File List]\r\nFile1=C:\\INDYDESK\\DESKTOP.DAW\r\n";
        let mut profile = Profile::parse(text);
        profile.set_int("OPTIONS", "Count", 1);
        assert_eq!(
            profile.text(),
            format!("{text}\r\n[OPTIONS]\r\nCount=1\r\n")
        );
    }
}
