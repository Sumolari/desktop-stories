//! The time that people need to read what the game shows.

use std::time::Duration;

use da_engine::{GameState, Message};
use da_frontend::TextBubble;

/// The Latin letters that a quick reader reads in a second. Subtitles use 12 to 20, and
/// about 4 Japanese letters.
const LETTERS_IN_SECOND: u32 = 24;
const FIRST_JAPANESE: char = '\u{3000}';
const JAPANESE_LETTER: u32 = 3;
/// The time to see that a text is there.
const NOTICE: Duration = Duration::from_millis(500);
/// The time that a found item or the map shows.
const LOOK_AT: Duration = Duration::from_millis(1500);
/// The lines that the bubble of the original shows.
const SHOWN_LINES: usize = 5;
/// The bubble scrolls when the reader is at this one of its lines.
const SCROLL_AT_LINE: usize = 3;

/// What waits for the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    Text(Message),
    Item,
    Map,
}

impl Shown {
    pub fn of(state: &GameState) -> Option<Self> {
        if let Some(message) = &state.message {
            Some(Self::Text(message.clone()))
        } else if state.found_item.is_some() {
            Some(Self::Item)
        } else {
            state.controls.map_open.then_some(Self::Map)
        }
    }
}

/// What a reader does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// Nothing shows, or the reader is at its end.
    Done,
    Reads,
    /// The text goes up by one line.
    Scrolls,
}

/// Reads the texts of the game, at the speed of a person.
#[derive(Debug, Default)]
pub struct Reader {
    shown: Option<(Shown, Duration)>,
}

impl Reader {
    /// `bubble`: the bubble of the text that shows.
    pub fn read(
        &mut self,
        shown: Option<Shown>,
        bubble: Option<&TextBubble>,
        time: Duration,
    ) -> Reading {
        let Some(shown) = shown else {
            self.shown = None;
            return Reading::Done;
        };
        let since = match &self.shown {
            Some((before, since)) if *before == shown => *since,
            _ => time,
        };
        let is_text = matches!(shown, Shown::Text(_));
        self.shown = Some((shown, since));
        let gone = time.saturating_sub(since);
        let bubble = match bubble {
            Some(bubble) if is_text => bubble,
            _ if gone < LOOK_AT => return Reading::Reads,
            _ => return Reading::Done,
        };
        let lines = bubble.last_scroll + SHOWN_LINES;
        let whole = reading_time(&bubble.text);
        if bubble.scroll < bubble.last_scroll {
            let next = bubble.scroll + SCROLL_AT_LINE;
            if gone >= NOTICE + part(whole, next, lines) {
                return Reading::Scrolls;
            }
            return Reading::Reads;
        }
        if gone >= NOTICE + whole {
            Reading::Done
        } else {
            Reading::Reads
        }
    }

    /// The text closes: the next text is a new one, also with the same words.
    pub fn closes(&mut self) {
        self.shown = None;
    }
}

fn reading_time(text: &str) -> Duration {
    let letters: u32 = text
        .chars()
        .map(|letter| {
            if letter < FIRST_JAPANESE {
                1
            } else {
                JAPANESE_LETTER
            }
        })
        .sum();
    Duration::from_secs(1) * letters / LETTERS_IN_SECOND
}

fn part(whole: Duration, lines: usize, of: usize) -> Duration {
    let count = |lines: usize| u32::try_from(lines).unwrap_or(u32::MAX);
    whole * count(lines) / count(of).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bubble(letters: usize, scroll: usize, last_scroll: usize) -> TextBubble {
        TextBubble {
            text: "a".repeat(letters),
            anchor_x: 0,
            anchor_y: 0,
            scroll,
            last_scroll,
            item: None,
        }
    }

    fn text(text: &str) -> Shown {
        Shown::Text(Message {
            anchor: da_engine::Point { x: 0, y: 0 },
            text: text.to_owned(),
            game_dialog: false,
            gives: None,
        })
    }

    #[test]
    fn a_long_text_scrolls_line_by_line_before_it_closes() {
        let mut reader = Reader::default();
        let mut scroll = 0;
        let mut times = Vec::new();
        for ms in (0..60_000).step_by(50) {
            let time = Duration::from_millis(ms);
            match reader.read(Some(text("long")), Some(&bubble(480, scroll, 5)), time) {
                Reading::Reads => {}
                Reading::Scrolls => {
                    scroll += 1;
                    times.push(ms);
                }
                Reading::Done => {
                    times.push(ms);
                    break;
                }
            }
        }
        // 480 letters in 20 s: 2 s for each of the 10 lines.
        assert_eq!(times, [6500, 8500, 10_500, 12_500, 14_500, 20_500]);
    }

    #[test]
    fn the_same_text_again_is_read_again() {
        let short = bubble(2, 0, 0);
        let mut reader = Reader::default();
        let late = Duration::from_secs(5);
        let mut read = |time| reader.read(Some(text("No")), Some(&short), time);
        assert_eq!(read(Duration::ZERO), Reading::Reads);
        assert_eq!(read(late), Reading::Done);
        reader.closes();
        let again = reader.read(Some(text("No")), Some(&short), late);
        assert_eq!(again, Reading::Reads);
    }

    #[test]
    fn with_nothing_on_the_screen_there_is_nothing_to_read() {
        let mut reader = Reader::default();
        assert_eq!(reader.read(None, None, Duration::ZERO), Reading::Done);
    }
}
