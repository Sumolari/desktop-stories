//! The colors and the text sizes of the content of the journal: dark ink on paper, or light
//! letters in the data holocron of *Yoda Stories* (design "Jedi holocron", the user,
//! 2026-12-29).

use crate::journal::{Form, PeopleSizes};
use crate::mention::TextInk;
use crate::theme::{gold, ink, paper, rgba};
use crate::{Rgba, TextBand};

use super::book::Frame;

/// The underline of the names in the data holocron.
const UNDERLINE: TextBand = TextBand {
    color: HEAD,
    top_em: 1.13,
    bottom_em: 1.22,
};
const HEAD: Rgba = Rgba::rgb(0x9B, 0xE0, 0xFF);
const BODY: Rgba = Rgba::rgb(0xEA, 0xF7, 0xFF);

/// The colors of a button of a page: its label, its border and its fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonLook {
    pub label: Rgba,
    pub border: Rgba,
    pub fill: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub hologram: bool,
    pub sizes: PeopleSizes,
    /// The factor of the sizes in the design px of the journal.
    pub unit: f32,
    /// A page head has its title and its subtitle on one line.
    pub inline_heads: bool,
    /// The free space under the content of a page that scrolls, page form.
    pub page_bottom: f32,
    /// The titles and the names of people.
    pub head: Rgba,
    /// The subtitles, the notes and the words of the map key.
    pub note: Rgba,
    /// "Talk N" and "Then".
    pub label: Rgba,
    pub body: Rgba,
    /// The band of the words in capitals in a paragraph.
    pub band: TextBand,
    /// The colors of a mention.
    pub mention: TextInk,
    /// The rules between the parts of a page.
    pub rule: Rgba,
    /// The line through a request that is done.
    pub strike: Rgba,
    /// The lines and the words of a box with no map, with no alpha.
    pub line: Rgba,
    /// The page numbers.
    pub number: Rgba,
    pub button: ButtonLook,
    pub button_off: ButtonLook,
    /// The page under a lifted button.
    pub page: Rgba,
}

/// The free space under the content of a paper page that scrolls (`.jr-page-body.is-scroll`
/// padding): the fade and the Scroll prompt are in it.
const PAPER_BOTTOM: f32 = 110.0;
/// The same for the data holocron, which has no fade.
const HOLOGRAM_BOTTOM: f32 = 44.0;

impl Look {
    /// The look of the paper journal with the sizes of `form`.
    #[must_use]
    pub const fn paper(form: Form) -> Self {
        let line = Rgba::rgb(74, 53, 32);
        Self {
            hologram: false,
            sizes: PeopleSizes::paper(form),
            unit: 1.0,
            inline_heads: false,
            page_bottom: PAPER_BOTTOM,
            head: ink::RUST,
            note: ink::TEXT,
            label: Rgba::rgb(0x8A, 0x72, 0x55),
            body: ink::INK,
            // `.jr-caps`: the lower 0.45 em of the text box.
            band: TextBand {
                color: gold::BAND,
                top_em: 0.78,
                bottom_em: 1.2,
            },
            mention: TextInk::PAPER,
            rule: Rgba { a: 64, ..line },
            strike: Rgba { a: 128, ..ink::INK },
            line,
            number: Rgba { a: 204, ..line },
            button: ButtonLook {
                label: Rgba { a: 242, ..line },
                border: Rgba { a: 115, ..line },
                fill: Rgba {
                    a: 0,
                    ..paper::JOURNAL
                },
            },
            button_off: ButtonLook {
                label: Rgba { a: 102, ..line },
                border: Rgba { a: 51, ..line },
                fill: Rgba {
                    a: 0,
                    ..paper::JOURNAL
                },
            },
            page: paper::JOURNAL,
        }
    }

    /// The look of the data holocron: `text` is the size of the paragraphs and `unit` the factor
    /// of the other sizes, in the design px of the journal.
    #[must_use]
    pub fn hologram(text: f32, unit: f32, inline_heads: bool) -> Self {
        let white = Rgba::rgb(0xFF, 0xFF, 0xFF);
        let muted = Rgba::rgb(0xA9, 0xD8, 0xF5);
        let border = Rgba::rgb(0x6D, 0xB9, 0xE6);
        Self {
            hologram: true,
            sizes: PeopleSizes {
                text,
                text_line: 1.35,
                name: 16.0 * unit,
                label: 13.0 * unit,
                mini_map: (66.0 * unit).round(),
                map_gap: 26.0 * unit,
                map_padding_bottom: 9.0 * unit,
            },
            unit,
            inline_heads,
            page_bottom: HOLOGRAM_BOTTOM,
            head: HEAD,
            note: muted,
            label: muted,
            body: BODY,
            band: UNDERLINE,
            mention: TextInk {
                letters: white,
                band: UNDERLINE,
            },
            rule: rgba(170, 226, 255, 0.45),
            strike: rgba(234, 247, 255, 0.85),
            line: muted,
            number: BODY,
            button: ButtonLook {
                label: BODY,
                border,
                fill: rgba(6, 34, 80, 0.72),
            },
            button_off: ButtonLook {
                label: rgba(234, 247, 255, 0.45),
                border: rgba(109, 185, 230, 0.45),
                fill: rgba(6, 34, 80, 0.32),
            },
            page: Rgba::rgb(11, 59, 125),
        }
    }

    /// The look of the content of `frame`.
    #[must_use]
    pub fn of(frame: &Frame) -> Self {
        match frame.hologram {
            Some(kind) => kind.look(),
            None => Self::paper(frame.content_form()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{CAPS_BAND, faded};

    /// The band of a mention in the paper journal is the band of the speech bubbles, and the
    /// alphas are those of `journal.css`.
    #[test]
    fn the_paper_keeps_its_colors() {
        let look = Look::paper(Form::Book);
        assert_eq!(look.mention.band, CAPS_BAND);
        assert_eq!(look.rule, faded(look.line, 0.25));
        assert_eq!(look.strike, rgba(42, 29, 16, 0.5));
        assert_eq!(look.number, faded(look.line, 0.8));
        assert_eq!(look.button.label, faded(look.line, 0.95));
        assert_eq!(look.button.border, faded(look.line, 0.45));
        assert_eq!(look.button_off.label, faded(look.line, 0.4));
        assert_eq!(look.button_off.border, faded(look.line, 0.2));
    }
}
