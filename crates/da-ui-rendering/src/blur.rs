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
    let windows = windows(size);
    let mut line = Vec::new();
    let mut out = Vec::new();
    for row in alpha.chunks_exact_mut(width) {
        line.clear();
        line.extend_from_slice(row);
        three_boxes(&mut line, &mut out, &windows);
        row.copy_from_slice(&line);
    }
    for x in 0..width {
        line.clear();
        line.extend((0..height).map(|y| alpha[y * width + x]));
        three_boxes(&mut line, &mut out, &windows);
        for (y, value) in line.iter().enumerate() {
            alpha[y * width + x] = *value;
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

fn three_boxes(line: &mut [u8], out: &mut Vec<u8>, windows: &[(usize, usize); 3]) {
    for &(before, after) in windows {
        box_pass(line, out, before, after);
        line.copy_from_slice(out);
    }
}

fn box_pass(line: &[u8], out: &mut Vec<u8>, before: usize, after: usize) {
    let count = u32::try_from(before + after + 1).unwrap_or(u32::MAX);
    let len = line.len();
    out.clear();
    let mut sum: u32 = line.iter().take(after + 1).map(|&v| u32::from(v)).sum();
    for x in 0..len {
        out.push(u8::try_from((sum + count / 2) / count).unwrap_or(u8::MAX));
        if let Some(&entering) = line.get(x + after + 1) {
            sum += u32::from(entering);
        }
        if x >= before {
            sum -= u32::from(line[x - before]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{blur_alpha, box_size, reach};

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
