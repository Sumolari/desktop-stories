//! The thread that works on the saves folder: its jobs run one after the other, so that a
//! list sees the writes before it. A write on the main thread took a frame on the Apple TV
//! HD, and the read of each save 3 ms.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use da_ui_model::saves::{SaveFile, SavePicture};

use crate::save_folder::{Kept, SaveFolder};

/// What a job tells the host.
pub enum Report {
    Listed(Vec<SaveFile>),
    /// Another program changed the file of an autosave: it was not written.
    AutosaveTaken,
    Failed(String),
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
                    if let Some(report) = desk.run(job) {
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
    fn run(&mut self, job: Job) -> Option<Report> {
        let done = match job {
            Job::List => return Some(Report::Listed(self.folder.list())),
            Job::Wait(done) => {
                let _ = done.send(());
                return None;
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
                    Ok(Kept::Taken) => return Some(Report::AutosaveTaken),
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
        done.err().map(|error| Report::Failed(error.to_string()))
    }
}
