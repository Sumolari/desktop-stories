//! The mention of an item in a game text: the item placeholder of the text
//! (`da_enhancements::ITEM_PLACEHOLDER`) shows as the picture of the item and its name in
//! the bold text font on the gold band, as a word in capitals. When the item is not known (a journal of an older save), a
//! question mark stands for the picture and "Something" for the name. A name of a person in
//! capitals ("JOSÉ") is a mention too, with the face of that person.

use std::ops::Range;

use crate::hud::tile_source;
use crate::hud_geometry::caps_runs;
use crate::theme::{CAPS_BAND, FontRole, ink};
use crate::{
    DrawItem, Image, Paint, PointF, Radii, RectF, Rgba, Shape, Stroke, TextBand, TextLine,
    TextMeasure, TextSpan, TextStyle, TextureId,
};

pub use da_frontend::ITEM_PLACEHOLDER as PLACEHOLDER;
use da_frontend::WrittenNames;

/// The side of the picture, in ems of the text.
const PICTURE_EM: f32 = 1.25;
/// The space between the picture and the name, in ems of the text.
const GAP_EM: f32 = 0.2;

/// The colors of a game text: its letters, and the band under names and words in capitals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextInk {
    pub letters: Rgba,
    pub band: TextBand,
}

impl TextInk {
    /// Dark ink on paper, with a gold band.
    pub const PAPER: Self = Self {
        letters: ink::INK,
        band: CAPS_BAND,
    };
}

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
        let name = tile.map_or_else(|| da_i18n::text("journal-something").to_owned(), name_of);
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
        (text, ink): (&TextStyle, TextInk),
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
                stroke: Stroke::new(text.size_px * 0.08, Paint::Solid(ink.letters)),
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
                    ..span("?", mark, ink)
                }],
                max_width: None,
            }));
        }
        let name_x = left + Self::picture_width(text);
        items.push(DrawItem::Text(TextLine {
            origin: PointF::new(name_x, on_baseline(&style)),
            spans: vec![span(&self.name, style, ink)],
            max_width: None,
        }));
        name_x - left + measure.width(&self.name, &style)
    }
}

fn span(text: &str, style: TextStyle, ink: TextInk) -> TextSpan {
    TextSpan {
        text: text.to_owned(),
        style,
        color: ink.letters,
        band: Some(ink.band),
    }
}

/// The first `char` of the private use plane that marks the tile of a mention in a marked
/// text (see [`mark`]).
const TILE_MARK: u32 = 0xF_0000;
/// The `char` that ends the name of a mention in a marked text.
const END_MARK: char = '\u{10_FFFD}';

/// `text` with the item mentions marked, for the text functions of the bubble and the
/// journal: each item placeholder becomes `placeholder` (it stays when `placeholder` is
/// `None`), each name of `written_names` ("C3PO", "Comlink") becomes the mention of that person or
/// item, and each run of words in capitals ([`caps_runs`]) that is the name of an item or a person
/// (`mention_named`) becomes the mention of that item or person, with the words of the text
/// (answer G2: "CRÁNEO DE CRISTAL" stays, also when the item is "Cráneo Cristal"). A marked
/// mention is the placeholder, a private use `char` with the tile (none for an unknown item), the
/// name, and [`END_MARK`].
#[must_use]
pub fn mark(
    text: &str,
    placeholder: Option<&Mention>,
    mention_named: &dyn Fn(&str) -> Option<u16>,
    written_names: &[WrittenNames],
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
    let mut named = written(text, written_names);
    for run in caps_runs(text) {
        let found = [run.clone(), without_single_letters(text, run)]
            .into_iter()
            .find_map(|name| Some((name.clone(), mention_named(&text[name])?)));
        if let Some((name, tile)) = found {
            // The full name in capitals comes before a shorter written name in it.
            named.retain(|(other, _)| other.start < name.start || name.end < other.end);
            if named
                .iter()
                .all(|(other, _)| name.end <= other.start || other.end <= name.start)
            {
                named.push((name, tile));
            }
        }
    }
    named.sort_unstable_by_key(|(range, _)| range.start);
    let mut at = 0;
    for (range, tile) in named {
        plain(&mut marked, &text[at..range.start]);
        let mention = Mention {
            tile: Some(tile),
            name: text[range.clone()].to_owned(),
        };
        push_mention(&mut marked, &mention);
        at = range.end;
    }
    plain(&mut marked, &text[at..]);
    marked
}

/// `run` of `text` with no word of one letter at its start and its end: "RED KEY CARD I found".
fn without_single_letters(text: &str, run: Range<usize>) -> Range<usize> {
    let words = text[run.clone()].split(' ');
    let is_short = |word: &&str| word.chars().nth(1).is_none();
    let length = |word: &str| word.len() + 1;
    let start: usize = words.clone().take_while(is_short).map(length).sum();
    let end: usize = words.rev().take_while(is_short).map(length).sum();
    if start + end < run.len() {
        run.start + start..run.end - end
    } else {
        run
    }
}

/// The places of `names` in `text` as full words, with the tiles of the people. Where two names
/// start at one place, the longer one counts. A name in one of its `not_in` phrases does not.
fn written(text: &str, names: &[WrittenNames]) -> Vec<(Range<usize>, u16)> {
    let mut found: Vec<(Range<usize>, u16)> = Vec::new();
    let present: Vec<(&str, &WrittenNames)> = names
        .iter()
        .flat_map(|named| named.names.iter().map(move |name| (name.as_str(), named)))
        .filter(|(name, _)| text.contains(name))
        .collect();
    if present.is_empty() {
        return found;
    }
    for (start, _) in text.char_indices() {
        if found.last().is_some_and(|(last, _)| start < last.end)
            || text[..start].chars().next_back().is_some_and(joins_a_word)
        {
            continue;
        }
        let longest = present
            .iter()
            .filter(|(name, named)| {
                text[start..]
                    .strip_prefix(name)
                    .is_some_and(|rest| !rest.starts_with(joins_a_word))
                    && !is_in_a_phrase(text, start..start + name.len(), &named.not_in)
            })
            .max_by_key(|(name, _)| name.len());
        if let Some((name, named)) = longest {
            found.push((start..start + name.len(), named.tile));
        }
    }
    found
}

/// If `range` of `text` is a part of one of `phrases`.
fn is_in_a_phrase(text: &str, range: Range<usize>, phrases: &[String]) -> bool {
    phrases.iter().any(|phrase| {
        text.match_indices(phrase.as_str())
            .any(|(at, _)| at <= range.start && range.end <= at + phrase.len())
    })
}

/// If `letter` next to a Latin name makes it a part of a longer word. Japanese has no spaces
/// between words, so its letters do not.
fn joins_a_word(letter: char) -> bool {
    const FIRST_EAST_ASIAN: char = '\u{2E80}';
    letter.is_alphanumeric() && letter < FIRST_EAST_ASIAN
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
pub fn marked(text: &str) -> Vec<(Range<usize>, Mention)> {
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
        let text = mark("¿Tienes un ¢? ¡Un ¢!", Some(&gas), &no_item, &[]);
        let found = marked(&text);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].1, gas);
        assert_eq!(plain(&text), "¿Tienes un LATA GASOLINA? ¡Un LATA GASOLINA!");
        let unknown = Mention::new(None, |_| unreachable!());
        let text = mark("Mi ¢.", Some(&unknown), &no_item, &[]);
        assert_eq!(marked(&text)[0].1, unknown);
        assert_eq!(plain(&text), "Mi SOMETHING.");
        assert_eq!(plain("Hola."), "Hola.");
        assert_eq!(mark("Mi ¢.", None, &no_item, &[]), "Mi ¢.");
    }

    /// W33: an item name in capitals becomes the mention of that item.
    #[test]
    fn an_item_name_in_capitals_is_a_mention() {
        let mention_named = |name: &str| (name == "CRÁNEO DE CRISTAL").then_some(700);
        let text = mark(
            "un valioso CRÁNEO DE CRISTAL. Y LUCASIO.",
            None,
            &mention_named,
            &[],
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

    #[test]
    fn a_name_with_digits_or_small_letters_is_one_mention_with_its_words() {
        let people = [WrittenNames {
            tile: 1353,
            names: ["3PO", "C3PO", "C-3PO", "Threepio"]
                .map(str::to_owned)
                .into(),
            not_in: Vec::new(),
        }];
        let mention_named = |name: &str| (name == "CABEZA" || name == "PO").then_some(502);
        let found = |text: &str| -> Vec<(u16, String)> {
            let text = mark(text, None, &mention_named, &people);
            marked(&text)
                .into_iter()
                .map(|(_, mention)| (mention.tile.unwrap(), mention.name))
                .collect()
        };
        let droid = |name: &str| (1353, name.to_owned());
        assert_eq!(
            found("la CABEZA de C3PO, te la daré"),
            [(502, "CABEZA".to_owned()), droid("C3PO")]
        );
        assert_eq!(found("¡C-3PO! ¡3PO!"), [droid("C-3PO"), droid("3PO")]);
        assert_eq!(found("Threepio's BODY"), [droid("Threepio")]);
        assert_eq!(found("C-3POのパーツを"), [droid("C-3PO")]);
        assert_eq!(found("XC3POx"), []);
    }

    #[test]
    fn a_single_letter_next_to_a_name_in_capitals_is_not_a_part_of_it() {
        let mention_named = |name: &str| match name {
            "KEY CARD" => Some(1),
            "PLAN B" => Some(2),
            _ => None,
        };
        let found = |text: &str| -> Vec<String> {
            marked(&mark(text, None, &mention_named, &[]))
                .into_iter()
                .map(|(_, mention)| mention.name)
                .collect()
        };
        assert_eq!(found("this KEY CARD I found"), ["KEY CARD"]);
        assert_eq!(found("A KEY CARD! PLAN B"), ["KEY CARD", "PLAN B"]);
        assert_eq!(found("I A"), [""; 0]);
        assert_eq!(found("RED KEY CARD I"), [""; 0]);
    }

    #[test]
    fn a_full_name_in_capitals_comes_before_a_shorter_written_name() {
        let cell = [WrittenNames {
            tile: 1,
            names: vec!["CARD".to_owned()],
            not_in: Vec::new(),
        }];
        let mention_named = |name: &str| (name == "KEY CARD").then_some(2);
        let tiles = |text: &str| -> Vec<Option<u16>> {
            marked(&mark(text, None, &mention_named, &cell))
                .into_iter()
                .map(|(_, mention)| mention.tile)
                .collect()
        };
        assert_eq!(tiles("a KEY CARD, a CARD"), [Some(2), Some(1)]);
    }

    #[test]
    fn a_name_in_a_phrase_of_another_meaning_is_no_mention() {
        let people = [WrittenNames {
            tile: 794,
            names: ["R2", "R2-D2"].map(str::to_owned).into(),
            not_in: ["R2 unit", "R2用"].map(str::to_owned).into(),
        }];
        let found = |text: &str| -> Vec<String> {
            marked(&mark(text, None, &no_item, &people))
                .into_iter()
                .map(|(_, mention)| mention.name)
                .collect()
        };
        assert_eq!(found("Come on, R2..."), ["R2"]);
        assert_eq!(found("R2-D2, is my R2 unit here?"), ["R2-D2"]);
        assert_eq!(found("R2用だけど"), [""; 0]);
    }
}
