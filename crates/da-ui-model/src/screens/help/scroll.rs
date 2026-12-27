//! A vertical scroll box (plan section 5): the offset, the sizes of the view and the content,
//! the steps of keys, wheel and gamepad, and the scroll bar. Help and About use it.
//!
//! A press on a scroll bar ([`BarPlace`]) grabs the thumb: on the thumb it keeps the place
//! of the pointer on it, on the track the thumb jumps to have its middle under the pointer.
//! A drag then moves the thumb.

use crate::dialogs::PageScroll;
use crate::input::WheelUnit;
use crate::theme::rgba;
use crate::{DrawItem, Fade, Layer, Paint, PointF, Radii, RectF, Rgba, Shape};

/// One line step in CSS px (`SCROLL_STEP` of `pages.js`).
pub const LINE_STEP: f32 = 48.0;
/// One page step as a part of the view height (`clientHeight * 0.9` of `pages.js`).
pub const PAGE_PART: f32 = 0.9;
/// The height of the fade at an edge with more content past it, in CSS px.
const EDGE_FADE: f32 = 24.0;
/// The room at each side of a thin scroll bar that a press still takes, in CSS px.
pub const BAR_GRIP: f32 = 6.0;

/// Where a vertical scroll bar is, in device px: its track and its thumb.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BarPlace {
    pub track: RectF,
    pub thumb: RectF,
}

impl BarPlace {
    /// A press at `point`, with `grip` device px of room at each side of the track: the
    /// grab (the distance from the top of the thumb to the pointer), or `None` off the bar.
    #[must_use]
    pub fn press(&self, point: PointF, grip: f32) -> Option<f32> {
        let track = self.track;
        let inside = point.x >= track.x - grip
            && point.x < track.x + track.width + grip
            && point.y >= track.y
            && point.y < track.y + track.height;
        if !inside {
            return None;
        }
        let on_thumb = point.y >= self.thumb.y && point.y < self.thumb.y + self.thumb.height;
        Some(if on_thumb {
            point.y - self.thumb.y
        } else {
            self.thumb.height / 2.0
        })
    }

    /// The scroll, from 0 (top) to 1 (bottom), with the pointer at `y` and the grab `grab`.
    #[must_use]
    pub fn part(&self, y: f32, grab: f32) -> f32 {
        let room = self.track.height - self.thumb.height;
        if room <= 0.0 {
            return 0.0;
        }
        ((y - grab - self.track.y) / room).clamp(0.0, 1.0)
    }
}

/// The offset and the sizes of a scroll box, in device px.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollBox {
    offset: f32,
    view: f32,
    content: f32,
    /// The scroll bar of the last build, if it shows.
    place: Option<BarPlace>,
}

impl ScrollBox {
    #[must_use]
    pub const fn offset(&self) -> f32 {
        self.offset
    }

    /// The largest offset.
    #[must_use]
    pub fn max(&self) -> f32 {
        (self.content - self.view).max(0.0)
    }

    #[must_use]
    pub const fn view(&self) -> f32 {
        self.view
    }

    /// Sets the heights of the view and of the content; the offset stays inside the limits.
    pub fn set_sizes(&mut self, view: f32, content: f32) {
        self.place = None;
        self.view = view.max(0.0);
        self.content = content.max(0.0);
        self.offset = self.offset.clamp(0.0, self.max());
    }

    /// Starts a layer that fades out at the top of `view` (device px) when content scrolled
    /// out there, and at its bottom when more content is below; `k` is device px for each
    /// CSS px. Gives whether it started one: give that to [`ScrollBox::end_fade`] after the
    /// content.
    pub fn begin_fade(&self, items: &mut Vec<DrawItem>, view: RectF, k: f32) -> bool {
        let band = (EDGE_FADE * k).min(view.height / 4.0);
        let top_band = if self.offset > 0.0 { band } else { 0.0 };
        let bottom_band = if self.offset < self.max() { band } else { 0.0 };
        let fades = top_band > 0.0 || bottom_band > 0.0;
        if fades {
            items.push(DrawItem::PushLayer(Layer {
                opacity: u8::MAX,
                filter: None,
                cache: None,
                transform: None,
                fade: Some(Fade {
                    top: view.y,
                    bottom: view.y + view.height,
                    top_band,
                    bottom_band,
                }),
            }));
        }
        fades
    }

    /// Ends the layer of [`ScrollBox::begin_fade`].
    pub fn end_fade(items: &mut Vec<DrawItem>, began: bool) {
        if began {
            items.push(DrawItem::PopLayer);
        }
    }

    /// Goes to `offset`, inside the limits. True if the offset changed.
    pub fn scroll_to(&mut self, offset: f32) -> bool {
        let old = self.offset;
        self.offset = offset.clamp(0.0, self.max());
        (self.offset - old).abs() > f32::EPSILON
    }

    pub fn scroll_by(&mut self, delta: f32) -> bool {
        self.scroll_to(self.offset + delta)
    }

    /// A key or gamepad step; `k` is device px for each CSS px.
    pub fn step(&mut self, scroll: PageScroll, k: f32) -> bool {
        let page = self.view * PAGE_PART;
        self.scroll_by(match scroll {
            PageScroll::LineUp => -LINE_STEP * k,
            PageScroll::LineDown => LINE_STEP * k,
            PageScroll::PageUp => -page,
            PageScroll::PageDown => page,
        })
    }

    /// A wheel turn of `dy` (down is positive).
    pub fn wheel(&mut self, dy: f32, unit: WheelUnit, k: f32) -> bool {
        self.scroll_by(match unit {
            WheelUnit::Pixels => dy,
            WheelUnit::Lines => dy * LINE_STEP * k,
        })
    }

    /// Scrolls the least so that the content range `top..bottom` shows (its top when it is
    /// taller than the view). True if the offset changed.
    pub fn show(&mut self, top: f32, bottom: f32) -> bool {
        if top < self.offset || bottom - top > self.view {
            self.scroll_to(top)
        } else if bottom > self.offset + self.view {
            self.scroll_to(bottom - self.view)
        } else {
            false
        }
    }

    /// A press at `point` on the scroll bar, with `grip` device px of room at its sides:
    /// the thumb goes under the pointer, and the grab comes back for [`ScrollBox::bar_drag`].
    pub fn bar_press(&mut self, point: PointF, grip: f32) -> Option<f32> {
        let place = self.place?;
        let grab = place.press(point, grip)?;
        self.scroll_to(self.max() * place.part(point.y, grab));
        Some(grab)
    }

    /// A drag of the thumb that [`ScrollBox::bar_press`] grabbed: the pointer is at `y`.
    /// True if the offset changed.
    pub fn bar_drag(&mut self, y: f32, grab: f32) -> bool {
        self.place
            .is_some_and(|place| self.scroll_to(self.max() * place.part(y, grab)))
    }

    /// The items of the scroll bar in `track` (nothing when the content fits): a thin track
    /// and its thumb (`.scroll-track` and `.scroll-thumb`).
    pub fn bar(&mut self, items: &mut Vec<DrawItem>, track: RectF, colors: (Rgba, Rgba)) {
        let max = self.max();
        if max <= 0.0 || self.content <= 0.0 {
            self.place = None;
            return;
        }
        let radius = track.width / 2.0;
        let length = (track.height * self.view / self.content).max(track.width * 4.0);
        let at = (track.height - length) * self.offset / max;
        self.place = Some(BarPlace {
            track,
            thumb: RectF::new(track.x, track.y + at, track.width, length),
        });
        for (rect, color) in [
            (track, colors.0),
            (
                RectF::new(track.x, track.y + at, track.width, length),
                colors.1,
            ),
        ] {
            items.push(DrawItem::Fill {
                shape: Shape::RoundRect {
                    rect,
                    radii: Radii::all(radius),
                },
                paint: Paint::Solid(color),
            });
        }
    }
}

/// The track and thumb colors on parchment (`.help-paper > .scroll-track`).
#[must_use]
pub fn paper_bar_colors() -> (Rgba, Rgba) {
    (rgba(74, 53, 32, 0.18), rgba(74, 53, 32, 0.6))
}

/// The track and thumb colors on dark panels.
#[must_use]
pub fn dark_bar_colors() -> (Rgba, Rgba) {
    (rgba(255, 255, 255, 0.06), rgba(217, 164, 65, 0.45))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box with a view of 100 px over 400 px of content and its bar in a 4 × 200 px track
    /// at (10, 0): the thumb is 50 px long.
    fn scrolled() -> ScrollBox {
        let mut scroll = ScrollBox::default();
        scroll.set_sizes(100.0, 400.0);
        scroll.bar(
            &mut Vec::new(),
            RectF::new(10.0, 0.0, 4.0, 200.0),
            dark_bar_colors(),
        );
        scroll
    }

    /// A press on the thumb keeps the place of the pointer on it, so the content does not
    /// jump; a drag then moves the content with the thumb.
    #[test]
    fn a_press_on_the_thumb_grabs_it_where_it_is() {
        let mut scroll = scrolled();
        assert_eq!(scroll.bar_press(PointF::new(12.0, 20.0), 6.0), Some(20.0));
        assert!(scroll.offset().abs() < 1e-3, "no jump");
        assert!(scroll.bar_drag(95.0, 20.0));
        // The thumb top at 75 of 150 px of room: half of the 300 px of scroll.
        assert!((scroll.offset() - 150.0).abs() < 1e-3);
        assert!(scroll.bar_drag(500.0, 20.0));
        assert!(
            (scroll.offset() - scroll.max()).abs() < 1e-3,
            "stops at the end"
        );
    }

    /// A press on the track puts the middle of the thumb under the pointer; a press beside
    /// the thin track still takes it, a press farther away does not.
    #[test]
    fn a_press_on_the_track_moves_the_thumb_there() {
        let mut scroll = scrolled();
        assert_eq!(scroll.bar_press(PointF::new(7.0, 100.0), 6.0), Some(25.0));
        assert!((scroll.offset() - 150.0).abs() < 1e-3);
        assert_eq!(scroll.bar_press(PointF::new(30.0, 100.0), 6.0), None);
        scroll.set_sizes(100.0, 400.0);
        assert_eq!(
            scroll.bar_press(PointF::new(12.0, 100.0), 6.0),
            None,
            "no bar built"
        );
    }

    /// The text fades at the top only after a scroll, and at the bottom only while more
    /// text is below.
    #[test]
    fn the_fade_shows_where_more_text_is() {
        let bands = |scroll: &ScrollBox| {
            let mut items = Vec::new();
            scroll.begin_fade(&mut items, RectF::new(0.0, 100.0, 300.0, 400.0), 1.0);
            match items.first() {
                Some(DrawItem::PushLayer(Layer {
                    fade: Some(fade), ..
                })) => (fade.top_band, fade.bottom_band),
                _ => (0.0, 0.0),
            }
        };
        let mut scroll = ScrollBox::default();
        scroll.set_sizes(400.0, 1000.0);
        assert_eq!(bands(&scroll), (0.0, EDGE_FADE));
        scroll.scroll_to(300.0);
        assert_eq!(bands(&scroll), (EDGE_FADE, EDGE_FADE));
        scroll.scroll_to(600.0);
        assert_eq!(bands(&scroll), (EDGE_FADE, 0.0));
        scroll.set_sizes(400.0, 300.0);
        assert_eq!(bands(&scroll), (0.0, 0.0), "all the text shows: no layer");
    }

    #[test]
    fn the_offset_stays_inside_the_limits() {
        let mut scroll = ScrollBox::default();
        scroll.set_sizes(100.0, 300.0);
        assert!(!scroll.scroll_by(-10.0));
        assert!(scroll.scroll_by(500.0));
        assert!((scroll.offset() - 200.0).abs() < f32::EPSILON);
        scroll.set_sizes(100.0, 150.0);
        assert!((scroll.offset() - 50.0).abs() < f32::EPSILON);
        assert!(scroll.step(PageScroll::PageUp, 1.0));
        assert!(scroll.offset().abs() < f32::EPSILON);
    }

    #[test]
    fn show_scrolls_the_least() {
        let mut scroll = ScrollBox::default();
        scroll.set_sizes(100.0, 1000.0);
        assert!(scroll.show(150.0, 170.0));
        assert!((scroll.offset() - 70.0).abs() < f32::EPSILON);
        assert!(!scroll.show(100.0, 120.0));
        assert!(scroll.show(10.0, 30.0));
        assert!((scroll.offset() - 10.0).abs() < f32::EPSILON);
    }

    #[test]
    fn wheel_lines_are_line_steps() {
        let mut scroll = ScrollBox::default();
        scroll.set_sizes(100.0, 1000.0);
        scroll.wheel(1.0, WheelUnit::Lines, 2.0);
        assert!((scroll.offset() - LINE_STEP * 2.0).abs() < f32::EPSILON);
    }
}
