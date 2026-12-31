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

/// The ids of the messages with an attribute of `language`, each with the name of the attribute.
fn attributes(language: Language) -> BTreeSet<(String, String)> {
    let resource = FluentResource::try_new(language.source().to_owned())
        .unwrap_or_else(|(_, errors)| panic!("{language:?}: {errors:?}"));
    resource
        .entries()
        .filter_map(|entry| match entry {
            Entry::Message(message) => Some(message),
            _ => None,
        })
        .flat_map(|message| {
            let id = message.id.name.to_owned();
            let names = message.attributes.iter();
            names.map(move |attribute| (id.clone(), attribute.id.name.to_owned()))
        })
        .collect()
}

#[test]
fn yoda_stories_has_its_own_words_in_both_languages() {
    let words = attributes(Language::English);
    assert_eq!(words, attributes(Language::Spanish));
    assert!(words.iter().all(|(_, name)| name == "yoda"));
    assert_eq!(text("journal-title"), "Journal");
    set_words(Words::Yoda);
    assert_eq!(text("journal-title"), "Data holocron");
    assert_eq!(text("journal-people"), "People");
    assert_eq!(text("journal-map"), "Locator");
    assert_eq!(
        text_with("journal-talk-map", &[("who", "Ben".into())]),
        "Locator: where you talked to Ben"
    );
    set_words(Words::Usual);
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
    assert_eq!(LanguageChoice::from_code("de"), LanguageChoice::Automatic);
    assert_eq!(
        LanguageChoice::Automatic.language(Language::Spanish),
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
        text_with("language-automatic", &[("language", "Español".into())]),
        "Automático (Español)"
    );
    set_current(Language::English);
    assert_eq!(
        text_with("language-automatic", &[("language", "English".into())]),
        "Automatic (English)"
    );
}

/// The first parts of the text ids. A string literal of the code with one of them is a text
/// id.
const ID_PREFIXES: [&str; 23] = [
    "about-",
    "action-",
    "app-icon-",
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
    "purpose-",
    "remote-",
    "saves-",
    "seed-",
    "share-",
    "web-",
    "world-size-",
];

/// String literals that look like text ids but are not: the icon link of the web page and
/// the names of actions in the saved settings.
const NOT_TEXT_IDS: [&str; 5] = [
    "apple-touch-icon",
    "journal-next-page",
    "journal-next-section",
    "journal-previous-page",
    "journal-previous-section",
];

/// The string literals of the source file `path`, or of the source files under the folder
/// `path`, that are text ids. The generator of the Apple catalog (`bin/apple-strings.rs`) is
/// not UI code: its tests use made-up ids.
fn used_ids(path: &std::path::Path, ids: &mut BTreeSet<String>) {
    if path.is_dir() {
        for entry in std::fs::read_dir(path).expect("a source folder") {
            used_ids(&entry.expect("a folder entry").path(), ids);
        }
    } else if !path.ends_with("bin/apple-strings.rs")
        && path.extension().is_some_and(|extension| {
            ["rs", "swift", "js", "html"].contains(&extension.to_string_lossy().as_ref())
        })
    {
        let source = std::fs::read_to_string(path).expect("a source file");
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

#[test]
fn the_code_uses_each_text_and_each_text_is_in_the_files() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut used = BTreeSet::new();
    for name in ["da-i18n", "da-ui-model", "da-frontend", "da-ffi", "da-web"] {
        used_ids(&crates.join(name).join("src"), &mut used);
    }
    for name in ["Common", "UIKitCommon", "tvOS", "iOS", "macOS"] {
        used_ids(&crates.join("../apple").join(name), &mut used);
    }
    for name in ["app", "main.js", "index.html"] {
        used_ids(&crates.join("../web").join(name), &mut used);
    }
    let known = ids(Language::English);
    let missing: Vec<_> = used.difference(&known).collect();
    assert!(missing.is_empty(), "not in en.ftl: {missing:?}");
    let unused: Vec<_> = known.difference(&used).collect();
    assert!(unused.is_empty(), "not in the code: {unused:?}");
}
