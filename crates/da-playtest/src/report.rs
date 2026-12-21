//! The report of a run: the endings, and the problems in groups.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use da_pilot::{Ending, Issue, PlayResult, Style};

/// The plays that the report names for each problem, and that keep their files.
pub const EXAMPLES: usize = 3;

/// One play of the run.
#[derive(Debug, Clone)]
pub struct Played {
    pub style: Style,
    pub folder: PathBuf,
    pub result: Option<PlayResult>,
    /// The problems of the play and of its process.
    pub issues: Vec<Issue>,
    pub memory: u64,
    pub time: Duration,
}

#[derive(Debug, Default)]
struct Group {
    count: usize,
    detail: String,
    examples: Vec<(PathBuf, u64)>,
}

#[derive(Debug, Default)]
pub struct Report {
    plays: usize,
    ticks: u64,
    time: Duration,
    endings: BTreeMap<(Style, &'static str), usize>,
    groups: BTreeMap<(String, String), Group>,
    memory: u64,
    slowest_frame: f64,
    slow_frames: Vec<f64>,
}

impl Report {
    /// Adds a play. Gives whether the report names its folder, so that the files stay.
    pub fn add(&mut self, play: &Played) -> bool {
        self.plays += 1;
        self.time += play.time;
        self.memory = self.memory.max(play.memory);
        let ending = play.result.as_ref().map_or("no result", |result| {
            self.ticks += result.ticks;
            self.slowest_frame = self.slowest_frame.max(result.slowest_frame);
            self.slow_frames.push(result.slow_frame);
            result.ending.name()
        });
        *self.endings.entry((play.style, ending)).or_default() += 1;
        let mut named = false;
        for issue in &play.issues {
            let group = self
                .groups
                .entry((issue.kind.clone(), issue.signature.clone()))
                .or_default();
            group.count += 1;
            if group.examples.len() < EXAMPLES {
                group.examples.push((play.folder.clone(), issue.tick));
                group.detail.clone_from(&issue.detail);
                named = true;
            }
        }
        named
    }

    pub fn text(&mut self) -> String {
        let middle_slow_frame = self.middle_slow_frame();
        let mut out = format!(
            "# Play test\n\n{} plays, {} ticks, {:.1} minutes of play time of the computer. \
             Highest memory {} MiB. Slowest frame {:.1} ms; the slow frame (1 of 100) of the \
             middle play {:.1} ms.\n\n| Style | Ending | Plays |\n|---|---|---|\n",
            self.plays,
            self.ticks,
            self.time.as_secs_f64() / 60.0,
            self.memory / 1024,
            self.slowest_frame,
            middle_slow_frame,
        );
        for ((style, ending), count) in &self.endings {
            let _ = writeln!(out, "| {} | {ending} | {count} |", style.name());
        }
        let (open, problems): (Vec<_>, Vec<_>) = self
            .groups
            .iter()
            .partition(|((kind, _), _)| kind == NOT_FINISHED);
        out += "\n## Problems of the program\n";
        groups(&mut out, problems);
        out += "\n## Plays that did not finish\n\nEach can be a world that nobody can finish, \
                or a limit of the player.\n";
        groups(&mut out, open);
        out
    }

    fn middle_slow_frame(&mut self) -> f64 {
        self.slow_frames.sort_unstable_by(f64::total_cmp);
        self.slow_frames
            .get(self.slow_frames.len() / 2)
            .copied()
            .unwrap_or(0.0)
    }
}

const NOT_FINISHED: &str = "not finished";

fn groups(out: &mut String, mut groups: Vec<(&(String, String), &Group)>) {
    if groups.is_empty() {
        *out += "\nNone.\n";
    }
    groups.sort_by_key(|(_, group)| std::cmp::Reverse(group.count));
    for ((kind, signature), group) in groups {
        let _ = write!(
            out,
            "\n### {kind}: {signature}\n\n{} times. {}\n\n",
            group.count, group.detail
        );
        for (folder, tick) in &group.examples {
            let _ = writeln!(
                out,
                "- tick {tick}: `da-playtest replay '{}'`",
                folder.display()
            );
        }
    }
}

/// The problem of a play that did not end with the end of the game.
pub fn not_finished(result: &PlayResult) -> Option<Issue> {
    if !matches!(result.ending, Ending::Stuck | Ending::Limit) {
        return None;
    }
    // "zone N; next locked parts; …": the locked part tells more than the zone.
    let signature = result.place.split("; ").nth(1).unwrap_or(&result.place);
    Some(Issue {
        tick: result.ticks,
        kind: NOT_FINISHED.to_owned(),
        signature: signature.to_owned(),
        detail: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_problem_of_many_plays_is_one_group_with_some_examples() {
        let mut report = Report::default();
        let named: Vec<bool> = (0..5)
            .map(|seed| {
                report.add(&Played {
                    style: Style::Solve,
                    folder: PathBuf::from(format!("seed-{seed}")),
                    result: None,
                    issues: vec![Issue {
                        tick: 9,
                        kind: "crash".to_owned(),
                        signature: "a.rs:1".to_owned(),
                        detail: "signal 6".to_owned(),
                    }],
                    memory: 2048,
                    time: Duration::from_secs(6),
                })
            })
            .collect();
        assert_eq!(named, [true, true, true, false, false]);
        let text = report.text();
        assert!(
            text.contains("### crash: a.rs:1\n\n5 times. signal 6"),
            "{text}"
        );
        assert!(text.contains("| solve | no result | 5 |"));
        assert!(text.contains("replay 'seed-2'"));
        assert!(!text.contains("replay 'seed-3'"));
    }
}
