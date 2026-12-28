//! The Map and Journal corner buttons: the Mapa item and the journal sprite, turned −3°,
//! with a key hint below (keyboard, gamepad) or a text label on the corner (mouse, touch). The map button is
//! dimmed until the player has the map item. Port of `parts/corner-buttons.js`.

use super::draw::{Ctx, Text, boxed, hit, outset};
use super::{ART_JOURNAL, HudOut, HudState, Symbol, part_id, tile_source, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::input::detect::InputKind;
use crate::input::prompts::PromptSymbol;
use crate::layout::{PARTS, Part as Region};
use crate::skin::Skin;
use crate::theme::{FontRole, gold, panel, rgba, text};
use crate::{
    CacheKey, DrawItem, Image, ImageShadow, IntRect, Paint, PartId, PointF, RectF, Rgba, TextureId,
    WidgetId,
};

/// The space between an icon and its key hint, and between the hint and the part below, in CSS px.
const HINT_GAP: f32 = 3.0;

struct Button<'a> {
    region: Region,
    part: PartId,
    id: WidgetId,
    label: &'static str,
    name: &'static str,
    texture: TextureId,
    source: IntRect,
    enabled: bool,
    prompt: Option<&'a PromptSymbol>,
    focus: u32,
}

pub fn build(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let keys = matches!(state.input, InputKind::Keyboard | InputKind::Gamepad);
    for button in [
        Button {
            region: Region::MapButton,
            part: part_id::MAP_BUTTON,
            id: widget_id::MAP_BUTTON,
            label: da_i18n::text("hud-map"),
            name: da_i18n::text("hud-world-map"),
            texture: TextureId::Tiles,
            source: tile_source(state.map_tile),
            enabled: state.map_available,
            prompt: state.map_prompt.as_ref().filter(|_| keys),
            focus: 60,
        },
        Button {
            region: Region::JournalButton,
            part: part_id::JOURNAL_BUTTON,
            id: widget_id::JOURNAL_BUTTON,
            label: da_i18n::text("hud-journal"),
            name: da_i18n::text("hud-journal"),
            texture: TextureId::Art,
            source: ART_JOURNAL,
            enabled: true,
            prompt: state.journal_prompt.as_ref().filter(|_| keys),
            focus: 61,
        },
    ] {
        corner_button(out, state, ctx, &button);
    }
}

fn corner_button(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>, button: &Button<'_>) {
    let Some(rect) = ctx.region(button.region) else {
        return;
    };
    let symbols = button.prompt.map(Ctx::prompt_symbols);
    let (rect, hint) = match &symbols {
        Some(symbols) => {
            let (rect, hint) = place_hint(ctx, button.region, rect, hint_size(ctx, symbols));
            (rect, Some(hint))
        }
        None => (rect, None),
    };
    let lit = button.enabled && (state.hover == Some(button.id) || state.focus == Some(button.id));
    // `transform: rotate(-3deg) scale(0.95)`: the turned square stays in its region.
    let side = rect.width.min(rect.height) * 0.95;
    let art = RectF::new(
        rect.center().x - side / 2.0,
        rect.center().y - side / 2.0,
        side,
        side,
    );
    let mut items = Vec::new();
    let picture = Image {
        texture: button.texture,
        source: button.source,
        dest: art.round_out(),
        rotation_deg: -3.0,
        opacity: if button.enabled { 255 } else { 102 },
    };
    // `filter: drop-shadow(0 4px 6px rgba(0, 0, 0, 0.5))`, and on hover or focus
    // `drop-shadow(0 0 6px …)` in the light of the skin: the shadow of the alpha of the art.
    let glow = if lit {
        Some((0.0, lit_glow(ctx.skin())))
    } else {
        button.enabled.then(|| (ctx.px(4.0), rgba(0, 0, 0, 0.5)))
    };
    if let Some((offset_y, color)) = glow {
        items.push(DrawItem::ImageShadow(ImageShadow {
            cache: CacheKey(0xC0_5D_00 | u64::from(button.part.0)),
            image: picture,
            offset: PointF::new(0.0, offset_y),
            blur_px: ctx.px(12.0),
            color,
        }));
    }
    items.push(DrawItem::Image(picture));
    let badge = if let (Some(symbols), Some(hint)) = (&symbols, hint) {
        ctx.symbols(&mut items, symbols, hint.x, hint.center().y, 3.0);
        hint
    } else {
        label(&mut items, ctx, rect, button)
    };
    let bounds = outset(rect, ctx.px(16.0)).union(&outset(badge, ctx.px(2.0)));
    out.push_part(button.part, bounds, items);
    out.hits.push(hit(button.id, rect, 1, Some(button.focus)));
    let mut node = A11yNode::new(button.id, A11yRole::Button)
        .with_name(button.name)
        .with_bounds(rect.round_out());
    node.disabled = !button.enabled;
    out.a11y.push(node);
}

/// The light round the icon on hover or focus: gold, or the blue of the holograms.
fn lit_glow(skin: Skin) -> Rgba {
    match skin {
        Skin::Expedition | Skin::Neutral => rgba(217, 164, 65, 0.8),
        Skin::DeepSpace => rgba(120, 205, 255, 0.8),
    }
}

fn hint_size(ctx: &Ctx<'_>, symbols: &[Symbol]) -> (f32, f32) {
    let height = symbols
        .iter()
        .map(|symbol| ctx.symbol_size(symbol).1)
        .fold(0.0, f32::max);
    (ctx.symbols_width(symbols, 3.0), height)
}

/// The place of an icon and of the key hint centered below it. Where the hint has no room, the
/// icon goes up with it as far as it can, and the hint covers the bottom of the icon.
fn place_hint(
    ctx: &Ctx<'_>,
    region: Region,
    icon: RectF,
    (width, height): (f32, f32),
) -> (RectF, RectF) {
    let gap = ctx.px(HINT_GAP);
    let safe = ctx.device(ctx.layout.viewport.safe_box());
    let regions = |skipped: [Region; 2]| {
        PARTS
            .into_iter()
            .filter(move |part| *part != region && !skipped.contains(part))
            .filter_map(|part| ctx.region(part))
            .collect::<Vec<_>>()
    };
    let others = regions([Region::Play, Region::View]);
    let icon_bottom = icon.y + icon.height;
    let mut hint = RectF::new(
        icon.center().x - width / 2.0,
        icon_bottom + gap,
        width,
        height,
    );
    let (mut left, mut right) = (safe.x, safe.x + safe.width);
    for beside in others
        .iter()
        .filter(|other| other.y < icon_bottom && overlap(other, &hint))
    {
        if beside.center().x > hint.center().x {
            right = right.min(beside.x);
        } else {
            left = left.max(beside.x + beside.width);
        }
    }
    hint.x = hint.x.min(right - width).max(left);

    let with_gap = RectF::new(hint.x, hint.y, width, height + gap);
    let limit = others
        .iter()
        .filter(|other| overlap(other, &with_gap))
        .map(|other| other.y - gap)
        .fold(safe.y + safe.height, f32::min);
    let up = (hint.y + height - limit).max(0.0);
    hint.y -= up;
    let ceiling = regions([Region::Play, Region::Play])
        .iter()
        .filter(|other| {
            other.y + other.height <= icon.y + 0.5
                && other.x + 0.5 < icon.x + icon.width
                && icon.x + 0.5 < other.x + other.width
        })
        .map(|other| other.y + other.height + gap)
        .fold(safe.y, f32::max);
    let raised = RectF {
        y: icon.y - up.min((icon.y - ceiling).max(0.0)),
        ..icon
    };
    (raised, hint)
}

/// More than half a device px of one rect is in the other.
fn overlap(a: &RectF, b: &RectF) -> bool {
    a.x + 0.5 < b.x + b.width
        && b.x + 0.5 < a.x + a.width
        && a.y + 0.5 < b.y + b.height
        && b.y + 0.5 < a.y + a.height
}

/// The label at the bottom right corner (`right: -6px; bottom: -6px`); gives its rect.
fn label(items: &mut Vec<DrawItem>, ctx: &Ctx<'_>, rect: RectF, button: &Button<'_>) -> RectF {
    let right = rect.x + rect.width + ctx.px(6.0);
    let bottom = rect.y + rect.height + ctx.px(6.0);
    // Next to Attack (touch layouts) the buttons are close together: the labels are smaller.
    let css = if ctx.layout.rects.attack.is_some() {
        9.0
    } else {
        10.0
    };
    let mut line = Text::new(ctx, button.label, FontRole::UiBold, css, text::LIGHT);
    line.style.letter_spacing_em = 0.08;
    let width = ctx.text_width(&line) + ctx.px(12.0);
    let height = ctx.px(css * super::draw::LINE_HEIGHT_EM + 4.0 + 3.0);
    let label = RectF::new(right - width, bottom - height, width, height);
    // The gold border, 2 px at the bottom: a gold box with the panel over it.
    items.extend(boxed(label, ctx.px(7.0), Paint::Solid(gold::GOLD), None));
    let face = RectF::new(
        label.x + ctx.px(1.0),
        label.y + ctx.px(1.0),
        label.width - ctx.px(2.0),
        label.height - ctx.px(3.0),
    );
    items.extend(boxed(face, ctx.px(6.0), Paint::Solid(panel::P3), None));
    items.push(ctx.caps_text(face.x + ctx.px(5.0), face.center().y, line));
    label
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::HudPainter;
    use crate::layout::{Insets, Viewport, compute_layout, phone_pad_layout};

    /// Each size of window, with a key and with a pad button: the hint covers no other part and
    /// at least two thirds of the icon show.
    #[test]
    fn a_key_hint_covers_no_other_part() {
        let painter: &dyn HudPainter = &crate::hud::tests::FakePainter;
        let notch = Insets {
            top: 0.0,
            right: 62.0,
            bottom: 21.0,
            left: 62.0,
        };
        for (tv, safe_area) in [
            (false, Insets::default()),
            (false, notch),
            (
                true,
                Insets {
                    top: 60.0,
                    right: 60.0,
                    bottom: 60.0,
                    left: 60.0,
                },
            ),
        ] {
            for (width, height) in (320..=2600)
                .step_by(40)
                .flat_map(|w| (320..=1600).step_by(40).map(move |h| (w, h)))
            {
                if tv && width <= height {
                    continue;
                }
                let viewport = Viewport::new(f64::from(width), f64::from(height), 1.0)
                    .with_tv(tv)
                    .with_safe_area(safe_area);
                for layout in std::iter::once(compute_layout(viewport))
                    .chain((!tv).then(|| phone_pad_layout(viewport)))
                {
                    if !layout.is_supported() {
                        continue;
                    }
                    let ctx = Ctx::new(&layout, painter);
                    for region in [Region::MapButton, Region::JournalButton] {
                        let Some(icon) = ctx.region(region) else {
                            continue;
                        };
                        for size in [(24.0, 24.0), (46.0, 24.0), (28.0, 28.0)] {
                            let size = (ctx.px(size.0), ctx.px(size.1));
                            let (new_icon, hint) = place_hint(&ctx, region, icon, size);
                            for part in PARTS {
                                if part == region || matches!(part, Region::Play | Region::View) {
                                    continue;
                                }
                                assert!(
                                    !ctx.region(part).is_some_and(|other| overlap(&other, &hint)),
                                    "{viewport:?}: {region:?} over {part:?}"
                                );
                            }
                            let bottom = new_icon.y + new_icon.height;
                            assert!(
                                hint.y > bottom - new_icon.height * 0.35,
                                "{viewport:?}: most of the icon of {region:?} shows"
                            );
                        }
                    }
                }
            }
        }
    }
}
