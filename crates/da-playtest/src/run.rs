//! Plays many worlds, some at the same time, and keeps the report current.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use da_pilot::{Issue, Plan, PlayResult, Speed, Style, files};

use crate::options::Options;
use crate::report::{Played, Report, not_finished};
use crate::watch::{HANG, Watched, watch};

const REPORT: &str = "report.md";

pub fn run(options: &Options) -> Result<(), String> {
    fs::create_dir_all(&options.out).map_err(|error| error.to_string())?;
    let out = options
        .out
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let _awake = keep_awake();
    let start = Instant::now();
    let next = AtomicU32::new(0);
    let report = Mutex::new(Report::default());
    let first_error = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..options.jobs {
            scope.spawn(|| {
                while lock(&first_error).is_none() {
                    let number = next.fetch_add(1, Ordering::Relaxed);
                    let styles = u32::try_from(options.styles.len()).unwrap_or(1);
                    let world = number / styles;
                    let over = options
                        .time
                        .map_or(world >= options.count, |time| start.elapsed() >= time);
                    if over {
                        return;
                    }
                    let seed = options.first_seed.saturating_add_unsigned(world);
                    let style = options.styles[usize::try_from(number % styles).unwrap_or(0)];
                    let done = play(options, &out, seed, style)
                        .and_then(|played| keep(options, &out, &report, &played));
                    if let Err(error) = done {
                        lock(&first_error).get_or_insert(error);
                    }
                }
            });
        }
    });
    println!("{}", out.join(REPORT).display());
    match lock(&first_error).take() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The Mac does not sleep and its display stays on until this process ends.
fn keep_awake() -> Option<std::process::Child> {
    Command::new("/usr/bin/caffeinate")
        .args(["-d", "-i", "-w", &std::process::id().to_string()])
        .spawn()
        .ok()
}

/// A play that roams is shorter: it tests, but does not try to finish the world.
const ROAM_SHARE: u64 = 4;

fn play(options: &Options, out: &Path, seed: i32, style: Style) -> Result<Played, String> {
    let folder = out.join(match style {
        Style::Solve => format!("seed-{seed}"),
        Style::Roam => format!("seed-{seed}-roam"),
    });
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let mut plan = Plan::of_seed(options.game, seed, options.speed);
    plan.style = style;
    plan.tick_limit = match style {
        Style::Solve => options.tick_limit,
        Style::Roam => options.tick_limit / ROAM_SHARE,
    };
    fs::write(folder.join(files::PLAN), plan.to_text()).map_err(|error| error.to_string())?;
    let this = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut command = if let Some(app) = &options.app {
        let mut command = Command::new(app);
        command.args(["--muted", "--playtest"]);
        command
    } else {
        let mut command = Command::new(&this);
        command.arg("play");
        command
    };
    let start = Instant::now();
    let Watched { mut issues, memory } = watch(command.arg(&folder), &folder, HANG)?;
    let time = start.elapsed();
    let result = fs::read_to_string(folder.join(files::RESULT))
        .ok()
        .and_then(|text| PlayResult::from_text(&text));
    match &result {
        Some(result) => {
            issues.extend(result.issues.iter().cloned());
            if style == Style::Solve {
                issues.extend(not_finished(result));
            }
            issues.extend(slow_frames(options, result));
        }
        None if issues.is_empty() => issues.push(Issue {
            tick: 0,
            kind: "crash".to_owned(),
            signature: "the program ended with no result".to_owned(),
            detail: String::new(),
        }),
        None => {}
    }
    issues.extend(compare(&this, &folder, result.is_some())?);
    Ok(Played {
        style,
        folder,
        result,
        issues,
        memory,
        time,
    })
}

/// A frame of an app at the speed of a player has 1/60 s.
fn slow_frames(options: &Options, result: &PlayResult) -> Option<Issue> {
    let slow = options.app.is_some() && options.speed == Speed::Real && result.slow_frame > 16.6;
    slow.then(|| Issue {
        tick: 0,
        kind: "slow".to_owned(),
        signature: "1 frame of 100 takes more than 16.6 ms".to_owned(),
        detail: format!("{:.1} ms", result.slow_frame),
    })
}

/// The record gives the same play again without a window: else the game is not
/// deterministic, or the platforms are different. After a crash, the replay tells whether
/// the same record crashes again.
fn compare(this: &Path, folder: &Path, finished: bool) -> Result<Option<Issue>, String> {
    let status = Command::new(this)
        .arg("replay")
        .arg(folder)
        .output()
        .map_err(|error| error.to_string())?;
    let errors = String::from_utf8_lossy(&status.stderr).into_owned();
    fs::write(folder.join("replay.txt"), &errors).map_err(|error| error.to_string())?;
    if status.status.success() || !finished {
        return Ok(None);
    }
    Ok(Some(Issue {
        tick: 0,
        kind: "replay".to_owned(),
        signature: "the replay is different".to_owned(),
        detail: errors.lines().next().unwrap_or_default().to_owned(),
    }))
}

fn keep(
    options: &Options,
    out: &Path,
    report: &Mutex<Report>,
    played: &Played,
) -> Result<(), String> {
    let mut report = lock(report);
    let named = report.add(played);
    fs::write(out.join(REPORT), report.text()).map_err(|error| error.to_string())?;
    drop(report);
    let (ending, ticks) = played.result.as_ref().map_or(("no result", 0), |result| {
        (result.ending.name(), result.ticks)
    });
    let seconds = played.time.as_secs();
    let name = played.folder.file_name().unwrap_or_default().display();
    println!("{name}: {ending}, {ticks} ticks, {seconds} s");
    for issue in &played.issues {
        println!("  {}: {}", issue.kind, issue.signature);
    }
    if named || options.keep_all {
        return Ok(());
    }
    fs::remove_dir_all(&played.folder).map_err(|error| error.to_string())
}
