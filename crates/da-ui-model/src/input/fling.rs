//! The glide of a scroll after a finger lifts, as in `iOS` and `macOS`: the content keeps the
//! speed of the finger and then slows down. A [`Fling`] records the recent moves of the
//! finger; its release gives a [`Glide`], and each frame takes the next part of the glide.
//!
//! The speed goes down by [`DECAY`] for each millisecond (the normal deceleration rate of
//! the scroll view of `UIKit` is 0.998), so the content stops in about 2 s.

use std::time::Duration;

/// The part of the speed that stays after each millisecond.
const DECAY: f32 = 0.998;
/// Only the moves in this time before the release give the speed.
const SAMPLE_WINDOW: Duration = Duration::from_millis(100);
/// A finger that stays still this long before it lifts gives no glide.
const STILL: Duration = Duration::from_millis(50);
/// The smallest speed that starts a glide, in CSS px for each millisecond.
const START_SPEED: f32 = 0.2;
/// The glide stops under this speed, in CSS px for each millisecond.
const STOP_SPEED: f32 = 0.02;

/// The recent heights of a finger that scrolls, in device px.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fling {
    samples: Vec<(Duration, f32)>,
}

impl Fling {
    /// Records the finger at the height `y` at `time`.
    pub fn track(&mut self, time: Duration, y: f32) {
        self.samples
            .retain(|&(at, _)| time.saturating_sub(at) <= SAMPLE_WINDOW);
        self.samples.push((time, y));
    }

    /// The glide when the finger lifts at `time`, with `k` device px for each CSS px. None
    /// for a slow finger or a finger that stopped before it lifted.
    #[must_use]
    pub fn release(&self, time: Duration, k: f32) -> Option<Glide> {
        let &(last_time, last_y) = self.samples.last()?;
        if time.saturating_sub(last_time) > STILL {
            return None;
        }
        let &(first_time, first_y) = self
            .samples
            .iter()
            .find(|&&(at, _)| last_time.saturating_sub(at) <= SAMPLE_WINDOW)?;
        let span = last_time.saturating_sub(first_time).as_secs_f32() * 1000.0;
        if span <= 0.0 {
            return None;
        }
        // The content scrolls down when the finger moves up.
        let speed = (first_y - last_y) / span;
        (speed.abs() >= START_SPEED * k).then_some(Glide {
            speed,
            time,
            stop: STOP_SPEED * k,
        })
    }
}

/// A scroll that goes on after the finger lifted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    /// Device px for each millisecond, positive to scroll down.
    speed: f32,
    time: Duration,
    stop: f32,
}

impl Glide {
    /// The scroll from the last step to `time` in device px, positive to scroll down. None
    /// when the glide has stopped.
    pub fn step(&mut self, time: Duration) -> Option<f32> {
        if self.speed.abs() < self.stop {
            return None;
        }
        let ms = time.saturating_sub(self.time).as_secs_f32() * 1000.0;
        self.time = self.time.max(time);
        let left = DECAY.powf(ms);
        // The integral of speed * DECAY^t over the step.
        let delta = self.speed * (left - 1.0) / DECAY.ln();
        self.speed *= left;
        Some(delta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    fn swipe(dy_per_16ms: f32) -> Fling {
        let mut fling = Fling::default();
        for step in 0..10_u16 {
            fling.track(
                ms(u64::from(step) * 16),
                500.0 - f32::from(step) * dy_per_16ms,
            );
        }
        fling
    }

    #[test]
    fn a_fast_swipe_up_glides_down_and_slows_to_a_stop() {
        let mut glide = swipe(16.0).release(ms(150), 1.0).unwrap();
        let first = glide.step(ms(166)).unwrap();
        assert!(
            (first - 16.0).abs() < 0.5,
            "the speed of the finger: {first}"
        );
        let mut total = first;
        let mut time = 166;
        let mut last = first;
        while let Some(delta) = glide.step(ms(time + 16)) {
            assert!(delta > 0.0 && delta < last, "it slows down");
            last = delta;
            total += delta;
            time += 16;
        }
        // 1 px/ms with a decay of 0.998/ms goes about 1 / -ln(0.998) = 500 px.
        assert!((400.0..520.0).contains(&total), "{total}");
        assert!(time < 2600, "it stops in about 2 s: {time}");
    }

    #[test]
    fn a_slow_drag_or_a_finger_that_stopped_gives_no_glide() {
        assert_eq!(swipe(1.0).release(ms(150), 1.0), None);
        assert_eq!(swipe(16.0).release(ms(300), 1.0), None);
        assert_eq!(Fling::default().release(ms(0), 1.0), None);
    }

    #[test]
    fn a_swipe_down_glides_up() {
        let mut glide = swipe(-16.0).release(ms(150), 3.0).unwrap();
        assert!(glide.step(ms(166)).unwrap() < 0.0);
    }
}
