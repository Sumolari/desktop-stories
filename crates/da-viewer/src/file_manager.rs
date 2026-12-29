//! Shows a file in the file manager of the system, with the file selected.

use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};

/// Shows `folder` with its file `name` selected. The file manager can take long to start, so a
/// thread waits for it.
pub fn show(folder: &Path, name: &str) {
    let folder = folder.to_path_buf();
    let file = folder.join(name);
    std::thread::spawn(move || {
        if let Err(error) = select(&folder, &file) {
            eprintln!("{}: {error}", file.display());
        }
    });
}

fn run(command: &mut Command) -> io::Result<ExitStatus> {
    command.stdin(Stdio::null()).stdout(Stdio::null()).status()
}

#[cfg(target_os = "macos")]
fn select(_folder: &Path, file: &Path) -> io::Result<()> {
    run(Command::new("open").arg("-R").arg(file)).map(drop)
}

/// The Explorer gives an exit code of 1 also when it shows the file.
#[cfg(target_os = "windows")]
fn select(_folder: &Path, file: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt as _;
    let argument = format!("/select,\"{}\"", file.display());
    run(Command::new("explorer.exe").raw_arg(argument)).map(drop)
}

/// The file managers of the desktops have the interface `org.freedesktop.FileManager1`; with none
/// of them, the folder opens with no selection.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn select(folder: &Path, file: &Path) -> io::Result<()> {
    let shown = run(Command::new("dbus-send").args([
        "--session",
        "--print-reply",
        "--dest=org.freedesktop.FileManager1",
        "/org/freedesktop/FileManager1",
        "org.freedesktop.FileManager1.ShowItems",
        &format!("array:string:{}", file_url(file)),
        "string:",
    ]));
    if shown.is_ok_and(|status| status.success()) {
        return Ok(());
    }
    run(Command::new("xdg-open").arg(folder)).map(drop)
}

#[cfg(any(test, not(any(target_os = "macos", target_os = "windows"))))]
fn file_url(path: &Path) -> String {
    use std::fmt::Write as _;
    let mut url = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            url.push(char::from(byte));
        } else {
            let _ = write!(url, "%{byte:02X}");
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_url_of_a_file_has_no_special_characters() {
        let url = file_url(Path::new("/home/añil/My saves/A,1.WLD"));
        assert_eq!(url, "file:///home/a%C3%B1il/My%20saves/A%2C1.WLD");
    }
}
