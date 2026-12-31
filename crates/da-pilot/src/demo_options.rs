use std::fmt::Display;
use std::ops::RangeInclusive;
use std::str::FromStr;

use da_engine::{MAX_DIFFICULTY, MIN_DIFFICULTY};
use da_formats::{GameData, GameKind};
use da_frontend::WORLD_SIZES;

use crate::plan::game_of_name;
use crate::{Plan, Speed};

/// The most ticks of one game: about 3 hours. Of the worlds that the player won in tests of both
/// games, the longest took 41 201 ticks (2026-12-30).
const TICK_LIMIT: u64 = 60_000;

const GAME: &str = "--demo-game";
const SIZE: &str = "--demo-size";
const SEED: &str = "--demo-seed";
const DIFFICULTY: &str = "--demo-difficulty";
const TICKS: &str = "--demo-ticks";

const SMALL: u16 = *WORLD_SIZES.start();
const SIZES: [(&str, WorldSize); 4] = [
    ("small", WorldSize::Always(SMALL)),
    ("medium", WorldSize::Always(SMALL + 1)),
    ("large", WorldSize::Always(*WORLD_SIZES.end())),
    ("random", WorldSize::OfSeed),
];

/// The parameters of the games of a demo. Each game takes by chance what is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DemoOptions {
    pub game: Option<GameKind>,
    pub size: WorldSize,
    /// All the games then have this seed.
    pub seed: Option<i32>,
    pub difficulty: Option<u16>,
    /// The next game starts after this number of ticks, also when the world is not at its end.
    pub ticks: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldSize {
    Always(u16),
    /// The seed chooses it, as in the play test.
    OfSeed,
}

/// A demo is for people who look: they see the end of a small world sooner.
impl Default for WorldSize {
    fn default() -> Self {
        Self::Always(SMALL)
    }
}

impl DemoOptions {
    /// The arguments of the programs that set an option. Each needs a value.
    pub const FLAGS: [&str; 5] = [GAME, SIZE, SEED, DIFFICULTY, TICKS];

    pub(crate) fn plan(&self, game: &GameData, seed: i32) -> Plan {
        let plan = Plan::of_seed(game.kind, seed, Speed::Real);
        Plan {
            language: game.language,
            tick_limit: self.tick_limit(),
            looks_around: false,
            world_size: match self.size {
                WorldSize::Always(size) => size,
                WorldSize::OfSeed => plan.world_size,
            },
            difficulty: self.difficulty.unwrap_or(plan.difficulty),
            ..plan
        }
    }

    pub(crate) fn tick_limit(&self) -> u64 {
        self.ticks.unwrap_or(TICK_LIMIT)
    }

    /// Reads arguments of a program: flags of [`Self::FLAGS`] with their values.
    ///
    /// # Errors
    /// Tells the first wrong argument, and its good values.
    pub fn read<'a>(
        arguments: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self, String> {
        let mut options = Self::default();
        for (flag, value) in arguments {
            options
                .set(flag, value)
                .map_err(|good| format!("{flag} \"{value}\": the value must be {good}"))?;
        }
        Ok(options)
    }

    /// The error is the good values.
    fn set(&mut self, flag: &str, value: &str) -> Result<(), String> {
        match flag {
            GAME => self.game = Some(game_of_name(value).ok_or("indy or yoda")?),
            SIZE => {
                self.size = SIZES
                    .iter()
                    .find(|(name, _)| *name == value)
                    .map(|&(_, size)| size)
                    .ok_or("small, medium, large or random")?;
            }
            SEED => self.seed = Some(number(value, 0..=i32::MAX)?),
            DIFFICULTY => self.difficulty = Some(number(value, MIN_DIFFICULTY..=MAX_DIFFICULTY)?),
            TICKS => self.ticks = Some(number(value, 1..=TICK_LIMIT)?),
            _ => return Err(format!("for one of {}", Self::FLAGS.join(", "))),
        }
        Ok(())
    }
}

fn number<T: FromStr + PartialOrd + Display>(
    value: &str,
    good: RangeInclusive<T>,
) -> Result<T, String> {
    let number = value.parse().ok().filter(|number| good.contains(number));
    number.ok_or_else(|| format!("a number from {} to {}", good.start(), good.end()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_read_from_flags_in_any_order() {
        assert_eq!(
            DemoOptions::read([
                (SEED, "42"),
                (DIFFICULTY, "80"),
                (TICKS, "500"),
                (GAME, "yoda"),
                (SIZE, "large")
            ]),
            Ok(DemoOptions {
                game: Some(GameKind::Yoda),
                size: WorldSize::Always(3),
                seed: Some(42),
                difficulty: Some(80),
                ticks: Some(500),
            })
        );
        assert_eq!(DemoOptions::read([]), Ok(DemoOptions::default()));
    }

    #[test]
    fn a_wrong_value_is_an_error_with_the_good_values() {
        for (flag, value, good) in [
            (GAME, "zelda", "indy or yoda"),
            (SIZE, "9", "small, medium, large or random"),
            (SEED, "-1", "from 0 to 2147483647"),
            (SEED, "x", "from 0 to 2147483647"),
            (DIFFICULTY, "0", "from 1 to 100"),
            (TICKS, "0", "from 1 to 60000"),
            ("--demo-color", "red", "--demo-game"),
        ] {
            let error = DemoOptions::read([(flag, value)]).expect_err(value);
            assert!(error.starts_with(&format!("{flag} \"{value}\"")), "{error}");
            assert!(error.contains(good), "{error}");
        }
    }

    #[test]
    fn the_worlds_are_small_and_the_options_change_only_their_value() {
        let game = da_engine::test_game::game();
        // Seed 5 chooses a large world.
        let of_seed = Plan::of_seed(game.kind, 5, Speed::Real);
        let plan = |arguments: &[(&str, &str)]| {
            let options = DemoOptions::read(arguments.iter().copied()).expect("options");
            let plan = options.plan(&game, 5);
            (plan.world_size, plan.difficulty)
        };
        assert_eq!(of_seed.world_size, 3);
        assert_eq!(plan(&[]), (1, of_seed.difficulty));
        assert_eq!(plan(&[(SIZE, "random")]), (3, of_seed.difficulty));
        assert_eq!(plan(&[(SIZE, "medium")]), (2, of_seed.difficulty));
        assert_eq!(plan(&[(DIFFICULTY, "33")]), (1, 33));
    }
}
