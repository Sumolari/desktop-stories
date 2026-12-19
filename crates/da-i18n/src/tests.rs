use std::collections::BTreeSet;

use fluent_bundle::FluentResource;
use fluent_syntax::ast::Entry;

use super::*;

/// The message ids of a language, and the errors of its Fluent source.
fn ids(language: Language) -> BTreeSet<String> {
    let resource = FluentResource::try_new(language.source().to_owned())
        .unwrap_or_else(|(_, errors)| panic!("{language:?}: {errors:?}"));
    resource
        .entries()
        .filter_map(|entry| match entry {
            Entry::Message(message) => Some(message.id.name.to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn both_languages_have_the_same_messages_and_no_errors() {
    assert_eq!(ids(Language::English), ids(Language::Spanish));
    assert!(!ids(Language::English).is_empty());
}

#[test]
fn the_system_languages_choose_the_first_language_of_the_ui() {
    assert_eq!(Language::negotiate(&["es-ES", "en-US"]), Language::Spanish);
    assert_eq!(Language::negotiate(&["fr-FR", "es_MX"]), Language::Spanish);
    assert_eq!(Language::negotiate(&["en-GB", "es"]), Language::English);
    assert_eq!(Language::negotiate(&["ca-ES", "fr"]), Language::English);
    assert_eq!(Language::negotiate::<&str>(&[]), Language::English);
}

#[test]
fn a_choice_keeps_its_saved_value() {
    for choice in LanguageChoice::ALL {
        assert_eq!(LanguageChoice::from_code(choice.code()), choice);
    }
    assert_eq!(LanguageChoice::from_code("de"), LanguageChoice::System);
    assert_eq!(
        LanguageChoice::System.language(Language::Spanish),
        Language::Spanish
    );
    assert_eq!(
        LanguageChoice::Fixed(Language::English).language(Language::Spanish),
        Language::English
    );
}

#[test]
fn texts_come_in_the_language_with_their_values() {
    assert_eq!(text_in(Language::Spanish, "language-name-en"), "English");
    assert_eq!(text_in(Language::English, "no-such-text"), "no-such-text");
    set_current(Language::Spanish);
    assert_eq!(current(), Language::Spanish);
    assert_eq!(
        text_with("language-system", &[("language", "Español".into())]),
        "Sistema (Español)"
    );
    set_current(Language::English);
    assert_eq!(
        text_with("language-system", &[("language", "English".into())]),
        "System (English)"
    );
}

/// The first parts of the text ids. A string literal of the code with one of them is a text
/// id.
const ID_PREFIXES: [&str; 18] = [
    "about-",
    "action-",
    "apple-",
    "common-",
    "dialog-",
    "help-",
    "hud-",
    "journal-",
    "key-",
    "language-",
    "map-",
    "mouse-",
    "options-",
    "pad-",
    "prompt-",
    "remote-",
    "seed-",
    "world-size-",
];

/// String literals that look like text ids but are not: the names of actions in the saved
/// settings.
const NOT_TEXT_IDS: [&str; 4] = [
    "journal-next-page",
    "journal-next-section",
    "journal-previous-page",
    "journal-previous-section",
];

/// The string literals of the Rust and Swift files under `dir` that are text ids. The
/// generator of the Apple catalog (`bin/apple-strings.rs`) is not UI code: its tests use
/// made-up ids.
fn used_ids(dir: &std::path::Path, ids: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).expect("a source folder") {
        let path = entry.expect("a folder entry").path();
        if path.is_dir() {
            used_ids(&path, ids);
        } else if !path.ends_with("bin/apple-strings.rs")
            && path
                .extension()
                .is_some_and(|extension| extension == "rs" || extension == "swift")
        {
            let source = std::fs::read_to_string(&path).expect("a source file");
            ids.extend(
                source
                    .split('"')
                    .skip(1)
                    .step_by(2)
                    .filter(|literal| {
                        ID_PREFIXES.iter().any(|prefix| literal.starts_with(prefix))
                            && !literal.ends_with('-')
                            && !NOT_TEXT_IDS.contains(literal)
                            && literal
                                .chars()
                                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                    })
                    .map(str::to_owned),
            );
        }
    }
}

#[test]
fn the_code_uses_each_text_and_each_text_is_in_the_files() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut used = BTreeSet::new();
    for name in ["da-i18n", "da-ui-model", "da-frontend", "da-ffi", "da-web"] {
        used_ids(&crates.join(name).join("src"), &mut used);
    }
    for name in ["Common", "iOS", "macOS"] {
        used_ids(&crates.join("../apple").join(name), &mut used);
    }
    let known = ids(Language::English);
    let missing: Vec<_> = used.difference(&known).collect();
    assert!(missing.is_empty(), "not in en.ftl: {missing:?}");
    let unused: Vec<_> = known.difference(&used).collect();
    assert!(unused.is_empty(), "not in the code: {unused:?}");
}
