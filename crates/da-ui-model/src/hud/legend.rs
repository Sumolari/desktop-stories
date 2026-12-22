//! The controls legend (one prompt for each game action of the current input) and the walk hint of the touch
//! layouts. Port of `parts/legend.js` and the `.input-legend` and `.walk-hint` rules of
//! `input/input.css`.

use super::draw::{Ctx, Text, boxed, outset};
use super::{HudOut, HudState, Symbol, part_id, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::input::detect::InputKind;
use crate::input::prompts::{HintPart, LegendItem, PromptSymbol, walk_hint_parts};
use crate::layout::{LayoutKind, Part as Region};
use crate::theme::{FontRole, panel, rgba, text};
use crate::{DrawItem, Paint, RectF};

/// The height of the tap hand in the walk hint.
const TAP_HEIGHT: f32 = 18.0;

pub fn build(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    legend(out, state, ctx);
    walk_hint(out, ctx);
}

/// One row of the legend: a game action of the current input.
struct Row<'a> {
    symbols: Vec<Symbol>,
    /// Four keys of one cap each (the walk keys: up, left, down, right) in an inverted T.
    inverted_t: bool,
    text: &'a str,
}

fn rows(state: &HudState) -> Vec<Row<'static>> {
    state
        .legend
        .iter()
        .map(|item| Row {
            symbols: symbols_of(&item.symbol),
            inverted_t: matches!(
                &item.symbol,
                PromptSymbol::Keys(chords) if chords.len() == 4 && chords.iter().all(|chord| chord.len() == 1)
            ),
            text: item.text,
        })
        .collect()
}

/// The space between the two cells of a line of the tvOS legend (CSS px).
const GRID_GAP: f32 = 16.0;

#[expect(
    clippy::too_many_lines,
    reason = "one pass over the legend, top to bottom"
)]
fn legend(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let Some(rect) = ctx.region(Region::Legend) else {
        return;
    };
    let rows = rows(state);
    if rows.is_empty() {
        return;
    }
    // tvOS: a grid of two items in each line (answer D7).
    let grid = ctx.layout.kind == LayoutKind::TvRails;
    let column = grid
        || matches!(
            ctx.layout.kind,
            LayoutKind::ThreeColumns | LayoutKind::TabletPortrait | LayoutKind::PhoneLandscape
        );
    let (pad_x, pad_y, css, gap_x, gap_y) = if ctx.layout.kind == LayoutKind::PhoneLandscape {
        // The low free part of the narrow left column: the gamepad legend just fits.
        (12.0, 6.0, 14.0, 0.0, 4.0)
    } else if column {
        (12.0, 10.0, 14.0, 0.0, 6.0)
    } else {
        let gap_x = if state.input == InputKind::Mouse {
            32.0
        } else {
            18.0
        };
        (16.0, 12.0, 15.0, gap_x, 10.0)
    };
    let inner_w = rect.width - ctx.px(2.0 * pad_x);
    let grid_gap = ctx.px(GRID_GAP);
    // The room of one item: a cell of the grid, else the line.
    let cell_w = if grid {
        (inner_w - grid_gap) / 2.0
    } else {
        inner_w
    };
    let line_h = ctx.px(css * super::draw::LINE_HEIGHT_EM);
    // The walk keys are in an inverted T in a column or when the legend takes more lines,
    // else in one row.
    let make_entries = |inverted_t_allowed: bool| -> Vec<Entry> {
        rows.iter()
            .map(|item| {
                let symbols = item.symbols.clone();
                let inverted_t = item.inverted_t && inverted_t_allowed;
                let (group_w, group_h) = group_size(ctx, &symbols, inverted_t);
                let symbols_w = group_w + ctx.px(6.0);
                let symbols_h = group_h.max(line_h);
                let text_width = |line: &str| ctx.text_width(&words(ctx, line, css));
                // In a column, a long text takes more lines, under the symbols when a word does
                // not fit after them.
                let longest_word = item.text.split(' ').map(text_width).fold(0.0, f32::max);
                let below = column && cell_w - symbols_w < longest_word;
                let lines = if !column {
                    vec![item.text.to_owned()]
                } else if below {
                    wrap_words(ctx, item.text, cell_w, css)
                } else {
                    wrap_words(ctx, item.text, cell_w - symbols_w, css)
                };
                let text_w = lines
                    .iter()
                    .map(|line| text_width(line))
                    .fold(0.0, f32::max);
                #[expect(clippy::cast_precision_loss, reason = "a few lines")]
                let text_h = lines.len() as f32 * line_h;
                if below {
                    Entry {
                        symbols,
                        inverted_t,
                        lines,
                        below,
                        symbols_h,
                        width: (symbols_w - ctx.px(6.0)).max(text_w),
                        height: symbols_h + text_h,
                    }
                } else {
                    Entry {
                        symbols,
                        inverted_t,
                        lines,
                        below,
                        symbols_h,
                        width: symbols_w + text_w,
                        height: symbols_h + text_h - line_h,
                    }
                }
            })
            .collect()
    };
    // Lines: one item for each line in a column, else wrapped and centered.
    let break_lines = |entries: &[Entry]| -> Vec<Vec<usize>> {
        if grid {
            let indices: Vec<usize> = (0..entries.len()).collect();
            return indices.chunks(2).map(<[usize]>::to_vec).collect();
        }
        let mut lines: Vec<Vec<usize>> = Vec::new();
        let mut used = 0.0;
        for (index, entry) in entries.iter().enumerate() {
            let gap = ctx.px(gap_x);
            match lines.last_mut() {
                Some(line) if !column && used + gap + entry.width <= inner_w => {
                    line.push(index);
                    used += gap + entry.width;
                }
                _ => {
                    lines.push(vec![index]);
                    used = entry.width;
                }
            }
        }
        lines
    };
    let one_row = make_entries(false);
    let one_row_lines = break_lines(&one_row);
    let (entries, lines) = if column || one_row_lines.len() > 1 {
        let entries = make_entries(true);
        let lines = break_lines(&entries);
        (entries, lines)
    } else {
        (one_row, one_row_lines)
    };
    let heights: Vec<f32> = lines
        .iter()
        .map(|line| line.iter().map(|&i| entries[i].height).fold(0.0, f32::max))
        .collect();
    #[expect(clippy::cast_precision_loss, reason = "a few lines")]
    let total = heights.iter().sum::<f32>() + ctx.px(gap_y) * lines.len().saturating_sub(1) as f32;
    // A legend that does not fit shows nothing, not a part of its items.
    if total + ctx.px(2.0 * pad_y) > rect.height + ctx.px(0.5) {
        return;
    }
    // In a side column the box is only as high as its rows, at the bottom of its region.
    let frame = if column {
        let height = (total + ctx.px(2.0 * pad_y)).min(rect.height);
        let y = rect.y + rect.height - height;
        RectF::new(rect.x, y, rect.width, height)
    } else {
        rect
    };
    let mut items = boxed(
        frame,
        ctx.px(12.0),
        Paint::Solid(rgba(23, 19, 15, 0.88)),
        Some((ctx.px(1.0), panel::LINE)),
    );
    let inner = RectF::new(
        frame.x + ctx.px(pad_x),
        frame.y + ctx.px(pad_y),
        inner_w,
        frame.height - ctx.px(2.0 * pad_y),
    );
    let mut y = inner.y + (inner.height - total) / 2.0;
    items.push(DrawItem::PushClip(crate::Shape::Rect(frame)));
    for (line, height) in lines.iter().zip(&heights) {
        let width: f32 = line.iter().map(|&i| entries[i].width).sum::<f32>()
            + ctx.px(gap_x) * line_len_gaps(line.len());
        let mut x = if column {
            inner.x
        } else {
            inner.x + (inner.width - width) / 2.0
        };
        for (place, &index) in line.iter().enumerate() {
            let entry = &entries[index];
            #[expect(clippy::cast_precision_loss, reason = "two cells")]
            if grid {
                x = inner.x + place as f32 * (cell_w + grid_gap);
            }
            let cell_right = if grid {
                x + cell_w
            } else {
                inner.x + inner.width
            };
            let top = y + (height - entry.height) / 2.0;
            let symbols_mid = top + entry.symbols_h / 2.0;
            let end = draw_group(
                ctx,
                &mut items,
                &entry.symbols,
                entry.inverted_t,
                x,
                symbols_mid,
            );
            // The HOLD tag (the last symbol) fills while Play/Pause stays down (the user,
            // 2026-12-22).
            if let Some(percent) = state.push_hold
                && entry.symbols.last() == Some(&Symbol::HoldTag)
            {
                let (w, h) = ctx.symbol_size(&Symbol::HoldTag);
                let tag = RectF::new(end - w, symbols_mid - h / 2.0, w, h);
                items.extend(ctx.hold_progress(tag, percent));
            }
            let after = end + ctx.px(6.0);
            let (text_x, first_mid) = if entry.below {
                (x, top + entry.symbols_h + line_h / 2.0)
            } else {
                (after, symbols_mid)
            };
            for (row, text) in entry.lines.iter().enumerate() {
                #[expect(clippy::cast_precision_loss, reason = "a few lines")]
                let mid = first_mid + row as f32 * line_h;
                let room = (cell_right - text_x).max(0.0);
                items.push(ctx.text(text_x, mid, words(ctx, text, css).max(room)));
            }
            x += entry.width + ctx.px(gap_x);
        }
        y += height + ctx.px(gap_y);
    }
    items.push(DrawItem::PopClip);
    out.push_part(part_id::LEGEND, outset(frame, ctx.px(3.0)), items);
    let children: Vec<A11yNode> = state
        .legend
        .iter()
        .enumerate()
        .map(|(index, item)| {
            A11yNode::new(
                crate::WidgetId(widget_id::LEGEND_ITEM_FIRST.0 + u64::try_from(index).unwrap_or(0)),
                A11yRole::ListItem,
            )
            .with_name(legend_label(item))
        })
        .collect();
    out.a11y.push(
        A11yNode::new(widget_id::LEGEND, A11yRole::List)
            .with_name(da_i18n::text("prompt-controls"))
            .with_bounds(frame.round_out())
            .with_children(children),
    );
}

/// A line of legend text.
fn words<'t>(ctx: &Ctx<'_>, line: &'t str, css: f32) -> Text<'t> {
    Text::new(ctx, line, FontRole::Ui, css, text::LIGHT)
}

/// One legend item: its symbols and its text lines, with their size.
struct Entry {
    symbols: Vec<Symbol>,
    inverted_t: bool,
    lines: Vec<String>,
    /// The text lines are under the symbols, else after them.
    below: bool,
    symbols_h: f32,
    width: f32,
    height: f32,
}

/// The gap between the two rows of an inverted T of keys, in CSS px.
const T_ROW_GAP: f32 = 3.0;

/// The width and height of the symbols of a legend item: in a row, or in an inverted T (the
/// first symbol over the middle of the other three).
fn group_size(ctx: &Ctx<'_>, symbols: &[Symbol], inverted_t: bool) -> (f32, f32) {
    let height = |row: &[Symbol]| {
        row.iter()
            .map(|symbol| ctx.symbol_size(symbol).1)
            .fold(0.0, f32::max)
    };
    if inverted_t {
        let (top, bottom) = symbols.split_at(1);
        let width = ctx
            .symbols_width(top, 3.0)
            .max(ctx.symbols_width(bottom, 3.0));
        (width, height(top) + ctx.px(T_ROW_GAP) + height(bottom))
    } else {
        (ctx.symbols_width(symbols, 3.0), height(symbols))
    }
}

/// Draws the symbols of a legend item from `x`, centered on `mid_y`; gives the right side.
fn draw_group(
    ctx: &Ctx<'_>,
    items: &mut Vec<DrawItem>,
    symbols: &[Symbol],
    inverted_t: bool,
    x: f32,
    mid_y: f32,
) -> f32 {
    if !inverted_t {
        return ctx.symbols(items, symbols, x, mid_y, 3.0);
    }
    let (width, height) = group_size(ctx, symbols, true);
    let (top, bottom) = symbols.split_at(1);
    let top_h = group_size(ctx, top, false).1;
    let bottom_h = group_size(ctx, bottom, false).1;
    let group_top = mid_y - height / 2.0;
    let top_x = x + (width - ctx.symbols_width(top, 3.0)) / 2.0;
    ctx.symbols(items, top, top_x, group_top + top_h / 2.0, 3.0);
    let bottom_x = x + (width - ctx.symbols_width(bottom, 3.0)) / 2.0;
    ctx.symbols(
        items,
        bottom,
        bottom_x,
        group_top + height - bottom_h / 2.0,
        3.0,
    );
    x + width
}

/// The words of `text` in lines of at most `room` (device px).
fn wrap_words(ctx: &Ctx<'_>, text: &str, room: f32, css: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line)
                if ctx.text_width(&Text::new(
                    ctx,
                    &format!("{line} {word}"),
                    FontRole::Ui,
                    css,
                    text::LIGHT,
                )) <= room =>
            {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

#[expect(clippy::cast_precision_loss, reason = "a few items")]
fn line_len_gaps(count: usize) -> f32 {
    count.saturating_sub(1) as f32
}

fn symbols_of(symbol: &PromptSymbol) -> Vec<Symbol> {
    Ctx::prompt_symbols(symbol)
}

/// The accessible text of a legend item: "W, A, S, D: Walk".
fn legend_label(item: &LegendItem) -> String {
    let symbol = match &item.symbol {
        PromptSymbol::Keys(chords) => chords
            .iter()
            .map(|chord| {
                chord
                    .iter()
                    .map(|cap| match cap {
                        crate::input::symbols::KeyCap::Text(text) => text.clone(),
                        crate::input::symbols::KeyCap::Icon(icon) => icon.symbol().to_owned(),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join(", "),
        PromptSymbol::Pad(glyph) => glyph.label(),
        PromptSymbol::Hold(glyph) => {
            da_i18n::text_with("prompt-hold", &[("control", glyph.label().as_str().into())])
        }
        PromptSymbol::Mouse(button) => button.label().to_owned(),
    };
    format!("{symbol}: {}", item.text)
}

/// "Or [tap] a tile to walk to it": centered, or on the left in the portrait layouts.
fn walk_hint(out: &mut HudOut, ctx: &Ctx<'_>) {
    let Some(rect) = ctx.region(Region::WalkHint) else {
        return;
    };
    let left_aligned = matches!(
        ctx.layout.kind,
        LayoutKind::Portrait | LayoutKind::PortraitScaled | LayoutKind::CompactPortrait
    );
    let tap = Symbol::Tap {
        height: TAP_HEIGHT,
        dark: true,
    };
    let space = ctx.px(4.0);
    let hint = walk_hint_parts();
    let widths: Vec<f32> = hint
        .iter()
        .map(|part| match part {
            HintPart::Text(words) => {
                ctx.text_width(&Text::new(ctx, words, FontRole::Ui, 13.0, text::MUTED))
            }
            HintPart::Tap => ctx.symbol_size(&tap).0,
        })
        .collect();
    #[expect(clippy::cast_precision_loss, reason = "three parts")]
    let total = widths.iter().sum::<f32>() + space * (widths.len() - 1) as f32;
    let mut x = if left_aligned {
        rect.x
    } else {
        rect.x + (rect.width - total) / 2.0
    };
    let mid = rect.center().y;
    let mut items = Vec::new();
    for (part, width) in hint.iter().zip(widths) {
        match part {
            HintPart::Text(words) => {
                items.push(ctx.text(
                    x,
                    mid,
                    Text::new(ctx, words, FontRole::Ui, 13.0, text::MUTED),
                ));
            }
            HintPart::Tap => {
                let height = ctx.symbol_size(&tap).1;
                items.extend(ctx.symbol(&tap, RectF::new(x, mid - height / 2.0, width, height)));
            }
        }
        x += width + space;
    }
    out.push_part(part_id::WALK_HINT, outset(rect, ctx.px(4.0)), items);
    out.a11y.push(
        A11yNode::new(widget_id::WALK_HINT, A11yRole::Label)
            .with_name(da_i18n::text("prompt-tap-tile-walk"))
            .with_bounds(rect.round_out()),
    );
}
