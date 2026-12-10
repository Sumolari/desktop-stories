//! The logic of the Desktop Adventures UI.
//!
//! This crate keeps the state of the UI and makes a [`Scene`]: a list of draw items that
//! `da-ui-rendering` draws with the GPU (`wgpu`) or the CPU (`tiny-skia`). This crate has
//! no drawing dependency. Layout needs the width of text, so it asks a [`TextMeasure`]
//! that the renderer gives.
//!
//! Phase 0 of `docs/ui-rework/rust-ui-plan.md`: only the skeleton of the scene and of the
//! text measure. The layout, screens, input and accessibility modules come in phase 1.

/// A color with straight (not premultiplied) alpha, 8 bits for each channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// A rectangle in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// The three font families of the UI (`docs/ui-rework/decisions/style.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontFamily {
    /// Titles, key caps and button labels.
    JosefinSans,
    /// Game texts, bubbles and the journal.
    Alegreya,
    /// Item names.
    Spectral,
}

/// The style of one text run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub family: FontFamily,
    /// The CSS weight, 100 to 900.
    pub weight: u16,
    /// The font size in device pixels.
    pub size_px: f32,
    /// The space added after each letter, in em.
    pub letter_spacing_em: f32,
}

/// The width of text, for layout. `da-ui-rendering` implements it with the real fonts;
/// tests of this crate use a fixed-width fake.
pub trait TextMeasure {
    /// The width in device pixels of `text` on one line in `style`.
    fn width(&self, text: &str, style: &TextStyle) -> f32;
}

/// One thing to draw.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawItem {
    /// Fill a rectangle with one color.
    FillRect { rect: IntRect, color: Rgba },
    /// One line of text; `x` is the left side and `y` the top of the line box.
    Text {
        text: String,
        style: TextStyle,
        x: f32,
        y: f32,
        color: Rgba,
    },
}

/// What the UI draws in one frame, from back to front. The scene is data, so tests can
/// compare scenes with no pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub items: Vec<DrawItem>,
}

#[cfg(test)]
mod tests {
    use super::{FontFamily, TextMeasure, TextStyle};

    struct FixedWidth;

    impl TextMeasure for FixedWidth {
        fn width(&self, text: &str, style: &TextStyle) -> f32 {
            #[expect(
                clippy::cast_precision_loss,
                reason = "test strings are short, so the count is exact in f32"
            )]
            let letters = text.chars().count() as f32;
            letters * style.size_px * (0.5 + style.letter_spacing_em)
        }
    }

    #[test]
    fn a_fake_measure_counts_letters_not_bytes() {
        let style = TextStyle {
            family: FontFamily::Alegreya,
            weight: 400,
            size_px: 10.0,
            letter_spacing_em: 0.1,
        };
        let measure: &dyn TextMeasure = &FixedWidth;
        assert!((measure.width("Ñandú", &style) - 30.0).abs() < 1e-4);
    }
}
