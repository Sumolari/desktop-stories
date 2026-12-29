//! The details bubble of the Map section: torn parchment in the speech bubble style (board
//! `MapFullDialog`), anchored to the selected cell, with the state title, the original text,
//! the needed item (kind 16), each person that Indy talked to in the place with the last
//! line of that person, "You are here.", "Read in People" (or "Teleport here" during a
//! teleport choice) and the close control of the
//! input. Port of `bubbleContent` and `showBubble` of the deleted
//! `web/ui/screens/map/screen.js`, of `bubble` of `web/ui/screens/journal/journal.js` and of
//! the `.map-bubble` and `.jr-bubble` rules (commit `43f7f98`).

use super::chart::draw_sample;
use super::look::Look;
use super::map_input::MapPrompts;
use super::map_sheet::sheet_ids as ids;
use super::people::{RichLines, face, rich_text};
use crate::a11y::{A11yLive, A11yNode, A11yRole};
use crate::hit::HitRegion;
use crate::hologram::{Light, beam, window};
use crate::hud::Symbol;
use crate::hud::bubble::{bounds_of, paper_fill_cover, paper_outline, paper_with_tail};
use crate::hud::draw::{Ctx, LINE_HEIGHT_EM, Text, boxed, hit, shadow};
use crate::hud::tile_source;
use crate::input::detect::InputKind;
use crate::input::prompts::PromptSymbol;
use crate::journal::wrap_text;
use crate::map::{BubbleInfo, KeySample, Rect, here_text, place_bubble};
use crate::theme::{FontRole, faded, ink, rgba};
use crate::{
    DrawItem, Image, LineCap, Paint, PathCmd, PointF, RectF, Rgba, Shape, Stroke, TextureId,
};

/// The CSS sizes of `.map-bubble`, with larger texts than the JS UI: its texts were too
/// small to read on the Apple TV and on a laptop (the user, 2026-12-26).
const MAX_WIDTH: f32 = 340.0;
const PAD_TOP: f32 = 12.0;
const PAD_SIDE: f32 = 16.0;
const PAD_BOTTOM: f32 = 10.0;
/// The right padding with the close button (`:has(.map-bubble-close)`).
const PAD_RIGHT_CLOSE: f32 = 40.0;
const GAP: f32 = 7.0;
const FONT: f32 = 17.0;
const TEXT_LINE: f32 = 1.35;
const SAMPLE: f32 = 22.0;
const PICTURE: f32 = 32.0;
/// `.jr-bubble-who`: the face, the gap after it, and the name; `.jr-bubble-person`: the
/// gap over the line; `.jr-bubble-line`: the font size of the line.
const FACE: f32 = 26.0;
const WHO_GAP: f32 = 8.0;
const PERSON_GAP: f32 = 4.0;
/// The most lines of a quote: a longer quote ends with "…" (People has the whole talk).
const QUOTE_LINES: usize = 3;
const SMALL_GAP: f32 = 6.0;
const SMALL_FONT: f32 = 15.0;
const ITEM_FONT: f32 = 16.0;
const BUTTON_HEIGHT: f32 = 36.0;
const PROMPT_HEIGHT: f32 = 22.0;
/// `BUBBLE_TIP` of screen.js: the room of the chevron.
const TIP: f32 = 22.0;
const CLOSE_SIZE: f32 = 28.0;
const HOLOGRAM_CLOSE: f32 = 40.0;
/// The size of the quotes in the data holocron.
pub const HOLOGRAM_TEXT: f32 = 17.0;

/// What the bubble needs.
pub struct BubbleInput<'a> {
    pub info: &'a BubbleInfo,
    /// The name of the needed item.
    pub item_name: Option<&'a str>,
    /// The people that Indy talked to in the place, newest talk first.
    pub people: &'a [BubblePerson],
    /// The place is a teleport target of a teleport choice: the button is "Teleport here".
    pub teleport: bool,
    pub input: InputKind,
    pub prompts: &'a MapPrompts,
    /// The selected cell, in device px.
    pub anchor: RectF,
    /// The free room of the screen, in device px.
    pub bounds: RectF,
    /// The two pages of the book form, in device px, when the sheet is on the right page:
    /// the bubble can go at the left of the cell, with its tip on its right side.
    pub spread: Option<RectF>,
    /// The free width of the screen, in CSS px.
    pub room_css: f32,
    /// The size of the quotes in CSS px: the size of the People text.
    pub text_size: f32,
    pub look: &'a Look,
}

/// A person in the bubble: the face, the name and the last line that the person said.
pub struct BubblePerson {
    pub tile: Option<u16>,
    pub name: String,
    pub line: String,
}

/// The drawn bubble.
pub struct BubbleOut {
    pub items: Vec<DrawItem>,
    pub hits: Vec<HitRegion>,
    pub node: A11yNode,
}

/// One part of the bubble content, from top to bottom.
enum Row {
    Head,
    Item {
        tile: u16,
        name: String,
    },
    /// The person `index` of [`BubbleInput::people`] with the lines of the quote.
    Person {
        index: usize,
        quote: String,
        lines: usize,
    },
    Here,
    /// The button: "Read in People", or "Teleport here".
    Read(&'static str),
    Prompt,
}

/// The square close button of the data holocron is in the row of the head.
const fn close_in_head(input: &BubbleInput<'_>) -> bool {
    input.look.hologram && has_close_button(input.input)
}

/// The side of the picture of a person: as the picture of the item in the data holocron.
const fn face_side(look: &Look) -> f32 {
    if look.hologram { PICTURE } else { FACE }
}

fn row_height(row: &Row, input: &BubbleInput<'_>, k: f32) -> f32 {
    let css = match row {
        Row::Head if close_in_head(input) => HOLOGRAM_CLOSE,
        Row::Head => SAMPLE.max(FONT * LINE_HEIGHT_EM),
        Row::Item { .. } => PICTURE,
        #[expect(clippy::cast_precision_loss, reason = "a few lines")]
        Row::Person { lines, .. } => {
            face_side(input.look) + PERSON_GAP + *lines as f32 * input.text_size * TEXT_LINE
        }
        Row::Here => SMALL_FONT * LINE_HEIGHT_EM,
        Row::Read(_) => BUTTON_HEIGHT,
        Row::Prompt => 2.0 + PROMPT_HEIGHT,
    };
    css * k
}

/// The chevron of the bubble.
#[derive(Clone, Copy)]
enum Tail {
    /// Under the paper (or over it, `below`), `tip_x` from its left.
    Vertical { tip_x: f32, below: bool },
    /// At the right of the paper, `tip_y` from its top.
    Right { tip_y: f32 },
    /// No chevron: it cannot reach the cell (journal review 2).
    None,
}

/// `line` in quotes, in at most [`QUOTE_LINES`] lines of `width`: a longer line ends
/// with "…" after the last word that fits.
fn short_quote(
    line: &str,
    lines: &RichLines,
    width: f32,
    measure: &dyn crate::TextMeasure,
) -> String {
    let full = format!("\u{201C}{line}\u{201D}");
    let wrapped = wrap_text(&full, width, &lines.line, &lines.caps, measure);
    let Some(last) = wrapped
        .get(QUOTE_LINES - 1)
        .filter(|_| wrapped.len() > QUOTE_LINES)
    else {
        return full;
    };
    let mut kept = &full[..last.end];
    loop {
        let words = kept.trim_end_matches(|c: char| c.is_whitespace() || ",;:.".contains(c));
        let short = format!("{words}\u{2026}\u{201D}");
        match kept.rfind(char::is_whitespace) {
            Some(space) if lines.count(&short, width, measure) > QUOTE_LINES => {
                kept = &kept[..space];
            }
            _ => return short,
        }
    }
}

/// The nearest that the tip comes to a corner of the bubble, in CSS px.
const TIP_INSET: f32 = 18.0;

fn swapped(rect: RectF) -> RectF {
    RectF::new(rect.y, rect.x, rect.height, rect.width)
}

/// The paper of the bubble and its chevron: above or below the cell when the tip reaches
/// it there; else at the left of the cell over the two pages of the book; else with no
/// chevron (journal review 2).
fn bubble_place(input: &BubbleInput<'_>, width: f32, height: f32, k: f32) -> (RectF, Tail) {
    let to_rect = |rect: RectF| Rect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    };
    let (anchor, tip, margin) = (input.anchor, TIP * k, crate::map::BUBBLE_MARGIN * k);
    let place = place_bubble(
        to_rect(anchor),
        width,
        height,
        to_rect(input.bounds),
        tip,
        margin,
    );
    let paper = RectF::new(place.left, place.top, width, height);
    // The tip touches the cell when the bubble did not move to stay in the bounds.
    let tip_y = if place.below {
        place.top - tip
    } else {
        place.top + height + tip
    };
    let touch_y = anchor.y + anchor.height * if place.below { 0.8 } else { 0.2 };
    if (tip_y - touch_y).abs() < 0.5 {
        return (
            paper,
            Tail::Vertical {
                tip_x: place.tip_x,
                below: place.below,
            },
        );
    }
    if let Some(spread) = input.spread {
        let left = anchor.x + anchor.width * 0.2 - tip - width;
        let center_y = anchor.y + anchor.height / 2.0;
        let top = (center_y - height / 2.0)
            .max(spread.y + margin)
            .min(spread.y + spread.height - height - margin);
        let inset = TIP_INSET * k;
        if left >= spread.x + margin && center_y - top >= inset && top + height - center_y >= inset
        {
            return (
                RectF::new(left, top, width, height),
                Tail::Right {
                    tip_y: center_y - top,
                },
            );
        }
    }
    (paper, Tail::None)
}

/// The close button of the bubble shows for the mouse and touch; the prompt "Close" for
/// the keyboard and the gamepad.
const fn has_close_button(input: InputKind) -> bool {
    matches!(input, InputKind::Mouse | InputKind::Touch)
}

/// The symbols of a prompt of the bubble, or none.
fn prompt_symbols(symbol: Option<&PromptSymbol>) -> Vec<Symbol> {
    symbol.map_or_default(Ctx::prompt_symbols)
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass over the parts of the bubble keeps their order clear"
)]
#[must_use]
pub fn build(ctx: &Ctx<'_>, input: &BubbleInput<'_>) -> BubbleOut {
    let k = ctx.s;
    let info = input.info;
    let look = input.look;
    let close_button = has_close_button(input.input);
    let width_css = MAX_WIDTH.min(input.room_css - 32.0).max(120.0);
    let width = width_css * k;
    let pad_right = if close_button && !look.hologram {
        PAD_RIGHT_CLOSE
    } else {
        PAD_SIDE
    };
    let content = (width_css - PAD_SIDE - pad_right) * k;

    let mut rows = vec![Row::Head];
    if let Some(tile) = info.needed_item {
        rows.push(Row::Item {
            tile,
            name: input.item_name.unwrap_or_default().to_owned(),
        });
    }
    let quote_lines = RichLines {
        line: ctx.style(FontRole::Paper, input.text_size),
        caps: ctx.style(FontRole::PaperBold, input.text_size),
        line_height: input.text_size * TEXT_LINE * k,
        look: *look,
    };
    for (index, person) in input.people.iter().enumerate() {
        let quote = short_quote(&person.line, &quote_lines, content, ctx.painter);
        rows.push(Row::Person {
            index,
            lines: quote_lines.count(&quote, content, ctx.painter),
            quote,
        });
    }
    if info.here {
        rows.push(Row::Here);
    }
    if input.teleport {
        rows.push(Row::Read(da_i18n::text("journal-teleport-here")));
    } else if !input.people.is_empty() {
        rows.push(Row::Read(da_i18n::text("journal-read-in-people")));
    }
    let close_prompt = prompt_symbols(input.prompts.details.as_ref());
    let show_prompt = !close_button && !close_prompt.is_empty();
    let prompt_w = prompt_width(ctx, &close_prompt);
    // The Close prompt goes on the row of the button when it has room (W21).
    let inline_prompt = show_prompt
        && rows.iter().any(|row| match row {
            Row::Read(words) => {
                let symbols = prompt_symbols(input.prompts.read.as_ref());
                read_button_width(ctx, &symbols, words, content) + INLINE_GAP * k + prompt_w
                    <= content
            }
            _ => false,
        });
    if show_prompt && !inline_prompt {
        rows.push(Row::Prompt);
    }
    #[expect(clippy::cast_precision_loss, reason = "a few rows")]
    let gaps = rows.len().saturating_sub(1) as f32 * GAP * k;
    let height = (PAD_TOP + PAD_BOTTOM) * k
        + gaps
        + rows
            .iter()
            .map(|row| row_height(row, input, k))
            .sum::<f32>();

    let (paper_rect, tail) = bubble_place(input, width, height, k);
    let mut items = if look.hologram {
        card(paper_rect, tail, k)
    } else {
        paper(ctx, paper_rect, tail)
    };

    let left = paper_rect.x + PAD_SIDE * k;
    let mut y = paper_rect.y + PAD_TOP * k;
    let mut hits = vec![hit(ids::BUBBLE, paper_rect, 5, None)];
    let mut children = Vec::new();
    for row in &rows {
        let h = row_height(row, input, k);
        let mid = y + h / 2.0;
        match row {
            Row::Head => {
                let sample = RectF::new(left, mid - SAMPLE * k / 2.0, SAMPLE * k, SAMPLE * k);
                draw_sample(&mut items, &KeySample::Cell(info.view), sample, ctx);
                let (role, color) = if look.hologram {
                    (FontRole::UiBold, look.mention.letters)
                } else {
                    (FontRole::Item, look.head)
                };
                let close_room = if close_in_head(input) {
                    HOLOGRAM_CLOSE
                } else {
                    0.0
                };
                let title = Text::new(ctx, &info.title, role, FONT, color)
                    .max(content - (SAMPLE + 10.0 + close_room) * k);
                items.push(ctx.text(left + (SAMPLE + 10.0) * k, mid, title));
                let mut heading = A11yNode::new(ids::BUBBLE_TITLE, A11yRole::Heading)
                    .with_name(info.title.as_str());
                heading.live = Some(A11yLive::Polite);
                children.push(heading);
            }
            Row::Item { tile, name } => {
                let mut x = left;
                items.push(tile_image(
                    *tile,
                    RectF::new(x, mid - PICTURE * k / 2.0, PICTURE * k, PICTURE * k),
                ));
                x += (PICTURE + if look.hologram { WHO_GAP } else { SMALL_GAP }) * k;
                let name_text =
                    Text::new(ctx, name, FontRole::Item, ITEM_FONT, look.mention.letters)
                        .max((left + content - x).max(0.0));
                items.push(ctx.text(x, mid, name_text));
                children.push(
                    A11yNode::new(ids::BUBBLE_TEXT, A11yRole::Label).with_name(name.as_str()),
                );
            }
            Row::Person { index, quote, .. } => {
                let person = &input.people[*index];
                let side = face_side(look);
                let who = RectF::new(left, y, side * k, side * k);
                face(&mut items, ctx, person.tile, who, !look.hologram, look);
                let (role, color) = if look.hologram {
                    (FontRole::Item, look.head)
                } else {
                    (FontRole::Ui, look.body)
                };
                let name = Text::new(ctx, &person.name, role, SMALL_FONT, color)
                    .max(content - (side + WHO_GAP) * k);
                items.push(ctx.text(who.x + who.width + WHO_GAP * k, who.center().y, name));
                let top = who.y + who.height + PERSON_GAP * k;
                rich_text(
                    &mut items,
                    quote,
                    left,
                    top,
                    content,
                    &quote_lines,
                    ctx.painter,
                );
                if *index + 1 == input.people.len() {
                    let words: Vec<String> = input
                        .people
                        .iter()
                        .map(|person| format!("{}: \u{201C}{}\u{201D}", person.name, person.line))
                        .collect();
                    children.push(
                        A11yNode::new(ids::BUBBLE_PEOPLE, A11yRole::Label)
                            .with_name(words.join(". ")),
                    );
                }
            }
            Row::Here => {
                let here = Text::new(ctx, here_text(), FontRole::Ui, SMALL_FONT, look.note);
                items.push(ctx.text(left, mid, here));
                children
                    .push(A11yNode::new(ids::BUBBLE_HERE, A11yRole::Label).with_name(here_text()));
            }
            Row::Read(words) => {
                let symbols = if close_button {
                    Vec::new()
                } else {
                    prompt_symbols(input.prompts.read.as_ref())
                };
                let label = Text {
                    color: look.body,
                    ..read_label(ctx, words)
                };
                let button_w = read_button_width(ctx, &symbols, words, content);
                let button = RectF::new(left, y, button_w, h);
                let (radius, fill, border) = button_colors(look, 8.0, 0.55);
                items.extend(boxed(
                    button,
                    radius * k,
                    Paint::Solid(fill),
                    Some((k, border)),
                ));
                let mut x = left + 14.0 * k;
                if !symbols.is_empty() {
                    x = ctx.symbols(&mut items, &symbols, x, mid, 3.0) + 8.0 * k;
                }
                items.push(ctx.text(x, mid, label.max(button.x + button.width - x)));
                if inline_prompt {
                    close_prompt_at(
                        &mut items,
                        ctx,
                        (&close_prompt, look),
                        button.x + button.width + INLINE_GAP * k,
                        mid,
                    );
                }
                hits.push(hit(ids::READ, button, 6, Some(1)));
                let mut node = A11yNode::new(ids::READ, A11yRole::Button)
                    .with_name(*words)
                    .with_bounds(button.round_out());
                node.focusable = true;
                node.clickable = true;
                children.push(node);
            }
            Row::Prompt => {
                close_prompt_at(&mut items, ctx, (&close_prompt, look), left, mid + k);
            }
        }
        y += h + GAP * k;
    }
    if close_button {
        let (side, margin) = if look.hologram {
            (HOLOGRAM_CLOSE * k, PAD_TOP * k)
        } else {
            (CLOSE_SIZE * k, 8.0 * k)
        };
        let close = RectF::new(
            paper_rect.x + width - margin - side,
            paper_rect.y + margin,
            side,
            side,
        );
        let (radius, fill, border) = button_colors(look, CLOSE_SIZE / 2.0, 0.5);
        items.extend(boxed(
            close,
            radius * k,
            Paint::Solid(fill),
            Some((k, border)),
        ));
        let c = close.center();
        let half = if look.hologram { 6.0 } else { 4.0 } * k;
        let line = if look.hologram { 2.0 } else { 2.6 } * k;
        items.push(DrawItem::Stroke {
            shape: Shape::Path(vec![
                PathCmd::MoveTo(PointF::new(c.x - half, c.y - half)),
                PathCmd::LineTo(PointF::new(c.x + half, c.y + half)),
                PathCmd::MoveTo(PointF::new(c.x + half, c.y - half)),
                PathCmd::LineTo(PointF::new(c.x - half, c.y + half)),
            ]),
            stroke: Stroke {
                cap: LineCap::Round,
                ..Stroke::new(line, Paint::Solid(look.body))
            },
        });
        hits.push(hit(ids::BUBBLE_CLOSE, close, 6, Some(2)));
        let mut node = A11yNode::new(ids::BUBBLE_CLOSE, A11yRole::Button)
            .with_name(da_i18n::text("journal-close-details"))
            .with_bounds(close.round_out());
        node.focusable = true;
        node.clickable = true;
        children.push(node);
    }
    let mut node = A11yNode::new(ids::BUBBLE, A11yRole::Group)
        .with_name(info.title.as_str())
        .with_bounds(paper_rect.round_out())
        .with_children(children);
    node.live = Some(A11yLive::Polite);
    BubbleOut { items, hits, node }
}

/// The radius (CSS px), the fill and the border of a button of the bubble: `radius` and a line
/// with the alpha `line` on paper.
fn button_colors(look: &Look, radius: f32, line: f32) -> (f32, Rgba, Rgba) {
    if look.hologram {
        (
            crate::hologram::RADIUS,
            look.button.fill,
            look.button.border,
        )
    } else {
        (radius, rgba(255, 250, 230, 0.35), faded(look.line, line))
    }
}

/// The torn paper of the bubble on `rect` with its chevron.
fn paper(ctx: &Ctx<'_>, rect: RectF, tail: Tail) -> Vec<DrawItem> {
    let k = ctx.s;
    let mut items = Vec::new();
    // The paper and the chevron are one shape: one outline, one paper fill.
    let points = match tail {
        Tail::Vertical { tip_x, below } => paper_with_tail(ctx.skin(), rect, tip_x, below, k),
        // The chevron of a bubble above, on the paper with x and y swapped: its right side.
        Tail::Right { tip_y } => paper_with_tail(ctx.skin(), swapped(rect), tip_y, false, k)
            .into_iter()
            .map(|point| PointF::new(point.y, point.x))
            .collect(),
        Tail::None => paper_outline(ctx.skin(), rect),
    };
    let cover = bounds_of(&points);
    let torn = Shape::Polygon(points);
    items.push(shadow(
        0x4D41_5200,
        torn.clone(),
        6.0 * k,
        20.0 * k,
        rgba(0, 0, 0, 0.4),
    ));
    items.push(DrawItem::Stroke {
        shape: torn.clone(),
        stroke: Stroke::new(2.0 * k, Paint::Solid(ink::INK)),
    });
    paper_fill_cover(&mut items, &torn, rect, cover, k);
    items
}

/// The card of light of the data holocron on `rect`, with the light from the place to it. It
/// is almost opaque: the picture of the page has no blur for the map behind the card.
fn card(rect: RectF, tail: Tail, k: f32) -> Vec<DrawItem> {
    /// A half of the width of the light at the place and at the card, in CSS px.
    const ENDS: (f32, f32) = (5.0, 70.0);
    let mut items = Vec::new();
    let tip = TIP * k;
    let ends = |narrow: bool| (if narrow { ENDS.0 } else { ENDS.1 }) * k;
    match tail {
        Tail::Vertical { tip_x, below } => {
            let x = rect.x + tip_x;
            let (base, end) = if below {
                (rect.y, rect.y - tip)
            } else {
                (rect.y + rect.height, rect.y + rect.height + tip)
            };
            let across = |half: f32, y: f32| {
                [x - half, x + half].map(|x| {
                    PointF::new(x.clamp(rect.x + 8.0 * k, rect.x + rect.width - 8.0 * k), y)
                })
            };
            items.push(beam(
                across(ends(true), end),
                across(ends(false), base),
                false,
            ));
        }
        Tail::Right { tip_y } => {
            let y = rect.y + tip_y;
            let right = rect.x + rect.width;
            let across = |half: f32, x: f32| {
                [y - half, y + half].map(|y| {
                    PointF::new(x, y.clamp(rect.y + 8.0 * k, rect.y + rect.height - 8.0 * k))
                })
            };
            items.push(beam(
                across(ends(true), right + tip),
                across(ends(false), right),
                false,
            ));
        }
        Tail::None => {}
    }
    let light = Light {
        fill: [rgba(8, 44, 98, 0.95), rgba(10, 58, 124, 0.96)],
        ..crate::hud::hologram::light()
    };
    window(&mut items, rect, &light, k);
    items
}

/// The space between the button and the Close prompt on one row.
const INLINE_GAP: f32 = 16.0;

/// The bold label of the Read button.
fn read_label<'a>(ctx: &Ctx<'_>, words: &'a str) -> Text<'a> {
    let label = Text::new(ctx, words, FontRole::Button, 13.0, ink::INK);
    Text {
        style: crate::TextStyle {
            weight: 700,
            ..label.style
        },
        ..label
    }
}

/// The width of the Read button with the prompt `symbols`, at most `content`.
fn read_button_width(ctx: &Ctx<'_>, symbols: &[Symbol], words: &str, content: f32) -> f32 {
    let k = ctx.s;
    let symbols_w = if symbols.is_empty() {
        0.0
    } else {
        ctx.symbols_width(symbols, 3.0) + 8.0 * k
    };
    (symbols_w + ctx.text_width(&read_label(ctx, words)) + 28.0 * k).min(content)
}

/// The words of the Close prompt.
fn close_words<'a>(ctx: &Ctx<'_>) -> Text<'a> {
    Text::new(
        ctx,
        da_i18n::text("dialog-close"),
        FontRole::Ui,
        14.0,
        ink::BUBBLE,
    )
}

/// The width of the Close prompt with `symbols`.
fn prompt_width(ctx: &Ctx<'_>, symbols: &[Symbol]) -> f32 {
    ctx.symbols_width(symbols, 3.0) + 6.0 * ctx.s + ctx.text_width(&close_words(ctx))
}

/// The Close prompt from `x`, centered on `mid`.
fn close_prompt_at(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    (symbols, look): (&[Symbol], &Look),
    x: f32,
    mid: f32,
) {
    let x = ctx.symbols(items, symbols, x, mid, 3.0) + 6.0 * ctx.s;
    let mut words = close_words(ctx);
    if look.hologram {
        words.color = look.body;
    }
    items.push(ctx.text(x, mid, words));
}

/// The item tile `tile` of the [`TextureId::Tiles`] atlas in `rect`.
fn tile_image(tile: u16, rect: RectF) -> DrawItem {
    DrawItem::Image(Image {
        texture: TextureId::Tiles,
        source: tile_source(tile),
        dest: rect.round_out(),
        rotation_deg: 0.0,
        opacity: 255,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FontFamily, TextMeasure, TextStyle};

    /// Each letter is half the font size wide.
    struct FixedWidth;

    impl TextMeasure for FixedWidth {
        fn width(&self, text: &str, style: &TextStyle) -> f32 {
            #[expect(clippy::cast_precision_loss, reason = "short test strings")]
            let letters = text.chars().count() as f32;
            letters * style.size_px * 0.5
        }
    }

    fn lines() -> RichLines {
        let line = TextStyle {
            family: FontFamily::Alegreya,
            weight: 400,
            size_px: 10.0,
            letter_spacing_em: 0.0,
        };
        RichLines {
            line,
            caps: line,
            line_height: 13.5,
            look: Look::paper(crate::journal::Form::Book),
        }
    }

    /// A quote of up to 3 lines stays whole; a longer one ends with "…" in 3 lines, after
    /// whole words of the line.
    #[test]
    fn a_long_quote_ends_with_an_ellipsis_in_three_lines() {
        let (lines, width) = (lines(), 100.0);
        assert_eq!(
            short_quote("Hola, Dr. Jones.", &lines, width, &FixedWidth),
            "\u{201C}Hola, Dr. Jones.\u{201D}"
        );
        let line = "Hace muchos años, cuando era joven, trabajé en unas excavaciones en el \
                    desierto. Encontramos un templo enterrado bajo la arena.";
        let short = short_quote(line, &lines, width, &FixedWidth);
        assert_eq!(lines.count(&short, width, &FixedWidth), QUOTE_LINES);
        assert!(short.ends_with("\u{2026}\u{201D}"), "{short}");
        let words = short
            .trim_start_matches('\u{201C}')
            .trim_end_matches("\u{2026}\u{201D}");
        assert!(line.starts_with(words), "{words}");
        assert!(
            line[words.len()..].starts_with([' ', ',']),
            "a whole word: {words}"
        );
    }
}
