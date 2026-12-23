//! The Perlin turbulence function of `feTurbulence`, line for line from the C reference code
//! of SVG 1.1 (Second Edition), section 15.24 (see the module doc of [`super`]).

/// The SIMD type of [`Row::turbulence_lanes`] and its lane count.
type Lanes = wide::f64x2;
pub const LANES: usize = 2;

/// Whether the noise uses [`Row::channel_lanes`] in place of [`Row::channel`]: only on
/// tvOS. Both give the same bits. Measured on 2026-12-23 at the start of the app, the lanes
/// did about 12 % less noise work on the A8 of the Apple TV HD; on one core of an Apple
/// silicon Mac they were about 10 % slower than the scalar code, and four lanes were
/// about twice as slow.
pub const USE_LANES: bool = cfg!(target_os = "tvos");

/// The value of the attribute `type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TurbulenceType {
    /// `fractalNoise`: the sum of the octaves, aimed at -1 to 1.
    FractalNoise,
    /// `turbulence`: the sum of the absolute values of the octaves, aimed at 0 to 1.
    Turbulence,
}

/// The tile of `stitchTiles="stitch"`: the filter primitive subregion, in user space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StitchTile {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The attributes of one `feTurbulence` element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurbulenceParams {
    pub kind: TurbulenceType,
    /// `baseFrequency`: the X frequency, then the Y frequency.
    pub base_frequency: (f64, f64),
    pub num_octaves: u32,
    pub seed: f64,
    /// `Some` for `stitchTiles="stitch"`.
    pub stitch: Option<StitchTile>,
}

const RAND_M: i64 = 2_147_483_647;
const RAND_A: i64 = 16_807;
const RAND_Q: i64 = 127_773;
const RAND_R: i64 = 2_836;

const B_SIZE: usize = 0x100;
const B_SIZE_I64: i64 = 0x100;
const BM: i32 = 0xff;
const PERLIN_N: i32 = 0x1000;
const TABLE: usize = B_SIZE + B_SIZE + 2;

fn setup_seed(mut seed: i64) -> i64 {
    if seed <= 0 {
        seed = -(seed % (RAND_M - 1)) + 1;
    }
    if seed > RAND_M - 1 {
        seed = RAND_M - 1;
    }
    seed
}

/// The Park and Miller generator of the reference code.
fn random(seed: i64) -> i64 {
    let result = RAND_A * (seed % RAND_Q) - RAND_R * (seed / RAND_Q);
    if result <= 0 { result + RAND_M } else { result }
}

#[derive(Clone, Copy)]
struct StitchInfo {
    width: i32,
    height: i32,
    wrap_x: i32,
    wrap_y: i32,
}

/// The lattice and gradient tables of `init`, and the attributes after the stitch change.
#[derive(Clone)]
pub struct Turbulence {
    lattice_selector: [usize; TABLE],
    gradient: Vec<[[f64; 2]; TABLE]>,
    kind: TurbulenceType,
    base_frequency: (f64, f64),
    num_octaves: u32,
    stitch: Option<StitchInfo>,
}

impl Turbulence {
    /// Makes the tables for `params.seed` (`init` of the reference code) and changes the base
    /// frequencies for stitching (the start of `turbulence`).
    #[must_use]
    pub fn new(params: &TurbulenceParams) -> Self {
        let mut lattice_selector = [0; TABLE];
        let mut gradient = vec![[[0.0; 2]; TABLE]; 4];
        // The spec truncates the seed towards zero.
        #[allow(clippy::cast_possible_truncation)]
        let mut seed = setup_seed(params.seed.trunc() as i64);
        for channel in &mut gradient {
            for (i, entry) in channel.iter_mut().take(B_SIZE).enumerate() {
                lattice_selector[i] = i;
                for value in entry.iter_mut() {
                    seed = random(seed);
                    #[allow(clippy::cast_precision_loss)]
                    let numerator = ((seed % (2 * B_SIZE_I64)) - B_SIZE_I64) as f64;
                    #[allow(clippy::cast_precision_loss)]
                    let denominator = B_SIZE_I64 as f64;
                    *value = numerator / denominator;
                }
                let length = entry[0].hypot(entry[1]);
                // The reference code divides by zero here; this port keeps a zero vector.
                if length > 0.0 {
                    entry[0] /= length;
                    entry[1] /= length;
                }
            }
        }
        for i in (1..B_SIZE).rev() {
            let k = lattice_selector[i];
            seed = random(seed);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let j = (seed % B_SIZE_I64) as usize;
            lattice_selector[i] = lattice_selector[j];
            lattice_selector[j] = k;
        }
        for i in 0..B_SIZE + 2 {
            lattice_selector[B_SIZE + i] = lattice_selector[i];
            for channel in &mut gradient {
                channel[B_SIZE + i] = channel[i];
            }
        }

        let (mut fx, mut fy) = params.base_frequency;
        let stitch = params.stitch.map(|tile| {
            fx = stitch_frequency(fx, tile.width);
            fy = stitch_frequency(fy, tile.height);
            // `int(...)` of the reference code: a truncation towards zero.
            #[allow(clippy::cast_possible_truncation)]
            let width = (tile.width * fx + 0.5) as i32;
            #[allow(clippy::cast_possible_truncation)]
            let height = (tile.height * fy + 0.5) as i32;
            #[allow(clippy::cast_possible_truncation)]
            StitchInfo {
                width,
                height,
                wrap_x: (tile.x * fx + f64::from(PERLIN_N + width)) as i32,
                wrap_y: (tile.y * fy + f64::from(PERLIN_N + height)) as i32,
            }
        });
        Self {
            lattice_selector,
            gradient,
            kind: params.kind,
            base_frequency: (fx, fy),
            num_octaves: params.num_octaves,
            stitch,
        }
    }

    /// The parts of `turbulence` of the reference code that depend only on the y of the
    /// point (`y` in user space), for each octave: all pixels of a row share them.
    #[must_use]
    pub fn row(&self, y: f64) -> Row<'_> {
        let mut stitch = self.stitch;
        let mut vec_y = y * self.base_frequency.1;
        let octaves = (0..self.num_octaves)
            .map(|_| {
                let (mut by0, ry0) = lattice_point(vec_y);
                let mut by1 = by0 + 1;
                if let Some(stitch) = stitch.as_ref() {
                    if by0 >= stitch.wrap_y {
                        by0 -= stitch.height;
                    }
                    if by1 >= stitch.wrap_y {
                        by1 -= stitch.height;
                    }
                }
                let octave = RowOctave {
                    by0: lattice_index(by0),
                    by1: lattice_index(by1),
                    ry0,
                    ry1: ry0 - 1.0,
                    sy: s_curve(ry0),
                    stitch_x: stitch.map(|stitch| (stitch.width, stitch.wrap_x)),
                };
                vec_y *= 2.0;
                if let Some(stitch) = stitch.as_mut() {
                    stitch.width *= 2;
                    stitch.wrap_x = 2 * stitch.wrap_x - PERLIN_N;
                    stitch.height *= 2;
                    stitch.wrap_y = 2 * stitch.wrap_y - PERLIN_N;
                }
                octave
            })
            .collect();
        Row {
            turbulence: self,
            octaves,
        }
    }

    /// `turbulence` of the reference code for one channel (0 R, 1 G, 2 B, 3 A) at `point` in
    /// user space: the sum of the octaves, not clamped.
    #[must_use]
    pub fn turbulence(&self, channel: usize, point: [f64; 2]) -> f64 {
        self.row(point[1]).turbulence(channel, point[0])
    }

    /// The color value of one channel from 0 to 1, with the conversion formulas of the spec
    /// text, in the color space of `color-interpolation-filters`.
    #[must_use]
    pub fn channel(&self, channel: usize, point: [f64; 2]) -> f64 {
        self.row(point[1]).channel(channel, point[0])
    }
}

/// One row of [`Turbulence`] (see [`Turbulence::row`]).
pub struct Row<'a> {
    turbulence: &'a Turbulence,
    octaves: Vec<RowOctave>,
}

/// The y half of `noise2` of the reference code for one octave, and the x values of the
/// stitch at that octave.
struct RowOctave {
    by0: usize,
    by1: usize,
    ry0: f64,
    ry1: f64,
    sy: f64,
    /// The stitch width and `wrapX`.
    stitch_x: Option<(i32, i32)>,
}

impl Row<'_> {
    /// [`Turbulence::turbulence`] at the x `point_x` of this row.
    #[must_use]
    pub fn turbulence(&self, channel: usize, point_x: f64) -> f64 {
        let turbulence = self.turbulence;
        let selector = &turbulence.lattice_selector;
        let gradient = &turbulence.gradient[channel];
        let dot = |b: usize, rx: f64, ry: f64| rx * gradient[b][0] + ry * gradient[b][1];
        let mut sum = 0.0;
        let mut vec_x = point_x * turbulence.base_frequency.0;
        // `noise / ratio` of the reference code: `ratio` is a power of two, so a product with
        // its inverse gives the same value, and a product is faster than a division.
        let mut inverse_ratio = 1.0;
        for octave in &self.octaves {
            let (mut bx0, rx0) = lattice_point(vec_x);
            let mut bx1 = bx0 + 1;
            let rx1 = rx0 - 1.0;
            if let Some((width, wrap_x)) = octave.stitch_x {
                if bx0 >= wrap_x {
                    bx0 -= width;
                }
                if bx1 >= wrap_x {
                    bx1 -= width;
                }
            }
            let i = selector[lattice_index(bx0)];
            let j = selector[lattice_index(bx1)];
            let b00 = selector[i + octave.by0];
            let b10 = selector[j + octave.by0];
            let b01 = selector[i + octave.by1];
            let b11 = selector[j + octave.by1];
            let sx = s_curve(rx0);
            let a = lerp(sx, dot(b00, rx0, octave.ry0), dot(b10, rx1, octave.ry0));
            let b = lerp(sx, dot(b01, rx0, octave.ry1), dot(b11, rx1, octave.ry1));
            let noise = lerp(octave.sy, a, b);
            sum += match turbulence.kind {
                TurbulenceType::FractalNoise => noise * inverse_ratio,
                TurbulenceType::Turbulence => noise.abs() * inverse_ratio,
            };
            vec_x *= 2.0;
            inverse_ratio *= 0.5;
        }
        sum
    }

    /// [`Row::turbulence`] at [`LANES`] x of this row at once, in the lanes of SIMD registers. The steps are those of [`Row::turbulence`] in the same order, with no fused
    /// multiply-add, so each lane gives the same bits as [`Row::turbulence`].
    #[must_use]
    pub fn turbulence_lanes(&self, channel: usize, point_x: [f64; LANES]) -> [f64; LANES] {
        let turbulence = self.turbulence;
        let selector = &turbulence.lattice_selector;
        let gradient = &turbulence.gradient[channel];
        let one = Lanes::splat(1.0);
        let two = Lanes::splat(2.0);
        let three = Lanes::splat(3.0);
        let perlin_n = Lanes::splat(f64::from(PERLIN_N));
        let mut sum = Lanes::splat(0.0);
        let mut vec_x = Lanes::from_array(point_x) * Lanes::splat(turbulence.base_frequency.0);
        let mut inverse_ratio = 1.0;
        for octave in &self.octaves {
            let t = vec_x + perlin_n;
            let whole = t.trunc();
            let rx0 = t - whole;
            let rx1 = rx0 - one;
            // The x and y parts of the gradients of the corners 00, 10, 01 and 11, for each
            // lane.
            let mut corner_x = [[0.0; LANES]; 4];
            let mut corner_y = [[0.0; LANES]; 4];
            for (lane, &whole) in whole.to_array().iter().enumerate() {
                #[allow(clippy::cast_possible_truncation)]
                let mut bx0 = whole as i32;
                let mut bx1 = bx0 + 1;
                if let Some((width, wrap_x)) = octave.stitch_x {
                    if bx0 >= wrap_x {
                        bx0 -= width;
                    }
                    if bx1 >= wrap_x {
                        bx1 -= width;
                    }
                }
                let i = selector[lattice_index(bx0)];
                let j = selector[lattice_index(bx1)];
                let corner_indices = [
                    selector[i + octave.by0],
                    selector[j + octave.by0],
                    selector[i + octave.by1],
                    selector[j + octave.by1],
                ];
                for (corner, index) in corner_indices.into_iter().enumerate() {
                    corner_x[corner][lane] = gradient[index][0];
                    corner_y[corner][lane] = gradient[index][1];
                }
            }
            let gx = corner_x.map(Lanes::from_array);
            let gy = corner_y.map(Lanes::from_array);
            let ry0 = Lanes::splat(octave.ry0);
            let ry1 = Lanes::splat(octave.ry1);
            let sx = rx0 * rx0 * (three - two * rx0);
            let u00 = rx0 * gx[0] + ry0 * gy[0];
            let u10 = rx1 * gx[1] + ry0 * gy[1];
            let u01 = rx0 * gx[2] + ry1 * gy[2];
            let u11 = rx1 * gx[3] + ry1 * gy[3];
            let a = u00 + sx * (u10 - u00);
            let b = u01 + sx * (u11 - u01);
            let noise = a + Lanes::splat(octave.sy) * (b - a);
            let weight = Lanes::splat(inverse_ratio);
            sum += match turbulence.kind {
                TurbulenceType::FractalNoise => noise * weight,
                TurbulenceType::Turbulence => noise.abs() * weight,
            };
            vec_x *= two;
            inverse_ratio *= 0.5;
        }
        sum.to_array()
    }

    /// [`Row::channel`] at [`LANES`] x of this row at once (see [`Row::turbulence_lanes`]).
    #[must_use]
    pub fn channel_lanes(&self, channel: usize, point_x: [f64; LANES]) -> [f64; LANES] {
        self.turbulence_lanes(channel, point_x).map(|sum| {
            let value = match self.turbulence.kind {
                TurbulenceType::FractalNoise => f64::midpoint(sum, 1.0),
                TurbulenceType::Turbulence => sum,
            };
            value.clamp(0.0, 1.0)
        })
    }

    /// [`Turbulence::channel`] at the x `point_x` of this row.
    #[must_use]
    pub fn channel(&self, channel: usize, point_x: f64) -> f64 {
        let sum = self.turbulence(channel, point_x);
        let value = match self.turbulence.kind {
            TurbulenceType::FractalNoise => f64::midpoint(sum, 1.0),
            TurbulenceType::Turbulence => sum,
        };
        value.clamp(0.0, 1.0)
    }
}

fn lattice_index(value: i32) -> usize {
    usize::try_from(value & BM).unwrap_or(0)
}

/// The integer part (`(int)t`, a truncation) and the fraction of `value + PerlinN`.
fn lattice_point(value: f64) -> (i32, f64) {
    let t = value + f64::from(PERLIN_N);
    let whole = t.trunc();
    #[allow(clippy::cast_possible_truncation)]
    (whole as i32, t - whole)
}

fn stitch_frequency(frequency: f64, size: f64) -> f64 {
    if frequency == 0.0 {
        return frequency;
    }
    let low = (size * frequency).floor() / size;
    let high = (size * frequency).ceil() / size;
    if frequency / low < high / frequency {
        low
    } else {
        high
    }
}

fn s_curve(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test of the comment of the reference code: the 10 000th number from seed 1.
    #[test]
    fn random_matches_park_and_miller() {
        let mut seed = 1;
        for _ in 0..10_000 {
            seed = random(seed);
        }
        assert_eq!(seed, 1_043_618_065);
    }

    /// [`Row::channel_lanes`] gives the bits of [`Row::channel`], for both kinds, with and
    /// without a stitch, at points across many lattice cells.
    #[test]
    fn lanes_match_one_point_at_a_time() {
        for (kind, stitch) in [
            (TurbulenceType::FractalNoise, None),
            (
                TurbulenceType::Turbulence,
                Some(StitchTile {
                    x: 4.0,
                    y: 4.0,
                    width: 40.0,
                    height: 30.0,
                }),
            ),
        ] {
            let turbulence = Turbulence::new(&TurbulenceParams {
                kind,
                base_frequency: (0.07, 0.11),
                num_octaves: 4,
                seed: 5.0,
                stitch,
            });
            for y in 0..20 {
                let row = turbulence.row(f64::from(y) * 1.7 + 4.25);
                for x in 0..60 {
                    let point_x: [f64; LANES] = std::array::from_fn(|lane| {
                        f64::from(x * 3 + i32::try_from(lane).unwrap_or(0)) * 0.83 + 4.25
                    });
                    for channel in 0..4 {
                        let lanes = row.channel_lanes(channel, point_x);
                        for (value, &x) in lanes.iter().zip(&point_x) {
                            assert_eq!(value.to_bits(), row.channel(channel, x).to_bits());
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn setup_seed_maps_zero_and_negative_seeds() {
        assert_eq!(setup_seed(0), 1);
        assert_eq!(setup_seed(-5), 6);
        assert_eq!(setup_seed(RAND_M + 3), RAND_M - 1);
    }
}
