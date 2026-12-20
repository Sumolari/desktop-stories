//! Runs a play in its own process and watches it: crashes, hangs and memory.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

use da_pilot::{Issue, files};

const ERRORS: &str = "errors.txt";
const OUTPUT: &str = "output.txt";
const SAMPLE: &str = "sample.txt";
const CRASH: &str = "crash.ips";

/// The record grows in each frame: a process hangs when it does not for this time. The
/// player thinks for some seconds at most.
pub const HANG: Duration = Duration::from_secs(90);

/// macOS writes a crash report some time after the crash (measured: 30 s).
const REPORT_TIME: Duration = Duration::from_secs(60);

/// The time between two looks at the process.
const LOOK: Duration = Duration::from_millis(100);

/// The time between two looks at its memory.
const MEMORY_LOOK: Duration = Duration::from_secs(5);

/// The memory of the process grew too much when it is this number of times the memory
/// after [`WARM`], and more than [`MEMORY_STEP`] above it.
const MEMORY_GROWTH: u64 = 2;
const MEMORY_STEP: u64 = 200 * 1024;
const WARM: Duration = Duration::from_secs(60);

/// How a process ended.
#[derive(Debug, Default)]
pub struct Watched {
    pub issues: Vec<Issue>,
    /// The highest memory in KiB.
    pub memory: u64,
}

/// `hang`: the time without progress of a process that hangs.
pub fn watch(command: &mut Command, folder: &Path, hang: Duration) -> Result<Watched, String> {
    let file = |name: &str| File::create(folder.join(name)).map_err(|error| error.to_string());
    let started = SystemTime::now();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(file(OUTPUT)?)
        .stderr(file(ERRORS)?)
        .env("RUST_BACKTRACE", "1")
        .spawn()
        .map_err(|error| format!("{}: {error}", command.get_program().display()))?;
    let mut watched = Watched::default();
    let start = Instant::now();
    let mut memory = Memory::default();
    let mut record = (0, Instant::now());
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break Some(status);
        }
        let size = fs::metadata(folder.join(files::RECORD)).map_or(0, |file| file.len());
        if size != record.0 {
            record = (size, Instant::now());
        } else if record.1.elapsed() > hang {
            watched.issues.push(hanging(&child, folder));
            stop(&mut child)?;
            break None;
        }
        memory.look(child.id(), start.elapsed());
        sleep(LOOK);
    };
    watched.memory = memory.highest;
    watched.issues.extend(memory.issue());
    if let Some(status) = status
        && !status.success()
    {
        watched.issues.push(crash(status, &child, folder, started));
    }
    Ok(watched)
}

/// Stops the process of this play only.
fn stop(child: &mut Child) -> Result<(), String> {
    child.kill().map_err(|error| error.to_string())?;
    child.wait().map_err(|error| error.to_string())?;
    Ok(())
}

fn issue(kind: &str, signature: &str, detail: &str) -> Issue {
    Issue {
        tick: 0,
        kind: kind.to_owned(),
        signature: signature.to_owned(),
        detail: detail.to_owned(),
    }
}

/// `sample` of macOS writes what the threads of the process do.
fn hanging(child: &Child, folder: &Path) -> Issue {
    let signature = if folder.join(files::RESULT).exists() {
        "the program does not stop after the play"
    } else {
        "the play does not go on"
    };
    let sampled = Command::new("/usr/bin/sample")
        .args([&child.id().to_string(), "2", "-file"])
        .arg(folder.join(SAMPLE))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let detail = if sampled { "see sample.txt" } else { "" };
    issue("hang", signature, detail)
}

fn crash(status: ExitStatus, child: &Child, folder: &Path, started: SystemTime) -> Issue {
    let errors = fs::read(folder.join(ERRORS)).unwrap_or_default();
    let errors = String::from_utf8_lossy(&errors);
    let mut signature = panic_line(&errors);
    let mut detail = status.to_string();
    // A program that ends with an exit code did not crash for macOS: there is no report.
    if status.code().is_none()
        && let Some(report) = crash_report(child.id(), started)
    {
        signature = signature.or_else(|| crash_place(&report));
        if fs::write(folder.join(CRASH), report).is_ok() {
            detail += "; see crash.ips";
        }
    }
    let signature = signature.unwrap_or_else(|| {
        errors
            .lines()
            .rfind(|line| !line.trim().is_empty())
            .map_or_else(|| status.to_string(), str::to_owned)
    });
    issue("crash", &signature, &detail)
}

/// The place and the text of a Rust panic: the line with `panicked at` and the next line.
fn panic_line(errors: &str) -> Option<String> {
    let mut lines = errors
        .lines()
        .skip_while(|line| !line.contains("panicked at "));
    let (_, place) = lines.next()?.split_once("panicked at ")?;
    Some(format!("{place} {}", lines.next().unwrap_or_default()))
}

/// The signal and the first functions of a crash report. The report is a line of JSON, then
/// a JSON object.
fn crash_place(report: &str) -> Option<String> {
    let report: serde_json::Value = serde_json::from_str(report.split_once('\n')?.1).ok()?;
    let thread = usize::try_from(report["faultingThread"].as_u64()?).ok()?;
    let functions: Vec<&str> = report["threads"][thread]["frames"]
        .as_array()?
        .iter()
        .filter_map(|frame| frame["symbol"].as_str())
        .take(3)
        .collect();
    let signal = report["exception"]["signal"].as_str().unwrap_or("crash");
    Some(format!("{signal} in {}", functions.join(" < ")))
}

/// The text of the crash report that macOS wrote for the process.
fn crash_report(id: u32, started: SystemTime) -> Option<String> {
    let folder = PathBuf::from(std::env::var_os("HOME")?).join("Library/Logs/DiagnosticReports");
    let end = Instant::now() + REPORT_TIME;
    while Instant::now() < end {
        let found = fs::read_dir(&folder)
            .ok()?
            .flatten()
            .filter(|entry| {
                entry.path().extension().is_some_and(|name| name == "ips")
                    && entry
                        .metadata()
                        .and_then(|file| file.modified())
                        .is_ok_and(|time| time >= started)
            })
            .filter_map(|entry| fs::read_to_string(entry.path()).ok())
            .find(|text| text.contains(&format!("\"pid\" : {id},")));
        if found.is_some() {
            return found;
        }
        sleep(Duration::from_secs(1));
    }
    None
}

#[derive(Debug, Default)]
struct Memory {
    last_look: Option<Duration>,
    warm: Option<u64>,
    now: u64,
    highest: u64,
}

impl Memory {
    fn look(&mut self, id: u32, time: Duration) {
        if self.last_look.is_some_and(|last| time < last + MEMORY_LOOK) {
            return;
        }
        self.last_look = Some(time);
        let out = Command::new("/bin/ps")
            .args(["-o", "rss=", "-p", &id.to_string()])
            .output();
        let Some(size) = out
            .ok()
            .and_then(|out| String::from_utf8(out.stdout).ok()?.trim().parse().ok())
        else {
            return;
        };
        self.add(size, time);
    }

    fn add(&mut self, size: u64, time: Duration) {
        self.now = size;
        self.highest = self.highest.max(size);
        if time >= WARM {
            self.warm.get_or_insert(size);
        }
    }

    fn issue(&self) -> Option<Issue> {
        let warm = self.warm?;
        (self.now > warm * MEMORY_GROWTH && self.now > warm + MEMORY_STEP).then(|| {
            let detail = format!("from {} MiB to {} MiB", warm / 1024, self.now / 1024);
            issue("memory", "the memory grows", &detail)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("da-playtest-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        folder
    }

    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn a_good_process_gives_no_issue() {
        let folder = folder("good");
        let watched = watch(&mut shell("exit 0"), &folder, HANG).expect("it runs");
        assert_eq!(watched.issues, []);
        fs::remove_dir_all(folder).expect("the folder of the test");
    }

    #[test]
    fn a_process_without_progress_hangs_and_stops() {
        let folder = folder("hang");
        let limit = Duration::from_millis(300);
        let watched = watch(&mut shell("exec sleep 60"), &folder, limit).expect("it runs");
        let kinds: Vec<_> = watched.issues.iter().map(|issue| &issue.kind).collect();
        assert_eq!(kinds, ["hang"]);
        fs::remove_dir_all(folder).expect("the folder of the test");
    }

    #[test]
    fn a_bad_exit_gives_the_last_error_line() {
        let folder = folder("exit");
        let script = "echo first >&2; echo no file >&2; exit 3";
        let watched = watch(&mut shell(script), &folder, HANG).expect("it runs");
        assert_eq!(watched.issues[0].signature, "no file");
        fs::remove_dir_all(folder).expect("the folder of the test");
    }

    #[test]
    fn a_crash_report_gives_its_signal_and_functions() {
        let report = r#"{"app_name":"x"}
{"faultingThread":1,"exception":{"signal":"SIGSEGV"},
 "threads":[{},{"frames":[{"symbol":"a"},{"imageIndex":2},{"symbol":"b"}]}]}"#;
        assert_eq!(crash_place(report).as_deref(), Some("SIGSEGV in a < b"));
        assert_eq!(crash_place("no report"), None);
    }

    #[test]
    fn a_panic_gives_its_place_and_its_text() {
        let text = "thread 'main' panicked at src/a.rs:3:5:\nno zone\nnote: run";
        assert_eq!(panic_line(text).as_deref(), Some("src/a.rs:3:5: no zone"));
        assert_eq!(panic_line("other"), None);
    }

    #[test]
    fn only_growth_after_the_start_is_a_memory_issue() {
        let mut memory = Memory::default();
        memory.add(10_000, Duration::from_secs(1));
        memory.add(300_000, WARM);
        memory.add(500_000, WARM * 2);
        assert_eq!(memory.issue(), None);
        memory.add(900_000, WARM * 3);
        assert!(memory.issue().is_some());
    }
}
