//! What to play, as lines of `name value`.

use std::time::Duration;

/// The time of a play: how fast the pilot plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    /// The clock of the game goes on as fast as the computer can run it.
    Fast,
    /// The clock of the host, as for a player.
    Real,
}

/// How the player plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Style {
    /// It tries to win the world.
    Solve,
    /// It makes random choices: it walks around, uses items at random places and takes
    /// random goals, to find problems that a good play does not find.
    Roam,
}

impl Style {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Solve => "solve",
            Self::Roam => "roam",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub seed: i32,
    pub world_size: u16,
    pub difficulty: u16,
    pub tick_length: Duration,
    pub speed: Speed,
    /// The play stops after this number of ticks.
    pub tick_limit: u64,
    /// The pilot also opens the screens of the UI and pauses, at random times.
    pub looks_around: bool,
    pub style: Style,
}

impl Plan {
    /// The plan of a seed: the seed also chooses the options.
    #[must_use]
    pub fn of_seed(seed: i32, speed: Speed) -> Self {
        let number = seed.unsigned_abs();
        let pick = |options: &[u16], divisor: u32| {
            let count = u32::try_from(options.len()).unwrap_or(1);
            options[usize::try_from(number / divisor % count).unwrap_or(0)]
        };
        Self {
            seed,
            world_size: pick(&[1, 2, 3], 1),
            // Half of the plays have easy fights: the player then goes further.
            difficulty: pick(&[20, 20, 50, 80], 3),
            tick_length: da_engine::DEFAULT_TICK_LENGTH,
            speed,
            tick_limit: 40_000,
            looks_around: true,
            style: Style::Solve,
        }
    }

    #[must_use]
    pub fn to_text(&self) -> String {
        format!(
            "seed {}\nworld-size {}\ndifficulty {}\ntick-ms {}\nspeed {}\ntick-limit {}\nlooks-around {}\nstyle {}\n",
            self.seed,
            self.world_size,
            self.difficulty,
            self.tick_length.as_millis(),
            match self.speed {
                Speed::Fast => "fast",
                Speed::Real => "real",
            },
            self.tick_limit,
            self.looks_around,
            self.style.name(),
        )
    }

    /// Reads the lines of [`Self::to_text`]. A name that is not there keeps the value of
    /// [`Self::of_seed`].
    ///
    /// # Errors
    /// Tells the first line that is not valid.
    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut plan = Self::of_seed(0, Speed::Fast);
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            plan.read(line)
                .ok_or_else(|| format!("not a line of a plan: {line}"))?;
        }
        Ok(plan)
    }

    fn read(&mut self, line: &str) -> Option<()> {
        let (name, value) = line.trim().split_once(' ')?;
        match name {
            "seed" => self.seed = value.parse().ok()?,
            "world-size" => self.world_size = value.parse().ok()?,
            "difficulty" => self.difficulty = value.parse().ok()?,
            "tick-ms" => self.tick_length = Duration::from_millis(value.parse().ok()?),
            "speed" => {
                self.speed = match value {
                    "fast" => Speed::Fast,
                    "real" => Speed::Real,
                    _ => return None,
                }
            }
            "tick-limit" => self.tick_limit = value.parse().ok()?,
            "looks-around" => self.looks_around = value.parse().ok()?,
            "style" => {
                self.style = match value {
                    "solve" => Style::Solve,
                    "roam" => Style::Roam,
                    _ => return None,
                }
            }
            _ => return None,
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_reads_back_from_its_text() {
        let mut plan = Plan::of_seed(11, Speed::Real);
        plan.looks_around = false;
        plan.tick_limit = 7;
        plan.style = Style::Roam;
        assert_eq!(Plan::from_text(&plan.to_text()), Ok(plan));
    }

    #[test]
    fn a_wrong_line_is_an_error_that_names_it() {
        assert_eq!(
            Plan::from_text("seed 3\nspeed slow"),
            Err("not a line of a plan: speed slow".to_owned())
        );
        assert!(Plan::from_text("seed").is_err());
    }

    #[test]
    fn seeds_give_each_world_size_with_each_difficulty() {
        let plans: std::collections::BTreeSet<_> = (0..12)
            .map(|seed| Plan::of_seed(seed, Speed::Fast))
            .map(|plan| (plan.world_size, plan.difficulty))
            .collect();
        assert_eq!(plans.len(), 9);
    }
}
