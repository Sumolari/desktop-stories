//! The choice of the game in New game: two cards with the icons of the games
//! ([`Block::GameCards`]), or a switch where the cards do not fit ([`Block::GameSwitch`]).

use da_formats::GameKind;

use super::{
    A11yNode, A11yRole, Builder, NORMAL_EM, Rgba, TITLE_LINE_EM, count_f32, gaps, gold, panel,
    scale, text_color, wrap_words,
};
use crate::game_icon;
use crate::hud::draw::{Text, boxed};
use crate::theme::FontRole;
use crate::{Paint, RectF, TextStyle, WidgetId};

#[cfg(doc)]
use super::Block;

/// One game of the choice.
#[derive(Clone, Copy, Debug)]
pub struct GameButton<'a> {
    pub id: WidgetId,
    pub game: GameKind,
    pub name: &'a str,
    /// A card shows it under the name. Empty: none.
    pub note: &'a str,
    pub checked: bool,
    /// The needed files of the game are there: its icon has its colors.
    pub has_files: bool,
}

// All sizes are CSS px.
const CARD_GAP: f32 = 10.0;
const CARD_SIDE: f32 = 12.0;
const CARD_TOP: f32 = 18.0;
const CARD_BOTTOM: f32 = 14.0;
const CARD_ICON: f32 = 44.0;
const CARD_NAME: f32 = 17.0;
const CARD_NOTE: f32 = 14.5;
const LINE_EM: f32 = 1.2;
const RADIUS: f32 = 14.0;
const LEGEND: f32 = 13.0 * NORMAL_EM + 8.0;

const SWITCH_HEIGHT: f32 = 52.0;
const SWITCH_PAD: f32 = 5.0;
const SWITCH_GAP: f32 = 4.0;
const SWITCH_ICON: f32 = 24.0;
const SWITCH_ICON_GAP: f32 = 9.0;
const SWITCH_NAME: f32 = 15.0;
/// The size of the names in a switch with little room.
const SWITCH_NAME_MIN: f32 = 12.5;
/// The least space at the sides of a name in the switch.
const SWITCH_SIDE: f32 = 8.0;

/// The space between the title and the switch in one row.
const TITLE_GAP: f32 = 20.0;

impl Builder<'_, '_> {
    fn card_width(width: f32, count: usize) -> f32 {
        (width - CARD_GAP * gaps(count)) / count_f32(count).max(1.0)
    }

    /// The lines of `words` in a card of the width `card`.
    fn card_lines(&self, words: &str, style: TextStyle, card: f32) -> Vec<String> {
        let width = self.px(card - 2.0 * CARD_SIDE);
        wrap_words(self.ctx.painter, words, style, width)
    }

    fn name_style(&self) -> TextStyle {
        self.ui(CARD_NAME, 700)
    }

    fn note_style(&self) -> TextStyle {
        self.ui(CARD_NOTE, 400)
    }

    pub(super) fn game_cards_height(&self, games: &[GameButton<'_>], width: f32) -> f32 {
        let card = Self::card_width(width, games.len());
        let words = |game: &GameButton<'_>| {
            let names = self.card_lines(game.name, self.name_style(), card).len();
            let notes = self.card_lines(game.note, self.note_style(), card).len();
            CARD_GAP
                + LINE_EM * CARD_NAME * count_f32(names)
                + CARD_GAP
                + LINE_EM * CARD_NOTE * count_f32(notes)
        };
        LEGEND + CARD_TOP + CARD_ICON + games.iter().map(words).fold(0.0, f32::max) + CARD_BOTTOM
    }

    pub(super) fn game_cards(&mut self, legend: &str, games: &[GameButton<'_>], rect: RectF) {
        let legend_rect = RectF::new(rect.x, rect.y, rect.width, 13.0 * NORMAL_EM);
        self.line(
            legend,
            FontRole::Label,
            13.0,
            text_color::MUTED,
            legend_rect,
        );
        self.game_group(legend, rect, |b| {
            let width = Self::card_width(rect.width, games.len());
            let mut x = rect.x;
            for game in games {
                let card = RectF::new(x, rect.y + LEGEND, width, rect.height - LEGEND);
                b.game_card(game, card);
                x += width + CARD_GAP;
            }
        });
    }

    fn game_card(&mut self, game: &GameButton<'_>, card: RectF) {
        let start = self.out.items.len();
        let device = scale(card, self.s());
        let (fill, border) = if game.checked {
            (panel::LINE, (self.px(2.0), gold::GOLD))
        } else {
            (panel::P1, (self.px(1.0), panel::LINE))
        };
        let shape = boxed(device, self.px(RADIUS), Paint::Solid(fill), Some(border));
        self.out.items.extend(shape);
        let icon = RectF::new(
            card.x + (card.width - CARD_ICON) / 2.0,
            card.y + CARD_TOP,
            CARD_ICON,
            CARD_ICON,
        );
        let icon = game_icon::colored_items(game.game, scale(icon, self.s()));
        self.out.items.extend(icon);
        let mut y = card.y + CARD_TOP + CARD_ICON + CARD_GAP;
        let texts = [
            (game.name, CARD_NAME, self.name_style(), text_color::LIGHT),
            (game.note, CARD_NOTE, self.note_style(), text_color::MUTED),
        ];
        for (words, size, style, color) in texts {
            for line in self.card_lines(words, style, card.width) {
                self.centered_line(&line, style, color, card, y + LINE_EM * size / 2.0);
                y += LINE_EM * size;
            }
            y += CARD_GAP;
        }
        self.game_control(start, game, device, self.px(RADIUS));
    }

    /// One line of text in the middle of `area`, on the middle line `mid` (CSS px).
    fn centered_line(&mut self, words: &str, style: TextStyle, color: Rgba, area: RectF, mid: f32) {
        let text = Text {
            style,
            ..Text::new(self.draw, words, FontRole::Ui, CARD_NAME, color)
        };
        let x = self.px(area.x + area.width / 2.0) - self.draw.text_width(&text) / 2.0;
        let item = self.draw.text(x, self.px(mid), text);
        self.out.items.push(item);
    }

    fn switch_text<'w>(&self, game: &GameButton<'w>, size: f32) -> Text<'w> {
        let color = match (game.checked, self.ctx.hologram) {
            (true, true) => crate::hologram::DARK,
            (true, false) => text_color::LIGHT,
            (false, _) => text_color::MUTED,
        };
        Text {
            style: self.ui(size, 700),
            ..Text::new(self.draw, game.name, FontRole::Ui, size, color)
        }
    }

    /// The space at the sides of the switch: a hologram has no box round it.
    const fn switch_pad(&self) -> f32 {
        if self.ctx.hologram { 0.0 } else { SWITCH_PAD }
    }

    /// The width of the icon and the name of `game` in the switch.
    fn switch_content(&self, game: &GameButton<'_>, size: f32) -> f32 {
        let name = self.draw.text_width(&self.switch_text(game, size)) / self.s();
        SWITCH_ICON + SWITCH_ICON_GAP + name
    }

    fn switch_width(&self, games: &[GameButton<'_>], size: f32) -> f32 {
        let content: f32 = games
            .iter()
            .map(|game| self.switch_content(game, size))
            .sum();
        content
            + 2.0 * SWITCH_SIDE * count_f32(games.len())
            + SWITCH_GAP * gaps(games.len())
            + 2.0 * self.switch_pad()
    }

    pub(super) const fn game_switch_height() -> f32 {
        SWITCH_HEIGHT
    }

    /// The switch: each game gets the width of its name and an equal part of the spare.
    pub(super) fn game_switch(&mut self, legend: &str, games: &[GameButton<'_>], rect: RectF) {
        let device = scale(rect, self.s());
        let border = Some((self.px(1.0), panel::LINE));
        let pad = self.switch_pad();
        if !self.ctx.hologram {
            let shape = boxed(device, self.px(RADIUS), Paint::Solid(panel::P1), border);
            self.out.items.extend(shape);
        }
        let size = if self.switch_width(games, SWITCH_NAME) > rect.width {
            SWITCH_NAME_MIN
        } else {
            SWITCH_NAME
        };
        let count = count_f32(games.len()).max(1.0);
        let spare = (rect.width - self.switch_width(games, size)) / count;
        let equal = (rect.width - 2.0 * pad - SWITCH_GAP * gaps(games.len())) / count;
        self.game_group(legend, rect, |b| {
            let mut x = rect.x + pad;
            for game in games {
                let width = if spare < 0.0 {
                    equal
                } else {
                    b.switch_content(game, size) + 2.0 * SWITCH_SIDE + spare
                };
                let height = rect.height - 2.0 * pad;
                b.game_tab(game, size, RectF::new(x, rect.y + pad, width, height));
                x += width + SWITCH_GAP;
            }
        });
    }

    fn game_tab(&mut self, game: &GameButton<'_>, size: f32, tab: RectF) {
        let start = self.out.items.len();
        let hologram = self.ctx.hologram;
        let mut device = scale(tab, self.s());
        let radius = self.px(RADIUS - SWITCH_PAD);
        if hologram {
            device = crate::hologram::plate_rect(device, self.px(1.0));
        }
        if game.checked && hologram {
            let plate = crate::hologram::plate(device, self.px(1.0));
            self.out.items.extend(plate);
        } else if game.checked {
            let border = Some((self.px(2.0), gold::GOLD));
            let shape = boxed(device, radius, Paint::Solid(panel::LINE), border);
            self.out.items.extend(shape);
        }
        let mid = tab.y + tab.height / 2.0;
        let x = tab.x + ((tab.width - self.switch_content(game, size)) / 2.0).max(4.0);
        let icon = RectF::new(x, mid - SWITCH_ICON / 2.0, SWITCH_ICON, SWITCH_ICON);
        let icon = scale(icon, self.s());
        let icon = if game.checked && hologram {
            game_icon::items_on_pale(game.game, game.has_files, icon, crate::hologram::DARK)
        } else {
            game_icon::items(game.game, game.has_files, icon)
        };
        self.out.items.extend(icon);
        let words_x = x + SWITCH_ICON + SWITCH_ICON_GAP;
        let room = (tab.x + tab.width - 4.0 - words_x).max(0.0);
        let text = self.switch_text(game, size);
        // A long name takes two lines on a narrow phone.
        let lines = wrap_words(self.ctx.painter, game.name, text.style, self.px(room));
        let line = LINE_EM * size;
        let mut y = mid - line * gaps(lines.len()) / 2.0;
        for words in &lines {
            let text = Text { words, ..text }.max(self.px(room));
            let item = self.draw.text(self.px(words_x), self.px(y), text);
            self.out.items.push(item);
            y += line;
        }
        self.plate = hologram;
        self.game_control(start, game, device, radius);
        self.plate = false;
    }

    fn game_control(&mut self, start: usize, game: &GameButton<'_>, rect: RectF, radius: f32) {
        self.control(
            start,
            game.id,
            A11yRole::Radio,
            game.name,
            rect,
            radius,
            false,
        );
        if let Some(node) = self.children.last_mut() {
            node.toggled = Some(game.checked);
            node.description = (!game.note.is_empty()).then(|| game.note.to_owned());
        }
    }

    /// Runs `add`, and puts its nodes in one group of radio buttons.
    fn game_group(&mut self, legend: &str, rect: RectF, add: impl FnOnce(&mut Self)) {
        let mut group = A11yNode::new(self.text_id(254), A11yRole::RadioGroup)
            .with_name(legend)
            .with_bounds(scale(rect, self.s()).round_out());
        let saved = std::mem::take(&mut self.children);
        add(self);
        group.children = std::mem::replace(&mut self.children, saved);
        self.children.push(group);
    }

    /// The widths of the title and of the switch in one row.
    fn title_row(&self, games: &[GameButton<'_>], width: f32) -> (f32, f32) {
        let switch = self
            .switch_width(games, SWITCH_NAME)
            .max(width / 2.0)
            .min(width);
        ((width - switch - TITLE_GAP).max(0.0), switch)
    }

    pub(super) fn title_switch_height(
        &self,
        title: (&str, f32),
        games: &[GameButton<'_>],
        width: f32,
    ) -> f32 {
        let (words, size) = title;
        let lines = self.title_lines(words, size, self.title_row(games, width).0);
        (size * TITLE_LINE_EM * count_f32(lines.len())).max(SWITCH_HEIGHT)
    }

    /// The title, and the switch at the right of it.
    pub(super) fn title_switch(
        &mut self,
        title: (&str, f32),
        legend: &str,
        games: &[GameButton<'_>],
        rect: RectF,
    ) {
        let (words, size) = title;
        let (title_width, switch) = self.title_row(games, rect.width);
        let title_rect = RectF::new(rect.x, rect.y, title_width, rect.height);
        self.title(words, size, text_color::LIGHT, title_rect);
        let switch_rect = RectF::new(
            rect.x + rect.width - switch,
            rect.y + (rect.height - SWITCH_HEIGHT) / 2.0,
            switch,
            SWITCH_HEIGHT,
        );
        self.game_switch(legend, games, switch_rect);
    }
}
