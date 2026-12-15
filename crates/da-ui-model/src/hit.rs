//! Hit regions: the areas that take pointer input, their drawing order, the focus order for
//! keyboard and gamepad, and the hover state.
//!
//! A screen gives its regions each frame in a [`HitMap`]. To block the parts under a dialog,
//! the dialog adds one region over the full screen below its own regions.

use crate::{IntRect, PointF, WidgetId};

/// The area of a region in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HitShape {
    Rect(IntRect),
    /// Round buttons, the walk pad.
    Circle {
        center: PointF,
        radius: f32,
    },
    /// A part of a ring from `start_deg` clockwise through `sweep_deg` (the quarters and
    /// diagonal bands of the walk pad). An inner radius of 0 gives a pie slice.
    Sector {
        center: PointF,
        inner_radius: f32,
        outer_radius: f32,
        start_deg: f32,
        sweep_deg: f32,
    },
}

impl HitShape {
    /// True if the point is inside the shape.
    #[must_use]
    pub fn contains(&self, point: PointF) -> bool {
        match *self {
            Self::Rect(rect) => rect.contains(point),
            Self::Circle { center, radius } => distance(center, point) <= f64::from(radius),
            Self::Sector {
                center,
                inner_radius,
                outer_radius,
                start_deg,
                sweep_deg,
            } => {
                let reach = distance(center, point);
                if reach < f64::from(inner_radius) || reach > f64::from(outer_radius) {
                    return false;
                }
                if sweep_deg >= 360.0 {
                    return true;
                }
                let dx = f64::from(point.x) - f64::from(center.x);
                let dy = f64::from(point.y) - f64::from(center.y);
                let angle = dy.atan2(dx).to_degrees();
                (angle - f64::from(start_deg)).rem_euclid(360.0) <= f64::from(sweep_deg)
            }
        }
    }

    /// A point inside the shape that stands for it in focus moves.
    #[must_use]
    pub fn center(&self) -> PointF {
        match *self {
            Self::Rect(rect) => rect.center(),
            Self::Circle { center, .. } => center,
            Self::Sector {
                center,
                inner_radius,
                outer_radius,
                start_deg,
                sweep_deg,
            } => {
                let middle = f64::from(start_deg + sweep_deg.min(360.0) / 2.0).to_radians();
                let reach = f64::from(inner_radius + outer_radius) / 2.0;
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "screen coordinates fit in f32"
                )]
                let point = PointF::new(
                    (f64::from(center.x) + reach * middle.cos()) as f32,
                    (f64::from(center.y) + reach * middle.sin()) as f32,
                );
                point
            }
        }
    }
}

fn distance(a: PointF, b: PointF) -> f64 {
    let dx = f64::from(a.x) - f64::from(b.x);
    let dy = f64::from(a.y) - f64::from(b.y);
    dx.hypot(dy)
}

/// One area that takes pointer input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitRegion {
    pub id: WidgetId,
    pub shape: HitShape,
    /// A higher `z` is on top. With the same `z`, the region added later is on top.
    pub z: i32,
    /// The place in the keyboard and gamepad focus order (lower first; equal places keep the
    /// order of addition). `None`: the region takes no focus.
    pub focus: Option<u32>,
}

/// A direction for a focus move with arrow keys, the D-pad or a stick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FocusDirection {
    Up,
    Down,
    Left,
    Right,
}

/// The hit regions of one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HitMap {
    regions: Vec<HitRegion>,
}

impl FromIterator<HitRegion> for HitMap {
    fn from_iter<I: IntoIterator<Item = HitRegion>>(regions: I) -> Self {
        Self {
            regions: regions.into_iter().collect(),
        }
    }
}

impl HitMap {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, region: HitRegion) {
        self.regions.push(region);
    }

    pub fn clear(&mut self) {
        self.regions.clear();
    }

    /// The regions in the order of addition.
    #[must_use]
    pub fn regions(&self) -> &[HitRegion] {
        &self.regions
    }

    /// The top region with this id.
    #[must_use]
    pub fn region(&self, id: WidgetId) -> Option<&HitRegion> {
        self.on_top_first().find(|region| region.id == id)
    }

    /// The id of the top region under the point.
    #[must_use]
    pub fn hit_test(&self, point: PointF) -> Option<WidgetId> {
        self.on_top_first()
            .find(|region| region.shape.contains(point))
            .map(|region| region.id)
    }

    /// The ids that take focus, in focus order, each id once.
    #[must_use]
    pub fn focus_order(&self) -> Vec<WidgetId> {
        let mut focusable: Vec<(u32, usize, WidgetId)> = self
            .regions
            .iter()
            .enumerate()
            .filter_map(|(index, region)| region.focus.map(|place| (place, index, region.id)))
            .collect();
        focusable.sort_unstable();
        let mut order: Vec<WidgetId> = Vec::with_capacity(focusable.len());
        for (_, _, id) in focusable {
            if !order.contains(&id) {
                order.push(id);
            }
        }
        order
    }

    /// The next id in focus order after `current` (Tab), or before it with `backward`
    /// (Shift+Tab). The order wraps. With no current focus, or a current id that takes no
    /// focus, it gives the first (or last) id.
    #[must_use]
    pub fn next_focus(&self, current: Option<WidgetId>, backward: bool) -> Option<WidgetId> {
        let order = self.focus_order();
        let last = order.len().checked_sub(1)?;
        let index = current.and_then(|id| order.iter().position(|other| *other == id));
        let next = match (index, backward) {
            (None, false) => 0,
            (None, true) => last,
            (Some(index), false) => (index + 1) % order.len(),
            (Some(index), true) => index.checked_sub(1).unwrap_or(last),
        };
        Some(order[next])
    }

    /// The focusable region nearest to `current` in `direction` (D-pad and arrow keys).
    /// Regions within 45° of the direction come before other regions on that side.
    /// With no current focus it gives the first id in focus order; with no region in that
    /// direction it gives `None`.
    #[must_use]
    pub fn focus_toward(
        &self,
        current: Option<WidgetId>,
        direction: FocusDirection,
    ) -> Option<WidgetId> {
        let Some(from) = current.and_then(|id| self.focusable_region(id)) else {
            return self.next_focus(None, false);
        };
        let start = from.shape.center();
        let mut best: Option<((bool, f64), WidgetId)> = None;
        for id in self.focus_order() {
            if id == from.id {
                continue;
            }
            let Some(region) = self.focusable_region(id) else {
                continue;
            };
            let end = region.shape.center();
            let dx = f64::from(end.x) - f64::from(start.x);
            let dy = f64::from(end.y) - f64::from(start.y);
            let (ahead, aside) = match direction {
                FocusDirection::Up => (-dy, dx),
                FocusDirection::Down => (dy, dx),
                FocusDirection::Left => (-dx, dy),
                FocusDirection::Right => (dx, dy),
            };
            if ahead <= 0.0 {
                continue;
            }
            let outside_cone = aside.abs() > ahead;
            let score = (outside_cone, ahead + 2.0 * aside.abs());
            if best.is_none_or(|(best_score, _)| score < best_score) {
                best = Some((score, id));
            }
        }
        best.map(|(_, id)| id)
    }

    fn focusable_region(&self, id: WidgetId) -> Option<&HitRegion> {
        self.on_top_first()
            .find(|region| region.id == id && region.focus.is_some())
    }

    fn on_top_first(&self) -> impl Iterator<Item = &HitRegion> {
        let mut order: Vec<(i32, usize)> = self
            .regions
            .iter()
            .enumerate()
            .map(|(index, region)| (region.z, index))
            .collect();
        order.sort_unstable_by(|a, b| b.cmp(a));
        order.into_iter().map(|(_, index)| &self.regions[index])
    }
}

/// A change of the region under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoverChange {
    pub left: Option<WidgetId>,
    pub entered: Option<WidgetId>,
}

/// The region under the pointer (mouse and pen; touch has no hover, answer 62).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hover {
    current: Option<WidgetId>,
}

impl Hover {
    #[must_use]
    pub const fn current(&self) -> Option<WidgetId> {
        self.current
    }

    /// Sets the pointer place (`None`: the pointer left the window) and gives the change, if
    /// any. Call it again when the regions change under a still pointer.
    pub fn update(&mut self, map: &HitMap, pointer: Option<PointF>) -> Option<HoverChange> {
        let now = pointer.and_then(|point| map.hit_test(point));
        if now == self.current {
            return None;
        }
        let change = HoverChange {
            left: self.current,
            entered: now,
        };
        self.current = now;
        Some(change)
    }
}

#[cfg(test)]
mod tests {
    use super::{FocusDirection, HitMap, HitRegion, HitShape, Hover, HoverChange};
    use crate::{IntRect, PointF, WidgetId};

    fn rect(id: u64, x: i32, y: i32, z: i32, focus: Option<u32>) -> HitRegion {
        HitRegion {
            id: WidgetId(id),
            shape: HitShape::Rect(IntRect::new(x, y, 10, 10)),
            z,
            focus,
        }
    }

    #[test]
    fn the_top_region_wins_and_later_wins_on_equal_z() {
        let mut map = HitMap::new();
        map.push(rect(1, 0, 0, 5, None));
        map.push(rect(2, 0, 0, 1, None));
        map.push(rect(3, 0, 0, 5, None));
        assert_eq!(map.hit_test(PointF::new(5.0, 5.0)), Some(WidgetId(3)));
        assert_eq!(map.hit_test(PointF::new(15.0, 5.0)), None);
    }

    #[test]
    fn circles_and_sectors_hit_by_distance_and_angle() {
        let center = PointF::new(50.0, 50.0);
        let circle = HitShape::Circle {
            center,
            radius: 10.0,
        };
        assert!(circle.contains(PointF::new(57.0, 57.0)));
        assert!(!circle.contains(PointF::new(58.0, 58.0)));
        let up = HitShape::Sector {
            center,
            inner_radius: 5.0,
            outer_radius: 40.0,
            start_deg: 225.0,
            sweep_deg: 90.0,
        };
        assert!(up.contains(PointF::new(50.0, 20.0)));
        assert!(!up.contains(PointF::new(50.0, 80.0)));
        assert!(!up.contains(PointF::new(50.0, 48.0)), "dead center");
        assert!(!up.contains(PointF::new(80.0, 45.0)), "right quarter");
        let right = HitShape::Sector {
            center,
            inner_radius: 0.0,
            outer_radius: 40.0,
            start_deg: -45.0,
            sweep_deg: 90.0,
        };
        assert!(right.contains(PointF::new(80.0, 45.0)));
        let middle = right.center();
        assert!((middle.x - 70.0).abs() < 1e-4 && (middle.y - 50.0).abs() < 1e-4);
    }

    #[test]
    fn tab_follows_the_focus_order_and_wraps() {
        let mut map = HitMap::new();
        map.push(rect(1, 0, 0, 0, Some(2)));
        map.push(rect(2, 20, 0, 0, None));
        map.push(rect(3, 40, 0, 0, Some(1)));
        map.push(rect(4, 60, 0, 0, Some(2)));
        assert_eq!(map.focus_order(), [WidgetId(3), WidgetId(1), WidgetId(4)]);
        assert_eq!(map.next_focus(None, false), Some(WidgetId(3)));
        assert_eq!(map.next_focus(None, true), Some(WidgetId(4)));
        assert_eq!(map.next_focus(Some(WidgetId(4)), false), Some(WidgetId(3)));
        assert_eq!(map.next_focus(Some(WidgetId(3)), true), Some(WidgetId(4)));
        assert_eq!(map.next_focus(Some(WidgetId(2)), false), Some(WidgetId(3)));
        assert_eq!(HitMap::new().next_focus(None, false), None);
    }

    #[test]
    fn a_direction_moves_focus_to_the_nearest_region_that_way() {
        let mut map = HitMap::new();
        map.push(rect(1, 0, 0, 0, Some(0)));
        map.push(rect(2, 100, 0, 0, Some(0)));
        map.push(rect(3, 30, 2, 0, Some(0)));
        map.push(rect(4, 0, 100, 0, Some(0)));
        map.push(rect(5, 30, 30, 0, None));
        let from = Some(WidgetId(1));
        assert_eq!(
            map.focus_toward(from, FocusDirection::Right),
            Some(WidgetId(3))
        );
        assert_eq!(
            map.focus_toward(from, FocusDirection::Down),
            Some(WidgetId(4))
        );
        assert_eq!(map.focus_toward(from, FocusDirection::Up), None);
        assert_eq!(
            map.focus_toward(None, FocusDirection::Up),
            Some(WidgetId(1))
        );
    }

    #[test]
    fn hover_reports_only_changes() {
        let mut map = HitMap::new();
        map.push(rect(1, 0, 0, 0, None));
        let mut hover = Hover::default();
        assert_eq!(
            hover.update(&map, Some(PointF::new(1.0, 1.0))),
            Some(HoverChange {
                left: None,
                entered: Some(WidgetId(1))
            })
        );
        assert_eq!(hover.update(&map, Some(PointF::new(2.0, 2.0))), None);
        assert_eq!(
            hover.update(&map, None),
            Some(HoverChange {
                left: Some(WidgetId(1)),
                entered: None
            })
        );
        assert_eq!(hover.current(), None);
    }
}
