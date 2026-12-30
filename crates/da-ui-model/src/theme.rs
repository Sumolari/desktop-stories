//! The look of the UI: colors, font roles, sizes and text case rules.
//!
//! The values come from `docs/ui-rework/decisions/style.md` and from the `:root` variables of
//! the deleted `web/ui/style.css` (read it with `git show 43f7f98:web/ui/style.css`). Sizes are
//! in CSS px; multiply by the device pixel ratio to get device px.

use crate::{FontFamily, Rgba, TextBand, TextStyle};

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba::rgb(r, g, b)
}

/// A color with an alpha from 0 to 1, as in CSS `rgba()`.
#[must_use]
pub fn rgba(r: u8, g: u8, b: u8, alpha: f32) -> Rgba {
    Rgba {
        r,
        g,
        b,
        a: alpha_u8(alpha),
    }
}

/// The color with its alpha multiplied by `alpha` (0 to 1).
#[must_use]
pub fn faded(color: Rgba, alpha: f32) -> Rgba {
    Rgba {
        a: alpha_u8(f32::from(color.a) / 255.0 * alpha),
        ..color
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to 0 to 255 first"
)]
fn alpha_u8(alpha: f32) -> u8 {
    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The dark panels, darkest to lighter, and their lines.
pub mod panel {
    use super::{Rgba, rgb};
    pub const P0: Rgba = rgb(0x17, 0x13, 0x0F);
    pub const P1: Rgba = rgb(0x1A, 0x15, 0x11);
    pub const HEADER: Rgba = rgb(0x1F, 0x1A, 0x14);
    pub const P2: Rgba = rgb(0x22, 0x1C, 0x16);
    pub const P3: Rgba = rgb(0x2C, 0x25, 0x1C);
    pub const LINE: Rgba = rgb(0x3A, 0x2F, 0x22);
    pub const LINE_STRONG: Rgba = rgb(0x4A, 0x3B, 0x2A);
    pub const LINE_DASHED: Rgba = rgb(0x6B, 0x5A, 0x3E);
}

/// Text on dark panels.
pub mod text {
    use super::{Rgba, rgb};
    pub const LIGHT: Rgba = rgb(0xF2, 0xE8, 0xD5);
    pub const PAD: Rgba = rgb(0xE8, 0xDC, 0xC2);
    pub const MUTED: Rgba = rgb(0xBF, 0xAE, 0x90);
}

/// An action that cannot be undone (Delete of the save picker).
pub mod danger {
    use super::{Rgba, rgb};
    /// The fill of a primary button.
    pub const FILL: Rgba = rgb(0xB0, 0x3A, 0x2A);
    /// The border and the label of a secondary button.
    pub const LINE: Rgba = rgb(0xD9, 0x5F, 0x4A);
    pub const TEXT: Rgba = rgb(0xF0, 0x8A, 0x74);
    /// The focus ring of a danger button.
    pub const RING: Rgba = TEXT;
}

/// A done action (the Copy seed button after a copy).
pub mod done {
    use super::{Rgba, rgb};
    pub const FILL: Rgba = rgb(0x1F, 0x2A, 0x1A);
    pub const LINE: Rgba = rgb(0x7F, 0xAE, 0x6A);
    pub const TEXT: Rgba = rgb(0xB9, 0xE0, 0xA5);
}

/// Gold and brass accents.
pub mod gold {
    use super::{Rgba, rgb};
    pub const GOLD: Rgba = rgb(0xD9, 0xA4, 0x41);
    pub const LIGHT: Rgba = rgb(0xF0, 0xC4, 0x6A);
    pub const PALE: Rgba = rgb(0xE3, 0xC0, 0x4A);
    /// `rgba(217, 164, 65, 0.55)`: the band under words in capitals.
    pub const BAND: Rgba = Rgba {
        r: 0xD9,
        g: 0xA4,
        b: 0x41,
        a: 140,
    };
}

/// Ink on paper.
pub mod ink {
    use super::{Rgba, rgb};
    pub const INK: Rgba = rgb(0x2A, 0x1D, 0x10);
    pub const TEXT: Rgba = rgb(0x5A, 0x46, 0x32);
    pub const LINE: Rgba = rgb(0x4A, 0x35, 0x20);
    /// `rgba(74, 53, 32, 0.85)`: prompt text in paper bubbles.
    pub const BUBBLE: Rgba = Rgba {
        r: 0x4A,
        g: 0x35,
        b: 0x20,
        a: 217,
    };
    pub const RUST: Rgba = rgb(0x7A, 0x3E, 0x1C);
    /// The muted speaker and the no-entry mark.
    pub const NO_ENTRY: Rgba = rgb(0xE8, 0x82, 0x6A);
}

/// Paper.
pub mod paper {
    use super::{Rgba, rgb};
    pub const MAP: Rgba = rgb(0xE6, 0xD2, 0xA4);
    pub const JOURNAL: Rgba = rgb(0xEF, 0xE0, 0xBC);
    pub const KEY: Rgba = rgb(0xF2, 0xE3, 0xBE);
}

/// The color behind all parts (`[data-view="shell"]` background).
pub const PAGE: Rgba = panel::P0;

/// Shapes, in CSS px.
pub mod size {
    pub const RADIUS_PANEL: f32 = 16.0;
    pub const RADIUS_BUTTON: f32 = 8.0;
    pub const RADIUS_ROW: f32 = 10.0;
    /// The side of the round buttons (sound).
    pub const ROUND_BUTTON: f32 = 44.0;
    /// The height of the Paused pill.
    pub const PILL_HEIGHT: f32 = 22.0;
    /// The side of the line icons (speaker), with a stroke of 2.
    pub const ICON: f32 = 20.0;
    /// The gap between items in the HUD lists.
    pub const ITEM_GAP: f32 = 8.0;
}

/// Letter spacing, in em.
pub mod tracking {
    pub const TITLE: f32 = 0.1;
    pub const LABEL: f32 = 0.12;
    pub const ITEM: f32 = 0.08;
    pub const BUTTON: f32 = 0.06;
}

/// The font roles of the UI. Each gives a [`TextStyle`] for a CSS size and a device pixel
/// ratio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontRole {
    /// Titles: Josefin Sans 700, capitals, tracking 0.1 em.
    Title,
    /// Small labels in capitals: Josefin Sans 400, tracking 0.12 em, muted.
    Label,
    /// Buttons: Josefin Sans 600, capitals, tracking 0.06 em. The JS `.button` and
    /// `.dlg-secondary` asked for 400 (inherited), but the browser drew them heavier: 600
    /// gives the ink of the JS pictures.
    Button,
    /// Other interface text (legend, hints): Josefin Sans 400.
    Ui,
    /// Bold interface text (Paused pill): Josefin Sans 700, tracking 0.12 em.
    UiBold,
    /// The names at the head of a page or a question: Josefin Sans 700.
    UiStrong,
    /// Item names, the weapon name, the health word: Spectral 500, capitals, tracking 0.08 em.
    Item,
    /// Paper texts (speech bubble): Alegreya 400.
    Paper,
    /// Words in capitals in paper texts: Alegreya 800.
    PaperBold,
}

impl FontRole {
    /// The text style of the role at `css_px`, for `dpr` device px per CSS px.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a device pixel ratio fits in f32"
    )]
    pub fn style(self, css_px: f32, dpr: f64) -> TextStyle {
        let (family, weight, letter_spacing_em) = match self {
            Self::Title => (FontFamily::JosefinSans, 700, tracking::TITLE),
            Self::Label => (FontFamily::JosefinSans, 400, tracking::LABEL),
            Self::Button => (FontFamily::JosefinSans, 600, tracking::BUTTON),
            Self::Ui => (FontFamily::JosefinSans, 400, 0.0),
            Self::UiBold => (FontFamily::JosefinSans, 700, tracking::LABEL),
            Self::UiStrong => (FontFamily::JosefinSans, 700, 0.0),
            Self::Item => (FontFamily::Spectral, 500, tracking::ITEM),
            Self::Paper => (FontFamily::Alegreya, 400, 0.0),
            Self::PaperBold => (FontFamily::Alegreya, 800, 0.0),
        };
        TextStyle {
            family,
            weight,
            size_px: css_px * dpr as f32,
            letter_spacing_em,
        }
    }

    /// True if the role shows its text in capitals (CSS `text-transform: uppercase`).
    #[must_use]
    pub const fn is_caps(self) -> bool {
        matches!(
            self,
            Self::Title | Self::Label | Self::Button | Self::UiBold | Self::Item
        )
    }

    /// The text as the role shows it: in capitals for the roles in capitals. Rust
    /// `to_uppercase` gives the Spanish capitals ("acción" → "ACCIÓN").
    #[must_use]
    pub fn case(self, text: &str) -> String {
        if self.is_caps() {
            text.to_uppercase()
        } else {
            text.to_owned()
        }
    }
}

/// The gold band under words in capitals of game texts (`.bubble-text .caps` of the JS UI: a
/// background from 55 % to 92 % of the content box of Alegreya, ascent 1.016 em and descent
/// 0.345 em, centered in the 1.3 em line box: 0.718 em to 1.222 em). The band goes past the
/// baseline (0.986 em). The browser put the band 0.03 em lower than that calculation: at
/// 15 px, these values give the rows of the JS picture (4 px above the baseline to 4 px
/// below it).
pub const CAPS_BAND: TextBand = TextBand {
    color: gold::BAND,
    top_em: 0.75,
    bottom_em: 1.25,
};

/// Josefin Sans puts its capitals 0.1 em above the middle of the line box (baseline 0.9 em,
/// cap height 0.702 em, line box 1.3 em). Button labels move down by this part of their
/// size, so that the capitals are in the middle of the button.
pub const CAPS_DROP_EM: f32 = 0.1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_roles_use_spanish_capitals() {
        assert_eq!(FontRole::Title.case("acción"), "ACCIÓN");
        assert_eq!(FontRole::Item.case("¿sí?"), "¿SÍ?");
        assert_eq!(FontRole::Paper.case("sí"), "sí");
    }

    #[test]
    fn style_is_in_device_px() {
        let style = FontRole::Item.style(14.0, 2.0);
        assert_eq!(style.family, FontFamily::Spectral);
        assert_eq!(style.weight, 500);
        assert!((style.size_px - 28.0).abs() < f32::EPSILON);
    }

    #[test]
    fn rgba_rounds_alpha() {
        assert_eq!(rgba(1, 2, 3, 0.55).a, 140);
        assert_eq!(faded(gold::GOLD, 0.5).a, 128);
    }
}
