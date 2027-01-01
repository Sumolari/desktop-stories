//! The drawing of the world map chart, style B "Terrain chart" (answer 12): each visited zone
//! is one flat terrain color (answer 41), each zone that the hero did not visit is gray
//! hatching (answer 14), with the marks of the journal catalog "Map cells and markers", the
//! hero pin and the ring of the selected cell. Port of `web/ui/screens/map/draw.js` (commit
//! `43f7f98`). The Map section of the journal and the People mini maps use it.
//!
//! The sizes in the comments are CSS px; `k` is the device px for each CSS px.

use std::f32::consts::{FRAC_PI_2, PI, SQRT_2, TAU};

use da_frontend::{MapOverview, Terrain};
use libm::{atan2f, cosf, hypotf, sinf, tanf};

use crate::hud::draw::{Ctx, Text};
use crate::map::{CellView, EdgeMark, Ground, KeySample, SIDE, Side};
use crate::skin::Skin;
use crate::theme::{FontRole, gold, ink, rgba, text};
use crate::{
    CacheKey, DrawItem, LineJoin, LinePattern, Paint, PathCmd, PointF, RectF, Rgba, Shadow, Shape,
    Stroke,
};

use super::holo_chart;

/// The paper disc under the ink symbols.
const DISC: Rgba = Rgba::rgb(0xF3, 0xE6, 0xC4);
/// The ground of a zone that the hero did not visit.
const UNVISITED_PAPER: Rgba = Rgba::rgb(0xE6, 0xD3, 0xA8);
/// The ground of the map key tiles (`terrain.neutral`).
const NEUTRAL: Rgba = Rgba::rgb(0xA3, 0x9A, 0x86);

/// The color of a terrain (`Terrain::rgb`, the colors of `decisions/journal.md`).
fn terrain_color(terrain: Terrain) -> Rgba {
    let [r, g, b] = terrain.rgb();
    Rgba::rgb(r, g, b)
}

/// The ground color of a visited cell.
fn ground_color(ground: Option<Ground>) -> Rgba {
    match ground {
        Some(Ground::Terrain(terrain)) => terrain_color(terrain),
        Some(Ground::Neutral) | None => NEUTRAL,
    }
}

/// What [`draw_chart`] draws.
pub struct Chart<'a> {
    pub map: &'a MapOverview,
    /// What each cell shows, in the order of `map.cells`.
    pub views: &'a [CellView],
    /// The top left corner of the cells, in device px.
    pub origin: PointF,
    /// The side of one cell, in device px.
    pub cell: f32,
    /// The cell with the selection ring.
    pub focus: Option<usize>,
    /// The marks of the cells: symbols, ways and seals.
    pub marks: bool,
}

impl Chart<'_> {
    /// The rectangle of the cell `index`, in device px.
    #[must_use]
    pub fn cell_rect(&self, index: usize) -> RectF {
        cell_rect(self.origin, self.cell, index)
    }
}

/// The rectangle of the cell `index` of a map at `origin` with cells of `cell` device px.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "the map has 10 × 10 cells")]
pub fn cell_rect(origin: PointF, cell: f32, index: usize) -> RectF {
    RectF::new(
        origin.x + (index % SIDE) as f32 * cell,
        origin.y + (index / SIDE) as f32 * cell,
        cell,
        cell,
    )
}

/// The chart: the grid, the zones, the selection ring, the marks and the hero pin.
pub fn draw_chart(items: &mut Vec<DrawItem>, chart: &Chart<'_>, ctx: &Ctx<'_>) {
    let k = ctx.s;
    let hologram = ctx.skin() == Skin::DeepSpace;
    #[expect(clippy::cast_precision_loss, reason = "the map has 10 cells on a side")]
    let size = SIDE as f32 * chart.cell;
    let mut grid = Vec::new();
    for line in 0..=SIDE {
        #[expect(clippy::cast_precision_loss, reason = "the map has 10 cells on a side")]
        let at = (line as f32 * chart.cell + 0.5 * k).min(size - 0.5 * k);
        grid.push(PathCmd::MoveTo(PointF::new(
            chart.origin.x + at,
            chart.origin.y,
        )));
        grid.push(PathCmd::LineTo(PointF::new(
            chart.origin.x + at,
            chart.origin.y + size,
        )));
        grid.push(PathCmd::MoveTo(PointF::new(
            chart.origin.x,
            chart.origin.y + at,
        )));
        grid.push(PathCmd::LineTo(PointF::new(
            chart.origin.x + size,
            chart.origin.y + at,
        )));
    }
    let line = if hologram {
        rgba(170, 226, 255, 0.45)
    } else {
        rgba(74, 53, 32, 0.10)
    };
    if chart.marks || !hologram {
        items.push(DrawItem::Stroke {
            shape: Shape::Path(grid),
            stroke: Stroke::new(k, Paint::Solid(line)),
        });
    }
    if hologram {
        holo_chart::cells(items, chart, k);
    } else {
        for (index, view) in chart.views.iter().enumerate().take(chart.map.cells.len()) {
            if view.zone {
                ground(items, chart.cell_rect(index), *view, k);
            }
        }
    }
    // The selection ring goes under the marks and the pin (W15).
    let focus = chart.focus.filter(|&focus| focus < chart.map.cells.len());
    if let Some(focus) = focus.filter(|_| !hologram) {
        focus_ring(items, chart.cell_rect(focus), k);
    }
    for (index, view) in chart.views.iter().enumerate().take(chart.map.cells.len()) {
        if chart.marks && view.zone {
            marks(items, chart.cell_rect(index), *view, ctx);
        }
    }
    let hero = crate::map::hero_cell(chart.map);
    if hero < chart.map.cells.len() {
        hero_pin(items, chart, hero, ctx);
    }
    if let Some(focus) = focus.filter(|_| hologram) {
        holo_chart::selection(items, chart.cell_rect(focus), 3.0 * k);
    }
}

/// One cell of `rect` for the map key or the bubble head. The hero sample is the pin alone.
pub fn draw_sample(items: &mut Vec<DrawItem>, sample: &KeySample, rect: RectF, ctx: &Ctx<'_>) {
    if ctx.skin() == Skin::DeepSpace {
        holo_chart::sample(items, *sample, rect, ctx);
        return;
    }
    let k = ctx.s;
    match sample {
        KeySample::HeroPin => {
            let h = rect.height * 0.86;
            pin(
                items,
                PointF::new(
                    rect.x + (rect.width - 26.0 * h / 34.0) / 2.0,
                    rect.y + rect.height * 0.07,
                ),
                h,
                k,
            );
        }
        KeySample::Cell(view) => {
            ground(items, rect, *view, k);
            items.push(DrawItem::Stroke {
                shape: Shape::Rect(half_inset(rect, k)),
                stroke: Stroke::new(k, Paint::Solid(rgba(42, 29, 16, 0.45))),
            });
            marks(items, rect, *view, ctx);
        }
    }
}

/// The rectangle moved in by half a line of `k`, for a line of `k` on whole pixels.
fn half_inset(rect: RectF, k: f32) -> RectF {
    RectF::new(
        rect.x + 0.5 * k,
        rect.y + 0.5 * k,
        rect.width - k,
        rect.height - k,
    )
}

/// The ground of one cell: the terrain color or the paper, the hatching
/// of a zone that is not visited, and the thin cell line.
fn ground(items: &mut Vec<DrawItem>, rect: RectF, view: CellView, k: f32) {
    let color = if view.visited {
        ground_color(view.ground)
    } else {
        UNVISITED_PAPER
    };
    items.push(DrawItem::Fill {
        shape: Shape::Rect(rect),
        paint: Paint::Solid(color),
    });
    if !view.visited {
        items.push(DrawItem::Fill {
            shape: Shape::Rect(rect),
            paint: Paint::Lines(hatching(rect.width / k, k)),
        });
    }
    items.push(DrawItem::Stroke {
        shape: Shape::Rect(half_inset(rect, k)),
        stroke: Stroke::new(k, Paint::Solid(rgba(42, 29, 16, 0.18))),
    });
}

/// The hatching of a zone that is not visited, for a cell of `cell_css` CSS px: lines from
/// the bottom left to the top right, `3 m` wide, one each `6 m` across, `m = max(1, cell /
/// 40)` (the same numbers as `da_ui_rendering::texture::map_hatching`).
fn hatching(cell_css: f32, k: f32) -> LinePattern {
    let m = (cell_css / 40.0).max(1.0);
    LinePattern {
        angle_deg: 135.0,
        period_px: 6.0 * m * k,
        line_px: 3.0 * m * k,
        color: rgba(150, 144, 134, 0.4),
        background: None,
    }
}

fn marks(items: &mut Vec<DrawItem>, rect: RectF, view: CellView, ctx: &Ctx<'_>) {
    if ctx.skin() == Skin::DeepSpace {
        holo_chart::marks(items, rect, view, ctx);
        return;
    }
    let k = ctx.s;
    if let Some(edge) = view.edge {
        edge_bands(items, rect, edge, k);
    }
    if let Some(symbol) = view.symbol {
        symbol_disc(items, rect, symbol, view.filled, k);
    }
    if view.seal {
        seal(items, rect, ctx);
    }
}

/// The hatched band of a blocked (or opened) way on one side of the cell.
fn edge_bands(items: &mut Vec<DrawItem>, rect: RectF, edge: EdgeMark, k: f32) {
    let c = rect.width;
    let t = (4.0 * k).max(c * 0.15);
    let bands: &[(f32, f32)] = if edge.open {
        &[(0.0, 0.26), (0.74, 0.26)]
    } else {
        &[(0.0, 1.0)]
    };
    for &(from, length) in bands {
        let (from, length) = (from * c, length * c);
        let band = match edge.side {
            Side::Top => RectF::new(rect.x + from, rect.y, length, t),
            Side::Bottom => RectF::new(rect.x + from, rect.y + c - t, length, t),
            Side::Left => RectF::new(rect.x, rect.y + from, t, length),
            Side::Right => RectF::new(rect.x + c - t, rect.y + from, t, length),
        };
        items.push(DrawItem::Fill {
            shape: Shape::Rect(band),
            paint: Paint::Solid(DISC),
        });
        // `stripes(…, INK, 1.6, 3.6)`: the step 3.6 along X is 3.6 / √2 across the lines.
        items.push(DrawItem::Fill {
            shape: Shape::Rect(band),
            paint: Paint::Lines(LinePattern {
                angle_deg: 135.0,
                period_px: 3.6 / SQRT_2 * k,
                line_px: 1.6 / SQRT_2 * k,
                color: ink::INK,
                background: None,
            }),
        });
        items.push(DrawItem::Stroke {
            shape: Shape::Rect(half_inset(band, k)),
            stroke: Stroke::new(k, Paint::Solid(ink::INK)),
        });
    }
}

/// A cache key that changes with the size of the blurred shape.
fn size_key(base: u64, size: f32) -> CacheKey {
    CacheKey(base ^ u64::from(size.to_bits()))
}

/// The ink symbol on a paper disc in the top left of the cell.
fn symbol_disc(
    items: &mut Vec<DrawItem>,
    rect: RectF,
    symbol: crate::map::Symbol,
    filled: bool,
    k: f32,
) {
    let c = rect.width / k;
    let r = (c * 0.4).round() / 2.0 * k;
    let center = PointF::new(
        rect.x + (c * 0.05).round() * k + r,
        rect.y + (c * 0.05).round() * k + r,
    );
    let disc = |radius: f32| {
        Shape::Ellipse(RectF::new(
            center.x - radius,
            center.y - radius,
            2.0 * radius,
            2.0 * radius,
        ))
    };
    items.push(DrawItem::Shadow(Shadow {
        cache: size_key(0x4D41_5000_0000_0000, r),
        shape: disc(r),
        offset: PointF::new(0.0, k),
        blur_px: 2.0 * k,
        spread_px: 0.0,
        color: rgba(0, 0, 0, 0.35),
        inset: false,
    }));
    items.push(DrawItem::Fill {
        shape: disc(r),
        paint: Paint::Solid(DISC),
    });
    items.push(DrawItem::Stroke {
        shape: disc(r + 0.75 * k),
        stroke: Stroke::new(1.5 * k, Paint::Solid(ink::INK)),
    });
    let size = r * 2.0 * 0.82;
    let scale = size / 24.0;
    let left = center.x - size / 2.0;
    let top = center.y - size / 2.0;
    let at = |x: f32, y: f32| PointF::new(left + x * scale, top + y * scale);
    let shape = symbol_shape(symbol, &at);
    let stroke = Stroke {
        join: LineJoin::Round,
        ..Stroke::new(shape.width * scale, Paint::Solid(ink::INK))
    };
    if filled {
        items.push(DrawItem::Fill {
            shape: Shape::Path(shape.fill.clone()),
            paint: Paint::Solid(ink::INK),
        });
    }
    items.push(DrawItem::Stroke {
        shape: Shape::Path(shape.fill),
        stroke: stroke.clone(),
    });
    if let Some(line) = shape.line {
        items.push(DrawItem::Stroke {
            shape: Shape::Path(line),
            stroke,
        });
    }
}

/// The path of an ink symbol (journalfull.js `inkSymbols`, a 24 × 24 box).
pub(super) struct SymbolShape {
    pub fill: Vec<PathCmd>,
    pub line: Option<Vec<PathCmd>>,
    /// The line width in the 24 × 24 box.
    pub width: f32,
}

pub(super) fn symbol_shape(
    symbol: crate::map::Symbol,
    at: &dyn Fn(f32, f32) -> PointF,
) -> SymbolShape {
    use crate::map::Symbol;
    let polygon = |points: &[(f32, f32)], path: &mut Vec<PathCmd>| {
        for (index, &(x, y)) in points.iter().enumerate() {
            path.push(if index == 0 {
                PathCmd::MoveTo(at(x, y))
            } else {
                PathCmd::LineTo(at(x, y))
            });
        }
        path.push(PathCmd::Close);
    };
    let mut fill = Vec::new();
    match symbol {
        Symbol::Town => {
            // "M18.6 12a6.6 6.6 0 1 1-13.2 0a6.6 6.6 0 1 1 13.2 0z"
            fill.push(PathCmd::MoveTo(at(18.6, 12.0)));
            arc(&mut fill, at, (18.6, 12.0), (5.4, 12.0), 6.6, true, true);
            arc(&mut fill, at, (5.4, 12.0), (18.6, 12.0), 6.6, true, true);
            fill.push(PathCmd::Close);
            SymbolShape {
                fill,
                line: None,
                width: 2.6,
            }
        }
        Symbol::Puzzle => {
            // "M5 8.5h5a2.2 2.2 0 1 1 4 0h5v4a2.2 2.2 0 1 0 0 4v3H5z"
            fill.push(PathCmd::MoveTo(at(5.0, 8.5)));
            fill.push(PathCmd::LineTo(at(10.0, 8.5)));
            arc(&mut fill, at, (10.0, 8.5), (14.0, 8.5), 2.2, true, true);
            fill.push(PathCmd::LineTo(at(19.0, 8.5)));
            fill.push(PathCmd::LineTo(at(19.0, 12.5)));
            arc(&mut fill, at, (19.0, 12.5), (19.0, 16.5), 2.2, true, false);
            fill.push(PathCmd::LineTo(at(19.0, 19.5)));
            fill.push(PathCmd::LineTo(at(5.0, 19.5)));
            fill.push(PathCmd::Close);
            SymbolShape {
                fill,
                line: None,
                width: 1.8,
            }
        }
        Symbol::Passage => {
            // "M7.5 19.5V5h9v14.5" (open), with the line "M5 19.5h14".
            fill.extend([
                PathCmd::MoveTo(at(7.5, 19.5)),
                PathCmd::LineTo(at(7.5, 5.0)),
                PathCmd::LineTo(at(16.5, 5.0)),
                PathCmd::LineTo(at(16.5, 19.5)),
            ]);
            SymbolShape {
                fill,
                line: Some(vec![
                    PathCmd::MoveTo(at(5.0, 19.5)),
                    PathCmd::LineTo(at(19.0, 19.5)),
                ]),
                width: 1.8,
            }
        }
        Symbol::Goal => {
            let points: Vec<(f32, f32)> = (0_u8..10)
                .map(|i| {
                    let r = if i % 2 == 1 { 3.6 } else { 8.6 };
                    let a = PI / 5.0 * f32::from(i) - FRAC_PI_2;
                    (12.0 + r * cosf(a), 12.6 + r * sinf(a))
                })
                .collect();
            polygon(&points, &mut fill);
            SymbolShape {
                fill,
                line: None,
                width: 1.6,
            }
        }
        Symbol::Teleporter => {
            for triangle in [
                [(12.0, 9.6), (8.8, 5.6), (15.2, 5.6)],
                [(12.0, 14.4), (8.8, 18.4), (15.2, 18.4)],
                [(9.6, 12.0), (5.6, 8.8), (5.6, 15.2)],
                [(14.4, 12.0), (18.4, 8.8), (18.4, 15.2)],
            ] {
                polygon(&triangle, &mut fill);
            }
            SymbolShape {
                fill,
                line: None,
                width: 1.4,
            }
        }
    }
}

/// An SVG circle arc (`A r r 0 large sweep to`) from `from` as cubic curves, with each point
/// mapped by `at`. `sweep`: clockwise on the screen.
fn arc(
    path: &mut Vec<PathCmd>,
    at: &dyn Fn(f32, f32) -> PointF,
    from: (f32, f32),
    to: (f32, f32),
    r: f32,
    large: bool,
    sweep: bool,
) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let chord = hypotf(dx, dy);
    if chord == 0.0 {
        return;
    }
    let half = chord / 2.0;
    let r = r.max(half);
    let h = (r * r - half * half).max(0.0).sqrt();
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let center = (
        f32::midpoint(from.0, to.0) + sign * h * -dy / chord,
        f32::midpoint(from.1, to.1) + sign * h * dx / chord,
    );
    let start = atan2f(from.1 - center.1, from.0 - center.0);
    let end = atan2f(to.1 - center.1, to.0 - center.0);
    let mut delta = end - start;
    if sweep && delta < 0.0 {
        delta += TAU;
    } else if !sweep && delta > 0.0 {
        delta -= TAU;
    }
    // The tolerance keeps a half circle at 2 parts when rounding makes its angle larger than PI.
    let parts = (delta.abs() / FRAC_PI_2 - 1e-3).ceil().max(1.0);
    let step = delta / parts;
    let alpha = 4.0 / 3.0 * tanf(step / 4.0);
    let point = |angle: f32| (center.0 + r * cosf(angle), center.1 + r * sinf(angle));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "at most 4 whole parts"
    )]
    for part in 0..parts as u32 {
        #[expect(clippy::cast_precision_loss, reason = "at most 4 parts")]
        let a0 = start + step * part as f32;
        let a1 = a0 + step;
        let p0 = point(a0);
        let p3 = point(a1);
        let c1 = (p0.0 - alpha * r * sinf(a0), p0.1 + alpha * r * cosf(a0));
        let c2 = (p3.0 + alpha * r * sinf(a1), p3.1 - alpha * r * cosf(a1));
        path.push(PathCmd::CubicTo {
            control1: at(c1.0, c1.1),
            control2: at(c2.0, c2.1),
            to: at(p3.0, p3.1),
        });
    }
}

/// The hero pin in the cell `hero`: gold, in the top right of the cell.
fn hero_pin(items: &mut Vec<DrawItem>, chart: &Chart<'_>, hero: usize, ctx: &Ctx<'_>) {
    let (rect, k) = (chart.cell_rect(hero), ctx.s);
    if ctx.skin() == Skin::DeepSpace {
        let seal = chart.views.get(hero).is_some_and(|view| view.seal);
        holo_chart::hero_pin(items, rect, seal);
        return;
    }
    let c = rect.width;
    let h = (10.0 * k).max(c * 0.42);
    pin(
        items,
        PointF::new(rect.x + c - 26.0 * h / 34.0 - c * 0.06, rect.y + c * 0.04),
        h,
        k,
    );
}

/// The outline of the pin (mapfull.js, a 26 × 34 box), with each point mapped by `at`:
/// "M13 33C13 33 2 19 2 12a11 11 0 0 1 22 0c0 7-11 21-11 21z".
pub(super) fn pin_shape(at: &dyn Fn(f32, f32) -> PointF) -> Shape {
    let mut path = vec![
        PathCmd::MoveTo(at(13.0, 33.0)),
        PathCmd::CubicTo {
            control1: at(13.0, 33.0),
            control2: at(2.0, 19.0),
            to: at(2.0, 12.0),
        },
    ];
    arc(&mut path, at, (2.0, 12.0), (24.0, 12.0), 11.0, false, true);
    path.push(PathCmd::CubicTo {
        control1: at(24.0, 19.0),
        control2: at(13.0, 33.0),
        to: at(13.0, 33.0),
    });
    path.push(PathCmd::Close);
    Shape::Path(path)
}

/// The gold pin ([`pin_shape`]) with its top left at `top_left`, `h` px high, and a light dot.
fn pin(items: &mut Vec<DrawItem>, top_left: PointF, h: f32, k: f32) {
    let scale = h / 34.0;
    let at = |x: f32, y: f32| PointF::new(top_left.x + x * scale, top_left.y + y * scale);
    let shape = pin_shape(&at);
    items.push(DrawItem::Shadow(Shadow {
        cache: size_key(0x4D41_5100_0000_0000, h),
        shape: shape.clone(),
        offset: PointF::new(0.0, 2.0 * k),
        blur_px: 3.0 * k,
        spread_px: 0.0,
        color: rgba(0, 0, 0, 0.45),
        inset: false,
    }));
    items.push(DrawItem::Fill {
        shape: shape.clone(),
        paint: Paint::Solid(gold::GOLD),
    });
    items.push(DrawItem::Stroke {
        shape,
        stroke: Stroke::new(2.4 * scale, Paint::Solid(ink::INK)),
    });
    let dot = at(13.0, 12.0);
    let r = 4.5 * scale;
    items.push(DrawItem::Fill {
        shape: Shape::Ellipse(RectF::new(dot.x - r, dot.y - r, 2.0 * r, 2.0 * r)),
        paint: Paint::Solid(text::LIGHT),
    });
}

/// The "!" seal in the bottom right of a visited cell that needs an item.
fn seal(items: &mut Vec<DrawItem>, rect: RectF, ctx: &Ctx<'_>) {
    let k = ctx.s;
    let c = rect.width;
    let r = (5.0 * k).max(c * 0.16);
    let center = PointF::new(rect.x + c - r - c * 0.06, rect.y + c - r - c * 0.06);
    let disc = Shape::Ellipse(RectF::new(center.x - r, center.y - r, 2.0 * r, 2.0 * r));
    items.push(DrawItem::Fill {
        shape: disc.clone(),
        paint: Paint::Solid(ink::RUST),
    });
    items.push(DrawItem::Stroke {
        shape: disc,
        stroke: Stroke::new(1.2 * k, Paint::Solid(ink::INK)),
    });
    let words = Text::new(
        ctx,
        "!",
        FontRole::UiBold,
        (r * 1.5 / k).round(),
        text::LIGHT,
    );
    let words = Text {
        style: crate::TextStyle {
            letter_spacing_em: 0.0,
            ..words.style
        },
        ..words
    };
    let width = ctx.text_width(&words);
    items.push(ctx.text(center.x - width / 2.0, center.y + r * 0.12, words));
}

/// The ring of the cell `focus` for a part over the picture of the chart, which has no
/// ring: a move of the focus then draws only this part, not the chart (the Apple TV HD took
/// 40 to 60 ms to draw the section again). The ring goes under the marks and the pin (W15):
/// after the ring, the marks of the cells around it, the pin and `over` (the items over the
/// chart) draw again, only on the ring.
pub fn focus_mark(
    items: &mut Vec<DrawItem>,
    chart: &Chart<'_>,
    focus: usize,
    ctx: &Ctx<'_>,
    over: impl FnOnce(&mut Vec<DrawItem>),
) {
    let k = ctx.s;
    let rect = chart.cell_rect(focus);
    if ctx.skin() == Skin::DeepSpace {
        holo_chart::selection(items, rect, 3.0 * k);
        return;
    }
    focus_ring(items, rect, k);
    items.push(DrawItem::PushClip(ring_area(rect, k)));
    let (row, column) = (focus / SIDE, focus % SIDE);
    let near =
        |index: usize| (index / SIDE).abs_diff(row) <= 1 && (index % SIDE).abs_diff(column) <= 1;
    for (index, view) in chart.views.iter().enumerate().take(chart.map.cells.len()) {
        if chart.marks && view.zone && near(index) {
            marks(items, chart.cell_rect(index), *view, ctx);
        }
    }
    let hero = crate::map::hero_cell(chart.map);
    if hero < chart.map.cells.len() {
        hero_pin(items, chart, hero, ctx);
    }
    over(items);
    items.push(DrawItem::PopClip);
}

/// The pixels of the ring of [`focus_ring`] around `rect`: a frame from the outside of
/// the glow line to the inside of the dark line (the inner contour turns the other way, so
/// that it is a hole).
fn ring_area(rect: RectF, k: f32) -> Shape {
    let outer = RectF::new(
        rect.x - 3.0 * k,
        rect.y - 3.0 * k,
        rect.width + 6.0 * k,
        rect.height + 6.0 * k,
    );
    let inner = RectF::new(
        rect.x + 4.5 * k,
        rect.y + 4.5 * k,
        rect.width - 9.0 * k,
        rect.height - 9.0 * k,
    );
    let (ox, oy, or, ob) = (
        outer.x,
        outer.y,
        outer.x + outer.width,
        outer.y + outer.height,
    );
    let (ix, iy, ir, ib) = (
        inner.x,
        inner.y,
        inner.x + inner.width,
        inner.y + inner.height,
    );
    Shape::Path(vec![
        PathCmd::MoveTo(PointF::new(ox, oy)),
        PathCmd::LineTo(PointF::new(or, oy)),
        PathCmd::LineTo(PointF::new(or, ob)),
        PathCmd::LineTo(PointF::new(ox, ob)),
        PathCmd::Close,
        PathCmd::MoveTo(PointF::new(ix, iy)),
        PathCmd::LineTo(PointF::new(ix, ib)),
        PathCmd::LineTo(PointF::new(ir, ib)),
        PathCmd::LineTo(PointF::new(ir, iy)),
        PathCmd::Close,
    ])
}

/// The ring of the selected cell: a light glow line and a dark line inside it.
fn focus_ring(items: &mut Vec<DrawItem>, rect: RectF, k: f32) {
    let c = rect.width;
    let outer = RectF::new(rect.x + k, rect.y + k, c - 2.0 * k, c - 2.0 * k);
    items.push(DrawItem::Stroke {
        shape: Shape::Rect(outer),
        stroke: Stroke::new(6.0 * k, Paint::Solid(rgba(242, 232, 213, 0.3))),
    });
    items.push(DrawItem::Stroke {
        shape: Shape::Rect(outer),
        stroke: Stroke::new(2.0 * k, Paint::Solid(text::LIGHT)),
    });
    let inner = RectF::new(
        rect.x + 3.25 * k,
        rect.y + 3.25 * k,
        c - 6.5 * k,
        c - 6.5 * k,
    );
    items.push(DrawItem::Stroke {
        shape: Shape::Rect(inner),
        stroke: Stroke::new(2.5 * k, Paint::Solid(ink::INK)),
    });
}
