//! The speech bubble: torn parchment over the play area, the chevron tip on the anchor pixel,
//! up to 7 lines that scroll with a fade, words in capitals on a gold band, one "Continue"
//! prompt, and a close button for the mouse and touch. Port of `parts/bubble.js` and its CSS.

use super::draw::{Ctx, LINE_HEIGHT_EM, Text, hit, outset, shadow};
use super::{BubbleState, HudOut, HudState, Symbol, part_id, widget_id};
use crate::a11y::{A11yLive, A11yNode, A11yRole};
use crate::hud_geometry::{
    BubbleRequest, Point, game_to_stage, place_bubble, scroll_from_lines, split_caps,
};
use crate::input::detect::InputKind;
use crate::input::symbols::MouseSymbol;
use crate::layout::Rect;
use crate::theme::{CAPS_BAND, FontRole, ink, paper, rgba};
use crate::{
    DrawItem, GradientStop, Paint, PointF, RectF, Rgba, Shape, Stroke, TextLine, TextSpan,
    TextStyle,
};

const MAX_LINES: usize = 7;
const LINE_HEIGHT: f32 = 1.4;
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

/// One line of the bubble: its spans, and the gap above it (a new paragraph).
struct Line {
    spans: Vec<TextSpan>,
    paragraph_start: bool,
}

/// The text in lines of at most `width`: paragraphs at the line ends of the text, words in
/// capitals in bold on the gold band.
fn wrap(ctx: &Ctx<'_>, text: &str, width: f32, regular: TextStyle, bold: TextStyle) -> Vec<Line> {
    let mut lines = Vec::new();
    for paragraph in text.lines().filter(|line| !line.trim().is_empty()) {
        // Words with their style; a word can have parts in two styles ("NAME's").
        let mut words: Vec<Vec<(String, bool)>> = vec![Vec::new()];
        for part in split_caps(paragraph) {
            for (index, piece) in part.text.split(' ').enumerate() {
                if index > 0 {
                    words.push(Vec::new());
                }
                if !piece.is_empty()
                    && let Some(word) = words.last_mut()
                {
                    word.push((piece.to_owned(), part.caps));
                }
            }
        }
        let word_width = |word: &[(String, bool)]| -> f32 {
            word.iter()
                .map(|(piece, caps)| ctx.width(piece, if *caps { &bold } else { &regular }))
                .sum()
        };
        let space = ctx.width(" ", &regular);
        let mut current: Vec<(String, bool)> = Vec::new();
        let mut used = 0.0;
        let mut first = true;
        for word in words.into_iter().filter(|word| !word.is_empty()) {
            let w = word_width(&word);
            if !current.is_empty() && used + space + w > width {
                lines.push(make_line(&current, first, regular, bold));
                first = false;
                current.clear();
                used = 0.0;
            }
            if !current.is_empty() {
                current.push((" ".to_owned(), false));
                used += space;
            }
            current.extend(word);
            used += w;
        }
        if !current.is_empty() {
            lines.push(make_line(&current, first, regular, bold));
        }
    }
    lines
}

fn make_line(
    pieces: &[(String, bool)],
    paragraph_start: bool,
    regular: TextStyle,
    bold: TextStyle,
) -> Line {
    let mut spans: Vec<TextSpan> = Vec::new();
    for (text, caps) in pieces {
        match spans.last_mut() {
            Some(span) if span.band.is_some() == *caps => span.text.push_str(text),
            _ => spans.push(TextSpan {
                text: text.clone(),
                style: if *caps { bold } else { regular },
                color: ink::INK,
                band: caps.then_some(CAPS_BAND),
            }),
        }
    }
    Line {
        spans,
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
    let k = ctx.dpr as f32;
    let width_css = MAX_WIDTH.min(play.w - 2.0 * EDGE);
    let font = if view.w >= LARGE_FONT_FROM_VIEW {
        17.0
    } else {
        15.0
    };
    let regular = FontRole::Paper.style(font, ctx.dpr);
    let bold = FontRole::PaperBold.style(font, ctx.dpr);
    let width = width_css as f32 * k;
    let text_width = width - (2.0 * PAD_SIDE + 8.0) * k;
    let lines = wrap(ctx, &bubble.text, text_width, regular, bold);
    out.bubble_lines = lines.len();
    let line_h = font * LINE_HEIGHT * k;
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
    let scroll = scroll_from_lines(
        bubble.scroll as f64,
        bubble.last_scroll as f64,
        f64::from(max_scroll),
    ) as f32;
    let height = (PAD_TOP + PROMPT_GAP + PROMPT_HEIGHT + PAD_BOTTOM) * k + box_h;
    let place = place_bubble(BubbleRequest {
        anchor: anchor(bubble, view),
        size: (width_css, f64::from(height / k)),
        bounds: Rect::new(play.x + EDGE, play.y.max(0.0), play.w - 2.0 * EDGE, play.h),
        chevron: CHEVRON,
        tip_inset: TIP_INSET,
        tip_from_left: TIP_FROM_LEFT,
    });
    let paper_rect = RectF::new(place.left as f32 * k, place.top as f32 * k, width, height);
    let mut items = Vec::new();
    // The paper and the chevron are one shape: one outline, one paper fill (answer A15b).
    let points = torn_with_tail(paper_rect, place.tip_x as f32 * k, place.below, k);
    let cover = bounds_of(&points);
    let paper = Shape::Polygon(points);
    torn_edge(&mut items, &paper, 0xB0_B1_00, k);
    paper_fill_cover(&mut items, &paper, paper_rect, cover, k);
    // The text, clipped to 7 lines.
    let text_box = RectF::new(
        paper_rect.x + PAD_SIDE * k,
        paper_rect.y + PAD_TOP * k,
        text_width,
        box_h,
    );
    items.push(DrawItem::PushClip(Shape::Rect(text_box)));
    let size = regular.size_px;
    for (line, top) in lines.iter().zip(&tops) {
        let y = text_box.y + top - scroll;
        if y + line_h < text_box.y || y > text_box.y + box_h {
            continue;
        }
        items.push(DrawItem::Text(TextLine {
            origin: PointF::new(text_box.x, y + (line_h - size * LINE_HEIGHT_EM) / 2.0),
            spans: line.spans.clone(),
            max_width: None,
        }));
    }
    items.push(DrawItem::PopClip);
    if scroll < max_scroll - 1.0 {
        let fade_h = 2.2 * size;
        let fade = RectF::new(
            text_box.x,
            text_box.y + box_h - fade_h,
            text_box.width,
            fade_h,
        );
        items.push(DrawItem::Fill {
            shape: Shape::Rect(fade),
            paint: Paint::Linear {
                start: PointF::new(fade.x, fade.y),
                end: PointF::new(fade.x, fade.y + fade.height),
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: Rgba { a: 0, ..paper::MAP },
                    },
                    GradientStop {
                        offset: 1.0,
                        color: paper::MAP,
                    },
                ],
            },
        });
    }
    if max_scroll > 0.0 {
        scroll_bar(&mut items, paper_rect, scroll, max_scroll, box_h, k);
    }
    let prompt_mid = text_box.y + box_h + (PROMPT_GAP + PROMPT_HEIGHT / 2.0) * k;
    prompt(
        &mut items,
        state,
        ctx,
        paper_rect.x + width - PAD_SIDE * k,
        prompt_mid,
    );
    // The close button "✕" at the top right corner, for the mouse and touch only: the
    // keyboard and the gamepad have the Continue prompt (answer A55).
    let close = has_close_button(state.input).then(|| {
        RectF::new(
            paper_rect.x + width - (8.0 + 24.0) * k,
            paper_rect.y + 6.0 * k,
            24.0 * k,
            24.0 * k,
        )
    });
    if let Some(close) = close {
        close_button(&mut items, state, close, k);
    }
    let bounds = outset(paper_rect, 40.0 * k);
    out.push_part(part_id::BUBBLE, bounds, items);
    out.hits
        .push(hit(widget_id::BUBBLE, paper_rect, 5, Some(1)));
    if let Some(close) = close {
        out.hits
            .push(hit(widget_id::BUBBLE_CLOSE, close, 6, Some(2)));
    }
    let mut text = A11yNode::new(widget_id::BUBBLE_TEXT, A11yRole::Status)
        .with_name(bubble.text.clone())
        .with_bounds(text_box.round_out());
    text.live = Some(A11yLive::Polite);
    text.scrollable = max_scroll > 0.0;
    let mut children = vec![
        text,
        A11yNode::new(widget_id::BUBBLE_CONTINUE, A11yRole::Button).with_name("Continue"),
    ];
    if let Some(close) = close {
        children.push(
            A11yNode::new(widget_id::BUBBLE_CLOSE, A11yRole::Button)
                .with_name("Close")
                .with_bounds(close.round_out()),
        );
    }
    // A modal dialog for screen readers (A16): they keep the reading in the bubble until it
    // closes. Only the accessibility tree changes: the game keys still go to the game, which
    // advances and closes the text.
    let node = A11yNode::new(widget_id::BUBBLE, A11yRole::Dialog)
        .with_name("Game text")
        .with_bounds(paper_rect.round_out())
        .with_children(children);
    out.a11y.push(node);
}

/// The ✕ of the bubble shows for the mouse and touch only.
const fn has_close_button(input: InputKind) -> bool {
    matches!(input, InputKind::Mouse | InputKind::Touch)
}

/// The round ✕ button in `close`, with a light disc under the pointer or the focus.
fn close_button(items: &mut Vec<DrawItem>, state: &HudState, close: RectF, k: f32) {
    if state.hover == Some(widget_id::BUBBLE_CLOSE) || state.focus == Some(widget_id::BUBBLE_CLOSE)
    {
        items.push(DrawItem::Fill {
            shape: Shape::Ellipse(close),
            paint: Paint::Solid(rgba(74, 53, 32, 0.15)),
        });
    }
    let cross = 4.5 * k;
    let c = close.center();
    items.push(DrawItem::Stroke {
        shape: Shape::Path(vec![
            crate::PathCmd::MoveTo(PointF::new(c.x - cross, c.y - cross)),
            crate::PathCmd::LineTo(PointF::new(c.x + cross, c.y + cross)),
            crate::PathCmd::MoveTo(PointF::new(c.x + cross, c.y - cross)),
            crate::PathCmd::LineTo(PointF::new(c.x - cross, c.y + cross)),
        ]),
        stroke: Stroke {
            cap: crate::LineCap::Round,
            ..Stroke::new(1.5 * k, Paint::Solid(ink::TEXT))
        },
    });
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

/// The torn paper of `.parchment` on `rect`, as one polygon.
pub(crate) fn torn_paper(rect: RectF) -> Vec<PointF> {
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

/// The outline of the torn paper with the chevron in it, as one polygon: the sides of the
/// chevron go from the place where they cross the torn edge to the tip. Without a crossing
/// (it cannot occur for the bubble sizes), the outline is the torn paper only.
pub(crate) fn torn_with_tail(paper_rect: RectF, tip_x: f32, below: bool, k: f32) -> Vec<PointF> {
    let torn = torn_paper(paper_rect);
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
fn bounds_of(points: &[PointF]) -> RectF {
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
fn paper_fill_cover(items: &mut Vec<DrawItem>, torn: &Shape, rect: RectF, cover: RectF, k: f32) {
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
    scroll: f32,
    max_scroll: f32,
    view: f32,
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
        paint: Paint::Solid(rgba(74, 53, 32, 0.18)),
    });
    items.push(DrawItem::Fill {
        shape: super::draw::round_rect(
            RectF::new(track.x, track.y + at, track.width, length),
            2.0 * k,
        ),
        paint: Paint::Solid(rgba(74, 53, 32, 0.6)),
    });
}

/// "Continue" with the symbol of the current input, at the right side.
fn prompt(items: &mut Vec<DrawItem>, state: &HudState, ctx: &Ctx<'_>, right: f32, mid: f32) {
    let symbols = match state.input {
        InputKind::Mouse => vec![Symbol::Mouse(MouseSymbol::Left)],
        InputKind::Touch => vec![Symbol::Tap {
            height: 18.0,
            dark: false,
        }],
        InputKind::Keyboard | InputKind::Gamepad => state
            .continue_prompt
            .as_ref()
            .map_or_else(Vec::new, Ctx::prompt_symbols),
    };
    let mut line = Text::new(ctx, "Continue", FontRole::Label, 13.0, ink::BUBBLE);
    line.style.letter_spacing_em = 0.08;
    let text_w = ctx.text_width(&line);
    let symbols_w = ctx.symbols_width(&symbols, 3.0);
    let gap = if symbols.is_empty() { 0.0 } else { ctx.px(8.0) };
    let left = right - text_w - gap - symbols_w;
    let after = ctx.symbols(items, &symbols, left, mid, 3.0);
    items.push(ctx.text(after + gap, mid, line));
}
