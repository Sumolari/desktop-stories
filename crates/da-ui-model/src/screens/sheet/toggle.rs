//! A switch with a label and a note ([`super::Block::Toggle`]), and the buttons that show an icon
//! in place of their label.

use super::{
    A11yRole, Builder, ON_GOLD, count_f32, gold, panel, round_rect, scale, text_color, wrap_words,
};
use crate::game_icon::{self, IconShape};
use crate::hud::draw::{Text, boxed};
use crate::theme::FontRole;
use crate::{DrawItem, Paint, PointF, RectF, Rgba, Shape, WidgetId};

#[derive(Clone, Copy, Debug)]
pub struct Toggle<'a> {
    pub id: WidgetId,
    pub label: &'a str,
    pub note: &'a str,
    pub on: bool,
}

/// The icon of a [`super::Button`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonIcon {
    Folder,
    Share,
    Download,
}

impl ButtonIcon {
    const fn shape(self) -> IconShape {
        IconShape {
            path: match self {
                Self::Folder => {
                    "M3 5L9.2 5L11.2 7.2L21 7.2L21 19.5L3 19.5Z\
                     M5 9.2L5 17.5L19 17.5L19 9.2Z"
                }
                Self::Share => {
                    "M11 15L11 6.2L8 9.2L6.6 7.8L12 2.4L17.4 7.8L16 9.2L13 6.2L13 15Z\
                     M4 10.5L8 10.5L8 12.5L6 12.5L6 19.5L18 19.5L18 12.5L16 12.5L16 10.5\
                     L20 10.5L20 21.5L4 21.5Z"
                }
                Self::Download => {
                    "M11 3L13 3L13 12.2L16.3 8.9L17.7 10.3L12 16L6.3 10.3L7.7 8.9L11 12.2Z\
                     M4 18.5L20 18.5L20 20.5L4 20.5Z"
                }
            },
        }
    }
}

// All sizes are CSS px.
const SIDE: f32 = 14.0;
const TOP: f32 = 10.0;
const LABEL: f32 = 16.0;
const NOTE: f32 = 14.0;
const LINE_EM: f32 = 1.3;
const TRACK_WIDTH: f32 = 46.0;
const TRACK_HEIGHT: f32 = 26.0;
const KNOB: f32 = 18.0;
const GAP: f32 = 14.0;
const RADIUS: f32 = 12.0;
pub(super) const BUTTON_ICON: f32 = 22.0;
/// An icon and the space after it, before a label.
pub(super) const LABEL_ICON_ROOM: f32 = BUTTON_ICON + 9.0;

/// The width of a button with an icon.
pub(super) const ICON_BUTTON: f32 = 50.0;

impl Builder<'_, '_> {
    /// The lines of `words` beside the track.
    fn toggle_lines(&self, words: &str, size: f32, weight: u16, width: f32) -> Vec<String> {
        let width = self.px(width - 2.0 * SIDE - GAP - TRACK_WIDTH);
        wrap_words(self.ctx.painter, words, self.ui(size, weight), width)
    }

    pub(super) fn toggle_height(&self, toggle: &Toggle<'_>, width: f32) -> f32 {
        let labels = self.toggle_lines(toggle.label, LABEL, 700, width).len();
        let notes = self.toggle_lines(toggle.note, NOTE, 400, width).len();
        2.0 * TOP + LINE_EM * (LABEL * count_f32(labels) + NOTE * count_f32(notes))
    }

    pub(super) fn toggle(&mut self, toggle: &Toggle<'_>, rect: RectF) {
        let start = self.out.items.len();
        let device = scale(rect, self.s());
        let border = Some((self.px(1.0), panel::LINE));
        let shape = boxed(device, self.px(RADIUS), Paint::Solid(panel::P1), border);
        self.out.items.extend(shape);
        let mut y = rect.y + TOP;
        for (words, size, weight, color) in [
            (toggle.label, LABEL, 700, text_color::LIGHT),
            (toggle.note, NOTE, 400, text_color::MUTED),
        ] {
            for line in self.toggle_lines(words, size, weight, rect.width) {
                let text = Text {
                    style: self.ui(size, weight),
                    ..Text::new(self.draw, &line, FontRole::Ui, size, color)
                };
                let mid = self.px(y + LINE_EM * size / 2.0);
                let item = self.draw.text(self.px(rect.x + SIDE), mid, text);
                self.out.items.push(item);
                y += LINE_EM * size;
            }
        }
        let track = RectF::new(
            rect.x + rect.width - SIDE - TRACK_WIDTH,
            rect.y + (rect.height - TRACK_HEIGHT) / 2.0,
            TRACK_WIDTH,
            TRACK_HEIGHT,
        );
        self.track(toggle.on, track);
        let radius = self.px(RADIUS);
        self.control(
            start,
            toggle.id,
            A11yRole::Switch,
            toggle.label,
            device,
            radius,
            false,
        );
        if let Some(node) = self.children.last_mut() {
            node.toggled = Some(toggle.on);
            node.description = Some(toggle.note.to_owned());
        }
    }

    fn track(&mut self, on: bool, track: RectF) {
        let side = (track.height - KNOB) / 2.0;
        let (fill, knob, x) = if on {
            let knob = if self.ctx.hologram {
                crate::hologram::DARK
            } else {
                ON_GOLD
            };
            (gold::GOLD, knob, track.x + track.width - side - KNOB)
        } else {
            (panel::P0, text_color::MUTED, track.x + side)
        };
        let border = (!on).then(|| (self.px(1.0), panel::LINE_STRONG));
        let radius = self.px(track.height / 2.0);
        let shape = boxed(scale(track, self.s()), radius, Paint::Solid(fill), border);
        self.out.items.extend(shape);
        let knob_rect = scale(RectF::new(x, track.y + side, KNOB, KNOB), self.s());
        self.out.items.push(DrawItem::Fill {
            shape: round_rect(knob_rect, knob_rect.width / 2.0),
            paint: Paint::Solid(knob),
        });
    }

    /// The icon around `middle` (device px).
    pub(super) fn button_icon(&mut self, icon: ButtonIcon, middle: PointF, color: Rgba) {
        let unit = self.px(BUTTON_ICON) / game_icon::SIZE;
        let place = |at: PointF| {
            let half = game_icon::SIZE / 2.0;
            PointF::new(
                middle.x + (at.x - half) * unit,
                middle.y + (at.y - half) * unit,
            )
        };
        self.out.items.push(DrawItem::Fill {
            shape: Shape::Path(icon.shape().commands(place)),
            paint: Paint::Solid(color),
        });
    }
}
