//! Player input: the buttons held during one tick, and input scripts that give them
//! for a whole run.
//!
//! An input script is a text file. `#` starts a comment. Lines:
//!
//! ```text
//! seed 42        random seed of the game (optional, default 0)
//! zone 8         start zone (optional, default 0)
//! 12 right       hold Right for 12 ticks
//! 3 -            hold nothing for 3 ticks
//! 4 up+left      hold Up and Left for 4 ticks
//! ```

use std::fmt;

use crate::rng::Rng;

/// The buttons held during one tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Buttons(u8);

const BUTTON_NAMES: [(Buttons, &str); 4] = [
    (Buttons::UP, "up"),
    (Buttons::DOWN, "down"),
    (Buttons::LEFT, "left"),
    (Buttons::RIGHT, "right"),
];

impl Buttons {
    pub const NONE: Self = Self(0);
    pub const UP: Self = Self(1);
    pub const DOWN: Self = Self(2);
    pub const LEFT: Self = Self(4);
    pub const RIGHT: Self = Self(8);

    #[must_use]
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl fmt::Display for Buttons {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = BUTTON_NAMES
            .iter()
            .filter(|(button, _)| self.contains(*button))
            .map(|(_, name)| *name)
            .collect();
        if names.is_empty() {
            f.write_str("-")
        } else {
            f.write_str(&names.join("+"))
        }
    }
}

impl std::str::FromStr for Buttons {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        if text == "-" {
            return Ok(Self::NONE);
        }
        text.split('+').try_fold(Self::NONE, |buttons, name| {
            BUTTON_NAMES
                .iter()
                .find(|(_, known)| *known == name)
                .map(|(button, _)| buttons.with(*button))
                .ok_or_else(|| format!("unknown button {name:?}"))
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub ticks: u32,
    pub buttons: Buttons,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InputScript {
    pub seed: u64,
    pub zone: u16,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

/// Longest held input of a random script, in ticks.
const RANDOM_SEGMENT_MAX: u64 = 40;

impl InputScript {
    /// # Errors
    /// Returns the first line that is not a valid directive or segment.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let mut script = Self::default();
        for (index, line) in text.lines().enumerate() {
            let error = |message: String| ParseError {
                line: index + 1,
                message,
            };
            let content = line.split('#').next().unwrap_or("").trim();
            let words: Vec<&str> = content.split_whitespace().collect();
            match words.as_slice() {
                [] => {}
                ["seed", value] => {
                    script.seed = value.parse().map_err(|e| error(format!("seed: {e}")))?;
                }
                ["zone", value] => {
                    script.zone = value.parse().map_err(|e| error(format!("zone: {e}")))?;
                }
                [ticks, buttons] => script.segments.push(Segment {
                    ticks: ticks
                        .parse()
                        .map_err(|e| error(format!("tick count: {e}")))?,
                    buttons: buttons.parse().map_err(error)?,
                }),
                _ => return Err(error(format!("cannot read {content:?}"))),
            }
        }
        Ok(script)
    }

    /// The buttons of each tick, in order.
    pub fn per_tick(&self) -> impl Iterator<Item = Buttons> + '_ {
        self.segments
            .iter()
            .flat_map(|segment| std::iter::repeat_n(segment.buttons, segment.ticks as usize))
    }

    /// A script of `total_ticks` ticks with random buttons held for random times:
    /// one direction most of the time, sometimes nothing, sometimes two directions.
    /// The same arguments always give the same script.
    #[must_use]
    pub fn random(seed: u64, zone: u16, total_ticks: u32) -> Self {
        let mut rng = Rng::new(seed);
        let mut segments = Vec::new();
        let mut remaining = total_ticks;
        while remaining > 0 {
            let length = u32::try_from(1 + rng.below(RANDOM_SEGMENT_MAX)).unwrap_or(1);
            let ticks = length.min(remaining);
            remaining -= ticks;
            let kind = rng.below(20);
            let mut direction = || {
                let index = usize::try_from(rng.below(4)).unwrap_or(0);
                BUTTON_NAMES[index].0
            };
            let buttons = match kind {
                0..=4 => Buttons::NONE,
                5..=17 => direction(),
                _ => direction().with(direction()),
            };
            segments.push(Segment { ticks, buttons });
        }
        Self {
            seed,
            zone,
            segments,
        }
    }
}

impl fmt::Display for InputScript {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "seed {}", self.seed)?;
        writeln!(f, "zone {}", self.zone)?;
        for segment in &self.segments {
            writeln!(f, "{} {}", segment.ticks, segment.buttons)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_directives_segments_and_comments() {
        let script =
            InputScript::parse("# test\nseed 42\nzone 8\n\n2 right # walk\n1 -\n3 up+left\n")
                .unwrap();
        assert_eq!((script.seed, script.zone), (42, 8));
        let ticks: Vec<Buttons> = script.per_tick().collect();
        let up_left = Buttons::UP.with(Buttons::LEFT);
        assert_eq!(
            ticks,
            [
                Buttons::RIGHT,
                Buttons::RIGHT,
                Buttons::NONE,
                up_left,
                up_left,
                up_left
            ]
        );
    }

    #[test]
    fn reports_the_bad_line() {
        let error = InputScript::parse("seed 1\n2 jump\n").unwrap_err();
        assert_eq!(error.line, 2);
        assert!(error.message.contains("jump"));
    }

    #[test]
    fn written_script_reads_back_the_same() {
        let script = InputScript::random(3, 8, 500);
        assert_eq!(InputScript::parse(&script.to_string()).unwrap(), script);
    }

    #[test]
    fn random_script_has_the_requested_length_and_repeats() {
        let script = InputScript::random(9, 0, 777);
        assert_eq!(script.per_tick().count(), 777);
        assert_eq!(script, InputScript::random(9, 0, 777));
        assert_ne!(script, InputScript::random(10, 0, 777));
    }
}
