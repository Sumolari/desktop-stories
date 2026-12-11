//! The details bubble of the Map section: torn parchment in the speech bubble style (board
//! `MapFullDialog`), anchored to the selected cell, with the state title, the original text,
//! the needed item (kind 16), each person that Indy talked to in the place with the last
//! line of that person, "You are here.", "Read in People" and the close control of the
//! input. Port of `bubbleContent` and `showBubble` of the deleted
//! `web/ui/screens/map/screen.js`, of `bubble` of `web/ui/screens/journal/journal.js` and of
//! the `.map-bubble` and `.jr-bubble` rules (commit `43f7f98`).

use super::chart::draw_sample;
use super::map_input::MapPrompts;
use super::map_sheet::sheet_ids as ids;
use super::people::face;
use crate::a11y::{A11yLive, A11yNode, A11yRole};
use crate::hit::HitRegion;
use crate::hud::Symbol;
use crate::hud::bubble::{TORN, chevron_shape, paper_fill};
use crate::hud::draw::{Ctx, LINE_HEIGHT_EM, Text, boxed, hit, shadow};
use crate::hud::tile_source;
use crate::input::detect::InputKind;
use crate::input::prompts::PromptSymbol;
use crate::map::{BubbleInfo, HERE_TEXT, KeySample, Rect, place_bubble};
use crate::theme::{FontRole, ink, paper, rgba};
use crate::{
    DrawItem, FontFamily, Image, LineCap, Paint, PathCmd, PointF, RectF, Shape, Stroke, TextStyle,
    TextureId,
};

/// The CSS sizes of `.map-bubble`.
const MAX_WIDTH: f32 = 300.0;
const PAD_TOP: f32 = 12.0;
const PAD_SIDE: f32 = 16.0;
const PAD_BOTTOM: f32 = 10.0;
/// The right padding with the close button (`:has(.map-bubble-close)`).
const PAD_RIGHT_CLOSE: f32 = 40.0;
const GAP: f32 = 7.0;
const FONT: f32 = 15.0;
const TEXT_LINE: f32 = 1.35;
const SAMPLE: f32 = 22.0;
const PICTURE: f32 = 32.0;
/// `.jr-bubble-who`: the face, the gap after it, and the name; `.jr-bubble-person`: the
/// gap over the line; `.jr-bubble-line`: the font size of the line.
const FACE: f32 = 26.0;
const WHO_GAP: f32 = 8.0;
const PERSON_GAP: f32 = 4.0;
const LINE_FONT: f32 = 14.0;
const SMALL_GAP: f32 = 6.0;
const SMALL_FONT: f32 = 13.0;
const BUTTON_HEIGHT: f32 = 36.0;
const PROMPT_HEIGHT: f32 = 22.0;
/// `BUBBLE_TIP` of screen.js: the room of the chevron.
const TIP: f32 = 22.0;
const CLOSE_SIZE: f32 = 28.0;

/// What the bubble needs.
pub struct BubbleInput<'a> {
    pub info: &'a BubbleInfo,
    /// The name of the needed item.
    pub item_name: Option<&'a str>,
    /// The people that Indy talked to in the place, newest talk first.
    pub people: &'a [BubblePerson],
    pub input: InputKind,
    pub prompts: &'a MapPrompts,
    /// The selected cell, in device px.
    pub anchor: RectF,
    /// The free room of the screen, in device px.
    pub bounds: RectF,
    /// The free width of the screen, in CSS px.
    pub room_css: f32,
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
    Text(Vec<String>),
    Item {
        verb: String,
        tile: u16,
        name: String,
    },
    /// The person `index` of [`BubbleInput::people`] with the lines of the quote.
    Person {
        index: usize,
        lines: Vec<String>,
    },
    Here,
    Read,
    Prompt,
}

/// The words of `text` in lines of at most `width` device px.
fn wrap(ctx: &Ctx<'_>, text: &str, style: &crate::TextStyle, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || ctx.width(&candidate, style) <= width {
            line = candidate;
        } else {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn row_height(row: &Row, k: f32) -> f32 {
    let css = match row {
        Row::Head => SAMPLE.max(FONT * LINE_HEIGHT_EM),
        #[expect(clippy::cast_precision_loss, reason = "a few lines")]
        Row::Text(lines) => lines.len() as f32 * FONT * TEXT_LINE,
        Row::Item { .. } => PICTURE,
        #[expect(clippy::cast_precision_loss, reason = "a few lines")]
        Row::Person { lines, .. } => FACE + PERSON_GAP + lines.len() as f32 * LINE_FONT * TEXT_LINE,
        Row::Here => SMALL_FONT * LINE_HEIGHT_EM,
        Row::Read => BUTTON_HEIGHT,
        Row::Prompt => 2.0 + PROMPT_HEIGHT,
    };
    css * k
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
    let close_button = has_close_button(input.input);
    let width_css = MAX_WIDTH.min(input.room_css - 32.0).max(120.0);
    let width = width_css * k;
    let pad_right = if close_button {
        PAD_RIGHT_CLOSE
    } else {
        PAD_SIDE
    };
    let content = (width_css - PAD_SIDE - pad_right) * k;
    // `.jr-bubble-status`: italic paper text (A47).
    let text_style = TextStyle {
        family: FontFamily::AlegreyaItalic,
        ..FontRole::Paper.style(FONT, ctx.dpr)
    };

    let mut rows = vec![Row::Head];
    if let Some(tile) = info.needed_item {
        rows.push(Row::Item {
            verb: info.verb.clone().unwrap_or_default(),
            tile,
            name: input.item_name.unwrap_or_default().to_owned(),
        });
    } else if let Some(words) = &info.text {
        rows.push(Row::Text(wrap(ctx, words, &text_style, content)));
    }
    let line_style = FontRole::Paper.style(LINE_FONT, ctx.dpr);
    for (index, person) in input.people.iter().enumerate() {
        let quote = format!("\u{201C}{}\u{201D}", person.line);
        rows.push(Row::Person {
            index,
            lines: wrap(ctx, &quote, &line_style, content),
        });
    }
    if info.here {
        rows.push(Row::Here);
    }
    if !input.people.is_empty() {
        rows.push(Row::Read);
    }
    let close_prompt = prompt_symbols(input.prompts.details.as_ref());
    if !close_button && !close_prompt.is_empty() {
        rows.push(Row::Prompt);
    }
    #[expect(clippy::cast_precision_loss, reason = "a few rows")]
    let gaps = rows.len().saturating_sub(1) as f32 * GAP * k;
    let height =
        (PAD_TOP + PAD_BOTTOM) * k + gaps + rows.iter().map(|row| row_height(row, k)).sum::<f32>();

    let to_rect = |rect: RectF| Rect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    };
    let place = place_bubble(
        to_rect(input.anchor),
        width,
        height,
        to_rect(input.bounds),
        TIP * k,
        crate::map::BUBBLE_MARGIN * k,
    );
    let paper_rect = RectF::new(place.left, place.top, width, height);
    let mut items = Vec::new();
    let chevron = chevron_shape(paper_rect, place.tip_x, place.below, k);
    let torn = Shape::Polygon(
        TORN.iter()
            .map(|&(x, y)| PointF::new(paper_rect.x + x * width, paper_rect.y + y * height))
            .collect(),
    );
    items.push(shadow(
        0x4D41_5200,
        torn.clone(),
        6.0 * k,
        20.0 * k,
        rgba(0, 0, 0, 0.4),
    ));
    let outline = Stroke::new(2.0 * k, Paint::Solid(ink::INK));
    items.push(DrawItem::Stroke {
        shape: chevron.clone(),
        stroke: outline.clone(),
    });
    items.push(DrawItem::Fill {
        shape: chevron,
        paint: Paint::Solid(paper::CHEVRON),
    });
    items.push(DrawItem::Stroke {
        shape: torn.clone(),
        stroke: outline,
    });
    paper_fill(&mut items, &torn, paper_rect, k);

    let left = paper_rect.x + PAD_SIDE * k;
    let mut y = paper_rect.y + PAD_TOP * k;
    let mut hits = vec![hit(ids::BUBBLE, paper_rect, 5, None)];
    let mut children = Vec::new();
    for row in &rows {
        let h = row_height(row, k);
        let mid = y + h / 2.0;
        match row {
            Row::Head => {
                let sample = RectF::new(left, mid - SAMPLE * k / 2.0, SAMPLE * k, SAMPLE * k);
                draw_sample(&mut items, &KeySample::Cell(info.view), sample, ctx);
                let title = Text::new(ctx, info.title, FontRole::Item, FONT, ink::RUST)
                    .max(content - (SAMPLE + 10.0) * k);
                items.push(ctx.text(left + (SAMPLE + 10.0) * k, mid, title));
                let mut heading =
                    A11yNode::new(ids::BUBBLE_TITLE, A11yRole::Heading).with_name(info.title);
                heading.live = Some(A11yLive::Polite);
                children.push(heading);
            }
            Row::Text(lines) => {
                let line_h = FONT * TEXT_LINE * k;
                for (index, line) in lines.iter().enumerate() {
                    #[expect(clippy::cast_precision_loss, reason = "a few lines")]
                    let line_mid = y + line_h * (index as f32 + 0.5);
                    let words = Text {
                        style: text_style,
                        ..Text::new(ctx, line, FontRole::Paper, FONT, ink::INK)
                    };
                    items.push(ctx.text(left, line_mid, words));
                }
                if let Some(words) = &info.text {
                    children.push(
                        A11yNode::new(ids::BUBBLE_TEXT, A11yRole::Label).with_name(words.clone()),
                    );
                }
            }
            Row::Item { verb, tile, name } => {
                let verb_text = Text {
                    style: text_style,
                    ..Text::new(ctx, verb, FontRole::Paper, FONT, ink::INK)
                };
                items.push(ctx.text(left, mid, verb_text));
                let mut x = left;
                if !verb.is_empty() {
                    x += ctx.text_width(&verb_text) + SMALL_GAP * k;
                }
                items.push(tile_image(
                    *tile,
                    RectF::new(x, mid - PICTURE * k / 2.0, PICTURE * k, PICTURE * k),
                ));
                x += (PICTURE + SMALL_GAP) * k;
                let name_text = Text::new(ctx, name, FontRole::Item, 14.0, ink::INK)
                    .max((left + content - x).max(0.0));
                items.push(ctx.text(x, mid, name_text));
                children.push(
                    A11yNode::new(ids::BUBBLE_TEXT, A11yRole::Label)
                        .with_name(format!("{verb} {name}").trim().to_owned()),
                );
            }
            Row::Person { index, lines } => {
                let person = &input.people[*index];
                let who = RectF::new(left, y, FACE * k, FACE * k);
                face(&mut items, ctx, person.tile, who, true);
                let name = Text::new(ctx, &person.name, FontRole::Ui, SMALL_FONT, ink::INK)
                    .max(content - (FACE + WHO_GAP) * k);
                items.push(ctx.text(who.x + who.width + WHO_GAP * k, who.center().y, name));
                let line_h = LINE_FONT * TEXT_LINE * k;
                let top = who.y + who.height + PERSON_GAP * k;
                for (row, line) in lines.iter().enumerate() {
                    #[expect(clippy::cast_precision_loss, reason = "a few lines")]
                    let line_mid = top + line_h * (row as f32 + 0.5);
                    let words = Text {
                        style: line_style,
                        ..Text::new(ctx, line, FontRole::Paper, LINE_FONT, ink::INK)
                    };
                    items.push(ctx.text(left, line_mid, words));
                }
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
                let here = Text::new(ctx, HERE_TEXT, FontRole::Ui, SMALL_FONT, ink::TEXT);
                items.push(ctx.text(left, mid, here));
                children
                    .push(A11yNode::new(ids::BUBBLE_HERE, A11yRole::Label).with_name(HERE_TEXT));
            }
            Row::Read => {
                let symbols = if close_button {
                    Vec::new()
                } else {
                    prompt_symbols(input.prompts.read.as_ref())
                };
                let label = Text::new(ctx, "Read in People", FontRole::Button, 13.0, ink::INK);
                let label = Text {
                    style: crate::TextStyle {
                        weight: 700,
                        ..label.style
                    },
                    ..label
                };
                let symbols_w = if symbols.is_empty() {
                    0.0
                } else {
                    ctx.symbols_width(&symbols, 3.0) + 8.0 * k
                };
                let button_w = (symbols_w + ctx.text_width(&label) + 28.0 * k).min(content);
                let button = RectF::new(left, y, button_w, h);
                items.extend(boxed(
                    button,
                    8.0 * k,
                    Paint::Solid(rgba(255, 250, 230, 0.35)),
                    Some((k, rgba(74, 53, 32, 0.55))),
                ));
                let mut x = left + 14.0 * k;
                if !symbols.is_empty() {
                    x = ctx.symbols(&mut items, &symbols, x, mid, 3.0) + 8.0 * k;
                }
                items.push(ctx.text(x, mid, label.max(button.x + button.width - x)));
                hits.push(hit(ids::READ, button, 6, Some(1)));
                let mut node = A11yNode::new(ids::READ, A11yRole::Button)
                    .with_name("Read in People")
                    .with_bounds(button.round_out());
                node.focusable = true;
                node.clickable = true;
                children.push(node);
            }
            Row::Prompt => {
                let prompt_mid = mid + k;
                let x = ctx.symbols(&mut items, &close_prompt, left, prompt_mid, 3.0) + 6.0 * k;
                let words = Text::new(ctx, "Close", FontRole::Ui, 14.0, ink::BUBBLE);
                items.push(ctx.text(x, prompt_mid, words));
            }
        }
        y += h + GAP * k;
    }
    if close_button {
        let close = RectF::new(
            paper_rect.x + width - (8.0 + CLOSE_SIZE) * k,
            paper_rect.y + 8.0 * k,
            CLOSE_SIZE * k,
            CLOSE_SIZE * k,
        );
        items.extend(boxed(
            close,
            CLOSE_SIZE / 2.0 * k,
            Paint::Solid(rgba(255, 250, 230, 0.35)),
            Some((k, rgba(74, 53, 32, 0.5))),
        ));
        let c = close.center();
        let half = 4.0 * k;
        items.push(DrawItem::Stroke {
            shape: Shape::Path(vec![
                PathCmd::MoveTo(PointF::new(c.x - half, c.y - half)),
                PathCmd::LineTo(PointF::new(c.x + half, c.y + half)),
                PathCmd::MoveTo(PointF::new(c.x + half, c.y - half)),
                PathCmd::LineTo(PointF::new(c.x - half, c.y + half)),
            ]),
            stroke: Stroke {
                cap: LineCap::Round,
                ..Stroke::new(2.6 * k, Paint::Solid(ink::INK))
            },
        });
        hits.push(hit(ids::BUBBLE_CLOSE, close, 6, Some(2)));
        let mut node = A11yNode::new(ids::BUBBLE_CLOSE, A11yRole::Button)
            .with_name("Close the details")
            .with_bounds(close.round_out());
        node.focusable = true;
        node.clickable = true;
        children.push(node);
    }
    let mut node = A11yNode::new(ids::BUBBLE, A11yRole::Group)
        .with_name(info.title)
        .with_bounds(paper_rect.round_out())
        .with_children(children);
    node.live = Some(A11yLive::Polite);
    BubbleOut { items, hits, node }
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
