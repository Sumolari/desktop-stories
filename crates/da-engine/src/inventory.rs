//! The inventory list and its scroll bar, in window pixels (see [`crate::window`]).
//!
//! The original scroll bar is a Windows scroll bar control. Its handler (`seg3:0xE8C4`)
//! moves the scroll position by 1 for the arrows, by 7 for a page, or to the thumb, and
//! keeps it from 0 to the item count less 7 (`+0x1C`). The control itself shows the range
//! 0 to 1 when the inventory has 7 items or fewer (`seg4:0x29E4`). The parts of the control
//! below (arrow buttons and thumb of [`BUTTON`] pixels) are a guess in the style of
//! Windows 3.1, and the engine does not repeat a held arrow as Windows does.

use crate::controls::Point;
use crate::window::{INVENTORY, INVENTORY_ROWS, ROW_HEIGHT, Rect, SCROLL_BAR};

/// The height of each arrow button and of the thumb.
pub const BUTTON: i32 = 16;
/// The items that a page of the scroll bar moves.
const PAGE: i32 = 7;

/// The place in the inventory of the item under `at`, for the scroll position `scroll`
/// (`seg4:0x5A41`). It can be past the last item.
#[must_use]
pub fn index_at(at: Point, scroll: u16) -> Option<usize> {
    if !INVENTORY.contains(at) {
        return None;
    }
    let row = usize::try_from((at.y - INVENTORY.top) / ROW_HEIGHT).ok()?;
    Some(row + usize::from(scroll))
}

/// The highest scroll position for `count` items (`+0x1C`).
#[must_use]
pub fn scroll_limit(count: usize) -> u16 {
    u16::try_from(count.saturating_sub(INVENTORY_ROWS)).unwrap_or(u16::MAX)
}

/// The highest position of the scroll bar control for `count` items.
fn control_limit(count: usize) -> i32 {
    i32::from(scroll_limit(count)).max(1)
}

/// A part of the scroll bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollPart {
    LineUp,
    LineDown,
    PageUp,
    PageDown,
    Thumb,
}

pub const UP_BUTTON: Rect = Rect {
    bottom: SCROLL_BAR.top + BUTTON,
    ..SCROLL_BAR
};
pub const DOWN_BUTTON: Rect = Rect {
    top: SCROLL_BAR.bottom - BUTTON,
    ..SCROLL_BAR
};

/// The pixels that the top of the thumb can move.
const TRACK: i32 = DOWN_BUTTON.top - UP_BUTTON.bottom - BUTTON;

/// The thumb of the scroll bar for the scroll position `scroll` and `count` items. The
/// control shows a position past its range at the end of the range.
#[must_use]
pub fn thumb(scroll: u16, count: usize) -> Rect {
    let limit = control_limit(count);
    let top = UP_BUTTON.bottom + TRACK * i32::from(scroll).min(limit) / limit;
    Rect {
        top,
        bottom: top + BUTTON,
        ..SCROLL_BAR
    }
}

/// The part of the scroll bar at `at`.
#[must_use]
pub fn part_at(at: Point, scroll: u16, count: usize) -> Option<ScrollPart> {
    let thumb = thumb(scroll, count);
    if !SCROLL_BAR.contains(at) {
        None
    } else if UP_BUTTON.contains(at) {
        Some(ScrollPart::LineUp)
    } else if DOWN_BUTTON.contains(at) {
        Some(ScrollPart::LineDown)
    } else if at.y < thumb.top {
        Some(ScrollPart::PageUp)
    } else if at.y >= thumb.bottom {
        Some(ScrollPart::PageDown)
    } else {
        Some(ScrollPart::Thumb)
    }
}

/// The control position for the thumb with its top at `top`, rounded to the nearest one.
#[must_use]
pub fn thumb_position(top: i32, count: usize) -> i32 {
    let moved = (top - UP_BUTTON.bottom).clamp(0, TRACK);
    (moved * control_limit(count) + TRACK / 2) / TRACK
}

/// The scroll position after `part` (`seg3:0xE8C4`); `thumb` is the control position for
/// [`ScrollPart::Thumb`].
#[must_use]
pub fn scrolled(scroll: u16, count: usize, part: ScrollPart, thumb: i32) -> u16 {
    let wanted = match part {
        ScrollPart::LineUp => i32::from(scroll) - 1,
        ScrollPart::LineDown => i32::from(scroll) + 1,
        ScrollPart::PageUp => i32::from(scroll) - PAGE,
        ScrollPart::PageDown => i32::from(scroll) + PAGE,
        ScrollPart::Thumb => thumb,
    };
    let limit = i32::from(scroll_limit(count));
    u16::try_from(wanted.clamp(0, limit)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_in_a_row_gives_the_item_below_the_scroll_position() {
        let at = |y| Point { x: 400, y };
        assert_eq!(index_at(at(11), 0), Some(0));
        assert_eq!(index_at(at(42), 0), Some(0));
        assert_eq!(index_at(at(43), 3), Some(4));
        assert_eq!(index_at(at(234), 0), Some(6));
        assert_eq!(index_at(at(235), 0), None);
        assert_eq!(index_at(Point { x: 480, y: 20 }, 0), None);
    }

    #[test]
    fn the_scroll_position_stays_from_0_to_the_count_less_7() {
        assert_eq!(scrolled(0, 10, ScrollPart::LineUp, 0), 0);
        assert_eq!(scrolled(0, 10, ScrollPart::LineDown, 0), 1);
        assert_eq!(scrolled(1, 10, ScrollPart::PageDown, 0), 3);
        assert_eq!(scrolled(3, 10, ScrollPart::PageUp, 0), 0);
        assert_eq!(scrolled(0, 10, ScrollPart::Thumb, 9), 3);
        assert_eq!(scrolled(0, 5, ScrollPart::LineDown, 0), 0);
    }

    #[test]
    fn the_thumb_moves_over_the_track_and_gives_back_its_position() {
        assert_eq!(thumb(0, 10).top, UP_BUTTON.bottom);
        assert_eq!(thumb(3, 10).bottom, DOWN_BUTTON.top);
        assert_eq!(thumb_position(thumb(2, 10).top, 10), 2);
        let middle = Point {
            x: 488,
            y: thumb(0, 10).top + 4,
        };
        assert_eq!(part_at(middle, 0, 10), Some(ScrollPart::Thumb));
        assert_eq!(
            part_at(Point { x: 488, y: 200 }, 0, 10),
            Some(ScrollPart::PageDown)
        );
        assert_eq!(
            part_at(Point { x: 488, y: 12 }, 0, 10),
            Some(ScrollPart::LineUp)
        );
    }
}
