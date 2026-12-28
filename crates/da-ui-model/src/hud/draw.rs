//! Shared helpers of the HUD parts: the frame context, panels, text lines, prompts, hit
//! regions.

use super::{HudPainter, Symbol};
use crate::hit::{HitRegion, HitShape};
use crate::input::prompts::PromptSymbol;
use crate::layout::{Layout, Part as Region, Rect};
use crate::skin::Skin;
use crate::theme::{CAPS_DROP_EM, FontRole, panel};
use crate::{
    DrawItem, IntRect, LineCap, Paint, PathCmd, PointF, Radii, RectF, Rgba, Shadow, Shape, Stroke,
    TextLine, TextSpan, TextStyle, WidgetId,
};

/// The line box height of a [`TextLine`], in em (`da_ui_rendering::text::LINE_HEIGHT_EM`).
pub const LINE_HEIGHT_EM: f32 = 1.3;

/// The mark of the close icon in the words of [`Ctx::icon_text`].
pub const CLOSE_ICON: char = '✕';
/// The words of [`CLOSE_ICON`] in accessible names.
#[must_use]
pub fn close_icon_name() -> &'static str {
    da_i18n::text("hud-close-icon")
}
/// The width of the close icon of [`Ctx::icon_text`], in em.
const ICON_EM: f32 = 0.7;

/// The size of the face buttons of gamepad prompts (`.kbd-pad` min width 22 px).
pub const PAD_SYMBOL: f32 = 22.0;

/// The HOLD tag ([`Symbol::HoldTag`]), CSS px: text size, side padding, height, radius and
/// border width.
const HOLD_TEXT: f32 = 11.0;
const HOLD_PAD: f32 = 6.0;
const HOLD_HEIGHT: f32 = 18.0;
const HOLD_RADIUS: f32 = 4.0;
const HOLD_BORDER: f32 = 1.2;

/// What all parts of one frame need.
/// The space between a popup and the edges of the safe box (CSS px).
const POPUP_MARGIN: f32 = 4.0;

pub struct Ctx<'a> {
    pub layout: &'a Layout,
    pub dpr: f64,
    /// Device px for each CSS px of the HUD parts (the layout scale included).
    pub s: f32,
    pub painter: &'a dyn HudPainter,
}

impl Ctx<'_> {
    pub const fn skin(&self) -> Skin {
        self.layout.viewport.skin
    }
}

impl<'a> Ctx<'a> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a device pixel ratio fits in f32"
    )]
    pub fn new(layout: &'a Layout, painter: &'a dyn HudPainter) -> Self {
        let dpr = layout.viewport.dpr;
        Self {
            layout,
            dpr,
            s: (dpr * layout.scale) as f32,
            painter,
        }
    }

    /// The region of a part in device px (not rounded).
    pub fn region(&self, part: Region) -> Option<RectF> {
        self.layout.rects.get(part).map(|rect| self.device(rect))
    }

    /// A rect in CSS px as a rect in device px (not rounded).
    #[expect(
        clippy::cast_possible_truncation,
        reason = "screen coordinates fit in f32"
    )]
    pub fn device(&self, rect: Rect) -> RectF {
        let k = self.dpr;
        RectF::new(
            (rect.x * k) as f32,
            (rect.y * k) as f32,
            (rect.w * k) as f32,
            (rect.h * k) as f32,
        )
    }

    /// `css` CSS px of the HUD parts, in device px.
    pub fn px(&self, css: f32) -> f32 {
        css * self.s
    }

    /// The place of a popup of `width × height` for `anchor` (device px), `gap` from it:
    /// above it, or below it when the space above is too small, and moved sideways so that
    /// it stays inside the safe box of the viewport (a popup never goes out of the screen).
    #[must_use]
    pub fn popup_rect(&self, anchor: RectF, width: f32, height: f32, gap: f32) -> RectF {
        let safe = self.device(self.layout.viewport.safe_box());
        let margin = self.px(POPUP_MARGIN);
        let (left, right) = (safe.x + margin, safe.x + safe.width - margin);
        let (top, bottom) = (safe.y + margin, safe.y + safe.height - margin);
        let x = (anchor.center().x - width / 2.0)
            .min(right - width)
            .max(left);
        let above = anchor.y - gap - height;
        let below = anchor.y + anchor.height + gap;
        let y = if above >= top {
            above
        } else if below + height <= bottom {
            below
        } else {
            above.max(top)
        };
        RectF::new(x, y, width, height)
    }

    /// The text style of a role at `css` px.
    pub fn style(&self, role: FontRole, css: f32) -> TextStyle {
        role.style(css * self.s / dpr_f32(self.dpr), self.dpr)
    }

    /// The width of `text` in `style`.
    pub fn width(&self, text: &str, style: &TextStyle) -> f32 {
        self.painter.width(text, style)
    }

    /// One line of text with its left side at `x` and the middle of its line box at `mid_y`.
    /// Button labels have the middle of their capitals at `mid_y` ([`CAPS_DROP_EM`]).
    pub fn text(&self, x: f32, mid_y: f32, text: Text<'_>) -> DrawItem {
        let caps = text.role == FontRole::Button;
        self.line(x, mid_y, text, caps)
    }

    /// One line of capitals or figures in Josefin Sans with the middle of its capitals at
    /// `mid_y`, as button labels: for badges and round buttons.
    pub fn caps_text(&self, x: f32, mid_y: f32, text: Text<'_>) -> DrawItem {
        self.line(x, mid_y, text, true)
    }

    #[expect(
        clippy::unused_self,
        reason = "all drawing helpers are methods of the context"
    )]
    fn line(&self, x: f32, mid_y: f32, text: Text<'_>, caps: bool) -> DrawItem {
        let height = text.style.size_px * LINE_HEIGHT_EM;
        let mid_y = if caps {
            mid_y + text.style.size_px * CAPS_DROP_EM
        } else {
            mid_y
        };
        DrawItem::Text(TextLine {
            origin: PointF::new(x, mid_y - height / 2.0),
            spans: vec![TextSpan {
                text: text.role.case(text.words),
                style: text.style,
                color: text.color,
                band: None,
            }],
            max_width: text.max_width,
        })
    }

    /// The width of a text as [`Self::text`] draws it (with its case).
    pub fn text_width(&self, text: &Text<'_>) -> f32 {
        self.width(&text.role.case(text.words), &text.style)
    }

    /// The width of a text as [`Self::icon_text`] draws it: each [`CLOSE_ICON`] is an icon.
    pub fn icon_text_width(&self, text: &Text<'_>) -> f32 {
        let icon = text.style.size_px * ICON_EM;
        text.words
            .split(CLOSE_ICON)
            .enumerate()
            .map(|(index, part)| {
                let gap = if index == 0 { 0.0 } else { icon };
                gap + self.text_width(&Text {
                    words: part,
                    ..*text
                })
            })
            .sum()
    }

    /// One line of text as [`Self::text`], with the close icon (✕ of the close buttons) in
    /// the place of each [`CLOSE_ICON`]: the fonts have no ✕ glyph. The icon is in the
    /// middle of the capitals, in the color of the text. Gives the end of the line.
    pub fn icon_text(&self, items: &mut Vec<DrawItem>, x: f32, mid_y: f32, text: Text<'_>) -> f32 {
        let size = text.style.size_px;
        let icon = size * ICON_EM;
        let caps_mid = if text.role == FontRole::Button {
            mid_y
        } else {
            mid_y - size * CAPS_DROP_EM
        };
        let mut x = x;
        for (index, part) in text.words.split(CLOSE_ICON).enumerate() {
            if index > 0 {
                let center = PointF::new(x + icon / 2.0, caps_mid);
                let half = size * 0.22;
                items.push(DrawItem::Stroke {
                    shape: Shape::Path(vec![
                        PathCmd::MoveTo(PointF::new(center.x - half, center.y - half)),
                        PathCmd::LineTo(PointF::new(center.x + half, center.y + half)),
                        PathCmd::MoveTo(PointF::new(center.x + half, center.y - half)),
                        PathCmd::LineTo(PointF::new(center.x - half, center.y + half)),
                    ]),
                    stroke: Stroke {
                        cap: LineCap::Round,
                        ..Stroke::new(size * 0.1, Paint::Solid(text.color))
                    },
                });
                x += icon;
            }
            if part.is_empty() {
                continue;
            }
            let part = Text {
                words: part,
                max_width: None,
                ..text
            };
            let width = self.text_width(&part);
            items.push(self.text(x, mid_y, part));
            x += width;
        }
        x
    }

    /// The items of a symbol centered in `rect`.
    pub fn symbol(&self, symbol: &Symbol, rect: RectF) -> Vec<DrawItem> {
        if *symbol == Symbol::HoldTag {
            return self.hold_tag(rect);
        }
        self.painter.symbol(symbol, rect, self.s)
    }

    /// The size of a symbol in device px.
    pub fn symbol_size(&self, symbol: &Symbol) -> (f32, f32) {
        if *symbol == Symbol::HoldTag {
            let width = self.text_width(&self.hold_text()) + self.px(2.0 * HOLD_PAD);
            return (width, self.px(HOLD_HEIGHT));
        }
        self.painter.symbol_size(symbol, self.s)
    }

    fn hold_text(&self) -> Text<'static> {
        Text::new(
            self,
            da_i18n::text("prompt-hold-tag"),
            FontRole::UiBold,
            HOLD_TEXT,
            crate::theme::text::LIGHT,
        )
    }

    /// The fill of the HOLD tag in `rect` for a hold that is `percent` done: the inside
    /// fills from the left, and a gold border goes around from the top middle.
    pub fn hold_progress(&self, rect: RectF, percent: u8) -> Vec<DrawItem> {
        let part = f32::from(percent.min(100)) / 100.0;
        let border = self.px(HOLD_BORDER) * 1.5;
        let radius = self.px(HOLD_RADIUS);
        let gold = crate::theme::gold::GOLD;
        let filled = RectF::new(rect.x, rect.y, rect.width * part, rect.height);
        let mut items = vec![
            DrawItem::PushClip(round_rect(rect, radius)),
            DrawItem::Fill {
                shape: crate::Shape::Rect(filled),
                paint: Paint::Solid(crate::Rgba { a: 90, ..gold }),
            },
            DrawItem::PopClip,
        ];
        if part > 0.0 {
            items.push(DrawItem::Stroke {
                shape: crate::Shape::Path(border_part(inset(rect, border / 2.0), radius, part)),
                stroke: Stroke::new(border, Paint::Solid(gold)),
            });
        }
        items
    }

    /// The HOLD tag in `rect`: a light outline, the word centered on its capitals.
    fn hold_tag(&self, rect: RectF) -> Vec<DrawItem> {
        let border = self.px(HOLD_BORDER);
        let words = self.hold_text();
        let width = self.text_width(&words);
        let mid = rect.y + rect.height / 2.0;
        vec![
            DrawItem::Stroke {
                shape: round_rect(inset(rect, border / 2.0), self.px(HOLD_RADIUS)),
                stroke: Stroke::new(border, Paint::Solid(crate::theme::text::LIGHT)),
            },
            self.caps_text(rect.x + (rect.width - width) / 2.0, mid, words),
        ]
    }

    /// The symbols of a prompt, in order.
    pub fn prompt_symbols(prompt: &PromptSymbol) -> Vec<Symbol> {
        match prompt {
            PromptSymbol::Keys(chords) => chords
                .iter()
                .flatten()
                .map(|cap| Symbol::KeyCap(cap.clone()))
                .collect(),
            PromptSymbol::Pad(glyph) => vec![Symbol::Pad {
                glyph: *glyph,
                size: PAD_SYMBOL,
            }],
            PromptSymbol::Hold(glyph) => vec![
                Symbol::Pad {
                    glyph: *glyph,
                    size: PAD_SYMBOL,
                },
                Symbol::HoldTag,
            ],
            PromptSymbol::Mouse(button) => vec![Symbol::Mouse(*button)],
        }
    }

    /// The width of a row of symbols with `gap` CSS px between them.
    pub fn symbols_width(&self, symbols: &[Symbol], gap: f32) -> f32 {
        let widths: f32 = symbols.iter().map(|s| self.symbol_size(s).0).sum();
        widths + gap_total(symbols.len(), self.px(gap))
    }

    /// Draws a row of symbols from `x`, centered on `mid_y`; gives the right side.
    pub fn symbols(
        &self,
        items: &mut Vec<DrawItem>,
        symbols: &[Symbol],
        x: f32,
        mid_y: f32,
        gap: f32,
    ) -> f32 {
        let mut x = x;
        for (index, symbol) in symbols.iter().enumerate() {
            if index > 0 {
                x += self.px(gap);
            }
            let (w, h) = self.symbol_size(symbol);
            items.extend(self.symbol(symbol, RectF::new(x, mid_y - h / 2.0, w, h)));
            x += w;
        }
        x
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a device pixel ratio fits in f32"
)]
fn dpr_f32(dpr: f64) -> f32 {
    dpr as f32
}

#[expect(clippy::cast_precision_loss, reason = "small counts")]
fn gap_total(count: usize, gap: f32) -> f32 {
    count.saturating_sub(1) as f32 * gap
}

/// A text to draw: words, role, style and color.
#[derive(Clone, Copy)]
pub struct Text<'a> {
    pub words: &'a str,
    pub role: FontRole,
    pub style: TextStyle,
    pub color: Rgba,
    /// With a width, a longer line ends in "…".
    pub max_width: Option<f32>,
}

impl<'a> Text<'a> {
    pub fn new(ctx: &Ctx<'_>, text: &'a str, role: FontRole, css: f32, color: Rgba) -> Self {
        Self {
            words: text,
            role,
            style: ctx.style(role, css),
            color,
            max_width: None,
        }
    }

    pub const fn max(mut self, width: f32) -> Self {
        self.max_width = Some(width);
        self
    }
}

/// A rounded rect shape.
pub fn round_rect(rect: RectF, radius: f32) -> Shape {
    Shape::RoundRect {
        rect,
        radii: Radii::all(radius.min(rect.width / 2.0).min(rect.height / 2.0)),
    }
}

/// A rect smaller by `by` on each side.
pub fn inset(rect: RectF, by: f32) -> RectF {
    RectF::new(
        rect.x + by,
        rect.y + by,
        (rect.width - 2.0 * by).max(0.0),
        (rect.height - 2.0 * by).max(0.0),
    )
}

/// A rect larger by `by` on each side, in whole device px.
pub fn outset(rect: RectF, by: f32) -> IntRect {
    inset(rect, -by).round_out()
}

/// The fill and the 1 px border of a box (`.panel` and others). The border is inside the
/// rect, as with CSS `box-sizing: border-box`.
pub fn boxed(rect: RectF, radius: f32, fill: Paint, border: Option<(f32, Rgba)>) -> Vec<DrawItem> {
    let mut items = vec![DrawItem::Fill {
        shape: round_rect(rect, radius),
        paint: fill,
    }];
    if let Some((width, color)) = border {
        let half = width / 2.0;
        items.push(DrawItem::Stroke {
            shape: round_rect(inset(rect, half), (radius - half).max(0.0)),
            stroke: Stroke::new(width, Paint::Solid(color)),
        });
    }
    items
}

/// A dark panel (`.panel`): `--panel-2`, a 1 px `--line` border, radius 16 px.
pub fn dark_panel(ctx: &Ctx<'_>, rect: RectF) -> Vec<DrawItem> {
    boxed(
        rect,
        ctx.px(crate::theme::size::RADIUS_PANEL),
        Paint::Solid(panel::P2),
        Some((ctx.px(1.0), panel::LINE)),
    )
}

/// A blurred shadow (CSS `box-shadow`).
pub fn shadow(key: u64, shape: Shape, offset_y: f32, blur: f32, color: Rgba) -> DrawItem {
    DrawItem::Shadow(Shadow {
        cache: crate::CacheKey(key),
        shape,
        offset: PointF::new(0.0, offset_y),
        blur_px: blur,
        spread_px: 0.0,
        color,
        inset: false,
    })
}

/// A rect hit region.
pub fn hit(id: WidgetId, rect: RectF, z: i32, focus: Option<u32>) -> HitRegion {
    HitRegion {
        id,
        shape: HitShape::Rect(rect.round_out()),
        z,
        focus,
    }
}

/// A circle hit region.
pub fn hit_circle(id: WidgetId, rect: RectF, z: i32, focus: Option<u32>) -> HitRegion {
    HitRegion {
        id,
        shape: HitShape::Circle {
            center: rect.center(),
            radius: rect.width.min(rect.height) / 2.0,
        },
        z,
        focus,
    }
}

/// The focus ring of a focused element (`:focus-visible`: a gold border).
pub fn focus_ring(ctx: &Ctx<'_>, rect: RectF, radius: f32) -> DrawItem {
    DrawItem::Stroke {
        shape: round_rect(inset(rect, -ctx.px(2.0)), radius + ctx.px(2.0)),
        stroke: Stroke::new(ctx.px(2.0), Paint::Solid(crate::theme::gold::GOLD)),
    }
}

/// The first `part` (0 to 1) of the border of a rounded `rect`, clockwise from the middle
/// of its top side, as a line of short steps.
fn border_part(rect: RectF, radius: f32, part: f32) -> Vec<PathCmd> {
    use std::f32::consts::FRAC_PI_2;
    let radius = radius.min(rect.width / 2.0).min(rect.height / 2.0);
    let (w, h) = (rect.width - 2.0 * radius, rect.height - 2.0 * radius);
    let arc = FRAC_PI_2 * radius;
    // The sides and the corners in order from the top middle: a side is (length, start,
    // direction), a corner is (length, center, start angle).
    let (left, top) = (rect.x, rect.y);
    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
    let point_at = |mut d: f32| -> PointF {
        let sides: [(f32, PointF, PointF); 5] = [
            (
                w / 2.0,
                PointF::new(left + rect.width / 2.0, top),
                PointF::new(1.0, 0.0),
            ),
            (h, PointF::new(right, top + radius), PointF::new(0.0, 1.0)),
            (
                w,
                PointF::new(right - radius, bottom),
                PointF::new(-1.0, 0.0),
            ),
            (
                h,
                PointF::new(left, bottom - radius),
                PointF::new(0.0, -1.0),
            ),
            (
                w / 2.0,
                PointF::new(left + radius, top),
                PointF::new(1.0, 0.0),
            ),
        ];
        let corners = [
            (PointF::new(right - radius, top + radius), -FRAC_PI_2),
            (PointF::new(right - radius, bottom - radius), 0.0),
            (PointF::new(left + radius, bottom - radius), FRAC_PI_2),
            (
                PointF::new(left + radius, top + radius),
                std::f32::consts::PI,
            ),
        ];
        for (index, (length, start, direction)) in sides.into_iter().enumerate() {
            if d <= length || index == sides.len() - 1 {
                let d = d.min(length);
                return PointF::new(start.x + direction.x * d, start.y + direction.y * d);
            }
            d -= length;
            if let Some(&(center, angle)) = corners.get(index) {
                if d <= arc {
                    let angle = angle + d / radius.max(f32::EPSILON);
                    return PointF::new(
                        center.x + radius * angle.cos(),
                        center.y + radius * angle.sin(),
                    );
                }
                d -= arc;
            }
        }
        PointF::new(left + rect.width / 2.0, top)
    };
    let total = 2.0 * (w + h) + 4.0 * arc;
    let steps = 64;
    (0..=steps)
        .map(|step| {
            #[expect(clippy::cast_precision_loss, reason = "a few steps")]
            let d = total * part * step as f32 / steps as f32;
            let at = point_at(d);
            if step == 0 {
                PathCmd::MoveTo(at)
            } else {
                PathCmd::LineTo(at)
            }
        })
        .collect()
}
