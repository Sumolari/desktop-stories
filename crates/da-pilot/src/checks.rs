//! The checks of the game during a play.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use da_engine::{GameState, Position, world_file};
use da_formats::GameData;

/// A problem that a check found. Two problems with the same kind and signature are the
/// same problem, also in different plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub tick: u64,
    pub kind: String,
    pub signature: String,
    pub detail: String,
}

/// The words of a log line that tell a problem.
const BAD_WORDS: [&str; 8] = [
    "not implemented",
    "failed",
    "cannot be read",
    "too large",
    "does not load",
    "only the original data loads",
    "no item",
    "error",
];

/// The same text or found item can stay for this number of ticks.
const TEXT_TICKS: u64 = 80;

/// The game can stay inactive for this number of ticks when no screen is open.
const INACTIVE_TICKS: u32 = 20;

/// The hero can stay on a cell for this number of ticks in which the player walks.
const WALK_TICKS: u32 = 300;

/// The ticks between two checks of the world file.
const SAVE_TICKS: u64 = 400;

#[derive(Debug, Default)]
pub struct Checks {
    issues: Vec<Issue>,
    known: BTreeSet<(String, String)>,
    /// The tick since when a text or a found item waits for the player.
    waits: Option<u64>,
    /// The text or the found item.
    shown: Option<String>,
    next_save: u64,
    /// The ticks of the inactive game with no screen.
    inactive: u32,
    /// The place of the hero, and the ticks there in which the player walked.
    place: Option<(u16, Position)>,
    walks: u32,
}

impl Checks {
    /// Keeps a problem, once for each kind and signature.
    pub fn add(&mut self, tick: u64, kind: &str, signature: &str, detail: &str) {
        if self.known.insert((kind.to_owned(), signature.to_owned())) {
            self.issues.push(Issue {
                tick,
                kind: kind.to_owned(),
                signature: signature.to_owned(),
                detail: detail.to_owned(),
            });
        }
    }

    #[must_use]
    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }

    pub fn log_line(&mut self, tick: u64, line: &str) {
        // A text of the game can have any word in it.
        if line.ends_with("(press Enter)") {
            return;
        }
        let lower = line.to_lowercase();
        if BAD_WORDS.iter().any(|word| lower.contains(word)) {
            self.add(tick, "log", line, line);
        }
    }

    /// Looks at the state after a tick.
    pub fn state(&mut self, game: &GameData, state: &GameState) {
        self.waiting(state);
        self.hero(state);
        if state.tick >= self.next_save && world_file::can_save(state) {
            self.next_save = state.tick + SAVE_TICKS;
            self.save(game, state);
        }
    }

    /// Looks at the state of a tick in which no screen of the UI is open. `walks`: the
    /// player holds a walk key.
    pub fn play(&mut self, state: &GameState, walks: bool) {
        self.inactive = if state.controls.inactive {
            self.inactive + 1
        } else {
            0
        };
        let zone = format!("zone {}", state.world.zone);
        if self.inactive > INACTIVE_TICKS {
            self.add(
                state.tick,
                "the game stays paused",
                "no screen is open",
                &zone,
            );
        }
        let place = (state.world.zone, state.world.hero.position);
        if self.place != Some(place) {
            self.place = Some(place);
            self.walks = 0;
        }
        self.walks += u32::from(walks);
        if self.walks > WALK_TICKS {
            let detail = format!("{:?}", place.1);
            self.add(state.tick, "the hero does not move", &zone, &detail);
        }
    }

    fn waiting(&mut self, state: &GameState) {
        let shown = state
            .message
            .as_ref()
            .map(|message| message.text.clone())
            .or_else(|| {
                state
                    .found_item
                    .map(|(item, _)| format!("found item {item}"))
            });
        if shown != self.shown {
            self.waits = shown.is_some().then_some(state.tick);
            self.shown = shown;
        }
        if let (Some(since), Some(shown)) = (self.waits, &self.shown)
            && state.tick > since + TEXT_TICKS
        {
            let text = shown.clone();
            let place = format!("zone {}", state.world.zone);
            self.add(state.tick, "text does not close", &place, &text);
        }
    }

    fn hero(&mut self, state: &GameState) {
        let world = &state.world;
        // The title pictures of Yoda Stories are a zone without the hero.
        if world.yoda.is_some() && world.zone == da_engine::yoda::FIRST_ZONE {
            return;
        }
        let zone = world.current_zone();
        let at = world.hero.position;
        if at.x >= zone.width || at.y >= zone.height {
            self.add(
                state.tick,
                "hero outside the zone",
                &format!("zone {}", world.zone),
                &format!("{at:?}"),
            );
        }
    }

    /// The world file of the state opens again and gives the same world file.
    fn save(&mut self, game: &GameData, state: &GameState) {
        let place = format!("zone {}", state.world.zone);
        let Some(bytes) = world_file::save(state, game) else {
            self.add(state.tick, "save", "no world file", &place);
            return;
        };
        match world_file::load(&bytes, game, state.random.clone()) {
            Err(error) => {
                self.add(
                    state.tick,
                    "save",
                    &format!("does not open: {error}"),
                    &place,
                );
            }
            Ok(opened) => {
                let again = world_file::save(&opened, game);
                if again
                    .as_ref()
                    .is_none_or(|again| !same_after_open(&bytes, again))
                {
                    let at = again.map_or(0, |again| {
                        bytes.iter().zip(&again).take_while(|(a, b)| a == b).count()
                    });
                    self.add(
                        state.tick,
                        "save",
                        "the opened world is different",
                        &format!("{place}, byte {at} of {}", bytes.len()),
                    );
                }
            }
        }
    }
}

/// The last two words of a world file are the count and the 16-bit sum of the difficulty
/// list. "Abrir Mundo" empties the list when the sum is not above 0 as a signed word
/// (see [`world_file::load`]), so a world file of a long play saves another end.
fn same_after_open(saved: &[u8], again: &[u8]) -> bool {
    const LIST: usize = 4;
    let Some(start) = saved.len().checked_sub(LIST) else {
        return saved == again;
    };
    let sum = i16::from_le_bytes([saved[start + 2], saved[start + 3]]);
    saved == again
        || (sum <= 0
            && again.get(..start) == Some(&saved[..start])
            && again.get(start..) == Some(&[0; LIST][..]))
}

/// A number for the parts of the state that show a different play soon (FNV-1a).
#[must_use]
pub fn state_hash(state: &GameState) -> u64 {
    struct Hash(u64);
    impl std::fmt::Write for Hash {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            for byte in text.bytes() {
                self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
            Ok(())
        }
    }
    let world = &state.world;
    let mut hash = Hash(0xcbf2_9ce4_8422_2325);
    let written = write!(
        hash,
        "{} {:?} {} {:?} {:?} {:?} {:?}",
        state.tick,
        state.random,
        world.zone,
        world.hero,
        world.health,
        world.inventory,
        world.current_zone(),
    );
    debug_assert!(written.is_ok(), "the hash takes all text");
    hash.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_empties_a_difficulty_list_whose_sum_wrapped() {
        let wrapped = [7, 7, 3, 0, 0x10, 0x90];
        assert!(same_after_open(&wrapped, &[7, 7, 0, 0, 0, 0]));
        assert!(!same_after_open(&wrapped, &[7, 8, 0, 0, 0, 0]));
        assert!(!same_after_open(&wrapped, &[7, 7, 0, 0]));
        assert!(!same_after_open(&wrapped, &[7]));
        let kept = [7, 7, 3, 0, 30, 0];
        assert!(same_after_open(&kept, &kept));
        assert!(!same_after_open(&kept, &[7, 7, 0, 0, 0, 0]));
    }
}
