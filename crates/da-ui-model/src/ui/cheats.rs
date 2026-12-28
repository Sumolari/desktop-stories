//! The words of the cheats of Yoda Stories, typed on the map.

use da_engine::Cheat;

/// The letters of a cheat word that the player typed until now.
#[derive(Clone, Debug, Default)]
pub(super) struct TypedCheat(String);

impl TypedCheat {
    /// A key that types `text`: whether it continues a word, and the cheat of a complete
    /// word. A key without a letter, for example Shift, changes nothing.
    pub fn key(&mut self, text: &str) -> (bool, Option<Cheat>) {
        let mut characters = text.chars();
        let (Some(letter), None) = (characters.next(), characters.next()) else {
            return (false, None);
        };
        let letter = letter.to_ascii_lowercase().to_string();
        let starts = |typed: &str| Cheat::WORDS.iter().any(|(_, word)| word.starts_with(typed));
        let continued = !self.0.is_empty() && starts(&format!("{}{letter}", self.0));
        if !continued {
            self.0.clear();
        }
        if continued || starts(&letter) {
            self.0.push_str(&letter);
        }
        let cheat = Cheat::WORDS
            .iter()
            .find(|(_, word)| *word == self.0)
            .map(|(cheat, _)| *cheat);
        if cheat.is_some() {
            self.0.clear();
        }
        (continued, cheat)
    }
}

/// The text id of the banner after a cheat.
pub(super) const fn cheat_banner(cheat: Cheat) -> &'static str {
    match cheat {
        Cheat::Invincible(_) => "hud-cheat-invincible",
        Cheat::JediItems => "hud-cheat-items",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(words: &str) -> Vec<Cheat> {
        let mut typed = TypedCheat::default();
        words
            .chars()
            .filter_map(|letter| typed.key(&letter.to_string()).1)
            .collect()
    }

    #[test]
    fn a_word_gives_its_cheat() {
        assert_eq!(typed("goyoda"), [Cheat::Invincible(true)]);
        assert_eq!(typed("GOJEDI"), [Cheat::JediItems]);
        assert_eq!(
            typed("goyodagojedi"),
            [Cheat::Invincible(true), Cheat::JediItems]
        );
        assert_eq!(typed("gogoyoda"), [Cheat::Invincible(true)], "a new start");
        assert_eq!(typed("goyodx"), []);
        assert_eq!(typed("yoda"), []);
    }

    /// The first letter still does its action on the map.
    #[test]
    fn a_word_takes_the_keys_from_its_second_letter_on() {
        let mut typed = TypedCheat::default();
        assert!(!typed.key("g").0);
        assert!(typed.key("o").0);
        assert!(typed.key("j").0);
        assert!(!typed.key("Shift").0);
        assert!(!typed.key("").0);
        assert!(typed.key("e").0);
        assert!(!typed.key("x").0);
        assert!(!typed.key("d").0, "the word stopped");
    }
}
