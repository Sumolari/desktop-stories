//! The thread that works on the saves folder: its jobs run one after the other, so that a
//! list sees the writes before it. A write on the main thread took a frame on the Apple TV
//! HD, and the read of each save 3 ms.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use da_formats::GameKind;
use da_frontend::{SaveReader, WorldSummary};
use da_ui_model::saves::{SaveFile, SavePicture};
use da_ui_model::ui::Ui;

use crate::game_folders::GameFolders;
use crate::save_folder::{Kept, SaveFolder};

/// What a job tells the host.
pub enum Report {
    Listed(Vec<SaveFile>),
    /// Another program changed the file of an autosave: it was not written.
    AutosaveTaken,
    Failed(String),
    Read(ReadSave),
}

/// What a reader found in a save of the other game.
pub struct ReadSave {
    name: String,
    modified_ms: i64,
    /// `None`: the file is no world.
    summary: Option<WorldSummary>,
    picture: Option<SavePicture>,
}

impl ReadSave {
    pub fn give(self, ui: &mut Ui) {
        ui.set_save_read(
            self.name,
            self.modified_ms,
            self.summary.as_ref(),
            self.picture,
        );
    }
}

enum Job {
    List,
    Write {
        name: String,
        bytes: Vec<u8>,
        picture: Option<SavePicture>,
    },
    Keep {
        name: String,
        bytes: Vec<u8>,
        modified_ms: Option<i64>,
    },
    Delete(String),
    CachePicture {
        name: String,
        modified_ms: i64,
        picture: SavePicture,
    },
    ReadOthers {
        folders: GameFolders,
        game: GameKind,
        saves: Vec<SaveFile>,
    },
    Wait(Sender<()>),
}

/// The saves folder and its thread. The drop waits for the jobs.
pub struct SaveWorker {
    folder: SaveFolder,
    jobs: Option<Sender<Job>>,
    reports: Receiver<Report>,
    thread: Option<JoinHandle<()>>,
}

impl SaveWorker {
    /// # Errors
    /// When the system gives no thread.
    pub fn start(folder: SaveFolder) -> std::io::Result<Self> {
        let (jobs, received) = channel::<Job>();
        let (send, reports) = channel();
        let mut desk = Desk {
            folder: folder.clone(),
            last_kept: None,
        };
        let thread = std::thread::Builder::new()
            .name("saves".to_owned())
            .spawn(move || {
                for job in received {
                    for report in desk.run(job) {
                        let _ = send.send(report);
                    }
                }
            })?;
        Ok(Self {
            folder,
            jobs: Some(jobs),
            reports,
            thread: Some(thread),
        })
    }

    #[must_use]
    pub const fn folder(&self) -> &SaveFolder {
        &self.folder
    }

    /// A report of a job that ended, if there is one.
    #[must_use]
    pub fn report(&self) -> Option<Report> {
        self.reports.try_recv().ok()
    }

    pub fn list(&self) {
        self.send(Job::List);
    }

    pub fn write(&self, name: String, bytes: Vec<u8>, picture: Option<SavePicture>) {
        self.send(Job::Write {
            name,
            bytes,
            picture,
        });
    }

    /// Writes an autosave (see [`SaveFolder::keep`]).
    pub fn keep(&self, name: String, bytes: Vec<u8>, modified_ms: Option<i64>) {
        self.send(Job::Keep {
            name,
            bytes,
            modified_ms,
        });
    }

    pub fn delete(&self, name: String) {
        self.send(Job::Delete(name));
    }

    pub fn cache_picture(&self, name: String, modified_ms: i64, picture: SavePicture) {
        self.send(Job::CachePicture {
            name,
            modified_ms,
            picture,
        });
    }

    /// Reads `saves` of `game`, which is not in play, with its files in `folders`.
    pub fn read_others(&self, folders: GameFolders, game: GameKind, saves: Vec<SaveFile>) {
        self.send(Job::ReadOthers {
            folders,
            game,
            saves,
        });
    }

    /// Waits until the jobs sent before this call end.
    pub fn wait(&self) {
        let (done, wait) = channel();
        self.send(Job::Wait(done));
        let _ = wait.recv();
    }

    fn send(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Drop for SaveWorker {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The state of the thread.
struct Desk {
    folder: SaveFolder,
    last_kept: Option<(String, i64)>,
}

impl Desk {
    fn run(&mut self, job: Job) -> Vec<Report> {
        let done = match job {
            Job::List => return vec![Report::Listed(self.folder.list())],
            Job::ReadOthers {
                folders,
                game,
                saves,
            } => {
                return match folders.reader(game) {
                    Ok(reader) => saves
                        .iter()
                        .map(|save| Report::Read(read(&reader, save)))
                        .collect(),
                    Err(error) => vec![Report::Failed(error)],
                };
            }
            Job::Wait(done) => {
                let _ = done.send(());
                return Vec::new();
            }
            Job::Write {
                name,
                bytes,
                picture,
            } => self.folder.write(&name, &bytes, picture.as_ref()),
            Job::Keep {
                name,
                bytes,
                modified_ms,
            } => {
                let last = self.last_kept.take().filter(|(kept, _)| *kept == name);
                let known = last.map(|(_, date)| date).or(modified_ms);
                match self.folder.keep(&name, &bytes, known) {
                    Ok(Kept::At(date)) => {
                        self.last_kept = Some((name, date));
                        Ok(())
                    }
                    Ok(Kept::Taken) => return vec![Report::AutosaveTaken],
                    Err(error) => Err(error),
                }
            }
            Job::Delete(name) => self.folder.delete(&name),
            Job::CachePicture {
                name,
                modified_ms,
                picture,
            } => {
                self.folder.cache_picture(&name, modified_ms, &picture);
                Ok(())
            }
        };
        let failed = done.err().map(|error| Report::Failed(error.to_string()));
        failed.into_iter().collect()
    }
}

/// Reads the saves of the other game at once, for a host with no saves folder.
pub fn read_all(reader: &SaveReader, ui: &mut Ui) {
    for save in ui.unread_saves() {
        read(reader, &save).give(ui);
    }
}

fn read(reader: &SaveReader, save: &SaveFile) -> ReadSave {
    let picture = match save.picture {
        Some(_) => None,
        None => reader.picture(&save.bytes),
    };
    ReadSave {
        name: save.name.clone(),
        modified_ms: save.modified_ms,
        summary: reader.summary(&save.bytes),
        picture: picture.map(|image| SavePicture::from_game_area(&image)),
    }
}
