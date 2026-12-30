//! The autosaves (not in the original): each game that starts has one save of its own, and
//! the UI writes it again and again, so that the player never loses a game. A won game loses
//! its autosave; a lost one keeps it. An opened autosave goes on in the same file; any other
//! opened file starts a new one.
//!
//! The game cannot be saved at all times (a speech, a zone change, the end of a world): then
//! the last file stays.

use std::time::Duration;

use da_formats::GameKind;
use da_frontend::Play;

use crate::save_name::{NameClock, SaveKind, save_name};
use crate::ui::HostRequest;

/// The time between two writes.
const INTERVAL: Duration = Duration::from_secs(5);
/// The world file takes about 3 ms on the Apple TV HD: a frame with nothing to draw makes it,
/// unless the frames drew for this long.
const LATEST: Duration = Duration::from_secs(15);

/// What the frame has to do besides the autosave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// The frame drew nothing.
    Idle,
    Busy,
    /// The program ends or goes to the background: write now.
    Leave,
}

/// What the autosave reads of the game in play.
pub trait KeptGame {
    fn number(&self) -> u64;
    fn is_won(&self) -> bool;
    fn take_left(&mut self) -> Option<Vec<u8>>;
    fn file(&self) -> Option<Vec<u8>>;
    fn game(&self) -> GameKind;
}

impl KeptGame for Play {
    fn number(&self) -> u64 {
        self.game_number()
    }

    fn is_won(&self) -> bool {
        self.game_is_won()
    }

    fn take_left(&mut self) -> Option<Vec<u8>> {
        self.take_left_game()
    }

    fn file(&self) -> Option<Vec<u8>> {
        self.world_file_now()
    }

    fn game(&self) -> GameKind {
        self.game_kind()
    }
}

/// The file of an autosave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutosaveFile {
    pub name: String,
    /// The date of the file when the player opened it, in ms since 1970; `None` for a new file.
    pub modified_ms: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Autosave {
    on: bool,
    game: u64,
    file: Option<AutosaveFile>,
    /// The bytes of the last write.
    kept: Vec<u8>,
    last: Duration,
    clock: NameClock,
    last_name: String,
}

impl Autosave {
    /// Autosaves are off until this call: tests and benchmarks leave no files.
    pub const fn turn_on(&mut self) {
        self.on = true;
    }

    pub const fn set_clock(&mut self, clock: NameClock) {
        self.clock = clock;
    }

    /// Another program changed the file of the game in play (the same saves on two devices):
    /// that file stays as it is, and this game goes on in a new one.
    pub fn use_new_file(&mut self) {
        self.file = None;
        self.kept.clear();
        self.last = Duration::ZERO;
    }

    /// The requests of the autosave at `time`. Call it after each frame. `opened`: the
    /// autosave that the player opened since the last call.
    pub fn follow(
        &mut self,
        play: &mut impl KeptGame,
        opened: Option<AutosaveFile>,
        moment: Moment,
        time: Duration,
    ) -> Vec<HostRequest> {
        if !self.on {
            return Vec::new();
        }
        let mut requests = Vec::new();
        if play.number() != self.game {
            if let Some(left) = play.take_left() {
                requests.extend(self.keep(left, play));
            }
            self.game = play.number();
            self.file = opened;
            self.kept.clear();
            self.last = time;
        }
        if play.is_won() {
            let won = self.file.take().map(|file| file.name);
            requests.extend(won.map(|name| HostRequest::DeleteSave { name }));
        } else if self.is_due(moment, time)
            && let Some(bytes) = play.file()
        {
            self.last = time;
            requests.extend(self.keep(bytes, play));
        }
        requests
    }

    fn is_due(&self, moment: Moment, time: Duration) -> bool {
        let age = time.saturating_sub(self.last);
        match moment {
            Moment::Leave => true,
            Moment::Idle => age >= INTERVAL,
            Moment::Busy => age >= LATEST,
        }
    }

    fn keep(&mut self, bytes: Vec<u8>, play: &impl KeptGame) -> Option<HostRequest> {
        if bytes == self.kept {
            return None;
        }
        self.kept.clone_from(&bytes);
        let (clock, last_name) = (self.clock, &mut self.last_name);
        let file = self.file.get_or_insert_with(|| {
            let now = clock.local_seconds();
            let name = save_name(play.game(), SaveKind::Automatic, now, |name| {
                name == last_name.as_str()
            });
            last_name.clone_from(&name);
            AutosaveFile {
                name,
                modified_ms: None,
            }
        });
        Some(HostRequest::KeepGame {
            name: file.name.clone(),
            bytes,
            modified_ms: file.modified_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        number: u64,
        won: bool,
        left: Option<Vec<u8>>,
        file: Option<Vec<u8>>,
    }

    impl Fake {
        fn begin(&mut self, file: u8) {
            self.number += 1;
            self.won = false;
            self.left = self.file.replace(vec![file]);
        }
    }

    impl KeptGame for Fake {
        fn number(&self) -> u64 {
            self.number
        }

        fn is_won(&self) -> bool {
            self.won
        }

        fn take_left(&mut self) -> Option<Vec<u8>> {
            self.left.take()
        }

        fn file(&self) -> Option<Vec<u8>> {
            self.file.clone()
        }

        fn game(&self) -> GameKind {
            GameKind::Yoda
        }
    }

    const FIRST: &str = "Yoda Stories autosave 1970-01-01 00.00.00.WLD";
    const SECOND: &str = "Yoda Stories autosave 1970-01-01 00.00.01.WLD";

    fn started() -> (Autosave, Fake) {
        let (mut autosave, mut play) = (Autosave::default(), Fake::default());
        autosave.turn_on();
        play.begin(1);
        assert_eq!(at(&mut autosave, &mut play, Moment::Idle, 1), []);
        (autosave, play)
    }

    fn at(
        autosave: &mut Autosave,
        play: &mut Fake,
        moment: Moment,
        seconds: u64,
    ) -> Vec<HostRequest> {
        autosave.follow(play, None, moment, Duration::from_secs(seconds))
    }

    fn keep(name: &str, byte: u8) -> HostRequest {
        HostRequest::KeepGame {
            name: name.to_owned(),
            bytes: vec![byte],
            modified_ms: None,
        }
    }

    #[test]
    fn without_the_host_there_are_no_autosaves() {
        let (mut autosave, mut play) = (Autosave::default(), Fake::default());
        play.begin(1);
        assert_eq!(at(&mut autosave, &mut play, Moment::Leave, 60), []);
    }

    #[test]
    fn a_changed_game_is_written_in_the_same_file_in_idle_frames() {
        let (mut autosave, mut play) = started();
        assert_eq!(at(&mut autosave, &mut play, Moment::Idle, 5), []);
        assert_eq!(at(&mut autosave, &mut play, Moment::Busy, 6), []);
        assert_eq!(
            at(&mut autosave, &mut play, Moment::Idle, 6),
            [keep(FIRST, 1)]
        );
        assert_eq!(at(&mut autosave, &mut play, Moment::Idle, 12), []);
        play.file = Some(vec![2]);
        assert_eq!(at(&mut autosave, &mut play, Moment::Busy, 26), []);
        assert_eq!(
            at(&mut autosave, &mut play, Moment::Busy, 27),
            [keep(FIRST, 2)]
        );
        play.file = Some(vec![3]);
        assert_eq!(
            at(&mut autosave, &mut play, Moment::Leave, 27),
            [keep(FIRST, 3)]
        );
    }

    #[test]
    fn a_game_that_cannot_be_saved_is_written_as_soon_as_it_can() {
        let (mut autosave, mut play) = started();
        play.file = None;
        assert_eq!(at(&mut autosave, &mut play, Moment::Leave, 20), []);
        play.file = Some(vec![2]);
        assert_eq!(
            at(&mut autosave, &mut play, Moment::Idle, 21),
            [keep(FIRST, 2)]
        );
    }

    #[test]
    fn a_new_game_writes_the_last_state_of_the_game_that_it_replaces() {
        let (mut autosave, mut play) = started();
        play.begin(9);
        assert_eq!(
            at(&mut autosave, &mut play, Moment::Busy, 2),
            [keep(FIRST, 1)]
        );
        assert_eq!(
            at(&mut autosave, &mut play, Moment::Idle, 7),
            [keep(SECOND, 9)]
        );
    }

    #[test]
    fn an_opened_autosave_goes_on_in_its_file() {
        let (mut autosave, mut play) = started();
        let opened = AutosaveFile {
            name: "AUTO0000000A.WLD".to_owned(),
            modified_ms: Some(70),
        };
        play.begin(9);
        autosave.follow(
            &mut play,
            Some(opened.clone()),
            Moment::Busy,
            Duration::from_secs(2),
        );
        assert_eq!(
            at(&mut autosave, &mut play, Moment::Leave, 3),
            [HostRequest::KeepGame {
                name: opened.name,
                bytes: vec![9],
                modified_ms: Some(70)
            }]
        );
    }

    #[test]
    fn a_won_game_loses_its_autosave_and_a_lost_game_keeps_it() {
        let (mut autosave, mut play) = started();
        at(&mut autosave, &mut play, Moment::Leave, 2);
        play.file = None;
        assert_eq!(at(&mut autosave, &mut play, Moment::Leave, 3), []);
        play.won = true;
        let name = FIRST.to_owned();
        assert_eq!(
            at(&mut autosave, &mut play, Moment::Busy, 4),
            [HostRequest::DeleteSave { name }]
        );
        assert_eq!(at(&mut autosave, &mut play, Moment::Leave, 90), []);
    }

    #[test]
    fn a_file_that_another_program_changed_stays() {
        let (mut autosave, mut play) = started();
        at(&mut autosave, &mut play, Moment::Leave, 2);
        autosave.use_new_file();
        assert_eq!(
            at(&mut autosave, &mut play, Moment::Idle, 6),
            [keep(SECOND, 1)]
        );
    }
}
