//! The seed field of New game while it has the focus: the dark layer over the screen, and
//! the digit pad (1 to 5, 6 to 0, then ⌫ and Done) over it. The pad shows under the field
//! on a wide window, and from the bottom of a narrow one.

use super::widget_id;
use crate::a11y::{A11yNode, A11yRole};
use crate::dialogs::{SeedKey, SeedPad};
use crate::hud::draw::{Ctx, Text, boxed, focus_ring, hit};
use crate::screens::sheet::{SheetOut, Spotlight};
use crate::theme::{FontRole, faded, gold, panel, text as text_color};
use crate::{DrawItem, FontFamily, Paint, PathCmd, PointF, RectF, Shape, Stroke, TextStyle};
use crate::{LineCap, WidgetId};

/// The space round the keys, between them, and the height of a key (CSS px). 44 px is
/// the smallest touch target of Apple.
const PAD: f32 = 10.0;
const GAP: f32 = 6.0;
const KEY_HEIGHT: f32 = 44.0;
/// The space between the field and a pad under it (CSS px).
const UNDER_FIELD: f32 = 8.0;
/// The window width (CSS px) under which the pad comes from the bottom of the window.
const BOTTOM_PAD_WIDTH: f32 = 600.0;
/// The opacity of Done while the field is not complete.
const OFF: f32 = 0.45;

/// The id of the hit region and node of `key`.
#[must_use]
pub const fn key_id(key: SeedKey) -> WidgetId {
    match key {
        SeedKey::Digit(digit) => WidgetId(widget_id::SEED_DIGIT_FIRST.0 + digit as u64),
        SeedKey::Delete => widget_id::SEED_DELETE,
        SeedKey::Done => widget_id::SEED_DONE,
    }
}

/// The key of the control `id`, if it is a key of the pad.
#[must_use]
pub fn key_of(id: WidgetId) -> Option<SeedKey> {
    SeedKey::ALL.into_iter().find(|&key| key_id(key) == id)
}

/// The hit regions of a field in the spotlight: the window (a press there leaves the
/// field) and the field over it. Then the pad, when it shows.
pub fn spotlight(
    draw: &Ctx<'_>,
    out: &mut SheetOut,
    spotlight: &Spotlight,
    pad: Option<SeedPad>,
    done: bool,
    z: i32,
) {
    out.hits
        .push(hit(widget_id::SEED_OUTSIDE, spotlight.window, z, None));
    out.hits
        .push(hit(widget_id::SEED, spotlight.field, z + 1, None));
    if let Some(pad) = pad {
        draw_pad(draw, out, spotlight, pad, done, z + 2);
    }
}

fn draw_pad(
    draw: &Ctx<'_>,
    out: &mut SheetOut,
    spotlight: &Spotlight,
    pad: SeedPad,
    done: bool,
    z: i32,
) {
    let (field, window) = (spotlight.field, spotlight.window);
    let height = draw.px(2.0 * PAD + 3.0 * KEY_HEIGHT + 2.0 * GAP);
    let bottom = window.width < draw.px(BOTTOM_PAD_WIDTH);
    let rect = if bottom {
        RectF::new(
            window.x,
            window.y + window.height - height,
            window.width,
            height,
        )
    } else {
        let below = field.y + field.height + draw.px(UNDER_FIELD);
        let y = if below + height <= window.y + window.height {
            below
        } else {
            field.y - draw.px(UNDER_FIELD) - height
        };
        RectF::new(field.x, y, field.width, height)
    };
    let radius = draw.px(14.0);
    out.items.extend(boxed(
        rect,
        radius,
        Paint::Solid(panel::P0),
        Some((draw.px(1.0), faded(gold::GOLD, 0.45))),
    ));
    let inner = RectF::new(
        rect.x + draw.px(PAD),
        rect.y + draw.px(PAD),
        rect.width - draw.px(2.0 * PAD),
        rect.height - draw.px(2.0 * PAD),
    );
    let gap = draw.px(GAP);
    let key_w = (inner.width - 4.0 * gap) / 5.0;
    let key_h = draw.px(KEY_HEIGHT);
    let half = (inner.width - gap) / 2.0;
    let mut children = Vec::new();
    for (index, key) in SeedKey::ALL.into_iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "twelve keys")]
        let (row, column) = ((index / 5) as f32, (index % 5) as f32);
        let key_rect = match key {
            SeedKey::Digit(_) => RectF::new(
                inner.x + column * (key_w + gap),
                inner.y + row * (key_h + gap),
                key_w,
                key_h,
            ),
            SeedKey::Delete => RectF::new(inner.x, inner.y + 2.0 * (key_h + gap), half, key_h),
            SeedKey::Done => RectF::new(
                inner.x + half + gap,
                inner.y + 2.0 * (key_h + gap),
                half,
                key_h,
            ),
        };
        let on = key != SeedKey::Done || done;
        draw_key(draw, &mut out.items, key, key_rect, on);
        if pad.focus == Some(key) {
            out.items.push(focus_ring(draw, key_rect, draw.px(10.0)));
        }
        out.hits.push(hit(key_id(key), key_rect, z, None));
        let mut node = A11yNode::new(key_id(key), A11yRole::Button)
            .with_name(key_name(key))
            .with_bounds(key_rect.round_out());
        node.disabled = !on;
        node.clickable = on;
        children.push(node);
    }
    if let Some(dialog) = out.node.as_mut() {
        dialog.children.push(
            A11yNode::new(widget_id::SEED_PAD, A11yRole::Group)
                .with_name(da_i18n::text("seed-digits"))
                .with_bounds(rect.round_out())
                .with_children(children),
        );
    }
}

/// The accessible name of `key`.
fn key_name(key: SeedKey) -> &'static str {
    match key {
        SeedKey::Digit(digit) => {
            const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
            DIGITS[(digit % 10) as usize]
        }
        SeedKey::Delete => da_i18n::text("seed-delete"),
        SeedKey::Done => da_i18n::text("seed-done"),
    }
}

fn draw_key(draw: &Ctx<'_>, items: &mut Vec<DrawItem>, key: SeedKey, rect: RectF, on: bool) {
    let radius = draw.px(10.0);
    match key {
        SeedKey::Done if on => {
            items.extend(boxed(rect, radius, Paint::Solid(gold::GOLD), None));
        }
        _ => {
            let alpha = if on { 1.0 } else { OFF };
            items.extend(boxed(
                rect,
                radius,
                Paint::Solid(faded(panel::P3, alpha)),
                Some((draw.px(1.0), faded(panel::LINE_STRONG, alpha))),
            ));
        }
    }
    let mid = rect.center();
    match key {
        SeedKey::Digit(digit) => {
            let mut buffer = [0; 4];
            let words: &str = char::from(b'0' + digit % 10).encode_utf8(&mut buffer);
            let base = Text::new(draw, words, FontRole::Ui, 20.0, text_color::LIGHT);
            let text = Text {
                style: TextStyle {
                    family: FontFamily::Mono,
                    weight: 600,
                    ..base.style
                },
                ..base
            };
            let width = draw.text_width(&text);
            items.push(draw.text(mid.x - width / 2.0, mid.y, text));
        }
        SeedKey::Delete => items.extend(delete_icon(draw, mid)),
        SeedKey::Done => {
            let color = if on {
                panel::P0
            } else {
                faded(text_color::LIGHT, OFF)
            };
            let text = Text::new(
                draw,
                da_i18n::text("seed-done"),
                FontRole::Button,
                15.0,
                color,
            );
            let width = draw.text_width(&text);
            items.push(draw.text(mid.x - width / 2.0, mid.y, text));
        }
    }
}

/// ⌫ as lines: a tag that points left, with an ✕ in it, 22 × 16 px round `mid`.
fn delete_icon(draw: &Ctx<'_>, mid: PointF) -> [DrawItem; 2] {
    let p = |x: f32, y: f32| PointF::new(mid.x + draw.px(x), mid.y + draw.px(y));
    let stroke = || Stroke {
        cap: LineCap::Round,
        ..Stroke::new(draw.px(1.75), Paint::Solid(text_color::LIGHT))
    };
    [
        DrawItem::Stroke {
            shape: Shape::Polygon(vec![
                p(-11.0, 0.0),
                p(-5.0, -8.0),
                p(11.0, -8.0),
                p(11.0, 8.0),
                p(-5.0, 8.0),
            ]),
            stroke: stroke(),
        },
        DrawItem::Stroke {
            shape: Shape::Path(vec![
                PathCmd::MoveTo(p(-1.0, -3.5)),
                PathCmd::LineTo(p(6.0, 3.5)),
                PathCmd::MoveTo(p(6.0, -3.5)),
                PathCmd::LineTo(p(-1.0, 3.5)),
            ]),
            stroke: stroke(),
        },
    ]
}
