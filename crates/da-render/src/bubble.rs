//! The text bubble of the original: dialog 134 of `DESKADV.EXE` (class at `seg4:0xC3D0`),
//! a window of [`WIDTH`] × 109 pixels over the play area. It shows the game picture,
//! with a white rounded body and a white tail that points at the anchor of the text
//! ([`Message::anchor`]), and the text in an edit control. All points here are pixels of
//! the play area, and "window" points are pixels of the bubble window.
//!
//! The place (`seg4:0xC83A`) uses the line count of the edit control and a line height of
//! [`LAYOUT_LINE`]: the height of the System font, which the program reads from a DC of
//! the edit control, not of the font of the edit control. The original window is in the
//! play area in all cases.

use da_engine::{Message, Point};
use da_formats::GameData;
use da_formats::bitmap::Bitmap;
use da_formats::image::IndexedImage;

use crate::bdf_font;
use crate::window::{BLACK, WHITE, static_index};

const WIDTH: i32 = 210;
/// The most lines that the bubble shows; more lines scroll.
const MOST_LINES: usize = 5;
const LAYOUT_LINE: i32 = 16;
/// The line height of the text, which is the height of the font of the dialog.
const TEXT_LINE: i32 = 13;
/// The edit control of the text, in window pixels. Its top and height depend on the line
/// count (see [`edit_top_and_height`]).
const EDIT_LEFT: i32 = 18;
const EDIT_WIDTH: i32 = 147;
/// The text starts this many pixels right of the edit control.
const EDIT_MARGIN: i32 = 1;
/// The white body (`RoundRect`, `seg4:0xD198`) in window pixels, without its bottom, which
/// is the bottom of the edit control.
const BODY_LEFT: i32 = 10;
const BODY_RIGHT: i32 = 200;
const BODY_TOP: i32 = 16;
/// The pixels that the rounded corners leave out of the first and the last rows of the
/// body.
const CORNER: [i32; 6] = [6, 4, 3, 2, 1, 1];
/// The height of the tail.
const TAIL: i32 = 16;

/// The buttons of the bubble, in window pixels. The bitmap names are those of the program;
/// the "DNA" pictures point up, and the "UPA" pictures point down. Each bitmap has the
/// endings "U" (enabled), "D" (pressed), "F" (focus) and "X" (disabled).
const BUTTON_LEFT: i32 = 179;
const SCROLL_UP: (&str, i32) = ("DNA", 34);
const SCROLL_DOWN: (&str, i32) = ("UPA", 50);
const CLOSE: &str = "CLOSE";

/// The first line that the bubble of `text` can show: the scroll stops when the last line
/// shows (`seg4:0xC7AE`).
#[must_use]
pub fn last_scroll(text: &str) -> usize {
    wrap(text).len().saturating_sub(MOST_LINES)
}

/// Draws the bubble of `message` on `play_area`, with the text from line `scroll` (at most
/// [`last_scroll`]). Pixels out of `play_area` are left out.
pub fn draw(play_area: &mut IndexedImage, game: &GameData, message: &Message, scroll: usize) {
    let lines = wrap(&message.text);
    let line_count = lines.len().max(1);
    let layout = Layout::new(message.anchor, line_count);
    let window = layout.window;
    let mut put = |x: i32, y: i32, color: u8| {
        put_pixel(play_area, window.x + x, window.y + y, color);
    };
    for y in BODY_TOP..layout.body_bottom {
        let from_edge = (y - BODY_TOP).min(layout.body_bottom - 1 - y);
        let inset = usize::try_from(from_edge)
            .ok()
            .and_then(|row| CORNER.get(row))
            .copied()
            .unwrap_or(0);
        for x in BODY_LEFT + inset..BODY_RIGHT - inset {
            put(x, y, WHITE);
        }
    }
    fill_triangle(layout.tail, |x, y| put(x, y, WHITE));
    let scroll = scroll.min(line_count.saturating_sub(MOST_LINES));
    for (name, top, enabled) in buttons(line_count, scroll) {
        let ending = if enabled { 'U' } else { 'X' };
        if let Some(bitmap) = game.bitmaps.get(&format!("{name}{ending}")) {
            draw_bitmap(play_area, bitmap, window.x + BUTTON_LEFT, window.y + top);
        }
    }
    let (edit_top, _) = edit_top_and_height(line_count);
    for (line, top) in lines
        .iter()
        .skip(scroll)
        .take(layout.shown_lines)
        .zip((edit_top..).step_by(usize::try_from(TEXT_LINE).unwrap_or(1)))
    {
        bdf_font::BUBBLE.draw(
            play_area,
            window.x + EDIT_LEFT + EDIT_MARGIN,
            window.y + top,
            line,
            BLACK,
        );
    }
}

/// The buttons that show, from the top: their bitmap name, their top in window pixels, and
/// whether they are enabled. With more lines than show, the close button is disabled until
/// the last line shows (`seg4:0xCA61`, `seg4:0xC7FA`).
fn buttons(line_count: usize, scroll: usize) -> Vec<(&'static str, i32, bool)> {
    if line_count <= MOST_LINES {
        let top = match line_count {
            0 | 1 => 20,
            2 => 26,
            3 => 40,
            4 => 64,
            _ => 66,
        };
        return vec![(CLOSE, top, true)];
    }
    let at_end = scroll + MOST_LINES >= line_count;
    vec![
        (SCROLL_UP.0, SCROLL_UP.1, scroll > 0),
        (SCROLL_DOWN.0, SCROLL_DOWN.1, !at_end),
        (CLOSE, 66, at_end),
    ]
}

/// Draws `bitmap` with its top left pixel at `x` `y`, in the static Windows colors.
fn draw_bitmap(image: &mut IndexedImage, bitmap: &Bitmap, x: i32, y: i32) {
    let width = bitmap.width;
    for (index, &color) in bitmap.pixels.iter().enumerate() {
        let (Ok(column), Ok(row)) = (i32::try_from(index % width), i32::try_from(index / width))
        else {
            continue;
        };
        put_pixel(image, x + column, y + row, static_index(color));
    }
}

/// Where the parts of a bubble go.
#[derive(Debug, PartialEq, Eq)]
struct Layout {
    /// The top left pixel of the window.
    window: Point,
    /// The window row below the body.
    body_bottom: i32,
    /// The corners of the tail, in window pixels (`Polygon`, `seg4:0xD306`).
    tail: [Point; 3],
    shown_lines: usize,
}

impl Layout {
    fn new(anchor: Point, line_count: usize) -> Self {
        let layout_lines = i32::try_from(line_count.min(MOST_LINES)).unwrap_or(0);
        let height = layout_lines * LAYOUT_LINE + 36;
        let half = WIDTH / 2;
        // `tail_field` is the word `+0x34` of the dialog, which the paint code compares.
        let (left, tail_field) = if anchor.x - half < 16 {
            (6, if anchor.x < 32 { 20 } else { anchor.x + 8 })
        } else if anchor.x + half > 284 {
            (284 - WIDTH, if anchor.x > 256 { 268 } else { anchor.x + 8 })
        } else {
            (anchor.x - half, anchor.x + 8)
        };
        let points_down = anchor.y >= height;
        let top = if points_down {
            let shift = match line_count {
                1 => -8,
                2 | 3 => 0,
                _ => 8,
            };
            anchor.y - height + shift
        } else {
            anchor.y + 30
        };
        let (edit_top, edit_height) = edit_top_and_height(line_count);
        let body_bottom = edit_top + edit_height;
        let tip = tail_field - (left + 12);
        let base = if points_down { body_bottom } else { BODY_TOP };
        let toward_tip = if points_down { 1 } else { -1 };
        let at = |x, y| Point { x, y };
        let (near, far) = match tail_field {
            ..32 => (
                at(tail_field - 10, base - 6 * toward_tip),
                at(tail_field + 6, base),
            ),
            32..144 => (at(tip, base), at(tip + 16, base)),
            144..=256 => (at(tip, base), at(tip - 16, base)),
            _ => (at(tip + 6, base - 6 * toward_tip), at(tip - 10, base)),
        };
        let point = at(near.x, base + TAIL * toward_tip);
        Self {
            window: Point {
                x: left + 4,
                y: top - 12,
            },
            body_bottom,
            tail: [near, point, far],
            shown_lines: line_count.min(MOST_LINES),
        }
    }
}

/// The top and the height of the edit control for `line_count` lines, in window pixels
/// (`seg4:0xCA44`). It shows only whole lines of [`TEXT_LINE`] pixels: 1 to 5.
fn edit_top_and_height(line_count: usize) -> (i32, i32) {
    let lines = i32::try_from(line_count.min(MOST_LINES)).unwrap_or(0);
    let text_height = lines * LAYOUT_LINE;
    match line_count {
        0 | 1 => (21, text_height + 2),
        2 => (17, text_height - 2),
        3 => (17, text_height - 4),
        _ => (17, text_height - 10),
    }
}

/// The lines of `text` in the edit control: a line ends at a line break, or before the
/// word that does not fit; a word that does not fit on a line of its own is cut. The
/// original edit control has the font of the dialog, so its lines can end at other words.
fn wrap(text: &str) -> Vec<String> {
    let room = EDIT_WIDTH - 2 * EDIT_MARGIN;
    let font = &bdf_font::BUBBLE;
    let mut lines = Vec::new();
    for paragraph in text.split('\n').map(|line| line.trim_end_matches('\r')) {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let joined = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if font.width(&joined) <= room {
                line = joined;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            for character in word.chars() {
                if !line.is_empty() && font.width(&format!("{line}{character}")) > room {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(character);
            }
        }
        lines.push(line);
    }
    lines
}

/// Calls `put` for each pixel of the triangle with the corners `corners`, edges included,
/// as `Polygon` fills it with a pen of the fill color.
fn fill_triangle(corners: [Point; 3], mut put: impl FnMut(i32, i32)) {
    let top = corners.iter().map(|corner| corner.y).min().unwrap_or(0);
    let bottom = corners.iter().map(|corner| corner.y).max().unwrap_or(0);
    for y in top..=bottom {
        let crossings = (0..3).filter_map(|index| {
            let (from, to) = (corners[index], corners[(index + 1) % 3]);
            if y < from.y.min(to.y) || y > from.y.max(to.y) {
                return None;
            }
            if from.y == to.y {
                return Some((from.x.min(to.x), from.x.max(to.x)));
            }
            let x = from.x + (y - from.y) * (to.x - from.x) / (to.y - from.y);
            Some((x, x))
        });
        let (left, right) = crossings.fold((i32::MAX, i32::MIN), |(left, right), (low, high)| {
            (left.min(low), right.max(high))
        });
        for x in left..=right {
            put(x, y);
        }
    }
}

fn put_pixel(image: &mut IndexedImage, x: i32, y: i32, color: u8) {
    let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
        return;
    };
    if x < image.width && y < image.height {
        image.pixels[y * image.width + x] = color;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(x: i32, y: i32) -> Point {
        Point { x, y }
    }

    /// As the original in QEMU: the gate character of zone 354, 7 lines.
    #[test]
    fn a_bubble_near_the_right_edge_points_down_from_above() {
        let layout = Layout::new(at(240, 208), 7);
        assert_eq!(layout.window, at(78, 88));
        assert_eq!(layout.body_bottom, 87);
        assert_eq!(layout.tail, [at(162, 87), at(162, 103), at(146, 87)]);
        assert_eq!(layout.shown_lines, 5);
    }

    /// As the original in QEMU: the mission of Marcus, more than 5 lines, 16 pixels above
    /// the desk cell (4, 2) of his office.
    #[test]
    fn a_bubble_near_the_top_points_up_from_below() {
        let layout = Layout::new(at(144, 48), 7);
        assert_eq!(layout.window, at(43, 66));
        assert_eq!(layout.tail, [at(101, 16), at(101, 0), at(85, 16)]);
    }

    /// The white pixels of the measured bubbles of the original, in play-area pixels.
    #[test]
    fn the_body_and_the_tail_have_the_pixels_of_the_original() {
        let mut image = IndexedImage {
            width: 288,
            height: 288,
            pixels: vec![BLACK; 288 * 288],
        };
        let message = Message {
            anchor: at(240, 208),
            text: String::new(),
            game_dialog: true,
        };
        draw(&mut image, &da_engine::test_game::game(), &message, 0);
        let white_span = |y: usize| {
            let row = &image.pixels[y * 288..(y + 1) * 288];
            let first = row.iter().position(|&pixel| pixel == WHITE);
            let last = row.iter().rposition(|&pixel| pixel == WHITE);
            first.zip(last)
        };
        // One line: the window is at (78, 136), and the body ends at window row 39.
        assert_eq!(white_span(151), None);
        assert_eq!(white_span(152), Some((88 + 6, 277 - 6)));
        assert_eq!(white_span(157), Some((88 + 1, 277 - 1)));
        assert_eq!(white_span(158), Some((88, 277)));
        let tail_top = 136 + 39;
        assert_eq!(white_span(tail_top), Some((224, 240)));
        assert_eq!(white_span(tail_top + 8), Some((232, 240)));
        assert_eq!(white_span(tail_top + 16), Some((240, 240)));
        assert_eq!(white_span(tail_top + 17), None);
    }

    /// As the original in QEMU: 7 lines start with up and close disabled; at the last line
    /// down is disabled and close enabled.
    #[test]
    fn the_buttons_follow_the_scroll() {
        assert_eq!(buttons(3, 0), [("CLOSE", 40, true)]);
        assert_eq!(
            buttons(7, 0),
            [("DNA", 34, false), ("UPA", 50, true), ("CLOSE", 66, false)]
        );
        assert_eq!(
            buttons(7, 1),
            [("DNA", 34, true), ("UPA", 50, true), ("CLOSE", 66, false)]
        );
        assert_eq!(
            buttons(7, 2),
            [("DNA", 34, true), ("UPA", 50, false), ("CLOSE", 66, true)]
        );
    }

    #[test]
    fn a_long_text_breaks_before_a_word_that_does_not_fit() {
        let lines = wrap("No me interesa la arqueología. Busco una PEPITA DE ORO.");
        assert!(lines.len() > 1);
        let room = EDIT_WIDTH - 2 * EDIT_MARGIN;
        for line in &lines {
            assert!(bdf_font::BUBBLE.width(line) <= room, "{line}");
        }
        assert_eq!(
            lines.join(" "),
            "No me interesa la arqueología. Busco una PEPITA DE ORO."
        );
        assert_eq!(wrap(""), [""]);
        assert_eq!(wrap("a\r\nb"), ["a", "b"]);
    }
}
