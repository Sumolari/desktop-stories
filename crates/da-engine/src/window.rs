//! The client area of the main window of the original: the places of the play area, the
//! inventory and the other parts, in window pixels with 0 0 at the top left corner of the
//! client area. The original sets the rectangles at `seg3:0x48FA` and the client size at
//! `seg4:0xB4CB`.

use crate::controls::Point;

/// A rectangle of window pixels. `right` and `bottom` are out of it, as in a Windows
/// `RECT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    #[must_use]
    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    #[must_use]
    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }

    #[must_use]
    pub const fn contains(self, point: Point) -> bool {
        point.x >= self.left && point.x < self.right && point.y >= self.top && point.y < self.bottom
    }

    /// The rectangle with `by` more pixels on each side.
    #[must_use]
    pub const fn grown(self, by: i32) -> Self {
        Self {
            left: self.left - by,
            top: self.top - by,
            right: self.right + by,
            bottom: self.bottom + by,
        }
    }
}

pub const CLIENT: Rect = Rect {
    left: 0,
    top: 0,
    right: 509,
    bottom: 314,
};
/// The play area: the view of the zone or the world map (game `+0x104E`).
pub const PLAY_AREA: Rect = Rect {
    left: 12,
    top: 12,
    right: 300,
    bottom: 300,
};
/// The rows of the inventory (game `+0x1056`).
pub const INVENTORY: Rect = Rect {
    left: 311,
    top: 11,
    right: 473,
    bottom: 235,
};
/// The scroll bar of the inventory (game `+0x105E`).
pub const SCROLL_BAR: Rect = Rect {
    left: 480,
    top: 11,
    right: 496,
    bottom: 235,
};
/// The box that equips a weapon (game `+0x1066`).
pub const WEAPON_BOX: Rect = Rect {
    left: 384,
    top: 256,
    right: 416,
    bottom: 288,
};
/// The health meter (game `+0x106E`).
pub const HEALTH: Rect = Rect {
    left: 443,
    top: 256,
    right: 476,
    bottom: 289,
};
/// The direction arrows (game `+0x107E`).
pub const ARROWS: Rect = Rect {
    left: 325,
    top: 250,
    right: 365,
    bottom: 290,
};
/// The top left corner of the score on the won screen (`seg4:0x22DA`).
pub const SCORE_AT: Point = Point { x: 216, y: 232 };

/// The height of one row of the inventory, and the size of its icon box.
pub const ROW_HEIGHT: i32 = 32;
/// The rows that the inventory shows (`seg4:0x345C`).
pub const INVENTORY_ROWS: usize = 7;

/// The window pixel of `at`, a pixel of the play area (see
/// [`crate::controls::MouseEvent`]).
#[must_use]
pub const fn from_play_area(at: Point) -> Point {
    Point {
        x: at.x + PLAY_AREA.left,
        y: at.y + PLAY_AREA.top,
    }
}

/// The play area pixel of `at`, a window pixel.
#[must_use]
pub const fn to_play_area(at: Point) -> Point {
    Point {
        x: at.x - PLAY_AREA.left,
        y: at.y - PLAY_AREA.top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_the_window_are_inside_the_client_area() {
        for part in [PLAY_AREA, INVENTORY, SCROLL_BAR, WEAPON_BOX, HEALTH, ARROWS] {
            assert!(part.left >= CLIENT.left && part.right <= CLIENT.right);
            assert!(part.top >= CLIENT.top && part.bottom <= CLIENT.bottom);
        }
        assert_eq!(
            INVENTORY.height(),
            ROW_HEIGHT * i32::try_from(INVENTORY_ROWS).unwrap()
        );
    }

    #[test]
    fn a_point_goes_from_the_play_area_to_the_window_and_back() {
        let at = Point { x: -3, y: 290 };
        assert_eq!(to_play_area(from_play_area(at)), at);
        assert_eq!(from_play_area(Point { x: 0, y: 0 }), Point { x: 12, y: 12 });
    }
}
