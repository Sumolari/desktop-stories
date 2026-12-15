//! The health percent as a roller counter: tabular digits (each digit in a slot as wide as
//! the widest digit of the font), and after a change, each changed digit moves out and fades
//! while its new digit moves in and shows (the user, 2026-12-15).

use std::time::Duration;

use super::draw::{Ctx, LINE_HEIGHT_EM, Text};
use crate::{DrawItem, RectF, Shape};

/// The time of one roll.
pub const ROLL_TIME: Duration = Duration::from_millis(400);

/// A roll of the health percent: the value before the change, and how far the roll is
/// (0 to 1, eased). The value after the change is the percent of the HUD state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HealthRoll {
    pub from: u8,
    pub progress: f32,
}

/// The rolls of a value from frame to frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Roller {
    shown: Option<u8>,
    /// The value before the change and the start time of the roll.
    roll: Option<(u8, Duration)>,
}

impl Roller {
    /// The roll of this frame for `value` at `time`. A change starts a roll from the value
    /// shown before (a change during a roll starts a new roll from its end value). The first
    /// value shows with no roll.
    pub fn update(&mut self, value: u8, time: Duration) -> Option<HealthRoll> {
        if let Some(shown) = self.shown
            && shown != value
        {
            self.roll = Some((shown, time));
        }
        self.shown = Some(value);
        let (from, start) = self.roll?;
        let done = time.saturating_sub(start).as_secs_f32() / ROLL_TIME.as_secs_f32();
        if done >= 1.0 {
            self.roll = None;
            return None;
        }
        Some(HealthRoll {
            from,
            progress: ease_out(done),
        })
    }
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Where the number goes on its line: its left edge, its middle or its right edge.
#[derive(Clone, Copy, Debug)]
pub enum Anchor {
    Left(f32),
    Center(f32),
    Right(f32),
}

/// Draws `value` with `suffix` (for example " %") in the style of `template`, its middle
/// on `mid`, as tabular digits; during `roll`, the changed digits roll (down when the value
/// goes down). `caps`: center the capitals on `mid` (as `Ctx::caps_text`). Gives the width.
pub fn number(
    items: &mut Vec<DrawItem>,
    ctx: &Ctx<'_>,
    template: &Text<'_>,
    (anchor, mid, caps): (Anchor, f32, bool),
    value: u8,
    suffix: &str,
    roll: Option<HealthRoll>,
) -> f32 {
    let styled = |words| like(template, words);
    let slot = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]
        .into_iter()
        .map(|digit| ctx.text_width(&styled(digit)))
        .fold(0.0, f32::max);
    let after = value.to_string();
    let before = roll.map(|roll| roll.from.to_string());
    let count = before
        .as_ref()
        .map_or(after.len(), |before| before.len().max(after.len()));
    let suffix_w = if suffix.is_empty() {
        0.0
    } else {
        ctx.text_width(&styled(suffix))
    };
    // During a roll the width goes from the digits before to the digits after, so the
    // number slides into its new place (100 to 99).
    #[expect(clippy::cast_precision_loss, reason = "three digits")]
    let slots = |digits: &str| digits.len() as f32;
    let shown_slots = match (&before, roll) {
        (Some(before), Some(roll)) => {
            slots(before) + (slots(&after) - slots(before)) * roll.progress
        }
        _ => slots(&after),
    };
    let digits_w = slot * shown_slots;
    let width = digits_w + suffix_w;
    let left = match anchor {
        Anchor::Left(x) => x,
        Anchor::Center(x) => x - width / 2.0,
        Anchor::Right(x) => x - width,
    };
    let line_h = template.style.size_px * LINE_HEIGHT_EM;
    // The digits stand at the right of their width; a digit that leaves can be at its left.
    #[expect(clippy::cast_precision_loss, reason = "three digits")]
    let all_w = slot * count as f32;
    let right = left + digits_w;
    let draw = |items: &mut Vec<DrawItem>, words, x: f32, y: f32, alpha: f32| {
        let mut text = styled(words);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "an alpha from 0 to 255"
        )]
        let alpha = (f32::from(text.color.a) * alpha.clamp(0.0, 1.0)).round() as u8;
        text.color.a = alpha;
        let width = ctx.text_width(&text);
        let x = x + (slot - width) / 2.0;
        items.push(if caps {
            ctx.caps_text(x, y, text)
        } else {
            ctx.text(x, y, text)
        });
    };
    let rolling = roll.is_some_and(|roll| roll.from != value);
    if rolling {
        items.push(DrawItem::PushClip(Shape::Rect(RectF::new(
            right - all_w,
            mid - line_h / 2.0,
            all_w,
            line_h,
        ))));
    }
    for place in 0..count {
        #[expect(clippy::cast_precision_loss, reason = "three digits")]
        let x = right - slot * (place + 1) as f32;
        let new = digit_at(&after, place);
        let old = before.as_deref().and_then(|before| digit_at(before, place));
        match roll {
            Some(roll) if old != new => {
                // Down when the value goes down: the old digit leaves at the bottom.
                let down = if value < roll.from { 1.0 } else { -1.0 };
                let shift = roll.progress * line_h;
                if let Some(old) = old {
                    draw(items, old, x, mid + down * shift, 1.0 - roll.progress);
                }
                if let Some(new) = new {
                    draw(items, new, x, mid + down * (shift - line_h), roll.progress);
                }
            }
            _ => {
                if let Some(new) = new {
                    draw(items, new, x, mid, 1.0);
                }
            }
        }
    }
    if rolling {
        items.push(DrawItem::PopClip);
    }
    if !suffix.is_empty() {
        let text = styled(suffix);
        items.push(if caps {
            ctx.caps_text(left + digits_w, mid, text)
        } else {
            ctx.text(left + digits_w, mid, text)
        });
    }
    width
}

/// The digit of `digits` at `place` from the right (0: the ones).
fn digit_at(digits: &str, place: usize) -> Option<&str> {
    digits
        .len()
        .checked_sub(place + 1)
        .and_then(|index| digits.get(index..=index))
}

/// `template` with the words `words`.
fn like<'w>(template: &Text<'_>, words: &'w str) -> Text<'w> {
    Text {
        words,
        role: template.role,
        style: template.style,
        color: template.color,
        max_width: None,
    }
}

#[cfg(test)]
mod tests {
    use super::{HealthRoll, ROLL_TIME, Roller};
    use std::time::Duration;

    #[test]
    fn a_change_rolls_for_the_roll_time_then_stops() {
        let ms = Duration::from_millis;
        let mut roller = Roller::default();
        assert_eq!(
            roller.update(88, ms(0)),
            None,
            "the first value does not roll"
        );
        assert_eq!(roller.update(88, ms(16)), None);
        let start = roller.update(80, ms(100)).expect("a change rolls");
        assert_eq!(
            start,
            HealthRoll {
                from: 88,
                progress: 0.0
            }
        );
        let half = roller.update(80, ms(100) + ROLL_TIME / 2).unwrap();
        assert!(
            half.progress > 0.5 && half.progress < 1.0,
            "eased: {}",
            half.progress
        );
        assert_eq!(
            roller.update(80, ms(100) + ROLL_TIME),
            None,
            "the roll ends"
        );
        let again = roller.update(70, ms(600)).unwrap();
        assert_eq!(again.from, 80);
        let next = roller.update(60, ms(650)).unwrap();
        assert_eq!(
            next,
            HealthRoll {
                from: 70,
                progress: 0.0
            },
            "a change during a roll starts a new roll from its end value"
        );
    }
}
