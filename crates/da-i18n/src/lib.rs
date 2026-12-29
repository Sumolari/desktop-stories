//! The languages of the UI: English and Spanish. The texts are Fluent messages
//! (<https://projectfluent.org>) in `locales/en.ftl` and `locales/es.ftl`, built into the
//! program. Only the texts of the UI and the apps are here: the texts of the original game
//! (dialogues, items, help) come from its files, in their own language.
//!
//! The player chooses a [`LanguageChoice`]: automatic, or a fixed language. Automatic is the
//! language of the game files, or the one of the system when the UI does not have that language.
//! The host gives the languages of the system ([`Language::negotiate`]), and the UI sets the
//! [`current`] language of its thread with [`set_current`]. [`text`] and [`text_with`] give the texts in
//! that language.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

/// A language of the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    English,
    Spanish,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Spanish];

    /// The BCP 47 code: `en` or `es`.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Spanish => "es",
        }
    }

    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| language.code() == code)
    }

    /// The first of `preferred` (BCP 47 tags of the system, most preferred first, as
    /// `es-ES` or `en_US`) that the UI has, by its language part. English when none.
    #[must_use]
    pub fn negotiate<S: AsRef<str>>(preferred: &[S]) -> Self {
        preferred
            .iter()
            .find_map(|tag| {
                let tag = tag.as_ref().replace('_', "-");
                let id: LanguageIdentifier = tag.parse().ok()?;
                Self::from_code(id.language.as_str())
            })
            .unwrap_or(Self::English)
    }

    /// The Fluent source of the texts.
    #[must_use]
    pub const fn source(self) -> &'static str {
        match self {
            Self::English => include_str!("../locales/en.ftl"),
            Self::Spanish => include_str!("../locales/es.ftl"),
        }
    }
}

/// The language that the player chose: automatic, or a fixed one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LanguageChoice {
    #[default]
    Automatic,
    Fixed(Language),
}

impl LanguageChoice {
    pub const ALL: [Self; 3] = [
        Self::Automatic,
        Self::Fixed(Language::English),
        Self::Fixed(Language::Spanish),
    ];

    /// The value in the saved settings: `system`, `en` or `es`.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Automatic => "system",
            Self::Fixed(language) => language.code(),
        }
    }

    /// The choice of a saved value; [`Self::Automatic`] for an unknown one.
    #[must_use]
    pub fn from_code(code: &str) -> Self {
        Language::from_code(code).map_or(Self::Automatic, Self::Fixed)
    }

    /// The language of the choice, with `automatic` the language of the automatic choice.
    #[must_use]
    pub const fn language(self, automatic: Language) -> Language {
        match self {
            Self::Automatic => automatic,
            Self::Fixed(language) => language,
        }
    }
}

thread_local! {
    /// The language of the texts now, for each thread: the UI runs on one thread, and
    /// tests that run at the same time keep their own language.
    static CURRENT: Cell<Language> = const { Cell::new(Language::English) };
    /// The words of the texts now, for each thread, as [`CURRENT`].
    static WORDS: Cell<Words> = const { Cell::new(Words::Usual) };
}

/// The words that depend on the game: *Yoda Stories* has a data holocron in place of a journal.
/// A message has them in its attribute `yoda`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Words {
    #[default]
    Usual,
    Yoda,
}

/// Sets the words of [`text`] on this thread. The texts with values have no other words.
pub fn set_words(words: Words) {
    WORDS.set(words);
}

/// The language of [`text`] and [`text_with`] on this thread.
#[must_use]
pub fn current() -> Language {
    CURRENT.get()
}

pub fn set_current(language: Language) {
    CURRENT.set(language);
}

/// The texts of one language: the bundle, and the messages with no values, formatted once.
struct Texts {
    bundle: FluentBundle<FluentResource>,
    plain: HashMap<String, String>,
    /// The messages with the attribute `yoda`, by id (see [`Words`]).
    yoda: HashMap<String, String>,
}

impl Texts {
    fn new(language: Language) -> Self {
        let resource = FluentResource::try_new(language.source().to_owned())
            .unwrap_or_else(|(resource, _)| resource);
        let id: LanguageIdentifier = language.code().parse().unwrap_or_default();
        let mut bundle = FluentBundle::new_concurrent(vec![id]);
        // No Unicode isolation marks around values: the text renderer does not need them.
        bundle.set_use_isolating(false);
        let ids: Vec<String> = resource
            .entries()
            .filter_map(|entry| match entry {
                fluent_syntax::ast::Entry::Message(message) => Some(message.id.name.to_owned()),
                _ => None,
            })
            .collect();
        let _ = bundle.add_resource(resource);
        let mut plain = HashMap::new();
        let mut yoda = HashMap::new();
        for id in ids {
            let other = bundle
                .get_message(&id)
                .and_then(|message| message.get_attribute("yoda"))
                .map(|attribute| {
                    bundle
                        .format_pattern(attribute.value(), None, &mut Vec::new())
                        .into_owned()
                });
            if let Some(text) = other {
                yoda.insert(id.clone(), text);
            }
            if let Some(text) = format(&bundle, &id, None) {
                plain.insert(id, text);
            }
        }
        Self {
            bundle,
            plain,
            yoda,
        }
    }

    fn text(&self, id: &str) -> Option<&String> {
        let other = match WORDS.get() {
            Words::Usual => None,
            Words::Yoda => self.yoda.get(id),
        };
        other.or_else(|| self.plain.get(id))
    }

    fn of(language: Language) -> &'static Self {
        static TEXTS: [OnceLock<Texts>; 2] = [OnceLock::new(), OnceLock::new()];
        let index = Language::ALL
            .iter()
            .position(|&other| other == language)
            .unwrap_or(0);
        TEXTS[index].get_or_init(|| Self::new(language))
    }
}

/// Loads the texts of each language on a thread, so that the first text of a language does
/// not load them on the thread that asks (1 ms of a frame on the Apple TV HD). A text that
/// is asked for during the load waits for it.
pub fn load_later() {
    let _ = std::thread::Builder::new()
        .name("texts".to_owned())
        .spawn(|| {
            for language in Language::ALL {
                let _ = Texts::of(language);
            }
        });
}

fn format(
    bundle: &FluentBundle<FluentResource>,
    id: &str,
    args: Option<&FluentArgs<'_>>,
) -> Option<String> {
    let pattern = bundle.get_message(id)?.value()?;
    let mut errors = Vec::new();
    Some(
        bundle
            .format_pattern(pattern, args, &mut errors)
            .into_owned(),
    )
}

/// The text `id` with no values, in the [`current`] language; else in English; else `id`.
#[must_use]
pub fn text(id: &'static str) -> &'static str {
    text_in(current(), id)
}

/// The text `id` with no values in `language`; else in English; else `id`.
#[must_use]
pub fn text_in(language: Language, id: &'static str) -> &'static str {
    [language, Language::English]
        .into_iter()
        .find_map(|language| Texts::of(language).text(id))
        .map_or(id, String::as_str)
}

/// A value of [`text_with`].
#[derive(Clone, Debug)]
pub enum Value<'a> {
    Text(&'a str),
    Number(f64),
}

impl<'a> From<&'a str> for Value<'a> {
    fn from(text: &'a str) -> Self {
        Self::Text(text)
    }
}

impl From<u32> for Value<'_> {
    fn from(number: u32) -> Self {
        Self::Number(f64::from(number))
    }
}

impl From<usize> for Value<'_> {
    #[expect(
        clippy::cast_precision_loss,
        reason = "the counts and numbers of the UI are small"
    )]
    fn from(number: usize) -> Self {
        Self::Number(number as f64)
    }
}

/// The text `id` with the named `values` (for `{ $name }` in the message), in the
/// [`current`] language; else in English; else `id`.
#[must_use]
pub fn text_with(id: &str, values: &[(&str, Value<'_>)]) -> String {
    text_in_with(current(), id, values)
}

/// The text `id` with the named `values` (for `{ $name }` in the message), in `language`;
/// else in English; else `id`.
#[must_use]
pub fn text_in_with(language: Language, id: &str, values: &[(&str, Value<'_>)]) -> String {
    let mut args = FluentArgs::new();
    for (name, value) in values {
        let value = match value {
            Value::Text(text) => FluentValue::from(*text),
            Value::Number(number) => FluentValue::from(*number),
        };
        args.set(*name, value);
    }
    [language, Language::English]
        .into_iter()
        .find_map(|language| format(&Texts::of(language).bundle, id, Some(&args)))
        .unwrap_or_else(|| id.to_owned())
}

#[cfg(test)]
mod tests;
