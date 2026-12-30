//! The won and lost games and the scores of each game. The original *Yoda Stories* has them
//! in section `OPTIONS` of its own profile. This program has one profile for the two games,
//! so each game has a section of its own. *Desktop Adventures* has no such numbers: its
//! `Count` in `OPTIONS` stops at a limit and decides the next worlds, so it is not one of
//! them.

use da_engine::GameEnd;
use da_formats::GameKind;
use da_formats::profile::Profile;

const WON: &str = "Count";
const LOST: &str = "LCount";
const HIGH_SCORE: &str = "HScore";
const LAST_SCORE: &str = "LScore";

/// The section of the profile for the values of `game` that the original profile of
/// *Desktop Adventures* does not have.
pub(crate) const fn section(game: GameKind) -> &'static str {
    match game {
        GameKind::Indy => "Desktop Adventures",
        GameKind::Yoda => "Yoda Stories",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Statistics {
    pub high_score: u16,
    pub last_score: u16,
    pub games_won: u16,
    pub games_lost: u16,
}

impl Statistics {
    pub(crate) fn read(profile: &Profile, game: GameKind) -> Self {
        let word = |key| u16::try_from(profile.int(section(game), key, 0)).unwrap_or(0);
        Self {
            high_score: word(HIGH_SCORE),
            last_score: word(LAST_SCORE),
            games_won: word(WON),
            games_lost: word(LOST),
        }
    }

    /// With no ended game, the profile stays as the original writes it.
    pub(crate) fn write(self, profile: &mut Profile, game: GameKind) {
        if self == Self::default() {
            return;
        }
        for (key, value) in [
            (WON, self.games_won),
            (LOST, self.games_lost),
            (HIGH_SCORE, self.high_score),
            (LAST_SCORE, self.last_score),
        ] {
            profile.set_int(section(game), key, i32::from(value));
        }
    }

    /// A game ended. `score` is that of the won screen.
    pub(crate) fn game_ended(&mut self, end: GameEnd, score: Option<u16>) {
        let count = match end {
            GameEnd::Won => &mut self.games_won,
            GameEnd::Lost => &mut self.games_lost,
        };
        *count = count.saturating_add(1);
        if let Some(score) = score {
            self.last_score = score;
            self.high_score = self.high_score.max(score);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_keeps_the_numbers_of_each_game_apart_from_the_options() {
        let original = "[OPTIONS]\r\nCount=4\r\n";
        for game in [GameKind::Indy, GameKind::Yoda] {
            let mut profile = Profile::parse(original);
            let mut statistics = Statistics::read(&profile, game);
            assert_eq!(statistics, Statistics::default());
            statistics.write(&mut profile, game);
            assert_eq!(profile.text(), original, "no ended game, no change");
            statistics.game_ended(GameEnd::Won, Some(700));
            statistics.game_ended(GameEnd::Won, Some(500));
            statistics.game_ended(GameEnd::Lost, None);
            statistics.write(&mut profile, game);
            let text = profile.text();
            assert!(text.starts_with(original), "{text}");
            let profile = Profile::parse(&text);
            let expected = Statistics {
                high_score: 700,
                last_score: 500,
                games_won: 2,
                games_lost: 1,
            };
            assert_eq!(Statistics::read(&profile, game), expected);
            let other = match game {
                GameKind::Indy => GameKind::Yoda,
                GameKind::Yoda => GameKind::Indy,
            };
            assert_eq!(Statistics::read(&profile, other), Statistics::default());
        }
    }
}
