//! The page of the server: one HTML file with its style and script. The texts, the colors and
//! the games come from the app ([`Page`]). A text can have places as `{file}` or `{count}`.

use std::fmt::Write as _;

use crate::http::json_string;

/// What the app gives to the page.
#[derive(Clone, Debug, Default)]
pub struct Page {
    /// The language of the page, as `en` or `es`.
    pub lang: String,
    /// The texts by their ids in the page (as `title`, `code-prompt`).
    pub texts: Vec<(String, String)>,
    /// The colors by their CSS names without `--` (as `page`, `gold`), as `#rrggbb`.
    pub colors: Vec<(&'static str, String)>,
    /// The content is on a hologram above its holocron: `cube.png` of [`Self::assets`].
    pub hologram: bool,
    pub games: Vec<PageGame>,
    /// The fonts (`text.ttf`, `mono.ttf`) and the pictures by their file names.
    pub assets: Vec<(&'static str, &'static [u8])>,
}

/// A game on the page.
#[derive(Clone, Debug, Default)]
pub struct PageGame {
    pub id: &'static str,
    pub name: String,
    /// The name for a narrow tab.
    pub short_name: String,
    /// The SVG paths of its icon in one color, in a box of 24 × 24 units.
    pub icon: Vec<&'static str>,
    /// The paths of its icon with their colors, as `#rrggbb`: for a game with its needed files.
    pub colored_icon: Vec<(&'static str, String)>,
    /// The names of the files that only this game has, unpacked.
    pub files: Vec<&'static str>,
}

const PAGE: &str = include_str!("page.html");

pub(crate) fn html(page: &Page) -> String {
    let texts = page
        .texts
        .iter()
        .map(|(id, text)| format!("{}:{}", json_string(id), json_string(text)))
        .collect::<Vec<_>>()
        .join(",");
    let games = page.games.iter().map(game_json).collect::<Vec<_>>();
    let mut colors = String::new();
    for (name, color) in &page.colors {
        let _ = write!(colors, "--{name}: {color}; ");
    }
    let page_color = page
        .colors
        .iter()
        .find(|(name, _)| *name == "page")
        .map_or("", |(_, color)| color.as_str());
    let lang: String = page
        .lang
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let title = page
        .texts
        .iter()
        .find(|(id, _)| id == "title")
        .map_or("", |(_, text)| text.as_str());
    PAGE.replace("{{lang}}", &lang)
        .replace("{{title}}", &escape_html(title))
        .replace("{{page-color}}", page_color)
        .replace("{{colors}}", &colors)
        .replace("{{look}}", if page.hologram { "hologram" } else { "" })
        .replace("{{games}}", &format!("[{}]", games.join(",")))
        .replace("{{texts}}", &format!("{{{texts}}}"))
}

fn game_json(game: &PageGame) -> String {
    let list = |texts: &[&str]| {
        let texts: Vec<String> = texts.iter().map(|text| json_string(text)).collect();
        texts.join(",")
    };
    let colored: Vec<String> = game
        .colored_icon
        .iter()
        .map(|(path, color)| format!("[{},{}]", json_string(path), json_string(color)))
        .collect();
    format!(
        "{{\"id\":{},\"name\":{},\"shortName\":{},\"icon\":[{}],\"coloredIcon\":[{}],\"files\":[{}]}}",
        json_string(game.id),
        json_string(&game.name),
        json_string(&game.short_name),
        list(&game.icon),
        colored.join(","),
        list(&game.files)
    )
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
