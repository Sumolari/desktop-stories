//! The saved games of a host with a file system: a folder of `*.wld` files, and a cache
//! folder with a thumbnail for each save (`{name}.{modified ms}.png`). A thumbnail of an
//! old version of a file does not match its name, so the UI makes a new one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use da_ui_model::autosave::AutosaveFile;
use da_ui_model::save_name::is_autosave;
use da_ui_model::saves::{MAX_SAVES, SaveFile, SavePicture};

/// The largest save that the list reads. A world file of the original is about 200 KB.
pub const MAX_SAVE_BYTES: u64 = 8 * 1024 * 1024;

/// What [`SaveFolder::keep`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// The file has this date now.
    At(i64),
    /// Another program changed the file: it stays as it is.
    Taken,
}

/// The saves folder and the thumbnail cache of a host.
#[derive(Clone, Debug)]
pub struct SaveFolder {
    saves: PathBuf,
    cache: PathBuf,
}

impl SaveFolder {
    /// The saves in `saves`, their thumbnails in `cache`. Makes both folders.
    ///
    /// # Errors
    /// When a folder cannot be made.
    pub fn new(saves: PathBuf, cache: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&saves)?;
        fs::create_dir_all(&cache)?;
        Ok(Self { saves, cache })
    }

    /// The folder of the saves.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.saves
    }

    /// The saves, with the thumbnails that the cache has. A file that cannot be read is
    /// not in the list.
    #[must_use]
    pub fn list(&self) -> Vec<SaveFile> {
        let Ok(entries) = fs::read_dir(&self.saves) else {
            return Vec::new();
        };
        let mut files: Vec<(i64, String)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                if !is_save_name(&name) {
                    return None;
                }
                let meta = entry.metadata().ok()?;
                if !meta.is_file() || meta.len() > MAX_SAVE_BYTES {
                    return None;
                }
                Some((modified_ms(&meta), name))
            })
            .collect();
        files.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        files.truncate(MAX_SAVES);
        files
            .into_iter()
            .filter_map(|(modified_ms, name)| {
                Some(SaveFile {
                    bytes: fs::read(self.saves.join(&name)).ok()?,
                    picture: self.cached_picture(&name, modified_ms),
                    name,
                    modified_ms,
                })
            })
            .collect()
    }

    /// Writes the save `name` (a new file, or in place of the file) and caches `picture`.
    ///
    /// # Errors
    /// When `name` is not a save name, or the file cannot be written.
    pub fn write(&self, name: &str, bytes: &[u8], picture: Option<&SavePicture>) -> io::Result<()> {
        if !is_save_name(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a save name",
            ));
        }
        let path = self.saves.join(name);
        let temporary = self.saves.join(format!(".{name}.part"));
        fs::write(&temporary, bytes)?;
        fs::rename(&temporary, &path)?;
        self.forget_pictures(name);
        if let Some(picture) = picture {
            let modified = fs::metadata(&path).map(|meta| modified_ms(&meta))?;
            self.cache_picture(name, modified, picture);
        }
        Ok(())
    }

    /// Writes the autosave `name`, unless its file is there with another date than `known`:
    /// then another program changed it.
    ///
    /// # Errors
    /// The errors of [`Self::write`].
    pub fn keep(&self, name: &str, bytes: &[u8], known: Option<i64>) -> io::Result<Kept> {
        let path = self.saves.join(name);
        if let Ok(meta) = fs::metadata(&path)
            && known != Some(modified_ms(&meta))
        {
            return Ok(Kept::Taken);
        }
        self.write(name, bytes, None)?;
        Ok(Kept::At(modified_ms(&fs::metadata(&path)?)))
    }

    /// The newest autosave whose bytes `fits` accepts.
    pub fn newest_autosave(&self, fits: impl Fn(&[u8]) -> bool) -> Option<(AutosaveFile, Vec<u8>)> {
        let mut files: Vec<(i64, String)> = fs::read_dir(&self.saves)
            .ok()?
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let meta = entry.metadata().ok()?;
                let fits = is_autosave(&name) && meta.is_file() && meta.len() <= MAX_SAVE_BYTES;
                fits.then(|| (modified_ms(&meta), name))
            })
            .collect();
        files.sort_unstable();
        files.into_iter().rev().find_map(|(modified, name)| {
            let bytes = fs::read(self.saves.join(&name)).ok().filter(|b| fits(b))?;
            let file = AutosaveFile {
                name,
                modified_ms: Some(modified),
            };
            Some((file, bytes))
        })
    }

    /// Deletes the save `name` and its thumbnails. A save that is gone already is no error.
    ///
    /// # Errors
    /// When `name` is not a save name, or the file cannot be deleted.
    pub fn delete(&self, name: &str) -> io::Result<()> {
        if !is_save_name(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a save name",
            ));
        }
        self.forget_pictures(name);
        match fs::remove_file(self.saves.join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// Caches `picture` as the thumbnail of `name` at `modified_ms`. A cache is not
    /// necessary: when it fails, the UI makes the picture again next time.
    pub fn cache_picture(&self, name: &str, modified_ms: i64, picture: &SavePicture) {
        if !is_save_name(name) {
            return;
        }
        if let Some(png) = encode_png(picture) {
            let _ = fs::write(self.cache.join(picture_name(name, modified_ms)), png);
        }
    }

    fn cached_picture(&self, name: &str, modified_ms: i64) -> Option<SavePicture> {
        let png = fs::read(self.cache.join(picture_name(name, modified_ms))).ok()?;
        decode_png(&png).filter(SavePicture::is_valid)
    }

    fn forget_pictures(&self, name: &str) {
        let prefix = format!("{name}.");
        let Ok(entries) = fs::read_dir(&self.cache) else {
            return;
        };
        for entry in entries.flatten() {
            if entry
                .file_name()
                .to_str()
                .and_then(|file| file.strip_prefix(&prefix))
                .is_some_and(|rest| has_extension(rest, "png"))
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// The time now, in ms since 1970 UTC.
pub(crate) fn now_ms() -> i64 {
    ms_since_1970(SystemTime::now())
}

/// Whether `name` is the name of a save in the folder: `*.wld`, no folder, not hidden.
#[must_use]
pub fn is_save_name(name: &str) -> bool {
    name.len() > ".wld".len()
        && name.len() <= 64
        && has_extension(name, "wld")
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '\0'])
}

fn has_extension(name: &str, extension: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

fn picture_name(name: &str, modified_ms: i64) -> String {
    format!("{name}.{modified_ms}.png")
}

fn modified_ms(meta: &fs::Metadata) -> i64 {
    meta.modified().map_or(0, ms_since_1970)
}

fn ms_since_1970(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|age| i64::try_from(age.as_millis()).ok())
        .unwrap_or(0)
}

/// A thumbnail as a PNG file. The pixels are opaque, so straight and premultiplied RGBA
/// are the same.
#[must_use]
pub fn encode_png(picture: &SavePicture) -> Option<Vec<u8>> {
    let size = tiny_skia::IntSize::from_wh(picture.width, picture.height)?;
    let pixmap = tiny_skia::Pixmap::from_vec(picture.rgba.clone(), size)?;
    pixmap.encode_png().ok()
}

/// A thumbnail from a PNG file of [`encode_png`].
#[must_use]
pub fn decode_png(png: &[u8]) -> Option<SavePicture> {
    let pixmap = tiny_skia::Pixmap::decode_png(png).ok()?;
    Some(SavePicture {
        width: pixmap.width(),
        height: pixmap.height(),
        rgba: pixmap.take(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Kept, SaveFolder, is_save_name};
    use da_ui_model::saves::{PICTURE_SIDE, SavePicture};

    fn folder(test: &str) -> SaveFolder {
        let root =
            std::env::temp_dir().join(format!("da-save-folder-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        SaveFolder::new(root.join("Saves"), root.join("Thumbnails")).expect("the folders")
    }

    fn picture() -> SavePicture {
        let side = PICTURE_SIDE as usize;
        SavePicture {
            width: PICTURE_SIDE,
            height: PICTURE_SIDE,
            rgba: (0..side * side)
                .flat_map(|at| [u8::try_from(at % 251).unwrap_or(0), 40, 90, 255])
                .collect(),
        }
    }

    #[test]
    fn a_written_save_lists_with_its_thumbnail_until_it_is_deleted() {
        let saves = folder("write");
        saves
            .write("SAVE0001.WLD", &[1, 2, 3], Some(&picture()))
            .expect("written");
        std::fs::write(saves.path().join("notes.txt"), b"no").expect("a file");
        let list = saves.list();
        assert_eq!(list.len(), 1, "only *.wld");
        assert_eq!(list[0].name, "SAVE0001.WLD");
        assert_eq!(list[0].bytes, [1, 2, 3]);
        assert_eq!(list[0].picture.as_ref(), Some(&picture()));
        saves.write("SAVE0001.WLD", &[4], None).expect("replaced");
        assert_eq!(
            saves.list()[0].picture,
            None,
            "an old thumbnail does not show"
        );
        saves.delete("SAVE0001.WLD").expect("deleted");
        assert_eq!(saves.list().len(), 0);
    }

    #[test]
    fn an_autosave_that_another_program_changed_is_not_written() {
        let saves = folder("keep");
        let name = "AUTO0000000A.WLD";
        let Ok(Kept::At(date)) = saves.keep(name, &[1], None) else {
            panic!("a new file");
        };
        assert!(matches!(
            saves.keep(name, &[2], Some(date)),
            Ok(Kept::At(_))
        ));
        assert_eq!(saves.keep(name, &[3], None).expect("no error"), Kept::Taken);
        assert_eq!(saves.list()[0].bytes, [2]);
    }

    #[test]
    fn the_newest_autosave_that_fits_goes_on() {
        let saves = folder("newest");
        let write = |name: &str, bytes: &[u8], seconds: u64| {
            saves.write(name, bytes, None).expect("written");
            let file = std::fs::File::options()
                .write(true)
                .open(saves.path().join(name))
                .expect("the file");
            let date = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
            file.set_modified(date).expect("a date");
        };
        write("AUTO0000000B.WLD", &[1], 10);
        write("AUTO0000000A.WLD", &[1], 20);
        write("AUTO0000000C.WLD", &[2], 30);
        write("SAVE0001.WLD", &[1], 40);
        let (file, bytes) = saves
            .newest_autosave(|bytes| bytes == [1])
            .expect("an autosave");
        assert_eq!(file.name, "AUTO0000000A.WLD");
        assert_eq!((file.modified_ms, bytes), (Some(20_000), vec![1]));
        assert!(saves.newest_autosave(|bytes| bytes == [9]).is_none());
    }

    #[test]
    fn only_plain_world_file_names_are_saves() {
        assert!(is_save_name("SAVE0001.WLD"));
        assert!(is_save_name("mi partida.wld"));
        for name in [
            "../x.wld",
            "a/b.wld",
            ".hidden.wld",
            ".wld",
            "x.wld.png",
            "c:x.wld",
        ] {
            assert!(!is_save_name(name), "{name}");
        }
        assert!(folder("names").write("../x.wld", &[1], None).is_err());
    }
}
