//! A tap of a finger (or a pen, answer 62) on the play area walks the hero to the tapped
//! tile (`Play::walk_to`). A tap is a touch that ends in [`TAP_MAX`] and stays in
//! [`TAP_MAX_DISTANCE`] of its start. A longer touch, or a touch that moves further, is a
//! hold: the hero walks toward the finger only while it touches, as with the mouse
//! button. Each finger press starts the walk to the tile at once (`to_core`); a press
//! that is no tap then becomes the hold walk.

use std::time::Duration;

/// The longest touch that is a tap. The usual tap of a finger takes 100 to 200 ms.
pub const TAP_MAX: Duration = Duration::from_millis(250);
/// The longest move of a tap, in CSS px: a finger moves a little when it touches.
pub const TAP_MAX_DISTANCE: f32 = 10.0;

/// A pointer position in device px at a time of the host clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchPoint {
    pub x: f32,
    pub y: f32,
    pub time: Duration,
}

/// Whether `point` is in [`TAP_MAX_DISTANCE`] of `down`, with `dpr` device px for each
/// CSS px.
#[must_use]
pub fn in_tap_distance(down: TouchPoint, point: TouchPoint, dpr: f32) -> bool {
    (point.x - down.x).hypot(point.y - down.y) <= TAP_MAX_DISTANCE * dpr
}

/// Whether a touch from `down` to `up` is a tap.
#[must_use]
pub fn is_tap(down: TouchPoint, up: TouchPoint, dpr: f32) -> bool {
    up.time
        .checked_sub(down.time)
        .is_some_and(|time| time <= TAP_MAX)
        && in_tap_distance(down, up, dpr)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOWN: TouchPoint = TouchPoint {
        x: 100.0,
        y: 100.0,
        time: Duration::from_millis(1000),
    };

    fn at(dx: f32, dy: f32, ms: i64) -> TouchPoint {
        TouchPoint {
            x: 100.0 + dx,
            y: 100.0 + dy,
            time: Duration::from_millis(1000_u64.saturating_add_signed(ms)),
        }
    }

    #[test]
    fn a_short_touch_that_stays_in_place_is_a_tap() {
        let max_ms = i64::try_from(TAP_MAX.as_millis()).unwrap();
        assert!(is_tap(DOWN, at(0.0, 0.0, 120), 1.0));
        assert!(
            is_tap(DOWN, at(6.0, 8.0, max_ms), 1.0),
            "10 px and 250 ms are the limits"
        );
        assert!(!is_tap(DOWN, at(0.0, 0.0, max_ms + 1), 1.0), "a hold");
        assert!(
            !is_tap(DOWN, at(TAP_MAX_DISTANCE + 1.0, 0.0, 50), 1.0),
            "a drag"
        );
        assert!(!is_tap(DOWN, at(0.0, 0.0, -1), 1.0));
        assert!(in_tap_distance(DOWN, at(0.0, TAP_MAX_DISTANCE, 0), 1.0));
    }

    #[test]
    fn the_tap_distance_is_in_css_px() {
        assert!(
            is_tap(DOWN, at(12.0, 16.0, 100), 2.0),
            "20 device px at DPR 2"
        );
        assert!(!is_tap(DOWN, at(21.0, 0.0, 100), 2.0));
    }
}
