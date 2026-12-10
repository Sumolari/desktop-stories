//! From a pointer position on the surface to a pixel of the play area of the core
//! (`Play::pointer`, `Play::use_selected_at`, `Play::walk_to`): 9 × 9 tiles of 32 pixels,
//! (0, 0) at the top left of the clear view.

use crate::IntRect;
use crate::hud_geometry::PLAY_AREA_PIXELS;

/// The play-area pixel under (`x`, `y`) device px. `view` is the clear view (without the
/// fog ring) in device px. A point in the fog ring goes to the nearest pixel of the clear
/// view, so the core never gets a point outside it.
#[must_use]
pub fn play_area_pixel(x: f32, y: f32, view: IntRect) -> (i32, i32) {
    let to_pixel = |at: f32, start: i32, size: u32| {
        #[expect(clippy::cast_precision_loss, reason = "screen sizes are small")]
        let (start, size) = (start as f32, size.max(1) as f32);
        #[expect(clippy::cast_precision_loss, reason = "288 is exact")]
        let pixels = PLAY_AREA_PIXELS as f32;
        let pixel = ((at - start) / size * pixels).floor();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the value is clamped to the play area first"
        )]
        let pixel = pixel.clamp(0.0, pixels - 1.0) as i32;
        pixel
    };
    (
        to_pixel(x, view.x, view.width),
        to_pixel(y, view.y, view.height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointer_position_goes_to_a_play_area_pixel_also_with_a_scaled_view() {
        // The JS test: play region at (100, 50), clear view 32 px in, 576 px wide.
        let view = IntRect {
            x: 132,
            y: 82,
            width: 576,
            height: 576,
        };
        assert_eq!(play_area_pixel(132.0, 82.0, view), (0, 0));
        assert_eq!(
            play_area_pixel(132.0 + 575.0, 82.0 + 288.0, view),
            (287, 144)
        );
        assert_eq!(
            play_area_pixel(100.0, 50.0, view),
            (0, 0),
            "the fog goes to the edge"
        );
        assert_eq!(play_area_pixel(740.0, 690.0, view), (287, 287));
        // The same region at half the size.
        let half = IntRect {
            x: 116,
            y: 66,
            width: 288,
            height: 288,
        };
        assert_eq!(
            play_area_pixel(100.0 + 16.0 + 144.0, 50.0 + 16.0, half),
            (144, 0)
        );
    }
}
