//! The world map, the mini maps and the small signs of the data holocron, in light (the map
//! tiles 1 of the design "Jedi holocron", the user, 2026-12-29). [`super::chart`] draws the
//! paper maps, and gives the marks to this module when the skin is *Yoda Stories*.

use da_frontend::Terrain;

use crate::hologram::{DARK, RADIUS, lines};
use crate::hud::draw::{Ctx, Text, boxed, inset, outset, round_rect, shadow};
use crate::map::{CellView, EdgeMark, Ground, KeySample, Side, Symbol};
use crate::theme::{FontRole, faded, rgba};
use crate::{DrawItem, LineJoin, LinePattern, Paint, PathCmd, PointF, RectF, Rgba, Shape, Stroke};

use super::chart::{Chart, SymbolShape, pin_shape, symbol_shape};

const SIGN: Rgba = Rgba::rgb(0xEA, 0xF7, 0xFF);
const ACCENT: Rgba = Rgba::rgb(0x9B, 0xE0, 0xFF);
/// The pin of the hero and the sign of a place that needs an item.
const YELLOW: Rgba = Rgba::rgb(0xFF, 0xD1, 0x66);
const ON_YELLOW: Rgba = Rgba::rgb(0x2B, 0x1D, 0x00);
const DONE: Rgba = Rgba::rgb(0x8F, 0xF0, 0xC8);
/// The lines of a place that the hero did not visit.
const UNKNOWN: Rgba = Rgba::rgb(0xA9, 0xD8, 0xF5);

const fn terrain_color(terrain: Terrain) -> Rgba {
    match terrain {
        Terrain::Sand | Terrain::Scrub => Rgba::rgb(0xFF, 0xB7, 0x65),
        Terrain::Forest => Rgba::rgb(0x6F, 0xE3, 0x8C),
        Terrain::Water => Rgba::rgb(0x5F, 0xC8, 0xE8),
        Terrain::Snow => Rgba::rgb(0xDD, 0xF3, 0xFF),
    }
}

fn ground_color(view: CellView) -> Rgba {
    match view.ground {
        Some(Ground::Terrain(terrain)) => terrain_color(terrain),
        Some(Ground::Neutral) | None => terrain_color(Terrain::Sand),
    }
}

fn solid(shape: Shape, color: Rgba) -> DrawItem {
    DrawItem::Fill {
        shape,
        paint: Paint::Solid(color),
    }
}

/// The dark box of a mini map at `rect`, with `px` device px for each unit of the boards.
pub fn field(items: &mut Vec<DrawItem>, rect: RectF, px: f32) {
    items.extend(boxed(
        rect,
        RADIUS * px,
        Paint::Solid(rgba(4, 26, 64, 0.62)),
        Some((px, ACCENT)),
    ));
}

/// The round picture of a person on the corner of the mini map at `rect`; `picture` draws the
/// face in the given rect.
pub fn badge(
    items: &mut Vec<DrawItem>,
    rect: RectF,
    px: f32,
    picture: impl FnOnce(&mut Vec<DrawItem>, RectF),
) {
    let side = 38.0 * px;
    let out = 12.0 * px;
    let disc = RectF::new(
        rect.x + rect.width + out - side,
        rect.y + rect.height + out - side,
        side,
        side,
    );
    items.push(solid(Shape::Ellipse(disc), Rgba::rgb(0x0B, 0x3A, 0x75)));
    items.push(DrawItem::Stroke {
        shape: Shape::Ellipse(inset(disc, px / 2.0)),
        stroke: Stroke::new(px, Paint::Solid(ACCENT)),
    });
    picture(items, inset(disc, 4.0 * px));
}

/// The white frame round the place `rect`.
pub fn selection(items: &mut Vec<DrawItem>, rect: RectF, width: f32) {
    items.push(DrawItem::Stroke {
        shape: Shape::Rect(inset(rect, -width * 0.8)),
        stroke: Stroke::new(width, Paint::Solid(Rgba::rgb(0xFF, 0xFF, 0xFF))),
    });
}

/// "Done" from `left`, with its middle at `mid`, in green light.
pub fn done_label(items: &mut Vec<DrawItem>, ctx: &Ctx<'_>, left: f32, mid: f32, unit: f32) {
    let ctx = &Ctx {
        s: ctx.s * unit,
        ..*ctx
    };
    let words = da_i18n::text("journal-done-stamp");
    let label = Text::new(ctx, words, FontRole::UiBold, 13.0, DONE);
    let pad = ctx.px(9.0);
    let height = ctx.px(21.0);
    let rect = RectF::new(
        left,
        mid - height / 2.0,
        ctx.text_width(&label) + 2.0 * pad,
        height,
    );
    let shape = round_rect(rect, ctx.px(RADIUS));
    items.push(shadow(
        0x4A52_0000_0050,
        shape,
        0.0,
        ctx.px(8.0),
        faded(DONE, 0.45),
    ));
    items.extend(boxed(
        rect,
        ctx.px(RADIUS),
        Paint::Solid(rgba(8, 58, 92, 0.9)),
        Some((ctx.px(1.0), DONE)),
    ));
    items.push(ctx.caps_text(left + pad, mid, label));
}

/// The grid of the large map: each cell is drawn as light of the color of its terrain.
pub fn cells(items: &mut Vec<DrawItem>, chart: &Chart<'_>, k: f32) {
    let shown = || {
        chart
            .views
            .iter()
            .enumerate()
            .take(chart.map.cells.len())
            .filter(|(_, view)| view.zone)
    };
    if chart.marks {
        for terrain in Terrain::YODA {
            let color = terrain_color(terrain);
            let own: Vec<RectF> = shown()
                .filter(|(_, view)| view.visited && ground_color(**view) == color)
                .map(|(index, _)| chart.cell_rect(index))
                .collect();
            glow(items, &own, color, k);
        }
    }
    for (index, view) in shown() {
        let rect = chart.cell_rect(index);
        if chart.marks {
            cell(items, rect, *view, k);
        } else if view.visited {
            items.push(solid(Shape::Rect(rect), faded(ground_color(*view), 0.62)));
        } else {
            unknown(items, rect, 3.0 * k, k);
        }
    }
}

/// The glow round `cells`, not on them: they are not opaque.
fn glow(items: &mut Vec<DrawItem>, cells: &[RectF], color: Rgba, k: f32) {
    let blur = 9.0 * k;
    let Some(all) = cells.iter().copied().reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        let right = (a.x + a.width).max(b.x + b.width);
        let bottom = (a.y + a.height).max(b.y + b.height);
        RectF::new(x, y, right - x, bottom - y)
    }) else {
        return;
    };
    let ring = |rect: RectF, inside: bool| {
        let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
        let mut corners = [
            PointF::new(rect.x, rect.y),
            PointF::new(right, rect.y),
            PointF::new(right, bottom),
            PointF::new(rect.x, bottom),
        ];
        if inside {
            corners.reverse();
        }
        let [first, rest @ ..] = corners;
        std::iter::once(PathCmd::MoveTo(first))
            .chain(rest.map(PathCmd::LineTo))
            .chain(std::iter::once(PathCmd::Close))
    };
    let shape: Vec<PathCmd> = cells.iter().flat_map(|&cell| ring(cell, true)).collect();
    let mut room: Vec<PathCmd> = ring(RectF::from(outset(all, 2.0 * blur)), false).collect();
    room.extend(shape.iter().copied());
    items.push(DrawItem::PushClip(Shape::Path(room)));
    items.push(shadow(
        0x4A52_0000_0051,
        Shape::Path(shape),
        0.0,
        blur,
        faded(color, 0.45),
    ));
    items.push(DrawItem::PopClip);
}

fn cell(items: &mut Vec<DrawItem>, rect: RectF, view: CellView, k: f32) {
    if !view.visited {
        unknown(items, rect, 6.0 * k, k);
        return;
    }
    let color = ground_color(view);
    items.push(solid(Shape::Rect(rect), faded(color, 0.5)));
    items.push(DrawItem::Fill {
        shape: Shape::Rect(rect),
        paint: lines(rgba(210, 240, 255, 0.16), None, k),
    });
    items.push(DrawItem::Stroke {
        shape: Shape::Rect(inset(rect, k / 2.0)),
        stroke: Stroke::new(k, Paint::Solid(faded(color, 0.9))),
    });
}

/// The lines of a place that the hero did not visit, one each `period` device px.
fn unknown(items: &mut Vec<DrawItem>, rect: RectF, period: f32, k: f32) {
    items.push(DrawItem::Fill {
        shape: Shape::Rect(rect),
        paint: Paint::Lines(LinePattern {
            angle_deg: 135.0,
            period_px: period,
            line_px: k,
            color: faded(UNKNOWN, 0.6),
            background: None,
        }),
    });
}

/// The marks of one cell: the ways, the symbol and "!".
pub fn marks(items: &mut Vec<DrawItem>, rect: RectF, view: CellView, ctx: &Ctx<'_>) {
    if let Some(edge) = view.edge {
        ways(items, rect, edge);
    }
    let side = rect.width;
    if let Some(symbol) = view.symbol {
        let disc = side * 0.46;
        let at = side * 0.07;
        sign(
            items,
            RectF::new(rect.x + at, rect.y + at, disc, disc),
            symbol,
            view.filled,
        );
    }
    if view.seal {
        let disc = side * 0.44;
        let at = side * 0.96 - disc;
        need(items, RectF::new(rect.x + at, rect.y + at, disc, disc), ctx);
    }
}

/// The white line at the side of a cell where a way is blocked; an opened way has a gap in it.
fn ways(items: &mut Vec<DrawItem>, rect: RectF, edge: EdgeMark) {
    let side = rect.width;
    let depth = side * 0.2;
    let parts: &[(f32, f32)] = if edge.open {
        &[(0.0, 0.36), (0.64, 0.36)]
    } else {
        &[(0.0, 1.0)]
    };
    for &(from, length) in parts {
        let (from, length) = (from * side, length * side);
        let band = match edge.side {
            Side::Top => RectF::new(rect.x + from, rect.y, length, depth),
            Side::Bottom => RectF::new(rect.x + from, rect.y + side - depth, length, depth),
            Side::Left => RectF::new(rect.x, rect.y + from, depth, length),
            Side::Right => RectF::new(rect.x + side - depth, rect.y + from, depth, length),
        };
        items.push(solid(Shape::Rect(band), Rgba::rgb(0xFF, 0xFF, 0xFF)));
    }
}

/// The dark `symbol` on a light disc in `rect`.
fn sign(items: &mut Vec<DrawItem>, rect: RectF, symbol: Symbol, filled: bool) {
    items.push(solid(Shape::Ellipse(rect), SIGN));
    let size = rect.width * 0.82;
    let scale = size / 24.0;
    let left = rect.x + (rect.width - size) / 2.0;
    let top = rect.y + (rect.height - size) / 2.0;
    let at = |x: f32, y: f32| PointF::new(left + x * scale, top + y * scale);
    let closed = |points: &[(f32, f32)]| {
        let mut path: Vec<PathCmd> = Vec::new();
        for &(x, y) in points {
            path.push(if path.is_empty() {
                PathCmd::MoveTo(at(x, y))
            } else {
                PathCmd::LineTo(at(x, y))
            });
        }
        path.push(PathCmd::Close);
        path
    };
    let shape = match symbol {
        Symbol::Passage => SymbolShape {
            fill: closed(&[(7.5, 4.5), (16.5, 4.5), (16.5, 19.5), (7.5, 19.5)]),
            line: None,
            width: 2.4,
        },
        Symbol::Teleporter => SymbolShape {
            fill: closed(&[(12.0, 3.5), (20.5, 12.0), (12.0, 20.5), (3.5, 12.0)]),
            line: Some(closed(&[
                (12.0, 11.0),
                (13.0, 12.0),
                (12.0, 13.0),
                (11.0, 12.0),
            ])),
            width: 2.2,
        },
        Symbol::Town | Symbol::Puzzle | Symbol::Goal => symbol_shape(symbol, &at),
    };
    let stroke = Stroke {
        join: LineJoin::Round,
        ..Stroke::new(shape.width * scale, Paint::Solid(DARK))
    };
    if filled {
        items.push(solid(Shape::Path(shape.fill.clone()), DARK));
    }
    for path in std::iter::once(shape.fill).chain(shape.line) {
        items.push(DrawItem::Stroke {
            shape: Shape::Path(path),
            stroke: stroke.clone(),
        });
    }
}

/// "!" on a yellow disc: the place needs an item.
fn need(items: &mut Vec<DrawItem>, rect: RectF, ctx: &Ctx<'_>) {
    items.push(solid(Shape::Ellipse(rect), YELLOW));
    let center = rect.center();
    let mut words = Text::new(ctx, "!", FontRole::UiBold, 1.0, ON_YELLOW);
    words.style.letter_spacing_em = 0.0;
    words.style.size_px = rect.width * 0.8;
    let width = ctx.text_width(&words);
    items.push(ctx.caps_text(center.x - width / 2.0, center.y, words));
}

/// The pin of the hero in the bottom right of the cell `rect`, or in the top right over the
/// sign of a place that needs an item.
pub fn hero_pin(items: &mut Vec<DrawItem>, rect: RectF, seal: bool) {
    let side = rect.width;
    let height = side * 0.46;
    let top = if seal {
        side * 0.04
    } else {
        side * 0.95 - height
    };
    let left = side * 0.95 - height * 26.0 / 34.0;
    pin(items, PointF::new(rect.x + left, rect.y + top), height);
}

fn pin(items: &mut Vec<DrawItem>, top_left: PointF, height: f32) {
    let scale = height / 34.0;
    let at = |x: f32, y: f32| PointF::new(top_left.x + x * scale, top_left.y + y * scale);
    let shape = pin_shape(&at);
    items.push(solid(shape.clone(), YELLOW));
    items.push(DrawItem::Stroke {
        shape,
        stroke: Stroke::new(2.8 * scale, Paint::Solid(ON_YELLOW)),
    });
    let (dot, r) = (at(13.0, 12.0), 4.2 * scale);
    items.push(solid(
        Shape::Ellipse(RectF::new(dot.x - r, dot.y - r, 2.0 * r, 2.0 * r)),
        ON_YELLOW,
    ));
}

/// The sample of the map key and of the head of the details in `rect`: a sign alone, or a
/// cell with its ways.
pub fn sample(items: &mut Vec<DrawItem>, sample: KeySample, rect: RectF, ctx: &Ctx<'_>) {
    match sample {
        KeySample::HeroPin => {
            let height = rect.height * 0.96;
            let left = (rect.width - 26.0 * height / 34.0) / 2.0;
            pin(items, PointF::new(rect.x + left, rect.y), height);
        }
        KeySample::Cell(view) => {
            if view.seal {
                need(items, rect, ctx);
            } else if let Some(symbol) = view.symbol {
                sign(items, rect, symbol, view.filled);
            } else {
                cell(items, rect, view, ctx.s);
                if !view.visited {
                    items.push(DrawItem::Stroke {
                        shape: Shape::Rect(inset(rect, ctx.s / 2.0)),
                        stroke: Stroke::new(ctx.s, Paint::Solid(ACCENT)),
                    });
                }
                if let Some(edge) = view.edge {
                    ways(items, rect, edge);
                }
            }
        }
    }
}
