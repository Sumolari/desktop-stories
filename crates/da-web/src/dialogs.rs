//! The parts of [`WebGame`] for the dialogs of the new user interface: the menu commands
//! with their buttons (new game, replay story, save), the answer to a dialog of the front
//! end, and the topics of the help file for a page that shows them as HTML.

use da_formats::help::Span;
use wasm_bindgen::prelude::*;

use crate::web_image::Picture;
use crate::{WebGame, duration};

/// One topic of the help file.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct HelpTopic {
    pub title: String,
    pub paragraphs: Vec<HelpParagraph>,
}

#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct HelpParagraph {
    pub spans: Vec<HelpSpan>,
}

/// A part of a paragraph. `kind` is `text`, `link`, `popup`, `picture`, `line-break` or
/// `tab`.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct HelpSpan {
    pub kind: String,
    /// The text of `text`, `link` and `popup`.
    pub text: String,
    /// For `link` and `popup`: the place of the target in [`WebGame::help_topics`]; none
    /// when the help file has no topic for it.
    pub topic: Option<u32>,
    /// For `picture`: the number for [`WebGame::help_picture`].
    pub picture: Option<u16>,
}

#[wasm_bindgen]
impl WebGame {
    /// "Repetir Historia" as the menu gives it (Ctrl+R): during a game, the Yes/No question
    /// first.
    pub fn replay_story_command(&mut self, time_ms: f64) {
        self.play.replay_story_command(duration(time_ms));
        self.take_requests();
    }

    /// "Guardar Mundo" as the menu gives it (Ctrl+G). When the game can save now, the file
    /// then comes from [`WebGame::take_world_file`].
    pub fn save_world_command(&mut self, time_ms: f64) {
        self.play.save_world_command(duration(time_ms));
        self.take_requests();
    }

    /// Whether "Guardar Mundo" writes a file now.
    #[must_use]
    pub fn can_save_world(&self) -> bool {
        self.play.can_save_world()
    }

    /// Closes the dialog of the front end (the lines of `hud().dialog`) with its OK button
    /// (`ok`) or its Cancel button.
    pub fn answer_dialog(&mut self, ok: bool, time_ms: f64) {
        self.play.answer_dialog(ok, duration(time_ms));
        self.take_requests();
    }

    /// The title of the help file; none before [`WebGame::add_help_file`].
    #[must_use]
    pub fn help_title(&self) -> Option<String> {
        self.play.help_file().map(|help| help.title.clone())
    }

    /// The topics of the help file; the first one is the contents. Empty before
    /// [`WebGame::add_help_file`].
    #[must_use]
    pub fn help_topics(&self) -> Vec<HelpTopic> {
        let Some(help) = self.play.help_file() else {
            return Vec::new();
        };
        help.topics
            .iter()
            .map(|topic| HelpTopic {
                title: topic.title.clone(),
                paragraphs: topic
                    .paragraphs
                    .iter()
                    .map(|paragraph| HelpParagraph {
                        spans: paragraph.iter().map(help_span).collect(),
                    })
                    .collect(),
            })
            .collect()
    }

    /// The picture `number` of the help file, with no transparent pixels.
    ///
    /// # Errors
    /// Returns an error when the help file has no such picture.
    pub fn help_picture(&self, number: u16) -> Result<Picture, JsError> {
        let picture = self
            .play
            .help_file()
            .and_then(|help| help.pictures.get(&number))
            .ok_or_else(|| JsError::new(&format!("no help picture {number}")))?;
        Ok(Picture {
            width: u32::try_from(picture.width)?,
            height: u32::try_from(picture.height)?,
            rgba: picture
                .pixels
                .iter()
                .flat_map(|&[red, green, blue]| [red, green, blue, u8::MAX])
                .collect(),
        })
    }
}

fn help_span(span: &Span) -> HelpSpan {
    let plain = |kind: &str, text: &str| HelpSpan {
        kind: kind.to_owned(),
        text: text.to_owned(),
        topic: None,
        picture: None,
    };
    match span {
        Span::Text(text) => plain("text", text),
        Span::Link { text, topic, popup } => HelpSpan {
            topic: topic.and_then(|topic| u32::try_from(topic).ok()),
            ..plain(if *popup { "popup" } else { "link" }, text)
        },
        Span::Picture(number) => HelpSpan {
            picture: Some(*number),
            ..plain("picture", "")
        },
        Span::LineBreak => plain("line-break", ""),
        Span::Tab => plain("tab", ""),
    }
}
