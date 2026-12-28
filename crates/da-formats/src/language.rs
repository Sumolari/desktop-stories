//! The language of the game files. The two games came out in some languages; the program
//! file tells which: by its texts, and in a 32-bit program also by the language number of its
//! resources.

use std::collections::BTreeMap;

/// A language of the game files. The UI does not have all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextLanguage {
    English,
    Spanish,
    French,
    German,
    Italian,
    Dutch,
    Portuguese,
    Japanese,
}

/// Frequent words that the other languages of the list do not have, or have less often.
const WORDS: [(TextLanguage, &[&str]); 7] = [
    (
        TextLanguage::English,
        &["the", "this", "you", "your", "to", "is", "and", "with"],
    ),
    (
        TextLanguage::Spanish,
        &["el", "los", "las", "una", "un", "y", "con", "está", "del"],
    ),
    (
        TextLanguage::French,
        &["le", "les", "vous", "une", "un", "et", "est", "des", "du"],
    ),
    (
        TextLanguage::German,
        &["der", "die", "das", "und", "ist", "nicht", "sie", "ein"],
    ),
    (
        TextLanguage::Italian,
        &["il", "gli", "che", "non", "di", "è", "della", "un"],
    ),
    (
        TextLanguage::Dutch,
        &["het", "een", "niet", "van", "is", "dit", "je", "deze"],
    ),
    (
        TextLanguage::Portuguese,
        &["o", "os", "uma", "um", "não", "você", "com", "seu", "do"],
    ),
];

/// The strings that the game shows; the strings after them are of the library, which can
/// stay in English.
const GAME_STRINGS: std::ops::RangeInclusive<u16> = 0xE000..=0xE0FF;

impl TextLanguage {
    pub const ALL: [Self; 8] = [
        Self::English,
        Self::Spanish,
        Self::French,
        Self::German,
        Self::Italian,
        Self::Dutch,
        Self::Portuguese,
        Self::Japanese,
    ];

    /// The BCP 47 code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Spanish => "es",
            Self::French => "fr",
            Self::German => "de",
            Self::Italian => "it",
            Self::Dutch => "nl",
            Self::Portuguese => "pt",
            Self::Japanese => "ja",
        }
    }

    /// The language of a Windows language number (`LANGID`), by its low 10 bits.
    #[must_use]
    pub const fn from_windows_id(id: u16) -> Option<Self> {
        Some(match id & 0x3FF {
            0x07 => Self::German,
            0x09 => Self::English,
            0x0A => Self::Spanish,
            0x0C => Self::French,
            0x10 => Self::Italian,
            0x11 => Self::Japanese,
            0x13 => Self::Dutch,
            0x16 => Self::Portuguese,
            _ => return None,
        })
    }

    /// The language of the game texts in the string table of a program: the one with the most
    /// words in them. `None` when no language has more words than the others.
    #[must_use]
    pub fn of_strings(strings: &BTreeMap<u16, String>) -> Option<Self> {
        let texts = || strings.range(GAME_STRINGS).map(|(_, text)| text.as_str());
        let is_kana = |c: char| ('\u{3040}'..='\u{30FF}').contains(&c);
        if texts().any(|text| text.contains(is_kana)) {
            return Some(Self::Japanese);
        }
        let mut counts = WORDS.map(|(language, _)| (0_usize, language));
        for word in texts().flat_map(|text| text.split(|c: char| !c.is_alphabetic())) {
            let word = word.to_lowercase();
            for ((count, _), (_, words)) in counts.iter_mut().zip(WORDS) {
                *count += usize::from(words.contains(&word.as_str()));
            }
        }
        counts.sort_by_key(|&(count, _)| std::cmp::Reverse(count));
        (counts[0].0 > counts[1].0).then_some(counts[0].1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn language_of(text: &str) -> Option<TextLanguage> {
        TextLanguage::of_strings(&BTreeMap::from([(0xE001, text.to_owned())]))
    }

    #[test]
    fn the_words_of_the_texts_tell_the_language() {
        use TextLanguage as L;
        for (text, language) in [
            ("Do you want to leave the current game?", L::English),
            (
                "¿Quieres dejar la partida y cargar una nueva con el menú?",
                L::Spanish,
            ),
            (
                "Voulez-vous quitter le jeu et perdre les données ?",
                L::French,
            ),
            (
                "Die Datei ist nicht vorhanden und das Spiel endet.",
                L::German,
            ),
            ("Il gioco non trova gli archivi che servono.", L::Italian),
            (
                "Het spel kan een bestand van deze schijf niet lezen.",
                L::Dutch,
            ),
            (
                "Você não pode abrir o arquivo com um disco cheio.",
                L::Portuguese,
            ),
            ("ゲームをおわりますか", L::Japanese),
        ] {
            assert_eq!(language_of(text), Some(language), "{text}");
        }
        assert_eq!(language_of("OK"), None);
    }

    #[test]
    fn the_texts_of_the_library_do_not_count() {
        let strings = BTreeMap::from([
            (0xE001, "¿Salir del juego con el menú?".to_owned()),
            (
                0xF001,
                "The file is open. Close the file and try with the menu.".to_owned(),
            ),
        ]);
        assert_eq!(
            TextLanguage::of_strings(&strings),
            Some(TextLanguage::Spanish)
        );
    }

    #[test]
    fn windows_numbers_give_the_language_of_all_regions() {
        assert_eq!(
            TextLanguage::from_windows_id(0x040A),
            Some(TextLanguage::Spanish)
        );
        assert_eq!(
            TextLanguage::from_windows_id(0x0416),
            Some(TextLanguage::Portuguese)
        );
        assert_eq!(TextLanguage::from_windows_id(0), None);
    }
}
