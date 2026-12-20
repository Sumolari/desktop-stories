//! The result of a play, as lines of `name value`, with one `issue` line for each problem.

use std::fmt::Write as _;

use crate::Issue;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Ending {
    Won,
    Lost,
    /// The player knows nothing more to do: a problem of the game, or a limit of the
    /// player.
    Stuck,
    /// The play came to its tick limit.
    Limit,
    /// The clock of the game stopped, or a screen did not close.
    Frozen,
}

const ENDINGS: [(&str, Ending); 5] = [
    ("won", Ending::Won),
    ("lost", Ending::Lost),
    ("stuck", Ending::Stuck),
    ("limit", Ending::Limit),
    ("frozen", Ending::Frozen),
];

impl Ending {
    #[must_use]
    pub fn name(self) -> &'static str {
        ENDINGS
            .iter()
            .find(|(_, ending)| *ending == self)
            .map_or("", |(name, _)| name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayResult {
    pub ending: Ending,
    /// Where the play was at its end, and the next locked parts of the world.
    pub place: String,
    pub ticks: u64,
    pub frames: u64,
    /// The time of the slowest frame, and of the slow one of 100, in ms.
    pub slowest_frame: f64,
    pub slow_frame: f64,
    pub issues: Vec<Issue>,
}

fn one_line(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

impl PlayResult {
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = format!(
            "ending {}\nplace {}\nticks {}\nframes {}\nslowest-frame {:.2}\nslow-frame {:.2}\n",
            self.ending.name(),
            one_line(&self.place),
            self.ticks,
            self.frames,
            self.slowest_frame,
            self.slow_frame,
        );
        for issue in &self.issues {
            let parts = [&issue.kind, &issue.signature, &issue.detail].map(|part| one_line(part));
            let _ = writeln!(text, "issue {}\t{}", issue.tick, parts.join("\t"));
        }
        text
    }

    /// Reads [`Self::to_text`] back, or `None` when a part is missing.
    #[must_use]
    pub fn from_text(text: &str) -> Option<Self> {
        let value = |name: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
        };
        let ending = value("ending")?;
        Some(Self {
            ending: ENDINGS.iter().find(|(name, _)| *name == ending)?.1,
            place: value("place")?.to_owned(),
            ticks: value("ticks")?.parse().ok()?,
            frames: value("frames")?.parse().ok()?,
            slowest_frame: value("slowest-frame")?.parse().ok()?,
            slow_frame: value("slow-frame")?.parse().ok()?,
            issues: text
                .lines()
                .filter_map(|line| line.strip_prefix("issue "))
                .map(|line| {
                    let mut parts = line.splitn(4, '\t');
                    let mut part = || parts.next().map(str::to_owned);
                    Some(Issue {
                        tick: part()?.parse().ok()?,
                        kind: part()?,
                        signature: part()?,
                        detail: part()?,
                    })
                })
                .collect::<Option<_>>()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_reads_back_from_its_text() {
        let result = PlayResult {
            ending: Ending::Stuck,
            place: "zone 7".to_owned(),
            ticks: 812,
            frames: 90,
            slowest_frame: 12.5,
            slow_frame: 4.25,
            issues: vec![Issue {
                tick: 3,
                kind: "log".to_owned(),
                signature: "the renderer failed".to_owned(),
                detail: "a detail".to_owned(),
            }],
        };
        assert_eq!(PlayResult::from_text(&result.to_text()), Some(result));
        assert_eq!(PlayResult::from_text("ending won\n"), None);
    }
}
