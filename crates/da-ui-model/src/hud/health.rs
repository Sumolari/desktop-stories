//! The health and weapon block, in three looks by region height: "rows" (ring, word, rule,
//! weapon), "small" (two rows in short regions) and "line" (one line). Port of `parts/health.js`.
//! Also the selected-item panel of the tvOS layout (T1): the item slot and name, a rule,
//! and the Use prompt, in the "rows" look.

use super::draw::{Ctx, Text, boxed, dark_panel, hit, outset, shadow};
use super::{DragState, HudItem, HudOut, HudState, part_id, tile_source, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::hud_geometry::{HealthState, health_state};
use crate::input::detect::InputKind;
use crate::layout::{LayoutKind, Part as Region};
use crate::theme::{CAPS_DROP_EM, FontRole, faded, gold, panel, rgba, text};
use crate::{Dash, DrawItem, Image, Paint, PointF, RectF, Shape, Stroke, TextStyle, TextureId};

/// Regions lower than this show health and weapon on one line.
const ONE_LINE_BELOW: f32 = 72.0;
/// Two-row regions lower than this use the "small" look.
const SMALL_ROWS_BELOW: f32 = 110.0;
/// One-line regions narrower than this (CSS px) use the sizes of the "small" look.
const NARROW_LINE_BELOW: f32 = 260.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Rows,
    Small,
    Line,
}

/// The sizes of one look, in CSS px.
struct Sizes {
    pad_x: f32,
    gap: f32,
    row_gap: f32,
    ring: f32,
    picture: f32,
    slot_radius: f32,
    label: f32,
    value: f32,
}

const fn sizes(look: Look) -> Sizes {
    match look {
        Look::Rows => Sizes {
            pad_x: 16.0,
            gap: 10.0,
            row_gap: 12.0,
            ring: 44.0,
            picture: 32.0,
            slot_radius: 10.0,
            label: 11.0,
            value: 15.0,
        },
        Look::Small => Sizes {
            pad_x: 10.0,
            gap: 6.0,
            row_gap: 6.0,
            ring: 28.0,
            picture: 22.0,
            slot_radius: 8.0,
            label: 10.0,
            value: 13.0,
        },
        Look::Line => Sizes {
            pad_x: 14.0,
            gap: 14.0,
            row_gap: 10.0,
            ring: 32.0,
            picture: 32.0,
            slot_radius: 8.0,
            label: 11.0,
            value: 15.0,
        },
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass over the block, top to bottom"
)]
pub fn build(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let Some(rect) = ctx.region(Region::Health) else {
        return;
    };
    let look = if rect.height / ctx.s < ONE_LINE_BELOW {
        Look::Line
    } else if ctx.layout.kind == LayoutKind::PhoneLandscape
        || rect.height / ctx.s < SMALL_ROWS_BELOW
    {
        Look::Small
    } else {
        Look::Rows
    };
    let narrow_line = look == Look::Line && rect.width / ctx.s < NARROW_LINE_BELOW;
    let z = if narrow_line {
        sizes(Look::Small)
    } else {
        sizes(look)
    };
    let health = health_state(state.health_level, state.health_points);
    let mut items = dark_panel(ctx, rect);
    let ring_side = ctx.px(z.ring);
    let (health_row, weapon_row) = match look {
        Look::Line => {
            let inner_w = rect.width - ctx.px(2.0 * z.pad_x + z.gap);
            let half = inner_w / 2.0;
            let top = rect.center().y - ring_side / 2.0;
            let health_row = RectF::new(rect.x + ctx.px(z.pad_x), top, half, ring_side);
            let weapon_row = RectF::new(health_row.x + half + ctx.px(z.gap), top, half, ring_side);
            let rule_x = health_row.x + half + ctx.px(z.gap) / 2.0;
            items.push(DrawItem::FillRect {
                rect: RectF::new(
                    rule_x,
                    rect.y + ctx.px(10.0),
                    ctx.px(1.0),
                    rect.height - ctx.px(20.0),
                )
                .round_out(),
                color: panel::LINE,
            });
            (health_row, weapon_row)
        }
        Look::Rows | Look::Small => {
            let content = 2.0 * ring_side + ctx.px(2.0 * z.gap + 1.0);
            let top = rect.center().y - content / 2.0;
            let width = rect.width - ctx.px(2.0 * z.pad_x);
            let x = rect.x + ctx.px(z.pad_x);
            let health_row = RectF::new(x, top, width, ring_side);
            let rule_y = top + ring_side + ctx.px(z.gap);
            items.push(DrawItem::FillRect {
                rect: RectF::new(x, rule_y, width, ctx.px(1.0)).round_out(),
                color: panel::LINE,
            });
            let weapon_row = RectF::new(x, rule_y + ctx.px(1.0 + z.gap), width, ring_side);
            (health_row, weapon_row)
        }
    };
    // Health row: ring, then label and word (rows) or label and percent (small, line).
    let ring = RectF::new(health_row.x, health_row.y, ring_side, ring_side);
    health_ring(
        &mut items,
        ctx,
        ring,
        &health,
        look == Look::Rows,
        state.health_roll,
    );
    let text_x = ring.x + ring_side + ctx.px(z.row_gap);
    let text_w = (health_row.x + health_row.width - text_x).max(0.0);
    let value = if look == Look::Rows {
        Value::Text(Text::new(
            ctx,
            health.word,
            FontRole::Item,
            z.value,
            text::LIGHT,
        ))
    } else {
        Value::Percent(
            Text::new(ctx, "", FontRole::Ui, 13.0, text::LIGHT),
            health.percent,
            state.health_roll,
        )
    };
    label_value(
        &mut items,
        ctx,
        (text_x, text_w, health_row.center().y),
        (!narrow_line).then(|| {
            (
                label_text(ctx, da_i18n::text("hud-health"), z.label, look),
                text::MUTED,
            )
        }),
        value,
    );
    // Weapon row. A dragged weapon, or else a selected weapon, shows in the box as the
    // weapon to equip.
    let dragged = state.drag.filter(|drag| is_weapon(state, drag));
    let to_equip = dragged.map(|drag| drag.item).or_else(|| {
        state.selected.filter(|&index| {
            state
                .items
                .get(index)
                .is_some_and(|item| item.kind == super::ItemKind::Weapon)
        })
    });
    let ghost = to_equip.map(|index| {
        (
            state.items[index].tile,
            dragged.is_some_and(|drag| drag.over_weapon),
        )
    });
    let slot = RectF::new(weapon_row.x, weapon_row.y, ring_side, ring_side);
    weapon_slot(&mut items, ctx, slot, &z, state.weapon.as_ref(), ghost);
    let shown_tile = ghost
        .map(|(tile, _)| tile)
        .or(state.weapon.as_ref().map(|w| w.tile));
    let name = match (to_equip, &state.weapon) {
        (Some(index), _) => state.items[index].name.clone(),
        (None, Some(weapon)) => weapon.name.clone(),
        (None, None) => da_i18n::text("hud-weapon-none").to_owned(),
    };
    // With keys or a gamepad, the prompt of "use item" shows between the two parts.
    let use_symbols = match &state.item_prompts.use_item {
        Some(prompt)
            if dragged.is_none()
                && ghost.is_some()
                && matches!(state.input, InputKind::Keyboard | InputKind::Gamepad) =>
        {
            Ctx::prompt_symbols(prompt)
        }
        _ => Vec::new(),
    };
    let label = da_i18n::text(match (dragged, ghost, state.input) {
        (Some(_), _, _) => "hud-weapon-drop",
        (None, None, _) => "hud-weapon",
        (None, Some(_), _) if !use_symbols.is_empty() => "hud-weapon-dot",
        (None, Some(_), InputKind::Keyboard | InputKind::Gamepad) => "hud-weapon-use",
        (None, Some(_), InputKind::Mouse | InputKind::Touch) => "hud-weapon-drag",
    });
    let label_color = if ghost.is_some() {
        gold::GOLD
    } else {
        text::MUTED
    };
    let mut value_color = if shown_tile.is_none() {
        faded(text::LIGHT, 0.4)
    } else {
        text::LIGHT
    };
    if ghost.is_some() {
        value_color = faded(value_color, 0.6);
    }
    let text_x = slot.x + ring_side + ctx.px(z.row_gap);
    let mut text_w = (weapon_row.x + weapon_row.width - text_x).max(0.0);
    if let Some(charge) = state.weapon_charge.filter(|_| ghost.is_none()) {
        let width = ctx.px(CHARGE_WIDTH);
        let right = weapon_row.x + weapon_row.width;
        let column = RectF::new(right - width, slot.y, width, slot.height);
        charge_column(&mut items, ctx, column, charge);
        text_w = (text_w - width - ctx.px(z.row_gap)).max(0.0);
    }
    let label_end = label_value(
        &mut items,
        ctx,
        (text_x, text_w, weapon_row.center().y),
        (!narrow_line).then(|| (label_text(ctx, label, z.label, look), label_color)),
        Value::Text(Text::new(ctx, &name, FontRole::Item, z.value, value_color)),
    );
    if let (Some((end, mid)), false) = (label_end, use_symbols.is_empty()) {
        let gap = ctx.px(HINT_GAP);
        let to_equip_text = Text {
            color: label_color,
            ..label_text(ctx, da_i18n::text("hud-to-equip"), z.label, look)
        };
        let capitals_mid = mid - to_equip_text.style.size_px * CAPS_DROP_EM;
        let end = ctx.symbols(&mut items, &use_symbols, end + gap, capitals_mid, HINT_GAP);
        let to_equip_text = to_equip_text.max((text_x + text_w - end - gap).max(0.0));
        items.push(ctx.text(end + gap, mid, to_equip_text));
    }
    out.push_part(part_id::HEALTH, outset(rect, ctx.px(12.0)), items);
    out.hits.push(hit(widget_id::WEAPON, weapon_row, 1, None));
    let weapon_name = state.weapon.as_ref().map_or_else(
        || da_i18n::text("hud-weapon-none-lower").to_owned(),
        |weapon| {
            if weapon.name.trim().is_empty() {
                da_i18n::text("hud-weapon").to_owned()
            } else {
                weapon.name.clone()
            }
        },
    );
    out.a11y.push(
        A11yNode::new(widget_id::HEALTH, A11yRole::Group)
            .with_name(da_i18n::text("hud-health-and-weapon"))
            .with_bounds(rect.round_out())
            .with_children([
                A11yNode::new(widget_id::HEALTH_RING, A11yRole::Image)
                    .with_name(da_i18n::text_with(
                        "hud-health-percent",
                        &[
                            ("percent", u32::from(health.percent).into()),
                            ("state", health.word.into()),
                        ],
                    ))
                    .with_bounds(ring.round_out()),
                A11yNode::new(widget_id::WEAPON, A11yRole::Label)
                    .with_name(da_i18n::text_with(
                        "hud-weapon-named",
                        &[("name", weapon_name.as_str().into())],
                    ))
                    .with_bounds(weapon_row.round_out()),
            ]),
    );
}

fn is_weapon(state: &HudState, drag: &DragState) -> bool {
    state
        .items
        .get(drag.item)
        .is_some_and(|item| item.kind == super::ItemKind::Weapon)
}

const CHARGE_WIDTH: f32 = 12.0;
const CHARGE_STEPS: u16 = 8;

/// The charge of the weapon as a column of steps that empties from the top. One step stays
/// until the charge is 0. The original has a bar of 7 × 30 px beside the weapon.
fn charge_column(items: &mut Vec<DrawItem>, ctx: &Ctx<'_>, rect: RectF, (left, full): (u16, u16)) {
    let lit = (u32::from(left) * u32::from(CHARGE_STEPS)).div_ceil(u32::from(full.max(1)));
    let pitch = rect.height / f32::from(CHARGE_STEPS);
    let step = pitch * 0.68;
    for index in 0..CHARGE_STEPS {
        let bottom = rect.y + rect.height - f32::from(index) * pitch;
        let color = if u32::from(index) < lit {
            gold::GOLD
        } else {
            panel::LINE_STRONG
        };
        items.extend(boxed(
            RectF::new(rect.x, bottom - step, rect.width, step),
            ctx.px(1.5),
            Paint::Solid(color),
            None,
        ));
    }
}

/// The gap between the parts of the "use to equip" label, in CSS px.
const HINT_GAP: f32 = 4.0;

/// The height of [`item_row`] in CSS px (the weapon slot of the rows look).
pub(crate) const ITEM_ROW_HEIGHT: f32 = sizes(Look::Rows).ring;

/// A row as the weapon row of the rows look, for the selected item: the gold slot with the
/// picture, then `label` over the name ("None", faded, with no item). `row` is in device px.
pub(crate) fn item_row(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    row: RectF,
    label: &str,
    item: Option<&HudItem>,
) {
    let z = sizes(Look::Rows);
    let side = ctx.px(z.ring);
    let slot = RectF::new(row.x, row.center().y - side / 2.0, side, side);
    weapon_slot(items, ctx, slot, &z, item, None);
    let (name, color) = item.map_or(
        (da_i18n::text("hud-item-none"), faded(text::LIGHT, 0.4)),
        |item| (item.name.as_str(), text::LIGHT),
    );
    let text_x = slot.x + side + ctx.px(z.row_gap);
    label_value(
        items,
        ctx,
        (
            text_x,
            (row.x + row.width - text_x).max(0.0),
            row.center().y,
        ),
        Some((label_text(ctx, label, z.label, Look::Rows), text::MUTED)),
        Value::Text(Text::new(ctx, name, FontRole::Item, z.value, color)),
    );
}

fn label_text<'a>(ctx: &Ctx<'_>, label: &'a str, css: f32, look: Look) -> Text<'a> {
    let mut line = Text::new(ctx, label, FontRole::Label, css, text::MUTED);
    if look == Look::Small {
        line.style.letter_spacing_em = 0.08;
    }
    line
}

/// A label over a value (`.hud-text`: a column with a 2 px gap), centered on `mid`. With no
/// label (a narrow line), only the value.
/// The value of a row: text, or the health percent with its roll (in the style of the text).
enum Value<'a> {
    Text(Text<'a>),
    Percent(Text<'a>, u8, Option<super::roller::HealthRoll>),
}

impl Value<'_> {
    fn style(&self) -> &TextStyle {
        match self {
            Self::Text(text) | Self::Percent(text, ..) => &text.style,
        }
    }

    fn draw(self, items: &mut Vec<DrawItem>, ctx: &Ctx<'_>, x: f32, mid: f32, width: f32) {
        match self {
            Self::Text(text) => items.push(ctx.text(x, mid, text.max(width))),
            Self::Percent(template, percent, roll) => {
                super::roller::number(
                    items,
                    ctx,
                    &template,
                    (super::roller::Anchor::Left(x), mid, false),
                    percent,
                    " %",
                    roll,
                );
            }
        }
    }
}

/// Gives the right side and the middle of the label, if it shows.
fn label_value(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    (x, width, mid): (f32, f32, f32),
    label: Option<(Text<'_>, crate::Rgba)>,
    value: Value<'_>,
) -> Option<(f32, f32)> {
    let Some((label, label_color)) = label else {
        value.draw(items, ctx, x, mid, width);
        return None;
    };
    let line_h = |style: &TextStyle| style.size_px * super::draw::LINE_HEIGHT_EM;
    let label_h = line_h(&label.style);
    let value_h = line_h(value.style());
    let top = mid - (label_h + ctx.px(2.0) + value_h) / 2.0;
    let label = Text {
        color: label_color,
        ..label
    }
    .max(width);
    let label_end = x + ctx.text_width(&label).min(width);
    items.push(ctx.text(x, top + label_h / 2.0, label));
    value.draw(
        items,
        ctx,
        x,
        top + label_h + ctx.px(2.0) + value_h / 2.0,
        width,
    );
    Some((label_end, top + label_h / 2.0))
}

/// The health ring (`healthRing` of `health.js`, view box 96 × 96): the edge circles, the
/// rest ring, the damage arc from the top clockwise, and in the "rows" look the percent.
pub fn health_ring(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    rect: RectF,
    health: &HealthState,
    number: bool,
    roll: Option<super::roller::HealthRoll>,
) {
    let k = rect.width / 96.0;
    let center = rect.center();
    let edge = |radius: f32| DrawItem::Stroke {
        shape: Shape::Ellipse(RectF::new(
            center.x - radius * k,
            center.y - radius * k,
            2.0 * radius * k,
            2.0 * radius * k,
        )),
        stroke: Stroke::new(2.0 * k, Paint::Solid(panel::LINE_STRONG)),
    };
    items.push(edge(47.0));
    items.push(ring_arc(center, k, 0.0, 360.0, health.colors.rest));
    #[expect(clippy::cast_possible_truncation, reason = "a fraction from 0 to 1")]
    let sweep = (health.damage_fraction * 360.0) as f32;
    if sweep > 0.0 {
        items.push(ring_arc(center, k, -90.0, sweep, health.colors.damage));
    }
    items.push(edge(33.0));
    if number {
        let mut template = Text::new(ctx, "", FontRole::UiBold, 28.0 * k / ctx.s, text::LIGHT);
        template.style.letter_spacing_em = 0.0;
        super::roller::number(
            items,
            ctx,
            &template,
            (super::roller::Anchor::Center(center.x), center.y, true),
            health.percent,
            "",
            roll,
        );
    }
}

fn ring_arc(center: PointF, k: f32, start: f32, sweep: f32, color: crate::Rgba) -> DrawItem {
    DrawItem::Fill {
        shape: Shape::RingArc {
            center,
            inner_radius: 34.0 * k,
            outer_radius: 46.0 * k,
            start_deg: start,
            sweep_deg: sweep,
        },
        paint: Paint::Solid(color),
    }
}

/// The weapon box: a gold border with the weapon picture, a dashed border when empty, and
/// the drop look while a weapon is dragged.
fn weapon_slot(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    slot: RectF,
    z: &Sizes,
    weapon: Option<&HudItem>,
    ghost: Option<(u16, bool)>,
) {
    let radius = ctx.px(z.slot_radius);
    let border = ctx.px(2.0);
    let dashed = Stroke {
        dash: Some(Dash {
            on: ctx.px(6.0),
            off: ctx.px(4.0),
            offset: 0.0,
        }),
        ..Stroke::new(border, Paint::Solid(panel::LINE_STRONG))
    };
    let inner = super::draw::inset(slot, border / 2.0);
    let shape = super::draw::round_rect(inner, radius - border / 2.0);
    let tile = match ghost {
        Some((tile, over)) => {
            items.push(shadow(
                0x4E_A9_00,
                super::draw::round_rect(slot, radius),
                0.0,
                ctx.px(12.0),
                rgba(217, 164, 65, 0.45),
            ));
            items.push(DrawItem::Fill {
                shape: super::draw::round_rect(slot, radius),
                paint: Paint::Solid(rgba(217, 164, 65, if over { 0.3 } else { 0.14 })),
            });
            items.push(DrawItem::Stroke {
                shape,
                stroke: Stroke {
                    paint: Paint::Solid(gold::GOLD),
                    ..dashed
                },
            });
            Some((tile, 115))
        }
        None => {
            if let Some(weapon) = weapon {
                items.extend(boxed(
                    slot,
                    radius,
                    Paint::Solid(crate::Rgba { a: 0, ..panel::P2 }),
                    Some((border, gold::GOLD)),
                ));
                Some((weapon.tile, 255))
            } else {
                items.push(DrawItem::Stroke {
                    shape,
                    stroke: dashed,
                });
                None
            }
        }
    };
    if let Some((tile, opacity)) = tile {
        items.push(item_picture(ctx, tile, slot.center(), z.picture, opacity));
    }
}

/// An item picture of `css` px centered on `center`, at a whole scale of the 32 px tile when
/// it can be (pixel art stays sharp).
pub fn item_picture(ctx: &Ctx<'_>, tile: u16, center: PointF, css: f32, opacity: u8) -> DrawItem {
    let side = picture_side(ctx.px(css));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "screen coordinates fit in i32 and f32"
    )]
    let dest = crate::IntRect::new(
        (center.x - side as f32 / 2.0).round() as i32,
        (center.y - side as f32 / 2.0).round() as i32,
        side,
        side,
    );
    DrawItem::Image(Image {
        texture: TextureId::Tiles,
        source: tile_source(tile),
        dest,
        rotation_deg: 0.0,
        opacity,
    })
}

/// The side of a picture of `device` px: a whole multiple of 32 when one fits within 25 %,
/// else the rounded size.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a picture side is small and positive"
)]
pub fn picture_side(device: f32) -> u32 {
    let tile = 32.0;
    let multiple = (device / tile).round().max(1.0) * tile;
    if (multiple - device).abs() <= device * 0.25 {
        multiple as u32
    } else {
        device.round().max(1.0) as u32
    }
}
