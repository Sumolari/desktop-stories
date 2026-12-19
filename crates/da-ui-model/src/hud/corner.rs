//! The Map and Journal corner buttons: the Mapa item and the journal sprite, turned −3°,
//! with a key badge (keyboard, gamepad) or a text label (mouse, touch). The map button is
//! dimmed until the player has the map item. Port of `parts/corner-buttons.js`.

use super::draw::{Ctx, Text, boxed, hit, outset};
use super::{ART_JOURNAL, HudOut, HudState, MAP_TILE, part_id, tile_source, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::input::detect::InputKind;
use crate::input::prompts::PromptSymbol;
use crate::layout::Part as Region;
use crate::theme::{FontRole, gold, panel, rgba, text};
use crate::{
    CacheKey, DrawItem, Image, ImageShadow, IntRect, Paint, PartId, PointF, RectF, TextureId,
    WidgetId,
};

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
            source: tile_source(MAP_TILE),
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
    // `drop-shadow(0 0 6px rgba(217, 164, 65, 0.8))`: the shadow of the alpha of the art.
    let glow = if lit {
        Some((0.0, rgba(217, 164, 65, 0.8)))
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
    let badge = badge(&mut items, ctx, rect, button);
    let bounds = outset(rect, ctx.px(16.0)).union(&outset(badge, ctx.px(2.0)));
    out.push_part(button.part, bounds, items);
    out.hits.push(hit(button.id, rect, 1, Some(button.focus)));
    let mut node = A11yNode::new(button.id, A11yRole::Button)
        .with_name(button.name)
        .with_bounds(rect.round_out());
    node.disabled = !button.enabled;
    out.a11y.push(node);
}

/// The badge at the bottom right corner (`right: -6px; bottom: -6px`); gives its rect.
fn badge(items: &mut Vec<DrawItem>, ctx: &Ctx<'_>, rect: RectF, button: &Button<'_>) -> RectF {
    let right = rect.x + rect.width + ctx.px(6.0);
    let bottom = rect.y + rect.height + ctx.px(6.0);
    if let Some(prompt) = button.prompt {
        let symbols = Ctx::prompt_symbols(prompt);
        let width = ctx.symbols_width(&symbols, 3.0);
        let height = symbols
            .iter()
            .map(|symbol| ctx.symbol_size(symbol).1)
            .fold(0.0, f32::max);
        ctx.symbols(items, &symbols, right - width, bottom - height / 2.0, 3.0);
        return RectF::new(right - width, bottom - height, width, height);
    }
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
