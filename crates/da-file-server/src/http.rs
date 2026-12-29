//! One HTTP/1.1 request and its answer: the request line, the headers and a body of
//! `Content-Length` bytes. The server closes the connection after each answer.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::UNIX_EPOCH;

use crate::{Folders, GameFolder, MAX_WRONG_CODES, Shared, page};

/// The largest body: a game file of the original is at most a few MB.
const MAX_BODY: usize = 32 * 1024 * 1024;
const MAX_HEAD_LINE: usize = 8 * 1024;
const MAX_HEADERS: usize = 64;

pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) code: Option<String>,
    pub(crate) body: Vec<u8>,
}

pub(crate) struct Answer {
    status: u16,
    kind: &'static str,
    body: Vec<u8>,
    download: Option<String>,
    /// The browser can keep it: it does not change.
    keep: bool,
}

impl Answer {
    fn new(status: u16, kind: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            kind,
            body: body.into(),
            download: None,
            keep: false,
        }
    }

    fn text(status: u16, text: &str) -> Self {
        Self::new(status, "text/plain; charset=utf-8", text)
    }

    fn ok() -> Self {
        Self::text(200, "ok")
    }
}

/// Reads one request from `stream` and writes its answer.
pub(crate) fn answer(stream: TcpStream, shared: &Shared) {
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let answer = match read_request(stream) {
        Ok(request) => route(&request, shared),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            Answer::text(400, "bad request")
        }
        Err(_) => return,
    };
    let _ = write_answer(&mut writer, &answer);
}

fn read_request(stream: TcpStream) -> io::Result<Request> {
    let mut reader = BufReader::new(stream);
    let line = read_line(&mut reader)?;
    let mut parts = line.split(' ');
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Err(invalid());
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut length = 0;
    let mut code = None;
    for _ in 0..MAX_HEADERS {
        let header = read_line(&mut reader)?;
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().map_err(|_| invalid())?;
        } else if name.eq_ignore_ascii_case("x-code") {
            code = Some(value.to_owned());
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(invalid());
        }
    }
    if length > MAX_BODY {
        return Err(invalid());
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let code = code.or_else(|| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == "code")
            .map(|(_, value)| decode(value))
    });
    Ok(Request {
        method: method.to_owned(),
        path: decode(path),
        code,
        body,
    })
}

fn read_line(reader: &mut impl BufRead) -> io::Result<String> {
    let mut line = Vec::new();
    reader
        .by_ref()
        .take(MAX_HEAD_LINE as u64)
        .read_until(b'\n', &mut line)?;
    if line.last() != Some(&b'\n') {
        return Err(invalid());
    }
    let line = String::from_utf8(line).map_err(|_| invalid())?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

fn invalid() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}

/// `%XX` and `+` of a URL.
pub(crate) fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'%' if at + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).ok();
                match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                    Some(byte) => {
                        out.push(byte);
                        at += 3;
                        continue;
                    }
                    None => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            byte => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn write_answer(stream: &mut TcpStream, answer: &Answer) -> io::Result<()> {
    let reason = match answer.status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        422 => "Unprocessable Content",
        _ => "Internal Server Error",
    };
    let mut head = format!(
        "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
         Cache-Control: {}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        answer.status,
        answer.kind,
        answer.body.len(),
        if answer.keep {
            "max-age=86400"
        } else {
            "no-store"
        }
    );
    if let Some(name) = &answer.download {
        let _ = write!(
            head,
            "Content-Disposition: attachment; filename=\"{}\"\r\n",
            name.replace(['"', '\\'], "_")
        );
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&answer.body)?;
    stream.flush()
}

fn route(request: &Request, shared: &Shared) -> Answer {
    if request.method == "GET" && (request.path == "/" || request.path == "/index.html") {
        return Answer::new(200, "text/html; charset=utf-8", page::html(&shared.page));
    }
    if let ("GET", Some(name)) = (
        request.method.as_str(),
        request.path.strip_prefix("/assets/"),
    ) {
        let mut assets = shared.page.assets.iter();
        return match assets.find(|(asset, _)| *asset == name) {
            Some(&(_, bytes)) => Answer {
                keep: true,
                ..Answer::new(200, asset_kind(name), bytes)
            },
            None => Answer::text(404, "not found"),
        };
    }
    if !request.path.starts_with("/api/") {
        return Answer::text(404, "not found");
    }
    if shared.wrong_codes.load(Ordering::Relaxed) >= MAX_WRONG_CODES {
        return Answer::text(403, "locked");
    }
    if request.code.as_deref() != Some(shared.code.as_str()) {
        shared.wrong_codes.fetch_add(1, Ordering::Relaxed);
        return Answer::text(403, "wrong code");
    }
    let rest = &request.path["/api/".len()..];
    let folders = &shared.folders;
    match (request.method.as_str(), rest.split_once('/')) {
        ("GET", None) if rest == "files" => {
            Answer::new(200, "application/json; charset=utf-8", files_json(folders))
        }
        (method, Some(("saves", name))) => {
            if !is_save_name(name) {
                return Answer::text(422, "not a save name");
            }
            let path = folders.saves.join(name);
            let answer = file_action(method, &path, name, || {
                write_file(&folders.saves, name, &request.body)
            });
            if answer.status == 200 && method != "GET" {
                if method == "DELETE" {
                    forget_thumbnails(&folders.thumbnails, name);
                }
                shared.saves_changed.store(true, Ordering::Relaxed);
            }
            answer
        }
        (method, Some(("game", rest))) => {
            let Some((id, name)) = rest.split_once('/') else {
                return Answer::text(404, "not found");
            };
            let name = name.to_ascii_lowercase();
            if !is_plain_name(&name) {
                return Answer::text(422, "not a file name");
            }
            let id = (folders.game_of_file)(&name).unwrap_or(id);
            let Some(game) = (folders.games)().into_iter().find(|game| game.id == id) else {
                return Answer::text(404, "no such game");
            };
            if method == "PUT" {
                match (folders.check)(&name, &request.body) {
                    Some(true) => {}
                    Some(false) => return Answer::text(422, "the game cannot read it"),
                    None => return Answer::text(422, "the game has no use for it"),
                }
            }
            let path = match method {
                "GET" => game_file(&game, &name),
                _ => game.folder.join(&name),
            };
            let answer = file_action(method, &path, &name, || {
                write_file(&game.folder, &name, &request.body)
            });
            if answer.status == 200 && method != "GET" {
                shared.game_changed.store(true, Ordering::Relaxed);
            }
            answer
        }
        ("GET", Some(("thumbs", name))) if is_save_name(name) => {
            match thumbnail(&folders.saves, &folders.thumbnails, name) {
                Some(png) => Answer::new(200, "image/png", png),
                None => Answer::text(404, "no thumbnail"),
            }
        }
        _ => Answer::text(404, "not found"),
    }
}

fn asset_kind(name: &str) -> &'static str {
    match Path::new(name).extension().and_then(|kind| kind.to_str()) {
        Some("png") => "image/png",
        _ => "font/ttf",
    }
}

fn file_action(
    method: &str,
    path: &Path,
    name: &str,
    write: impl FnOnce() -> io::Result<()>,
) -> Answer {
    let result = match method {
        "GET" => {
            return match fs::read(path) {
                Ok(bytes) => Answer {
                    download: Some(name.to_owned()),
                    ..Answer::new(200, "application/octet-stream", bytes)
                },
                Err(_) => Answer::text(404, "not found"),
            };
        }
        "PUT" => write(),
        "DELETE" => fs::remove_file(path),
        _ => return Answer::text(405, "method not allowed"),
    };
    match result {
        Ok(()) => Answer::ok(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Answer::text(404, "not found"),
        Err(error) => Answer::text(500, &error.to_string()),
    }
}

/// Writes `bytes` as `folder/name`: first in a hidden file, then in place of the file.
fn write_file(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let temporary = folder.join(format!(".{name}.part"));
    fs::write(&temporary, bytes)?;
    fs::rename(&temporary, folder.join(name))
}

/// A file name with no folder and not hidden.
pub(crate) fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '\0'])
}

/// The name of a save: a plain name `*.wld` (as `da_ui_host::save_folder::is_save_name`).
pub(crate) fn is_save_name(name: &str) -> bool {
    is_plain_name(name)
        && name.len() > ".wld".len()
        && Path::new(name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("wld"))
}

struct Entry {
    name: String,
    size: u64,
    modified_ms: u128,
    read_only: bool,
}

fn entries(folder: &Path, keep: fn(&str) -> bool) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = read
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let meta = entry.metadata().ok()?;
            (meta.is_file() && keep(&name)).then(|| Entry {
                name,
                size: meta.len(),
                modified_ms: modified_ms(&meta),
                read_only: false,
            })
        })
        .collect();
    entries.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms).then(a.name.cmp(&b.name)));
    entries
}

fn modified_ms(meta: &fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_millis())
}

/// The file `name` (lowercase) of `game` to read: the one that the player gave, else the one
/// inside the app with this name in any case.
fn game_file(game: &GameFolder, name: &str) -> PathBuf {
    let given = game.folder.join(name);
    if given.is_file() {
        return given;
    }
    game.bundled
        .as_deref()
        .and_then(|bundled| {
            entries(bundled, is_plain_name)
                .into_iter()
                .find(|entry| entry.name.eq_ignore_ascii_case(name))
                .map(|entry| bundled.join(entry.name))
        })
        .unwrap_or(given)
}

/// The files of `game` that the player gave, then those inside the app that the player did not
/// give, read only and with lowercase names.
fn game_entries(game: &GameFolder) -> Vec<Entry> {
    let mut list = entries(&game.folder, is_plain_name);
    let bundled = game
        .bundled
        .as_deref()
        .map_or_default(|bundled| entries(bundled, is_plain_name));
    for entry in bundled {
        let name = entry.name.to_ascii_lowercase();
        if !list
            .iter()
            .any(|given| given.name.eq_ignore_ascii_case(&name))
        {
            list.push(Entry {
                name,
                read_only: true,
                ..entry
            });
        }
    }
    list
}

/// `{"saves":[{…file, "game":…}],"games":[{…game, "files":[…file]}]}`, where a file is
/// `"name":…,"size":…,"modified":…,"readOnly":…`.
fn files_json(folders: &Folders) -> String {
    let saves = entries(&folders.saves, is_save_name)
        .iter()
        .map(|entry| {
            let game = first_bytes(&folders.saves.join(&entry.name))
                .and_then(|bytes| (folders.game_of_save)(&bytes));
            format!("{{{},\"game\":{}}}", file_json(entry), option_json(game))
        })
        .collect::<Vec<_>>()
        .join(",");
    let games = (folders.games)()
        .iter()
        .map(|game| game_json(folders, game))
        .collect::<Vec<_>>()
        .join(",");
    format!("{{\"saves\":[{saves}],\"games\":[{games}]}}")
}

fn game_json(folders: &Folders, game: &GameFolder) -> String {
    let files = game_entries(game);
    let names: Vec<String> = files.iter().map(|entry| entry.name.clone()).collect();
    let status = (folders.status)(game.id, &names);
    let files = files
        .iter()
        .map(|entry| format!("{{{}}}", file_json(entry)))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"id\":{},\"playing\":{},\"ready\":{},\"data\":{},\"program\":{},\"help\":{},\
         \"sounds\":{},\"music\":{},\"musicInSounds\":{},\"files\":[{files}]}}",
        json_string(game.id),
        game.playing,
        status.ready,
        option_json(status.data.as_deref()),
        option_json(status.program.as_deref()),
        option_json(status.help.as_deref()),
        status.sounds,
        status.music,
        status.music_in_sounds,
    )
}

fn file_json(entry: &Entry) -> String {
    format!(
        "\"name\":{},\"size\":{},\"modified\":{},\"readOnly\":{}",
        json_string(&entry.name),
        entry.size,
        entry.modified_ms,
        entry.read_only
    )
}

fn option_json(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), json_string)
}

/// The start of a file: a save tells its game there.
fn first_bytes(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let file = fs::File::open(path).ok()?;
    file.take(16).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

pub(crate) fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '<' => out.push_str("\\u003c"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The cached thumbnail of the save `name` as it is now.
fn thumbnail(saves: &Path, thumbnails: &Path, name: &str) -> Option<Vec<u8>> {
    let modified = modified_ms(&fs::metadata(saves.join(name)).ok()?);
    let path: PathBuf = thumbnails.join(format!("{name}.{modified}.png"));
    fs::read(path).ok()
}

fn forget_thumbnails(thumbnails: &Path, name: &str) {
    let prefix = format!("{name}.");
    let Ok(read) = fs::read_dir(thumbnails) else {
        return;
    };
    for entry in read.flatten() {
        if entry
            .file_name()
            .to_str()
            .is_some_and(|file| file.starts_with(&prefix))
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}
