//! Rich text on parchment: the words, links and pictures of help paragraphs in lines of a
//! width, then drawn at an origin. The page of a topic and the note of a popup link use it.
//!
//! White space collapses as in HTML (`white-space: normal`); a line breaks at white space
//! and around pictures. Text parts next to each other with no space between them stay one
//! word ("link" + "." does not break).

use std::collections::BTreeMap;

use da_formats::help::Picture;

use crate::dialogs::{DialogButton, HelpPart};
use crate::{
    Dash, DrawItem, Image, IntRect, Paint, PathCmd, PointF, RectF, Rgba, Shape, Stroke, TextLine,
    TextMeasure, TextSpan, TextStyle, TextureId,
};

/// The height of the line box of a [`TextLine`] in em (`da_ui_rendering::text::LINE_HEIGHT_EM`).
const TEXT_BOX_EM: f32 = 1.3;
/// From the top of that box down to the baseline, in em. An estimate for Alegreya (the glyphs
/// are centered in the box); the model has no font metrics.
const BASELINE_EM: f32 = 0.95;
/// The gap from the baseline to the underline of a link (`text-underline-offset: 3px`).
const UNDERLINE_OFFSET: f32 = 3.0;
/// The space after a picture (`.help-picture` `margin-right: 8px`).
const PICTURE_MARGIN: f32 = 8.0;
/// The first texture id of the help pictures: [`picture_texture`].
const PICTURE_TEXTURE_BASE: u32 = 0x4845_0000;

/// The texture of the help picture `number`. The host makes it from
/// `da_formats::help::Help::pictures` ([`super::picture_rgba`]).
#[must_use]
pub const fn picture_texture(number: u16) -> TextureId {
    TextureId::Picture {
        id: PICTURE_TEXTURE_BASE + number as u32,
        version: 0,
    }
}

/// The look of one block of rich text, in device px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RichStyle {
    pub text: TextStyle,
    pub link: TextStyle,
    pub color: Rgba,
    pub link_color: Rgba,
    /// The height of a line (CSS `line-height`).
    pub line: f32,
    /// Device px for each CSS px.
    pub k: f32,
    /// Device px for each pixel of a picture.
    pub picture_scale: u32,
}

/// A link of the text and the rects of its words (one for each line that it is on),
/// relative to the top left corner of the text.
#[derive(Clone, Debug, PartialEq)]
pub struct RichLink {
    pub button: DialogButton,
    pub text: String,
    pub rects: Vec<RectF>,
}

impl RichLink {
    /// The top and the bottom of all its rects.
    #[must_use]
    pub fn span(&self) -> (f32, f32) {
        self.rects
            .iter()
            .fold((f32::MAX, f32::MIN), |(top, bottom), rect| {
                (top.min(rect.y), bottom.max(rect.y + rect.height))
            })
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Text(TextLine),
    Picture {
        number: u16,
        size: (u32, u32),
        rect: RectF,
    },
    Underline {
        rect: RectF,
        dotted: bool,
        color: Rgba,
    },
}

/// Text in lines, ready to draw. Positions are relative to the top left corner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RichText {
    /// Each piece with the top and the bottom of its line.
    pieces: Vec<(f32, f32, Piece)>,
    pub links: Vec<RichLink>,
    pub height: f32,
    /// The numbers of the pictures that the text shows.
    pub pictures: Vec<u16>,
}

impl RichText {
    /// The items of the text with its top left corner at `origin`. Lines that are fully
    /// out of `top..bottom` (device px) are not drawn.
    pub fn draw(&self, items: &mut Vec<DrawItem>, origin: PointF, top: f32, bottom: f32) {
        for (line_top, line_bottom, piece) in &self.pieces {
            if origin.y + line_bottom < top || origin.y + line_top > bottom {
                continue;
            }
            match piece {
                Piece::Text(line) => {
                    let mut line = line.clone();
                    line.origin = PointF::new(origin.x + line.origin.x, origin.y + line.origin.y);
                    items.push(DrawItem::Text(line));
                }
                Piece::Picture { number, size, rect } => {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "picture rects are small and inside the screen"
                    )]
                    let dest = IntRect::new(
                        (origin.x + rect.x).round() as i32,
                        (origin.y + rect.y).round() as i32,
                        rect.width.round() as u32,
                        rect.height.round() as u32,
                    );
                    items.push(DrawItem::Image(Image {
                        texture: picture_texture(*number),
                        source: IntRect::new(0, 0, size.0, size.1),
                        dest,
                        rotation_deg: 0.0,
                        opacity: 255,
                    }));
                }
                Piece::Underline {
                    rect,
                    dotted,
                    color,
                } => {
                    let y = (origin.y + rect.y).round();
                    let x = origin.x + rect.x;
                    if *dotted {
                        let mid = y + rect.height / 2.0;
                        let mut stroke = Stroke::new(rect.height, Paint::Solid(*color));
                        stroke.dash = Some(Dash {
                            on: rect.height,
                            off: rect.height,
                            offset: 0.0,
                        });
                        items.push(DrawItem::Stroke {
                            shape: Shape::Path(vec![
                                PathCmd::MoveTo(PointF::new(x, mid)),
                                PathCmd::LineTo(PointF::new(x + rect.width, mid)),
                            ]),
                            stroke,
                        });
                    } else {
                        items.push(DrawItem::Fill {
                            shape: Shape::Rect(RectF::new(x, y, rect.width, rect.height)),
                            paint: Paint::Solid(*color),
                        });
                    }
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum AtomKind {
    Text { text: String, link: Option<usize> },
    Picture { number: u16, size: (u32, u32) },
}

#[derive(Clone, Debug, PartialEq)]
struct Atom {
    kind: AtomKind,
    /// The width in device px, the margin of a picture included.
    width: f32,
}

#[derive(Debug)]
enum Token {
    Word {
        atoms: Vec<Atom>,
        space_before: bool,
    },
    Break,
}

/// Cuts the parts of a paragraph into words.
#[derive(Default)]
struct Tokenizer {
    tokens: Vec<Token>,
    word: Vec<(String, Option<usize>)>,
    word_space: bool,
    space: bool,
    pictures: Vec<(u16, (u32, u32))>,
}

impl Tokenizer {
    fn text(&mut self, text: &str, link: Option<usize>) {
        for letter in text.chars() {
            if letter.is_whitespace() {
                self.finish();
                self.space = true;
                continue;
            }
            if self.word.is_empty() {
                self.word_space = self.space;
                self.space = false;
            }
            match self.word.last_mut() {
                Some((piece, piece_link)) if *piece_link == link => piece.push(letter),
                _ => self.word.push((letter.to_string(), link)),
            }
        }
    }

    fn finish(&mut self) {
        if self.word.is_empty() {
            return;
        }
        let atoms = self
            .word
            .drain(..)
            .map(|(text, link)| Atom {
                kind: AtomKind::Text { text, link },
                width: 0.0,
            })
            .collect();
        self.tokens.push(Token::Word {
            atoms,
            space_before: self.word_space,
        });
    }

    fn picture(&mut self, number: u16, size: (u32, u32)) {
        self.finish();
        self.tokens.push(Token::Word {
            atoms: vec![Atom {
                kind: AtomKind::Picture { number, size },
                width: 0.0,
            }],
            space_before: self.space,
        });
        self.space = false;
        self.pictures.push((number, size));
    }

    fn line_break(&mut self) {
        self.finish();
        self.tokens.push(Token::Break);
        self.space = false;
    }
}

/// Puts blocks of rich text one under the other in a width.
pub struct RichBuilder<'a, M: TextMeasure + ?Sized> {
    measure: &'a M,
    width: f32,
    pictures: Option<&'a BTreeMap<u16, Picture>>,
    out: RichText,
}

impl<'a, M: TextMeasure + ?Sized> RichBuilder<'a, M> {
    pub fn new(measure: &'a M, width: f32, pictures: Option<&'a BTreeMap<u16, Picture>>) -> Self {
        Self {
            measure,
            width,
            pictures,
            out: RichText::default(),
        }
    }

    /// Changes the width of the next blocks.
    pub const fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    /// Adds an empty space of `height` device px.
    pub fn gap(&mut self, height: f32) {
        self.out.height += height;
    }

    /// Adds plain text (a title) with no links.
    pub fn plain(&mut self, text: &str, style: &RichStyle) {
        let mut tokenizer = Tokenizer::default();
        tokenizer.text(text, None);
        tokenizer.finish();
        self.lines(tokenizer.tokens, style);
    }

    /// Adds one help paragraph. Links with a topic become [`RichLink`]s; links with no topic
    /// show as plain text. A picture that the file does not have shows nothing.
    pub fn paragraph(&mut self, parts: &[HelpPart], style: &RichStyle) {
        let mut tokenizer = Tokenizer::default();
        for part in parts {
            match part {
                HelpPart::Text(text)
                | HelpPart::Link {
                    text, topic: None, ..
                } => tokenizer.text(text, None),
                HelpPart::Link {
                    text,
                    topic: Some(topic),
                    popup,
                } => {
                    let index = self.out.links.len();
                    self.out.links.push(RichLink {
                        button: DialogButton::HelpLink {
                            topic: *topic,
                            popup: *popup,
                        },
                        text: text.split_whitespace().collect::<Vec<_>>().join(" "),
                        rects: Vec::new(),
                    });
                    tokenizer.text(text, Some(index));
                }
                HelpPart::Picture(number) => {
                    if let Some(picture) = self.pictures.and_then(|map| map.get(number)) {
                        let size = (
                            u32::try_from(picture.width).unwrap_or(0),
                            u32::try_from(picture.height).unwrap_or(0),
                        );
                        tokenizer.picture(*number, size);
                    }
                }
                HelpPart::LineBreak => tokenizer.line_break(),
            }
        }
        tokenizer.finish();
        for (number, _) in &tokenizer.pictures {
            if !self.out.pictures.contains(number) {
                self.out.pictures.push(*number);
            }
        }
        self.lines(tokenizer.tokens, style);
    }

    #[must_use]
    pub fn finish(self) -> RichText {
        self.out
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "picture sizes are small whole numbers"
    )]
    fn atom_width(&self, atom: &Atom, style: &RichStyle) -> f32 {
        match &atom.kind {
            AtomKind::Text { text, link } => {
                let font = if link.is_some() {
                    &style.link
                } else {
                    &style.text
                };
                self.measure.width(text, font)
            }
            AtomKind::Picture { size, .. } => {
                (size.0 * style.picture_scale) as f32 + PICTURE_MARGIN * style.k
            }
        }
    }

    fn lines(&mut self, tokens: Vec<Token>, style: &RichStyle) {
        let space = self.measure.width(" ", &style.text);
        let mut line: Vec<(Atom, f32)> = Vec::new();
        let mut x = 0.0;
        for token in tokens {
            match token {
                Token::Break => {
                    if line.is_empty() {
                        self.out.height += style.line;
                    } else {
                        self.flush(&mut line, style);
                    }
                    x = 0.0;
                }
                Token::Word {
                    mut atoms,
                    space_before,
                } => {
                    for atom in &mut atoms {
                        atom.width = self.atom_width(atom, style);
                    }
                    let width: f32 = atoms.iter().map(|atom| atom.width).sum();
                    let mut gap = if line.is_empty() || !space_before {
                        0.0
                    } else {
                        space
                    };
                    if !line.is_empty() && x + gap + width > self.width {
                        self.flush(&mut line, style);
                        x = 0.0;
                        gap = 0.0;
                    }
                    x += gap;
                    for atom in atoms {
                        let at = x;
                        x += atom.width;
                        line.push((atom, at));
                    }
                }
            }
        }
        if !line.is_empty() {
            self.flush(&mut line, style);
        }
    }

    /// Ends a line: its height, its text runs, pictures, underlines and link rects.
    #[expect(
        clippy::cast_precision_loss,
        reason = "picture sizes are small whole numbers"
    )]
    fn flush(&mut self, line: &mut Vec<(Atom, f32)>, style: &RichStyle) {
        let picture_height = line
            .iter()
            .filter_map(|(atom, _)| match atom.kind {
                AtomKind::Picture { size, .. } => Some((size.1 * style.picture_scale) as f32),
                AtomKind::Text { .. } => None,
            })
            .fold(0.0_f32, f32::max);
        let height = style.line.max(picture_height);
        let top = self.out.height;
        let bottom = top + height;
        let size = style.text.size_px;
        let text_top = top + (height - size * TEXT_BOX_EM) / 2.0;
        let mut run: Option<TextLine> = None;
        let mut end = 0.0;
        let mut previous_link: Option<usize> = None;
        // The open underline: link, left, right.
        let mut underline: Option<(usize, f32, f32)> = None;
        for (atom, x) in line.drain(..) {
            match atom.kind {
                AtomKind::Picture { number, size } => {
                    if let Some(text) = run.take() {
                        self.out.pieces.push((top, bottom, Piece::Text(text)));
                    }
                    self.close_underline(&mut underline, top, height, text_top, style);
                    let rect = RectF::new(
                        x,
                        top + (height - (size.1 * style.picture_scale) as f32) / 2.0,
                        (size.0 * style.picture_scale) as f32,
                        (size.1 * style.picture_scale) as f32,
                    );
                    self.out
                        .pieces
                        .push((top, bottom, Piece::Picture { number, size, rect }));
                    previous_link = None;
                }
                AtomKind::Text { text, link } => {
                    let gap = x - end > 0.5;
                    let text_run = run.get_or_insert_with(|| TextLine {
                        origin: PointF::new(x, text_top),
                        spans: Vec::new(),
                        max_width: None,
                    });
                    if gap && !text_run.spans.is_empty() {
                        let inside = link.is_some() && link == previous_link;
                        push_span(text_run, " ", if inside { link } else { None }, style);
                    }
                    if underline.is_some_and(|(open, _, _)| Some(open) != link) {
                        self.close_underline(&mut underline, top, height, text_top, style);
                    }
                    if let Some(index) = link {
                        let (_, left, _) = underline.get_or_insert((index, x, x));
                        let left = *left;
                        underline = Some((index, left, x + atom.width));
                    }
                    push_span(text_run, &text, link, style);
                    previous_link = link;
                }
            }
            end = x + atom.width;
        }
        if let Some(text) = run.take() {
            self.out.pieces.push((top, bottom, Piece::Text(text)));
        }
        self.close_underline(&mut underline, top, height, text_top, style);
        self.out.height = bottom;
    }

    fn close_underline(
        &mut self,
        underline: &mut Option<(usize, f32, f32)>,
        top: f32,
        height: f32,
        text_top: f32,
        style: &RichStyle,
    ) {
        let Some((index, left, right)) = underline.take() else {
            return;
        };
        let Some(link) = self.out.links.get_mut(index) else {
            return;
        };
        link.rects.push(RectF::new(left, top, right - left, height));
        let dotted = matches!(link.button, DialogButton::HelpLink { popup: true, .. });
        let thickness = style.k.round().max(1.0);
        let y =
            text_top + BASELINE_EM * style.link.size_px + UNDERLINE_OFFSET * style.k - thickness;
        self.out.pieces.push((
            top,
            top + height,
            Piece::Underline {
                rect: RectF::new(left, y, right - left, thickness),
                dotted,
                color: style.link_color,
            },
        ));
    }
}

fn push_span(target: &mut TextLine, text: &str, link: Option<usize>, style: &RichStyle) {
    let (font, color) = if link.is_some() {
        (style.link, style.link_color)
    } else {
        (style.text, style.color)
    };
    match target.spans.last_mut() {
        Some(span) if span.style == font && span.color == color => span.text.push_str(text),
        _ => target.spans.push(TextSpan {
            text: text.to_owned(),
            style: font,
            color,
            band: None,
        }),
    }
}
