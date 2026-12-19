//! "Make the window larger": the screen of a window with no layout, with the button
//! "Continue with smaller tiles". Port of `too-small.js` and `.too-small` of `style.css`.

use super::draw::{LINE_HEIGHT_EM, boxed, hit};
use super::{HudOut, HudPainter, part_id, widget_id};
use crate::a11y::{A11yNode, A11yRole};
use crate::layout::{SMALLEST_LANDSCAPE, Viewport};
use crate::theme::{FontRole, gold, ink, panel, size, text};
use crate::{DrawItem, Paint, PointF, RectF, Rgba, TextLine, TextSpan, TextStyle};

fn title_label() -> &'static str {
    da_i18n::text("hud-make-larger")
}

fn button_label() -> &'static str {
    da_i18n::text("hud-smaller-tiles")
}

/// `text` in lines of at most `width` (breaks at spaces only).
pub fn wrap_words(
    painter: &dyn HudPainter,
    text: &str,
    style: &TextStyle,
    width: f32,
) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if painter.width(&format!("{line} {word}"), style) <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

fn line(origin: PointF, text: String, style: TextStyle, color: Rgba) -> DrawItem {
    DrawItem::Text(TextLine {
        origin,
        spans: vec![TextSpan {
            text,
            style,
            color,
            band: None,
        }],
        max_width: None,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass over the screen, top to bottom"
)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "screen coordinates fit in f32"
)]
pub fn build(viewport: &Viewport, painter: &dyn HudPainter) -> HudOut {
    let mut out = HudOut::default();
    let k = viewport.dpr as f32;
    let screen_w = (viewport.width * viewport.dpr).round() as f32;
    let screen_h = (viewport.height * viewport.dpr).round() as f32;
    let screen = RectF::new(0.0, 0.0, screen_w, screen_h).round_out();
    let mut items = vec![DrawItem::FillRect {
        rect: screen,
        color: panel::P0,
    }];
    let width = (420.0 * k).min(screen_w - 32.0 * k).max(0.0);
    let inner = width - 40.0 * k;
    let title_style = FontRole::Title.style(18.0, viewport.dpr);
    let body = FontRole::Ui.style(15.0, viewport.dpr);
    let button_style = FontRole::Button.style(15.0, viewport.dpr);
    let body_line = 15.0 * 1.45 * k;
    let paragraphs = [
        (
            da_i18n::text_with(
                "hud-window-size",
                &[
                    ("width", viewport.width.round().to_string().as_str().into()),
                    (
                        "height",
                        viewport.height.round().to_string().as_str().into(),
                    ),
                ],
            ),
            text::LIGHT,
        ),
        (
            da_i18n::text_with(
                "hud-window-needs",
                &[
                    ("width", SMALLEST_LANDSCAPE.w.to_string().as_str().into()),
                    ("height", SMALLEST_LANDSCAPE.h.to_string().as_str().into()),
                ],
            ),
            text::LIGHT,
        ),
        (
            da_i18n::text("hud-too-small-warning").to_owned(),
            ink::NO_ENTRY,
        ),
    ];
    let wrapped: Vec<_> = paragraphs
        .iter()
        .map(|(words, color)| (wrap_words(painter, words, &body, inner), *color))
        .collect();
    let title_h = 18.0 * LINE_HEIGHT_EM * k;
    let button_h = 15.0 * LINE_HEIGHT_EM * k + 20.0 * k;
    #[expect(clippy::cast_precision_loss, reason = "a few lines")]
    let text_h: f32 = wrapped
        .iter()
        .map(|(lines, _)| lines.len() as f32 * body_line + 8.0 * k)
        .sum();
    let height = 40.0 * k + title_h + 12.0 * k + text_h + 12.0 * k + button_h;
    let panel_rect = RectF::new(
        ((screen_w - width) / 2.0).round(),
        ((screen_h - height) / 2.0).max(16.0 * k).round(),
        width,
        height,
    );
    items.extend(boxed(
        panel_rect,
        size::RADIUS_PANEL * k,
        Paint::Solid(panel::P2),
        Some((k, panel::LINE)),
    ));
    let x = panel_rect.x + 20.0 * k;
    let mut y = panel_rect.y + 20.0 * k;
    items.push(line(
        PointF::new(x, y),
        FontRole::Title.case(title_label()),
        title_style,
        gold::GOLD,
    ));
    y += title_h + 12.0 * k;
    let mut all_text = Vec::new();
    for (lines, color) in wrapped {
        for words in lines {
            let top = y + (body_line - 15.0 * LINE_HEIGHT_EM * k) / 2.0;
            all_text.push(words.clone());
            items.push(line(PointF::new(x, top), words, body, color));
            y += body_line;
        }
        y += 8.0 * k;
    }
    y += 12.0 * k;
    let label = FontRole::Button.case(button_label());
    let button_w = painter.width(&label, &button_style) + 32.0 * k;
    let button = RectF::new(x, y, button_w.min(inner), button_h);
    items.extend(boxed(
        button,
        size::RADIUS_BUTTON * k,
        Paint::Solid(panel::P3),
        Some((k, panel::LINE_STRONG)),
    ));
    items.push(line(
        PointF::new(
            x + 16.0 * k,
            y + 10.0 * k + button_style.size_px * crate::theme::CAPS_DROP_EM,
        ),
        label,
        button_style,
        text::LIGHT,
    ));
    out.push_part(part_id::TOO_SMALL, screen, items);
    out.hits
        .push(hit(widget_id::CONTINUE_SMALLER, button, 1, Some(0)));
    let mut dialog = A11yNode::new(widget_id::TOO_SMALL, A11yRole::AlertDialog)
        .with_name(title_label())
        .with_bounds(panel_rect.round_out())
        .with_child(
            A11yNode::new(widget_id::CONTINUE_SMALLER, A11yRole::Button)
                .with_name(button_label())
                .with_bounds(button.round_out()),
        );
    dialog.description = Some(all_text.join(" "));
    out.a11y.push(dialog);
    out
}
