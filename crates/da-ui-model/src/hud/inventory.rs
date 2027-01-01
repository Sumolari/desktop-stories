//! The inventory: rows with names, icon tiles in columns, or one row (phone portrait); the
//! scroll with its fade and scroll bar; the gold selection; the prompt line (under the items,
//! or in its own region); the small health line of compact portrait; the tooltip of icon
//! tiles; the drag ghost. Port of `parts/inventory.js`.

use super::draw::{Ctx, LINE_HEIGHT_EM, Text, boxed, dark_panel, hit, inset, outset, shadow};
use super::health::{health_ring, item_picture};
use super::{HudOut, HudState, Symbol, part_id, tile_source, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::hud_geometry::{InventoryMode, health_state, tile_side};
use crate::input::detect::InputKind;
use crate::layout::{LayoutKind, Part as Region};
use crate::theme::{FontRole, faded, gold, panel, rgba, size, text};
use crate::{
    CacheKey, Dash, DrawItem, GradientStop, Image, ImageShadow, IntRect, Paint, PointF, RectF,
    Rgba, Shape, Stroke, TextureId, WidgetId,
};

/// Inventories lower than this (CSS px) have no prompt line and smaller rows.
const COMPACT_BELOW: f32 = 160.0;
/// The first numbered items (keys 1 to 9).
const NUMBERED_ITEMS: usize = 9;
/// The tap hand and mouse symbols of the prompt line.
const HINT_SYMBOL: f32 = 18.0;
/// The room on the right of a list that scrolls down, for the scroll bar.
pub(crate) const LIST_BAR_ROOM: f32 = 12.0;
/// tvOS: the padding of the block (as the health block) and the gaps around the rule under
/// the selected-item row (CSS px).
const TV_PAD: f32 = 16.0;
const TV_RULE_GAP: f32 = 10.0;
/// Named rows narrower than this (CSS px) have a smaller picture and name.
const NARROW_ROW_BELOW: f32 = 200.0;

fn item_id(index: usize) -> WidgetId {
    WidgetId(widget_id::ITEM_FIRST.0 + u64::try_from(index).unwrap_or(u64::MAX))
}

/// The place of each item and the scroll, in device px.
pub(crate) struct ListPlan {
    /// The box that clips the list.
    pub(crate) view: RectF,
    /// The rect of each item at the scroll.
    pub(crate) items: Vec<RectF>,
    /// The scroll after the clamp, and the largest scroll.
    pub(crate) scroll: f32,
    pub(crate) max_scroll: f32,
    /// The length of the content and of the view along the scroll.
    pub(crate) content: f32,
    pub(crate) row: bool,
}

#[expect(clippy::cast_precision_loss, reason = "small counts")]
fn plan_list(
    ctx: &Ctx<'_>,
    mode: InventoryMode,
    compact: bool,
    view: RectF,
    state: &HudState,
) -> ListPlan {
    let count = state.items.len();
    let mut items = Vec::with_capacity(count);
    if mode.row {
        let side = (view.height - ctx.px(10.0)).clamp(ctx.px(36.0), ctx.px(46.0));
        let gap = ctx.px(6.0);
        let content = count as f32 * side + count.saturating_sub(1) as f32 * gap;
        let max_scroll = (content - view.width).max(0.0);
        let scroll = ctx.px(state.inventory_scroll).clamp(0.0, max_scroll);
        for index in 0..count {
            let x = view.x + index as f32 * (side + gap) - scroll;
            items.push(RectF::new(x, view.y, side, side));
        }
        return ListPlan {
            view,
            items,
            scroll,
            max_scroll,
            content,
            row: true,
        };
    }
    let width = view.width - ctx.px(LIST_BAR_ROOM);
    let columns = mode.columns.max(1);
    let (gap, side_w, side_h) = if mode.named {
        let gap = ctx.px(6.0);
        let w = (width - (columns as f32 - 1.0) * gap) / columns as f32;
        (gap, w, ctx.px(if compact { 48.0 } else { 52.0 }))
    } else {
        let gap = ctx.px(8.0);
        #[expect(clippy::cast_possible_truncation, reason = "screen sizes fit in f32")]
        let side = tile_side(f64::from(width), f64::from(columns), f64::from(gap)) as f32;
        (gap, side, side)
    };
    let rows = count.div_ceil(columns as usize);
    let content = rows as f32 * side_h + rows.saturating_sub(1) as f32 * gap;
    let max_scroll = (content - view.height).max(0.0);
    let scroll = ctx.px(state.inventory_scroll).clamp(0.0, max_scroll);
    for index in 0..count {
        let column = (index % columns as usize) as f32;
        let row = (index / columns as usize) as f32;
        items.push(RectF::new(
            view.x + column * (side_w + gap),
            view.y + row * (side_h + gap) - scroll,
            side_w,
            side_h,
        ));
    }
    ListPlan {
        view,
        items,
        scroll,
        max_scroll,
        content,
        row: false,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass over the inventory, top to bottom"
)]
pub fn build(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let Some(rect) = ctx.region(Region::Inventory) else {
        return;
    };
    let mode = ctx.layout.inventory_mode();
    let compact = rect.height / ctx.s < COMPACT_BELOW;
    let compact_portrait = ctx.layout.kind == LayoutKind::CompactPortrait;
    // tvOS: the block starts with the selected item, as the weapon row (answer D7).
    let tv = ctx.layout.kind == LayoutKind::TvRails;
    let pad = ctx.px(if compact {
        8.0
    } else if tv {
        TV_PAD
    } else {
        12.0
    });
    let mut items = dark_panel(ctx, rect);
    let inner = inset(rect, pad);
    let selected_item = state.selected.and_then(|index| state.items.get(index));
    // Head: the label, the selected name (icon modes), the health line (compact portrait); on
    // tvOS the selected-item row and a rule.
    let head_h = if tv {
        let row_h = ctx.px(super::health::ITEM_ROW_HEIGHT);
        let row = RectF::new(inner.x, inner.y, inner.width, row_h);
        super::health::item_row(
            &mut items,
            ctx,
            row,
            da_i18n::text("hud-item"),
            selected_item,
        );
        let rule_y = inner.y + row_h + ctx.px(TV_RULE_GAP);
        items.push(DrawItem::FillRect {
            rect: RectF::new(inner.x, rule_y, inner.width, ctx.px(1.0)).round_out(),
            color: panel::LINE,
        });
        row_h + ctx.px(TV_RULE_GAP + 1.0 + TV_RULE_GAP) - ctx.px(8.0)
    } else {
        ctx.px(18.0)
    };
    let head_mid = inner.y + head_h / 2.0;
    let label = Text::new(
        ctx,
        da_i18n::text("hud-inventory"),
        FontRole::Label,
        11.0,
        text::MUTED,
    );
    if !tv {
        items.push(ctx.text(inner.x, head_mid, label));
    }
    let mut head_right = inner.x + inner.width;
    if compact_portrait {
        head_right = status_line(&mut items, state, ctx, head_right, head_mid);
    }
    if !mode.named
        && !tv
        && let Some(item) = selected_item
    {
        let left = inner.x + ctx.text_width(&label) + ctx.px(10.0);
        let name = Text::new(ctx, &item.name, FontRole::Item, 12.0, text::MUTED)
            .max((head_right - ctx.px(10.0) - left).max(0.0));
        let width = ctx.text_width(&name).min(name.max_width.unwrap_or(0.0));
        items.push(ctx.text(head_right - ctx.px(10.0) - width, head_mid, name));
    }
    // Foot: the prompt line under the items, or in its own region.
    let own_line = ctx.region(Region::ItemPrompt);
    // An external display shows the play by touch, but a player cannot tap it.
    let no_tap = tv && state.input == InputKind::Touch;
    let foot_here = own_line.is_none() && !mode.row && !compact && !compact_portrait && !no_tap;
    let mut box_bottom = inner.y + inner.height;
    // The one row of the phone portrait has a double pad under it, for the item shadows.
    if mode.row && ctx.layout.kind == LayoutKind::Portrait {
        box_bottom -= pad;
    }
    if foot_here {
        let hints = foot_hints(state, mode);
        let lines = wrap_hints(ctx, &hints, inner.width);
        let top = box_bottom - lines_height(ctx, &lines);
        draw_hint_lines(&mut items, ctx, &lines, inner.x, top, text::MUTED);
        box_bottom = top - ctx.px(8.0);
    }
    let box_top = inner.y + head_h + ctx.px(8.0);
    let view = RectF::new(
        inner.x,
        box_top,
        inner.width,
        (box_bottom - box_top).max(0.0),
    );
    let plan = plan_list(ctx, mode, compact, view, state);
    items.push(DrawItem::PushClip(Shape::Rect(list_clip(
        view,
        plan.scroll,
        plan.max_scroll,
        plan.row,
        ctx.px(GLOW_ROOM),
    ))));
    for (index, (item, place)) in state.items.iter().zip(&plan.items).enumerate() {
        if !overlaps(*place, view) {
            continue;
        }
        let selected = state.selected == Some(index);
        let dragging = state.drag.is_some_and(|drag| drag.item == index);
        let hover = state.hover == Some(item_id(index)) || state.focus == Some(item_id(index));
        if dragging {
            items.push(DrawItem::PushLayer(crate::Layer {
                opacity: 89,
                filter: None,
                cache: None,
                transform: None,
                fade: None,
            }));
        }
        item_box(&mut items, ctx, *place, selected, hover);
        let number = (state.input == InputKind::Keyboard && index < NUMBERED_ITEMS)
            .then(|| (index + 1).to_string());
        if mode.named {
            named_item(
                &mut items,
                ctx,
                item,
                *place,
                number.as_deref(),
                mode.columns >= 2,
            );
        } else {
            items.push(item_picture(ctx, item.tile, place.center(), 32.0, 255));
            if let Some(number) = &number {
                let line = Text::new(ctx, number, FontRole::UiBold, 10.0, text::MUTED);
                let width = ctx.text_width(&line);
                items.push(ctx.caps_text(
                    place.x + place.width - ctx.px(4.0) - width,
                    place.y + ctx.px(3.0 + 5.0),
                    line,
                ));
            }
        }
        if dragging {
            items.push(DrawItem::PopLayer);
        }
        let visible = place.round_out().intersection(&view.round_out());
        if let Some(visible) = visible {
            out.hits.push(super::draw::hit(
                item_id(index),
                to_rectf(visible),
                1,
                Some(20 + u32::try_from(index).unwrap_or(0)),
            ));
        }
    }
    items.push(DrawItem::PopClip);
    let _bar = scroll_marks(&mut items, ctx, &plan, rect);
    out.push_part(part_id::INVENTORY, outset(rect, ctx.px(14.0)), items);
    out.hits.push(hit(widget_id::INVENTORY, view, 0, None));
    if let Some(prompt) = own_line {
        prompt_region(out, state, ctx, prompt, mode);
    }
    tooltip(out, state, ctx, &plan, mode);
    out.a11y.push(a11y(state, rect, &plan));
}

fn to_rectf(rect: IntRect) -> RectF {
    #[expect(clippy::cast_precision_loss, reason = "screen coordinates fit in f32")]
    RectF::new(
        rect.x as f32,
        rect.y as f32,
        rect.width as f32,
        rect.height as f32,
    )
}

fn overlaps(a: RectF, b: RectF) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

fn a11y(state: &HudState, rect: RectF, plan: &ListPlan) -> A11yNode {
    let items = state
        .items
        .iter()
        .zip(&plan.items)
        .enumerate()
        .map(|(index, (item, place))| {
            let name = if item.name.trim().is_empty() {
                da_i18n::text_with("hud-item-number", &[("number", (index + 1).into())])
            } else {
                item.name.clone()
            };
            let mut node = A11yNode::new(item_id(index), A11yRole::ListItem)
                .with_name(name)
                .with_bounds(place.round_out());
            node.selected = Some(state.selected == Some(index));
            node.clickable = true;
            node.focusable = true;
            node
        });
    let mut list = A11yNode::new(widget_id::ITEM_LIST, A11yRole::List)
        .with_name(da_i18n::text("hud-items"))
        .with_bounds(plan.view.round_out())
        .with_children(items);
    list.scrollable = plan.max_scroll > 0.0;
    A11yNode::new(widget_id::INVENTORY, A11yRole::Group)
        .with_name(da_i18n::text("hud-inventory"))
        .with_bounds(rect.round_out())
        .with_child(list)
}

/// The reach of the glow of a selected item box, and of a focus ring, out of the box (CSS px).
pub(crate) const GLOW_ROOM: f32 = 12.0;

/// The clip of a list in `view` that leaves `room` for the glow of a box: across the
/// scroll always, and along it only at the start or the end of the scroll (else items that
/// the list cuts show past its edge). `row`: the list scrolls across.
pub(crate) fn list_clip(view: RectF, scroll: f32, max_scroll: f32, row: bool, room: f32) -> RectF {
    let start = if scroll <= 0.0 { room } else { 0.0 };
    let end = if scroll >= max_scroll { room } else { 0.0 };
    if row {
        RectF::new(
            view.x - start,
            view.y - room,
            view.width + start + end,
            view.height + 2.0 * room,
        )
    } else {
        RectF::new(
            view.x - room,
            view.y - start,
            view.width + 2.0 * room,
            view.height + start + end,
        )
    }
}

/// One item box (`.inv-item`), with the gold look when it is selected.
pub(crate) fn item_box(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    place: RectF,
    selected: bool,
    hover: bool,
) {
    let radius = ctx.px(size::RADIUS_ROW);
    if selected {
        items.push(shadow(
            0x1A_E1_00,
            super::draw::round_rect(place, radius),
            0.0,
            ctx.px(12.0),
            rgba(217, 164, 65, 0.35),
        ));
        items.push(DrawItem::Fill {
            shape: super::draw::round_rect(place, radius),
            paint: Paint::Solid(panel::P1),
        });
        items.push(DrawItem::Fill {
            shape: super::draw::round_rect(place, radius),
            paint: Paint::Linear {
                start: PointF::new(place.x, place.y),
                end: PointF::new(place.x + place.width, place.y),
                stops: vec![
                    GradientStop {
                        offset: 0.0,
                        color: rgba(217, 164, 65, 0.3),
                    },
                    GradientStop {
                        offset: 1.0,
                        color: rgba(217, 164, 65, 0.1),
                    },
                ],
            },
        });
        // The 1 px border and the 1 px inner ring of `box-shadow: inset 0 0 0 1px`.
        items.push(DrawItem::Stroke {
            shape: super::draw::round_rect(inset(place, ctx.px(1.0)), radius - ctx.px(1.0)),
            stroke: Stroke::new(ctx.px(2.0), Paint::Solid(gold::GOLD)),
        });
    } else {
        let border = if hover {
            panel::LINE_DASHED
        } else {
            panel::LINE
        };
        items.extend(boxed(
            place,
            radius,
            Paint::Solid(panel::P1),
            Some((ctx.px(1.0), border)),
        ));
    }
}

/// The picture, the name and the key number of an item in a named row. Narrow rows have a
/// smaller picture and name; in a grid (`wrap`), a name that does not fit takes two lines.
pub(crate) fn named_item(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    item: &super::HudItem,
    place: RectF,
    number: Option<&str>,
    wrap: bool,
) {
    let narrow = place.width / ctx.s < NARROW_ROW_BELOW;
    let (pad, picture, gap, css) = if narrow {
        (6.0, 24.0, 8.0, 12.0)
    } else {
        (10.0, 32.0, 12.0, 14.0)
    };
    let mid = place.center().y;
    let picture_x = place.x + ctx.px(pad);
    items.push(item_picture(
        ctx,
        item.tile,
        PointF::new(picture_x + ctx.px(picture / 2.0), mid),
        picture,
        255,
    ));
    let name_x = picture_x + ctx.px(picture + gap);
    let mut name_right = place.x + place.width - ctx.px(pad);
    if let Some(number) = number {
        name_right = number_badge(items, ctx, number, name_right, mid);
    }
    let room = (name_right - name_x).max(0.0);
    let lines = if wrap && ctx.text_width(&item_name(ctx, &item.name, css)) > room {
        two_lines(ctx, &item.name, room, css)
    } else {
        vec![item.name.clone()]
    };
    let line_h = ctx.px(css * LINE_HEIGHT_EM);
    #[expect(clippy::cast_precision_loss, reason = "one or two lines")]
    let first_mid = mid - (lines.len() as f32 - 1.0) * line_h / 2.0;
    for (row, words) in lines.iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "one or two lines")]
        let line_mid = first_mid + row as f32 * line_h;
        items.push(ctx.text(name_x, line_mid, item_name(ctx, words, css).max(room)));
    }
}

/// An item name in a named row.
fn item_name<'t>(ctx: &Ctx<'_>, words: &'t str, css: f32) -> Text<'t> {
    Text::new(ctx, words, FontRole::Item, css, text::LIGHT)
}

/// The words of `name` on two lines: as many words as fit in `room` on the first line, the
/// other words on the second line (it ends in "…" when it is too long).
fn two_lines(ctx: &Ctx<'_>, name: &str, room: f32, css: f32) -> Vec<String> {
    let fits = |words: &str| {
        ctx.text_width(&Text::new(ctx, words, FontRole::Item, css, text::LIGHT)) <= room
    };
    let words: Vec<&str> = name.split(' ').collect();
    let first = (1..words.len())
        .rev()
        .find(|&count| fits(&words[..count].join(" ")))
        .unwrap_or(1);
    if first >= words.len() {
        return vec![name.to_owned()];
    }
    vec![words[..first].join(" "), words[first..].join(" ")]
}

/// The key number of a named row (`.inv-number` in the named mode); gives its left side.
fn number_badge(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    number: &str,
    right: f32,
    mid: f32,
) -> f32 {
    let line = Text::new(ctx, number, FontRole::UiBold, 12.0, text::MUTED);
    let width = ctx.text_width(&line) + ctx.px(12.0);
    let height = ctx.px(12.0 * LINE_HEIGHT_EM + 4.0);
    let badge = RectF::new(right - width, mid - height / 2.0, width, height);
    items.push(DrawItem::Stroke {
        shape: super::draw::round_rect(inset(badge, ctx.px(0.5)), ctx.px(6.0)),
        stroke: Stroke::new(ctx.px(1.0), Paint::Solid(panel::LINE_STRONG)),
    });
    items.push(ctx.caps_text(badge.x + ctx.px(6.0), mid, line));
    badge.x - ctx.px(8.0)
}

/// The fade at the end of the list and the scroll bar, when the list has more. The bar of a
/// list that scrolls down is in the middle between the items and the right side of `panel`.
/// The bar of the one row of the phone portrait is in the middle of the double pad under the
/// items.
pub(crate) fn scroll_marks(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    plan: &ListPlan,
    panel: RectF,
) -> Option<crate::screens::help::BarPlace> {
    if plan.max_scroll <= 0.0 {
        return None;
    }
    let panel_right = panel.x + panel.width;
    let view = plan.view;
    let clear = Rgba { a: 0, ..panel::P2 };
    let stops = vec![
        GradientStop {
            offset: 0.0,
            color: clear,
        },
        GradientStop {
            offset: 1.0,
            color: panel::P2,
        },
    ];
    let more = plan.scroll < plan.max_scroll - 1.0;
    let (fade, track, thumb) = if plan.row {
        let fade = RectF::new(
            view.x + view.width - ctx.px(28.0),
            view.y,
            ctx.px(28.0),
            view.height,
        );
        let bar_y = match plan.items.first() {
            Some(first) if ctx.layout.kind == LayoutKind::Portrait => {
                let items_bottom = first.y + first.height;
                items_bottom + (panel.y + panel.height - items_bottom - ctx.px(4.0)) / 2.0
            }
            _ => view.y + view.height - ctx.px(4.0),
        };
        let track = RectF::new(view.x, bar_y, view.width, ctx.px(4.0));
        let length = track.width * view.width / plan.content;
        let at = (track.width - length) * plan.scroll / plan.max_scroll;
        (
            fade,
            track,
            RectF::new(track.x + at, track.y, length, track.height),
        )
    } else {
        let fade = RectF::new(
            view.x,
            view.y + view.height - ctx.px(36.0),
            view.width - ctx.px(10.0),
            ctx.px(36.0),
        );
        let items_right = view.x + view.width - ctx.px(LIST_BAR_ROOM);
        let track = RectF::new(
            items_right + (panel_right - items_right - ctx.px(4.0)) / 2.0,
            view.y,
            ctx.px(4.0),
            view.height,
        );
        let length = track.height * view.height / plan.content;
        let at = (track.height - length) * plan.scroll / plan.max_scroll;
        (
            fade,
            track,
            RectF::new(track.x, track.y + at, track.width, length),
        )
    };
    if more {
        let (start, end) = if plan.row {
            (
                PointF::new(fade.x, fade.y),
                PointF::new(fade.x + fade.width, fade.y),
            )
        } else {
            (
                PointF::new(fade.x, fade.y),
                PointF::new(fade.x, fade.y + fade.height),
            )
        };
        items.push(DrawItem::Fill {
            shape: Shape::Rect(fade),
            paint: Paint::Linear { start, end, stops },
        });
    }
    items.push(DrawItem::Fill {
        shape: super::draw::round_rect(track, ctx.px(2.0)),
        paint: Paint::Solid(faded(text::LIGHT, 0.12)),
    });
    items.push(DrawItem::Fill {
        shape: super::draw::round_rect(thumb, ctx.px(2.0)),
        paint: Paint::Solid(faded(text::LIGHT, 0.5)),
    });
    Some(crate::screens::help::BarPlace { track, thumb })
}

/// The small health and weapon line of the compact portrait head; gives its left side.
fn status_line(
    items: &mut Vec<DrawItem>,
    state: &HudState,
    ctx: &Ctx<'_>,
    right: f32,
    mid: f32,
) -> f32 {
    let weapon_side = ctx.px(22.0);
    let weapon = RectF::new(
        right - weapon_side,
        mid - weapon_side / 2.0,
        weapon_side,
        weapon_side,
    );
    match &state.weapon {
        Some(item) => {
            items.push(DrawItem::Stroke {
                shape: super::draw::round_rect(inset(weapon, ctx.px(0.5)), ctx.px(6.0)),
                stroke: Stroke::new(ctx.px(1.0), Paint::Solid(gold::GOLD)),
            });
            items.push(item_picture(ctx, item.tile, weapon.center(), 18.0, 255));
        }
        None => items.push(DrawItem::Stroke {
            shape: super::draw::round_rect(inset(weapon, ctx.px(0.5)), ctx.px(6.0)),
            stroke: Stroke {
                dash: Some(Dash {
                    on: ctx.px(3.0),
                    off: ctx.px(3.0),
                    offset: 0.0,
                }),
                ..Stroke::new(ctx.px(1.0), Paint::Solid(panel::LINE_STRONG))
            },
        }),
    }
    let health = health_state(state.health_level, state.health_points);
    let template = Text::new(ctx, "", FontRole::Ui, 12.0, text::LIGHT);
    let right = weapon.x - ctx.px(6.0);
    let width = super::roller::number(
        items,
        ctx,
        &template,
        (super::roller::Anchor::Right(right), mid, false),
        health.percent,
        " %",
        state.health_roll,
    );
    let percent_x = right - width;
    let ring_side = ctx.px(20.0);
    let ring = RectF::new(
        percent_x - ctx.px(6.0) - ring_side,
        mid - ring_side / 2.0,
        ring_side,
        ring_side,
    );
    health_ring(items, ctx, ring, &health, false, None);
    ring.x
}

/// One hint of the prompt line: symbols, a text, and for the use hint the selected item (its
/// picture on touch, then its name).
#[derive(Clone, Default)]
struct Hint {
    symbols: Vec<Symbol>,
    text: String,
    /// The tile of the selected item, after the text (touch).
    picture: Option<u16>,
    /// The name of the selected item, last, in the font of the weapon name.
    name: Option<String>,
    /// The action cannot be done now (no item is selected).
    dimmed: bool,
    /// Push mode of the Siri Remote is on: the hint is gold (answer D9).
    gold: bool,
}

impl Hint {
    fn new(symbols: Vec<Symbol>, text: &str) -> Self {
        Self {
            symbols,
            text: text.to_owned(),
            ..Self::default()
        }
    }

    /// The first of these that is at most `width` wide: the whole hint, the hint without the
    /// item name, the hint without the item.
    fn fit(&self, ctx: &Ctx<'_>, width: f32) -> Self {
        let no_name = Self {
            name: None,
            ..self.clone()
        };
        let no_item = Self {
            picture: None,
            ..no_name.clone()
        };
        [self.clone(), no_name]
            .into_iter()
            .find(|hint| hint_width(ctx, hint) <= width)
            .unwrap_or(no_item)
    }

    fn words(&self) -> String {
        match &self.name {
            Some(name) => format!("{} {name}", self.text),
            None => self.text.clone(),
        }
    }
}

/// The side of the item picture in a hint, in CSS px.
const HINT_PICTURE: f32 = 18.0;
/// The gap between the parts of a hint, in CSS px.
const HINT_PART_GAP: f32 = 6.0;
/// The clear gap between two lines of hints, in CSS px.
const HINT_LINE_GAP: f32 = 6.0;
/// The opacity of a dimmed hint.
const DIMMED_OPACITY: u8 = 102;

fn foot_hints(state: &HudState, mode: InventoryMode) -> Vec<Hint> {
    let selected = state.selected.and_then(|index| state.items.get(index));
    let to_symbols = |prompt: &Option<crate::input::prompts::PromptSymbol>| {
        prompt.as_ref().map_or_else(Vec::new, Ctx::prompt_symbols)
    };
    let mut hints = Vec::new();
    let use_symbols = match state.input {
        InputKind::Keyboard | InputKind::Gamepad => {
            let mut symbols = to_symbols(&state.item_prompts.previous);
            symbols.extend(to_symbols(&state.item_prompts.next));
            // The Siri Remote has no select keys: it selects in the pause menu.
            if !mode.row && !symbols.is_empty() {
                hints.push(Hint::new(symbols, da_i18n::text("hud-select")));
            }
            to_symbols(&state.item_prompts.use_item)
        }
        InputKind::Touch => vec![Symbol::Tap {
            height: HINT_SYMBOL,
            dark: true,
        }],
        InputKind::Mouse => vec![Symbol::Mouse(crate::input::symbols::MouseSymbol::Left)],
    };
    let keys = matches!(state.input, InputKind::Keyboard | InputKind::Gamepad);
    if let Some(place) = state
        .frame_graph
        .as_ref()
        .and_then(super::frame_graph::FrameGraph::place_text)
    {
        return vec![Hint::new(Vec::new(), &place)];
    }
    if state.push_mode {
        hints.push(Hint {
            gold: true,
            ..Hint::new(use_symbols, da_i18n::text("hud-pushing"))
        });
        return hints;
    }
    hints.push(match selected {
        Some(item) => Hint {
            picture: Some(item.tile),
            name: Some(item.name.clone()),
            ..Hint::new(use_symbols, item.kind.verb())
        },
        None => Hint {
            dimmed: keys,
            ..Hint::new(use_symbols, da_i18n::text("hud-use-item"))
        },
    });
    hints
}

/// The hints in lines of at most `width` (`flex-wrap`, gaps 6 px by 16 px). The words of a
/// hint wider than `width` go on more lines.
fn wrap_hints(ctx: &Ctx<'_>, hints: &[Hint], width: f32) -> Vec<Vec<(Hint, f32)>> {
    let mut lines: Vec<Vec<(Hint, f32)>> = Vec::new();
    let mut used = 0.0;
    // The hint after a hint in parts starts a new line.
    let mut after_parts = false;
    for (hint, in_parts) in hints.iter().flat_map(|hint| {
        let parts = split_hint(ctx, &hint.fit(ctx, width), width);
        let in_parts = parts.len() > 1;
        parts.into_iter().map(move |part| (part, in_parts))
    }) {
        let w = hint_width(ctx, &hint);
        let gap = ctx.px(16.0);
        let new_line = after_parts && !in_parts;
        after_parts = in_parts;
        match lines.last_mut() {
            Some(line) if !new_line && used + gap + w <= width => {
                line.push((hint, w));
                used += gap + w;
            }
            _ => {
                lines.push(vec![(hint, w)]);
                used = w;
            }
        }
    }
    lines
}

/// A hint in parts of at most `width`: the symbols with the first words, then the other
/// words without symbols.
fn split_hint(ctx: &Ctx<'_>, hint: &Hint, width: f32) -> Vec<Hint> {
    if hint.name.is_some() || hint_width(ctx, hint) <= width {
        return vec![hint.clone()];
    }
    let mut parts: Vec<Hint> = Vec::new();
    let mut current = Hint {
        text: String::new(),
        ..hint.clone()
    };
    for word in hint.text.split(' ') {
        let longer = if current.text.is_empty() {
            word.to_owned()
        } else {
            format!("{} {word}", current.text)
        };
        let fits = hint_width(
            ctx,
            &Hint {
                text: longer.clone(),
                ..current.clone()
            },
        ) <= width;
        if fits || current.text.is_empty() {
            current.text = longer;
        } else {
            parts.push(std::mem::replace(
                &mut current,
                Hint {
                    dimmed: hint.dimmed,
                    ..Hint::new(Vec::new(), word)
                },
            ));
        }
    }
    parts.push(current);
    parts
}

fn hint_text<'t>(ctx: &Ctx<'_>, text: &'t str, color: Rgba) -> Text<'t> {
    Text::new(ctx, text, FontRole::Ui, 13.0, color)
}

fn hint_name<'t>(ctx: &Ctx<'_>, name: &'t str, color: Rgba) -> Text<'t> {
    Text::new(ctx, name, FontRole::Item, 13.0, color)
}

fn hint_width(ctx: &Ctx<'_>, hint: &Hint) -> f32 {
    let gap = ctx.px(HINT_PART_GAP);
    let mut width = ctx.text_width(&hint_text(ctx, &hint.text, text::MUTED));
    if !hint.symbols.is_empty() {
        width += ctx.symbols_width(&hint.symbols, 3.0) + gap;
    }
    if hint.picture.is_some() {
        width += gap + ctx.px(HINT_PICTURE);
    }
    if let Some(name) = &hint.name {
        width += gap + ctx.text_width(&hint_name(ctx, name, text::MUTED));
    }
    width
}

/// The height of a line of hints: its text, or its highest symbol or item picture.
fn line_height(ctx: &Ctx<'_>, line: &[(Hint, f32)]) -> f32 {
    line.iter()
        .flat_map(|(hint, _)| {
            let symbols = hint.symbols.iter().map(|symbol| ctx.symbol_size(symbol).1);
            let picture = hint.picture.map(|_| ctx.px(HINT_PICTURE));
            symbols.chain(picture)
        })
        .fold(ctx.px(13.0 * 1.5), f32::max)
}

/// The height of lines of hints, with a clear gap between them.
fn lines_height(ctx: &Ctx<'_>, lines: &[Vec<(Hint, f32)>]) -> f32 {
    let heights: f32 = lines.iter().map(|line| line_height(ctx, line)).sum();
    #[expect(clippy::cast_precision_loss, reason = "a few lines")]
    let gaps = ctx.px(HINT_LINE_GAP) * lines.len().saturating_sub(1) as f32;
    heights + gaps
}

fn draw_hint_lines(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    lines: &[Vec<(Hint, f32)>],
    x: f32,
    top: f32,
    color: Rgba,
) {
    let gap = ctx.px(HINT_PART_GAP);
    let mut line_top = top;
    for line in lines {
        let line_h = line_height(ctx, line);
        let mid = line_top + line_h / 2.0;
        line_top += line_h + ctx.px(HINT_LINE_GAP);
        let mut left = x;
        for (hint, width) in line {
            if hint.dimmed {
                items.push(DrawItem::PushLayer(crate::Layer {
                    opacity: DIMMED_OPACITY,
                    filter: None,
                    cache: None,
                    transform: None,
                    fade: None,
                }));
            }
            let mut pen = ctx.symbols(items, &hint.symbols, left, mid, 3.0);
            if !hint.symbols.is_empty() {
                pen += gap;
            }
            let color = if hint.gold { gold::GOLD } else { color };
            let text = hint_text(ctx, &hint.text, color);
            let text_w = ctx.text_width(&text);
            items.push(ctx.text(pen, mid, text));
            pen += text_w;
            if let Some(tile) = hint.picture {
                let side = ctx.px(HINT_PICTURE);
                let center = PointF::new(pen + gap + side / 2.0, mid);
                items.push(item_picture(ctx, tile, center, HINT_PICTURE, 255));
                pen += gap + side;
            }
            if let Some(name) = &hint.name {
                items.push(ctx.text(pen + gap, mid, hint_name(ctx, name, color)));
            }
            if hint.dimmed {
                items.push(DrawItem::PopLayer);
            }
            left += width + ctx.px(16.0);
        }
    }
}

/// The prompt line in its own region (phone portrait): one line.
fn prompt_region(
    out: &mut HudOut,
    state: &HudState,
    ctx: &Ctx<'_>,
    rect: RectF,
    mode: InventoryMode,
) {
    let hints = foot_hints(state, mode);
    #[expect(clippy::cast_precision_loss, reason = "a few hints")]
    let gaps = ctx.px(16.0) * hints.len().saturating_sub(1) as f32;
    let fixed: f32 = hints
        .iter()
        .filter(|hint| hint.name.is_none())
        .map(|hint| hint_width(ctx, hint))
        .sum();
    let widths: Vec<_> = hints
        .iter()
        .map(|hint| hint.fit(ctx, rect.width - gaps - fixed))
        .map(|hint| {
            let width = hint_width(ctx, &hint);
            (hint, width)
        })
        .collect();
    let words: Vec<_> = widths.iter().map(|(hint, _)| hint.words()).collect();
    let top = rect.center().y - line_height(ctx, &widths) / 2.0;
    let mut items = vec![DrawItem::PushClip(Shape::Rect(rect))];
    draw_hint_lines(&mut items, ctx, &[widths], rect.x, top, text::LIGHT);
    items.push(DrawItem::PopClip);
    out.push_part(part_id::ITEM_PROMPT, outset(rect, 1.0), items);
    out.a11y.push(
        A11yNode::new(widget_id::ITEM_PROMPT, A11yRole::Label)
            .with_name(words.join(", "))
            .with_bounds(rect.round_out()),
    );
}

/// The name of an icon tile over the tile (`.inv-tooltip`), above the other parts.
fn tooltip(
    out: &mut HudOut,
    state: &HudState,
    ctx: &Ctx<'_>,
    plan: &ListPlan,
    mode: InventoryMode,
) {
    if mode.named {
        return;
    }
    let Some((index, item)) = state
        .tooltip
        .and_then(|index| state.items.get(index).map(|item| (index, item)))
    else {
        return;
    };
    let Some(place) = plan.items.get(index) else {
        return;
    };
    let line = Text {
        style: crate::TextStyle {
            weight: 600,
            ..ctx.style(FontRole::Ui, 13.0)
        },
        ..Text::new(ctx, &item.name, FontRole::Ui, 13.0, panel::P0)
    };
    let width = ctx.text_width(&line) + ctx.px(20.0);
    let height = ctx.px(13.0 * LINE_HEIGHT_EM + 10.0);
    let tip = ctx.popup_rect(*place, width, height, ctx.px(8.0));
    let shape = super::draw::round_rect(tip, ctx.px(8.0));
    let items = vec![
        shadow(
            0x7E_0E_00,
            shape.clone(),
            ctx.px(2.0),
            ctx.px(8.0),
            rgba(0, 0, 0, 0.5),
        ),
        DrawItem::Fill {
            shape,
            paint: Paint::Solid(text::LIGHT),
        },
        ctx.text(tip.x + ctx.px(10.0), tip.center().y, line),
    ];
    out.push_part(part_id::TOOLTIP, outset(tip, ctx.px(12.0)), items);
}

/// The picture under the pointer while an item is dragged (`.inv-drag-ghost`).
pub fn build_drag(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let Some(drag) = state.drag else {
        return;
    };
    let Some(item) = state.items.get(drag.item) else {
        return;
    };
    let side = super::health::picture_side(ctx.px(40.0));
    #[expect(clippy::cast_precision_loss, reason = "a small side")]
    let half = side as f32 / 2.0;
    let rect = RectF::new(drag.at.x - half, drag.at.y - half, 2.0 * half, 2.0 * half);
    let dest = rect.round_out();
    let picture = Image {
        texture: TextureId::Tiles,
        source: tile_source(item.tile),
        dest,
        rotation_deg: -8.0,
        opacity: 255,
    };
    let items = vec![
        // `filter: drop-shadow(0 6px 6px rgba(0, 0, 0, 0.6))`.
        DrawItem::ImageShadow(ImageShadow {
            cache: CacheKey(0xD8A6_0000_0000 | u64::from(item.tile)),
            image: picture,
            offset: PointF::new(0.0, ctx.px(6.0)),
            blur_px: ctx.px(12.0),
            color: rgba(0, 0, 0, 0.6),
        }),
        DrawItem::Image(picture),
    ];
    out.push_part(part_id::DRAG, outset(rect, ctx.px(24.0)), items);
}

#[cfg(test)]
mod fit_tests {
    use super::*;
    use crate::layout::{Viewport, compute_layout};

    /// The user saw item tooltips go out of the screen (2026-12-18): a popup stays inside
    /// the safe box, and goes below its anchor when there is no space above.
    #[test]
    fn a_popup_stays_inside_the_screen() {
        let viewport = Viewport::new(440.0, 796.0, 2.0).with_safe_area(crate::layout::Insets {
            top: 20.0,
            right: 10.0,
            bottom: 0.0,
            left: 10.0,
        });
        let layout = compute_layout(viewport);
        let ctx = Ctx::new(&layout, &super::super::tests::FakePainter);
        let safe = ctx.device(viewport.safe_box());
        let inside = |rect: RectF| {
            rect.x >= safe.x
                && rect.y >= safe.y
                && rect.x + rect.width <= safe.x + safe.width
                && rect.y + rect.height <= safe.y + safe.height
        };
        let (width, height, gap) = (300.0, 50.0, 16.0);
        let middle = RectF::new(380.0, 800.0, 80.0, 80.0);
        let placed = ctx.popup_rect(middle, width, height, gap);
        assert_eq!(placed.y, middle.y - gap - height, "above the anchor");
        assert_eq!(
            placed.center().x,
            middle.center().x,
            "in the middle of the anchor"
        );
        for anchor in [
            RectF::new(safe.x, 800.0, 80.0, 80.0),
            RectF::new(safe.x + safe.width - 80.0, 800.0, 80.0, 80.0),
            RectF::new(380.0, safe.y, 80.0, 80.0),
            RectF::new(380.0, safe.y + safe.height - 80.0, 80.0, 80.0),
        ] {
            let placed = ctx.popup_rect(anchor, width, height, gap);
            assert!(inside(placed), "{placed:?} for {anchor:?} inside {safe:?}");
        }
        let top = RectF::new(380.0, safe.y, 80.0, 80.0);
        assert_eq!(
            ctx.popup_rect(top, width, height, gap).y,
            top.y + 80.0 + gap,
            "below the anchor"
        );
    }

    #[test]
    fn the_use_hint_drops_the_name_then_the_picture_to_fit() {
        let layout = compute_layout(Viewport::new(1440.0, 900.0, 1.0));
        let ctx = Ctx::new(&layout, &super::super::tests::FakePainter);
        let full = Hint {
            picture: Some(510),
            name: Some("ROPE".into()),
            ..Hint::new(Vec::new(), "Use")
        };
        let no_name = Hint {
            name: None,
            ..full.clone()
        };
        let bare = Hint::new(Vec::new(), "Use");
        let fitted = |width| full.fit(&ctx, width);
        let whole = fitted(hint_width(&ctx, &full));
        assert!(whole.picture.is_some() && whole.name.is_some());
        let picture_only = fitted(hint_width(&ctx, &full) - 1.0);
        assert!(picture_only.picture.is_some() && picture_only.name.is_none());
        let use_only = fitted(hint_width(&ctx, &no_name) - 1.0);
        assert!(use_only.picture.is_none() && use_only.name.is_none());
        assert_eq!(use_only.text, bare.text);
    }
}
