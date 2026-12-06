//! The score of a won game (`seg4:0xE514`). It has two parts:
//!
//! - Time: 300 less a quarter of the distance between the play time divided by the
//!   score weight ([`crate::WorldMap::score_weight`]) and 10 × that weight, from 0 to 600.
//! - Difficulty: 4 × the mean difficulty at the item sounds of the game, from 1 to 400.
//!   Without an item sound it is 4.
//!
//! The won game then keeps the score from 0 to 1000 (`seg4:0x227F`).
//!
//! The original measures the play time with the clock of the computer, from the world
//! start (`seg2:0x59B6`, probably C `time`). The engine adds the tick lengths of its ticks.

use std::time::Duration;

const TIME_BASE: i32 = 300;
const MOST_TIME_POINTS: i32 = 600;
const MOST_MEAN_DIFFICULTY: i32 = 100;
const MOST_DIFFICULTY_POINTS: i32 = 400;
const MOST_SCORE: u16 = 1000;

/// What the score of a game counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScoreRecord {
    /// The play time since the world start (from game `+0x58`).
    pub played: Duration,
    /// The difficulty at each item sound (game `+0x16A`): the count, and the sum in a
    /// 16-bit word that wraps, as in the original.
    pub difficulty_count: u16,
    pub difficulty_sum: u16,
}

impl ScoreRecord {
    /// The original adds the difficulty to its list for each item sound
    /// (`seg3:0xE554`), also when the sound is off.
    pub fn add_item_sound(&mut self, difficulty: u16) {
        self.difficulty_count = self.difficulty_count.wrapping_add(1);
        self.difficulty_sum = self.difficulty_sum.wrapping_add(difficulty);
    }

    /// The score of a won game with this score weight. The original divides by the
    /// weight, so it stops with a weight of 0; the engine then counts the time part
    /// from a quotient of 0.
    #[must_use]
    pub fn score(&self, weight: u16) -> u16 {
        let seconds = i32::try_from(self.played.as_secs()).unwrap_or(i32::MAX);
        let weight = i32::from(weight.cast_signed());
        let distance = seconds.checked_div(weight).unwrap_or(0) - 10 * weight;
        let time = (TIME_BASE - (distance / 4).abs()).clamp(0, MOST_TIME_POINTS);
        let total = (self.difficulty_points() + time).unsigned_abs();
        u16::try_from(total).unwrap_or(MOST_SCORE).min(MOST_SCORE)
    }

    fn difficulty_points(&self) -> i32 {
        let count = self.difficulty_count.cast_signed();
        let mean = match count {
            0 => 1,
            ..0 => 0,
            _ => self.difficulty_sum.cast_signed() / count,
        };
        (4 * i32::from(mean).min(MOST_MEAN_DIFFICULTY)).clamp(1, MOST_DIFFICULTY_POINTS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(seconds: u64, difficulties: &[u16]) -> ScoreRecord {
        let mut record = ScoreRecord {
            played: Duration::from_secs(seconds),
            ..ScoreRecord::default()
        };
        for &difficulty in difficulties {
            record.add_item_sound(difficulty);
        }
        record
    }

    #[test]
    fn the_time_part_is_highest_at_ten_times_the_weight_squared() {
        // Weight 10: 1000 seconds give a quotient of 100, which is 10 × 10.
        assert_eq!(record(1000, &[]).score(10), 4 + 300);
        // 600 seconds: quotient 60, distance -40, 300 - 10.
        assert_eq!(record(600, &[]).score(10), 4 + 290);
        // 1400 seconds: quotient 140, distance 40.
        assert_eq!(record(1400, &[]).score(10), 4 + 290);
        assert_eq!(record(100_000, &[]).score(10), 4);
    }

    #[test]
    fn the_difficulty_part_is_four_times_the_mean_difficulty() {
        assert_eq!(record(1000, &[50, 51]).score(10), 4 * 50 + 300);
        assert_eq!(record(1000, &[100]).score(10), 400 + 300);
        assert_eq!(record(1000, &[0]).score(10), 1 + 300);
    }

    #[test]
    fn the_sum_of_the_difficulties_wraps_as_a_16_bit_word() {
        // 400 sounds at difficulty 100: the sum 40000 is negative as a signed word.
        let record = record(1000, &[100; 400]);
        assert_eq!(record.difficulty_sum, 40_000);
        assert_eq!(record.score(10), 1 + 300);
    }

    /// Two won games of the original in QEMU (world weight 16, "game won" set with gdb):
    /// 27 seconds and no item sound gave 265; 3027 seconds (an earlier start time) and a
    /// count of -1 in the difficulty list gave 294.
    #[test]
    fn the_scores_are_those_of_the_original() {
        assert_eq!(record(27, &[]).score(16), 265);
        let mut record = record(3027, &[]);
        record.difficulty_count = u16::MAX;
        assert_eq!(record.score(16), 294);
    }

    #[test]
    fn a_weight_of_0_counts_a_quotient_of_0() {
        assert_eq!(record(1000, &[]).score(0), 4 + 300);
    }
}
