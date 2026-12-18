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
