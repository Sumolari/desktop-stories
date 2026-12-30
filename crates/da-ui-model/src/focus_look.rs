//! The focus look of tvOS on the Apple TV layout (decision 74 of the answers): the focused
//! control lifts (it grows, with a shadow under it), it follows the thumb on the touch
//! surface a little (the pull back of the focus), and a light on it shows the place of the
//! thumb. When the focus comes to a control, its lift rises in [`RISE_TIME`].
//!
//! The lift scales the geometry of the items (shapes, font sizes, strokes), not a drawn
//! picture of them: a picture that grows makes the letters soft.
//!
//! A screen puts the items of its focused control in a [`DrawItem::Lift`] ([`wrap`]). The
//! UI keeps the built screen, and in each frame [`resolve`] draws the lifted control in its
//! own part [`PART`] on top: a move of the thumb or the rise changes only that small part,
//! with no new build of the screen.

use std::time::Duration;

use crate::hud::draw::{inset, round_rect, shadow};
use crate::theme::gold;
use crate::{
    DrawItem, GradientStop, Lift, Paint, Part, PartId, PathCmd, PointF, RectF, Rgba, Shape,
};

/// The time of the rise of the lift after the focus moved.
pub const RISE_TIME: Duration = Duration::from_millis(150);
/// A focused control grows by this scale.
pub const LIFT_SCALE: f32 = 1.08;
/// A narrow focused control (a tab of the journal) grows by this scale.
pub const NARROW_LIFT_SCALE: f32 = 1.2;
/// The part of the lifted controls, over all other parts.
pub const PART: PartId = PartId(300);
/// The most that the thumb moves the focused control (CSS px).
pub const PULL_PX: f32 = 6.0;
const SHADOW_KEY: u64 = 0x1A_F0_C5;

/// The state of the focus look in one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FocusLook {
    /// The thumb from the place of the last focus step, from -1 to 1 on each axis (1 is one
    /// focus step to the right or down).
    pub pull: (f32, f32),
    /// 0 when the focus came to the control, 1 when its lift is complete.
    pub rise: f32,
}

impl FocusLook {
    /// The rise after `since` from the time that the focus came to the control.
    #[must_use]
    pub fn rise_after(since: Duration) -> f32 {
        (since.as_secs_f32() / RISE_TIME.as_secs_f32()).min(1.0)
    }
}

/// Puts the items of the focused control, `items[start..]`, in a [`DrawItem::Lift`].
/// `rect` and `radius` are the device form of the control, `px` the device px of one CSS px.
pub fn wrap(
    items: &mut Vec<DrawItem>,
    start: usize,
    rect: RectF,
    radius: f32,
    scale: f32,
    px: f32,
) {
    let control = items.split_off(start.min(items.len()));
    items.push(DrawItem::Lift(Lift {
        rect,
        radius,
        scale,
        px,
        joined: None,
        items: control,
    }));
}

/// Takes each [`DrawItem::Lift`] out of `parts`. With `look`, the lifted controls go to a
/// new part [`PART`] at the end; with none, their items stay in place as they are.
pub fn resolve(parts: &mut Vec<Part>, look: Option<FocusLook>) {
    let mut lifts = Vec::new();
    for part in parts.iter_mut() {
        if !part
            .items
            .iter()
            .any(|item| matches!(item, DrawItem::Lift(_)))
        {
            continue;
        }
        let capacity = part.items.len();
        let items = std::mem::replace(&mut part.items, Vec::with_capacity(capacity));
        for item in items {
            match (item, look) {
                (DrawItem::Lift(control), Some(_)) => lifts.push(control),
                (DrawItem::Lift(control), None) => part.items.extend(control.items),
                (item, _) => part.items.push(item),
            }
        }
    }
    if let Some(part) = look.and_then(|look| lift_part(&lifts, look)) {
        parts.push(part);
    }
}

/// The lifted controls of `parts` (each [`DrawItem::Lift`]), in order.
#[must_use]
pub fn lifts(parts: &[Part]) -> Vec<Lift> {
    parts
        .iter()
        .flat_map(|part| &part.items)
        .filter_map(|item| match item {
            DrawItem::Lift(control) => Some(control.clone()),
            _ => None,
        })
        .collect()
}

/// The part [`PART`] of the lifted `controls` with `look`, as [`resolve`] makes it; none
/// with no control.
#[must_use]
pub fn lift_part(controls: &[Lift], look: FocusLook) -> Option<Part> {
    let mut items = Vec::new();
    let mut bounds: Option<RectF> = None;
    for control in controls {
        let (lifted, area) = lift(control.clone(), look);
        items.extend(lifted);
        bounds = Some(bounds.map_or(area, |bounds| union(bounds, area)));
    }
    Some(Part {
        id: PART,
        bounds: bounds?.round_out(),
        items,
    })
}

fn union(a: RectF, b: RectF) -> RectF {
    let (left, top) = (a.x.min(b.x), a.y.min(b.y));
    let right = (a.x + a.width).max(b.x + b.width);
    let bottom = (a.y + a.height).max(b.y + b.height);
    RectF::new(left, top, right - left, bottom - top)
}

/// The lifted control: a shadow, then its items larger and moved with the thumb, with the
/// light of the thumb on its background. Also the area that it covers, shadow included.
fn lift(control: Lift, look: FocusLook) -> (Vec<DrawItem>, RectF) {
    let Lift {
        rect,
        radius,
        scale: full,
        px,
        joined,
        items: control,
    } = control;
    let mut items = Vec::with_capacity(control.len() + 4);
    let ease = 1.0 - (1.0 - look.rise).powi(3);
    let (pull_x, pull_y) = (look.pull.0.clamp(-1.0, 1.0), look.pull.1.clamp(-1.0, 1.0));
    let middle = rect.center();
    let center = joined.map_or(middle, |edge| PointF::new(edge, middle.y));
    let pull_right = if joined.is_some() { 0.0 } else { pull_x };
    let offset = PointF::new(pull_right * PULL_PX * px, pull_y * PULL_PX * px);
    // Few font sizes during the rise: steps of 1 %.
    let scale = ((1.0 + (full - 1.0) * ease) * 100.0).round() / 100.0;
    // The shadow has the form of the complete lift in all the rise, and only fades in: a
    // shadow of a new form or blur needs a new blurred mask, which took most of a frame of
    // the Apple TV HD.
    let complete = RectF::new(
        center.x + (rect.x - center.x) * full + offset.x,
        center.y + (rect.y - center.y) * full + offset.y,
        rect.width * full,
        rect.height * full,
    );
    // The shadow offset, and three standard deviations of its blur (half the blur radius).
    let area = inset(complete, -(12.0 + 1.5 * 30.0 + 2.0) * px);
    let area = joined.map_or(area, |edge| RectF {
        width: edge - area.x,
        ..area
    });
    if joined.is_some() {
        items.push(DrawItem::PushClip(Shape::Rect(area)));
    }
    items.push(shadow(
        SHADOW_KEY,
        round_rect(complete, radius * full),
        12.0 * px * ease,
        30.0 * px,
        Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: alpha_u8(0.45 * ease),
        },
    ));
    let grow = Grow {
        center,
        scale,
        complete: full,
        offset,
        lines: joined.map_or(scale, |_| 1.0),
    };
    // The light of a joined control stops at its joined side.
    let light_x = joined.map_or(pull_x, |_| pull_x.min(0.4));
    let light = PointF::new(
        middle.x + light_x * rect.width * 0.4,
        rect.y + rect.height * (0.2 + 0.4 * pull_y.max(-0.5)),
    );
    // The light goes on the background of the control (its first fill), under its label.
    let background = control
        .iter()
        .position(|item| matches!(item, DrawItem::Fill { .. } | DrawItem::FillRect { .. }))
        .unwrap_or(0);
    // All of the background: an open journal tab reaches past `rect` onto its page.
    let (lit, lit_rect) = match control.get(background) {
        Some(DrawItem::Fill { shape, .. }) => match shape_rect(shape) {
            Some(area) => (shape.clone(), area),
            None if matches!(shape, Shape::Polygon(_)) => (shape.clone(), rect),
            None => (round_rect(rect, radius), rect),
        },
        _ => (round_rect(rect, radius), rect),
    };
    let reach = joined.map_or(lit_rect.width.max(lit_rect.height) * 0.9, |edge| {
        edge - light.x
    });
    let light = thumb_light(lit, light, reach, ease);
    let mut control = control.into_iter();
    items.extend(
        control
            .by_ref()
            .take(background + 1)
            .map(|item| grow.item(item)),
    );
    items.push(grow.item(light));
    items.extend(control.map(|item| grow.item(item)));
    if joined.is_some() {
        items.push(DrawItem::PopClip);
    }
    (items, area)
}

/// The light of the thumb on `shape`, from `center` to `radius`; `ease` is its strength.
fn thumb_light(shape: Shape, center: PointF, radius: f32, ease: f32) -> DrawItem {
    let white = |offset: f32, alpha: f32| GradientStop {
        offset,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: alpha_u8(alpha * ease),
        },
    };
    DrawItem::Fill {
        shape,
        paint: Paint::Radial {
            center,
            radius,
            stops: vec![white(0.0, 0.2), white(1.0, 0.0)],
        },
    }
}

/// The rect of a shape that has one.
const fn shape_rect(shape: &Shape) -> Option<RectF> {
    match shape {
        Shape::Rect(rect) | Shape::RoundRect { rect, .. } | Shape::Ellipse(rect) => Some(*rect),
        _ => None,
    }
}

/// The focus mark of a control whose items are `items[start..]`: the lift with the focus look
/// of tvOS, else a gold ring around `rect`.
pub fn mark(
    items: &mut Vec<DrawItem>,
    start: usize,
    rect: RectF,
    radius: f32,
    look: Option<FocusLook>,
    px: f32,
) {
    mark_in(gold::LIGHT, items, start, (rect, radius), look, px);
}

/// [`mark`] with a ring of the color `ring`.
pub fn mark_in(
    ring: Rgba,
    items: &mut Vec<DrawItem>,
    start: usize,
    (rect, radius): (RectF, f32),
    look: Option<FocusLook>,
    px: f32,
) {
    match look {
        Some(_) => wrap(items, start, rect, radius, LIFT_SCALE, px),
        None => items.push(DrawItem::Stroke {
            shape: round_rect(inset(rect, -3.0 * px), radius + 3.0 * px),
            stroke: crate::Stroke::new(2.0 * px, Paint::Solid(ring)),
        }),
    }
}

/// The hover look of a control under the mouse, when it has no focus mark: a light wash
/// and a thin gold border on `rect`. Screens and dialogs only; the HUD has its own looks.
#[must_use]
pub fn hover(rect: RectF, radius: f32, px: f32) -> [DrawItem; 2] {
    [
        DrawItem::Fill {
            shape: round_rect(rect, radius),
            paint: Paint::Solid(crate::theme::rgba(255, 236, 190, 0.10)),
        },
        DrawItem::Stroke {
            shape: round_rect(inset(rect, px / 2.0), radius - px / 2.0),
            stroke: crate::Stroke::new(px, Paint::Solid(HOVER_LINE)),
        },
    ]
}

/// The border of [`hover`].
pub const HOVER_LINE: crate::Rgba = crate::Rgba {
    a: 170,
    ..gold::LIGHT
};

/// The room around a control of the device size `rect` that its lift can cover, shadow
/// included, for the clips around lists.
#[must_use]
pub fn room(rect: RectF, px: f32) -> f32 {
    rect.width.max(rect.height) * (LIFT_SCALE - 1.0) / 2.0 + (PULL_PX + 30.0) * px
}

/// A scale by `scale` around `center`, then a move by `offset`. Shadows take the scale of
/// the complete lift, `complete`, in all the rise (see [`lift`]).
#[derive(Clone, Copy)]
struct Grow {
    center: PointF,
    scale: f32,
    complete: f32,
    offset: PointF,
    /// The scale of the line patterns. The lines of a joined control keep their size, to go on
    /// into the window.
    lines: f32,
}

impl Grow {
    /// The grow of the shadows and its scale.
    fn of_shadows(self) -> (Self, f32) {
        (
            Self {
                scale: self.complete,
                ..self
            },
            self.complete,
        )
    }

    fn point(&self, point: PointF) -> PointF {
        PointF::new(
            self.center.x + self.offset.x + (point.x - self.center.x) * self.scale,
            self.center.y + self.offset.y + (point.y - self.center.y) * self.scale,
        )
    }

    fn rect(&self, rect: RectF) -> RectF {
        let corner = self.point(PointF::new(rect.x, rect.y));
        RectF::new(
            corner.x,
            corner.y,
            rect.width * self.scale,
            rect.height * self.scale,
        )
    }

    fn shape(&self, shape: Shape) -> Shape {
        let s = self.scale;
        match shape {
            Shape::Rect(rect) => Shape::Rect(self.rect(rect)),
            Shape::RoundRect { rect, radii } => Shape::RoundRect {
                rect: self.rect(rect),
                radii: crate::Radii {
                    top_left: radii.top_left * s,
                    top_right: radii.top_right * s,
                    bottom_right: radii.bottom_right * s,
                    bottom_left: radii.bottom_left * s,
                },
            },
            Shape::Ellipse(rect) => Shape::Ellipse(self.rect(rect)),
            Shape::RingArc {
                center,
                inner_radius,
                outer_radius,
                start_deg,
                sweep_deg,
            } => Shape::RingArc {
                center: self.point(center),
                inner_radius: inner_radius * s,
                outer_radius: outer_radius * s,
                start_deg,
                sweep_deg,
            },
            Shape::Polygon(points) => {
                Shape::Polygon(points.into_iter().map(|p| self.point(p)).collect())
            }
            Shape::Path(commands) => Shape::Path(
                commands
                    .into_iter()
                    .map(|command| match command {
                        PathCmd::MoveTo(p) => PathCmd::MoveTo(self.point(p)),
                        PathCmd::LineTo(p) => PathCmd::LineTo(self.point(p)),
                        PathCmd::QuadTo { control, to } => PathCmd::QuadTo {
                            control: self.point(control),
                            to: self.point(to),
                        },
                        PathCmd::CubicTo {
                            control1,
                            control2,
                            to,
                        } => PathCmd::CubicTo {
                            control1: self.point(control1),
                            control2: self.point(control2),
                            to: self.point(to),
                        },
                        PathCmd::Close => PathCmd::Close,
                    })
                    .collect(),
            ),
        }
    }

    fn paint(&self, paint: Paint) -> Paint {
        match paint {
            Paint::Linear { start, end, stops } => Paint::Linear {
                start: self.point(start),
                end: self.point(end),
                stops,
            },
            Paint::Radial {
                center,
                radius,
                stops,
            } => Paint::Radial {
                center: self.point(center),
                radius: radius * self.scale,
                stops,
            },
            Paint::Lines(lines) => Paint::Lines(crate::LinePattern {
                period_px: lines.period_px * self.lines,
                line_px: lines.line_px * self.lines,
                ..lines
            }),
            solid_or_noise => solid_or_noise,
        }
    }

    fn image(&self, image: crate::Image) -> crate::Image {
        crate::Image {
            dest: self.rect(image.dest.into()).round_out(),
            ..image
        }
    }

    fn item(&self, item: DrawItem) -> DrawItem {
        let s = self.scale;
        match item {
            DrawItem::FillRect { rect, color } => DrawItem::Fill {
                shape: Shape::Rect(self.rect(rect.into())),
                paint: Paint::Solid(color),
            },
            DrawItem::Fill { shape, paint } => DrawItem::Fill {
                shape: self.shape(shape),
                paint: self.paint(paint),
            },
            DrawItem::Stroke { shape, stroke } => DrawItem::Stroke {
                shape: self.shape(shape),
                stroke: crate::Stroke {
                    width: stroke.width * s,
                    paint: self.paint(stroke.paint),
                    dash: stroke.dash.map(|dash| crate::Dash {
                        on: dash.on * s,
                        off: dash.off * s,
                        offset: dash.offset * s,
                    }),
                    ..stroke
                },
            },
            DrawItem::Image(image) => DrawItem::Image(self.image(image)),
            DrawItem::Text(line) => DrawItem::Text(crate::TextLine {
                origin: self.point(line.origin),
                spans: line
                    .spans
                    .into_iter()
                    .map(|span| crate::TextSpan {
                        style: crate::TextStyle {
                            size_px: span.style.size_px * s,
                            ..span.style
                        },
                        ..span
                    })
                    .collect(),
                max_width: line.max_width.map(|width| width * s),
            }),
            DrawItem::Shadow(shadow) => {
                let (grow, s) = self.of_shadows();
                DrawItem::Shadow(crate::Shadow {
                    shape: grow.shape(shadow.shape),
                    offset: PointF::new(shadow.offset.x * s, shadow.offset.y * s),
                    blur_px: shadow.blur_px * s,
                    spread_px: shadow.spread_px * s,
                    ..shadow
                })
            }
            DrawItem::ImageShadow(shadow) => {
                let (grow, s) = self.of_shadows();
                DrawItem::ImageShadow(crate::ImageShadow {
                    image: grow.image(shadow.image),
                    offset: PointF::new(shadow.offset.x * s, shadow.offset.y * s),
                    blur_px: shadow.blur_px * s,
                    ..shadow
                })
            }
            DrawItem::PushClip(shape) => DrawItem::PushClip(self.shape(shape)),
            DrawItem::Backdrop(backdrop) => DrawItem::Backdrop(crate::Backdrop {
                rect: self.rect(backdrop.rect.into()).round_out(),
                ..backdrop
            }),
            // A layer that turns its items (the label of a tab) turns them around its point
            // in the lifted control.
            DrawItem::PushLayer(layer) => DrawItem::PushLayer(crate::Layer {
                transform: layer.transform.map(|transform| {
                    crate::LayerTransform {
                        center: self.point(transform.center),
                        offset: PointF::new(transform.offset.x * s, transform.offset.y * s),
                        ..transform
                    }
                    .on_pixels()
                }),
                fade: layer.fade.map(|fade| crate::Fade {
                    top: self.point(PointF::new(0.0, fade.top)).y,
                    bottom: self.point(PointF::new(0.0, fade.bottom)).y,
                    top_band: fade.top_band * s,
                    bottom_band: fade.bottom_band * s,
                }),
                ..layer
            }),
            pops_and_layers => pops_and_layers,
        }
    }
}

/// An opacity from 0 to 1 as 0 to 255.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 first"
)]
fn alpha_u8(alpha: f32) -> u8 {
    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The open tab of the data holocron grows away from the window that it is joined to: its
    /// joined side stays in place for each position of the thumb.
    #[test]
    fn a_joined_control_keeps_its_joined_side() {
        let rect = RectF::new(50.0, 40.0, 100.0, 40.0);
        let control = Lift {
            rect,
            radius: 0.0,
            scale: 1.12,
            px: 2.0,
            joined: Some(150.0),
            items: vec![DrawItem::Fill {
                shape: Shape::Rect(rect),
                paint: Paint::Solid(Rgba::rgb(1, 2, 3)),
            }],
        };
        for pull in [(-1.0, 0.0), (0.0, 0.0), (1.0, 0.0)] {
            let (items, area) = lift(control.clone(), FocusLook { pull, rise: 1.0 });
            assert!((area.x + area.width - 150.0).abs() < 0.01);
            assert!(matches!(items.first(), Some(DrawItem::PushClip(_))));
            assert!(matches!(items.last(), Some(DrawItem::PopClip)));
            let grown = items.iter().find_map(|item| match item {
                DrawItem::Fill {
                    shape: Shape::Rect(rect),
                    ..
                } => Some(*rect),
                _ => None,
            });
            let grown = grown.expect("the background");
            assert!((grown.x + grown.width - 150.0).abs() < 0.01, "{grown:?}");
            assert!(grown.x < rect.x - 10.0, "{grown:?}");
        }
    }

    #[test]
    fn the_lift_takes_the_control_to_its_own_part_larger_and_pulled() {
        let before = DrawItem::PopClip;
        let rect = RectF::new(10.0, 10.0, 100.0, 40.0);
        let background = DrawItem::Fill {
            shape: Shape::Rect(rect),
            paint: Paint::Solid(Rgba::rgb(1, 2, 3)),
        };
        let label = DrawItem::Text(crate::TextLine {
            origin: PointF::new(60.0, 30.0),
            spans: vec![crate::TextSpan {
                text: "Diario".to_owned(),
                style: crate::TextStyle {
                    family: crate::FontFamily::JosefinSans,
                    weight: 700,
                    size_px: 20.0,
                    letter_spacing_em: 0.0,
                },
                color: Rgba::rgb(9, 9, 9),
                band: None,
            }],
            max_width: None,
        });
        let mut items = vec![before.clone(), background.clone(), label.clone()];
        wrap(&mut items, 1, rect, 8.0, LIFT_SCALE, 2.0);
        let screen = Part {
            id: PartId(1),
            bounds: crate::IntRect::new(0, 0, 200, 100),
            items,
        };
        let mut parts = vec![screen.clone()];
        resolve(&mut parts, None);
        assert_eq!(
            parts[0].items,
            [before.clone(), background, label],
            "with no look, the control stays in place as it is"
        );
        let mut parts = vec![screen];
        let look = FocusLook {
            pull: (0.5, 0.0),
            rise: 1.0,
        };
        resolve(&mut parts, Some(look));
        assert_eq!(
            parts[0].items,
            [before],
            "the control leaves the screen part"
        );
        assert_eq!(parts[1].id, PART);
        let items = &parts[1].items;
        assert!(matches!(items[0], DrawItem::Shadow(_)));
        let pull = 0.5 * PULL_PX * 2.0;
        let DrawItem::Fill {
            shape: Shape::Rect(grown),
            ..
        } = &items[1]
        else {
            panic!("the background: {:?}", items[1]);
        };
        assert!((grown.width - 100.0 * LIFT_SCALE).abs() < 1e-3);
        assert!(
            (grown.center().x - (60.0 + pull)).abs() < 1e-3,
            "the thumb pulls"
        );
        assert!(
            matches!(
                items[2],
                DrawItem::Fill {
                    paint: Paint::Radial { .. },
                    ..
                }
            ),
            "the light is under the label"
        );
        let DrawItem::Text(text) = &items[3] else {
            panic!("the label: {:?}", items[3]);
        };
        assert!(
            (text.spans[0].style.size_px - 20.0 * LIFT_SCALE).abs() < 1e-3,
            "the letters are drawn larger, not stretched"
        );
        assert!((text.origin.x - (60.0 + pull)).abs() < 1e-3);
        assert_eq!(items.len(), 4);
    }

    /// The user (2026-12-22): the light must cover the whole tab. An open journal tab
    /// reaches past the lift rect onto its page.
    #[test]
    fn the_light_covers_all_of_the_background() {
        let rect = RectF::new(10.0, 10.0, 40.0, 100.0);
        let tab = Shape::RoundRect {
            rect: RectF::new(10.0, 10.0, 70.0, 100.0),
            radii: crate::Radii {
                top_left: 8.0,
                top_right: 0.0,
                bottom_right: 0.0,
                bottom_left: 8.0,
            },
        };
        let mut items = vec![DrawItem::Fill {
            shape: tab,
            paint: Paint::Solid(Rgba::rgb(1, 2, 3)),
        }];
        wrap(&mut items, 0, rect, 8.0, LIFT_SCALE, 1.0);
        let mut parts = vec![Part {
            id: PartId(1),
            bounds: crate::IntRect::new(0, 0, 200, 200),
            items,
        }];
        resolve(
            &mut parts,
            Some(FocusLook {
                pull: (0.0, 0.0),
                rise: 1.0,
            }),
        );
        let fills: Vec<&Shape> = parts[1]
            .items
            .iter()
            .filter_map(|item| match item {
                DrawItem::Fill { shape, .. } => Some(shape),
                _ => None,
            })
            .collect();
        assert_eq!(fills.len(), 2, "the background and the light");
        assert_eq!(fills[0], fills[1]);
    }

    #[test]
    fn a_turned_label_turns_around_its_point_in_the_lifted_control() {
        let grow = Grow {
            center: PointF::new(50.0, 50.0),
            scale: 2.0,
            complete: 2.0,
            offset: PointF::new(3.0, 0.0),
            lines: 1.0,
        };
        let turned = DrawItem::PushLayer(crate::Layer {
            opacity: 255,
            filter: None,
            cache: None,
            transform: Some(crate::LayerTransform {
                center: PointF::new(60.0, 40.0),
                degrees: -90.0,
                ..crate::LayerTransform::NONE
            }),
            fade: None,
        });
        let DrawItem::PushLayer(layer) = grow.item(turned) else {
            panic!("a layer stays a layer");
        };
        let transform = layer.transform.expect("the turn stays");
        assert_eq!(transform.center, PointF::new(73.0, 30.0));
        assert!((transform.degrees + 90.0).abs() < 1e-6);
    }

    /// All the rise uses the same shadow masks, of the lift and of the control: each new mask
    /// is a blur on the CPU.
    #[test]
    fn the_shadow_keeps_its_mask_in_all_the_rise() {
        let rect = RectF::new(10.0, 10.0, 100.0, 40.0);
        let keys: std::collections::HashSet<_> = [0.0, 0.3, 0.7, 1.0]
            .into_iter()
            .flat_map(|rise| [(rise, (0.0, 0.0)), (rise, (0.5, -0.5))])
            .map(|(rise, pull)| {
                let mut items = vec![
                    shadow(1, round_rect(rect, 8.0), 2.0, 6.0, Rgba::rgb(0, 0, 0)),
                    DrawItem::FillRect {
                        rect: rect.round_out(),
                        color: Rgba::rgb(1, 2, 3),
                    },
                ];
                wrap(&mut items, 0, rect, 8.0, LIFT_SCALE, 2.0);
                let (lifted, _) = match items.remove(0) {
                    DrawItem::Lift(control) => lift(control, FocusLook { pull, rise }),
                    other => panic!("not a lift: {other:?}"),
                };
                lifted
                    .iter()
                    .filter_map(|item| match item {
                        DrawItem::Shadow(shadow) => Some(shadow.mask_key()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(keys.len(), 1, "{keys:?}");
        assert_eq!(keys.iter().next().map(Vec::len), Some(2));
    }

    #[test]
    fn the_lift_rises_after_the_focus_moved() {
        assert!(FocusLook::rise_after(Duration::ZERO).abs() < 1e-6);
        assert!((FocusLook::rise_after(RISE_TIME) - 1.0).abs() < 1e-6);
        assert!((FocusLook::rise_after(RISE_TIME * 3) - 1.0).abs() < 1e-6);
    }
}
