//! The values that only Yoda Stories keeps between its worlds: the lost games, the scores
//! and the last planet. The original has them in section `OPTIONS` of its own profile, with
//! the count of won games. This program has one profile for the two games, so they are in a
//! section of their own.

use da_engine::{GameEnd, yoda};
use da_formats::profile::Profile;

const SECTION: &str = "Yoda Stories";
const WON: &str = "Count";
const LOST: &str = "LCount";
const HIGH_SCORE: &str = "HScore";
const LAST_SCORE: &str = "LScore";
const PLANET: &str = "Terrain";

/// The numbers of the "Statistics" dialog of Yoda Stories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Statistics {
    pub high_score: u16,
    pub last_score: u16,
    pub games_won: u16,
    pub games_lost: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct YodaRecord {
    pub statistics: Statistics,
    /// The planet of the last new world.
    pub planet: u16,
}

impl YodaRecord {
    pub fn read(profile: &Profile) -> Self {
        let word = |key, default: u16| {
            u16::try_from(profile.int(SECTION, key, i32::from(default))).unwrap_or(default)
        };
        let planet = word(PLANET, *yoda::PLANETS.start());
        Self {
            statistics: Statistics {
                high_score: word(HIGH_SCORE, 0),
                last_score: word(LAST_SCORE, 0),
                games_won: word(WON, 0),
                games_lost: word(LOST, 0),
            },
            planet: planet.clamp(*yoda::PLANETS.start(), *yoda::PLANETS.end()),
        }
    }

    pub fn write(&self, profile: &mut Profile) {
        let Statistics {
            high_score,
            last_score,
            games_won,
            games_lost,
        } = self.statistics;
        for (key, value) in [
            (WON, games_won),
            (LOST, games_lost),
            (HIGH_SCORE, high_score),
            (LAST_SCORE, last_score),
            (PLANET, self.planet),
        ] {
            profile.set_int(SECTION, key, i32::from(value));
        }
    }

    /// A game ended. `score` is that of the won screen.
    pub fn game_ended(&mut self, end: GameEnd, games_won: u16, score: Option<u16>) {
        let statistics = &mut self.statistics;
        statistics.games_won = games_won;
        if end == GameEnd::Lost {
            statistics.games_lost = statistics.games_lost.saturating_add(1);
        }
        if let Some(score) = score {
            statistics.last_score = score;
            statistics.high_score = statistics.high_score.max(score);
        }
    }
}

/// The planet of the world of a chosen seed: the seed alone decides it, as the rest of that
/// world.
pub(crate) fn planet_of_seed(seed: i32) -> u16 {
    let planets = i32::from(*yoda::PLANETS.end());
    u16::try_from(seed.rem_euclid(planets)).unwrap_or(0) + *yoda::PLANETS.start()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_keeps_the_record_apart_from_the_options_of_the_other_game() {
        let mut profile = Profile::parse("[OPTIONS]\r\nCount=4\r\n");
        let mut record = YodaRecord::read(&profile);
        assert_eq!((record.statistics.games_won, record.planet), (0, 1));
        record.game_ended(GameEnd::Won, 1, Some(700));
        record.game_ended(GameEnd::Won, 2, Some(500));
        record.game_ended(GameEnd::Lost, 2, None);
        record.planet = 3;
        record.write(&mut profile);
        let text = profile.text();
        assert!(text.contains("[OPTIONS]\r\nCount=4\r\n"), "{text}");
        let again = YodaRecord::read(&Profile::parse(&text));
        assert_eq!(again, record);
        assert_eq!(
            again.statistics,
            Statistics {
                high_score: 700,
                last_score: 500,
                games_won: 2,
                games_lost: 1,
            }
        );
    }

    #[test]
    fn the_seeds_give_all_planets() {
        let planets: Vec<u16> = (0..4).map(planet_of_seed).collect();
        assert_eq!(planets, [1, 2, 3, 1]);
    }
}
