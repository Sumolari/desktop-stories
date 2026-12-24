//! The decorations of a book spread, as the "Journal review 2" canvas approved them: items on
//! the page edges (ticket, lined note, thread, ribbon, luggage tag, postage stamp, paper clip,
//! telegram strip) and liquid marks on the paper (coffee rings, coffee and water drops, wine
//! ring, tea wash, dragged ink, pen loops).
//!
//! The seed of a page ([`super::book::page_seed`]) picks 0 to [`MAX_DECORATIONS`] kinds and
//! the shape of each. The place of each comes from the same seed and from the free space of
//! the spread ([`Space`]): an edge item covers only free paper, the cover and the background;
//! a liquid mark covers only free paper, under the page shading. So a page looks the same each
//! time it shows. Sizes are journal px.

use std::f32::consts::{PI, TAU};

use crate::theme::{FontRole, rgba};
use crate::{
    CacheKey, Dash, DrawItem, Layer, LayerTransform, LineCap, LineJoin, Paint, PathCmd, PointF,
    RectF, Rgba, Shadow, Shape, Stroke, TextLine, TextMeasure, TextSpan,
};

use super::book::{Frame, Random};

/// The most decorations that a spread (the left and right pages together) has; it has from 0
/// to this many, each count as likely.
pub const MAX_DECORATIONS: usize = 4;
/// The most liquid marks on one page.
const MAX_MARKS_A_PAGE: usize = 3;
/// The most that an edge item turns from its edge.
const EDGE_TURN: f32 = 12.0;
/// The room that marks of two different kinds keep between them.
const MARK_ROOM: f32 = 120.0;
/// The room that a liquid mark keeps from the page content.
const MARK_CLEAR: f32 = 10.0;
/// The size of a cell of the free space grid.
const CELL: f32 = 4.0;
/// The base of the cache keys of the shadows of the decorations.
const KEY_BASE: u64 = 0x4A52_4445_0000;

/// A kind of decoration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ticket,
    Note,
    Thread,
    Ribbon,
    Tag,
    Postage,
    Clip,
    Telegram,
    Coffee,
    CoffeeTwice,
    Drops,
    Water,
    Wine,
    Tea,
    Ink,
    Pen,
}

impl Kind {
    pub const ALL: [Self; 16] = [
        Self::Ticket,
        Self::Note,
        Self::Thread,
        Self::Ribbon,
        Self::Tag,
        Self::Postage,
        Self::Clip,
        Self::Telegram,
        Self::Coffee,
        Self::CoffeeTwice,
        Self::Drops,
        Self::Water,
        Self::Wine,
        Self::Tea,
        Self::Ink,
        Self::Pen,
    ];

    /// How likely the kind is, next to the others: the coffee rings are less likely (journal
    /// review 2: the coffee ring showed too often).
    const fn weight(self) -> f32 {
        match self {
            Self::Coffee | Self::CoffeeTwice => 0.5,
            _ => 1.0,
        }
    }

    /// A liquid mark on the paper (not an item on an edge).
    #[must_use]
    pub const fn is_liquid(self) -> bool {
        matches!(
            self,
            Self::Coffee
                | Self::CoffeeTwice
                | Self::Drops
                | Self::Water
                | Self::Wine
                | Self::Tea
                | Self::Ink
                | Self::Pen
        )
    }

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|&each| each == self)
            .unwrap_or_default()
    }
}

/// The decorations of one spread: the kinds that its seed picked, and the seed, which also
/// gives the shape and the place of each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Decorations {
    pub kinds: [Option<Kind>; MAX_DECORATIONS],
    pub seed: u32,
}

impl Decorations {
    /// The picked kinds, in their order.
    pub fn kinds(&self) -> impl Iterator<Item = Kind> + '_ {
        self.kinds.iter().flatten().copied()
    }

    /// The number of picked kinds.
    #[must_use]
    pub fn count(&self) -> usize {
        self.kinds().count()
    }
}

/// The kinds of the decorations of `seed`: first how many (0 to [`MAX_DECORATIONS`], each as
/// likely), then that many different kinds by their weights.
#[must_use]
pub fn pick(seed: u32) -> Decorations {
    let mut random = Random(seed);
    let count = random.below(MAX_DECORATIONS + 1);
    let mut left: Vec<Kind> = Kind::ALL.to_vec();
    let mut kinds = [None; MAX_DECORATIONS];
    for slot in kinds.iter_mut().take(count) {
        let total: f32 = left.iter().map(|kind| kind.weight()).sum();
        let mut at = random.next() * total;
        let mut chosen = left.len() - 1;
        for (index, kind) in left.iter().enumerate() {
            at -= kind.weight();
            if at < 0.0 {
                chosen = index;
                break;
            }
        }
        *slot = Some(left.remove(chosen));
    }
    Decorations { kinds, seed }
}

/// A seed for one part of the decorations of `seed`: `part` 0 to 3 give the shapes of the
/// kinds, 100 to 103 their places. A shape does not change when the place does.
fn part_seed(seed: u32, part: u32) -> u32 {
    seed.wrapping_mul(0x9E37_79B1)
        .rotate_left(13)
        .wrapping_add(part.wrapping_mul(0x85EB_CA6B))
        ^ 0x2C1B_3C6D
}

// ---------------------------------------------------------------------------------------
// Free space.

/// The free space of a spread, in cells of [`CELL`] journal px: a cell is blocked when the
/// page content, a tab, the caption or a placed decoration covers it, or when it is out of
/// the journal. With [`Space::open_sides`] (the page form), the space past the left and
/// right sides is free: the edge of the screen clips an edge item there.
#[derive(Clone, Debug, PartialEq)]
pub struct Space {
    pages: Vec<RectF>,
    open_sides: bool,
    columns: usize,
    rows: usize,
    blocked: Vec<bool>,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a cell index from a coordinate that is not below 0 and is in the journal"
)]
fn cell_of(value: f32) -> Option<usize> {
    (value >= 0.0 && value.is_finite()).then(|| (value / CELL) as usize)
}

impl Space {
    /// The space of a journal of `width` × `height` with `pages`, less the `blocked` rects.
    #[must_use]
    pub fn new(width: f32, height: f32, pages: Vec<RectF>, blocked: &[RectF]) -> Self {
        let columns = cell_of(width).unwrap_or_default() + 1;
        let rows = cell_of(height).unwrap_or_default() + 1;
        let mut space = Self {
            pages,
            open_sides: false,
            columns,
            rows,
            blocked: vec![false; columns * rows],
        };
        for rect in blocked {
            space.block(*rect, 0.0);
        }
        space
    }

    fn index(&self, x: f32, y: f32) -> Option<usize> {
        let (column, row) = (cell_of(x)?, cell_of(y)?);
        (column < self.columns && row < self.rows).then_some(row * self.columns + column)
    }

    /// Blocks the cells of `rect` grown by `by`.
    fn block(&mut self, rect: RectF, by: f32) {
        let mut y = rect.y - by;
        while y <= rect.y + rect.height + by {
            let mut x = rect.x - by;
            while x <= rect.x + rect.width + by {
                if let Some(index) = self.index(x, y) {
                    self.blocked[index] = true;
                }
                x += CELL;
            }
            y += CELL;
        }
    }

    /// The space past the left and right sides is free, and no edge item goes on the bottom
    /// edge of a page (in the page form it is the bottom of the screen).
    #[must_use]
    pub const fn open_sides(mut self) -> Self {
        self.open_sides = true;
        self
    }

    fn free(&self, point: PointF) -> bool {
        if let Some(index) = self.index(point.x, point.y) {
            return !self.blocked[index];
        }
        let row = cell_of(point.y).is_some_and(|row| row < self.rows);
        let side = point.x < 0.0 || cell_of(point.x).is_some_and(|column| column >= self.columns);
        self.open_sides && row && side
    }
}

fn contains(rect: RectF, point: PointF) -> bool {
    point.x >= rect.x
        && point.y >= rect.y
        && point.x < rect.x + rect.width
        && point.y < rect.y + rect.height
}

// ---------------------------------------------------------------------------------------
// Drawing: each kind is a list of steps in its own frame, as the SVG of the canvas.

/// A 2D affine transform: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy, Debug)]
struct Xf {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Xf {
    const ONE: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    const fn translate(x: f32, y: f32) -> Self {
        Self {
            e: x,
            f: y,
            ..Self::ONE
        }
    }

    fn rotate(degrees: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            ..Self::ONE
        }
    }

    const fn scale(x: f32, y: f32) -> Self {
        Self {
            a: x,
            d: y,
            ..Self::ONE
        }
    }

    /// This transform after `inner` (`inner` first), as SVG `transform="outer inner"`.
    fn then(self, inner: Self) -> Self {
        Self {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    fn apply(&self, x: f32, y: f32) -> PointF {
        PointF::new(
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    fn degrees(&self) -> f32 {
        self.b.atan2(self.a).to_degrees()
    }

    /// The mean scale (for line widths and radii).
    fn size(&self) -> f32 {
        ((self.a * self.d - self.b * self.c).abs()).sqrt()
    }
}

/// A command of a path in the frame of a step.
#[derive(Clone, Copy, Debug)]
enum Cmd {
    M(f32, f32),
    L(f32, f32),
    Q(f32, f32, f32, f32),
    C(f32, f32, f32, f32, f32, f32),
    Z,
}

/// A draw step in the frame of its group.
#[derive(Clone, Debug)]
enum Op {
    Fill(Vec<Cmd>, Rgba),
    Stroke {
        path: Vec<Cmd>,
        width: f32,
        color: Rgba,
        dash: Option<(f32, f32)>,
    },
    Circle(f32, f32, f32, Rgba),
    /// The soft shadow of an outline under paper (CSS drop shadow, 2 px down, 2 px blur).
    Shadow(Vec<Cmd>),
    /// The thin shadow of glued paper.
    Glued(Vec<Cmd>),
    Text {
        x: f32,
        y: f32,
        size: f32,
        role: FontRole,
        text: String,
        color: Rgba,
    },
    Group(Xf, Vec<Op>),
    Clip(Vec<Cmd>, Vec<Op>),
}

fn rect_path(x: f32, y: f32, width: f32, height: f32) -> Vec<Cmd> {
    vec![
        Cmd::M(x, y),
        Cmd::L(x + width, y),
        Cmd::L(x + width, y + height),
        Cmd::L(x, y + height),
        Cmd::Z,
    ]
}

fn polygon(points: &[(f32, f32)]) -> Vec<Cmd> {
    let mut path: Vec<Cmd> = points
        .iter()
        .enumerate()
        .map(|(index, &(x, y))| {
            if index == 0 {
                Cmd::M(x, y)
            } else {
                Cmd::L(x, y)
            }
        })
        .collect();
    path.push(Cmd::Z);
    path
}

/// The points of an arc around `(cx, cy)` from `from` to `to` degrees (y down: the angle
/// grows clockwise on the screen).
fn arc(cx: f32, cy: f32, radius: f32, from: f32, to: f32) -> Vec<Cmd> {
    (1..=8)
        .map(|step| {
            #[expect(clippy::cast_precision_loss, reason = "a step from 1 to 8")]
            let at = (from + (to - from) * step as f32 / 8.0).to_radians();
            Cmd::L(cx + at.cos() * radius, cy + at.sin() * radius)
        })
        .collect()
}

const fn hex(value: u32) -> Rgba {
    Rgba::rgb(
        ((value >> 16) & 0xFF) as u8,
        ((value >> 8) & 0xFF) as u8,
        (value & 0xFF) as u8,
    )
}

fn with_alpha(color: Rgba, alpha: f32) -> Rgba {
    rgba(color.r, color.g, color.b, alpha)
}

/// Turns steps into draw items: `xf` maps the frame of the steps to journal px.
struct Painter<'a> {
    frame: &'a Frame,
    out: Vec<DrawItem>,
    key: u64,
}

impl Painter<'_> {
    fn point(&self, xf: &Xf, x: f32, y: f32) -> PointF {
        let at = xf.apply(x, y);
        self.frame.pt(at.x, at.y)
    }

    fn path(&self, xf: &Xf, path: &[Cmd]) -> Shape {
        let commands = path
            .iter()
            .map(|command| match *command {
                Cmd::M(x, y) => PathCmd::MoveTo(self.point(xf, x, y)),
                Cmd::L(x, y) => PathCmd::LineTo(self.point(xf, x, y)),
                Cmd::Q(cx, cy, x, y) => PathCmd::QuadTo {
                    control: self.point(xf, cx, cy),
                    to: self.point(xf, x, y),
                },
                Cmd::C(ax, ay, bx, by, x, y) => PathCmd::CubicTo {
                    control1: self.point(xf, ax, ay),
                    control2: self.point(xf, bx, by),
                    to: self.point(xf, x, y),
                },
                Cmd::Z => PathCmd::Close,
            })
            .collect();
        Shape::Path(commands)
    }

    fn shadow(&mut self, shape: Shape, offset: f32, blur: f32, alpha: f32) {
        let k = self.frame.k;
        self.out.push(DrawItem::Shadow(Shadow {
            cache: CacheKey(KEY_BASE + self.key),
            shape,
            offset: PointF::new(0.0, offset * k),
            blur_px: blur * k,
            spread_px: 0.0,
            color: rgba(0, 0, 0, alpha),
            inset: false,
        }));
    }

    fn draw(&mut self, xf: &Xf, ops: &[Op]) {
        let k = self.frame.k;
        for op in ops {
            match op {
                Op::Fill(path, color) => {
                    let shape = self.path(xf, path);
                    self.out.push(DrawItem::Fill {
                        shape,
                        paint: Paint::Solid(*color),
                    });
                }
                Op::Stroke {
                    path,
                    width,
                    color,
                    dash,
                } => {
                    let shape = self.path(xf, path);
                    let size = xf.size() * k;
                    let mut stroke = Stroke::new(width * size, Paint::Solid(*color));
                    stroke.cap = LineCap::Round;
                    stroke.join = LineJoin::Round;
                    if let Some((on, off)) = dash {
                        stroke.cap = LineCap::Butt;
                        stroke.dash = Some(Dash {
                            on: on * size,
                            off: off * size,
                            offset: 0.0,
                        });
                    }
                    self.out.push(DrawItem::Stroke { shape, stroke });
                }
                Op::Circle(x, y, radius, color) => {
                    let center = self.point(xf, *x, *y);
                    let radius = radius * xf.size() * k;
                    self.out.push(DrawItem::Fill {
                        shape: Shape::Ellipse(RectF::new(
                            center.x - radius,
                            center.y - radius,
                            radius * 2.0,
                            radius * 2.0,
                        )),
                        paint: Paint::Solid(*color),
                    });
                }
                Op::Shadow(path) => {
                    let shape = self.path(xf, path);
                    self.shadow(shape, 2.0, 4.0, 0.45);
                }
                Op::Glued(path) => {
                    let shape = self.path(xf, path);
                    self.shadow(shape, 0.6, 1.2, 0.35);
                }
                Op::Text {
                    x,
                    y,
                    size,
                    role,
                    text,
                    color,
                } => {
                    let origin = self.point(xf, *x, *y);
                    let frame = self.frame;
                    let style = role.style(size * xf.size() * frame.scale, f64::from(frame.dpr));
                    self.out.push(DrawItem::PushLayer(Layer {
                        opacity: 255,
                        filter: None,
                        cache: None,
                        transform: Some(LayerTransform {
                            center: origin,
                            degrees: xf.degrees(),
                            ..LayerTransform::NONE
                        }),
                        fade: None,
                    }));
                    self.out.push(DrawItem::Text(TextLine {
                        origin,
                        spans: vec![TextSpan {
                            text: role.case(text),
                            style,
                            color: *color,
                            band: None,
                        }],
                        max_width: None,
                    }));
                    self.out.push(DrawItem::PopLayer);
                }
                Op::Group(inner, ops) => self.draw(&xf.then(*inner), ops),
                Op::Clip(path, ops) => {
                    let shape = self.path(xf, path);
                    self.out.push(DrawItem::PushClip(shape));
                    self.draw(xf, ops);
                    self.out.push(DrawItem::PopClip);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Edge items.

const THREAD_COLORS: [u32; 6] = [
    0x008A_2A1E,
    0x002F_4A7A,
    0x003D_5C2E,
    0x00B8_901F,
    0x002A_2522,
    0x006B_3F86,
];
const RIBBON_COLORS: [u32; 5] = [
    0x007D_1F1A,
    0x001F_3D6B,
    0x002E_5530,
    0x00A2_7A22,
    0x004A_2A5E,
];
const TAG_COLORS: [u32; 6] = [
    0x00D8_C49A,
    0x00B9_8F5E,
    0x009F_B08A,
    0x00B5_654F,
    0x008F_A6BE,
    0x00E9_DFC4,
];
const TICKET_COLORS: [u32; 4] = [0x00C9_9A5B, 0x00D3_B074, 0x00B9_8C66, 0x00C7_A98A];
const CLIP_COLORS: [u32; 7] = [
    0x009A_A3AB,
    0x00B8_913A,
    0x00B0_6A3B,
    0x00B0_3A2E,
    0x002F_5D8A,
    0x003E_7A4A,
    0x002B_2B2B,
];
const STAMP_COLORS: [u32; 6] = [
    0x005B_7A8C,
    0x008C_3B32,
    0x003E_6B47,
    0x007A_5A8C,
    0x00B8_862E,
    0x002E_4A6B,
];
const SHAPE_COLORS: [u32; 5] = [
    0x00E1_C27A,
    0x00EF_E6D0,
    0x00D9_826B,
    0x009C_C0D0,
    0x00C8_D9A0,
];
const STAMP_VALUES: [&str; 6] = ["5c", "10c", "2d", "25c", "1F", "3c"];
/// The fonts of the ticket numbers: the game fonts.
const TICKET_FONTS: [FontRole; 4] = [
    FontRole::Ui,
    FontRole::UiBold,
    FontRole::Paper,
    FontRole::Item,
];

fn choose<T: Copy>(random: &mut Random, list: &[T]) -> T {
    list[random.below(list.len())]
}

fn pick_color(random: &mut Random, list: &[u32]) -> Rgba {
    hex(choose(random, list))
}

/// A strip of tape at `(x, y)`, `width` × `height`, turned by `degrees`.
fn tape(x: f32, y: f32, width: f32, height: f32, degrees: f32) -> Op {
    let mut zigzag = vec![Cmd::M(-width / 2.0, -height / 2.0)];
    let (mut at_x, mut at_y) = (-width / 2.0, -height / 2.0);
    for step in 0..9 {
        at_x += if step % 2 == 0 { 1.2 } else { -1.2 };
        at_y += 2.0;
        zigzag.push(Cmd::L(at_x, at_y));
    }
    let body = rect_path(-width / 2.0, -height / 2.0, width, height);
    Op::Group(
        Xf::translate(x, y).then(Xf::rotate(degrees)),
        vec![
            Op::Fill(body.clone(), rgba(244, 238, 214, 0.62)),
            Op::Stroke {
                path: body,
                width: 0.6,
                color: rgba(255, 255, 255, 0.35),
                dash: None,
            },
            Op::Stroke {
                path: zigzag,
                width: 0.5,
                color: rgba(255, 255, 255, 0.3),
                dash: None,
            },
        ],
    )
}

/// Unreadable handwriting: wavy strokes from `x0` to near `x1` on the lines `ys`.
fn scribble(random: &mut Random, x0: f32, x1: f32, ys: &[f32]) -> Vec<Op> {
    ys.iter()
        .map(|&y| {
            let mut x = x0 + random.between(0.0, 3.0);
            let end = x1 - random.between(0.0, 10.0);
            let mut pen = x;
            let mut path = vec![Cmd::M(pen, y)];
            while x < end {
                let step = random.between(2.0, 4.5);
                let rise = random.between(-3.2, 1.0);
                path.push(Cmd::Q(pen + step / 2.0, y + rise, pen + step, y));
                pen += step;
                x += step;
                if random.next() < 0.12 {
                    x += random.between(2.0, 4.0);
                    pen += random.between(2.0, 4.0);
                    path.push(Cmd::M(pen, y));
                }
            }
            Op::Stroke {
                path,
                width: 0.8,
                color: rgba(40, 50, 90, 0.62),
                dash: None,
            }
        })
        .collect()
}

/// An item that stays upright on any edge: its size, how far it goes onto the page and the
/// length of its tape (0: glued).
struct Upright {
    width: f32,
    height: f32,
    on_page: f32,
    tape: f32,
}

/// An edge item in the frame of its edge: x goes out from the page edge (x = 0), y along the
/// edge. `inset` is how far it goes onto the page, `out` how far past the edge, `height` its
/// size along the edge. An upright item gives its size instead.
struct EdgeItem {
    ops: Vec<Op>,
    upright: Option<Upright>,
    inset: f32,
    out: f32,
    height: f32,
    /// The place and turn of the tape of an upright item.
    tape_shift: f32,
    tape_turn: f32,
}

impl EdgeItem {
    const fn sideways(ops: Vec<Op>, inset: f32, out: f32, height: f32) -> Self {
        Self {
            ops,
            upright: None,
            inset,
            out,
            height,
            tape_shift: 0.0,
            tape_turn: 0.0,
        }
    }

    fn upright(ops: Vec<Op>, upright: Upright, random: &mut Random) -> Self {
        Self {
            ops,
            upright: Some(upright),
            inset: 0.0,
            out: 0.0,
            height: 0.0,
            tape_shift: random.between(-3.0, 3.0),
            tape_turn: random.between(-8.0, 8.0),
        }
    }

    /// The steps in the frame of an edge with the outward `normal`, and the rects (x0, x1,
    /// y0, y1) that must be free.
    fn in_frame(&self, normal: (f32, f32)) -> (Vec<Op>, Vec<[f32; 4]>) {
        let Some(item) = &self.upright else {
            return (
                self.ops.clone(),
                vec![[-self.inset, self.out, -self.height / 2.0, self.height / 2.0]],
            );
        };
        let (nx, ny) = (normal.0.abs(), normal.1.abs());
        let across = nx * item.width + ny * item.height;
        let along = nx * item.height + ny * item.width;
        // The frame is turned by the edge angle: turn the body back so it stays upright.
        let back = -normal.1.atan2(normal.0).to_degrees();
        let middle = across / 2.0 - item.on_page;
        let mut ops = vec![Op::Group(
            Xf::translate(middle, 0.0).then(Xf::rotate(back)),
            self.ops.clone(),
        )];
        let mut parts = vec![[
            -item.on_page,
            across - item.on_page,
            -along / 2.0,
            along / 2.0,
        ]];
        if item.tape > 0.0 {
            let length = item.tape.min(along * 0.8);
            ops.push(tape(
                -item.on_page + 2.0,
                self.tape_shift,
                12.0,
                length,
                self.tape_turn,
            ));
            parts.push([
                -item.on_page - 6.0,
                -item.on_page + 8.0,
                -length / 2.0 - 2.0,
                length / 2.0 + 2.0,
            ]);
        }
        (ops, parts)
    }
}

fn ticket(random: &mut Random, measure: &dyn TextMeasure, frame: &Frame) -> EdgeItem {
    let label = format!("Nº {}", 10 + random.below(990));
    let role = choose(random, &TICKET_FONTS);
    let size = random.between(5.5, 7.0);
    let style = role.style(size * frame.scale, f64::from(frame.dpr));
    let width = measure.width(&role.case(&label), &style) / frame.k;
    let height = size * 1.25;
    // The label stays clear of the tape on any edge: after the perforation (x −1), before
    // the tape at the right end (x 26), and in the middle band (y −5 to 5).
    let x = random.between(-1.0, (26.0 - width).max(-1.0));
    let y = random.between(-5.0, (5.0 - height).max(-5.0));
    let stains = (0..=random.below(2))
        .flat_map(|_| {
            let (cx, cy, radius) = (
                random.between(-6.0, 32.0),
                random.between(-10.0, 10.0),
                random.between(4.0, 9.0),
            );
            let points: Vec<(f32, f32)> = (0..10)
                .map(|step| {
                    #[expect(clippy::cast_precision_loss, reason = "a step from 0 to 9")]
                    let angle = step as f32 / 10.0 * TAU;
                    let reach = radius * random.between(0.75, 1.15);
                    (
                        cx + angle.cos() * reach,
                        cy + angle.sin() * reach * random.between(0.7, 1.0),
                    )
                })
                .collect();
            let alpha = random.between(0.14, 0.24);
            [
                Op::Fill(polygon(&points), rgba(110, 66, 26, alpha)),
                Op::Stroke {
                    path: polygon(&points),
                    width: 0.6,
                    color: rgba(90, 52, 20, 0.22),
                    dash: None,
                },
            ]
        })
        .collect();
    let body = rect_path(-10.0, -12.0, 46.0, 24.0);
    let ops = vec![Op::Group(
        Xf::translate(-13.0, 0.0),
        vec![
            Op::Shadow(body.clone()),
            Op::Fill(body.clone(), pick_color(random, &TICKET_COLORS)),
            Op::Clip(body, stains),
            Op::Stroke {
                path: vec![Cmd::M(-6.0, -11.0), Cmd::L(-6.0, 11.0)],
                width: 2.0,
                color: rgba(60, 36, 14, 0.6),
                dash: Some((2.0, 2.0)),
            },
            Op::Text {
                x,
                y,
                size,
                role,
                text: label,
                color: rgba(60, 36, 14, 0.8),
            },
        ],
    )];
    EdgeItem::upright(
        ops,
        Upright {
            width: 46.0,
            height: 24.0,
            on_page: 10.0,
            tape: 20.0,
        },
        random,
    )
}

fn note(random: &mut Random) -> EdgeItem {
    let body = rect_path(-10.0, -17.0, 40.0, 34.0);
    let mut inner = vec![Op::Shadow(body.clone()), Op::Fill(body, hex(0x00DC_D8C0))];
    for y in [-10.0, -3.0, 4.0, 11.0] {
        inner.push(Op::Stroke {
            path: vec![Cmd::M(-10.0, y), Cmd::L(30.0, y)],
            width: 1.0,
            color: rgba(70, 90, 120, 0.3),
            dash: None,
        });
    }
    inner.push(Op::Stroke {
        path: vec![Cmd::M(-4.0, -17.0), Cmd::L(-4.0, 17.0)],
        width: 1.0,
        color: rgba(160, 60, 60, 0.35),
        dash: None,
    });
    inner.extend(scribble(random, -2.0, 28.0, &[-11.5, -4.5, 2.5, 9.5]));
    EdgeItem::upright(
        vec![Op::Group(Xf::translate(-10.0, 0.0), inner)],
        Upright {
            width: 40.0,
            height: 34.0,
            on_page: 10.0,
            tape: 22.0,
        },
        random,
    )
}

fn thread(random: &mut Random) -> EdgeItem {
    let color = pick_color(random, &THREAD_COLORS);
    let stitched = random.next() < 0.5;
    // "M-8 0 C 6 -2, 18 2, 28 -1 S 36 3, 34 5": the S mirrors (18, 2) about (28, −1).
    let line = vec![
        Cmd::M(-8.0, 0.0),
        Cmd::C(6.0, -2.0, 18.0, 2.0, 28.0, -1.0),
        Cmd::C(38.0, -4.0, 36.0, 3.0, 34.0, 5.0),
    ];
    let mut ops = vec![
        Op::Group(
            Xf::translate(0.0, 1.5),
            vec![Op::Stroke {
                path: line.clone(),
                width: 2.4,
                color: rgba(0, 0, 0, 0.22),
                dash: None,
            }],
        ),
        Op::Stroke {
            path: line,
            width: 2.4,
            color,
            dash: None,
        },
    ];
    if stitched {
        for (x0, x1) in [(-14.0, -8.0), (-22.0, -16.0)] {
            ops.push(Op::Stroke {
                path: vec![
                    Cmd::M(x0, -3.0),
                    Cmd::L(x1, 3.0),
                    Cmd::M(x0, 3.0),
                    Cmd::L(x1, -3.0),
                ],
                width: 1.6,
                color,
                dash: None,
            });
        }
        for (x, y) in [(-14.0, -3.0), (-8.0, 3.0), (-22.0, -3.0), (-16.0, 3.0)] {
            ops.push(Op::Circle(x, y, 0.7, rgba(40, 24, 10, 0.5)));
        }
        ops.push(Op::Stroke {
            path: vec![Cmd::M(-8.0, 0.0), Cmd::L(-11.0, 0.0)],
            width: 2.0,
            color,
            dash: None,
        });
    } else {
        ops.push(tape(-6.0, 0.0, 12.0, 14.0, random.between(-10.0, 10.0)));
    }
    EdgeItem::sideways(ops, if stitched { 24.0 } else { 12.0 }, 36.0, 12.0)
}

fn ribbon(random: &mut Random) -> EdgeItem {
    let color = pick_color(random, &RIBBON_COLORS);
    // 1× to 2× as wide.
    let half = 6.0 * random.between(1.0, 2.0);
    let notch = half * 2.0;
    let body = polygon(&[
        (-6.0, -half),
        (56.0 - notch, -half),
        (56.0, 0.0),
        (56.0 - notch, half),
        (-6.0, half),
    ]);
    let ops = vec![
        Op::Shadow(body.clone()),
        Op::Fill(body, color),
        Op::Stroke {
            path: vec![Cmd::M(-6.0, -half / 3.0), Cmd::L(56.0 - notch, -half / 3.0)],
            width: half / 3.0,
            color: rgba(255, 255, 255, 0.15),
            dash: None,
        },
    ];
    EdgeItem::sideways(ops, 6.0, 56.0, half * 2.0)
}

fn tag(random: &mut Random) -> EdgeItem {
    let body = polygon(&[
        (-8.0, -11.0),
        (30.0, -11.0),
        (38.0, -4.0),
        (38.0, 4.0),
        (30.0, 11.0),
        (-8.0, 11.0),
    ]);
    let mut inner = vec![
        Op::Shadow(body.clone()),
        Op::Fill(body, pick_color(random, &TAG_COLORS)),
        Op::Circle(31.0, 0.0, 2.6, hex(0x007A_5A30)),
        Op::Stroke {
            path: vec![Cmd::M(33.0, 0.0), Cmd::C(40.0, -6.0, 44.0, 4.0, 44.0, 8.0)],
            width: 1.3,
            color: hex(0x00B9_A27A),
            dash: None,
        },
    ];
    inner.extend(scribble(random, -2.0, 24.0, &[-4.0, 3.0]));
    EdgeItem::upright(
        vec![Op::Group(Xf::translate(-18.0, 0.0), inner)],
        Upright {
            width: 52.0,
            height: 24.0,
            on_page: 8.0,
            tape: 20.0,
        },
        random,
    )
}

/// The five landscapes of the 1930s stamps, on 26 × 28 at (−13, −14), with the color `c`.
#[expect(clippy::too_many_lines, reason = "the data of five pictures")]
fn landscape(which: usize, c: Rgba) -> Vec<Op> {
    let ground = |color: u32| Op::Fill(rect_path(-13.0, -14.0, 26.0, 28.0), hex(color));
    let line = |path: Vec<Cmd>, width: f32, color: Rgba| Op::Stroke {
        path,
        width,
        color,
        dash: None,
    };
    match which {
        0 => vec![
            ground(0x009C_C0D0),
            Op::Circle(6.0, -6.0, 3.5, hex(0x00F2_D27A)),
            Op::Fill(
                polygon(&[
                    (-13.0, 14.0),
                    (-6.0, -2.0),
                    (0.0, 8.0),
                    (5.0, 0.0),
                    (13.0, 14.0),
                ]),
                c,
            ),
            Op::Fill(
                polygon(&[(-8.0, 2.5), (-6.0, -2.0), (-4.0, 2.5)]),
                hex(0x00EF_E6D0),
            ),
            Op::Fill(
                polygon(&[(3.6, 2.4), (5.0, 0.0), (6.4, 2.4)]),
                hex(0x00EF_E6D0),
            ),
        ],
        1 => vec![
            ground(0x00CF_E0E6),
            Op::Fill(rect_path(-13.0, 4.0, 26.0, 10.0), c),
            Op::Fill(
                polygon(&[(-2.0, 3.0), (-2.0, -10.0), (5.0, 2.0)]),
                hex(0x00EF_E6D0),
            ),
            Op::Fill(
                polygon(&[(-3.0, -9.0), (-3.0, 3.0), (-8.0, 2.0)]),
                hex(0x00E1_C27A),
            ),
            Op::Fill(
                polygon(&[(-7.0, 4.0), (5.0, 4.0), (3.0, 6.0), (-5.0, 6.0)]),
                hex(0x003B_2A1A),
            ),
        ],
        2 => vec![
            ground(0x00F0_D9A0),
            Op::Circle(-6.0, -7.0, 3.0, hex(0x00D9_826B)),
            Op::Fill(rect_path(-13.0, 8.0, 26.0, 6.0), hex(0x00D8_B56A)),
            Op::Fill(polygon(&[(-10.0, 8.0), (-2.0, -4.0), (6.0, 8.0)]), c),
            Op::Fill(
                polygon(&[(3.0, 8.0), (8.0, 1.0), (13.0, 8.0)]),
                with_alpha(c, 0.8),
            ),
        ],
        3 => {
            let sand: Vec<(f32, f32)> = (0..24)
                .map(|step| {
                    #[expect(clippy::cast_precision_loss, reason = "a step from 0 to 23")]
                    let angle = step as f32 / 24.0 * TAU;
                    (angle.cos() * 8.0, 7.0 + angle.sin() * 2.5)
                })
                .collect();
            let mut ops = vec![
                ground(0x00CF_E0E6),
                Op::Fill(rect_path(-13.0, 6.0, 26.0, 8.0), hex(0x005B_7A8C)),
                Op::Fill(polygon(&sand), hex(0x00E1_C27A)),
                line(
                    vec![Cmd::M(0.0, 6.0), Cmd::Q(1.0, -2.0, -1.0, -8.0)],
                    1.6,
                    hex(0x006B_4A2A),
                ),
            ];
            for (cx, cy, x, y) in [
                (-7.0, -9.0, -9.0, -5.0),
                (5.0, -10.0, 7.0, -5.0),
                (-4.0, -13.0, -8.0, -12.0),
                (3.0, -13.0, 6.0, -12.0),
            ] {
                ops.push(line(vec![Cmd::M(-1.0, -8.0), Cmd::Q(cx, cy, x, y)], 1.8, c));
            }
            ops
        }
        _ => vec![
            ground(0x00D8_E4E8),
            Op::Fill(
                vec![
                    Cmd::M(-13.0, 14.0),
                    Cmd::L(-13.0, 8.0),
                    Cmd::Q(-6.0, 5.0, 0.0, 8.0),
                    Cmd::Q(6.0, 11.0, 13.0, 8.0),
                    Cmd::L(13.0, 14.0),
                    Cmd::Z,
                ],
                hex(0x005B_7A8C),
            ),
            Op::Fill(
                polygon(&[(-3.0, 8.0), (-2.0, -8.0), (2.0, -8.0), (3.0, 8.0)]),
                hex(0x00EF_E6D0),
            ),
            Op::Fill(
                polygon(&[(-2.6, -2.0), (2.6, -2.0), (2.8, 1.0), (-2.8, 1.0)]),
                c,
            ),
            Op::Fill(rect_path(-2.5, -11.0, 5.0, 3.0), hex(0x00F2_D27A)),
            Op::Fill(polygon(&[(-3.0, -11.0), (0.0, -13.5), (3.0, -11.0)]), c),
        ],
    }
}

/// A shape of a stamp picture: a triangle, a square, a circle or a pentagon.
fn stamp_shape(which: usize, c: Rgba) -> Op {
    match which {
        0 => Op::Fill(polygon(&[(0.0, -8.0), (8.0, 7.0), (-8.0, 7.0)]), c),
        1 => Op::Fill(rect_path(-6.5, -6.5, 13.0, 13.0), c),
        2 => Op::Circle(0.0, 0.0, 7.5, c),
        _ => {
            let points: Vec<(f32, f32)> = (0..5)
                .map(|corner| {
                    #[expect(clippy::cast_precision_loss, reason = "a corner from 0 to 4")]
                    let angle = -PI / 2.0 + corner as f32 * TAU / 5.0;
                    (angle.cos() * 8.0, angle.sin() * 8.0)
                })
                .collect();
            Op::Fill(polygon(&points), c)
        }
    }
}

fn postage(random: &mut Random) -> EdgeItem {
    let body = rect_path(-17.0, -18.0, 34.0, 36.0);
    let mut ops = vec![Op::Glued(body.clone()), Op::Fill(body, hex(0x00EF_E6D0))];
    for hole in 0..9_u8 {
        let y = -16.0 + f32::from(hole) * 4.0;
        ops.push(Op::Circle(-17.0, y, 1.3, hex(0x00E9_DCB8)));
        ops.push(Op::Circle(17.0, y, 1.3, hex(0x003B_2A1A)));
    }
    if random.next() < 0.5 {
        let which = random.below(5);
        ops.extend(landscape(which, pick_color(random, &STAMP_COLORS)));
    } else {
        ops.push(Op::Fill(
            rect_path(-13.0, -14.0, 26.0, 28.0),
            pick_color(random, &STAMP_COLORS),
        ));
        let turn = random.between(-15.0, 15.0);
        let which = random.below(4);
        let color = pick_color(random, &SHAPE_COLORS);
        ops.push(Op::Group(
            Xf::translate(0.0, 1.0).then(Xf::rotate(turn)),
            vec![stamp_shape(which, color)],
        ));
    }
    ops.push(Op::Stroke {
        path: rect_path(-13.0, -14.0, 26.0, 28.0),
        width: 0.6,
        color: rgba(40, 30, 20, 0.35),
        dash: None,
    });
    ops.push(Op::Text {
        x: -10.0,
        y: -13.5,
        size: 5.0,
        role: FontRole::Paper,
        text: choose(random, &STAMP_VALUES).to_owned(),
        color: hex(0x00EF_E6D0),
    });
    EdgeItem::upright(
        ops,
        Upright {
            width: 34.0,
            height: 36.0,
            on_page: 12.0,
            tape: 0.0,
        },
        random,
    )
}

fn paper_clip(random: &mut Random) -> EdgeItem {
    let color = pick_color(random, &CLIP_COLORS);
    let mut wire = vec![Cmd::M(-12.0, -5.0), Cmd::L(18.0, -5.0)];
    wire.extend(arc(18.0, 0.0, 5.0, -90.0, 90.0));
    wire.push(Cmd::L(-14.0, 5.0));
    wire.extend(arc(-14.0, 1.5, 3.5, 90.0, 270.0));
    wire.push(Cmd::M(-14.0, -2.5));
    wire.push(Cmd::L(14.0, -2.5));
    wire.extend(arc(14.0, 0.0, 2.5, -90.0, 90.0));
    wire.push(Cmd::L(-10.0, 2.5));
    wire.extend(arc(-10.0, 0.5, 2.0, 90.0, 270.0));
    wire.push(Cmd::L(10.0, -1.5));
    let ops = vec![Op::Group(
        Xf::translate(4.0, 0.0),
        vec![
            Op::Group(
                Xf::translate(0.0, 1.5),
                vec![Op::Stroke {
                    path: wire.clone(),
                    width: 1.6,
                    color: rgba(0, 0, 0, 0.25),
                    dash: None,
                }],
            ),
            Op::Stroke {
                path: wire.clone(),
                width: 1.6,
                color,
                dash: None,
            },
            Op::Stroke {
                path: wire,
                width: 0.5,
                color: rgba(255, 255, 255, 0.35),
                dash: None,
            },
        ],
    )];
    EdgeItem::sideways(ops, 16.0, 28.0, 12.0)
}

fn telegram(random: &mut Random) -> EdgeItem {
    let body = rect_path(-10.0, -6.0, 50.0, 12.0);
    let mut ops = vec![Op::Shadow(body.clone()), Op::Fill(body, hex(0x00E9_D98A))];
    // The dashes "3 1 2 1 4 1" of the strip.
    let mut x = -6.0;
    'strip: loop {
        for (on, off) in [(3.0, 1.0), (2.0, 1.0), (4.0, 1.0)] {
            let end = f32::min(x + on, 34.0);
            ops.push(Op::Fill(
                rect_path(x, -1.2, end - x, 2.4),
                rgba(40, 40, 40, 0.55),
            ));
            x = end + off;
            if x >= 34.0 {
                break 'strip;
            }
        }
    }
    ops.push(tape(-10.0, 0.0, 12.0, 16.0, random.between(-10.0, 10.0)));
    EdgeItem::sideways(ops, 16.0, 40.0, 14.0)
}

fn edge_item(
    kind: Kind,
    random: &mut Random,
    measure: &dyn TextMeasure,
    frame: &Frame,
) -> EdgeItem {
    match kind {
        Kind::Ticket => ticket(random, measure, frame),
        Kind::Note => note(random),
        Kind::Thread => thread(random),
        Kind::Ribbon => ribbon(random),
        Kind::Tag => tag(random),
        Kind::Postage => postage(random),
        Kind::Clip => paper_clip(random),
        _ => telegram(random),
    }
}

/// An edge of a page: a point on it, the direction along it, its length and the outward
/// normal.
struct Edge {
    from: (f32, f32),
    along: (f32, f32),
    length: f32,
    normal: (f32, f32),
}

/// The edges of the book pages: the top and bottom edges of both pages and their outer
/// edges.
fn edges_of(pages: &[RectF], bottom: bool) -> Vec<Edge> {
    let mut edges = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let (x, y, width, height) = (page.x, page.y, page.width, page.height);
        edges.push(Edge {
            from: (x, y),
            along: (1.0, 0.0),
            length: width,
            normal: (0.0, -1.0),
        });
        if bottom {
            edges.push(Edge {
                from: (x, y + height),
                along: (1.0, 0.0),
                length: width,
                normal: (0.0, 1.0),
            });
        }
        if index + 1 == pages.len() {
            edges.push(Edge {
                from: (x + width, y),
                along: (0.0, 1.0),
                length: height,
                normal: (1.0, 0.0),
            });
        }
        if index == 0 {
            edges.push(Edge {
                from: (x, y),
                along: (0.0, 1.0),
                length: height,
                normal: (-1.0, 0.0),
            });
        }
    }
    edges
}

/// Places `item` on a free place of an edge; gives its transform and steps.
fn place_edge(item: &EdgeItem, space: &mut Space, random: &mut Random) -> Option<(Xf, Vec<Op>)> {
    let edges = edges_of(&space.pages, !space.open_sides);
    for _ in 0..300 {
        let edge = &edges[random.below(edges.len())];
        let at = random.between(24.0, edge.length - 24.0);
        let turn = random.between(-EDGE_TURN, EDGE_TURN);
        let point = (
            edge.from.0 + edge.along.0 * at,
            edge.from.1 + edge.along.1 * at,
        );
        let base = edge.normal.1.atan2(edge.normal.0).to_degrees();
        let (ops, parts) = item.in_frame(edge.normal);
        let xf = Xf::translate(point.0, point.1).then(Xf::rotate(base + turn));
        let mut cells = Vec::new();
        let free = parts.iter().all(|&[x0, x1, y0, y1]| {
            let mut x = x0 - 4.0;
            while x <= x1 + 4.0 {
                let mut y = y0 - 4.0;
                while y <= y1 + 4.0 {
                    let at = xf.apply(x, y);
                    if !space.free(at) {
                        return false;
                    }
                    cells.push(at);
                    y += 3.0;
                }
                x += 3.0;
            }
            true
        });
        if !free {
            continue;
        }
        // Other items keep 8 px away.
        for at in cells {
            space.block(RectF::new(at.x, at.y, 0.0, 0.0), 8.0);
        }
        return Some((xf, ops));
    }
    None
}

// ---------------------------------------------------------------------------------------
// Liquid marks.

const COFFEE: Rgba = Rgba::rgb(120, 72, 28);
const INK: Rgba = Rgba::rgb(24, 28, 62);
const WINE: Rgba = Rgba::rgb(112, 30, 56);
const TEA: Rgba = Rgba::rgb(160, 108, 48);
const WATER: Rgba = Rgba::rgb(128, 108, 78);

/// A closed wobbly outline: the radius at an angle is a sum of a few waves.
struct Wobble {
    radius: f32,
    waves: Vec<(f32, f32, f32)>,
}

impl Wobble {
    fn new(random: &mut Random, radius: f32, amount: f32, from: u8, to: u8) -> Self {
        let waves = (from..=to)
            .enumerate()
            .map(|(index, wave)| {
                #[expect(clippy::cast_precision_loss, reason = "an index below 10")]
                let fall = 1.0 + index as f32 * 0.4;
                (
                    f32::from(wave),
                    random.between(0.0, amount) / fall,
                    random.between(0.0, TAU),
                )
            })
            .collect();
        Self { radius, waves }
    }

    fn at(&self, angle: f32) -> f32 {
        self.radius
            * (1.0
                + self
                    .waves
                    .iter()
                    .map(|&(wave, amount, phase)| amount * (wave * angle + phase).sin())
                    .sum::<f32>())
    }

    fn outline(&self, cx: f32, cy: f32, steps: u16) -> Vec<Cmd> {
        let points: Vec<(f32, f32)> = (0..steps)
            .map(|step| {
                let angle = f32::from(step) / f32::from(steps) * TAU;
                let reach = self.at(angle);
                (cx + angle.cos() * reach, cy + angle.sin() * reach)
            })
            .collect();
        polygon(&points)
    }
}

/// A ring: the band between two outlines, its width changes around it; `gap` leaves out a
/// part of the turn.
fn ring(random: &mut Random, radius: f32, width: f32, color: Rgba, gap: f32) -> Op {
    let center = Wobble::new(random, radius, 0.035, 2, 6);
    let thick = Wobble::new(random, width, 0.45, 1, 4);
    let start = random.between(0.0, TAU);
    let steps: u16 = 96;
    let mut outer = Vec::new();
    let mut inner = Vec::new();
    for step in 0..=steps {
        let part = f32::from(step) / f32::from(steps);
        if gap > 0.0 && part > 1.0 - gap {
            break;
        }
        let angle = start + part * TAU;
        let (middle, half) = (center.at(angle), thick.at(angle).max(0.4) / 2.0);
        outer.push((angle.cos() * (middle + half), angle.sin() * (middle + half)));
        inner.push((angle.cos() * (middle - half), angle.sin() * (middle - half)));
    }
    inner.reverse();
    outer.extend(inner);
    Op::Fill(polygon(&outer), color)
}

fn drop(
    random: &mut Random,
    x: f32,
    y: f32,
    radius: f32,
    color: Rgba,
    fill: f32,
    rim: f32,
) -> [Op; 2] {
    let outline = Wobble::new(random, radius, 0.12, 2, 5).outline(x, y, 36);
    [
        Op::Fill(outline.clone(), with_alpha(color, fill)),
        Op::Stroke {
            path: outline,
            width: (radius * 0.12).max(0.6),
            color: with_alpha(color, rim),
            dash: None,
        },
    ]
}

/// A liquid mark centered on (0, 0), and its radius.
fn liquid(kind: Kind, random: &mut Random) -> (Vec<Op>, f32) {
    match kind {
        Kind::Coffee => coffee(random),
        Kind::CoffeeTwice => coffee_twice(random),
        Kind::Drops => drops(random),
        Kind::Water => water(random),
        Kind::Wine => wine(random),
        Kind::Tea => tea(random),
        Kind::Ink => ink(random),
        _ => pen(random),
    }
}

/// A coffee ring with a faint pool.
fn coffee(random: &mut Random) -> (Vec<Op>, f32) {
    let radius = random.between(30.0, 42.0);
    let pool = Wobble::new(random, radius * 0.94, 0.03, 2, 6).outline(0.0, 0.0, 72);
    let pool_alpha = random.between(0.04, 0.09);
    let (width, alpha) = (random.between(2.4, 4.0), random.between(0.26, 0.36));
    let gap = if random.next() < 0.3 {
        random.between(0.05, 0.2)
    } else {
        0.0
    };
    let rim = ring(random, radius, width, with_alpha(COFFEE, alpha), gap);
    let (width, gap) = (random.between(1.0, 2.0), random.between(0.45, 0.7));
    let inner = ring(random, radius - 0.5, width, with_alpha(COFFEE, 0.16), gap);
    (
        vec![Op::Fill(pool, with_alpha(COFFEE, pool_alpha)), rim, inner],
        radius + 4.0,
    )
}

/// Two coffee rings: the cup set down twice.
fn coffee_twice(random: &mut Random) -> (Vec<Op>, f32) {
    let radius = random.between(28.0, 36.0);
    let angle = random.between(0.0, TAU);
    let apart = random.between(6.0, 14.0);
    let (dx, dy) = (angle.cos() * apart / 2.0, angle.sin() * apart / 2.0);
    let (width, alpha) = (random.between(2.2, 3.4), random.between(0.24, 0.32));
    let first = ring(random, radius, width, with_alpha(COFFEE, alpha), 0.0);
    let second_radius = radius * random.between(0.96, 1.04);
    let (width, alpha) = (random.between(1.6, 2.8), random.between(0.16, 0.24));
    let gap = if random.next() < 0.5 {
        random.between(0.1, 0.35)
    } else {
        0.0
    };
    let second = ring(random, second_radius, width, with_alpha(COFFEE, alpha), gap);
    (
        vec![
            Op::Group(Xf::translate(-dx, -dy), vec![first]),
            Op::Group(Xf::translate(dx, dy), vec![second]),
        ],
        radius + apart + 4.0,
    )
}

/// Coffee drops thrown one way.
fn drops(random: &mut Random) -> (Vec<Op>, f32) {
    let way = random.between(0.0, TAU);
    let main = random.between(4.0, 7.0);
    let mut ops = drop(random, 0.0, 0.0, main, COFFEE, 0.22, 0.36).to_vec();
    let mut reach = main;
    for _ in 0..3 + random.below(5) {
        let angle = way + random.between(-0.8, 0.8);
        let distance = random.between(main + 3.0, main + 22.0);
        let radius = random.between(1.2, 3.6) * (1.0 - distance / 40.0);
        ops.extend(drop(
            random,
            angle.cos() * distance,
            angle.sin() * distance,
            radius.max(0.8),
            COFFEE,
            0.24,
            0.38,
        ));
        reach = reach.max(distance + radius);
    }
    (ops, reach + 3.0)
}

/// Water drops.
fn water(random: &mut Random) -> (Vec<Op>, f32) {
    let mut ops = Vec::new();
    let mut reach: f32 = 0.0;
    for index in 0..2 + random.below(4) {
        let radius = if index == 0 {
            random.between(8.0, 13.0)
        } else {
            random.between(3.0, 7.0)
        };
        let angle = random.between(0.0, TAU);
        let distance = if index == 0 {
            0.0
        } else {
            random.between(14.0, 24.0)
        };
        ops.extend(drop(
            random,
            angle.cos() * distance,
            angle.sin() * distance,
            radius,
            WATER,
            0.09,
            0.26,
        ));
        reach = reach.max(distance + radius);
    }
    (ops, reach + 3.0)
}

/// A wine ring with a few drips.
fn wine(random: &mut Random) -> (Vec<Op>, f32) {
    let radius = random.between(26.0, 34.0);
    let (width, alpha) = (random.between(1.8, 2.8), random.between(0.24, 0.32));
    let gap = if random.next() < 0.6 {
        random.between(0.1, 0.4)
    } else {
        0.0
    };
    let mut ops = vec![ring(random, radius, width, with_alpha(WINE, alpha), gap)];
    for _ in 0..random.below(3) {
        let angle = random.between(0.0, TAU);
        let distance = radius + random.between(3.0, 9.0);
        let size = random.between(1.4, 3.2);
        ops.extend(drop(
            random,
            angle.cos() * distance,
            angle.sin() * distance,
            size,
            WINE,
            0.28,
            0.36,
        ));
    }
    (ops, radius + 14.0)
}

/// A tea wash.
fn tea(random: &mut Random) -> (Vec<Op>, f32) {
    let radius = random.between(30.0, 44.0);
    let (sx, sy) = (random.between(0.7, 1.0), random.between(0.55, 0.8));
    let outline = Wobble::new(random, radius, 0.14, 2, 9).outline(0.0, 0.0, 72);
    let (fill, rim, width) = (
        random.between(0.08, 0.12),
        random.between(0.2, 0.28),
        random.between(1.2, 2.0),
    );
    (
        vec![Op::Group(
            Xf::scale(sx, sy),
            vec![
                Op::Fill(outline.clone(), with_alpha(TEA, fill)),
                Op::Stroke {
                    path: outline,
                    width,
                    color: with_alpha(TEA, rim),
                    dash: None,
                },
            ],
        )],
        radius * 1.2,
    )
}

/// Ink dragged over the page: a small pool and a few streaks that get thinner.
fn ink(random: &mut Random) -> (Vec<Op>, f32) {
    let radius = random.between(2.5, 4.5);
    let way = random.between(0.0, TAU);
    let length = random.between(22.0, 40.0);
    let pool = Wobble::new(random, radius, 0.25, 2, 6).outline(0.0, 0.0, 72);
    let mut ops = vec![Op::Fill(pool, with_alpha(INK, random.between(0.5, 0.6)))];
    let streaks = 3 + random.below(3);
    let bend = random.between(-6.0, 6.0);
    let (cos, sin) = (way.cos(), way.sin());
    for index in 0..streaks {
        #[expect(clippy::cast_precision_loss, reason = "a count below 6")]
        let off = (index as f32 - (streaks - 1) as f32 / 2.0) * radius * 0.55;
        let long = length * random.between(0.55, 1.0);
        let steps: u8 = 14;
        let mut left = Vec::new();
        let mut right = Vec::new();
        for step in 0..=steps {
            let part = f32::from(step) / f32::from(steps);
            let (along, side) = (part * long, off * (1.0 - part * 0.3) + bend * part * part);
            let half = (radius * 0.5 * (1.0 - part).powf(1.3) * random.between(0.7, 1.1)).max(0.15);
            let (px, py) = (cos * along - sin * side, sin * along + cos * side);
            left.push((px - sin * half, py + cos * half));
            right.push((px + sin * half, py - cos * half));
        }
        right.reverse();
        left.extend(right);
        ops.push(Op::Fill(
            polygon(&left),
            with_alpha(INK, random.between(0.32, 0.5)),
        ));
    }
    for _ in 0..random.below(3) {
        let angle = way + PI + random.between(-0.6, 0.6);
        let distance = random.between(radius + 2.0, radius + 7.0);
        let size = random.between(0.5, 1.1);
        ops.push(Op::Circle(
            angle.cos() * distance,
            angle.sin() * distance,
            size,
            with_alpha(INK, 0.5),
        ));
    }
    // Centered on the middle of the drag.
    let (mx, my) = (cos * length / 2.0, sin * length / 2.0);
    (
        vec![Op::Group(Xf::translate(-mx, -my), ops)],
        length / 2.0 + radius + 8.0,
    )
}

/// Small connected loops, as when one tries a nib, then a short tail.
fn pen(random: &mut Random) -> (Vec<Op>, f32) {
    let loops = 3 + random.below(4);
    let (radius, step, tilt) = (
        random.between(2.5, 4.0),
        random.between(3.0, 4.5),
        random.between(-0.4, 0.4),
    );
    #[expect(clippy::cast_precision_loss, reason = "a count below 7")]
    let span = loops as f32 * step;
    let mut x = -span / 2.0;
    let mut path = Vec::new();
    for index in 0..loops {
        for part in 0..=12_u8 {
            let angle = PI / 2.0 + f32::from(part) / 12.0 * TAU;
            #[expect(clippy::cast_precision_loss, reason = "a count below 7")]
            let lift = index as f32 * step * tilt;
            let px = x
                + f32::from(part) / 12.0 * step
                + angle.cos() * radius * random.between(0.85, 1.1);
            let py = -angle.sin() * radius * random.between(0.85, 1.1) + lift;
            path.push(if path.is_empty() {
                Cmd::M(px, py)
            } else {
                Cmd::L(px, py)
            });
        }
        x += step;
    }
    if let Some(&Cmd::L(end_x, end_y)) = path.last() {
        let (cx, cy) = (random.between(4.0, 8.0), random.between(-3.0, 3.0));
        let (tx, ty) = (random.between(8.0, 14.0), random.between(-2.0, 2.0));
        path.push(Cmd::Q(end_x + cx, end_y + cy, end_x + tx, end_y + ty));
    }
    let (alpha, width) = (random.between(0.5, 0.65), random.between(0.7, 1.1));
    let mut ops = vec![Op::Stroke {
        path,
        width,
        color: with_alpha(INK, alpha),
        dash: None,
    }];
    if random.next() < 0.6 {
        let (dx, dy, size) = (
            random.between(8.0, 16.0),
            random.between(-4.0, 4.0),
            random.between(0.8, 1.5),
        );
        ops.push(Op::Circle(x + dx, dy, size, with_alpha(INK, 0.6)));
    }
    (ops, span / 2.0 + 20.0)
}

/// A placed liquid mark: its page, its center, its radius with the room, and its kind.
struct Mark {
    page: usize,
    center: PointF,
    reach: f32,
    kind: Kind,
}

/// Places a mark of `reach` on a free place of a page that has fewer than
/// [`MAX_MARKS_A_PAGE`] marks.
fn place_mark(
    kind: Kind,
    reach: f32,
    space: &Space,
    marks: &[Mark],
    random: &mut Random,
) -> Option<(usize, PointF)> {
    let reach = reach + MARK_CLEAR;
    let pages = space.pages.len();
    let first = random.below(pages);
    for page in (0..pages).map(|step| (first + step) % pages) {
        if marks.iter().filter(|mark| mark.page == page).count() >= MAX_MARKS_A_PAGE {
            continue;
        }
        let rect = space.pages[page];
        if rect.width < reach * 2.0 || rect.height < reach * 2.0 {
            continue;
        }
        for _ in 0..600 {
            let center = PointF::new(
                rect.x + random.between(reach, rect.width - reach),
                rect.y + random.between(reach, rect.height - reach),
            );
            // Marks of other kinds keep their room; marks of one kind can touch.
            let near = marks.iter().any(|mark| {
                let room = if mark.kind == kind { 0.0 } else { MARK_ROOM };
                let distance = (mark.center.x - center.x).hypot(mark.center.y - center.y);
                distance < mark.reach + reach + room
            });
            if near {
                continue;
            }
            let free = (0..24_u8).all(|turn| {
                let angle = f32::from(turn) / 24.0 * TAU;
                [0.0, 0.35, 0.7, 1.0].iter().all(|part| {
                    let at = PointF::new(
                        center.x + angle.cos() * reach * part,
                        center.y + angle.sin() * reach * part,
                    );
                    contains(rect, at) && space.free(at)
                })
            });
            if free {
                return Some((page, center));
            }
        }
    }
    None
}

/// The drawn decorations: the liquid marks of each page (under the page shading) and the
/// edge items (over the pages).
#[derive(Clone, Debug)]
pub struct Drawn {
    pub marks: Vec<Vec<DrawItem>>,
    pub edge: Vec<DrawItem>,
}

/// The geometry, the decorations and the free space of a spread: all that [`draw`] reads,
/// with the text widths. The space is a grid of cells, so a change of the content that
/// blocks no other cell (the focus ring of a place, under the details bubble) keeps the
/// decorations.
pub type KeptKey = (Frame, Decorations, Space);

/// The decorations of the last spreads that [`draw`] drew, most recent last: each move
/// of the focus builds the journal again, and the place search of the decorations was half
/// of the journal build.
#[derive(Clone, Debug, Default)]
pub struct Kept(Vec<(KeptKey, Drawn)>);

/// The most spreads that [`Kept`] keeps: more than the sections.
const KEPT: usize = 8;

impl Kept {
    /// The kept decorations of `key`, or those that `draw` gives for it, which it keeps.
    pub fn get_or_draw(&mut self, key: KeptKey, draw: impl FnOnce(&KeptKey) -> Drawn) -> Drawn {
        if let Some(at) = self.0.iter().position(|(kept, _)| *kept == key) {
            let entry = self.0.remove(at);
            let drawn = entry.1.clone();
            self.0.push(entry);
            return drawn;
        }
        let drawn = draw(&key);
        if self.0.len() >= KEPT {
            self.0.remove(0);
        }
        self.0.push((key, drawn.clone()));
        drawn
    }

    /// The count of kept spreads, and the edge items of the most recent one.
    #[cfg(test)]
    pub(super) fn last(&self) -> (usize, Vec<DrawItem>) {
        let edge = self.0.last().map(|(_, drawn)| drawn.edge.clone());
        (self.0.len(), edge.unwrap_or_default())
    }

    /// The most recent kept decorations of the spread, whatever their blocked rects.
    #[must_use]
    pub fn any_of(
        &self,
        frame: &Frame,
        decorations: &Decorations,
        open_sides: bool,
    ) -> Option<Drawn> {
        self.0
            .iter()
            .rev()
            .find(|((kept_frame, kept, space), _)| {
                kept_frame == frame && kept == decorations && space.open_sides == open_sides
            })
            .map(|(_, drawn)| drawn.clone())
    }
}

/// Places and draws the decorations of a spread in `space`.
#[must_use]
pub fn draw(
    frame: &Frame,
    decorations: &Decorations,
    mut space: Space,
    measure: &dyn TextMeasure,
) -> Drawn {
    let mut drawn = Drawn {
        marks: vec![Vec::new(); space.pages.len()],
        edge: Vec::new(),
    };
    let kinds: Vec<(u32, Kind)> = (0..).zip(decorations.kinds()).collect();
    // Edge items first: the marks keep clear of them.
    for &(index, kind) in kinds.iter().filter(|(_, kind)| !kind.is_liquid()) {
        let mut shape = Random(part_seed(decorations.seed, index));
        let mut place = Random(part_seed(decorations.seed, 100 + index));
        let item = edge_item(kind, &mut shape, measure, frame);
        if let Some((xf, ops)) = place_edge(&item, &mut space, &mut place) {
            let mut painter = Painter {
                frame,
                out: Vec::new(),
                key: 0x10 + kind.index() as u64,
            };
            painter.draw(&xf, &ops);
            drawn.edge.extend(painter.out);
        }
    }
    let mut marks = Vec::new();
    for &(index, kind) in kinds.iter().filter(|(_, kind)| kind.is_liquid()) {
        let mut shape = Random(part_seed(decorations.seed, index));
        let mut place = Random(part_seed(decorations.seed, 100 + index));
        let (ops, radius) = liquid(kind, &mut shape);
        let scale = place.between(0.85, 1.1);
        let turn = place.between(0.0, 360.0);
        let reach = radius * scale;
        if let Some((page, center)) = place_mark(kind, reach, &space, &marks, &mut place) {
            let xf = Xf::translate(center.x, center.y)
                .then(Xf::rotate(turn))
                .then(Xf::scale(scale, scale));
            let mut painter = Painter {
                frame,
                out: Vec::new(),
                key: 0x30 + kind.index() as u64,
            };
            painter.draw(&xf, &ops);
            drawn.marks[page].extend(painter.out);
            marks.push(Mark {
                page,
                center,
                reach: reach + MARK_CLEAR,
                kind,
            });
        }
    }
    drawn
}
