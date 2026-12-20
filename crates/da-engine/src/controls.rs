//! The control of the hero with the keys and the mouse, and the walk, as `DESKADV.EXE`
//! does it. The handlers are in the message map of the game view (`seg1:0x12A`); the
//! addresses are in segment 4 unless written otherwise.
//!
//! In normal play the game is in the standing mode or in the walking mode (modes 3 and 2
//! of the game, field `+0x4A`). The timer tick (`seg4:0x2042`) does this:
//! - At the start, while the left mouse button is held: the standing mode becomes the
//!   walking mode.
//! - Standing mode (`seg4:0x2632`): the characters act, the hero shows the standing frame
//!   of its direction, and the cell that the hero stands on starts a check.
//! - Walking mode (`seg4:0x24E0`): the characters act, the step counter goes from 0 to 3
//!   and again, a kept walk key becomes the direction (`seg4:0x2518`), and the hero walks
//!   one cell in the direction (`seg4:0x733E`). The cell that the hero stands on starts
//!   no check in this mode.
//! - Any other state (a text, a script, an attack) ends the walking mode; after it the
//!   game is in the standing mode.
//!
//! Keys (`WM_KEYDOWN` `seg4:0x877C`, `WM_KEYUP` `seg4:0x8D78`):
//! - Eight keys walk: the arrows, and Home, Page Up, End and Page Down for the diagonals
//!   (`seg4:0x2536`). The game keeps only the last walk key that was pressed, so two
//!   arrows held together do not make a diagonal.
//! - A press of a walk key keeps the key for the next tick, starts the keyboard mode
//!   (`+0x42`), and changes the standing mode to the walking mode. The walk goes on in
//!   each tick until it ends.
//! - The release of any key ends the keyboard mode and the walking mode, also the
//!   release of Shift or of a key that does not walk. So a press and a release before
//!   the next tick give no step.
//! - Windows sends the last key pressed again while it is held. The engine sends it again
//!   once in each tick; Windows first waits for the repeat delay of the keyboard
//!   settings. The repeated key starts the walking mode again, for example after a text.
//! - Space and Insert attack, only in the standing mode. While a found item blinks
//!   (mode 9), Space and Insert take it (`seg4:0x8942`); Enter does not.
//! - The game reads Shift (`+0x94`) at each key and mouse message. A walk with Shift held
//!   pushes and pulls, but not in a diagonal direction.
//!
//! Mouse (`WM_MOUSEMOVE` `seg4:0x699C`, `WM_LBUTTONDOWN` `seg4:0x4F2E`, `WM_LBUTTONUP`
//! `seg4:0x593E`, `WM_RBUTTONDOWN` `seg4:0x6F44`, `WM_SETCURSOR` `seg4:0x6668`):
//! - The play area shows a view of 288 × 288 pixels of the zone (`seg3:0xBD3A`): all of a
//!   zone 9 cells wide; else on each axis from 128 pixels before the hero cell, but not
//!   out of the zone. The view moves when the hero changes cell. The mouse points are
//!   pixels of the play area, also the kept cursor (`+0x4C`): when the view moves, the
//!   same point is over another part of the zone.
//! - A move of the mouse cancels a kept walk key and ends the keyboard mode (and its
//!   walking mode). Then, if the cursor is in the play area or the left button is held,
//!   the left button sets `+0x3A` and the cursor sets the direction (see
//!   [`mouse_heading`]).
//! - A press of the left button in the standing mode, in the play area or less than 12
//!   pixels around it, holds the walk (`+0x3A`), adds 1 to the step counter, and starts
//!   the walking mode. A press in the walking mode only changes to the standing mode.
//!   The release of the button ends the walking mode and the hold.
//! - After each walk step out of the keyboard mode, the cursor sets the direction again
//!   from the new hero cell (`seg4:0x86DB`).
//! - Windows asks for the cursor (`WM_SETCURSOR`) before each mouse message. Out of the
//!   keyboard mode, with the cursor at most 12 pixels out of the play area or the walk
//!   held, the hero then shows the frame of the direction: a walking frame in the walking
//!   mode, else the standing frame. The walk also asks for it after each step.
//! - The right button attacks, only in the standing mode.
//! - While a found item blinks, a press and a release of the left button on its cell
//!   take it (`seg4:0x58DA`, `seg4:0x5FC2`).
//!
//! The walk of one cell (`seg4:0x733E`):
//! - Direction (0, 0): the hero shows the standing frame.
//! - A tile on the object layer of the target cell: the hero bumps into it and does not
//!   turn. The hero pushes the object if Shift is held.
//!   After the bump check, if nothing else happened, the hero steps diagonally around the
//!   object when a cell to its side is empty (see `GameState::step_aside`).
//! - A target cell out of the zone: the hero goes into the zone of the next world cell, or
//!   the original plays `NOGO.WAV` (see `World::cross_edge` for the rules). The change
//!   has no frames: the original runs only the arrival check, then slides the view in 18
//!   steps of 50 ms inside one timer message (see `EdgeSlide`), and ends in the standing
//!   mode.
//! - Else the hero goes into the cell: no other layer of the cell is checked, also not in
//!   a diagonal step. A hotspot of the cell takes effect. On a cell without a hotspot,
//!   with Shift held, the hero pulls a pushable object from the cell behind into the cell
//!   that it left (`seg4:0x82B7`).
//! - After a step the hero shows the walking frame of the direction and the step counter.
//!
//! The frames (`seg3:0x76E`): the column comes from the direction (up 0, down 1, up-left
//! 2, left 3, down-left 4, up-right 5, right 6, down-right 7; no direction is down). The
//! step counter gives the row: 1 gives row 1, 3 gives row 2, and the others row 0, the
//! standing frame.

use std::fmt;

use crate::input::{Buttons, WALK_KEYS};
use crate::world::{Direction, GameEnd, Position};

/// The cell size in pixels.
pub(crate) const CELL: i32 = 32;
/// The ticks between two changes of the blink flag while a found item waits (timer mode 9,
/// `seg4:0x28A6`).
pub const FOUND_ITEM_BLINK_TICKS: u8 = 2;
/// The size of the play area, in pixels.
const PLAY_AREA: i32 = 288;
/// The cursor points to an edge when it is this near to the edge of the play area.
const EDGE_BAND: i32 = 16;
/// `WM_SETCURSOR` and the click that starts a walk accept the cursor this far out of the
/// play area.
const CURSOR_MARGIN: i32 = 12;

/// A direction of the hero: -1, 0 or 1 on each axis (fields `+0x9A` and `+0x9C`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Heading {
    pub dx: i8,
    pub dy: i8,
}

impl Heading {
    pub const NONE: Self = Self::new(0, 0);
    pub const UP: Self = Self::new(0, -1);
    pub const DOWN: Self = Self::new(0, 1);
    pub const LEFT: Self = Self::new(-1, 0);
    pub const RIGHT: Self = Self::new(1, 0);
    pub const UP_LEFT: Self = Self::new(-1, -1);
    pub const UP_RIGHT: Self = Self::new(1, -1);
    pub const DOWN_LEFT: Self = Self::new(-1, 1);
    pub const DOWN_RIGHT: Self = Self::new(1, 1);

    /// Values out of -1..=1 become -1 or 1.
    #[must_use]
    pub const fn new(dx: i8, dy: i8) -> Self {
        Self {
            dx: dx.signum(),
            dy: dy.signum(),
        }
    }

    #[must_use]
    pub fn is_diagonal(self) -> bool {
        self.dx != 0 && self.dy != 0
    }

    /// The direction along one axis, if `self` is one.
    #[must_use]
    pub fn cardinal(self) -> Option<Direction> {
        match (self.dx, self.dy) {
            (0, -1) => Some(Direction::Up),
            (0, 1) => Some(Direction::Down),
            (-1, 0) => Some(Direction::Left),
            (1, 0) => Some(Direction::Right),
            _ => None,
        }
    }

    /// The direction of an attack (`seg4:0x6F7F`): up for up-left and up-right, left for
    /// down-left, right for down-right. No attack without a direction.
    #[must_use]
    pub fn attack_direction(self) -> Option<Direction> {
        match (self.dx, self.dy) {
            (_, -1) if self.dx != 0 => Some(Direction::Up),
            (-1, 1) => Some(Direction::Left),
            (1, 1) => Some(Direction::Right),
            _ => self.cardinal(),
        }
    }

    /// The column of the frame of a character for this direction (`seg3:0x76E`).
    #[must_use]
    pub fn frame_column(self) -> usize {
        match (self.dx, self.dy) {
            (0, -1) => 0,
            (-1, -1) => 2,
            (-1, 0) => 3,
            (-1, 1) => 4,
            (1, -1) => 5,
            (1, 0) => 6,
            (1, 1) => 7,
            _ => 1,
        }
    }

    /// The cell one step from `position` in this direction, if it is not before the
    /// first row or column.
    #[must_use]
    pub fn from(self, position: Position) -> Option<Position> {
        Some(Position {
            x: position.x.checked_add_signed(isize::from(self.dx))?,
            y: position.y.checked_add_signed(isize::from(self.dy))?,
        })
    }
}

/// The name of the walk button of this direction, or `none`.
impl fmt::Display for Heading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match WALK_KEYS.iter().find(|(_, heading)| heading == self) {
            Some((key, _)) => key.fmt(f),
            None => f.write_str("none"),
        }
    }
}

impl From<Direction> for Heading {
    fn from(direction: Direction) -> Self {
        match direction {
            Direction::Up => Self::UP,
            Direction::Down => Self::DOWN,
            Direction::Left => Self::LEFT,
            Direction::Right => Self::RIGHT,
        }
    }
}

/// The arguments of the last frame choice of the hero (`seg3:0x76E`): the direction and
/// the step counter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pose {
    pub heading: Heading,
    pub step: u8,
}

impl Pose {
    /// The standing frame of a direction (`seg3:0x754`).
    #[must_use]
    pub const fn standing(heading: Heading) -> Self {
        Self { heading, step: 0 }
    }

    /// The row of the frame: 0 standing, 1 and 2 the two walking steps.
    #[must_use]
    pub fn frame_row(self) -> usize {
        match self.step {
            1 => 1,
            3 => 2,
            _ => 0,
        }
    }
}

/// A point in the pixels of the current zone: (0, 0) is the top left of the zone. Values
/// out of the zone are allowed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseAction {
    Move,
    LeftDown,
    LeftUp,
    RightDown,
}

/// A message of the mouse, at a pixel of the play area: the view of 288 × 288 pixels
/// (see [`view_origin`]), with 0 0 at its top left corner. The original gets the same
/// point, less the corner of the play area in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MouseEvent {
    pub action: MouseAction,
    pub at: Point,
}

/// The time that a key is held before the system repeats it. The original gets the repeats
/// of the keyboard driver of Windows: `KeyboardDelay=2` in `WIN.INI` of the QEMU Windows
/// 3.11 (`SystemParametersInfo` documents 0 to 3 as about 250 ms to 1 s), and
/// `KeyboardSpeed=31`, about 30 repeats a second, so after the delay one repeat comes in
/// each tick. Not measured: the QEMU keyboard sends no repeats.
pub const KEY_REPEAT_DELAY: std::time::Duration = std::time::Duration::from_millis(750);

/// The fields of the game view that the keys and the mouse change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags of the original game view, which can be set together"
)]
pub struct Controls {
    /// The walking mode of normal play; else the standing mode.
    pub walking: bool,
    /// The last input was a walk key (`+0x42`).
    pub keyboard: bool,
    /// A walk key that the next tick of the walking mode uses (`+0x46`, `+0x40`).
    pub key: Option<Heading>,
    /// The key that the system sends again while it is held: the last key pressed.
    pub repeat: Option<Buttons>,
    /// How long [`Controls::repeat`] is held, counted in ticks; the system repeats it from
    /// [`Controls::repeat_delay`] on.
    pub repeat_held: std::time::Duration,
    /// The time before the system repeats a held key: [`KEY_REPEAT_DELAY`] in a new game.
    /// At zero the key repeats in each tick, as the key sends of the QEMU test scripts.
    pub repeat_delay: std::time::Duration,
    /// Buttons pressed since the last tick, so that a short press is not lost.
    pub pressed: Buttons,
    /// The last cursor position of a mouse move (`+0x4C`).
    pub cursor: Option<Point>,
    /// The left button is down.
    pub left_button: bool,
    /// The left button holds the walk (`+0x3A`).
    pub mouse_walk: bool,
    /// The left button went down on the cell of a found item (`+0x3E`).
    pub item_click: bool,
    /// A click on the cell of a found item takes it at the next tick.
    pub take_item: bool,
    /// The world map shows in the play area (`+0x9E`, timer mode 7 with `+0x4C` = 4).
    pub map_open: bool,
    /// The blink flag (`+0x4A`): the current cell of the map shows its marker, and a found
    /// item shows. It changes every [`crate::map_view::BLINK_TICKS`] ticks of the map and
    /// every [`FOUND_ITEM_BLINK_TICKS`] ticks while a found item waits, and it stays from
    /// one blink to the next.
    pub map_blink: bool,
    /// The ticks since the last change of `map_blink` (`+0x92`). The won screen counts its
    /// ticks here too.
    pub map_ticks: u8,
    /// The found item shows at its cell. The original draws it when it appears
    /// (`seg4:0x7B8`), and then at each change of `map_blink`, it draws the item when the
    /// flag is set and the cell without the item when it is clear (`seg4:0x28B0`).
    pub found_item_shown: bool,
    /// The window of the game is not active, so the game pauses. When the main window of
    /// the original loses the activation, also for a modal dialog such as Ctrl+F8, it
    /// keeps the mode and sets mode 0, whose timer tick does nothing; with an item
    /// carried (mode 4) it first puts the item back and keeps mode 3. When the window is
    /// active again, the mode comes back (`seg4:0xB862`). The timer of mode 10 does
    /// nothing, and the handler does not pause it. Checked in QEMU (2026-12-07): the
    /// character tick counter stops while the Ctrl+F8 dialog is open.
    pub inactive: bool,
    /// "Pausa" (P, command 0x8002, `seg4:0x92CC`) paused the game: as for an inactive
    /// window, the original keeps the mode (view `+0x36`) and sets mode 0, and the next
    /// "Pausa" gives the mode back. The menu item is off in the modes 1, 4 to 7 and 9
    /// (`seg4:0x931C`): a carried item, a text, a zone change, the map or another mode 7
    /// screen, a found item. The mouse handlers do nothing in mode 0.
    pub paused: bool,
    /// A teleporter opened the map (`+0x64`): a click on a kind 1 cell can take the hero
    /// there. Every way out of the map clears it.
    pub map_teleport: bool,
    /// Counts the ticks of the walking mode, for the walking frames (`+0x98`).
    pub step_counter: u8,
    /// The left button went down on the inventory in the standing mode (`+0x3C`).
    pub inventory_press: bool,
    /// The first item that the inventory shows (scroll bar `+0x1E`).
    pub inventory_scroll: u16,
    /// The item that the cursor carries (timer mode 4, `+0xAE`).
    pub carried: Option<Carried>,
    /// The left button holds the thumb of the scroll bar, this many pixels below the top of
    /// the thumb.
    pub scroll_thumb: Option<i32>,
    /// The screen at the end of the game (timer mode 7 with `+0x4C` = 2 or 3).
    pub end_screen: Option<EndScreen>,
}

/// The screen at the end of a game: the zone of kind 13 (won) or 14 (lost) without the hero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndScreen {
    pub end: GameEnd,
    /// The score that the won screen shows.
    pub score: Option<u16>,
    /// The zone and the hero cell at the end of the game (`+0x108E`, `+0x108A`, `+0x108C`).
    /// A click on the won screen goes back there.
    pub zone: u16,
    pub hero: Position,
}

/// An item that the player took from the inventory to drop it somewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Carried {
    /// The item tile (`+0xA8`).
    pub item: u16,
    /// Its place in the inventory (`+0xAC`); the inventory does not show its tile.
    pub index: u16,
}

/// The top left pixel of the view of the play area (`seg3:0xBD3A`).
#[must_use]
pub fn view_origin(zone_width: usize, hero: Position) -> Point {
    if zone_width == 9 {
        return Point::default();
    }
    let axis = |cell: usize| {
        let pixel = i32::try_from(cell).map_or(i32::MAX, |cell| cell.saturating_mul(CELL));
        (pixel - 4 * CELL).clamp(0, PLAY_AREA)
    };
    Point {
        x: axis(hero.x),
        y: axis(hero.y),
    }
}

/// The zone cell under the pixel `at` of the play area, with the view of
/// [`view_origin`]. None for a pixel out of the play area.
#[must_use]
pub fn cell_in_view(zone_width: usize, hero: Position, at: Point) -> Option<Position> {
    if !in_play_area(at) {
        return None;
    }
    let origin = view_origin(zone_width, hero);
    let cell = |pixel: i32| usize::try_from(pixel / CELL).ok();
    Some(Position {
        x: cell(at.x + origin.x)?,
        y: cell(at.y + origin.y)?,
    })
}

/// The pixel of the play area at the center of the zone cell `cell`, with the view of
/// [`view_origin`]. It can be out of the play area.
#[must_use]
pub fn cell_center_in_view(zone_width: usize, hero: Position, cell: Position) -> Point {
    let origin = view_origin(zone_width, hero);
    let center = |cell: usize| {
        i32::try_from(cell).map_or(i32::MAX, |cell| {
            cell.saturating_mul(CELL).saturating_add(CELL / 2)
        })
    };
    Point {
        x: center(cell.x) - origin.x,
        y: center(cell.y) - origin.y,
    }
}

/// A rectangle as Windows tests it: the right and bottom edges are outside.
#[derive(Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    fn around(left: i32, top: i32, size: i32) -> Self {
        Self {
            left,
            top,
            right: left + size,
            bottom: top + size,
        }
    }

    fn grown(self, by: i32) -> Self {
        Self {
            left: self.left - by,
            top: self.top - by,
            right: self.right + by,
            bottom: self.bottom + by,
        }
    }

    fn contains(self, at: Point) -> bool {
        (self.left..self.right).contains(&at.x) && (self.top..self.bottom).contains(&at.y)
    }

    /// The direction from the rectangle to `at`, on each axis.
    fn heading_to(self, at: Point) -> Heading {
        let axis = |low: i32, high: i32, value: i32| i8::from(high < value) - i8::from(low > value);
        Heading::new(
            axis(self.left, self.right, at.x),
            axis(self.top, self.bottom, at.y),
        )
    }
}

fn play_area() -> Rect {
    Rect::around(0, 0, PLAY_AREA)
}

/// The cursor at `at` is in the play area.
pub(crate) fn in_play_area(at: Point) -> bool {
    play_area().contains(at)
}

/// The cursor at `at` is in the play area or at most 12 pixels out of it.
pub(crate) fn near_play_area(at: Point) -> bool {
    play_area().grown(CURSOR_MARGIN).contains(at)
}

/// The direction that the cursor at `at` gives (`seg4:0x6A98`): near an edge of the play
/// area, towards that edge; else from the hero cell. The cell shrunk by 4 pixels gives no
/// direction; the rest of the cell compares with the shrunk cell; the 8 pixels around the
/// cell compare with the cell; and further away compares with the cell grown by 8 pixels.
#[must_use]
pub fn mouse_heading(zone_width: usize, hero: Position, at: Point) -> Heading {
    mouse_heading_in_view(view_origin(zone_width, hero), hero, at)
}

/// [`mouse_heading`] with the play area at `origin` of the zone.
#[must_use]
pub fn mouse_heading_in_view(origin: Point, hero: Position, at: Point) -> Heading {
    let edge = |value: i32| i8::from(value > PLAY_AREA - EDGE_BAND) - i8::from(value < EDGE_BAND);
    let towards_edge = Heading::new(edge(at.x), edge(at.y));
    if towards_edge != Heading::NONE {
        return towards_edge;
    }
    let pixel = |cell: usize| i32::try_from(cell).map_or(i32::MAX, |cell| cell * CELL);
    let cell = Rect::around(pixel(hero.x) - origin.x, pixel(hero.y) - origin.y, CELL);
    let inner = cell.grown(-4);
    let outer = cell.grown(8);
    if !outer.contains(at) {
        outer.heading_to(at)
    } else if inner.contains(at) {
        Heading::NONE
    } else if cell.contains(at) {
        inner.heading_to(at)
    } else {
        cell.heading_to(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, y: i32) -> Point {
        Point { x, y }
    }

    const HERO: Position = Position { x: 4, y: 4 };

    #[test]
    fn the_view_follows_the_hero_in_a_large_zone_only() {
        assert_eq!(view_origin(9, Position { x: 8, y: 8 }), at(0, 0));
        assert_eq!(view_origin(18, Position { x: 4, y: 3 }), at(0, 0));
        assert_eq!(view_origin(18, Position { x: 5, y: 13 }), at(32, 288));
        assert_eq!(view_origin(18, Position { x: 17, y: 9 }), at(288, 160));
    }

    #[test]
    fn the_cursor_gives_the_direction_from_the_hero_cell() {
        let heading = |x, y| mouse_heading(9, HERO, at(x, y));
        // The hero cell is (128, 128) to (160, 160).
        assert_eq!(heading(140, 140), Heading::NONE, "inside the shrunk cell");
        assert_eq!(
            heading(129, 140),
            Heading::LEFT,
            "in the border of the cell"
        );
        assert_eq!(heading(129, 129), Heading::UP_LEFT);
        assert_eq!(heading(124, 140), Heading::LEFT, "near the cell");
        assert_eq!(
            heading(124, 128),
            Heading::LEFT,
            "near, but level with the cell"
        );
        assert_eq!(heading(124, 127), Heading::UP_LEFT);
        assert_eq!(
            heading(100, 125),
            Heading::LEFT,
            "far, level with the grown cell"
        );
        assert_eq!(heading(100, 119), Heading::UP_LEFT);
        assert_eq!(heading(200, 250), Heading::DOWN_RIGHT);
    }

    /// The directions that the original stored (game `+0x9A`, `+0x9C`) for cursor positions in
    /// client pixels (play area + 12), with the hero at (11, 5) of an 18-wide zone and the
    /// view origin at (224, 32): the hero cell is client (140, 140) to (172, 172).
    const ORIGINAL_DIRECTIONS: &[(i32, i32, i8, i8)] = &[
        (130, 156, -1, 0),
        (156, 130, 0, -1),
        (131, 156, -1, 0),
        (156, 131, 0, -1),
        (132, 156, -1, 0),
        (156, 132, 0, -1),
        (133, 156, -1, 0),
        (156, 133, 0, -1),
        (135, 156, -1, 0),
        (156, 135, 0, -1),
        (136, 156, -1, 0),
        (156, 136, 0, -1),
        (139, 156, -1, 0),
        (156, 139, 0, -1),
        (140, 156, -1, 0),
        (156, 140, 0, -1),
        (143, 156, -1, 0),
        (156, 143, 0, -1),
        (144, 156, 0, 0),
        (156, 144, 0, 0),
        (145, 156, 0, 0),
        (156, 145, 0, 0),
        (156, 156, 0, 0),
        (167, 156, 0, 0),
        (156, 167, 0, 0),
        (168, 156, 0, 0),
        (156, 168, 0, 0),
        (169, 156, 1, 0),
        (156, 169, 0, 1),
        (171, 156, 1, 0),
        (156, 171, 0, 1),
        (172, 156, 0, 0),
        (156, 172, 0, 0),
        (175, 156, 1, 0),
        (156, 175, 0, 1),
        (176, 156, 1, 0),
        (156, 176, 0, 1),
        (179, 156, 1, 0),
        (156, 179, 0, 1),
        (180, 156, 0, 0),
        (156, 180, 0, 0),
        (181, 156, 1, 0),
        (156, 181, 0, 1),
        (183, 156, 1, 0),
        (156, 183, 0, 1),
        (20, 156, -1, 0),
        (156, 20, 0, -1),
        (27, 156, -1, 0),
        (156, 27, 0, -1),
        (28, 156, -1, 0),
        (156, 28, 0, -1),
        (29, 156, -1, 0),
        (156, 29, 0, -1),
        (283, 156, 1, 0),
        (156, 283, 0, 1),
        (284, 156, 1, 0),
        (156, 284, 0, 1),
        (285, 156, 1, 0),
        (156, 285, 0, 1),
        (295, 156, 1, 0),
        (156, 295, 0, 1),
        (131, 131, -1, -1),
        (132, 132, -1, -1),
        (136, 136, -1, -1),
        (139, 139, -1, -1),
        (140, 140, -1, -1),
        (143, 143, -1, -1),
        (144, 144, 0, 0),
        (169, 169, 1, 1),
        (172, 172, 0, 0),
        (175, 175, 1, 1),
        (176, 176, 1, 1),
        (180, 180, 0, 0),
        (181, 181, 1, 1),
        (140, 175, 0, 1),
        (175, 140, 1, 0),
        (132, 180, 0, 0),
        (180, 132, 0, 0),
        (28, 28, -1, -1),
        (284, 284, 1, 1),
        (28, 284, -1, 1),
    ];

    #[test]
    fn the_cursor_directions_are_those_of_the_original() {
        let hero = Position { x: 11, y: 5 };
        for &(x, y, dx, dy) in ORIGINAL_DIRECTIONS {
            assert_eq!(
                mouse_heading(18, hero, at(x - 12, y - 12)),
                Heading::new(dx, dy),
                "client ({x}, {y})"
            );
        }
    }

    #[test]
    fn near_an_edge_of_the_play_area_the_cursor_points_to_the_edge() {
        let heading = |x, y| mouse_heading(9, HERO, at(x, y));
        assert_eq!(heading(15, 140), Heading::LEFT);
        assert_eq!(
            heading(16, 140),
            Heading::LEFT,
            "not in the band: from the cell"
        );
        assert_eq!(heading(273, 140), Heading::RIGHT);
        assert_eq!(heading(273, 5), Heading::UP_RIGHT);
        assert_eq!(heading(140, 280), Heading::DOWN);
        // In a large zone, the play area is the view.
        assert_eq!(
            mouse_heading(18, Position { x: 9, y: 9 }, at(3, 140)),
            Heading::LEFT
        );
    }

    /// The mouse moves of a new game in QEMU (`parity/hdwatch2.gdb`): cursor at client
    /// (253, 137), hero at zone pixel (352, 160), view origin still 0 0. The original set
    /// up-left; with the view of the hero (224, 32) the cursor is right of the hero.
    #[test]
    fn with_the_view_at_0_0_the_cursor_of_a_new_game_points_up_left() {
        let hero = Position { x: 11, y: 5 };
        let cursor = at(253 - 12, 137 - 12);
        assert_eq!(
            mouse_heading_in_view(Point::default(), hero, cursor),
            Heading::UP_LEFT
        );
        assert_eq!(mouse_heading(18, hero, cursor), Heading::RIGHT);
    }

    #[test]
    fn frames_have_a_column_for_each_direction_and_a_row_for_each_step() {
        let columns: Vec<usize> = [
            Heading::UP,
            Heading::DOWN,
            Heading::UP_LEFT,
            Heading::LEFT,
            Heading::DOWN_LEFT,
            Heading::UP_RIGHT,
            Heading::RIGHT,
            Heading::DOWN_RIGHT,
            Heading::NONE,
        ]
        .into_iter()
        .map(Heading::frame_column)
        .collect();
        assert_eq!(columns, [0, 1, 2, 3, 4, 5, 6, 7, 1]);
        let rows: Vec<usize> = (0..=4)
            .map(|step| {
                Pose {
                    heading: Heading::UP,
                    step,
                }
                .frame_row()
            })
            .collect();
        assert_eq!(rows, [0, 1, 0, 2, 0]);
    }

    #[test]
    fn a_diagonal_attacks_up_left_or_right() {
        let directions: Vec<Option<Direction>> = [
            Heading::UP_LEFT,
            Heading::UP_RIGHT,
            Heading::DOWN_LEFT,
            Heading::DOWN_RIGHT,
            Heading::DOWN,
            Heading::NONE,
        ]
        .into_iter()
        .map(Heading::attack_direction)
        .collect();
        assert_eq!(
            directions,
            [
                Some(Direction::Up),
                Some(Direction::Up),
                Some(Direction::Left),
                Some(Direction::Right),
                Some(Direction::Down),
                None
            ]
        );
    }
}
