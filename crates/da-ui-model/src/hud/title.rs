//! The title block: the game name and the top bar (debug badge, sound button, Options
//! button). Port of `parts/title.js`. The pause shows over the play area (see `super::paused`).
//!
//! The name is a picture of the game when the host gives one ([`TitleArt`], through
//! `Ui::set_title_art`), else text. So the UI has no art of a game.

use super::draw::{
    Ctx, LINE_HEIGHT_EM, Text, boxed, dark_panel, focus_ring, hit, hit_circle, outset,
};
use super::{HudOut, HudState, part_id, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::layout::{Part as Region, TitleLook};
use crate::skin::Skin;
use crate::theme::{FontRole, gold, ink, panel, size, text};
use crate::{Dash, DrawItem, LineCap, LineJoin, Paint, PathCmd, PointF, RectF, Shape, Stroke};

/// The name in the title block.
pub const GAME_NAME: &str = "Desktop Stories";
/// The name on two lines, for the size of the logo box.
const NAME_LINES: [&str; 2] = ["Desktop", "Stories"];
/// The smallest round button.
const MIN_BUTTON: f32 = 24.0;

/// A picture of the game name that the title block shows in place of the text: vector art
/// that keeps its aspect and fills the room of the name.
#[derive(Clone, Copy, Debug)]
pub struct TitleArt {
    /// The width and height of the art in its own units, for a skin.
    pub size: fn(Skin) -> (f32, f32),
    /// The draw items of the art in a place (device px) with the aspect of `size`, for a
    /// skin.
    pub draw: fn(RectF, Skin) -> Vec<DrawItem>,
    /// The license notice of the art, which About shows first (empty: no notice).
    pub notice: &'static str,
}

impl PartialEq for TitleArt {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::fn_addr_eq(self.size, other.size)
            && std::ptr::fn_addr_eq(self.draw, other.draw)
            && self.notice == other.notice
    }
}

impl TitleArt {
    /// The place of the art in `room` (device px): as large as fits, at the left side and
    /// in the middle from top to bottom.
    fn fit(&self, room: RectF, skin: Skin) -> RectF {
        let (width, height) = (self.size)(skin);
        let k = (room.width / width).min(room.height / height);
        RectF::new(
            room.x,
            room.y + (room.height - height * k) / 2.0,
            width * k,
            height * k,
        )
    }
}

/// The places of the title block items, in device px.
struct Geometry {
    rect: RectF,
    /// The place of the art (`HudState::title_art`), in the room of the name on one or two
    /// lines; `None`: the name is text.
    logo: Option<RectF>,
    /// The text of the name, when there is no art: each line with the y of its middle.
    name_x: f32,
    name_lines: Vec<(&'static str, f32)>,
    name_css: f32,
    name_max: f32,
    /// The place of the name (the art or the text), for the accessibility heading.
    heading: RectF,
    sound: RectF,
    options: RectF,
    options_css: f32,
    badge: Option<RectF>,
}

/// The lines of the name and their size in CSS px: one line when it fits in `room` (device
/// px) and `two_lines` is false, else two lines, smaller when a word does not fit. `max_css`
/// is the largest size that the height of the block allows for two lines.
fn name_lines(
    ctx: &Ctx<'_>,
    room: f32,
    css: f32,
    max_css: f32,
    two_lines: bool,
) -> (Vec<&'static str>, f32) {
    let width = |words: &str, css: f32| {
        ctx.text_width(&Text::new(ctx, words, FontRole::Title, css, gold::GOLD))
    };
    if !two_lines && width(GAME_NAME, css) <= room {
        return (vec![GAME_NAME], css);
    }
    let widest = NAME_LINES
        .iter()
        .map(|words| width(words, css))
        .fold(0.0, f32::max);
    // 1 % less, so that rounding does not make the line longer than the room.
    let fit = if widest > room {
        css * room / widest * 0.99
    } else {
        css
    };
    (NAME_LINES.to_vec(), fit.min(max_css).min(css))
}

#[expect(clippy::cast_precision_loss, reason = "one or two lines")]
fn geometry(state: &HudState, ctx: &Ctx<'_>, rect: RectF) -> Geometry {
    let height = rect.height / ctx.s;
    // The bar looks (`layout::TitleLook::Bar`, `PaddedBar`) have the name on two lines and the
    // buttons on its right; higher blocks that are too narrow for a bar have the name over the
    // buttons.
    #[expect(clippy::cast_possible_truncation, reason = "a width in CSS px")]
    let bar_fits = rect.width / ctx.s >= TitleLook::bar_width() as f32;
    let stacked = height >= 64.0 && !bar_fits;
    let (pad_y, pad_x, css, gap) = if height >= 96.0 {
        (12.0, 16.0, 20.0, 8.0)
    } else if stacked {
        (8.0, 10.0, 16.0, 6.0)
    } else {
        (6.0, 12.0, 16.0, 8.0)
    };
    let start = rect.x + ctx.px(pad_x);
    let right = rect.x + rect.width - ctx.px(pad_x);
    // The stacked look puts the name over the buttons: the name lines come first.
    let stacked_name = stacked.then(|| {
        let max_css = (height - 2.0 * pad_y - gap - MIN_BUTTON) / (2.0 * LINE_HEIGHT_EM);
        // A logo keeps the room of two lines, as for the older, longer name.
        name_lines(ctx, right - start, css, max_css, state.title_art.is_some())
    });
    let name_block = stacked_name.as_ref().map_or(0.0, |(lines, css)| {
        lines.len() as f32 * css * LINE_HEIGHT_EM
    });
    let button = if stacked {
        height - 2.0 * pad_y - name_block - gap
    } else {
        height - 2.0 * pad_y
    }
    .clamp(MIN_BUTTON, size::ROUND_BUTTON);
    let bar_top = if stacked {
        rect.y + rect.height - ctx.px(pad_y + button)
    } else {
        rect.y + (rect.height - ctx.px(button)) / 2.0
    };
    let bar_mid = bar_top + ctx.px(button) / 2.0;
    let options_css = if button >= 40.0 { 15.0 } else { 13.0 };
    let label = Text::new(
        ctx,
        da_i18n::text("hud-options"),
        FontRole::Button,
        options_css,
        text::LIGHT,
    );
    let options_w = ctx.text_width(&label) + ctx.px(if button >= 40.0 { 32.0 } else { 20.0 });
    let options = RectF::new(right - options_w, bar_top, options_w, ctx.px(button));
    let sound_x = options.x - ctx.px(gap + button);
    let sound = RectF::new(sound_x, bar_top, ctx.px(button), ctx.px(button));
    let left_end = sound.x - ctx.px(gap);
    let name_max = if stacked {
        right - start
    } else {
        left_end - start
    };
    let (lines, name_css) = stacked_name.unwrap_or_else(|| {
        let max_css = (height - 2.0 * pad_y) / (2.0 * LINE_HEIGHT_EM);
        name_lines(ctx, name_max, css, max_css, true)
    });
    let name_h = lines.len() as f32 * ctx.px(name_css * LINE_HEIGHT_EM);
    let name_top = if stacked {
        rect.y + ctx.px(pad_y)
    } else {
        bar_mid - name_h / 2.0
    };
    let room = RectF::new(start, name_top, name_max, name_h);
    let logo = state.title_art.map(|art| art.fit(room, ctx.skin()));
    let line_h = ctx.px(name_css * LINE_HEIGHT_EM);
    let text_w = lines
        .iter()
        .map(|words| {
            ctx.text_width(&Text::new(
                ctx,
                words,
                FontRole::Title,
                name_css,
                gold::GOLD,
            ))
        })
        .fold(0.0, f32::max)
        .min(name_max);
    let heading = logo.unwrap_or(RectF::new(start, name_top, text_w, name_h));
    let name_lines = lines
        .into_iter()
        .enumerate()
        .map(|(index, words)| (words, name_top + line_h * (index as f32 + 0.5)))
        .collect();
    let badge_room = if stacked { left_end - start } else { 0.0 };
    let badge = (state.debug_zone.is_some() && badge_room >= ctx.px(40.0)).then(|| {
        let height = ctx.px(24.0);
        RectF::new(start, bar_mid - height / 2.0, badge_room, height)
    });
    Geometry {
        rect,
        logo,
        name_x: start,
        name_lines,
        name_css,
        name_max,
        heading,
        sound,
        options,
        options_css,
        badge,
    }
}

pub fn build(out: &mut HudOut, state: &HudState, ctx: &Ctx<'_>) {
    let Some(rect) = ctx.region(Region::Title) else {
        return;
    };
    let g = geometry(state, ctx, rect);
    let mut items = dark_panel(ctx, g.rect);
    match (state.title_art, g.logo) {
        (Some(art), Some(place)) => items.extend((art.draw)(place, ctx.skin())),
        _ => {
            for (words, mid) in &g.name_lines {
                let name =
                    Text::new(ctx, words, FontRole::Title, g.name_css, gold::GOLD).max(g.name_max);
                items.push(ctx.text(g.name_x, *mid, name));
            }
        }
    }
    if let (Some(badge), Some(zone)) = (g.badge, state.debug_zone) {
        items.push(DrawItem::Stroke {
            shape: super::draw::round_rect(
                super::draw::inset(badge, ctx.px(0.5)),
                ctx.px(size::RADIUS_BUTTON),
            ),
            stroke: Stroke {
                dash: Some(Dash {
                    on: ctx.px(3.0),
                    off: ctx.px(3.0),
                    offset: 0.0,
                }),
                ..Stroke::new(ctx.px(1.0), Paint::Solid(panel::LINE_STRONG))
            },
        });
        let label = format!("Debug · Zone {zone}");
        let line =
            Text::new(ctx, &label, FontRole::Ui, 12.0, text::MUTED).max(badge.width - ctx.px(16.0));
        items.push(ctx.text(badge.x + ctx.px(8.0), badge.center().y, line));
    }
    sound_button(&mut items, state, ctx, g.sound);
    let options_on = matches!(state.hover.or(state.focus), Some(widget_id::OPTIONS));
    items.extend(options_button(ctx, &g, options_on));
    if state.focus == Some(widget_id::OPTIONS) {
        items.push(focus_ring(ctx, g.options, ctx.px(size::RADIUS_BUTTON)));
    }
    out.push_part(part_id::TITLE, outset(g.rect, ctx.px(4.0)), items);
    out.hits
        .push(hit_circle(widget_id::SOUND, g.sound, 1, Some(10)));
    out.hits
        .push(hit(widget_id::OPTIONS, g.options, 1, Some(11)));
    out.a11y.push(a11y(state, &g));
}

/// The Options button; `on`: the gold border of the hover, the focus or the open popover.
fn options_button(ctx: &Ctx<'_>, g: &Geometry, on: bool) -> Vec<DrawItem> {
    let mut items = boxed(
        g.options,
        ctx.px(size::RADIUS_BUTTON),
        Paint::Solid(panel::P3),
        Some((
            ctx.px(1.0),
            if on { gold::GOLD } else { panel::LINE_STRONG },
        )),
    );
    let label = Text::new(
        ctx,
        da_i18n::text("hud-options"),
        FontRole::Button,
        g.options_css,
        text::LIGHT,
    );
    let label_x = g.options.center().x - ctx.text_width(&label) / 2.0;
    items.push(ctx.text(label_x, g.options.center().y, label));
    items
}

/// The Options button as the opener of the Settings popover: its place (device px) and
/// its picture, which the popover draws again over its blur.
pub(crate) fn options_opener(state: &HudState, ctx: &Ctx<'_>) -> Option<(RectF, Vec<DrawItem>)> {
    let rect = ctx.region(Region::Title)?;
    let g = geometry(state, ctx, rect);
    let items = options_button(ctx, &g, true);
    Some((g.options, items))
}

fn a11y(state: &HudState, g: &Geometry) -> A11yNode {
    let mut children = vec![
        A11yNode::new(widget_id::TITLE, A11yRole::Heading)
            .with_name(GAME_NAME)
            .with_bounds(g.heading.round_out()),
    ];
    if let (Some(badge), Some(zone)) = (g.badge, state.debug_zone) {
        children.push(
            A11yNode::new(widget_id::DEBUG_BADGE, A11yRole::Label)
                .with_name(format!("Debug · Zone {zone}"))
                .with_bounds(badge.round_out()),
        );
    }
    let mut sound = A11yNode::new(widget_id::SOUND, A11yRole::Button)
        .with_name(sound_label(state.muted))
        .with_bounds(g.sound.round_out());
    sound.toggled = Some(state.muted);
    children.push(sound);
    children.push(
        A11yNode::new(widget_id::OPTIONS, A11yRole::Button)
            .with_name(da_i18n::text("hud-options"))
            .with_bounds(g.options.round_out()),
    );
    A11yNode::new(widget_id::TITLE_BLOCK, A11yRole::Group)
        .with_name(da_i18n::text("hud-title"))
        .with_bounds(g.rect.round_out())
        .with_children(children)
}

fn sound_label(muted: bool) -> &'static str {
    da_i18n::text(if muted { "hud-unmute" } else { "hud-mute" })
}

/// The round sound button with the speaker icon (waves, or a cross when muted).
fn sound_button(items: &mut Vec<DrawItem>, state: &HudState, ctx: &Ctx<'_>, rect: RectF) {
    let on = state.hover.or(state.focus) == Some(widget_id::SOUND);
    items.push(DrawItem::Fill {
        shape: Shape::Ellipse(rect),
        paint: Paint::Solid(panel::P3),
    });
    items.push(DrawItem::Stroke {
        shape: Shape::Ellipse(super::draw::inset(rect, ctx.px(0.5))),
        stroke: Stroke::new(
            ctx.px(1.0),
            Paint::Solid(if on { gold::GOLD } else { panel::LINE_STRONG }),
        ),
    });
    let color = if state.muted {
        ink::NO_ENTRY
    } else {
        text::LIGHT
    };
    // The 24 × 24 icon of `title.js` drawn 20 px wide.
    let k = ctx.px(size::ICON) / 24.0;
    let left = rect.center().x - ctx.px(size::ICON) / 2.0;
    let top = rect.center().y - ctx.px(size::ICON) / 2.0;
    let p = |x: f32, y: f32| PointF::new(left + x * k, top + y * k);
    let mut path = vec![
        PathCmd::MoveTo(p(11.0, 5.0)),
        PathCmd::LineTo(p(6.0, 9.0)),
        PathCmd::LineTo(p(2.0, 9.0)),
        PathCmd::LineTo(p(2.0, 15.0)),
        PathCmd::LineTo(p(6.0, 15.0)),
        PathCmd::LineTo(p(11.0, 19.0)),
        PathCmd::Close,
    ];
    if state.muted {
        path.extend([
            PathCmd::MoveTo(p(22.0, 9.0)),
            PathCmd::LineTo(p(16.0, 15.0)),
            PathCmd::MoveTo(p(16.0, 9.0)),
            PathCmd::LineTo(p(22.0, 15.0)),
        ]);
    } else {
        // The two arcs "a5 5 0 0 1 0 7" and "a10 10 0 0 1 0 14" as quadratic curves with
        // the same middle point.
        path.extend([
            PathCmd::MoveTo(p(15.5, 8.5)),
            PathCmd::QuadTo {
                control: p(18.36, 12.0),
                to: p(15.5, 15.5),
            },
            PathCmd::MoveTo(p(19.0, 5.0)),
            PathCmd::QuadTo {
                control: p(24.72, 12.0),
                to: p(19.0, 19.0),
            },
        ]);
    }
    items.push(DrawItem::Stroke {
        shape: Shape::Path(path),
        stroke: Stroke {
            cap: LineCap::Round,
            join: LineJoin::Round,
            ..Stroke::new(2.0 * k, Paint::Solid(color))
        },
    });
    if state.focus == Some(widget_id::SOUND) {
        items.push(focus_ring(ctx, rect, rect.width / 2.0));
    }
}
