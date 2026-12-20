//! The record of a play: everything that the play got from outside, in order, with its
//! times. The same record always gives the same play. One line for each step:
//!
//! - `t NS`: the time of the host clock at the start of the play;
//! - `a [NS]`: the game runs on by NS nanoseconds (without NS: as the last time);
//! - `f [NS]`: the same, and the UI draws a frame;
//! - `v WIDTH HEIGHT DPR TOP RIGHT BOTTOM LEFT TOUCH`: the size of the surface;
//! - `k down|up SHIFT CODE KEY`: a key;
//! - `p down|move|up|leave X Y`: the mouse, with its first button;
//! - `s TICK HASH`: the state of the game after the steps before it, to compare.

use std::time::Duration;

use da_ui_model::input::{
    InputEvent, Mods, PointerButton, PointerButtons, PointerKind, PointerPhase,
};
use da_ui_model::layout::{Insets, Viewport};

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Start(Duration),
    Advance(Duration),
    Frame(Duration),
    Viewport(Viewport),
    Input(InputEvent),
    State { tick: u64, hash: u64 },
}

/// A key event as a keyboard gives it.
#[must_use]
pub fn key(code: &str, name: &str, down: bool, shift: bool) -> InputEvent {
    InputEvent::Key {
        code: code.to_owned(),
        key: name.to_owned(),
        down,
        repeat: false,
        mods: Mods {
            shift,
            ..Mods::default()
        },
    }
}

/// An event of the mouse at a device pixel.
#[must_use]
pub fn mouse(phase: PointerPhase, x: f32, y: f32) -> InputEvent {
    InputEvent::Pointer {
        id: 1,
        kind: PointerKind::Mouse,
        phase,
        x,
        y,
        button: PointerButton::Primary,
        buttons: PointerButtons {
            primary: phase == PointerPhase::Down,
            ..PointerButtons::default()
        },
    }
}

const PHASES: [(&str, PointerPhase); 4] = [
    ("down", PointerPhase::Down),
    ("move", PointerPhase::Move),
    ("up", PointerPhase::Up),
    ("leave", PointerPhase::Leave),
];

/// Writes steps as lines.
#[derive(Debug, Default)]
pub struct Writer {
    last: Option<Duration>,
}

impl Writer {
    /// The line of `step`, with its end, or `None` for an input that the pilot never makes.
    pub fn line(&mut self, step: &Step) -> Option<String> {
        Some(match step {
            Step::Start(time) => format!("t {}\n", time.as_nanos()),
            Step::Advance(by) => self.time('a', *by),
            Step::Frame(by) => self.time('f', *by),
            Step::Viewport(v) => format!(
                "v {} {} {} {} {} {} {} {}\n",
                v.width,
                v.height,
                v.dpr,
                v.safe_area.top,
                v.safe_area.right,
                v.safe_area.bottom,
                v.safe_area.left,
                v.touch
            ),
            Step::Input(InputEvent::Key {
                code,
                key,
                down,
                mods,
                ..
            }) => {
                let change = if *down { "down" } else { "up" };
                format!("k {change} {} {code} {key}\n", mods.shift)
            }
            Step::Input(InputEvent::Pointer { phase, x, y, .. }) => {
                let (name, _) = PHASES.iter().find(|(_, each)| each == phase)?;
                format!("p {name} {x} {y}\n")
            }
            Step::Input(_) => return None,
            Step::State { tick, hash } => format!("s {tick} {hash:016x}\n"),
        })
    }

    fn time(&mut self, letter: char, by: Duration) -> String {
        if self.last.replace(by) == Some(by) {
            return format!("{letter}\n");
        }
        format!("{letter} {}\n", by.as_nanos())
    }
}

/// Reads lines back to steps.
#[derive(Debug, Default)]
pub struct Reader {
    last: Duration,
}

impl Reader {
    /// The step of a line, or `None` when the line is not valid (the last line after a
    /// crash can be only a part).
    pub fn step(&mut self, line: &str) -> Option<Step> {
        let (letter, rest) = line.split_once(' ').unwrap_or((line, ""));
        let mut words = rest.split(' ');
        let mut word = || words.next().filter(|word| !word.is_empty());
        Some(match letter {
            "t" => Step::Start(Duration::from_nanos(word()?.parse().ok()?)),
            "a" | "f" => {
                if let Some(by) = word() {
                    self.last = Duration::from_nanos(by.parse().ok()?);
                }
                if letter == "a" {
                    Step::Advance(self.last)
                } else {
                    Step::Frame(self.last)
                }
            }
            "v" => {
                let mut number = || word()?.parse::<f64>().ok();
                let mut viewport = Viewport::new(number()?, number()?, number()?);
                viewport.safe_area = Insets {
                    top: number()?,
                    right: number()?,
                    bottom: number()?,
                    left: number()?,
                };
                viewport.touch = word()?.parse().ok()?;
                Step::Viewport(viewport)
            }
            "k" => {
                let down = match word()? {
                    "down" => true,
                    "up" => false,
                    _ => return None,
                };
                let shift = word()?.parse().ok()?;
                let code = word()?;
                // The name of the Space key is a space: the split gives an empty word.
                let name = word().unwrap_or(" ");
                Step::Input(key(code, name, down, shift))
            }
            "p" => {
                let name = word()?;
                let (_, phase) = PHASES.into_iter().find(|(each, _)| *each == name)?;
                Step::Input(mouse(phase, word()?.parse().ok()?, word()?.parse().ok()?))
            }
            "s" => Step::State {
                tick: word()?.parse().ok()?,
                hash: u64::from_str_radix(word()?, 16).ok()?,
            },
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_read_back_from_their_lines() {
        let mut viewport = Viewport::new(900.5, 640.0, 2.0);
        viewport.safe_area.top = 28.0;
        let steps = [
            Step::Start(Duration::from_nanos(12_345)),
            Step::Viewport(viewport),
            Step::Advance(Duration::from_nanos(16_666_667)),
            Step::Frame(Duration::from_nanos(16_666_667)),
            Step::Frame(Duration::from_millis(3)),
            Step::Input(key("Space", " ", true, false)),
            Step::Input(key("ArrowUp", "ArrowUp", false, true)),
            Step::Input(mouse(PointerPhase::Down, 12.5, 7.0)),
            Step::Input(mouse(PointerPhase::Leave, 12.5, 7.0)),
            Step::State {
                tick: 40,
                hash: 0xab,
            },
        ];
        let mut writer = Writer::default();
        let text: String = steps.iter().filter_map(|step| writer.line(step)).collect();
        assert!(text.contains("a 16666667\nf\nf 3000000\n"), "{text}");
        let mut reader = Reader::default();
        let back: Vec<_> = text.lines().filter_map(|line| reader.step(line)).collect();
        assert_eq!(back, steps);
    }

    #[test]
    fn a_line_that_the_crash_cut_is_no_step() {
        let mut reader = Reader::default();
        for line in ["", "s 12", "k do", "p down 3", "v 900 640", "x"] {
            assert_eq!(reader.step(line), None, "{line}");
        }
    }
}
