//! The games that a [`crate::Play`] begins, for the autosave of a host (not in the original):
//! each game that starts or opens has its own number.

use crate::Play;

#[derive(Debug, Default)]
pub(crate) struct Games {
    begun: u64,
    won: bool,
    /// `None`: a world of a file that does not tell its size, or a world of the debug tools.
    pub(crate) world_size: Option<u16>,
    left: Option<Vec<u8>>,
}

impl Games {
    pub(crate) fn begins(&mut self, left: Option<Vec<u8>>) {
        self.begun += 1;
        self.won = false;
        self.world_size = None;
        self.left = left;
    }

    pub(crate) const fn won(&mut self) {
        self.won = true;
    }
}

impl Play {
    /// The number of the game in play: the count of the games that started or opened.
    #[must_use]
    pub const fn game_number(&self) -> u64 {
        self.games.begun
    }

    /// The player won the game in play.
    #[must_use]
    pub const fn game_is_won(&self) -> bool {
        self.games.won
    }

    /// The world file of the game before the game in play, as it was when the player left it;
    /// `None` when it could not be saved then, and after the first call.
    pub const fn take_left_game(&mut self) -> Option<Vec<u8>> {
        self.games.left.take()
    }

    /// A random number of the seed source ([`Play::set_seed_source`]).
    #[must_use]
    pub fn random_number(&self) -> Option<u64> {
        self.seed_source.map(|source| source())
    }
}
