//! A Gaussian blur of an alpha mask with three box blurs, as the Filter Effects specification
//! describes for `feGaussianBlur` (section "feGaussianBlur", W3C Filter Effects Module Level 1).
//! Both back ends use it to make the masks of shadows and glows.

/// The box size `d` for the standard deviation `sigma`:
/// `floor(sigma × 3 × sqrt(2π) / 4 + 0.5)`. A size of 0 or 1 means no blur.
#[must_use]
pub fn box_size(sigma: f32) -> usize {
    if sigma.is_nan() || sigma <= 0.0 {
        return 0;
    }
    let size = (f64::from(sigma) * 3.0 * (2.0 * std::f64::consts::PI).sqrt() / 4.0 + 0.5).floor();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "`size` is positive; `as` saturates huge values"
    )]
    let size = size as usize;
    size
}

/// The distance that the three boxes move color out of the shape: the margin to leave
/// around a mask.
#[must_use]
pub fn reach(sigma: f32) -> usize {
    let size = box_size(sigma);
    if size <= 1 { 0 } else { 3 * (size / 2) + 1 }
}

/// Blurs `alpha` (`width × height` values, row by row) in place with the standard deviation
/// `sigma` on both axes. Values outside the mask count as 0, so leave a margin of
/// [`reach`] around the shape.
///
/// # Panics
///
/// If `alpha.len()` is not `width × height`.
pub fn blur_alpha(alpha: &mut [u8], width: usize, height: usize, sigma: f32) {
    assert_eq!(alpha.len(), width * height, "the mask size is not correct");
    let size = box_size(sigma);
    if size <= 1 || width == 0 || height == 0 {
        return;
    }
    let passes = windows(size).map(|(before, after)| Pass::new(before, after));
    // The passes along the rows run down the columns of the turned mask: a pass down the
    // columns keeps one sum for each column and reads the memory in order, so the compiler
    // can use SIMD for it.
    let mut turned = vec![0; alpha.len()];
    turn(alpha, &mut turned, width, height);
    let mut other = vec![0; alpha.len()];
    for pass in &passes {
        pass.run_columns(&turned, &mut other, height);
        std::mem::swap(&mut turned, &mut other);
    }
    let mut columns = other;
    turn(&turned, &mut columns, height, width);
    for pass in &passes {
        pass.run_columns(&columns, &mut turned, width);
        std::mem::swap(&mut columns, &mut turned);
    }
    alpha.copy_from_slice(&columns);
}

/// Writes `source` (`width × height`, row by row) turned into `out`: its columns become
/// the rows of `out` (`height × width`). The work goes in blocks that fit in the cache.
fn turn(source: &[u8], out: &mut [u8], width: usize, height: usize) {
    const BLOCK: usize = 32;
    for top in (0..height).step_by(BLOCK) {
        for left in (0..width).step_by(BLOCK) {
            for y in top..(top + BLOCK).min(height) {
                for x in left..(left + BLOCK).min(width) {
                    out[x * height + y] = source[y * width + x];
                }
            }
        }
    }
}

/// For each of the three passes, the window `(before, after)`: the output pixel `x` is the
/// mean of the pixels `x − before ..= x + after`.
fn windows(size: usize) -> [(usize, usize); 3] {
    let half = size / 2;
    if size % 2 == 1 {
        [(half, half); 3]
    } else {
        [(half, half - 1), (half - 1, half), (half, half)]
    }
}

/// One box pass: the window, and the rounded mean of a sum, `⌊n / count⌋` with
/// `n = sum + count / 2`. A division for each pixel is slow, so the mean is
/// `⌊(n + 0.5) × inverse⌋` in `f32`, with `inverse = 1 / count`, which SIMD can do. It is
/// exact: `(n + 0.5) / count` is at least `0.5 / count` (2⁻¹³ for `count` <
/// [`FLOAT_COUNT_LIMIT`]) from each whole number, and the `f32` product, of a mean of at
/// most 255 and an `n` below 2²⁴, is within 2⁻¹⁵ of it.
struct Pass {
    before: usize,
    after: usize,
    count: u32,
    inverse: f32,
}

/// The largest window + 1 for which [`Pass`] multiplies; a larger window divides.
const FLOAT_COUNT_LIMIT: u32 = 4096;

impl Pass {
    fn new(before: usize, after: usize) -> Self {
        let count = u32::try_from(before + after + 1).unwrap_or(u32::MAX);
        Self {
            before,
            after,
            count,
            #[expect(clippy::cast_precision_loss, reason = "a window below 2²⁴")]
            inverse: 1.0 / count as f32,
        }
    }

    /// The pass along each column of `source` (rows of `width`), into `out`: one sum for each
    /// column, row after row, so the memory is read in order.
    fn run_columns(&self, source: &[u8], out: &mut [u8], width: usize) {
        let height = source.len() / width;
        let row = |y: usize| &source[y * width..(y + 1) * width];
        let mut sums = vec![0u32; width];
        for y in 0..=self.after.min(height - 1) {
            for (sum, &value) in sums.iter_mut().zip(row(y)) {
                *sum += u32::from(value);
            }
        }
        let zeros = vec![0u8; width];
        let half = self.count / 2;
        for (y, target) in out.chunks_exact_mut(width).enumerate() {
            let entering = if y + self.after + 1 < height {
                row(y + self.after + 1)
            } else {
                &zeros
            };
            let leaving = if y >= self.before {
                row(y - self.before)
            } else {
                &zeros
            };
            let sums = sums.iter_mut().zip(entering).zip(leaving);
            if self.count < FLOAT_COUNT_LIMIT {
                for (target, ((sum, &entering), &leaving)) in target.iter_mut().zip(sums) {
                    #[expect(clippy::cast_precision_loss, reason = "below 2²⁴, exact")]
                    let n = (*sum + half) as f32;
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a mean from 0 to 255; `as` rounds down"
                    )]
                    let mean = ((n + 0.5) * self.inverse) as u8;
                    *target = mean;
                    *sum = *sum + u32::from(entering) - u32::from(leaving);
                }
            } else {
                for (target, ((sum, &entering), &leaving)) in target.iter_mut().zip(sums) {
                    *target = u8::try_from((*sum + half) / self.count).unwrap_or(u8::MAX);
                    *sum = *sum + u32::from(entering) - u32::from(leaving);
                }
            }
        }
    }
}

/// The factor by which a mask with a blur of `sigma` can be smaller: a large blur removes
/// the detail anyway, so the mask is made at 1 / factor of the size, blurred with
/// `sigma / factor`, and scaled up with [`scale_up`]. The blur of the small mask has a
/// standard deviation of 3 px or more. The cost goes down by the square of the factor.
#[must_use]
pub fn reduction(sigma: f32) -> u32 {
    if sigma.is_nan() {
        return 1;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 1..=8"
    )]
    let factor = (sigma / 3.0).floor().clamp(1.0, 8.0) as u32;
    factor
}

/// Scales `small` (`small_width × small_height`, row by row) up by `factor` to `width ×
/// height`, with a line between the centers of the small pixels (bilinear). Pixel `x` of the
/// result has its center at `(x + 0.5) / factor − 0.5` in the small mask.
///
/// # Panics
///
/// If `small.len()` is not `small_width × small_height`, or a size is 0.
#[must_use]
pub fn scale_up(
    small: &[u8],
    (small_width, small_height): (usize, usize),
    factor: u32,
    (width, height): (usize, usize),
) -> Vec<u8> {
    assert_eq!(
        small.len(),
        small_width * small_height,
        "the mask size is not correct"
    );
    let steps = |length: usize, small_length: usize| -> Vec<(usize, usize, u32)> {
        (0..length)
            .map(|index| {
                #[expect(clippy::cast_precision_loss, reason = "mask sizes are small")]
                let at = ((index as f32 + 0.5) / factor as f32 - 0.5).max(0.0);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "`at` is positive"
                )]
                let low = (at as usize).min(small_length - 1);
                let high = (low + 1).min(small_length - 1);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss,
                    reason = "a part from 0 to 256"
                )]
                let part = ((at - low as f32).clamp(0.0, 1.0) * 256.0) as u32;
                (low, high, part)
            })
            .collect()
    };
    let mix = |a: u8, b: u8, part: u32| -> u8 {
        let value = (u32::from(a) * (256 - part) + u32::from(b) * part + 128) >> 8;
        u8::try_from(value).unwrap_or(u8::MAX)
    };
    let columns = steps(width, small_width);
    let mut wide = vec![0u8; width * small_height];
    for (small_row, row) in small
        .chunks_exact(small_width)
        .zip(wide.chunks_exact_mut(width))
    {
        for (target, &(low, high, part)) in row.iter_mut().zip(&columns) {
            *target = mix(small_row[low], small_row[high], part);
        }
    }
    let mut out = vec![0u8; width * height];
    for (row, (low, high, part)) in out.chunks_exact_mut(width).zip(steps(height, small_height)) {
        let (top, bottom) = (
            &wide[low * width..(low + 1) * width],
            &wide[high * width..(high + 1) * width],
        );
        for ((target, &a), &b) in row.iter_mut().zip(top).zip(bottom) {
            *target = mix(a, b, part);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{FLOAT_COUNT_LIMIT, Pass, blur_alpha, box_size, reach, windows};

    /// The blur before the passes ran down the columns of a turned mask: the reference.
    mod reference {
        use super::windows;

        pub(super) fn blur_alpha(alpha: &mut [u8], width: usize, height: usize, sigma: f32) {
            assert_eq!(alpha.len(), width * height, "the mask size is not correct");
            let size = super::box_size(sigma);
            if size <= 1 || width == 0 || height == 0 {
                return;
            }
            let passes = windows(size).map(|(before, after)| Pass::new(before, after));
            let mut out = Vec::new();
            for row in alpha.chunks_exact_mut(width) {
                for pass in &passes {
                    pass.run(row, &mut out);
                    row.copy_from_slice(&out);
                }
            }
            let mut other = vec![0; alpha.len()];
            for pass in &passes {
                pass.run_columns(alpha, &mut other, width);
                alpha.copy_from_slice(&other);
            }
        }

        /// One box pass: the window, and the rounded mean of a sum, `(sum + count / 2) / count`. A
        /// division for each pixel is slow, so the mean is a multiplication by `magic` =
        /// ⌈2³² / count⌉ and a shift. It is exact when `n × count < 2³²` for each `n = sum + count / 2`
        /// (Granlund and Montgomery, "Division by invariant integers using multiplication", 1994):
        /// `n < 256 × count`, so for `count` < [`MAGIC_COUNT_LIMIT`].
        struct Pass {
            before: usize,
            after: usize,
            count: usize,
            magic: u64,
        }

        /// The largest window + 1 for which [`Pass`] multiplies; a larger window divides.
        const MAGIC_COUNT_LIMIT: usize = 4096;

        impl Pass {
            fn new(before: usize, after: usize) -> Self {
                let count = before + after + 1;
                let divisor = count as u64;
                Self {
                    before,
                    after,
                    count,
                    magic: (1u64 << 32).div_ceil(divisor),
                }
            }

            fn mean(&self, sum: usize) -> u8 {
                let rounded = sum + self.count / 2;
                let mean = if self.count < MAGIC_COUNT_LIMIT {
                    ((rounded as u64 * self.magic) >> 32) as usize
                } else {
                    rounded / self.count
                };
                u8::try_from(mean).unwrap_or(u8::MAX)
            }

            /// The pass along one line.
            fn run(&self, line: &[u8], out: &mut Vec<u8>) {
                let len = line.len();
                out.clear();
                let mut sum: usize = line
                    .iter()
                    .take(self.after + 1)
                    .map(|&v| usize::from(v))
                    .sum();
                for x in 0..len {
                    out.push(self.mean(sum));
                    if let Some(&entering) = line.get(x + self.after + 1) {
                        sum += usize::from(entering);
                    }
                    if x >= self.before {
                        sum -= usize::from(line[x - self.before]);
                    }
                }
            }

            /// The pass along each column of `source` (rows of `width`), into `out`: one sum for each
            /// column, row after row, so the memory is read in order.
            fn run_columns(&self, source: &[u8], out: &mut [u8], width: usize) {
                let height = source.len() / width;
                let row = |y: usize| &source[y * width..(y + 1) * width];
                let mut sums = vec![0usize; width];
                for y in 0..=self.after.min(height - 1) {
                    for (sum, &value) in sums.iter_mut().zip(row(y)) {
                        *sum += usize::from(value);
                    }
                }
                for y in 0..height {
                    for (target, &sum) in out[y * width..(y + 1) * width].iter_mut().zip(&sums) {
                        *target = self.mean(sum);
                    }
                    if y + self.after + 1 < height {
                        for (sum, &value) in sums.iter_mut().zip(row(y + self.after + 1)) {
                            *sum += usize::from(value);
                        }
                    }
                    if y >= self.before {
                        for (sum, &value) in sums.iter_mut().zip(row(y - self.before)) {
                            *sum -= usize::from(value);
                        }
                    }
                }
            }
        }
    }

    /// Random values from a seed (xorshift), for masks with soft and hard parts.
    fn noise(seed: u32, count: usize) -> Vec<u8> {
        let mut state = seed.max(1);
        (0..count)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let value = state.to_le_bytes()[0];
                if value < 96 {
                    0
                } else if value > 200 {
                    255
                } else {
                    value
                }
            })
            .collect()
    }

    #[test]
    fn the_float_mean_is_the_whole_division_for_each_sum() {
        let counts = (1..=300).chain([1000, 2047, FLOAT_COUNT_LIMIT - 1]);
        for count in counts {
            let pass = Pass::new(0, usize::try_from(count - 1).unwrap_or(0));
            let half = count / 2;
            for sum in 0..=255 * count {
                #[expect(clippy::cast_precision_loss, reason = "below 2²⁴, exact")]
                let n = (sum + half) as f32;
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "the cast of the pass"
                )]
                let mean = ((n + 0.5) * pass.inverse) as u32;
                assert_eq!(mean, (sum + half) / count, "count {count}, sum {sum}");
            }
        }
    }

    #[test]
    fn the_blur_gives_the_same_values_as_the_reference() {
        for (seed, (width, height, sigma)) in [
            (1, 1, 2.0),
            (1, 40, 3.0),
            (40, 1, 3.0),
            (7, 9, 1.0),
            (64, 33, 3.13),
            (335, 409, 3.13),
            (29, 409, 9.4),
            (120, 80, 0.7),
            (200, 150, 25.0),
        ]
        .into_iter()
        .enumerate()
        {
            let mut fast = noise(u32::try_from(seed).unwrap_or(1) + 1, width * height);
            let mut slow = fast.clone();
            blur_alpha(&mut fast, width, height, sigma);
            reference::blur_alpha(&mut slow, width, height, sigma);
            assert!(fast == slow, "{width}x{height}, sigma {sigma}");
        }
    }

    /// The time of the blur of the largest shadow mask of the journal (`benchmark`: the
    /// checks skip it). `cargo test --release -p da-ui-rendering --lib benchmark --
    /// --nocapture`.
    #[test]
    fn benchmark_blur_alpha() {
        let (width, height, sigma) = (335, 409, 3.13);
        let source = noise(3, width * height);
        let time = |blur: fn(&mut [u8], usize, usize, f32)| {
            let start = std::time::Instant::now();
            for _ in 0..200 {
                let mut alpha = source.clone();
                blur(&mut alpha, width, height, sigma);
                std::hint::black_box(&alpha);
            }
            start.elapsed().as_secs_f64() * 1000.0 / 200.0
        };
        let (fast, slow) = (time(blur_alpha), time(reference::blur_alpha));
        println!("blur_alpha {width}x{height} sigma {sigma}: {fast:.3} ms, reference {slow:.3} ms");
    }

    #[test]
    fn the_box_size_follows_the_specification() {
        assert_eq!(box_size(0.0), 0);
        assert_eq!(box_size(1.0), 2);
        assert_eq!(box_size(2.0), 4);
        assert_eq!(box_size(4.0), 8);
        assert_eq!(reach(4.0), 13);
    }

    #[test]
    fn a_blur_keeps_the_total_and_is_symmetric() {
        let (width, height) = (41, 41);
        let mut alpha = vec![0u8; width * height];
        for y in 15..26 {
            for x in 15..26 {
                alpha[y * width + x] = 255;
            }
        }
        let before: u32 = alpha.iter().map(|&v| u32::from(v)).sum();
        blur_alpha(&mut alpha, width, height, 3.0);
        let after: u32 = alpha.iter().map(|&v| u32::from(v)).sum();
        assert!(before.abs_diff(after) < before / 50, "{before} {after}");
        assert_eq!(alpha[0], 0);
        assert!(alpha[20 * width + 20] > 200);
        assert!(alpha[20 * width + 12] > 0 && alpha[20 * width + 12] < 128);
        for y in 0..height {
            for x in 0..width {
                let mirrored = alpha[y * width + (width - 1 - x)];
                assert!(alpha[y * width + x].abs_diff(mirrored) <= 1);
            }
        }
    }
}
