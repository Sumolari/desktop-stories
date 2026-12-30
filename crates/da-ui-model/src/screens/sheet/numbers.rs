//! Large numbers with their names, in two groups side by side ([`Block::Numbers`]).

use super::{
    A11yRole, Builder, NORMAL_EM, Rgba, TextStyle, count_f32, gaps, gold, panel, text_color,
};
use crate::hud::draw::Text;
use crate::theme::FontRole;
use crate::{DrawItem, RectF};

#[cfg(doc)]
use super::Block;

#[derive(Clone, Copy, Debug)]
pub struct Number<'a> {
    pub value: u16,
    pub name: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub struct NumberGroup<'a> {
    pub legend: &'a str,
    pub numbers: [Number<'a>; 2],
}

// All sizes are CSS px.
const GROUP_GAP: f32 = 24.0;
const NUMBER_GAP: f32 = 12.0;
const LEGEND_SIZE: f32 = 13.0;
const RULE_TOP: f32 = LEGEND_SIZE * NORMAL_EM + 8.0;
const VALUE_TOP: f32 = RULE_TOP + 1.0 + 10.0;
const VALUE_SIZE: f32 = 26.0;
const VALUE_LINE: f32 = 30.0;
const NAME_TOP: f32 = VALUE_TOP + VALUE_LINE + 2.0;
const NAME_SIZE: f32 = 15.0;
const NAME_LINE: f32 = 20.0;
pub(super) const HEIGHT: f32 = NAME_TOP + NAME_LINE;

fn column_width(width: f32, count: usize, gap: f32) -> f32 {
    (width - gap * gaps(count)) / count_f32(count).max(1.0)
}

impl Builder<'_, '_> {
    pub(super) fn numbers(&mut self, groups: &[NumberGroup<'_>; 2], rect: RectF) {
        let group_width = column_width(rect.width, groups.len(), GROUP_GAP);
        let column = column_width(group_width, groups[0].numbers.len(), NUMBER_GAP);
        let all = || groups.iter().flat_map(|group| group.numbers);
        let values: Vec<String> = all().map(|number| number.value.to_string()).collect();
        let value_size = self.size_that_fits(values.iter().map(String::as_str), column, |b| {
            b.ui(VALUE_SIZE, 700)
        });
        let name_size = self.size_that_fits(all().map(|number| number.name), column, |b| {
            b.ui(NAME_SIZE, 400)
        });
        let value_style = self.ui(VALUE_SIZE * value_size, 700);
        let name_style = self.ui(NAME_SIZE * name_size, 400);
        let mut x = rect.x;
        for group in groups {
            let at = RectF::new(x, rect.y, group_width, HEIGHT);
            self.number_group(group, at, column, (value_style, name_style));
            x += group_width + GROUP_GAP;
        }
    }

    /// The part of the size of `style` with which all `words` fit in `width`.
    fn size_that_fits<'w>(
        &self,
        words: impl Iterator<Item = &'w str>,
        width: f32,
        style: impl Fn(&Self) -> TextStyle,
    ) -> f32 {
        let style = style(self);
        let widest = words
            .map(|words| self.draw.width(words, &style))
            .fold(0.0, f32::max);
        (self.px(width) / widest.max(1.0)).min(1.0)
    }

    fn number_group(
        &mut self,
        group: &NumberGroup<'_>,
        rect: RectF,
        column: f32,
        (value_style, name_style): (TextStyle, TextStyle),
    ) {
        let legend = Text::new(
            self.draw,
            group.legend,
            FontRole::Label,
            LEGEND_SIZE,
            text_color::MUTED,
        )
        .max(self.px(rect.width));
        let mid = self.px(rect.y + LEGEND_SIZE * NORMAL_EM / 2.0);
        let legend = self.draw.text(self.px(rect.x), mid, legend);
        self.out.items.push(legend);
        let rule = RectF::new(
            self.px(rect.x),
            self.px(rect.y + RULE_TOP),
            self.px(rect.width),
            self.px(1.0),
        );
        self.out.items.push(DrawItem::FillRect {
            rect: rule.round_out(),
            color: panel::LINE,
        });
        let mut x = rect.x;
        for number in group.numbers {
            let value = number.value.to_string();
            let value_mid = rect.y + VALUE_TOP + VALUE_LINE / 2.0;
            self.number_line(&value, value_style, gold::LIGHT, (x, value_mid));
            let name_mid = rect.y + NAME_TOP + NAME_LINE / 2.0;
            self.number_line(number.name, name_style, text_color::MUTED, (x, name_mid));
            x += column + NUMBER_GAP;
        }
        let [first, second] = group
            .numbers
            .map(|number| format!("{} {}", number.name, number.value));
        let words = format!("{}: {first}, {second}", group.legend);
        self.label_node(A11yRole::Label, &words, rect);
    }

    fn number_line(&mut self, words: &str, style: TextStyle, color: Rgba, (x, mid): (f32, f32)) {
        let text = Text {
            style,
            ..Text::new(self.draw, words, FontRole::Ui, NAME_SIZE, color)
        };
        let item = self.draw.text(self.px(x), self.px(mid), text);
        self.out.items.push(item);
    }
}
