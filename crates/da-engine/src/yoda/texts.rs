//! The marks in the script texts that stand for the name of an item (0x4243E0).

use da_formats::GameData;
use da_formats::language::TextLanguage;
use da_formats::yoda::NameForm;

use crate::generator::Cell;

/// The marks of the item that the world cell needs and of the item that it gives. The program
/// looks for the bytes 0xA2 and 0xA5; the second character is what they are in Shift-JIS.
const NEEDED_ITEM: [char; 2] = ['¢', '｢'];
const GIVEN_ITEM: [char; 2] = ['¥', '･'];

/// How the program of a language changes the word before a name. The texts have the word for a
/// masculine name.
struct Rule {
    ending: &'static str,
    /// The number of letters at the end of the word that `with` replaces.
    replaced: usize,
    with: &'static str,
    /// Replaces the space after the word.
    space: Option<&'static str>,
}

const fn letters(ending: &'static str, replaced: usize, with: &'static str) -> Rule {
    Rule {
        ending,
        replaced,
        with,
        space: None,
    }
}

const fn longer(ending: &'static str, with: &'static str) -> Rule {
    Rule {
        ending,
        replaced: 0,
        with: "",
        space: Some(with),
    }
}

/// "un" becomes "una", "el" becomes "la", and "este" becomes "esta".
const SPANISH_FEMININE: &[Rule] = &[
    longer("n", "a "),
    letters("l", 2, "la"),
    letters("te", 1, "a"),
    letters("se", 1, "a"),
];

/// "meu" becomes "minha", "um" becomes "uma", and "o" becomes "a".
const PORTUGUESE_FEMININE: &[Rule] = &[
    Rule {
        ending: "u",
        replaced: 2,
        with: "in",
        space: Some("ha "),
    },
    longer("m", "a "),
    letters("o", 1, "a"),
    letters("te", 1, "a"),
    letters("le", 1, "a"),
];

/// "der" becomes "die", and "ein" becomes "eine".
const GERMAN_FEMININE: &[Rule] = &[letters("r", 2, "ie"), longer("n", "e ")];
/// "der" becomes "das".
const GERMAN_NEUTER: &[Rule] = &[letters("r", 2, "as")];

/// "le" becomes "la", "ce" becomes "cette", "un" becomes "une", and "mon" becomes "ma" with
/// two spaces.
const FRENCH_FEMININE: &[Rule] = &[
    letters("le", 1, "a"),
    longer("ce", "tte "),
    longer("Ce", "tte "),
    longer("un", "e "),
    letters("on", 2, "a "),
];
/// Before a vowel, "le" becomes "l'" and "ce" becomes "cet", also for a feminine name.
const FRENCH_FEMININE_VOWEL: &[Rule] = &[
    letters("le", 1, "'"),
    longer("ce", "t "),
    longer("Ce", "t "),
    longer("un", "e "),
];
const FRENCH_VOWEL: &[Rule] = &[
    letters("le", 1, "'"),
    longer("ce", "t "),
    longer("Ce", "t "),
];

fn rules(language: TextLanguage, form: Option<NameForm>, name: &str) -> &'static [Rule] {
    // The program does not know the vowels with an accent.
    let vowel = name.starts_with(|first: char| "aeiouy".contains(first.to_ascii_lowercase()));
    match (language, form) {
        (TextLanguage::Spanish, Some(NameForm::Feminine)) => SPANISH_FEMININE,
        (TextLanguage::Portuguese, Some(NameForm::Feminine)) => PORTUGUESE_FEMININE,
        (TextLanguage::German, Some(NameForm::Feminine)) => GERMAN_FEMININE,
        (TextLanguage::German, Some(NameForm::NeuterOrPlural)) => GERMAN_NEUTER,
        (TextLanguage::French, Some(NameForm::Feminine)) if vowel => FRENCH_FEMININE_VOWEL,
        (TextLanguage::French, Some(NameForm::Feminine)) => FRENCH_FEMININE,
        (TextLanguage::French, None) if vowel => FRENCH_VOWEL,
        _ => &[],
    }
}

/// `text` with the item names of `cell` in place of the first mark of each sort.
pub(crate) fn with_names(game: &GameData, cell: Option<&Cell>, text: &str) -> String {
    let needed = cell.and_then(|cell| cell.needed_item);
    let given = cell.and_then(|cell| cell.given_item);
    let text = with_name(game, text, NEEDED_ITEM, needed);
    with_name(game, &text, GIVEN_ITEM, given)
}

fn with_name(game: &GameData, text: &str, marks: [char; 2], item: Option<u16>) -> String {
    let Some((mark, item)) = text.find(marks).zip(item) else {
        return text.into();
    };
    let name = game.tile_names.get(&item).map_or("", String::as_str);
    let after: String = text[mark..].chars().skip(1).collect();
    let mut before = text[..mark].to_owned();
    if let Some(language) = game.language {
        let form = game.name_forms.get(&item).copied();
        fit_word(&mut before, rules(language, form, name));
    }
    format!("{before}{name}{after}")
}

/// Changes the word at the end of `before`, which has one more character after the word.
fn fit_word(before: &mut String, rules: &[Rule]) {
    let Some(space) = before.pop() else {
        return;
    };
    let rule = rules.iter().find(|rule| before.ends_with(rule.ending));
    if let Some(rule) = rule {
        for _ in 0..rule.replaced {
            before.pop();
        }
        before.push_str(rule.with);
    }
    match rule.and_then(|rule| rule.space) {
        Some(text) => before.push_str(text),
        None => before.push(space),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::game;

    fn cell() -> Cell {
        Cell {
            needed_item: Some(1),
            given_item: Some(2),
            ..Cell::default()
        }
    }

    fn game_with(language: TextLanguage, names: [(&str, Option<NameForm>); 2]) -> GameData {
        let mut game = game();
        game.language = Some(language);
        for (item, (name, form)) in (1..).zip(names) {
            game.tile_names.insert(item, name.into());
            if let Some(form) = form {
                game.name_forms.insert(item, form);
            }
        }
        game
    }

    #[test]
    fn the_name_of_the_item_replaces_its_mark() {
        let game = game_with(
            TextLanguage::Spanish,
            [("Llave", Some(NameForm::Feminine)), ("Mapa", None)],
        );
        let text = |text: &str| with_names(&game, Some(&cell()), text);
        assert_eq!(text("Un ¢ por el ¥."), "Una Llave por el Mapa.");
        assert_eq!(text("Dame el ¢ y ¢"), "Dame la Llave y ¢");
        assert_eq!(text("Con este ¢"), "Con esta Llave");
        assert_eq!(text("¢"), "Llave");
        assert_eq!(with_names(&game, None, "¢"), "¢");
    }

    #[test]
    fn each_language_changes_the_word_before_the_name() {
        let feminine = Some(NameForm::Feminine);
        let neuter = Some(NameForm::NeuterOrPlural);
        let check = |language, names, cases: &[(&str, &str)]| {
            let game = game_with(language, names);
            for (text, shown) in cases {
                assert_eq!(with_names(&game, Some(&cell()), text), *shown);
            }
        };
        check(
            TextLanguage::Portuguese,
            [("Sonda", feminine), ("Mapa", None)],
            &[
                ("Um ¢, um ¥", "Uma Sonda, um Mapa"),
                ("O meu ¢", "O minha Sonda"),
                ("o ¢", "a Sonda"),
                ("Este ¢", "Esta Sonda"),
            ],
        );
        check(
            TextLanguage::German,
            [("Karte", feminine), ("Fernglas", neuter)],
            &[
                ("Der ¢, der ¥", "Die Karte, das Fernglas"),
                ("Ein ¢, ein ¥", "Eine Karte, ein Fernglas"),
            ],
        );
        check(
            TextLanguage::French,
            [("Sonde", feminine), ("Insigne", None)],
            &[
                ("Avec le ¢, le ¥", "Avec la Sonde, l' Insigne"),
                ("Ce ¢, ce ¥", "Cette Sonde, cet Insigne"),
                ("Un ¢, un ¥", "Un Sonde, un Insigne"),
                ("d'un ¢", "d'une Sonde"),
                ("mon ¢, mon ¥", "ma  Sonde, mon Insigne"),
            ],
        );
        check(
            TextLanguage::French,
            [("Unité", feminine), ("Crédits", neuter)],
            &[
                ("le ¢, le ¥", "l' Unité, le Crédits"),
                ("ce ¢", "cet Unité"),
            ],
        );
    }
}
