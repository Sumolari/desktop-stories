//! Debug builds, `--perf`: a scripted keyboard walks, opens the journal and goes through its
//! tabs, and opens Options, while the app measures the frames of each step and logs them,
//! as the `--perf-journal` script of the Apple apps does. One `perf:` line for each step;
//! `perf-slow:` for each frame with more than [`SLOW_MS`] of work, `perf-late:` for each
//! interval over [`LATE_MS`]. The work of a frame does not count the wait for a free surface
//! texture (the display and the GPU are behind); `wait` gives it.

use da_ui_host::Timing;
use da_ui_model::input::{InputEvent, Mods};

/// The frame work above which a frame is slow.
const SLOW_MS: f64 = 8.0;
/// The frame interval above which a frame is late.
const LATE_MS: f64 = 30.0;

/// A key that goes down `at` seconds into its step and up `hold` seconds later.
struct Press {
    at: f64,
    hold: f64,
    code: &'static str,
    key: &'static str,
}

struct Step {
    name: &'static str,
    /// The start in seconds after the first frame.
    start: f64,
    presses: &'static [Press],
}

const fn press(at: f64, code: &'static str, key: &'static str) -> Press {
    Press {
        at,
        hold: 0.1,
        code,
        key,
    }
}

const fn hold(hold: f64, code: &'static str, key: &'static str) -> Press {
    Press {
        at: 0.0,
        hold,
        code,
        key,
    }
}

const STEPS: [Step; 15] = [
    Step {
        name: "game, no input",
        start: 0.0,
        presses: &[],
    },
    Step {
        name: "walk right",
        start: 4.0,
        presses: &[hold(1.5, "KeyD", "d")],
    },
    Step {
        name: "walk left",
        start: 6.0,
        presses: &[hold(1.5, "KeyA", "a")],
    },
    Step {
        name: "journal opens",
        start: 8.0,
        presses: &[press(0.0, "Tab", "Tab")],
    },
    Step {
        name: "journal, no input",
        start: 10.0,
        presses: &[],
    },
    Step {
        name: "journal tabs",
        start: 12.0,
        presses: &[
            press(0.0, "Digit2", "2"),
            press(1.5, "Digit3", "3"),
            press(3.0, "Digit1", "1"),
        ],
    },
    Step {
        name: "journal closes",
        start: 16.0,
        presses: &[press(0.0, "Escape", "Escape")],
    },
    Step {
        name: "options open",
        start: 18.0,
        presses: &[press(0.0, "Escape", "Escape")],
    },
    Step {
        name: "options, no input",
        start: 20.0,
        presses: &[],
    },
    Step {
        name: "options close",
        start: 23.0,
        presses: &[press(0.0, "Escape", "Escape")],
    },
    Step {
        name: "options open again",
        start: 25.0,
        presses: &[press(0.0, "Escape", "Escape")],
    },
    Step {
        name: "options close again",
        start: 27.0,
        presses: &[press(0.0, "Escape", "Escape")],
    },
    Step {
        name: "options open, third time",
        start: 29.0,
        presses: &[press(0.0, "Escape", "Escape")],
    },
    Step {
        name: "options close, third time",
        start: 31.0,
        presses: &[press(0.0, "Escape", "Escape")],
    },
    Step {
        name: "end",
        start: 33.0,
        presses: &[],
    },
];

/// The measures of the step that runs.
#[derive(Default)]
struct Measures {
    intervals: Vec<f64>,
    work: Vec<f64>,
    waits: Vec<f64>,
    timing: Timing,
}

#[derive(Default)]
pub struct PerfScript {
    /// The time in ms of the first frame.
    begin: Option<f64>,
    step: usize,
    /// The key events still to send, with their times in ms after `begin`, in time order.
    keys: Vec<(f64, InputEvent)>,
    last_start: Option<f64>,
    measures: Measures,
}

impl PerfScript {
    pub fn new() -> Self {
        let mut keys: Vec<(f64, InputEvent)> = STEPS
            .iter()
            .flat_map(|step| {
                step.presses.iter().flat_map(|press| {
                    let down = (step.start + press.at) * 1000.0;
                    [
                        (down, key(press, true)),
                        (down + press.hold * 1000.0, key(press, false)),
                    ]
                })
            })
            .collect();
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            keys,
            ..Self::default()
        }
    }

    /// The key events due at `now_ms`, at the start of a frame.
    pub fn due_keys(&mut self, now_ms: f64) -> Vec<InputEvent> {
        let begin = *self.begin.get_or_insert(now_ms);
        let due = self
            .keys
            .iter()
            .take_while(|(at, _)| *at <= now_ms - begin)
            .count();
        self.keys.drain(..due).map(|(_, event)| event).collect()
    }

    /// Counts a frame that started at `start` and ended at `end` (ms) with the host timing
    /// `timing` of its frames. Gives false at the end of the script.
    pub fn frame(&mut self, start: f64, end: f64, timing: &Timing) -> bool {
        let begin = self.begin.unwrap_or(start);
        let at = (start - begin) / 1000.0;
        let interval = self.last_start.map(|last| start - last);
        self.last_start = Some(start);
        while STEPS
            .get(self.step + 1)
            .is_some_and(|next| at >= next.start)
        {
            self.log_step();
            self.step += 1;
            self.measures = Measures::default();
        }
        if self.step + 1 >= STEPS.len() {
            return false;
        }
        let name = STEPS[self.step].name;
        let step_at = at - STEPS[self.step].start;
        let wait = timing.last_wait;
        let work = end - start - wait;
        let parts = || {
            let [ui, fog, upload, draw, present] = timing.last;
            format!(
                "ui fog upload draw present warm wait {ui:.1} {fog:.1} {upload:.1} {draw:.1} \
                 {present:.1} {:.1} {wait:.1}",
                timing.last_warm
            )
        };
        if work > SLOW_MS {
            println!(
                "perf-slow: {name} +{step_at:.2} s: work {work:.1} ms; {}",
                parts()
            );
        }
        if let Some(interval) = interval {
            if interval > LATE_MS {
                println!(
                    "perf-late: {name} +{step_at:.2} s: interval {interval:.1} ms; last {}",
                    parts()
                );
            }
            self.measures.intervals.push(interval);
        }
        self.measures.work.push(work);
        self.measures.waits.push(wait);
        let sum = &mut self.measures.timing;
        sum.frames += timing.frames;
        sum.pictures += timing.pictures;
        sum.scenes += timing.scenes;
        for (part, ms) in sum.parts.iter_mut().zip(timing.parts) {
            *part += ms;
        }
        true
    }

    #[expect(clippy::cast_precision_loss, reason = "a count of frames")]
    fn log_step(&self) {
        let measures = &self.measures;
        let seconds = measures.intervals.iter().sum::<f64>() / 1000.0;
        let fps = if seconds > 0.0 {
            measures.intervals.len() as f64 / seconds
        } else {
            0.0
        };
        let (interval, work, wait) = (
            Spread::of(&measures.intervals),
            Spread::of(&measures.work),
            Spread::of(&measures.waits),
        );
        println!(
            "perf: {}: {fps:.1} fps; interval p50 {:.1} p95 {:.1} max {:.1} ms; work mean {:.2} \
             p95 {:.2} max {:.2} ms; wait p95 {:.1} max {:.1}; {}",
            STEPS[self.step].name,
            interval.p50,
            interval.p95,
            interval.max,
            work.mean,
            work.p95,
            work.max,
            wait.p95,
            wait.max,
            measures.timing.summary()
        );
    }
}

fn key(press: &Press, down: bool) -> InputEvent {
    InputEvent::Key {
        code: press.code.to_owned(),
        key: press.key.to_owned(),
        down,
        repeat: false,
        mods: Mods::default(),
    }
}

#[derive(Default)]
struct Spread {
    mean: f64,
    p50: f64,
    p95: f64,
    max: f64,
}

impl Spread {
    #[expect(clippy::cast_precision_loss, reason = "a count of frames")]
    fn of(values: &[f64]) -> Self {
        if values.is_empty() {
            return Self::default();
        }
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        let at = |percent: usize| sorted[(sorted.len() - 1) * percent / 100];
        Self {
            mean: values.iter().sum::<f64>() / values.len() as f64,
            p50: at(50),
            p95: at(95),
            max: sorted[sorted.len() - 1],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_go_down_and_up_at_their_times() {
        let mut script = PerfScript::new();
        assert!(script.due_keys(1000.0).is_empty(), "the first frame");
        let walk = script.due_keys(5000.0);
        assert!(
            matches!(&walk[..], [InputEvent::Key { code, down: true, .. }] if code == "KeyD"),
            "{walk:?}"
        );
        let up = script.due_keys(6600.0);
        assert!(
            matches!(&up[..], [InputEvent::Key { code, down: false, .. }] if code == "KeyD"),
            "{up:?}"
        );
    }

    #[test]
    fn the_script_ends_at_its_last_step() {
        let mut script = PerfScript::new();
        let timing = Timing::default();
        script.due_keys(0.0);
        assert!(script.frame(0.0, 1.0, &timing));
        assert!(!script.frame(34_000.0, 34_001.0, &timing));
    }

    #[test]
    fn a_spread_gives_the_middle_and_the_top() {
        let values: Vec<f64> = (1..=100).map(f64::from).collect();
        let spread = Spread::of(&values);
        assert_eq!((spread.p50, spread.p95, spread.max), (50.0, 95.0, 100.0));
        assert!((spread.mean - 50.5).abs() < 1e-9);
    }
}
