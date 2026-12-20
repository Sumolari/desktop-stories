//! The pilot looks around in the UI during a play, as players do: it opens a screen, moves
//! in it, and closes it again.

use std::collections::VecDeque;

use da_ui_model::input::InputEvent;

use crate::hands::press;

/// The places to look at: the key that opens each, and the keys to press in it. They
/// change no setting and open no file box.
const PLACES: [(&str, &str, &[&str]); 5] = [
    (
        "Tab",
        "journal",
        &["ArrowDown", "ArrowUp", "KeyD", "KeyD", "KeyA"],
    ),
    ("KeyM", "map", &["ArrowRight", "ArrowDown"]),
    ("Escape", "options", &["ArrowDown", "ArrowDown", "ArrowUp"]),
    ("F1", "help", &["ArrowDown", "PageDown", "ArrowUp"]),
    ("KeyP", "pause", &[]),
];

/// The frames between two keys.
const FRAMES: u32 = 4;

/// The pilot tries to close the screens this number of times.
const CLOSE_TRIES: u32 = 20;

#[derive(Debug, Default)]
pub struct Look {
    pub place: &'static str,
    keys: VecDeque<&'static str>,
    frames: u32,
    closes: u32,
}

/// What the pilot does in this frame of a look.
#[derive(Debug, PartialEq)]
pub enum Next {
    Events(Vec<InputEvent>),
    Wait,
    Done,
    /// The screen does not close.
    Trapped,
}

impl Look {
    /// A look at one of the places; `choice` is any number.
    #[must_use]
    pub fn new(choice: u64) -> Self {
        let count = u64::try_from(PLACES.len()).unwrap_or(1);
        let index = usize::try_from(choice % count).unwrap_or(0);
        let (open, place, keys) = PLACES[index];
        Self {
            place,
            keys: std::iter::once(open).chain(keys.iter().copied()).collect(),
            frames: 0,
            closes: 0,
        }
    }

    /// Closes a screen that the game opened.
    #[must_use]
    pub fn closing() -> Self {
        Self {
            place: "a screen of the game",
            ..Self::default()
        }
    }

    /// The next frame: `screens` tells that a screen is open.
    pub fn next(&mut self, screens: bool, paused: bool) -> Next {
        self.frames += 1;
        if !self.frames.is_multiple_of(FRAMES) {
            return Next::Wait;
        }
        let mut events = Vec::new();
        if let Some(code) = self.keys.pop_front() {
            press(code, code, &mut events);
        } else if !screens && !paused {
            return Next::Done;
        } else if self.closes == CLOSE_TRIES {
            return Next::Trapped;
        } else {
            self.closes += 1;
            let code = if screens { "Escape" } else { "KeyP" };
            press(code, code, &mut events);
        }
        Next::Events(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_ends_when_the_screen_closes_and_tells_when_it_does_not() {
        let mut look = Look::new(0);
        let mut events = 0;
        loop {
            match look.next(events < 8, false) {
                Next::Events(_) => events += 1,
                Next::Wait => {}
                Next::Done => break,
                Next::Trapped => panic!("the screen closed"),
            }
        }
        let mut look = Look::new(1);
        assert!((0..1000).any(|_| look.next(true, false) == Next::Trapped));
    }
}
