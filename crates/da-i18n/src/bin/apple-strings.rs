//! Writes the String Catalog of the Apple apps from the `apple-` messages of the Fluent
//! files: `apple-strings <Localizable.xcstrings>`. `da-apple core` runs it. The keys are the
//! message ids, and the variables become `%1$@`, `%2$@`… in their order in the English text
//! (`apple/Common/Texts.swift` gives them as strings).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use da_i18n::Language;
use fluent_syntax::ast::{Entry, Expression, InlineExpression, PatternElement};

/// The first part of the ids of the messages for the Apple apps.
const PREFIX: &str = "apple-";

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (Some(output), None) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: apple-strings <Localizable.xcstrings>");
        std::process::exit(2);
    };
    let result = catalog().and_then(|catalog| {
        std::fs::write(&output, catalog).map_err(|error| format!("cannot write {output}: {error}"))
    });
    if let Err(error) = result {
        eprintln!("apple-strings: {error}");
        std::process::exit(1);
    }
}

/// A part of a message: text, or a variable with its name.
#[derive(Debug, PartialEq)]
enum Part {
    Text(String),
    Variable(String),
}

/// The messages of `source` whose ids start with [`PREFIX`], by id.
fn messages(source: &str) -> Result<BTreeMap<String, Vec<Part>>, String> {
    let resource = fluent_syntax::parser::parse(source)
        .map_err(|(_, errors)| format!("the Fluent file has errors: {errors:?}"))?;
    let mut messages = BTreeMap::new();
    for entry in resource.body {
        let Entry::Message(message) = entry else {
            continue;
        };
        let id = message.id.name;
        if !id.starts_with(PREFIX) {
            continue;
        }
        let pattern = message.value.ok_or_else(|| format!("{id} has no text"))?;
        let mut parts = Vec::new();
        for element in pattern.elements {
            parts.push(match element {
                PatternElement::TextElement { value }
                | PatternElement::Placeable {
                    expression: Expression::Inline(InlineExpression::StringLiteral { value }),
                } => Part::Text(value.to_owned()),
                PatternElement::Placeable {
                    expression: Expression::Inline(InlineExpression::VariableReference { id }),
                } => Part::Variable(id.name.to_owned()),
                PatternElement::Placeable { .. } => {
                    return Err(format!("{id}: an Apple text has only text and variables"));
                }
            });
        }
        messages.insert(id.to_owned(), parts);
    }
    Ok(messages)
}

/// The names of the variables of `parts`, in their first order.
fn variables(parts: &[Part]) -> Vec<&str> {
    let mut names: Vec<&str> = Vec::new();
    for part in parts {
        if let Part::Variable(name) = part
            && !names.contains(&name.as_str())
        {
            names.push(name);
        }
    }
    names
}

/// The text of the catalog for `parts`: `%n$@` for the variable `order[n - 1]`. With
/// variables, `%` is `%%` (`String(format:)` reads the text); without, it stays.
fn format(id: &str, parts: &[Part], order: &[&str]) -> Result<String, String> {
    let mut text = String::new();
    for part in parts {
        match part {
            Part::Text(words) if order.is_empty() => text.push_str(words),
            Part::Text(words) => text.push_str(&words.replace('%', "%%")),
            Part::Variable(name) => {
                let index = order
                    .iter()
                    .position(|known| known == name)
                    .ok_or_else(|| format!("{id}: ${name} is not in the English text"))?;
                write!(text, "%{}$@", index + 1).expect("a write to a String");
            }
        }
    }
    Ok(text)
}

/// The text of `words` as a JSON string.
fn json(words: &str) -> String {
    let mut text = String::from('"');
    for c in words.chars() {
        match c {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\t' => text.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                write!(text, "\\u{:04x}", u32::from(c)).expect("a write to a String");
            }
            c => text.push(c),
        }
    }
    text.push('"');
    text
}

/// The String Catalog (JSON, in the layout of Xcode) of the `apple-` messages of all the
/// languages.
fn catalog() -> Result<String, String> {
    let all = Language::ALL
        .into_iter()
        .map(|language| {
            messages(language.source())
                .map(|messages| (language, messages))
                .map_err(|error| format!("{}.ftl: {error}", language.code()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let english = &all
        .iter()
        .find(|(language, _)| *language == Language::English)
        .expect("English is a language")
        .1;
    for (language, messages) in &all {
        if let Some(id) = messages.keys().find(|id| !english.contains_key(*id)) {
            return Err(format!("{id} of {}.ftl is not in en.ftl", language.code()));
        }
    }
    let mut strings = Vec::new();
    for (id, parts) in english {
        let order = variables(parts);
        let mut localizations = Vec::new();
        for (language, messages) in &all {
            let parts = messages
                .get(id)
                .ok_or_else(|| format!("{id} is not in {}.ftl", language.code()))?;
            localizations.push(format!(
                "        {} : {{\n          \"stringUnit\" : {{\n            \"state\" : \"translated\",\n            \"value\" : {}\n          }}\n        }}",
                json(language.code()),
                json(&format(id, parts, &order)?)
            ));
        }
        strings.push(format!(
            "    {} : {{\n      \"extractionState\" : \"manual\",\n      \"localizations\" : {{\n{}\n      }}\n    }}",
            json(id),
            localizations.join(",\n")
        ));
    }
    Ok(format!(
        "{{\n  \"sourceLanguage\" : \"en\",\n  \"strings\" : {{\n{}\n  }},\n  \"version\" : \"1.0\"\n}}\n",
        strings.join(",\n")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_get_numbers_in_their_english_order() {
        let english = messages("apple-x = { $a } and { $b }, { $a }%\n").expect("a message");
        let spanish = messages("apple-x = { $b } y { $a }\n").expect("a message");
        let order = variables(&english["apple-x"]);
        assert_eq!(order, ["a", "b"]);
        assert_eq!(
            format("apple-x", &english["apple-x"], &order).as_deref(),
            Ok("%1$@ and %2$@, %1$@%%")
        );
        assert_eq!(
            format("apple-x", &spanish["apple-x"], &order).as_deref(),
            Ok("%2$@ y %1$@")
        );
    }

    #[test]
    fn a_text_without_variables_keeps_its_percent_sign() {
        let parts = messages("apple-x = 100%\n").expect("a message");
        assert_eq!(
            format("apple-x", &parts["apple-x"], &[]).as_deref(),
            Ok("100%")
        );
    }

    #[test]
    fn only_the_apple_messages_go_in_and_selects_are_errors() {
        let parts = messages("hud-x = Not this\napple-y = This\n").expect("messages");
        assert_eq!(parts.keys().collect::<Vec<_>>(), ["apple-y"]);
        assert!(messages("apple-x = { $n ->\n *[other] many\n}\n").is_err());
        assert!(format("apple-x", &[Part::Variable("c".into())], &["a"]).is_err());
    }

    #[test]
    fn the_catalog_has_each_apple_text_in_each_language() {
        let catalog = catalog().expect("a catalog");
        assert!(catalog.contains("\"apple-about\" : {"));
        assert!(catalog.contains("\"value\" : \"About %1$@\""));
        assert!(catalog.contains("\"value\" : \"Acerca de %1$@\""));
        assert!(!catalog.contains("\"hud-"));
        assert_eq!(json("a \"b\"\n"), "\"a \\\"b\\\"\\n\"");
    }
}
