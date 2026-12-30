use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use crate::plan::name_of_game;
use crate::record::{Step, Writer};
use crate::{Plan, PlayResult, files};

/// The files of one play in its folder.
pub struct Recording {
    folder: PathBuf,
    record: File,
    log: File,
    writer: Writer,
}

impl Recording {
    /// A new folder in `folder` for the play of `plan`. The folders of the plays have
    /// numbers, in the order of the plays.
    pub fn start(folder: &Path, plan: &Plan) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let last = fs::read_dir(folder)?
            .flatten()
            .filter_map(|entry| number(entry.file_name().to_str()?))
            .max()
            .unwrap_or(0);
        let game = name_of_game(plan.game);
        let folder = folder.join(format!("{:04}-{game}-{}", last + 1, plan.seed));
        fs::create_dir(&folder)?;
        fs::write(folder.join(files::PLAN), plan.to_text())?;
        Ok(Self {
            record: File::create(folder.join(files::RECORD))?,
            log: File::create(folder.join(files::LOG))?,
            writer: Writer::default(),
            folder,
        })
    }

    pub fn step(&mut self, step: &Step) -> io::Result<()> {
        match self.writer.line(step) {
            Some(line) => self.record.write_all(line.as_bytes()),
            None => Ok(()),
        }
    }

    pub fn log(&mut self, line: &str) -> io::Result<()> {
        writeln!(self.log, "{line}")
    }

    pub fn finish(&self, result: &PlayResult) -> io::Result<()> {
        fs::write(self.folder.join(files::RESULT), result.to_text())
    }
}

fn number(name: &str) -> Option<u32> {
    name.split_once('-')?.0.parse().ok()
}
