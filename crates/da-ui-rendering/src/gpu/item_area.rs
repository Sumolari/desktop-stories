//! The pixels that draw items can change: the target of a layer needs only the area of its
//! items. A turned label of a journal tab (one line of text) took a target of the screen
//! size, with four samples for each pixel, on the Apple TV HD.
#![expect(clippy::cast_precision_loss, reason = "UI sizes are far below 2^24")]

use da_ui_model::{Damage, DrawItem, IntRect, PathCmd, PointF, Shape};

use crate::text::Text;

/// The pixels that an item can change past its bounds: the edges of the antialiasing.
const MARGIN: u32 = 2;

/// The most items that [`changed_run`] passes in the two lists together.
const LONGEST_RUN: usize = 48;

/// The index in `items` of the pop of the layer that `items` starts with.
pub fn layer_end(items: &[DrawItem]) -> usize {
    1 + crate::cpu::matching_pop(&items[1..])
}

/// The pixels that the items of the layer that `items` starts with can change, in the space
/// of the layer (before its transform). `None` when an item has no known bounds.
pub fn layer_items_area(items: &[DrawItem], text: Option<&Text>) -> Option<IntRect> {
    items_area(&items[1..layer_end(items)], text)
}

/// The layer that `items` starts with, for a picture that draws in `bands` (see
/// `GpuRenderer::warm`), with the items of each band: the clips and the layers stay, a
/// drawing item that cannot change pixels in the band goes, and so does a layer with no
/// drawing item left. All items of a layer with a transform stay (their bounds are in the
/// space of that layer). One walk measures each item once (the area of a text line is its
/// layout).
pub fn band_items(
    items: &[DrawItem],
    bands: &[IntRect],
    text: Option<&Text>,
) -> Vec<Vec<DrawItem>> {
    let end = layer_end(items);
    items_in_bands(&items[1..end], bands, text)
        .into_iter()
        .map(|inside| {
            let mut out = Vec::with_capacity(inside.len() + 2);
            out.push(items[0].clone());
            out.extend(inside);
            out.push(items[end].clone());
            out
        })
        .collect()
}

fn items_in_bands(
    items: &[DrawItem],
    bands: &[IntRect],
    text: Option<&Text>,
) -> Vec<Vec<DrawItem>> {
    let mut outs = vec![Vec::new(); bands.len()];
    let mut index = 0;
    while let Some(item) = items.get(index) {
        if let DrawItem::PushLayer(layer) = item {
            let end = index + layer_end(&items[index..]);
            let insides = if layer.transform.is_some() {
                vec![items[index + 1..end].to_vec(); bands.len()]
            } else {
                items_in_bands(&items[index + 1..end], bands, text)
            };
            for (out, inside) in outs.iter_mut().zip(insides) {
                if inside.iter().any(draws) {
                    out.push(item.clone());
                    out.extend(inside);
                    out.push(items[end].clone());
                }
            }
            index = end + 1;
            continue;
        }
        let area = draws(item).then(|| items_area(std::slice::from_ref(item), text));
        for (out, band) in outs.iter_mut().zip(bands) {
            let in_band =
                area.is_none_or(|area| area.is_none_or(|area| area.intersection(band).is_some()));
            if in_band {
                out.push(item.clone());
            }
        }
        index += 1;
    }
    outs
}

const fn draws(item: &DrawItem) -> bool {
    matches!(
        item,
        DrawItem::FillRect { .. }
            | DrawItem::Image(_)
            | DrawItem::Fill { .. }
            | DrawItem::Stroke { .. }
            | DrawItem::Text(_)
            | DrawItem::Shadow(_)
            | DrawItem::ImageShadow(_)
    )
}

/// The pixels that `items` can change. `None` when an item has no known bounds.
pub fn items_area(items: &[DrawItem], text: Option<&Text>) -> Option<IntRect> {
    let mut area = IntRect::new(0, 0, 0, 0);
    let mut index = 0;
    while let Some(item) = items.get(index) {
        let item_area = match item {
            DrawItem::PushLayer(layer) => {
                let end = index + layer_end(&items[index..]);
                let inside = items_area(&items[index + 1..end], text)?;
                index = end;
                match layer.transform {
                    Some(transform) => turned(inside, |point| transform.apply(point)),
                    None => inside,
                }
            }
            DrawItem::FillRect { rect, .. } => *rect,
            DrawItem::Image(image) => image_area(image.dest, image.rotation_deg),
            DrawItem::Fill { shape, .. } => outset(shape_bounds(shape)?, MARGIN),
            DrawItem::Stroke { shape, stroke } => {
                outset(shape_bounds(shape)?, whole(stroke.width * 2.0) + MARGIN)
            }
            DrawItem::Text(line) => {
                text.map_or(IntRect::new(0, 0, 0, 0), |text| line_area(text, line))
            }
            DrawItem::Shadow(shadow) => {
                let shape = shape_bounds(&shadow.shape)?;
                if shadow.inset {
                    shape
                } else {
                    let reach = whole(shadow.blur_px * 3.0 + shadow.spread_px.max(0.0)) + MARGIN;
                    outset(moved(shape, shadow.offset), reach)
                }
            }
            DrawItem::ImageShadow(shadow) => {
                let picture = image_area(shadow.image.dest, shadow.image.rotation_deg);
                outset(
                    moved(picture, shadow.offset),
                    whole(shadow.blur_px * 3.0) + MARGIN,
                )
            }
            DrawItem::Backdrop(_) => return None,
            DrawItem::PushClip(_) | DrawItem::PopClip | DrawItem::PopLayer | DrawItem::Lift(_) => {
                IntRect::new(0, 0, 0, 0)
            }
        };
        area = area.union(&item_area);
        index += 1;
    }
    Some(area)
}

/// The pixels where `old` and `new`, the items of one part, can differ: those of each run of
/// items that is not in both. The two controls of a focus move are far apart in a dialog, and
/// one can be in the clip of a list. `None` when an equal item can draw other pixels too (a
/// run opens or closes a clip or a layer for it), when an open layer moves or filters a run,
/// or when an item has no known bounds. A dialog opens as one kept picture and has plain
/// items after the first move of its focus: the same pixels.
pub fn changed_areas(old: &[DrawItem], new: &[DrawItem], text: Option<&Text>) -> Option<Damage> {
    let (mut old, mut new) = (in_kept_layer(old), in_kept_layer(new));
    let mut areas = Damage::default();
    let mut open = Vec::new();
    loop {
        let same = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        for item in &new[..same] {
            match item {
                DrawItem::PushLayer(layer) => {
                    open.push(layer.transform.is_none() && layer.filter.is_none());
                }
                DrawItem::PopLayer => {
                    open.pop();
                }
                _ => {}
            }
        }
        (old, new) = (&old[same..], &new[same..]);
        if old.is_empty() && new.is_empty() {
            return Some(areas);
        }
        let (gone, come) = changed_run(old, new);
        for run in [&old[..gone], &new[..come]] {
            if open.contains(&false) || !balanced(run) {
                return None;
            }
            let mut rest = run;
            while let Some(item) = rest.first() {
                let whole = match item {
                    DrawItem::PushLayer(_) => layer_end(rest) + 1,
                    _ => 1,
                };
                areas.add(items_area(&rest[..whole], text)?);
                rest = &rest[whole..];
            }
        }
        (old, new) = (&old[gone..], &new[come..]);
    }
}

/// The counts of the items of `old` and of `new`, which start with different items, before
/// the next item that is in both; up to their equal last items when none is near.
fn changed_run(old: &[DrawItem], new: &[DrawItem]) -> (usize, usize) {
    let near = (1..=LONGEST_RUN)
        .flat_map(|both| (0..=both).map(move |come| (both - come, come)))
        .find(|&(gone, come)| {
            old.get(gone)
                .is_some_and(|item| new.get(come) == Some(item))
                && balanced(&old[..gone])
                && balanced(&new[..come])
        });
    near.unwrap_or_else(|| {
        let last = old.iter().rev().zip(new.iter().rev());
        let last = last.take_while(|(a, b)| a == b).count();
        (old.len() - last, new.len() - last)
    })
}

/// The items in the kept layer that is all of `items`, when the layer does not change their
/// pixels; else `items`.
fn in_kept_layer(items: &[DrawItem]) -> &[DrawItem] {
    match items {
        [DrawItem::PushLayer(layer), inside @ .., DrawItem::PopLayer]
            if layer.cache.is_some()
                && layer.opacity == u8::MAX
                && layer.filter.is_none()
                && layer.transform.is_none()
                && layer.fade.is_none()
                && layer_end(items) == items.len() - 1 =>
        {
            inside
        }
        _ => items,
    }
}

/// Whether `items` close all the clips and layers that they open, and no others.
fn balanced(items: &[DrawItem]) -> bool {
    let mut depth = 0_usize;
    items.iter().all(|item| {
        match item {
            DrawItem::PushClip(_) | DrawItem::PushLayer(_) => depth += 1,
            DrawItem::PopClip | DrawItem::PopLayer => match depth.checked_sub(1) {
                Some(less) => depth = less,
                None => return false,
            },
            _ => {}
        }
        true
    }) && depth == 0
}

/// The pixels of the glyphs and the bands of `line`.
fn line_area(text: &Text, line: &da_ui_model::TextLine) -> IntRect {
    let layout = text.layout_line(line);
    let bands = layout.bands.iter().map(|band| band.rect.round_out());
    let glyphs = layout.glyphs.iter().filter_map(|glyph| {
        let image = text.glyph_image(glyph.key)?;
        Some(IntRect::new(
            glyph.x.saturating_add(image.left),
            glyph.y.saturating_sub(image.top),
            image.width,
            image.height,
        ))
    });
    let area = bands
        .chain(glyphs)
        .fold(IntRect::new(0, 0, 0, 0), |area, rect| area.union(&rect));
    outset(area, MARGIN)
}

/// The pixels of a picture in `dest`, turned by `degrees` around its center.
fn image_area(dest: IntRect, degrees: f32) -> IntRect {
    if degrees == 0.0 {
        return dest;
    }
    let center = PointF::new(
        dest.x as f32 + dest.width as f32 / 2.0,
        dest.y as f32 + dest.height as f32 / 2.0,
    );
    let (sin, cos) = degrees.to_radians().sin_cos();
    turned(outset(dest, MARGIN), |point| {
        let (dx, dy) = (point.x - center.x, point.y - center.y);
        PointF::new(
            center.x + dx * cos - dy * sin,
            center.y + dx * sin + dy * cos,
        )
    })
}

/// The bounds of the corners of `rect` after `turn`.
fn turned(rect: IntRect, turn: impl Fn(PointF) -> PointF) -> IntRect {
    if rect.width == 0 || rect.height == 0 {
        return rect;
    }
    let (left, top) = (rect.x as f32, rect.y as f32);
    let (right, bottom) = (left + rect.width as f32, top + rect.height as f32);
    let corners = [(left, top), (right, top), (right, bottom), (left, bottom)]
        .map(|(x, y)| turn(PointF::new(x, y)));
    let edge = |pick: fn(&PointF) -> f32, max: bool| {
        corners
            .iter()
            .map(pick)
            .reduce(if max { f32::max } else { f32::min })
            .unwrap_or(0.0)
    };
    let (x0, y0) = (edge(|p| p.x, false), edge(|p| p.y, false));
    let (x1, y1) = (edge(|p| p.x, true), edge(|p| p.y, true));
    outset(
        da_ui_model::RectF {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
        .round_out(),
        MARGIN,
    )
}

fn moved(rect: IntRect, offset: PointF) -> IntRect {
    da_ui_model::RectF {
        x: rect.x as f32 + offset.x,
        y: rect.y as f32 + offset.y,
        width: rect.width as f32,
        height: rect.height as f32,
    }
    .round_out()
}

fn outset(rect: IntRect, by: u32) -> IntRect {
    if rect.width == 0 || rect.height == 0 {
        return rect;
    }
    let by_signed = i32::try_from(by).unwrap_or(i32::MAX);
    IntRect::new(
        rect.x.saturating_sub(by_signed),
        rect.y.saturating_sub(by_signed),
        rect.width.saturating_add(by * 2),
        rect.height.saturating_add(by * 2),
    )
}

/// `pixels` rounded up to whole pixels (0 for a negative value).
fn whole(pixels: f32) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small positive length; `as` saturates"
    )]
    let pixels = pixels.max(0.0).ceil() as u32;
    pixels
}

/// The whole-pixel bounds of a shape (`None` for a path with no points). Exact for rects; for
/// other shapes the bounds only.
pub fn shape_bounds(shape: &Shape) -> Option<IntRect> {
    match shape {
        Shape::Rect(rect) | Shape::RoundRect { rect, .. } | Shape::Ellipse(rect) => {
            Some(rect.round_out())
        }
        Shape::RingArc {
            center,
            outer_radius,
            ..
        } => Some(
            da_ui_model::RectF {
                x: center.x - outer_radius,
                y: center.y - outer_radius,
                width: outer_radius * 2.0,
                height: outer_radius * 2.0,
            }
            .round_out(),
        ),
        Shape::Polygon(points) => points_bounds(points.iter().copied()),
        // A curve stays in the hull of its control points.
        Shape::Path(commands) => points_bounds(commands.iter().flat_map(|command| {
            let [a, b, c] = match *command {
                PathCmd::MoveTo(to) | PathCmd::LineTo(to) => [Some(to), None, None],
                PathCmd::QuadTo { control, to } => [Some(control), Some(to), None],
                PathCmd::CubicTo {
                    control1,
                    control2,
                    to,
                } => [Some(control1), Some(control2), Some(to)],
                PathCmd::Close => [None; 3],
            };
            [a, b, c].into_iter().flatten()
        })),
    }
}

fn points_bounds(points: impl Iterator<Item = PointF>) -> Option<IntRect> {
    let (low, high) = points
        .map(|point| (point, point))
        .reduce(|(low, high), (point, _)| {
            (
                PointF::new(low.x.min(point.x), low.y.min(point.y)),
                PointF::new(high.x.max(point.x), high.y.max(point.y)),
            )
        })?;
    let (width, height) = (high.x - low.x, high.y - low.y);
    Some(da_ui_model::RectF::new(low.x, low.y, width, height).round_out())
}

#[cfg(test)]
mod tests {
    use da_ui_model::{Layer, LayerTransform, Rgba};

    use super::*;

    /// Each band has its own drawing items, all clips, and a turned layer whole; a layer
    /// with no drawing item in a band goes.
    #[test]
    fn each_band_has_the_items_that_change_its_pixels() {
        let layer = |transform| {
            DrawItem::PushLayer(Layer {
                opacity: 255,
                filter: None,
                cache: None,
                transform,
                fade: None,
            })
        };
        let rect = |y| DrawItem::FillRect {
            rect: IntRect::new(0, y, 100, 10),
            color: Rgba::rgb(1, 2, 3),
        };
        let turn = Some(LayerTransform {
            degrees: 90.0,
            ..LayerTransform::NONE
        });
        let items = vec![
            layer(None),
            DrawItem::PopClip,
            rect(10),
            layer(None),
            rect(110),
            DrawItem::PopLayer,
            layer(turn),
            rect(10),
            DrawItem::PopLayer,
            DrawItem::PopLayer,
        ];
        let bands = [IntRect::new(0, 0, 100, 50), IntRect::new(0, 100, 100, 50)];
        let [top, bottom] =
            <[Vec<DrawItem>; 2]>::try_from(band_items(&items, &bands, None)).expect("two bands");
        let turned = [layer(turn), rect(10), DrawItem::PopLayer];
        let mut want_top = vec![layer(None), DrawItem::PopClip, rect(10)];
        want_top.extend(turned.clone());
        want_top.push(DrawItem::PopLayer);
        let mut want_bottom = vec![layer(None), DrawItem::PopClip, layer(None), rect(110)];
        want_bottom.push(DrawItem::PopLayer);
        want_bottom.extend(turned);
        want_bottom.push(DrawItem::PopLayer);
        assert_eq!(top, want_top);
        assert_eq!(bottom, want_bottom);
    }

    #[test]
    fn a_turned_layer_covers_its_turned_items() {
        let label = DrawItem::FillRect {
            rect: IntRect::new(100, 40, 60, 10),
            color: Rgba::rgb(1, 2, 3),
        };
        let turn = LayerTransform {
            center: PointF::new(130.0, 45.0),
            degrees: -90.0,
            ..LayerTransform::NONE
        };
        let items = [
            DrawItem::PushLayer(Layer {
                opacity: 255,
                filter: None,
                cache: None,
                transform: None,
                fade: None,
            }),
            DrawItem::PushLayer(Layer {
                opacity: 255,
                filter: None,
                cache: None,
                transform: Some(turn),
                fade: None,
            }),
            label,
            DrawItem::PopLayer,
            DrawItem::PopLayer,
        ];
        let margin = MARGIN.cast_signed();
        assert_eq!(
            layer_items_area(&items, None),
            Some(IntRect::new(
                125 - margin,
                15 - margin,
                10 + MARGIN * 2,
                60 + MARGIN * 2
            ))
        );
    }

    #[test]
    fn a_path_covers_its_control_points() {
        let open = DrawItem::PushLayer(Layer {
            opacity: 255,
            filter: None,
            cache: None,
            transform: None,
            fade: None,
        });
        let path = DrawItem::Fill {
            shape: Shape::Path(vec![
                PathCmd::MoveTo(PointF::new(10.5, 20.0)),
                PathCmd::QuadTo {
                    control: PointF::new(30.0, 60.0),
                    to: PointF::new(50.0, 20.0),
                },
                PathCmd::Close,
            ]),
            paint: da_ui_model::Paint::Solid(Rgba::rgb(1, 2, 3)),
        };
        assert_eq!(
            layer_items_area(&[open, path, DrawItem::PopLayer], None),
            Some(IntRect::new(8, 18, 44, 44))
        );
    }

    #[test]
    fn a_changed_clip_or_moved_layer_has_no_changed_area() {
        let area = |rows: &[(i32, u32)]| {
            let mut areas = Damage::default();
            for &(y, height) in rows {
                areas.add(IntRect::new(0, y, 10, height));
            }
            areas
        };
        let rect = |y| DrawItem::FillRect {
            rect: IntRect::new(0, y, 10, 10),
            color: Rgba::rgb(1, 2, 3),
        };
        let clip =
            |y: f32| DrawItem::PushClip(Shape::Rect(da_ui_model::RectF::new(0.0, y, 10.0, 10.0)));
        let turned = DrawItem::PushLayer(Layer {
            opacity: 255,
            filter: None,
            cache: None,
            transform: Some(LayerTransform::NONE),
            fade: None,
        });
        let plain = [rect(0), rect(20), rect(40), rect(60)];
        let moved = [rect(0), rect(24), rect(40), rect(60)];
        assert_eq!(changed_areas(&plain, &moved, None), Some(area(&[(20, 14)])));
        let mut kept = moved.to_vec();
        kept.insert(
            0,
            DrawItem::PushLayer(Layer {
                opacity: 255,
                filter: None,
                cache: Some(da_ui_model::CacheKey(1)),
                transform: None,
                fade: None,
            }),
        );
        kept.push(DrawItem::PopLayer);
        assert_eq!(
            changed_areas(&kept, &plain, None),
            Some(area(&[(20, 14)])),
            "a kept picture has the pixels of its items"
        );
        let clipped = |y| [rect(0), clip(y), rect(20), DrawItem::PopClip];
        assert_eq!(changed_areas(&clipped(0.0), &clipped(5.0), None), None);
        let list = [clip(0.0), rect(0), rect(20), DrawItem::PopClip];
        let from = [&list[..], &[rect(60)]].concat();
        let to = [&list[..2], &list[3..], &[rect(40), rect(60)]].concat();
        assert_eq!(
            changed_areas(&from, &to, None),
            Some(area(&[(20, 10), (40, 10)])),
            "an item in a clip goes, and one comes after the clip"
        );
        let layer = |y| [turned.clone(), rect(y), DrawItem::PopLayer];
        assert_eq!(changed_areas(&layer(0), &layer(5), None), None);
    }
}
