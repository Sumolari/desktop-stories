//! The feature toggles of the front ends: changes that are not in the original game, or
//! that are not finished. [`TOGGLES`] is the only list: to add a toggle, add a
//! [`Toggle`] value and its entry here. The front ends show the list and its keys.

use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    SmoothMovement,
    FrameStats,
    Windows95Music,
    ZoneBorderLines,
    CompleteAnimations,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToggleInfo {
    pub toggle: Toggle,
    /// The name for command lines and pages, in kebab case.
    pub name: &'static str,
    pub description: &'static str,
    pub default: bool,
    /// The character key that changes the toggle (on to off, off to on).
    pub key: char,
}

/// All toggles, in the order of the [`Toggle`] values.
pub const TOGGLES: [ToggleInfo; 5] = [
    ToggleInfo {
        toggle: Toggle::SmoothMovement,
        name: "smooth-movement",
        description: "Move the hero smoothly from cell to cell, between two ticks, with \
                      an ease-in-out curve. The original moves the hero by whole cells, \
                      so the hero shows up to one tick later than the game state.",
        default: false,
        key: 'm',
    },
    ToggleInfo {
        toggle: Toggle::FrameStats,
        name: "frame-stats",
        description: "Debug mode: show a graph of the last 120 frame times in place of the \
                      controls legend, with the frames per second of the last second, the \
                      1% low (the slowest 1% of the frames of the last 10 seconds) and the \
                      longest frame; and the zone, the hero cell and the tick in place of \
                      the item hint.",
        default: false,
        key: 'f',
    },
    ToggleInfo {
        toggle: Toggle::Windows95Music,
        name: "windows-95-music",
        description: "Play the music as the original does on Windows 95, not on Windows \
                      3.x: the theme is theme.mid, not themw3.mid, and it plays at the \
                      program start, not at the start of the first game. The start also \
                      does not turn the music off after a run that stopped early. The \
                      theme changes at once; the start changes at the next start.",
        default: false,
        key: 'k',
    },
    ToggleInfo {
        toggle: Toggle::ZoneBorderLines,
        name: "zone-border-lines",
        description: "Debug: show a dashed line on the border of the current zone where \
                      the next zone shows in the fog of the new UI.",
        default: false,
        key: 'z',
    },
    ToggleInfo {
        toggle: Toggle::CompleteAnimations,
        name: "complete-animations",
        description: "Show a walking frame in each tick in which the hero moves one cell:                       the two walking frames take turns. The original shows the standing                       frame in every second step of a walk.",
        default: false,
        key: 'c',
    },
];

impl Toggle {
    #[must_use]
    pub fn info(self) -> &'static ToggleInfo {
        &TOGGLES[self as usize]
    }

    /// The toggle of a character key, in upper or lower case.
    #[must_use]
    pub fn of_key(key: char) -> Option<Self> {
        TOGGLES
            .iter()
            .find(|info| info.key.eq_ignore_ascii_case(&key))
            .map(|info| info.toggle)
    }
}

impl fmt::Display for Toggle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.info().name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownToggle(pub String);

impl fmt::Display for UnknownToggle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = TOGGLES.iter().map(|info| info.name).collect();
        write!(
            f,
            "no toggle {:?}; the toggles are: {}",
            self.0,
            names.join(", ")
        )
    }
}

impl std::error::Error for UnknownToggle {}

impl FromStr for Toggle {
    type Err = UnknownToggle;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        TOGGLES
            .iter()
            .find(|info| info.name == name)
            .map(|info| info.toggle)
            .ok_or_else(|| UnknownToggle(name.to_owned()))
    }
}

/// The value of each toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Toggles([bool; TOGGLES.len()]);

impl Default for Toggles {
    fn default() -> Self {
        Self(TOGGLES.map(|info| info.default))
    }
}

impl Toggles {
    #[must_use]
    pub fn is_on(&self, toggle: Toggle) -> bool {
        self.0[toggle as usize]
    }

    pub fn set(&mut self, toggle: Toggle, on: bool) {
        self.0[toggle as usize] = on;
    }

    /// Each toggle with its value, in the order of [`TOGGLES`].
    pub fn iter(&self) -> impl Iterator<Item = (&'static ToggleInfo, bool)> + '_ {
        TOGGLES.iter().zip(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_in_the_order_of_the_values_with_unique_names_and_keys() {
        for (index, info) in TOGGLES.iter().enumerate() {
            assert_eq!(info.toggle as usize, index, "{}", info.name);
            assert_eq!(info.name.parse::<Toggle>(), Ok(info.toggle));
            assert_eq!(
                Toggle::of_key(info.key.to_ascii_uppercase()),
                Some(info.toggle)
            );
            let same_name = TOGGLES
                .iter()
                .filter(|other| other.name == info.name)
                .count();
            let same_key = TOGGLES.iter().filter(|other| other.key == info.key).count();
            assert_eq!((same_name, same_key), (1, 1), "{}", info.name);
        }
    }

    #[test]
    fn toggles_start_with_their_defaults_and_change() {
        let mut toggles = Toggles::default();
        assert!(!toggles.is_on(Toggle::SmoothMovement));
        toggles.set(Toggle::SmoothMovement, true);
        assert!(toggles.is_on(Toggle::SmoothMovement));
        assert!("fast-mode".parse::<Toggle>().is_err());
    }
}
