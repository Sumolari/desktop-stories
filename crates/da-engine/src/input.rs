//! Player input: the buttons held during one tick, and input scripts that give them
//! for a whole run.
//!
//! An input script is a text file. `#` starts a comment. Lines:
//!
//! ```text
//! seed 42        random seed of the game (optional, default 0)
//! zone 8         start zone (optional, default 0)
//! tick 140       tick length in milliseconds, 96 to 185 (optional, default 140)
//! difficulty 50  difficulty, 1 to 100 (optional, default 50)
//! weapon 449     equip the weapon whose item is tile 449, the whip (optional, default
//!                none)
//! item 696       give the hero item 696 at the start (optional, one line per item)
//! random c       random generator (optional): `c` (default) for the C library rand() of
//!                the original, `splitmix` for SplitMix64, or `sequence 5 0 32767` for
//!                these numbers again and again, to debug a run
//! 12 right       hold Right for 12 ticks
//! 3 -            hold nothing for 3 ticks
//! 4 up+left      hold Up and Left for 4 ticks
//! 1 action       press the action button (closes a message)
//! 4 push+left    push the object on the left
//! 4 attack       attack with the weapon, which takes 4 ticks
//! drop 696       drop item 696 on the hero before the next tick
//! ```

use std::fmt;
use std::time::Duration;

use da_formats::GameData;

use crate::random::RandomKind;
use crate::rng::Rng;
use crate::state::{GameState, Tick};

/// The buttons held during one tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Buttons(u8);

const BUTTON_NAMES: [(Buttons, &str); 7] = [
    (Buttons::UP, "up"),
    (Buttons::DOWN, "down"),
    (Buttons::LEFT, "left"),
    (Buttons::RIGHT, "right"),
    (Buttons::ACTION, "action"),
    (Buttons::PUSH, "push"),
    (Buttons::ATTACK, "attack"),
];
const DIRECTIONS: [Buttons; 4] = [Buttons::UP, Buttons::DOWN, Buttons::LEFT, Buttons::RIGHT];

impl Buttons {
    pub const NONE: Self = Self(0);
    pub const UP: Self = Self(1);
    pub const DOWN: Self = Self(2);
    pub const LEFT: Self = Self(4);
    pub const RIGHT: Self = Self(8);
    /// Closes messages. Later also for using items.
    pub const ACTION: Self = Self(16);
    /// Held with a direction to push the object ahead. The original game uses Shift.
    pub const PUSH: Self = Self(32);
    /// Attacks with the equipped weapon. The original game uses Space or Insert.
    pub const ATTACK: Self = Self(64);

    #[must_use]
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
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
pub enum Segment {
    /// Hold `buttons` for `ticks` ticks.
    Hold { ticks: u32, buttons: Buttons },
    /// Drop `item` from the inventory on the hero, before the next tick.
    Drop { item: u16 },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InputScript {
    pub seed: u64,
    pub zone: u16,
    /// `None` keeps the default of the game state.
    pub tick_length: Option<Duration>,
    /// `None` keeps the default of the game state.
    pub difficulty: Option<u16>,
    /// The item of the weapon to equip at the start.
    pub weapon: Option<u16>,
    /// The inventory at the start.
    pub items: Vec<u16>,
    /// The random generator, made from the seed.
    pub random: RandomKind,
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
/// Longest press of the action button in a random script, in ticks.
const ACTION_PRESS_TICKS: u32 = 2;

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
                ["tick", value] => {
                    let milliseconds = value.parse().map_err(|e| error(format!("tick: {e}")))?;
                    script.tick_length = Some(Duration::from_millis(milliseconds));
                }
                ["random", "c"] => script.random = RandomKind::CLibrary,
                ["random", "splitmix"] => script.random = RandomKind::SplitMix,
                ["random", "sequence", values @ ..] => {
                    script.random = RandomKind::Sequence(
                        values
                            .iter()
                            .map(|value| value.parse())
                            .collect::<Result<_, _>>()
                            .map_err(|e| error(format!("random sequence: {e}")))?,
                    );
                }
                ["difficulty", value] => {
                    script.difficulty = Some(
                        value
                            .parse()
                            .map_err(|e| error(format!("difficulty: {e}")))?,
                    );
                }
                ["weapon", value] => {
                    script.weapon = Some(value.parse().map_err(|e| error(format!("weapon: {e}")))?);
                }
                ["item", value] => {
                    script
                        .items
                        .push(value.parse().map_err(|e| error(format!("item: {e}")))?);
                }
                ["drop", value] => script.segments.push(Segment::Drop {
                    item: value.parse().map_err(|e| error(format!("drop: {e}")))?,
                }),
                [ticks, buttons] => script.segments.push(Segment::Hold {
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

    /// The state at the start of the run: zone, random generator, tick length,
    /// difficulty, weapon and items of the script.
    /// Returns `None` if the zone does not exist or has no free cell, or if no character
    /// has the weapon item.
    #[must_use]
    pub fn start(&self, game: &GameData) -> Option<GameState> {
        let mut state = GameState::with_random(game, self.zone, self.random.build(self.seed))?;
        if let Some(length) = self.tick_length {
            state.set_tick_length(length);
        }
        if let Some(difficulty) = self.difficulty {
            state.world.set_difficulty(difficulty);
        }
        if let Some(item) = self.weapon
            && !state.world.equip_weapon(game, item)
        {
            return None;
        }
        state.world.inventory.extend(&self.items);
        Some(state)
    }

    /// The buttons of each tick, in order. Drops are not in it: use [`InputScript::run`]
    /// for them.
    pub fn per_tick(&self) -> impl Iterator<Item = Buttons> + '_ {
        self.segments.iter().flat_map(|segment| match *segment {
            Segment::Hold { ticks, buttons } => std::iter::repeat_n(buttons, ticks as usize),
            Segment::Drop { .. } => std::iter::repeat_n(Buttons::NONE, 0),
        })
    }

    /// Runs the script from `start` and returns every tick. The events of a drop come
    /// first in the tick after it; a drop after the last tick has no effect.
    #[must_use]
    pub fn run(&self, game: &GameData, start: &GameState) -> Vec<Tick> {
        let mut state = start.clone();
        let mut dropped = Vec::new();
        let mut ticks = Vec::new();
        for segment in &self.segments {
            match *segment {
                Segment::Drop { item } => dropped.extend(state.drop_item_on_hero(game, item)),
                Segment::Hold {
                    ticks: count,
                    buttons,
                } => {
                    for _ in 0..count {
                        let mut tick = state.step(game, buttons);
                        tick.events.splice(0..0, dropped.drain(..));
                        state = tick.state.clone();
                        ticks.push(tick);
                    }
                }
            }
        }
        ticks
    }

    /// A script of `total_ticks` ticks with random buttons held for random times:
    /// one direction most of the time, sometimes nothing, sometimes two directions,
    /// sometimes a short press of the action button.
    /// The same arguments always give the same script.
    #[must_use]
    pub fn random(seed: u64, zone: u16, total_ticks: u32) -> Self {
        let mut rng = Rng::new(seed);
        let mut segments = Vec::new();
        let mut remaining = total_ticks;
        while remaining > 0 {
            let length = u32::try_from(1 + rng.below(RANDOM_SEGMENT_MAX)).unwrap_or(1);
            let kind = rng.below(20);
            let mut direction = || {
                let index = usize::try_from(rng.below(4)).unwrap_or(0);
                DIRECTIONS[index]
            };
            let (length, buttons) = match kind {
                0..=4 => (length, Buttons::NONE),
                5..=16 => (length, direction()),
                17..=18 => (length, direction().with(direction())),
                // A short press, as a player closes a message.
                _ => (length.min(ACTION_PRESS_TICKS), Buttons::ACTION),
            };
            let ticks = length.min(remaining);
            remaining -= ticks;
            segments.push(Segment::Hold { ticks, buttons });
        }
        Self {
            seed,
            zone,
            tick_length: None,
            difficulty: None,
            weapon: None,
            items: Vec::new(),
            random: RandomKind::default(),
            segments,
        }
    }
}

impl fmt::Display for InputScript {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "seed {}", self.seed)?;
        writeln!(f, "zone {}", self.zone)?;
        if let Some(length) = self.tick_length {
            writeln!(f, "tick {}", length.as_millis())?;
        }
        if let Some(difficulty) = self.difficulty {
            writeln!(f, "difficulty {difficulty}")?;
        }
        if let Some(item) = self.weapon {
            writeln!(f, "weapon {item}")?;
        }
        for item in &self.items {
            writeln!(f, "item {item}")?;
        }
        match &self.random {
            RandomKind::CLibrary => {}
            RandomKind::SplitMix => writeln!(f, "random splitmix")?,
            RandomKind::Sequence(values) => {
                let values: Vec<String> = values.iter().map(u16::to_string).collect();
                writeln!(f, "random sequence {}", values.join(" "))?;
            }
        }
        for segment in &self.segments {
            match segment {
                Segment::Hold { ticks, buttons } => writeln!(f, "{ticks} {buttons}")?,
                Segment::Drop { item } => writeln!(f, "drop {item}")?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_directives_segments_and_comments() {
        let script = InputScript::parse(
            "# test\nseed 42\nzone 8\ntick 96\ndifficulty 70\n\n2 right # walk\n1 -\n3 up+left\n",
        )
        .unwrap();
        assert_eq!((script.seed, script.zone), (42, 8));
        assert_eq!(script.tick_length, Some(Duration::from_millis(96)));
        assert_eq!(script.difficulty, Some(70));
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
    fn chooses_and_writes_the_random_generator() {
        for (line, kind) in [
            ("random c", RandomKind::CLibrary),
            ("random splitmix", RandomKind::SplitMix),
            (
                "random sequence 5 0 32767",
                RandomKind::Sequence(vec![5, 0, 32767]),
            ),
        ] {
            let script = InputScript::parse(line).unwrap();
            assert_eq!(script.random, kind);
            assert_eq!(InputScript::parse(&script.to_string()).unwrap(), script);
        }
        assert!(InputScript::parse("random sequence 1 x").is_err());
        assert!(InputScript::parse("random dice").is_err());
    }

    #[test]
    fn random_script_has_the_requested_length_and_repeats() {
        let script = InputScript::random(9, 0, 777);
        assert_eq!(script.per_tick().count(), 777);
        assert_eq!(script, InputScript::random(9, 0, 777));
        assert_ne!(script, InputScript::random(10, 0, 777));
    }
}
