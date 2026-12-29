//! The skins of the UI: one layout, with the colors of the game that the player gave.
//!
//! The UI is drawn in the warm colors of [`crate::theme`]. A skin changes the colors of the
//! built parts ([`Skin::paint`]), so a screen does not ask which game runs. A skin changes
//! two families of colors, and gives each its own hue:
//!
//! - the neutrals: the brown panels, the parchment and the ink (little chroma);
//! - the accents: gold and brass (much chroma).
//!
//! Other hues have a meaning that is the same in all games (the health ring, danger, done)
//! and stay. So do the colors of real things in [`KEPT`].

use da_formats::GameKind;

use crate::fog::FogTone;
use crate::layout::Layout;
use crate::theme::{gold, panel, text};
use crate::{DrawItem, GradientStop, Paint, Part, Rgba};

/// The look of the UI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Skin {
    /// Leather, parchment and brass: *Desktop Adventures*.
    #[default]
    Expedition,
    /// Dark blue panels, pale data cards and light blue accents: *Yoda Stories*.
    DeepSpace,
    /// Graphite, for the screens before a game is known.
    Neutral,
}

/// The hues of the warm family in degrees: brown, sand and gold.
const WARM: std::ops::RangeInclusive<f32> = 15.0..=57.0;
/// A warm color with at least this chroma (0 to 1) is an accent.
const ACCENT_CHROMA: f32 = 0.42;

/// Warm colors that a skin does not change: the sand and scrub of the world map
/// (`Terrain::rgb`), the yellow Y of the Xbox gamepads, the yellow title logo
/// (`hud::title_logo`), the icon of Desktop Adventures (`game_icon::colored`), and the sand,
/// the yellow signs and their dark letters on the map of the data holocron
/// (`journal_view::holo_chart`).
const KEPT: [[u8; 3]; 10] = [
    [0xFF, 0xB7, 0x65],
    [0xFF, 0xD1, 0x66],
    [0x2B, 0x1D, 0x00],
    [0xF0, 0xEF, 0xEB],
    [0xC9, 0x8A, 0x4B],
    [0xD8, 0xA4, 0x41],
    [0xC9, 0xA3, 0x5A],
    [0x8C, 0x8A, 0x3E],
    [0xF2, 0xC2, 0x30],
    [0xF2, 0xD6, 0x4B],
];

/// The lightness of the leather and the ink, between the panels and the paper.
const MIDDLE: f32 = 0.35;

/// How a skin moves the warm colors.
struct Tones {
    neutral_hue: f32,
    /// The factors of the saturation of a black, a middle ([`MIDDLE`]) and a white neutral.
    neutral_saturation: [f32; 3],
    accent_hue: f32,
    accent_saturation: f32,
    accent_lift: f32,
}

/// It makes `gold::GOLD` the light blue `#62BFFF` (the user, 2026-12-28).
const DEEP_SPACE: Tones = Tones {
    neutral_hue: 226.0,
    neutral_saturation: [1.65, 0.6, 0.3],
    accent_hue: 204.5,
    accent_saturation: 1.5,
    accent_lift: 0.139,
};

/// The colors of the files screen A2 (the user, 2026-12-28) for the colors of [`crate::theme`].
/// The other colors of the neutral skin come from its [`Tones`].
const GRAPHITE: [(Rgba, Rgba); 9] = [
    (panel::P0, Rgba::rgb(0x15, 0x16, 0x1A)),
    (panel::P1, Rgba::rgb(0x1C, 0x1E, 0x24)),
    (panel::LINE, Rgba::rgb(0x30, 0x33, 0x3C)),
    (panel::LINE_STRONG, Rgba::rgb(0x5C, 0x62, 0x70)),
    (panel::LINE_DASHED, Rgba::rgb(0x5C, 0x62, 0x70)),
    (gold::GOLD, Rgba::rgb(0xDD, 0xE1, 0xEA)),
    (gold::LIGHT, Rgba::rgb(0xF4, 0xF5, 0xF8)),
    (text::LIGHT, Rgba::rgb(0xEC, 0xED, 0xF1)),
    (text::MUTED, Rgba::rgb(0xA6, 0xAB, 0xB8)),
];

const NEUTRAL: Tones = Tones {
    neutral_hue: 226.0,
    neutral_saturation: [0.5, 0.4, 0.3],
    accent_hue: 222.0,
    accent_saturation: 0.35,
    accent_lift: 0.3,
};

impl Skin {
    /// The skin of a game.
    #[must_use]
    pub const fn of(game: GameKind) -> Self {
        match game {
            GameKind::Indy => Self::Expedition,
            GameKind::Yoda => Self::DeepSpace,
        }
    }

    const fn tones(self) -> Option<&'static Tones> {
        match self {
            Self::Expedition => None,
            Self::DeepSpace => Some(&DEEP_SPACE),
            Self::Neutral => Some(&NEUTRAL),
        }
    }

    /// The game with this skin.
    #[must_use]
    pub const fn game(self) -> Option<GameKind> {
        match self {
            Self::Expedition => Some(GameKind::Indy),
            Self::DeepSpace => Some(GameKind::Yoda),
            Self::Neutral => None,
        }
    }

    /// The words of the texts of the UI in this skin.
    #[must_use]
    pub const fn words(self) -> da_i18n::Words {
        match self {
            Self::DeepSpace => da_i18n::Words::Yoda,
            Self::Expedition | Self::Neutral => da_i18n::Words::Usual,
        }
    }

    /// The game that does not have this skin.
    #[must_use]
    pub const fn other_game(self) -> Option<GameKind> {
        match self {
            Self::Expedition => Some(GameKind::Yoda),
            Self::DeepSpace => Some(GameKind::Indy),
            Self::Neutral => None,
        }
    }

    /// The color of the skin for a color of [`crate::theme`]. The alpha stays.
    #[must_use]
    pub fn color(self, color: Rgba) -> Rgba {
        let Some(tones) = self.tones() else {
            return color;
        };
        let exact = GRAPHITE.iter().find(|(from, _)| {
            self == Self::Neutral && (from.r, from.g, from.b) == (color.r, color.g, color.b)
        });
        if let Some((_, graphite)) = exact {
            return Rgba {
                a: color.a,
                ..*graphite
            };
        }
        if KEPT.contains(&[color.r, color.g, color.b]) {
            return color;
        }
        let (hue, saturation, lightness) = to_hsl(color);
        if !WARM.contains(&hue) || saturation == 0.0 {
            return color;
        }
        let chroma = saturation * (1.0 - (2.0 * lightness - 1.0).abs());
        let (hue, saturation, lightness) = if chroma >= ACCENT_CHROMA {
            (
                tones.accent_hue,
                saturation * tones.accent_saturation,
                lightness + tones.accent_lift,
            )
        } else {
            let [dark, middle, light] = tones.neutral_saturation;
            let factor = if lightness < MIDDLE {
                dark + (middle - dark) * lightness / MIDDLE
            } else {
                middle + (light - middle) * (lightness - MIDDLE) / (1.0 - MIDDLE)
            };
            (tones.neutral_hue, saturation * factor, lightness)
        };
        from_hsl(hue, saturation.min(1.0), lightness.min(1.0), color.a)
    }

    /// Gives the colors of the skin to built parts. Call it one time for each part: a
    /// painted part is not in the colors of [`crate::theme`].
    pub fn paint(self, parts: &mut [Part]) {
        if self.tones().is_none() {
            return;
        }
        for part in parts {
            self.paint_items(&mut part.items);
        }
    }

    /// [`Self::paint`] for items with no part.
    pub fn paint_items(self, items: &mut [DrawItem]) {
        if self.tones().is_none() {
            return;
        }
        for item in items {
            match item {
                DrawItem::Lift(lift) => self.paint_items(&mut lift.items),
                DrawItem::FillRect { color, .. } => *color = self.color(*color),
                DrawItem::Fill { paint, .. } => self.repaint(paint),
                DrawItem::Stroke { stroke, .. } => self.repaint(&mut stroke.paint),
                DrawItem::Text(line) => {
                    for span in &mut line.spans {
                        span.color = self.color(span.color);
                        if let Some(band) = &mut span.band {
                            band.color = self.color(band.color);
                        }
                    }
                }
                DrawItem::Shadow(shadow) => shadow.color = self.color(shadow.color),
                DrawItem::ImageShadow(shadow) => shadow.color = self.color(shadow.color),
                DrawItem::Backdrop(backdrop) => backdrop.tint = self.color(backdrop.tint),
                DrawItem::Image(_)
                | DrawItem::PushClip(_)
                | DrawItem::PopClip
                | DrawItem::PushLayer(_)
                | DrawItem::PopLayer => {}
            }
        }
    }

    /// The colors of the parts of the journal: the data holocron is a hologram.
    pub fn paint_journal(self, items: &mut [DrawItem], layout: &Layout) {
        if self == Self::DeepSpace {
            crate::hologram::paint_content(items, crate::screens::sheet::unit(layout));
        } else {
            self.paint_items(items);
        }
    }

    fn repaint(self, paint: &mut Paint) {
        match paint {
            Paint::Solid(color) => *color = self.color(*color),
            Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => {
                for GradientStop { color, .. } in stops {
                    *color = self.color(*color);
                }
            }
            Paint::Lines(pattern) => {
                pattern.color = self.color(pattern.color);
                pattern.background = pattern.background.map(|color| self.color(color));
            }
            // The leather grain is a brown picture: the other skins are smooth.
            Paint::Noise { opacity, .. } => *opacity = 0,
        }
    }

    /// The fog round the play area: old paper, or a cold mist.
    #[must_use]
    pub fn fog_tone(self) -> FogTone {
        if self == Self::Expedition {
            return FogTone::PAPER;
        }
        FogTone {
            parchment: self.color(FogTone::PAPER.parchment),
            tint: [[0.98, 0.0, 0.0], [0.0, 1.12, 0.0], [0.0, 0.0, 1.16]],
        }
    }
}

/// Hue in degrees, saturation and lightness from 0 to 1.
fn to_hsl(color: Rgba) -> (f32, f32, f32) {
    let [r, g, b] = [color.r, color.g, color.b].map(|channel| f32::from(channel) / 255.0);
    let high = r.max(g).max(b);
    let low = r.min(g).min(b);
    let lightness = f32::midpoint(high, low);
    let chroma = high - low;
    if chroma <= f32::EPSILON {
        return (0.0, 0.0, lightness);
    }
    let saturation = chroma / (1.0 - (2.0 * lightness - 1.0).abs());
    let sector = if high <= r {
        ((g - b) / chroma).rem_euclid(6.0)
    } else if high <= g {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    (sector * 60.0, saturation, lightness)
}

fn from_hsl(hue: f32, saturation: f32, lightness: f32, a: u8) -> Rgba {
    let reach = saturation * lightness.min(1.0 - lightness);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value is clamped to 0 to 255 first"
    )]
    let channel = |offset: f32| {
        let k = (offset + hue / 30.0).rem_euclid(12.0);
        let value = lightness - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        (value * 255.0).round().clamp(0.0, 255.0) as u8
    };
    Rgba {
        r: channel(0.0),
        g: channel(8.0),
        b: channel(4.0),
        a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{danger, done, ink, paper};

    /// The WCAG contrast ratio of two opaque colors.
    fn contrast(one: Rgba, other: Rgba) -> f32 {
        let luminance = |color: Rgba| {
            let [r, g, b] = [color.r, color.g, color.b].map(|channel| {
                let c = f32::from(channel) / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (one, other) = (luminance(one), luminance(other));
        one.max(other) / one.min(other)
    }

    #[test]
    fn hsl_goes_there_and_back() {
        for color in [panel::P0, gold::GOLD, danger::FILL, done::TEXT, paper::MAP] {
            let (hue, saturation, lightness) = to_hsl(color);
            assert_eq!(from_hsl(hue, saturation, lightness, color.a), color);
        }
    }

    #[test]
    fn the_expedition_changes_nothing() {
        assert_eq!(Skin::of(GameKind::Indy).color(gold::GOLD), gold::GOLD);
        assert_eq!(Skin::Expedition.fog_tone(), FogTone::PAPER);
    }

    #[test]
    fn a_skin_moves_the_warm_colors_and_keeps_the_others() {
        let space = Skin::of(GameKind::Yoda);
        let accent = space.color(gold::GOLD);
        assert_eq!(accent, Rgba::rgb(0x62, 0xBF, 0xFF));
        let page = space.color(panel::P0);
        assert!(page.b > page.r, "{page:?}");
        for kept in [
            danger::FILL,
            danger::LINE,
            done::LINE,
            ink::NO_ENTRY,
            Rgba::rgb(0xFF, 0xFF, 0x00),
            Rgba::rgb(0, 0, 0),
        ] {
            assert_eq!(space.color(kept), kept);
        }
        assert_eq!(space.color(gold::BAND).a, gold::BAND.a);
    }

    #[test]
    fn the_neutral_skin_has_the_colors_of_the_files_screen() {
        assert_eq!(Skin::Neutral.color(panel::P0), Rgba::rgb(0x15, 0x16, 0x1A));
        let faded = Skin::Neutral.color(Rgba {
            a: 26,
            ..gold::GOLD
        });
        assert_eq!((faded.r, faded.g, faded.b, faded.a), (0xDD, 0xE1, 0xEA, 26));
    }

    #[test]
    fn texts_stay_easy_to_read() {
        for skin in [Skin::Expedition, Skin::DeepSpace, Skin::Neutral] {
            for (words, ground) in [
                (text::LIGHT, panel::P0),
                (text::MUTED, panel::P3),
                (gold::GOLD, panel::P2),
                (panel::P0, gold::GOLD),
                (ink::INK, paper::MAP),
                (ink::TEXT, paper::MAP),
                (ink::RUST, paper::JOURNAL),
            ] {
                let ratio = contrast(skin.color(words), skin.color(ground));
                assert!(ratio >= 4.5, "{skin:?} {words:?} on {ground:?}: {ratio}");
            }
        }
    }
}
