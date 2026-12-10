//! SVG path data (`d`) to [`PathCmd`]s, with an affine transform. The icons keep the path
//! strings of the JS UI, so the numbers stay equal to the source. Arcs become cubic curves.

use std::f64::consts::{FRAC_PI_2, TAU};

use da_ui_model::{PathCmd, PointF};

/// An affine transform: `x' = a x + c y + e`, `y' = b x + d y + f` (the SVG `matrix`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Affine {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub fn translate(x: f64, y: f64) -> Self {
        Self {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }

    pub fn scale(x: f64, y: f64) -> Self {
        Self {
            a: x,
            d: y,
            ..Self::IDENTITY
        }
    }

    /// The SVG `rotate(deg cx cy)`.
    pub fn rotate_about(deg: f64, cx: f64, cy: f64) -> Self {
        let (sin, cos) = deg.to_radians().sin_cos();
        let rotate = Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        };
        Self::translate(cx, cy)
            .then(rotate)
            .then(Self::translate(-cx, -cy))
    }

    /// `self` after `inner`: the point goes through `inner` first, as in nested SVG groups.
    pub fn then(self, inner: Self) -> Self {
        Self {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "scene coordinates are f32; icon coordinates are small"
    )]
    pub fn point(&self, x: f64, y: f64) -> PointF {
        let (x, y) = self.apply(x, y);
        PointF::new(x as f32, y as f32)
    }

    /// The length factor of the transform, for stroke widths.
    pub fn length_scale(&self) -> f64 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    /// True if the transform has no rotation, skew or mirror, so a circle stays an
    /// axis-aligned ellipse.
    pub fn keeps_axes(&self) -> bool {
        self.b == 0.0 && self.c == 0.0 && self.a > 0.0 && self.d > 0.0
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one match over the SVG path commands"
)]
/// The commands of the SVG path data `d`, through `transform`. Commands this parser does
/// not know (`T`, `t`) and the rest of the data after them are skipped.
pub fn parse(d: &str, transform: &Affine) -> Vec<PathCmd> {
    let mut out = Vec::new();
    let mut tokens = Tokens { rest: d };
    let mut command = None;
    let (mut x, mut y) = (0.0_f64, 0.0_f64);
    let (mut start_x, mut start_y) = (0.0_f64, 0.0_f64);
    let mut last_cubic_control: Option<(f64, f64)> = None;
    let point = |x: f64, y: f64| transform.point(x, y);
    while let Some(next) = tokens.peek() {
        let letter = match next {
            Next::Command(letter) => {
                tokens.skip_command();
                command = Some(letter);
                letter
            }
            Next::Number => match command {
                Some('M') => 'L',
                Some('m') => 'l',
                Some(letter) if !letter.eq_ignore_ascii_case(&'z') => letter,
                _ => return out,
            },
        };
        let relative = letter.is_ascii_lowercase();
        let (base_x, base_y) = if relative { (x, y) } else { (0.0, 0.0) };
        let mut numbers =
            |count: usize| -> Option<Vec<f64>> { (0..count).map(|_| tokens.number()).collect() };
        let mut next_cubic_control = None;
        match letter.to_ascii_uppercase() {
            'M' => {
                let Some(n) = numbers(2) else { return out };
                (x, y) = (base_x + n[0], base_y + n[1]);
                (start_x, start_y) = (x, y);
                out.push(PathCmd::MoveTo(point(x, y)));
            }
            'L' => {
                let Some(n) = numbers(2) else { return out };
                (x, y) = (base_x + n[0], base_y + n[1]);
                out.push(PathCmd::LineTo(point(x, y)));
            }
            'H' => {
                let Some(n) = numbers(1) else { return out };
                x = base_x + n[0];
                out.push(PathCmd::LineTo(point(x, y)));
            }
            'V' => {
                let Some(n) = numbers(1) else { return out };
                y = base_y + n[0];
                out.push(PathCmd::LineTo(point(x, y)));
            }
            'C' | 'S' => {
                let smooth = letter.eq_ignore_ascii_case(&'s');
                let Some(n) = numbers(if smooth { 4 } else { 6 }) else {
                    return out;
                };
                let control1 = if smooth {
                    last_cubic_control.map_or((x, y), |(cx, cy)| (2.0 * x - cx, 2.0 * y - cy))
                } else {
                    (base_x + n[0], base_y + n[1])
                };
                let rest = if smooth { &n[..] } else { &n[2..] };
                let control2 = (base_x + rest[0], base_y + rest[1]);
                (x, y) = (base_x + rest[2], base_y + rest[3]);
                out.push(PathCmd::CubicTo {
                    control1: point(control1.0, control1.1),
                    control2: point(control2.0, control2.1),
                    to: point(x, y),
                });
                next_cubic_control = Some(control2);
            }
            'Q' => {
                let Some(n) = numbers(4) else { return out };
                let control = (base_x + n[0], base_y + n[1]);
                (x, y) = (base_x + n[2], base_y + n[3]);
                out.push(PathCmd::QuadTo {
                    control: point(control.0, control.1),
                    to: point(x, y),
                });
            }
            'A' => {
                let Some(n) = numbers(7) else { return out };
                let to = (base_x + n[5], base_y + n[6]);
                let arc = Arc {
                    from: (x, y),
                    radii: (n[0], n[1]),
                    rotation_deg: n[2],
                    large: n[3] != 0.0,
                    sweep: n[4] != 0.0,
                    to,
                };
                for [c1, c2, end] in arc.cubics() {
                    out.push(PathCmd::CubicTo {
                        control1: point(c1.0, c1.1),
                        control2: point(c2.0, c2.1),
                        to: point(end.0, end.1),
                    });
                }
                (x, y) = to;
            }
            'Z' => {
                (x, y) = (start_x, start_y);
                out.push(PathCmd::Close);
            }
            _ => return out,
        }
        last_cubic_control = next_cubic_control;
    }
    out
}

/// What comes next in the path data. A number after the numbers of a command repeats the
/// command.
#[derive(Clone, Copy)]
enum Next {
    Command(char),
    Number,
}

struct Tokens<'a> {
    rest: &'a str,
}

impl Tokens<'_> {
    fn skip_separators(&mut self) {
        self.rest = self
            .rest
            .trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
    }

    fn peek(&mut self) -> Option<Next> {
        self.skip_separators();
        let first = self.rest.chars().next()?;
        Some(if first.is_ascii_alphabetic() {
            Next::Command(first)
        } else {
            Next::Number
        })
    }

    fn skip_command(&mut self) {
        self.rest = &self.rest[1..];
    }

    fn number(&mut self) -> Option<f64> {
        self.skip_separators();
        let bytes = self.rest.as_bytes();
        let mut end = 0;
        if matches!(bytes.first(), Some(b'+' | b'-')) {
            end += 1;
        }
        let mut dot = false;
        while let Some(&byte) = bytes.get(end) {
            if byte.is_ascii_digit() {
                end += 1;
            } else if byte == b'.' && !dot {
                dot = true;
                end += 1;
            } else {
                break;
            }
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            let mut exponent = end + 1;
            if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
                exponent += 1;
            }
            if bytes.get(exponent).is_some_and(u8::is_ascii_digit) {
                end = exponent;
                while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                    end += 1;
                }
            }
        }
        let value = self.rest[..end].parse().ok()?;
        self.rest = &self.rest[end..];
        Some(value)
    }
}

/// An SVG elliptical arc in endpoint form (SVG 1.1, appendix F.6).
struct Arc {
    from: (f64, f64),
    radii: (f64, f64),
    rotation_deg: f64,
    large: bool,
    sweep: bool,
    to: (f64, f64),
}

type Cubic = [(f64, f64); 3];

impl Arc {
    /// The arc as cubic curves of at most 90° each. A line if a radius is 0.
    fn cubics(&self) -> Vec<Cubic> {
        let (x0, y0) = self.from;
        let (x1, y1) = self.to;
        if (x0 - x1).abs() < f64::EPSILON && (y0 - y1).abs() < f64::EPSILON {
            return Vec::new();
        }
        let (mut rx, mut ry) = (self.radii.0.abs(), self.radii.1.abs());
        if rx == 0.0 || ry == 0.0 {
            return vec![[self.from, self.to, self.to]];
        }
        let (sin, cos) = self.rotation_deg.to_radians().sin_cos();
        let (dx, dy) = ((x0 - x1) / 2.0, (y0 - y1) / 2.0);
        let x1p = cos * dx + sin * dy;
        let y1p = -sin * dx + cos * dy;
        let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
        if lambda > 1.0 {
            rx *= lambda.sqrt();
            ry *= lambda.sqrt();
        }
        let numerator = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
        let denominator = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
        let direction = if self.large == self.sweep { -1.0 } else { 1.0 };
        let coef = direction * (numerator / denominator).max(0.0).sqrt();
        let cxp = coef * rx * y1p / ry;
        let cyp = -coef * ry * x1p / rx;
        let cx = cos * cxp - sin * cyp + f64::midpoint(x0, x1);
        let cy = sin * cxp + cos * cyp + f64::midpoint(y0, y1);
        let start = ((y1p - cyp) / ry).atan2((x1p - cxp) / rx);
        let end = ((-y1p - cyp) / ry).atan2((-x1p - cxp) / rx);
        let mut delta = end - start;
        if self.sweep && delta < 0.0 {
            delta += TAU;
        } else if !self.sweep && delta > 0.0 {
            delta -= TAU;
        }
        let count = (delta.abs() / FRAC_PI_2 - 1e-9).ceil().max(1.0);
        let step = delta / count;
        let handle = 4.0 / 3.0 * (step / 4.0).tan();
        let on_ellipse = |ux: f64, uy: f64| {
            let (ex, ey) = (rx * ux, ry * uy);
            (cos * ex - sin * ey + cx, sin * ex + cos * ey + cy)
        };
        let mut cubics = Vec::new();
        let mut angle = start;
        let mut i = 0.0;
        while i < count {
            let next = angle + step;
            let (s0, c0) = angle.sin_cos();
            let (s1, c1) = next.sin_cos();
            let mut end_point = on_ellipse(c1, s1);
            if i + 1.0 >= count {
                end_point = self.to;
            }
            cubics.push([
                on_ellipse(c0 - handle * s0, s0 + handle * c0),
                on_ellipse(c1 + handle * s1, s1 - handle * c1),
                end_point,
            ]);
            angle = next;
            i += 1.0;
        }
        cubics
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn last_point(cmds: &[PathCmd]) -> PointF {
        match cmds.last() {
            Some(
                PathCmd::MoveTo(to)
                | PathCmd::LineTo(to)
                | PathCmd::QuadTo { to, .. }
                | PathCmd::CubicTo { to, .. },
            ) => *to,
            _ => PointF::default(),
        }
    }

    #[test]
    fn lines_and_relative_steps_and_implicit_line_tos() {
        let cmds = parse("M1 2H5V6L7-1.5l1 1 2,2Z", &Affine::IDENTITY);
        assert_eq!(
            cmds,
            vec![
                PathCmd::MoveTo(PointF::new(1.0, 2.0)),
                PathCmd::LineTo(PointF::new(5.0, 2.0)),
                PathCmd::LineTo(PointF::new(5.0, 6.0)),
                PathCmd::LineTo(PointF::new(7.0, -1.5)),
                PathCmd::LineTo(PointF::new(8.0, -0.5)),
                PathCmd::LineTo(PointF::new(10.0, 1.5)),
                PathCmd::Close,
            ]
        );
    }

    #[test]
    fn numbers_with_two_dots_split() {
        let cmds = parse("M.5.5L1.25.75", &Affine::IDENTITY);
        assert_eq!(last_point(&cmds), PointF::new(1.25, 0.75));
    }

    #[test]
    fn a_half_circle_arc_ends_at_its_end_point_and_passes_its_far_point() {
        let cmds = parse("M0 0A5 5 0 0 1 10 0", &Affine::IDENTITY);
        assert_eq!(cmds.len(), 3, "a move and two quarter curves");
        assert_eq!(last_point(&cmds), PointF::new(10.0, 0.0));
        let PathCmd::CubicTo { to, .. } = cmds[1] else {
            panic!("a curve")
        };
        assert!(
            (to.x - 5.0).abs() < 1e-4 && (to.y + 5.0).abs() < 1e-4,
            "{to:?}"
        );
    }

    #[test]
    fn transforms_compose_in_svg_group_order() {
        let t = Affine::translate(20.0, 0.0).then(Affine::scale(-1.0, 1.0));
        assert_eq!(t.apply(5.0, 3.0), (15.0, 3.0));
        let r = Affine::rotate_about(180.0, 10.0, 12.5);
        let (x, y) = r.apply(0.0, 0.0);
        assert!((x - 20.0).abs() < 1e-9 && (y - 25.0).abs() < 1e-9);
    }
}
