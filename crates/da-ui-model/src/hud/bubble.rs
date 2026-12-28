//! The speech bubble: torn parchment over the play area with the chevron tip on the anchor pixel,
//! or a hologram ([`super::hologram`]), up to 7 lines that scroll with a fade, words in capitals on a gold band, one "Continue"
//! prompt. Port of `parts/bubble.js` and its CSS.

use super::draw::{Ctx, LINE_HEIGHT_EM, Text, hit, outset, shadow};
use super::{BubbleState, HudOut, HudState, Symbol, hologram, part_id, widget_id};
use crate::a11y::{A11yLive, A11yNode, A11yRole};
use crate::hud_geometry::{
    BubbleRequest, PLAY_AREA_PIXELS, Point, game_to_stage, place_bubble, scroll_from_lines,
    split_caps,
};
use crate::input::detect::InputKind;
use crate::input::symbols::MouseSymbol;
use crate::layout::Rect;
use crate::mention::{self, Mention, TextInk};
use crate::skin::Skin;
use crate::theme::{FontRole, ink, paper, rgba};
use crate::{
    DrawItem, Fade, GradientStop, Layer, Paint, PointF, RectF, Rgba, Shape, TextLine, TextSpan,
    TextStyle,
};

const MAX_LINES: usize = 7;
const CHEVRON: f64 = 22.0;
const TIP_INSET: f64 = 22.0;
const TIP_FROM_LEFT: f64 = 52.0;
const EDGE: f64 = 8.0;
const MAX_WIDTH: f64 = 330.0;
const LARGE_FONT_FROM_VIEW: f64 = 500.0;
const PAD_TOP: f32 = 18.0;
const PAD_SIDE: f32 = 22.0;
const PAD_BOTTOM: f32 = 14.0;
const PARAGRAPH_GAP: f32 = 8.0;
const PROMPT_GAP: f32 = 10.0;
const PROMPT_HEIGHT: f32 = 22.0;

/// `--paper-torn`: the torn sides, in parts of the width and height.
pub(crate) const TORN: [(f32, f32); 18] = [
    (0.01, 0.03),
    (0.18, 0.0),
    (0.37, 0.02),
    (0.58, 0.0),
    (0.79, 0.03),
    (0.99, 0.01),
    (1.0, 0.28),
    (0.98, 0.55),
    (1.0, 0.82),
    (0.97, 1.0),
    (0.74, 0.97),
    (0.51, 1.0),
    (0.30, 0.97),
    (0.09, 1.0),
    (0.0, 0.96),
    (0.02, 0.70),
    (0.0, 0.44),
    (0.02, 0.20),
];

/// The cut corners of the data card, in parts of its short side.
const CARD_CUT: f32 = 0.08;

/// The chevron (28 × 30 px), in parts of its box.
const CHEVRON_SHAPE: [(f32, f32); 7] = [
    (0.0, 0.0),
    (1.0, 0.0),
    (0.66, 0.38),
    (0.48, 0.70),
    (0.30, 1.0),
    (0.21, 0.64),
    (0.07, 0.30),
];

/// The look of the bubble in a skin.
struct Look {
    /// The CSS px of the text in a small and in a large play area.
    font: [f32; 2],
    /// The CSS weight of the text; `None`: the weight of [`FontRole::Paper`].
    weight: Option<u16>,
    line_height: f32,
    ink: TextInk,
    prompt: Rgba,
    /// The tip stays this far from the anchor, in game px: the anchor is the middle of the
    /// speaker, and the light of the hologram must not cover the face.
    speaker: f64,
    /// The card is dark, so the symbols need light lines.
    dark: bool,
    /// The track and the thumb.
    scroll_bar: (Rgba, Rgba),
}

impl Look {
    fn of(skin: Skin) -> Self {
        if skin == Skin::DeepSpace {
            return Self {
                font: [18.0, 20.0],
                weight: Some(500),
                line_height: 1.2,
                ink: hologram::text_ink(),
                prompt: hologram::PROMPT,
                speaker: 16.0,
                dark: true,
                scroll_bar: hologram::scroll_bar_colors(),
            };
        }
        Self {
            font: [15.0, 17.0],
            weight: None,
            line_height: 1.4,
            ink: TextInk::PAPER,
            prompt: ink::BUBBLE,
            speaker: 0.0,
            dark: false,
            scroll_bar: (rgba(74, 53, 32, 0.18), rgba(74, 53, 32, 0.6)),
        }
    }
}

/// One line of the bubble: its parts, and the gap above it (a new paragraph).
struct Line {
    parts: Vec<LinePart>,
    paragraph_start: bool,
}

/// A part of a line: text, or an item mention.
#[derive(Clone)]
enum LinePart {
    Text(TextSpan),
    Mention(Mention),
}

/// A piece of a word: plain text, a word in capitals, or an item mention.
#[derive(Clone, PartialEq, Eq)]
enum Piece {
    Plain(String),
    Caps(String),
    Mention(Mention),
}

/// The pieces of the words of `paragraph`, a text with marked mentions
/// ([`mention::mark`]). A word can have pieces in two styles ("NAME's", a mention and "?");
/// a mention is never split.
fn words_of(paragraph: &str) -> Vec<Vec<Piece>> {
    let mut words: Vec<Vec<Piece>> = vec![Vec::new()];
    let plain = |words: &mut Vec<Vec<Piece>>, text: &str| {
        for part in split_caps(text) {
            for (index, piece) in part.text.split(' ').enumerate() {
                if index > 0 {
                    words.push(Vec::new());
                }
                if !piece.is_empty()
                    && let Some(word) = words.last_mut()
                {
                    word.push(if part.caps {
                        Piece::Caps(piece.to_owned())
                    } else {
                        Piece::Plain(piece.to_owned())
                    });
                }
            }
        }
    };
    let mut at = 0;
    for (range, found) in mention::marked(paragraph) {
        plain(&mut words, &paragraph[at..range.start]);
        if let Some(word) = words.last_mut() {
            word.push(Piece::Mention(found));
        }
        at = range.end;
    }
    plain(&mut words, &paragraph[at..]);
    words.retain(|word| !word.is_empty());
    words
}

/// The text (with marked mentions) in lines of at most `width`: paragraphs at the line ends
/// of the text, words in capitals in bold on the gold band.
fn wrap(
    ctx: &Ctx<'_>,
    text: &str,
    width: f32,
    (regular, bold): (TextStyle, TextStyle),
    ink: TextInk,
) -> Vec<Line> {
    let mut lines = Vec::new();
    let piece_width = |piece: &Piece| match piece {
        Piece::Plain(text) => ctx.width(text, &regular),
        Piece::Caps(text) => ctx.width(text, &bold),
        Piece::Mention(mention) => mention.width(&regular, ctx.painter),
    };
    let space = ctx.width(" ", &regular);
    for paragraph in text.lines().filter(|line| !line.trim().is_empty()) {
        let mut current: Vec<Piece> = Vec::new();
        let mut used = 0.0;
        let mut first = true;
        for word in words_of(paragraph) {
            let w: f32 = word.iter().map(piece_width).sum();
            if !current.is_empty() && used + space + w > width {
                lines.push(make_line(&current, first, (regular, bold), ink));
                first = false;
                current.clear();
                used = 0.0;
            }
            if !current.is_empty() {
                current.push(Piece::Plain(" ".to_owned()));
                used += space;
            }
            current.extend(word);
            used += w;
        }
        if !current.is_empty() {
            lines.push(make_line(&current, first, (regular, bold), ink));
        }
    }
    lines
}

/// Draws `line` from `origin` (the text origin of its first part).
fn draw_line(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    line: &Line,
    origin: PointF,
    (regular, ink): (TextStyle, TextInk),
) {
    let mut x = origin.x;
    let mut spans: Vec<TextSpan> = Vec::new();
    let flush = |items: &mut Vec<DrawItem>, spans: &mut Vec<TextSpan>, x: &mut f32| {
        if spans.is_empty() {
            return;
        }
        let width: f32 = spans
            .iter()
            .map(|span| ctx.width(&span.text, &span.style))
            .sum();
        items.push(DrawItem::Text(TextLine {
            origin: PointF::new(*x, origin.y),
            spans: std::mem::take(spans),
            max_width: None,
        }));
        *x += width;
    };
    for part in &line.parts {
        match part {
            LinePart::Text(span) => spans.push(span.clone()),
            LinePart::Mention(mention) => {
                flush(items, &mut spans, &mut x);
                x += mention.draw(items, x, origin.y, (&regular, ink), ctx.painter);
            }
        }
    }
    flush(items, &mut spans, &mut x);
}

fn make_line(
    pieces: &[Piece],
    paragraph_start: bool,
    (regular, bold): (TextStyle, TextStyle),
    ink: TextInk,
) -> Line {
    let mut parts: Vec<LinePart> = Vec::new();
    for piece in pieces {
        let (text, caps) = match piece {
            Piece::Mention(mention) => {
                parts.push(LinePart::Mention(mention.clone()));
                continue;
            }
            Piece::Plain(text) => (text, false),
            Piece::Caps(text) => (text, true),
        };
        match parts.last_mut() {
            Some(LinePart::Text(span)) if span.band.is_some() == caps => span.text.push_str(text),
            _ => parts.push(LinePart::Text(TextSpan {
                text: text.clone(),
                style: if caps { bold } else { regular },
                color: ink.letters,
                band: caps.then_some(ink.band),
            })),
        }
    }
    Line {
        parts,
        paragraph_start,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass over the bubble, top to bottom"
)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "screen coordinates fit in f32"
)]
pub fn build(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let (Some(bubble), Some(play), Some(view)) =
        (&state.bubble, ctx.layout.rects.play, ctx.layout.rects.view)
    else {
        return;
    };
    // `k`: device px for each unit of size (the layout scale included, as the HUD parts);
    // `at`: device px for each CSS px of a place on the screen.
    let k = ctx.s;
    let at = ctx.dpr as f32;
    let z = ctx.layout.scale;
    let width_css = MAX_WIDTH.min((play.w - 2.0 * EDGE) / z);
    let look = Look::of(ctx.skin());
    let font = look.font[usize::from(view.w >= LARGE_FONT_FROM_VIEW)];
    let paper_style = FontRole::Paper.style(font, ctx.dpr * z);
    let regular = TextStyle {
        weight: look.weight.unwrap_or(paper_style.weight),
        ..paper_style
    };
    let bold = FontRole::PaperBold.style(font, ctx.dpr * z);
    let width = width_css as f32 * k;
    let text_width = width - (2.0 * PAD_SIDE + 8.0) * k;
    let lines = wrap(ctx, &bubble.text, text_width, (regular, bold), look.ink);
    out.bubble_lines = lines.len();
    let line_h = font * look.line_height * k;
    let gap = PARAGRAPH_GAP * k;
    let tops: Vec<f32> = lines
        .iter()
        .scan(0.0, |y, line| {
            if line.paragraph_start && *y > 0.0 {
                *y += gap;
            }
            let top = *y;
            *y += line_h;
            Some(top)
        })
        .collect();
    let content = tops.last().map_or(0.0, |top| top + line_h);
    #[expect(clippy::cast_precision_loss, reason = "7 lines")]
    let box_h = content.min(MAX_LINES as f32 * line_h);
    let max_scroll = content - box_h;
    #[expect(clippy::cast_precision_loss, reason = "a few lines")]
    if bubble.last_scroll > 0 && max_scroll > 0.0 {
        out.bubble_step = Some(max_scroll / bubble.last_scroll as f32);
    }
    #[expect(clippy::cast_precision_loss, reason = "a few lines")]
    let scroll = scroll_from_lines(
        bubble.scroll as f64,
        bubble.last_scroll as f64,
        f64::from(max_scroll),
    ) as f32;
    let height = (PAD_TOP + PROMPT_GAP + PROMPT_HEIGHT + PAD_BOTTOM) * k + box_h;
    let place = place_bubble(BubbleRequest {
        anchor: anchor(bubble, view),
        size: (width_css * z, f64::from(height / at)),
        bounds: Rect::new(play.x + EDGE, play.y.max(0.0), play.w - 2.0 * EDGE, play.h),
        chevron: CHEVRON * z + look.speaker * view.w / f64::from(PLAY_AREA_PIXELS),
        tip_inset: TIP_INSET * z,
        tip_from_left: TIP_FROM_LEFT * z,
    });
    let paper_rect = RectF::new(place.left as f32 * at, place.top as f32 * at, width, height);
    let tip_x = place.tip_x as f32 * at;
    let mut items = if ctx.skin() == Skin::DeepSpace {
        let reach = (CHEVRON * z) as f32 * at;
        let tip_y = if place.below {
            paper_rect.y - reach
        } else {
            paper_rect.y + height + reach
        };
        hologram::card(
            out,
            ctx,
            paper_rect,
            PointF::new(paper_rect.x + tip_x, tip_y),
        )
    } else {
        paper_card(ctx.skin(), paper_rect, tip_x, place.below, k)
    };
    // The text, clipped to 7 lines.
    let text_box = RectF::new(
        paper_rect.x + PAD_SIDE * k,
        paper_rect.y + PAD_TOP * k,
        text_width,
        box_h,
    );
    items.push(DrawItem::PushClip(Shape::Rect(text_box)));
    let size = regular.size_px;
    // The text fades out at an edge with more text past it: at the top after a scroll, at
    // the bottom while more text is below. The paper stays.
    let band = 2.2 * size;
    let top_band = if scroll > 1.0 { band } else { 0.0 };
    let bottom_band = if scroll < max_scroll - 1.0 { band } else { 0.0 };
    let fades = top_band > 0.0 || bottom_band > 0.0;
    if fades {
        items.push(DrawItem::PushLayer(Layer {
            opacity: u8::MAX,
            filter: None,
            cache: None,
            transform: None,
            fade: Some(Fade {
                top: text_box.y,
                bottom: text_box.y + box_h,
                top_band,
                bottom_band,
            }),
        }));
    }
    for (line, top) in lines.iter().zip(&tops) {
        let y = text_box.y + top - scroll;
        if y + line_h < text_box.y || y > text_box.y + box_h {
            continue;
        }
        let text_y = y + (line_h - size * LINE_HEIGHT_EM) / 2.0;
        draw_line(
            &mut items,
            ctx,
            line,
            PointF::new(text_box.x, text_y),
            (regular, look.ink),
        );
    }
    if fades {
        items.push(DrawItem::PopLayer);
    }
    items.push(DrawItem::PopClip);
    if max_scroll > 0.0 {
        scroll_bar(
            &mut items,
            paper_rect,
            (scroll, max_scroll, box_h),
            look.scroll_bar,
            k,
        );
    }
    let prompt_mid = text_box.y + box_h + (PROMPT_GAP + PROMPT_HEIGHT / 2.0) * k;
    prompt(
        &mut items,
        state,
        ctx,
        (paper_rect.x + width - PAD_SIDE * k, prompt_mid),
        &look,
    );
    let bounds = outset(paper_rect, 40.0 * k);
    out.push_part(part_id::BUBBLE, bounds, items);
    out.hits
        .push(hit(widget_id::BUBBLE, paper_rect, 5, Some(1)));
    let mut text = A11yNode::new(widget_id::BUBBLE_TEXT, A11yRole::Status)
        .with_name(mention::plain(&bubble.text))
        .with_bounds(text_box.round_out());
    text.live = Some(A11yLive::Polite);
    text.scrollable = max_scroll > 0.0;
    // No close button (W4): a click, a tap or the Continue prompt advances the text.
    let children = vec![
        text,
        A11yNode::new(widget_id::BUBBLE_CONTINUE, A11yRole::Button)
            .with_name(da_i18n::text("hud-continue")),
    ];
    // A modal dialog for screen readers (A16): they keep the reading in the bubble until it
    // closes. Only the accessibility tree changes: the game keys still go to the game, which
    // advances and closes the text.
    let node = A11yNode::new(widget_id::BUBBLE, A11yRole::Dialog)
        .with_name(da_i18n::text("hud-game-text"))
        .with_bounds(paper_rect.round_out())
        .with_children(children);
    out.a11y.push(node);
}

/// The torn paper with its chevron, as one shape: one outline, one paper fill (answer A15b).
fn paper_card(skin: Skin, rect: RectF, tip_x: f32, below: bool, k: f32) -> Vec<DrawItem> {
    let points = paper_with_tail(skin, rect, tip_x, below, k);
    let cover = bounds_of(&points);
    let paper = Shape::Polygon(points);
    let mut items = Vec::new();
    torn_edge(&mut items, &paper, 0xB0_B1_00, k);
    paper_fill_cover(&mut items, &paper, rect, cover, k);
    items
}

/// The anchor pixel of the core on the screen, in CSS px.
fn anchor(bubble: &BubbleState, view: Rect) -> Point {
    game_to_stage(f64::from(bubble.anchor_x), f64::from(bubble.anchor_y), view)
}

/// The chevron under the paper: its tip on the anchor; turned upside down below the anchor.
pub(crate) fn chevron_shape(paper_rect: RectF, tip_x: f32, below: bool, k: f32) -> Shape {
    let (w, h) = (28.0 * k, 30.0 * k);
    let left = paper_rect.x + tip_x - 8.0 * k;
    let points = CHEVRON_SHAPE.iter().map(|&(x, y)| {
        let px = left + x * w;
        if below {
            PointF::new(px, paper_rect.y + 8.0 * k - y * h)
        } else {
            PointF::new(px, paper_rect.y + paper_rect.height - 8.0 * k + y * h)
        }
    });
    Shape::Polygon(points.collect())
}

/// The outline of the paper on `rect`, as one polygon: the torn paper of `.parchment`, or a
/// data card with cut corners.
pub(crate) fn paper_outline(skin: Skin, rect: RectF) -> Vec<PointF> {
    if skin == Skin::DeepSpace {
        let cut = rect.width.min(rect.height) * CARD_CUT;
        let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
        return vec![
            PointF::new(rect.x + cut, rect.y),
            PointF::new(right - cut, rect.y),
            PointF::new(right, rect.y + cut),
            PointF::new(right, bottom - cut),
            PointF::new(right - cut, bottom),
            PointF::new(rect.x + cut, bottom),
            PointF::new(rect.x, bottom - cut),
            PointF::new(rect.x, rect.y + cut),
        ];
    }
    TORN.iter()
        .map(|&(x, y)| PointF::new(rect.x + x * rect.width, rect.y + y * rect.height))
        .collect()
}

/// The shadows under torn paper (the `filter` of `.speech-bubble`, answer A15): the CSS
/// chain `drop-shadow(1px 0 0 rgba(42, 29, 16, 0.7)) drop-shadow(0 -1px 0 …)
/// drop-shadow(-1.5px 0 0 var(--ink)) drop-shadow(0 1.5px 0 var(--ink))` makes an edge that is
/// light at the right and the top and dark at the left and the bottom; then
/// `drop-shadow(0 8px 14px rgba(0, 0, 0, 0.45))`. Each drop shadow of the chain is the shadow
/// of all that is before it, so each step copies all the earlier copies; a hard shadow of the
/// paper is the paper polygon moved. Draw the paper over the result.
pub(crate) fn torn_edge(items: &mut Vec<DrawItem>, paper: &Shape, cache: u64, k: f32) {
    items.push(shadow(
        cache,
        paper.clone(),
        8.0 * k,
        28.0 * k,
        rgba(0, 0, 0, 0.45),
    ));
    let Shape::Polygon(points) = paper else {
        return;
    };
    let brown = rgba(42, 29, 16, 1.0);
    let chain = [
        ((1.0, 0.0), brown, 0.7),
        ((0.0, -1.0), brown, 0.7),
        ((-1.5, 0.0), ink::INK, 1.0),
        ((0.0, 1.5), ink::INK, 1.0),
    ];
    // The copies under the paper, from the back; the paper is at (0, 0) with alpha 1.
    let mut copies: Vec<((f32, f32), Rgba, f32)> = Vec::new();
    for ((dx, dy), color, alpha) in chain {
        let mut shadows: Vec<((f32, f32), Rgba, f32)> = copies
            .iter()
            .chain(std::iter::once(&((0.0, 0.0), color, 1.0)))
            .map(|&((x, y), _, under)| ((x + dx, y + dy), color, alpha * under))
            .collect();
        shadows.append(&mut copies);
        copies = shadows;
    }
    for ((dx, dy), color, alpha) in copies {
        let moved = points
            .iter()
            .map(|point| PointF::new(point.x + dx * k, point.y + dy * k))
            .collect();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the alpha is in 0..=255"
        )]
        let a = (alpha * 255.0).round() as u8;
        items.push(DrawItem::Fill {
            shape: Shape::Polygon(moved),
            paint: Paint::Solid(Rgba { a, ..color }),
        });
    }
}

/// The outline of the paper with the chevron in it, as one polygon: the sides of the
/// chevron go from the place where they cross the torn edge to the tip. Without a crossing
/// (it cannot occur for the bubble sizes), the outline is the torn paper only.
pub(crate) fn paper_with_tail(
    skin: Skin,
    paper_rect: RectF,
    tip_x: f32,
    below: bool,
    k: f32,
) -> Vec<PointF> {
    let torn = paper_outline(skin, paper_rect);
    let Shape::Polygon(tail) = chevron_shape(paper_rect, tip_x, below, k) else {
        return torn;
    };
    // The sides from the base to the tip. The base is 8 px in the paper; a point far
    // inside the paper makes sure that each side crosses the torn edge.
    let inside = if below { 1.0 } else { -1.0 } * paper_rect.height / 2.0;
    let deep = |point: PointF| PointF::new(point.x, point.y + inside);
    let right = [deep(tail[1]), tail[1], tail[2], tail[3], tail[4]];
    let left = [deep(tail[0]), tail[0], tail[6], tail[5], tail[4]];
    let (Some(right_cross), Some(left_cross)) = (crossing(&torn, &right), crossing(&torn, &left))
    else {
        return torn;
    };
    // Walk the torn edge; at the first crossing go to the tip along that side and back
    // along the other side, then go on from the second crossing.
    let (first, first_side, second, second_side) = if right_cross.order() <= left_cross.order() {
        (right_cross, &right, left_cross, &left)
    } else {
        (left_cross, &left, right_cross, &right)
    };
    let mut points: Vec<PointF> = torn[..=first.edge].to_vec();
    points.push(first.point);
    points.extend_from_slice(&first_side[first.side + 1..]);
    points.extend(
        second_side[second.side + 1..second_side.len() - 1]
            .iter()
            .rev(),
    );
    points.push(second.point);
    points.extend_from_slice(&torn[second.edge + 1..]);
    points
}

/// Where a side of the chevron crosses the torn edge.
#[derive(Clone, Copy)]
struct Crossing {
    point: PointF,
    /// The torn edge from `torn[edge]` to the next point, and the place on it (0 to 1).
    edge: usize,
    along: f32,
    /// The segment of the side from `side[side]` to the next point.
    side: usize,
}

impl Crossing {
    fn order(self) -> (usize, f32) {
        (self.edge, self.along)
    }
}

fn crossing(polygon: &[PointF], side: &[PointF]) -> Option<Crossing> {
    for (s, pair) in side.windows(2).enumerate() {
        for edge in 0..polygon.len() {
            let a = polygon[edge];
            let b = polygon[(edge + 1) % polygon.len()];
            if let Some((point, along)) = segments_cross(a, b, pair[0], pair[1]) {
                return Some(Crossing {
                    point,
                    edge,
                    along,
                    side: s,
                });
            }
        }
    }
    None
}

/// The point where the segments `from`–`to` and `other_from`–`other_to` cross, and its place on
/// the first segment (0 to 1).
fn segments_cross(
    from: PointF,
    to: PointF,
    other_from: PointF,
    other_to: PointF,
) -> Option<(PointF, f32)> {
    let first = (to.x - from.x, to.y - from.y);
    let second = (other_to.x - other_from.x, other_to.y - other_from.y);
    let denominator = first.0 * second.1 - first.1 * second.0;
    if denominator.abs() < f32::EPSILON {
        return None;
    }
    let start = (other_from.x - from.x, other_from.y - from.y);
    let along = (start.0 * second.1 - start.1 * second.0) / denominator;
    let along_other = (start.0 * first.1 - start.1 * first.0) / denominator;
    ((0.0..=1.0).contains(&along) && (0.0..=1.0).contains(&along_other)).then(|| {
        (
            PointF::new(from.x + along * first.0, from.y + along * first.1),
            along,
        )
    })
}

/// The smallest rect around the points.
pub(crate) fn bounds_of(points: &[PointF]) -> RectF {
    let (mut left, mut top) = (f32::INFINITY, f32::INFINITY);
    let (mut right, mut bottom) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for point in points {
        left = left.min(point.x);
        top = top.min(point.y);
        right = right.max(point.x);
        bottom = bottom.max(point.y);
    }
    RectF::new(left, top, right - left, bottom - top)
}

/// `.bubble-paper`: the map paper with three soft spots, faint lines and an inner shadow.
pub(crate) fn paper_fill(items: &mut Vec<DrawItem>, torn: &Shape, rect: RectF, k: f32) {
    paper_fill_cover(items, torn, rect, rect, k);
}

/// [`paper_fill`] for a shape that goes out of `rect` (the chevron): the spots are placed
/// on `rect`, the lines fill `cover`.
pub(crate) fn paper_fill_cover(
    items: &mut Vec<DrawItem>,
    torn: &Shape,
    rect: RectF,
    cover: RectF,
    k: f32,
) {
    items.push(DrawItem::Fill {
        shape: torn.clone(),
        paint: Paint::Solid(paper::MAP),
    });
    items.push(DrawItem::PushClip(torn.clone()));
    let spots = [
        ((0.18, 0.25), 0.42, rgba(140, 98, 48, 0.28)),
        ((0.85, 0.80), 0.45, rgba(120, 80, 36, 0.32)),
        ((0.60, 0.10), 0.40, rgba(255, 250, 230, 0.5)),
    ];
    for ((cx, cy), reach, color) in spots {
        let center = PointF::new(rect.x + cx * rect.width, rect.y + cy * rect.height);
        items.push(DrawItem::Fill {
            shape: Shape::Rect(cover),
            paint: Paint::Radial {
                center,
                radius: reach * rect.width.max(rect.height),
                stops: vec![
                    GradientStop { offset: 0.0, color },
                    GradientStop {
                        offset: 1.0,
                        color: Rgba { a: 0, ..color },
                    },
                ],
            },
        });
    }
    items.push(DrawItem::Fill {
        shape: Shape::Rect(cover),
        paint: Paint::Lines(crate::LinePattern {
            angle_deg: 0.0,
            period_px: 4.0 * k,
            line_px: k,
            color: rgba(90, 60, 30, 0.05),
            background: None,
        }),
    });
    items.push(DrawItem::PopClip);
    items.push(DrawItem::Shadow(crate::Shadow {
        cache: crate::CacheKey(0xB0_B1_01),
        shape: torn.clone(),
        offset: PointF::new(0.0, 0.0),
        blur_px: 22.0 * k,
        spread_px: 0.0,
        color: rgba(92, 60, 26, 0.55),
        inset: true,
    }));
}

fn scroll_bar(
    items: &mut Vec<DrawItem>,
    rect: RectF,
    (scroll, max_scroll, view): (f32, f32, f32),
    (track_color, thumb_color): (Rgba, Rgba),
    k: f32,
) {
    let track = RectF::new(
        rect.x + rect.width - 16.0 * k,
        rect.y + 18.0 * k,
        4.0 * k,
        rect.height - 66.0 * k,
    );
    let content = view + max_scroll;
    let length = track.height * view / content;
    let at = (track.height - length) * scroll / max_scroll;
    items.push(DrawItem::Fill {
        shape: super::draw::round_rect(track, 2.0 * k),
        paint: Paint::Solid(track_color),
    });
    items.push(DrawItem::Fill {
        shape: super::draw::round_rect(
            RectF::new(track.x, track.y + at, track.width, length),
            2.0 * k,
        ),
        paint: Paint::Solid(thumb_color),
    });
}

/// "Continue" with the symbol of the current input, at the right side.
fn prompt(
    items: &mut Vec<DrawItem>,
    state: &HudState,
    ctx: &Ctx<'_>,
    (right, mid): (f32, f32),
    look: &Look,
) {
    let symbols = match state.input {
        InputKind::Mouse => vec![Symbol::Mouse(MouseSymbol::Left)],
        InputKind::Touch => vec![Symbol::Tap {
            height: 18.0,
            dark: look.dark,
        }],
        InputKind::Keyboard | InputKind::Gamepad => state
            .continue_prompt
            .as_ref()
            .map_or_else(Vec::new, Ctx::prompt_symbols),
    };
    let mut line = Text::new(
        ctx,
        da_i18n::text("hud-continue"),
        FontRole::Label,
        13.0,
        look.prompt,
    );
    line.style.letter_spacing_em = 0.08;
    let text_w = ctx.text_width(&line);
    let symbols_w = ctx.symbols_width(&symbols, 3.0);
    let gap = if symbols.is_empty() { 0.0 } else { ctx.px(8.0) };
    let left = right - text_w - gap - symbols_w;
    let after = ctx.symbols(items, &symbols, left, mid, 3.0);
    items.push(ctx.text(after + gap, mid, line));
}
