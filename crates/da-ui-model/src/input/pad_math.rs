//! The direction of a touch on the walk pad. The pad shows 4 quarters (board `InputPrompts`,
//! `touchPad`); a touch near the line between two quarters walks diagonally.

use da_frontend::UiAction;
use da_input::Direction8;

/// Half the angle of a diagonal band, in degrees. A straight direction gets the rest of
/// its quarter: 90 − 2 × 15 = 60 degrees.
pub const DIAGONAL_HALF_ANGLE: f32 = 15.0;

/// The radius of the center of the pad, as a part of the pad size, where a touch does not
/// walk (the inner circle of `touchPad`: 0.17 × size − 4 CSS px).
pub const PAD_CENTER: f32 = 0.17;

/// The ring between the inner circle and the center dead zone, in CSS px.
const CENTER_RING: f32 = 4.0;

/// The 8 directions by steps of 45 degrees from the right, clockwise (the screen y goes
/// down).
const STEPS: [Direction8; 8] = [
    Direction8::Right,
    Direction8::DownRight,
    Direction8::Down,
    Direction8::DownLeft,
    Direction8::Left,
    Direction8::UpLeft,
    Direction8::Up,
    Direction8::UpRight,
];

/// The walk direction of a point at (`dx`, `dy`) device px from the center of a pad of
/// `size` device px, with `dpr` device px for each CSS px, or `None` in the center. A
/// point out of the pad still has a direction, so a finger that slides out keeps the walk.
#[must_use]
pub fn pad_direction(dx: f32, dy: f32, size: f32, dpr: f32) -> Option<Direction8> {
    let dead_zone = (PAD_CENTER * size - CENTER_RING * dpr).max(0.0);
    if dx.hypot(dy) < dead_zone || (dx == 0.0 && dy == 0.0) {
        return None;
    }
    let angle = dy.atan2(dx).to_degrees().rem_euclid(360.0);
    let step = step_of(angle);
    if step.is_multiple_of(2) {
        return Some(STEPS[step]);
    }
    #[expect(clippy::cast_precision_loss, reason = "step is below 8")]
    let offset = angle - step as f32 * 45.0;
    if offset.abs() <= DIAGONAL_HALF_ANGLE {
        return Some(STEPS[step]);
    }
    Some(STEPS[(step + if offset < 0.0 { 7 } else { 1 }) % 8])
}

/// The nearest step of 45 degrees to `angle` (0 to 360), 0 to 7.
fn step_of(angle: f32) -> usize {
    let nearest = (angle / 45.0).round();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "nearest is 0 to 8"
    )]
    let step = nearest as usize;
    step % 8
}

/// The straight directions in a direction: up-left → [up, left].
#[must_use]
pub fn direction_parts(direction: Direction8) -> Vec<Direction8> {
    match direction {
        Direction8::UpLeft => vec![Direction8::Up, Direction8::Left],
        Direction8::UpRight => vec![Direction8::Up, Direction8::Right],
        Direction8::DownLeft => vec![Direction8::Down, Direction8::Left],
        Direction8::DownRight => vec![Direction8::Down, Direction8::Right],
        straight => vec![straight],
    }
}

/// The action of the core for a walk direction.
#[must_use]
pub const fn walk_action(direction: Direction8) -> UiAction {
    UiAction::Walk(direction)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(degrees: f32, radius: f32) -> Option<Direction8> {
        let radians = degrees.to_radians();
        pad_direction(radius * radians.cos(), radius * radians.sin(), 160.0, 1.0)
    }

    #[test]
    fn the_walk_pad_gives_4_straight_and_4_narrow_diagonal_directions() {
        use Direction8::{Down, DownLeft, DownRight, Left, Right, Up, UpLeft, UpRight};
        assert_eq!(at(0.0, 60.0), Some(Right));
        assert_eq!(at(90.0, 60.0), Some(Down));
        assert_eq!(at(180.0, 60.0), Some(Left));
        assert_eq!(at(270.0, 60.0), Some(Up));
        assert_eq!(at(-90.0, 60.0), Some(Up));
        assert_eq!(at(45.0, 60.0), Some(DownRight));
        assert_eq!(at(135.0, 60.0), Some(DownLeft));
        assert_eq!(at(225.0, 60.0), Some(UpLeft));
        assert_eq!(at(315.0, 60.0), Some(UpRight));
        assert_eq!(
            at(45.0 + 14.0, 60.0),
            Some(DownRight),
            "inside the diagonal band"
        );
        assert_eq!(
            at(45.0 + 16.0, 60.0),
            Some(Down),
            "past the band: the nearer straight direction"
        );
        assert_eq!(at(45.0 - 16.0, 60.0), Some(Right));
        assert_eq!(at(315.0 + 20.0, 60.0), Some(Right));
        assert_eq!(at(0.0, 5.0), None, "the center does not walk");
        assert_eq!(
            at(0.0, 500.0),
            Some(Right),
            "a finger out of the pad keeps its direction"
        );
    }

    #[test]
    fn the_dead_center_scales_with_the_device_pixel_ratio() {
        // Size 320 device px at DPR 2: dead zone 0.17 × 320 − 8 = 46.4 device px.
        assert_eq!(pad_direction(46.0, 0.0, 320.0, 2.0), None);
        assert_eq!(
            pad_direction(47.0, 0.0, 320.0, 2.0),
            Some(Direction8::Right)
        );
    }

    #[test]
    fn direction_parts_and_walk_actions() {
        assert_eq!(
            direction_parts(Direction8::UpLeft),
            [Direction8::Up, Direction8::Left]
        );
        assert_eq!(direction_parts(Direction8::Down), [Direction8::Down]);
        assert_eq!(walk_action(Direction8::DownRight).name(), "walk-down-right");
    }
}
