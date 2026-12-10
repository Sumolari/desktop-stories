//! The Perlin turbulence function of `feTurbulence`, line for line from the C reference code
//! of SVG 1.1 (Second Edition), section 15.24 (see the module doc of [`super`]).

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

    fn noise2(&self, channel: usize, vec: [f64; 2], stitch: Option<&StitchInfo>) -> f64 {
        let (mut bx0, rx0) = lattice_point(vec[0]);
        let (mut by0, ry0) = lattice_point(vec[1]);
        let mut bx1 = bx0 + 1;
        let mut by1 = by0 + 1;
        let rx1 = rx0 - 1.0;
        let ry1 = ry0 - 1.0;
        if let Some(stitch) = stitch {
            if bx0 >= stitch.wrap_x {
                bx0 -= stitch.width;
            }
            if bx1 >= stitch.wrap_x {
                bx1 -= stitch.width;
            }
            if by0 >= stitch.wrap_y {
                by0 -= stitch.height;
            }
            if by1 >= stitch.wrap_y {
                by1 -= stitch.height;
            }
        }
        let index = |value: i32| usize::try_from(value & BM).unwrap_or(0);
        let (bx0, bx1, by0, by1) = (index(bx0), index(bx1), index(by0), index(by1));
        let i = self.lattice_selector[bx0];
        let j = self.lattice_selector[bx1];
        let b00 = self.lattice_selector[i + by0];
        let b10 = self.lattice_selector[j + by0];
        let b01 = self.lattice_selector[i + by1];
        let b11 = self.lattice_selector[j + by1];
        let sx = s_curve(rx0);
        let sy = s_curve(ry0);
        let gradient = &self.gradient[channel];
        let dot = |b: usize, rx: f64, ry: f64| rx * gradient[b][0] + ry * gradient[b][1];
        let a = lerp(sx, dot(b00, rx0, ry0), dot(b10, rx1, ry0));
        let b = lerp(sx, dot(b01, rx0, ry1), dot(b11, rx1, ry1));
        lerp(sy, a, b)
    }

    /// `turbulence` of the reference code for one channel (0 R, 1 G, 2 B, 3 A) at `point` in
    /// user space: the sum of the octaves, not clamped.
    #[must_use]
    pub fn turbulence(&self, channel: usize, point: [f64; 2]) -> f64 {
        let mut stitch = self.stitch;
        let mut sum = 0.0;
        let mut vec = [
            point[0] * self.base_frequency.0,
            point[1] * self.base_frequency.1,
        ];
        let mut ratio = 1.0;
        for _ in 0..self.num_octaves {
            let noise = self.noise2(channel, vec, stitch.as_ref());
            sum += match self.kind {
                TurbulenceType::FractalNoise => noise / ratio,
                TurbulenceType::Turbulence => noise.abs() / ratio,
            };
            vec[0] *= 2.0;
            vec[1] *= 2.0;
            ratio *= 2.0;
            if let Some(stitch) = stitch.as_mut() {
                stitch.width *= 2;
                stitch.wrap_x = 2 * stitch.wrap_x - PERLIN_N;
                stitch.height *= 2;
                stitch.wrap_y = 2 * stitch.wrap_y - PERLIN_N;
            }
        }
        sum
    }

    /// The color value of one channel from 0 to 1, with the conversion formulas of the spec
    /// text, in the color space of `color-interpolation-filters`.
    #[must_use]
    pub fn channel(&self, channel: usize, point: [f64; 2]) -> f64 {
        let sum = self.turbulence(channel, point);
        let value = match self.kind {
            TurbulenceType::FractalNoise => f64::midpoint(sum, 1.0),
            TurbulenceType::Turbulence => sum,
        };
        value.clamp(0.0, 1.0)
    }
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

    #[test]
    fn setup_seed_maps_zero_and_negative_seeds() {
        assert_eq!(setup_seed(0), 1);
        assert_eq!(setup_seed(-5), 6);
        assert_eq!(setup_seed(RAND_M + 3), RAND_M - 1);
    }
}
