//! The help viewer of "Cómo Jugar" (F1). The original calls `WinHelp` with
//! `HELP_INDEX` (MFC `ID_HELP_INDEX`, `0xE142`), and Windows shows the contents topic of
//! `DESKADV.HLP` in its own window. This viewer shows the text of the topics in a dialog,
//! without the fonts, and each picture at the start of lines of its own: Tab selects a link, Enter follows it, Backspace
//! goes back ("Atrás"), Left and Right go to the previous and next topic ("<<" and ">>").

use da_formats::help::{Help, Span};
use da_input::KeyCode;

/// The name of the help file of the game, unpacked.
pub const HELP_FILE: &str = "deskadv.hlp";
/// The widest line of text, in pixels.
const TEXT_WIDTH: usize = 470;
/// The text lines of the dialog, without its first line (the topic title) and its last
/// line (the keys).
pub(crate) const TEXT_LINES: usize = 20;
const TAB: &str = "    ";
const KEYS: &str = "Tab: vínculo · Enter: ir · Retroceso: atrás · Izq./Der.: tema · Esc: cerrar";

/// The lines of "Uso de la Ayuda" (Ctrl+U). The original shows the help on help of
/// Windows (`HELP_HELPONHELP`, MFC `ID_HELP_USING`, `0xE143`): `WINHELP.HLP` is a file of
/// Windows, not of the game. These lines tell the keys of this viewer.
pub const USING_HELP: [&str; 9] = [
    "Uso de la Ayuda",
    "F1 abre la ayuda en el tema \"Contenidos\".",
    "Arriba, Abajo, RePág, AvPág, Inicio y Fin desplazan el texto.",
    "Tab y Mayús+Tab seleccionan un vínculo: «así».",
    "Enter va al tema del vínculo seleccionado.",
    "Retroceso vuelve al tema anterior.",
    "Izquierda y Derecha van al tema anterior y siguiente del fichero.",
    "Esc cierra la ayuda.",
    "Aceptar: Enter",
];

/// What the viewer shows now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HelpView {
    pub(crate) topic: usize,
    /// The first text line that shows.
    top: usize,
    /// The selected link: its number in the topic.
    link: Option<usize>,
    /// The topics before, for Backspace.
    back: Vec<usize>,
}

/// What a key did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpKey {
    Changed,
    Close,
    Nothing,
}

/// The text lines of a topic, and the line of each link.
struct Layout {
    lines: Vec<String>,
    link_lines: Vec<usize>,
    /// The first line and the number of each picture.
    pictures: Vec<(usize, u16)>,
}

impl HelpView {
    /// The lines of the dialog: the title, the text lines that show, the keys.
    pub fn lines(&self, help: &Help) -> Vec<String> {
        let layout = self.layout(help);
        let title = help
            .topics
            .get(self.topic)
            .map_or("", |topic| topic.title.as_str());
        let total = layout.lines.len();
        let mut lines = vec![if total > TEXT_LINES {
            let last = (self.top + TEXT_LINES).min(total);
            format!("{title}   ({}-{last} de {total})", self.top + 1)
        } else {
            title.to_owned()
        }];
        lines.extend(layout.lines.into_iter().skip(self.top).take(TEXT_LINES));
        lines.resize(TEXT_LINES + 1, String::new());
        lines.push(KEYS.to_owned());
        lines
    }

    /// The pictures that show: the dialog line of the top of each one (less than 1 when it
    /// starts above the text lines) and its number.
    pub fn pictures(&self, help: &Help) -> Vec<(isize, u16)> {
        let signed = |value: usize| isize::try_from(value).unwrap_or(isize::MAX);
        self.layout(help)
            .pictures
            .into_iter()
            .filter(|&(line, number)| {
                let height = help.pictures.get(&number).map_or(0, |picture| {
                    picture.height.div_ceil(da_render::DIALOG_LINE_HEIGHT)
                });
                line + height > self.top && line < self.top + TEXT_LINES
            })
            .map(|(line, number)| (1 + signed(line) - signed(self.top), number))
            .collect()
    }

    pub fn key(&mut self, help: &Help, code: KeyCode, shift: bool) -> HelpKey {
        let layout = self.layout(help);
        let bottom = layout.lines.len().saturating_sub(TEXT_LINES);
        let links = layout.link_lines.len();
        match code {
            KeyCode::Escape => return HelpKey::Close,
            KeyCode::ArrowUp => self.top = self.top.saturating_sub(1),
            KeyCode::ArrowDown => self.top = (self.top + 1).min(bottom),
            KeyCode::PageUp => self.top = self.top.saturating_sub(TEXT_LINES),
            KeyCode::PageDown => self.top = (self.top + TEXT_LINES).min(bottom),
            KeyCode::Home => self.top = 0,
            KeyCode::End => self.top = bottom,
            KeyCode::Tab if links > 0 => {
                let link = match (self.link, shift) {
                    (None, false) => 0,
                    (None, true) => links - 1,
                    (Some(link), false) => (link + 1) % links,
                    (Some(link), true) => (link + links - 1) % links,
                };
                self.link = Some(link);
                let link_line = layout.link_lines[link];
                if link_line < self.top || link_line >= self.top + TEXT_LINES {
                    self.top = link_line.min(bottom);
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let target = self
                    .link
                    .and_then(|link| link_target(help, self.topic, link));
                let Some(target) = target else {
                    return HelpKey::Nothing;
                };
                self.back.push(self.topic);
                self.show(target);
            }
            KeyCode::Backspace => {
                let Some(topic) = self.back.pop() else {
                    return HelpKey::Nothing;
                };
                self.show(topic);
            }
            KeyCode::ArrowLeft if self.topic > 0 => {
                self.back.push(self.topic);
                self.show(self.topic - 1);
            }
            KeyCode::ArrowRight if self.topic + 1 < help.topics.len() => {
                self.back.push(self.topic);
                self.show(self.topic + 1);
            }
            _ => return HelpKey::Nothing,
        }
        HelpKey::Changed
    }

    fn show(&mut self, topic: usize) {
        self.topic = topic;
        self.top = 0;
        self.link = None;
    }

    /// The text of the topic in lines of at most [`TEXT_WIDTH`] pixels. A link shows in
    /// brackets, the selected link in « ». A blank line separates two paragraphs when one
    /// of them has more than one line.
    fn layout(&self, help: &Help) -> Layout {
        let mut layout = Layout {
            lines: Vec::new(),
            link_lines: Vec::new(),
            pictures: Vec::new(),
        };
        let Some(topic) = help.topics.get(self.topic) else {
            return layout;
        };
        let mut previous_long = false;
        for paragraph in &topic.paragraphs {
            let mut lines = Lines::default();
            let mut paragraph_links = Vec::new();
            for span in paragraph {
                match span {
                    Span::Text(text) => lines.words(text),
                    Span::Link { text, .. } => {
                        let selected =
                            self.link == Some(layout.link_lines.len() + paragraph_links.len());
                        let (open, close) = if selected { ("«", "»") } else { ("[", "]") };
                        lines.words(&format!("{open}{}{close}", text.trim()));
                        paragraph_links.push(lines.done.len());
                    }
                    Span::Tab => lines.word(TAB),
                    Span::LineBreak => lines.end_line(),
                    Span::Picture(number) => {
                        if let Some(picture) = help.pictures.get(number) {
                            lines.picture(*number, picture.height);
                        }
                    }
                }
            }
            lines.end_line();
            let long = lines.done.len() > 1;
            if (long || previous_long) && !layout.lines.is_empty() && !lines.done.is_empty() {
                layout.lines.push(String::new());
            }
            previous_long = long;
            let first = layout.lines.len();
            layout
                .link_lines
                .extend(paragraph_links.into_iter().map(|line| first + line));
            layout.pictures.extend(
                lines
                    .pictures
                    .iter()
                    .map(|&(line, number)| (first + line, number)),
            );
            layout.lines.extend(lines.done);
        }
        layout
    }
}

/// The target topic of the link with number `link` in `topic`.
fn link_target(help: &Help, topic: usize, link: usize) -> Option<usize> {
    help.topics
        .get(topic)?
        .paragraphs
        .iter()
        .flatten()
        .filter_map(|span| match span {
            Span::Link { topic, .. } => Some(*topic),
            _ => None,
        })
        .nth(link)
        .flatten()
}

/// Word wrap by pixels.
#[derive(Default)]
struct Lines {
    done: Vec<String>,
    line: String,
    pictures: Vec<(usize, u16)>,
}

impl Lines {
    fn words(&mut self, text: &str) {
        for word in text.split_whitespace() {
            self.word(&word.replace('\u{2011}', "-"));
        }
    }

    fn word(&mut self, word: &str) {
        let joined = if self.line.is_empty() || word == TAB || self.line.ends_with(TAB) {
            format!("{}{word}", self.line)
        } else {
            format!("{} {word}", self.line)
        };
        if self.line.is_empty() || da_render::dialog_text_width(&joined) <= TEXT_WIDTH {
            self.line = joined;
        } else {
            self.end_line();
            word.clone_into(&mut self.line);
        }
    }

    /// A picture starts a line and takes the lines of its height.
    fn picture(&mut self, number: u16, height: usize) {
        self.end_line();
        self.pictures.push((self.done.len(), number));
        let count = height.div_ceil(da_render::DIALOG_LINE_HEIGHT);
        self.done.extend(std::iter::repeat_n(String::new(), count));
    }

    fn end_line(&mut self) {
        if !self.line.is_empty() {
            self.done.push(std::mem::take(&mut self.line));
        }
    }
}

#[cfg(test)]
mod tests {
    use da_formats::help::Topic;

    use super::*;

    fn help() -> Help {
        let link = |text: &str, topic| Span::Link {
            text: text.to_owned(),
            topic: Some(topic),
            popup: false,
        };
        let long = "palabra ".repeat(400);
        Help {
            title: "Ayuda".to_owned(),
            pictures: std::collections::BTreeMap::new(),
            topics: vec![
                Topic {
                    title: "Contenidos".to_owned(),
                    paragraphs: vec![vec![link("Uno", 1)], vec![link("Dos", 2)]],
                },
                Topic {
                    title: "Uno".to_owned(),
                    paragraphs: vec![vec![Span::Text(long)]],
                },
                Topic {
                    title: "Dos".to_owned(),
                    paragraphs: vec![vec![
                        Span::Text("a".to_owned()),
                        Span::Tab,
                        Span::Text("b".to_owned()),
                    ]],
                },
            ],
        }
    }

    #[test]
    fn links_show_in_brackets_and_the_selected_link_in_guillemets() {
        let help = help();
        let mut view = HelpView::default();
        let lines = view.lines(&help);
        assert_eq!(lines.len(), TEXT_LINES + 2);
        let client = usize::try_from(da_engine::window::CLIENT.width()).unwrap();
        assert!(
            da_render::dialog_text_width(KEYS) + 16 <= client,
            "the keys fit"
        );
        assert_eq!(lines[..3], ["Contenidos", "[Uno]", "[Dos]"]);
        assert_eq!(lines[TEXT_LINES + 1], KEYS);
        view.key(&help, KeyCode::Tab, false);
        view.key(&help, KeyCode::Tab, false);
        assert_eq!(view.lines(&help)[1..3], ["[Uno]", "«Dos»"]);
        view.key(&help, KeyCode::Tab, true);
        assert_eq!(view.lines(&help)[1..3], ["«Uno»", "[Dos]"]);
    }

    #[test]
    fn enter_follows_the_link_and_backspace_goes_back() {
        let help = help();
        let mut view = HelpView::default();
        assert_eq!(
            view.key(&help, KeyCode::Enter, false),
            HelpKey::Nothing,
            "no link selected"
        );
        view.key(&help, KeyCode::Tab, true);
        assert_eq!(view.key(&help, KeyCode::Enter, false), HelpKey::Changed);
        assert_eq!(view.topic, 2);
        assert_eq!(view.lines(&help)[1], format!("a{TAB}b"));
        view.key(&help, KeyCode::Backspace, false);
        assert_eq!(view.topic, 0);
        assert_eq!(view.key(&help, KeyCode::Escape, false), HelpKey::Close);
    }

    #[test]
    fn a_picture_starts_a_line_and_takes_the_lines_of_its_height() {
        let mut help = help();
        help.pictures.insert(
            7,
            da_formats::help::Picture {
                width: 2,
                height: 28,
                pixels: vec![[0; 3]; 56],
            },
        );
        help.topics[2].paragraphs = vec![vec![
            Span::Text("antes".to_owned()),
            Span::Picture(7),
            Span::Text("después".to_owned()),
        ]];
        let mut view = HelpView::default();
        view.show(2);
        assert_eq!(view.lines(&help)[1..6], ["antes", "", "", "", "después"]);
        assert_eq!(view.pictures(&help), [(2, 7)]);
        view.top = 2;
        assert_eq!(
            view.pictures(&help),
            [(0, 7)],
            "the picture starts above the text"
        );
        view.top = 4;
        assert_eq!(view.pictures(&help), []);
    }

    #[test]
    fn a_long_topic_scrolls_and_its_lines_fit() {
        let help = help();
        let mut view = HelpView::default();
        view.key(&help, KeyCode::ArrowRight, false);
        let lines = view.lines(&help);
        assert!(lines[0].starts_with("Uno   (1-20 de "), "{}", lines[0]);
        assert!(
            lines
                .iter()
                .all(|line| da_render::dialog_text_width(line) <= TEXT_WIDTH
                    || line == KEYS
                    || line == &lines[0])
        );
        view.key(&help, KeyCode::End, false);
        let end = view.lines(&help);
        let total: usize = end[0]
            .rsplit(' ')
            .next()
            .unwrap()
            .trim_end_matches(')')
            .parse()
            .unwrap();
        assert!(end[0].starts_with(&format!(
            "Uno   ({}-{total} de {total})",
            total - TEXT_LINES + 1
        )));
        view.key(&help, KeyCode::PageUp, false);
        assert!(
            view.lines(&help)[0].starts_with(&format!("Uno   ({}-", total - 2 * TEXT_LINES + 1))
        );
    }
}
