//! A small HTTP server on the local network for an app with no file box (tvOS, decision
//! 76): a phone or a computer opens its page, types the code that the app shows (or scans
//! the QR code, which has it), and downloads, adds and deletes the saved games and the game
//! files.
//!
//! The server runs on its own thread from [`FileServer::start`] until [`FileServer::stop`]
//! or a drop. It reads and writes the two folders of [`Folders`] only, and reads
//! [`Folders::bundled_game`]. A game file goes in
//! only when [`Folders::check`] accepts it; the app reads [`FileServer::take_changes`] to
//! know that a folder changed.
//!
//! The API (each request has the code, as `?code=` or the header `X-Code`):
//! - `GET /`: the page. `GET /api/files`: the lists, as JSON.
//! - `GET`, `PUT` and `DELETE` `/api/saves/{name}` and `/api/game/{name}`.
//! - `GET /api/thumbs/{name}`: the thumbnail of a save, if the cache has it.

mod http;
mod page;

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

pub use page::PageTexts;

/// The port of the server, when it is free; else the system gives one.
pub const PORT: u16 = 8080;

/// After this many wrong codes, the server refuses all requests until it starts again.
const MAX_WRONG_CODES: u32 = 30;

/// Whether the app can use the game file `name` with these bytes: `None` when the game has
/// no use for a file with this name.
pub type GameFileCheck = dyn Fn(&str, &[u8]) -> Option<bool> + Send + Sync;

/// The folders that the server shares.
#[derive(Clone)]
pub struct Folders {
    /// The saved games (`*.wld`).
    pub saves: PathBuf,
    /// The thumbnails of the saves (`{name}.{modified ms}.png`), read only.
    pub thumbnails: PathBuf,
    /// The game files, with lowercase names.
    pub game: PathBuf,
    /// The game files inside the app (debug builds), read only: the page lists those that
    /// `game` does not have, with no delete.
    pub bundled_game: Option<PathBuf>,
    pub check: Arc<GameFileCheck>,
    /// The names of the game files that go away when the server keeps the file with a name:
    /// those of another game.
    pub replaced: fn(&str) -> Vec<String>,
}

/// What changed since the last [`FileServer::take_changes`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub saves: bool,
    pub game_files: bool,
}

/// Why the server cannot start.
#[derive(Debug)]
pub enum StartError {
    /// The device has no address on a local network.
    NoNetwork,
    Io(io::Error),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoNetwork => f.write_str("no network"),
            Self::Io(error) => error.fmt(f),
        }
    }
}

/// The state that the thread of the server shares with the app.
pub(crate) struct Shared {
    pub(crate) folders: Folders,
    pub(crate) code: String,
    pub(crate) texts: PageTexts,
    pub(crate) wrong_codes: AtomicU32,
    pub(crate) saves_changed: AtomicBool,
    pub(crate) game_changed: AtomicBool,
}

/// A running server.
pub struct FileServer {
    url: String,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FileServer {
    /// Starts the server on the address of this device in the local network.
    ///
    /// # Errors
    /// [`StartError::NoNetwork`] when the device has no local address, or the error of the
    /// socket.
    pub fn start(folders: Folders, texts: PageTexts) -> Result<Self, StartError> {
        let ip = local_ip().ok_or(StartError::NoNetwork)?;
        Self::start_at(ip, folders, texts)
    }

    fn start_at(ip: IpAddr, folders: Folders, texts: PageTexts) -> Result<Self, StartError> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))
            .or_else(|_| TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)))
            .map_err(StartError::Io)?;
        listener.set_nonblocking(true).map_err(StartError::Io)?;
        let port = listener.local_addr().map_err(StartError::Io)?.port();
        let url = match port {
            80 => format!("http://{ip}"),
            _ => format!("http://{ip}:{port}"),
        };
        let shared = Arc::new(Shared {
            folders,
            code: new_code(),
            texts,
            wrong_codes: AtomicU32::new(0),
            saves_changed: AtomicBool::new(false),
            game_changed: AtomicBool::new(false),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (shared, stop) = (Arc::clone(&shared), Arc::clone(&stop));
            std::thread::Builder::new()
                .name("file-server".to_owned())
                .spawn(move || serve(&listener, &shared, &stop))
                .map_err(StartError::Io)?
        };
        Ok(Self {
            url,
            shared,
            stop,
            thread: Some(thread),
        })
    }

    /// The address of the page, as `http://192.168.1.20:8080`.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The code that the page asks for.
    #[must_use]
    pub fn code(&self) -> &str {
        &self.shared.code
    }

    /// The address with the code, for the QR code: the page opens with no typing.
    #[must_use]
    pub fn link(&self) -> String {
        format!("{}/?code={}", self.url, self.shared.code)
    }

    /// The folders that changed since the last call.
    #[must_use]
    pub fn take_changes(&self) -> Changes {
        Changes {
            saves: self.shared.saves_changed.swap(false, Ordering::Relaxed),
            game_files: self.shared.game_changed.swap(false, Ordering::Relaxed),
        }
    }

    /// Stops the server and waits for its thread.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for FileServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The loop of the thread: one request at a time, until `stop`.
fn serve(listener: &TcpListener, shared: &Shared, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(20)));
                http::answer(stream, shared);
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// The address of this device in the local network: the source address of a route to a
/// public address. A UDP "connect" sends no packet.
fn local_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// A code of 6 digits.
fn new_code() -> String {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |age| age.as_nanos()),
    );
    format!("{:06}", hasher.finish() % 1_000_000)
}

#[cfg(test)]
mod tests;
