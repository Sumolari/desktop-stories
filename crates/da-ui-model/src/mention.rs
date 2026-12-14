//! The mention of an item in a game text: the item placeholder of the text
//! (`da_enhancements::ITEM_PLACEHOLDER`) shows as the picture of the item and its name in
//! the bold text font on the gold band, as a word in capitals. When the item is not known (a journal of an older save), a
//! question mark stands for the picture and "Algo" for the name. A name of a person in
//! capitals ("JOSÉ") is a mention too, with the face of that person.

use crate::hud::tile_source;
use crate::hud_geometry::caps_runs;
use crate::theme::{CAPS_BAND, FontRole, ink};
use crate::{
    DrawItem, Image, Paint, PointF, Radii, RectF, Shape, Stroke, TextLine, TextMeasure, TextSpan,
    TextStyle, TextureId,
};

pub use da_frontend::ITEM_PLACEHOLDER as PLACEHOLDER;
/// The name of an item that is not known.
pub const UNKNOWN_NAME: &str = "Algo";
/// The side of the picture, in ems of the text.
const PICTURE_EM: f32 = 1.25;
/// The space between the picture and the name, in ems of the text.
const GAP_EM: f32 = 0.2;

/// The item of a mention.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mention {
    /// The tile of the item; `None` when the item is not known.
    pub tile: Option<u16>,
    /// The name as it shows (in capitals, as in the inventory).
    pub name: String,
}

impl Mention {
    /// The mention of `tile` (with the name that `name_of` gives), or of an unknown item.
    #[must_use]
    pub fn new(tile: Option<u16>, name_of: impl FnOnce(u16) -> String) -> Self {
        let name = tile.map_or_else(|| UNKNOWN_NAME.to_owned(), name_of);
        Self {
            tile,
            name: FontRole::Item.case(&name),
        }
    }

    /// The style of the name next to a text in `text`.
    #[must_use]
    pub fn name_style(text: &TextStyle) -> TextStyle {
        TextStyle {
            weight: FontRole::PaperBold.style(1.0, 1.0).weight,
            ..*text
        }
    }

    fn picture_side(text: &TextStyle) -> f32 {
        (text.size_px * PICTURE_EM).round()
    }

    /// The width of the picture and the gap after it.
    fn picture_width(text: &TextStyle) -> f32 {
        Self::picture_side(text) + text.size_px * GAP_EM
    }

    /// The width of the mention next to a text in `text`.
    #[must_use]
    pub fn width(&self, text: &TextStyle, measure: &dyn TextMeasure) -> f32 {
        Self::picture_width(text) + measure.width(&self.name, &Self::name_style(text))
    }

    /// Draws the mention from `left` on the line of `text` with the origin y `text_y` (the top
    /// of its line box): the name and the question mark stand on the baseline of the text, and
    /// the middle of the picture is at the middle of the capitals of the name. Gives its width.
    pub fn draw(
        &self,
        items: &mut Vec<DrawItem>,
        left: f32,
        text_y: f32,
        text: &TextStyle,
        measure: &dyn TextMeasure,
    ) -> f32 {
        let side = Self::picture_side(text);
        let baseline = text_y + measure.baseline(text);
        let on_baseline = |style: &TextStyle| baseline - measure.baseline(style);
        let style = Self::name_style(text);
        let middle = baseline - measure.cap_height(&style) / 2.0;
        let picture = RectF::new(left, (middle - side / 2.0).round(), side, side);
        if let Some(tile) = self.tile {
            items.push(DrawItem::Image(Image {
                texture: TextureId::Tiles,
                source: tile_source(tile),
                dest: picture.round_out(),
                rotation_deg: 0.0,
                opacity: 255,
            }));
        } else {
            let shape = Shape::RoundRect {
                rect: picture,
                radii: Radii::all(side * 0.2),
            };
            items.push(DrawItem::Stroke {
                shape,
                stroke: Stroke::new(text.size_px * 0.08, Paint::Solid(ink::TEXT)),
            });
            let mark = TextStyle {
                weight: 800,
                ..*text
            };
            let mark_x = left + (side - measure.width("?", &mark)) / 2.0;
            items.push(DrawItem::Text(TextLine {
                origin: PointF::new(mark_x, on_baseline(&mark)),
                spans: vec![TextSpan {
                    band: None,
                    ..span("?", mark)
                }],
                max_width: None,
            }));
        }
        let name_x = left + Self::picture_width(text);
        items.push(DrawItem::Text(TextLine {
            origin: PointF::new(name_x, on_baseline(&style)),
            spans: vec![span(&self.name, style)],
            max_width: None,
        }));
        name_x - left + measure.width(&self.name, &style)
    }
}

fn span(text: &str, style: TextStyle) -> TextSpan {
    TextSpan {
        text: text.to_owned(),
        style,
        color: ink::INK,
        band: Some(CAPS_BAND),
    }
}

/// The first `char` of the private use plane that marks the tile of a mention in a marked
/// text (see [`mark`]).
const TILE_MARK: u32 = 0xF_0000;
/// The `char` that ends the name of a mention in a marked text.
const END_MARK: char = '\u{10_FFFD}';

/// `text` with the item mentions marked, for the text functions of the bubble and the
/// journal: each item placeholder becomes `placeholder` (it stays when `placeholder` is
/// `None`), and each run of words in capitals ([`caps_runs`]) that is the name of an item or
/// a person (`mention_named`) becomes the mention of that item or person, with the words of the text (answer
/// G2: "CRÁNEO DE CRISTAL" stays, also when the item is "Cráneo Cristal"). A
/// marked mention is the placeholder, a private use `char` with the tile (none for an
/// unknown item), the name, and [`END_MARK`].
#[must_use]
pub fn mark(
    text: &str,
    placeholder: Option<&Mention>,
    mention_named: &dyn Fn(&str) -> Option<u16>,
) -> String {
    let mut marked = String::new();
    let plain = |marked: &mut String, part: &str| {
        for (index, piece) in part.split(PLACEHOLDER).enumerate() {
            if index > 0 {
                match placeholder {
                    Some(mention) => push_mention(marked, mention),
                    None => marked.push(PLACEHOLDER),
                }
            }
            marked.push_str(piece);
        }
    };
    let mut at = 0;
    for run in caps_runs(text) {
        let Some(tile) = mention_named(&text[run.clone()]) else {
            continue;
        };
        plain(&mut marked, &text[at..run.start]);
        let words = &text[run.clone()];
        push_mention(&mut marked, &Mention::new(Some(tile), |_| words.to_owned()));
        at = run.end;
    }
    plain(&mut marked, &text[at..]);
    marked
}

fn push_mention(marked: &mut String, mention: &Mention) {
    marked.push(PLACEHOLDER);
    if let Some(tile) = mention
        .tile
        .and_then(|tile| char::from_u32(TILE_MARK + u32::from(tile)))
    {
        marked.push(tile);
    }
    marked.push_str(&mention.name);
    marked.push(END_MARK);
}

/// The marked mentions of `text` (see [`mark`]): their byte ranges and their items.
#[must_use]
pub fn marked(text: &str) -> Vec<(std::ops::Range<usize>, Mention)> {
    let mut found = Vec::new();
    let mut rest = text.char_indices().peekable();
    while let Some((start, letter)) = rest.next() {
        if letter != PLACEHOLDER {
            continue;
        }
        let tile = rest
            .peek()
            .and_then(|&(_, next)| u16::try_from(u32::from(next).checked_sub(TILE_MARK)?).ok());
        if tile.is_some() {
            rest.next();
        }
        let name_start = rest.peek().map_or(text.len(), |&(at, _)| at);
        let Some((end, _)) = rest.by_ref().find(|&(_, next)| next == END_MARK) else {
            break;
        };
        found.push((
            start..end + END_MARK.len_utf8(),
            Mention {
                tile,
                name: text[name_start..end].to_owned(),
            },
        ));
    }
    found
}

/// `text` with the name of each marked mention in place of the mention: for the
/// accessibility tree.
#[must_use]
pub fn plain(text: &str) -> String {
    let mut plain = String::new();
    let mut at = 0;
    for (range, mention) in marked(text) {
        plain.push_str(&text[at..range.start]);
        plain.push_str(&mention.name);
        at = range.end;
    }
    plain.push_str(&text[at..]);
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_item(_: &str) -> Option<u16> {
        None
    }

    #[test]
    fn a_marked_text_gives_back_its_mentions_and_its_plain_text() {
        let gas = Mention::new(Some(510), |_| "Lata Gasolina".to_owned());
        let text = mark("¿Tienes un ¢? ¡Un ¢!", Some(&gas), &no_item);
        let found = marked(&text);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].1, gas);
        assert_eq!(plain(&text), "¿Tienes un LATA GASOLINA? ¡Un LATA GASOLINA!");
        let unknown = Mention::new(None, |_| unreachable!());
        let text = mark("Mi ¢.", Some(&unknown), &no_item);
        assert_eq!(marked(&text)[0].1, unknown);
        assert_eq!(plain(&text), "Mi ALGO.");
        assert_eq!(plain("Hola."), "Hola.");
        assert_eq!(mark("Mi ¢.", None, &no_item), "Mi ¢.");
    }

    /// W33: an item name in capitals becomes the mention of that item.
    #[test]
    fn an_item_name_in_capitals_is_a_mention() {
        let mention_named = |name: &str| (name == "CRÁNEO DE CRISTAL").then_some(700);
        let text = mark(
            "un valioso CRÁNEO DE CRISTAL. Y LUCASIO.",
            None,
            &mention_named,
        );
        let found = marked(&text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.tile, Some(700));
        assert_eq!(
            found[0].1.name, "CRÁNEO DE CRISTAL",
            "the words of the text (G2)"
        );
        assert_eq!(plain(&text), "un valioso CRÁNEO DE CRISTAL. Y LUCASIO.");
    }
}
