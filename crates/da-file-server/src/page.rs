//! The page of the server: one HTML file with its style and script. The texts come from
//! the app in its language ([`PageTexts`]); `{file}` in a text is the name of a file.

use crate::http::json_string;

/// The texts of the page, in the language of the app.
#[derive(Clone, Debug, Default)]
pub struct PageTexts {
    /// The language of the page, as `en` or `es`.
    pub lang: String,
    /// The texts by their ids without the prefix `web-share-` (as `title`, `code-prompt`).
    pub texts: Vec<(String, String)>,
}

const PAGE: &str = include_str!("page.html");

/// The page with `texts`.
pub(crate) fn html(texts: &PageTexts) -> String {
    let json = texts
        .texts
        .iter()
        .map(|(id, text)| format!("{}:{}", json_string(id), json_string(text)))
        .collect::<Vec<_>>()
        .join(",");
    let lang: String = texts
        .lang
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let title = texts
        .texts
        .iter()
        .find(|(id, _)| id == "title")
        .map_or("", |(_, text)| text.as_str());
    PAGE.replace("{{lang}}", &lang)
        .replace("{{title}}", &escape_html(title))
        .replace("{{texts}}", &format!("{{{json}}}"))
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
