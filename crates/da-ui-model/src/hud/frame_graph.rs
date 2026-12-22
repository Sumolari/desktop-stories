//! The frame graph of debug mode ([`da_frontend::Toggle::FrameStats`]): one bar for each of
//! the last [`FRAMES`] times between two frames, with lines at 60 and 30 frames per second,
//! and the frame rates at its right. It takes the place of the controls legend, or of the
//! walk hint in the layouts with no legend. The item hint shows the game place
//! ([`FrameGraph::place_text`]).

use da_frontend::{FrameRates, GamePlace, Play};

use super::draw::{Ctx, Text, boxed, outset};
use super::{HudOut, HudState, part_id, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::layout::Part as Region;
use crate::theme::{FontRole, done, faded, ink, panel, rgba, text};
use crate::{DrawItem, FontFamily, Paint, RectF, Shape, TextStyle};

/// The number of frames that the graph shows.
pub const FRAMES: usize = 120;
/// The frame time at the top of the graph, in ms. A longer frame fills the height.
const TOP_MS: f32 = 40.0;
/// The lines of the graph: 60 and 30 frames per second, in ms.
const LINE_60_FPS: f32 = 1000.0 / 60.0;
const LINE_30_FPS: f32 = 1000.0 / 30.0;
/// A frame longer than this many times the median frame shows in the slow color.
const SLOW_FACTOR: f32 = 1.5;
/// In a region higher than this (CSS px), the graph takes only [`BOX_HEIGHT`] at its bottom.
const MAX_HEIGHT: f32 = 90.0;
const BOX_HEIGHT: f32 = 64.0;
/// The highest bars, in CSS px.
const MAX_BAR_HEIGHT: f32 = 48.0;

/// The data of the frame graph, a snapshot that the UI takes a few times each second.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameGraph {
    /// The times between the last frames in ms, oldest first (at most [`FRAMES`]).
    pub frame_ms: Vec<f32>,
    pub rates: Option<FrameRates>,
    pub place: Option<GamePlace>,
}

impl FrameGraph {
    #[must_use]
    pub fn new(play: &Play) -> Self {
        Self {
            frame_ms: play
                .recent_frame_times(FRAMES)
                .map(|time| time.as_secs_f32() * 1000.0)
                .collect(),
            rates: play.frame_rates(),
            place: play.game_place(),
        }
    }

    /// The game place for the item hint: "Zone 120 · 6,7 · tick 1834".
    #[must_use]
    pub fn place_text(&self) -> Option<String> {
        self.place.map(|place| {
            format!(
                "Zone {} · {},{} · tick {}",
                place.zone, place.hero_x, place.hero_y, place.tick
            )
        })
    }

    /// The longest frame time of the graph, in ms.
    fn max_ms(&self) -> f32 {
        self.frame_ms.iter().copied().fold(0.0, f32::max)
    }

    fn median_ms(&self) -> f32 {
        let mut sorted = self.frame_ms.clone();
        sorted.sort_by(f32::total_cmp);
        sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)
    }
}

pub fn build(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let Some(graph) = &state.frame_graph else {
        return;
    };
    let (rect, boxed_region) = match (ctx.region(Region::Legend), ctx.region(Region::WalkHint)) {
        (Some(legend), _) => (legend, true),
        (None, Some(hint)) => (hint, false),
        (None, None) => return,
    };
    let frame = if rect.height > ctx.px(MAX_HEIGHT) {
        let height = ctx.px(BOX_HEIGHT);
        RectF::new(rect.x, rect.y + rect.height - height, rect.width, height)
    } else {
        rect
    };
    let mut items = if boxed_region {
        boxed(
            frame,
            ctx.px(12.0),
            Paint::Solid(rgba(23, 19, 15, 0.88)),
            Some((ctx.px(1.0), panel::LINE)),
        )
    } else {
        Vec::new()
    };
    let pad = ctx.px(if boxed_region { 14.0 } else { 12.0 });
    let inner = RectF::new(
        frame.x + pad,
        frame.y,
        (frame.width - 2.0 * pad).max(0.0),
        frame.height,
    );
    let rates = rates_text(graph);
    // Two lines of numbers when there is room, else the frame rate alone.
    let two_lines = frame.height >= ctx.px(40.0);
    let fps = mono(
        ctx,
        &rates.fps,
        if two_lines { 15.0 } else { 12.0 },
        700,
        text::LIGHT,
    );
    let detail = mono(ctx, &rates.detail, 11.0, 500, text::MUTED);
    let numbers_w = if two_lines {
        ctx.text_width(&fps).max(ctx.text_width(&detail))
    } else {
        ctx.text_width(&fps)
    };
    let numbers_x = inner.x + inner.width - numbers_w;
    let mid = inner.center().y;
    if two_lines {
        let line = ctx.px(9.0);
        items.push(ctx.text(numbers_x, mid - line, fps));
        items.push(ctx.text(numbers_x, mid + line, detail));
    } else {
        items.push(ctx.text(numbers_x, mid, fps));
    }
    let bars_h = (inner.height - ctx.px(12.0))
        .min(ctx.px(MAX_BAR_HEIGHT))
        .max(0.0);
    let bars = RectF::new(
        inner.x,
        mid - bars_h / 2.0,
        (numbers_x - inner.x - ctx.px(12.0)).max(0.0),
        bars_h,
    );
    bar_items(&mut items, ctx, graph, bars);
    out.push_part(part_id::FRAME_GRAPH, outset(frame, ctx.px(3.0)), items);
    out.a11y.push(
        A11yNode::new(widget_id::FRAME_GRAPH, A11yRole::Label)
            .with_name(format!("Frame graph: {}, {}", rates.fps, rates.detail))
            .with_bounds(frame.round_out()),
    );
}

/// Moves the part of the graph to the top of `parts`: over a screen (the journal, a dialog)
/// it stays sharp and readable. As the top part, its changes keep the GPU pictures of the
/// parts under it (`GpuRenderer`), so it does not draw the screen again.
pub fn raise(parts: &mut Vec<crate::Part>) {
    if let Some(index) = parts
        .iter()
        .position(|part| part.id == part_id::FRAME_GRAPH)
    {
        let graph = parts.remove(index);
        parts.push(graph);
    }
}

/// The words at the right of the graph: "60 fps", "1% 43 · max 41 ms".
struct RatesText {
    fps: String,
    detail: String,
}

fn rates_text(graph: &FrameGraph) -> RatesText {
    graph.rates.map_or_else(
        || RatesText {
            fps: "– fps".to_owned(),
            detail: String::new(),
        },
        |rates| RatesText {
            fps: format!("{:.0} fps", rates.now),
            detail: format!(
                "1% {:.0} · max {:.0} ms",
                rates.one_percent_low,
                graph.max_ms()
            ),
        },
    )
}

fn mono<'t>(ctx: &Ctx<'_>, words: &'t str, css: f32, weight: u16, color: crate::Rgba) -> Text<'t> {
    let base = Text::new(ctx, words, FontRole::Ui, css, color);
    Text {
        style: TextStyle {
            family: FontFamily::Mono,
            weight,
            ..base.style
        },
        ..base
    }
}

/// The bars, newest at the right, and the lines at 60 and 30 frames per second.
fn bar_items(items: &mut Vec<DrawItem>, ctx: &Ctx<'_>, graph: &FrameGraph, area: RectF) {
    if area.width <= 0.0 || area.height <= 0.0 {
        return;
    }
    #[expect(clippy::cast_precision_loss, reason = "120 frames")]
    let slot = area.width / FRAMES as f32;
    let bar_w = (slot * 0.7).max(ctx.px(0.5));
    let bottom = area.y + area.height;
    let y_of = |ms: f32| bottom - area.height * (ms / TOP_MS).min(1.0);
    let slow_ms = graph.median_ms() * SLOW_FACTOR;
    let first_slot = FRAMES.saturating_sub(graph.frame_ms.len());
    for (index, &ms) in graph.frame_ms.iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "120 frames")]
        let x = area.x + (first_slot + index) as f32 * slot;
        let top = y_of(ms);
        let color = if ms > slow_ms {
            ink::NO_ENTRY
        } else {
            done::LINE
        };
        items.push(DrawItem::Fill {
            shape: Shape::Rect(RectF::new(x, top, bar_w, bottom - top)),
            paint: Paint::Solid(color),
        });
    }
    for (ms, color) in [
        (LINE_60_FPS, faded(text::LIGHT, 0.45)),
        (LINE_30_FPS, faded(ink::NO_ENTRY, 0.55)),
    ] {
        let y = y_of(ms);
        items.push(DrawItem::Fill {
            shape: Shape::Rect(RectF::new(area.x, y, area.width, ctx.px(1.0))),
            paint: Paint::Solid(color),
        });
    }
}
