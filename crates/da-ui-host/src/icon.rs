//! The pictures of the app icons ([`da_app_icon`]) at the size where they show.

use da_app_icon::{AppIcon, PICTURE_SIDE};
use da_ui_model::screens::dialog_view::icon_choice::IconPicture;
use da_ui_rendering::Texture;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

#[must_use]
pub fn texture(IconPicture { icon, side, lifted }: IconPicture) -> Option<Texture> {
    let sides = [Some(side), lifted].into_iter().flatten();
    let height = sides.clone().max()?;
    let mut all = Pixmap::new(sides.clone().sum(), height)?;
    let mut left = 0;
    for side in sides {
        all.draw_pixmap(
            left,
            0,
            pixmap(icon, side)?.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        left += side.cast_signed();
    }
    Texture::premultiplied(all.width(), all.height(), all.take()).map(Texture::smoothed)
}

/// `icon` with `side` px on each side, RGBA with premultiplied alpha.
#[must_use]
pub fn pixmap(icon: AppIcon, side: u32) -> Option<Pixmap> {
    let source = Pixmap::decode_png(icon.png()).ok()?;
    let mut out = Pixmap::new(side, side)?;
    let spans: Vec<_> = (0..side).map(|at| span(at, side)).collect();
    for (y, rows) in spans.iter().enumerate() {
        for (x, columns) in spans.iter().enumerate() {
            let at = 4 * (y * spans.len() + x);
            out.data_mut()[at..at + 4].copy_from_slice(&mean(&source, columns, rows));
        }
    }
    Some(out)
}

/// The source pixels under the pixel `at` of `side`, with the part of each that is under it.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "places in a small picture"
)]
fn span(at: u32, side: u32) -> Vec<(usize, f32)> {
    let step = PICTURE_SIDE as f32 / side as f32;
    let (start, end) = (at as f32 * step, (at + 1) as f32 * step);
    (start as u32..(end.ceil() as u32).min(PICTURE_SIDE))
        .map(|pixel| {
            let covered = end.min((pixel + 1) as f32) - start.max(pixel as f32);
            (pixel as usize, covered.max(0.0) / step)
        })
        .collect()
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a mean of bytes is a byte"
)]
fn mean(source: &Pixmap, columns: &[(usize, f32)], rows: &[(usize, f32)]) -> [u8; 4] {
    let mut sum = [0.0_f32; 4];
    for &(y, row) in rows {
        for &(x, column) in columns {
            let at = 4 * (y * PICTURE_SIDE as usize + x);
            for (channel, &value) in sum.iter_mut().zip(&source.data()[at..at + 4]) {
                *channel += f32::from(value) * row * column;
            }
        }
    }
    sum.map(|value| value.round() as u8)
}

#[cfg(test)]
mod tests {
    use super::{pixmap, texture};
    use da_app_icon::{AppIcon, PICTURE_SIDE};
    use da_ui_model::screens::dialog_view::icon_choice::IconPicture;
    use tiny_skia::Pixmap;

    #[test]
    fn the_full_size_is_the_picture_itself() {
        let icon = AppIcon::default();
        let source = Pixmap::decode_png(icon.png()).expect("a picture");
        assert_eq!(pixmap(icon, PICTURE_SIDE), Some(source));
    }

    #[test]
    fn the_lifted_icon_is_on_the_right_of_the_normal_one() {
        let icon = AppIcon::default();
        let picture = |lifted| IconPicture {
            icon,
            side: 122,
            lifted,
        };
        let both = texture(picture(Some(132))).expect("a texture");
        assert_eq!((both.width, both.height, both.smooth), (254, 132, true));
        let lifted = pixmap(icon, 132).expect("a picture");
        let rows = both.rgba.as_chunks::<{ 4 * 254 }>().0.iter();
        for (row, wanted) in rows.zip(lifted.data().as_chunks::<{ 4 * 132 }>().0) {
            assert_eq!(&row[4 * 122..], wanted);
        }
        let alone = texture(picture(None)).expect("a texture");
        assert_eq!((alone.width, alone.height), (122, 122));
    }

    #[test]
    fn a_small_icon_has_clear_corners_and_a_full_middle() {
        for side in [36, 60, 113, 300] {
            let icon = pixmap(AppIcon::default(), side).expect("a picture");
            let alpha = |x, y| icon.pixel(x, y).expect("in the picture").alpha();
            assert_eq!(alpha(0, 0), 0, "{side}");
            assert_eq!(alpha(side / 2, side / 2), 255, "{side}");
        }
    }
}
