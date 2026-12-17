//! Frames per second of a front end, for [`crate::Toggle::FrameStats`].

use std::collections::VecDeque;
use std::time::Duration;

/// The statistics use the frames of this last time.
const WINDOW: Duration = Duration::from_secs(10);
/// The "now" value uses the frames of this last time.
const NOW_WINDOW: Duration = Duration::from_secs(1);

/// Frames per second, from the times between the frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameRates {
    /// In the last second.
    pub now: f64,
    /// In the last 10 seconds.
    pub average: f64,
    /// Of the slowest 1% of the frames of the last 10 seconds (at least one frame): the
    /// number of these frames divided by their time. A low value shows stutter that the
    /// average hides.
    pub one_percent_low: f64,
}

#[derive(Debug, Clone, Default)]
pub struct FrameStats {
    last_frame: Option<Duration>,
    /// The time between each two frames, oldest first.
    frame_times: VecDeque<Duration>,
    total: Duration,
}

impl FrameStats {
    /// Records a frame at `now` of a clock of the front end.
    pub fn record(&mut self, now: Duration) {
        if let Some(last) = self.last_frame.replace(now) {
            let frame_time = now.saturating_sub(last);
            self.frame_times.push_back(frame_time);
            self.total += frame_time;
        }
        while self.total > WINDOW {
            let Some(oldest) = self.frame_times.pop_front() else {
                break;
            };
            self.total -= oldest;
        }
    }

    /// The times between the last `count` frames (fewer at the start), oldest first.
    pub fn recent(&self, count: usize) -> impl Iterator<Item = Duration> + '_ {
        let skip = self.frame_times.len().saturating_sub(count);
        self.frame_times.iter().skip(skip).copied()
    }

    /// `None` before two frames.
    #[must_use]
    pub fn rates(&self) -> Option<FrameRates> {
        if self.frame_times.is_empty() || self.total.is_zero() {
            return None;
        }
        let rate = |frames: usize, time: Duration| {
            #[allow(clippy::cast_precision_loss, reason = "a few thousand frames")]
            let frames = frames as f64;
            frames / time.as_secs_f64().max(f64::MIN_POSITIVE)
        };
        let (mut recent, mut recent_time) = (0, Duration::ZERO);
        for &frame_time in self.frame_times.iter().rev() {
            if recent_time + frame_time > NOW_WINDOW && recent > 0 {
                break;
            }
            recent += 1;
            recent_time += frame_time;
        }
        let mut slowest: Vec<Duration> = self.frame_times.iter().copied().collect();
        slowest.sort_unstable_by(|a, b| b.cmp(a));
        let count = slowest.len().div_ceil(100);
        let slowest_time: Duration = slowest[..count].iter().sum();
        Some(FrameRates {
            now: rate(recent, recent_time),
            average: rate(self.frame_times.len(), self.total),
            one_percent_low: rate(count, slowest_time),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn rates_of_steady_frames_with_one_slow_frame() {
        let mut stats = FrameStats::default();
        assert_eq!(stats.rates(), None);
        let mut now = Duration::ZERO;
        stats.record(now);
        for frame in 0..200 {
            now += if frame == 50 {
                Duration::from_millis(100)
            } else {
                Duration::from_millis(10)
            };
            stats.record(now);
        }
        let rates = stats.rates().unwrap();
        assert!(close(rates.now, 100.0), "{rates:?}");
        assert!(close(rates.average, 200.0 / 2.09), "{rates:?}");
        // 200 frames: the slowest 1% is 2 frames, 100 ms and 10 ms.
        assert!(close(rates.one_percent_low, 2.0 / 0.11), "{rates:?}");
    }

    #[test]
    fn old_frames_leave_the_window() {
        let mut stats = FrameStats::default();
        stats.record(Duration::ZERO);
        stats.record(Duration::from_secs(5));
        for frame in 1..=1000 {
            stats.record(Duration::from_secs(5) + Duration::from_millis(frame * 10));
        }
        let rates = stats.rates().unwrap();
        assert!(close(rates.average, 100.0), "{rates:?}");
    }
}
