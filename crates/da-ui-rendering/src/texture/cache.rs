//! A file cache of the noise tiles in the cache folder of the app. The noise takes tens of
//! milliseconds at the start of the app on a slow device, and a read of the file takes a few.
//!
//! A file holds one tile: [`MAGIC`], the width and the height (`u32`, little-endian), then
//! the premultiplied RGBA bytes of [`super::noise_tile`]. Before it uses a file, the cache
//! makes [`CHECK_ROWS`] rows of the tile again and compares them with the file: so a file of
//! an older noise code, or a damaged one, is not used, and the cache makes the tile again and
//! writes it over the file. A write goes to a temporary file first and then takes its name,
//! so a stop of the app in a write leaves no part of a file.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use da_ui_model::NoiseKind;
use tiny_skia::{IntSize, Pixmap};

const MAGIC: &[u8; 8] = b"DANOISE1";
const HEADER: usize = MAGIC.len() + 8;

/// The rows that a file must have as [`super::noise_tile_rows`] makes them: the first, the
/// middle and the last (as parts of the height).
const CHECK_ROWS: [(u32, u32); 3] = [(0, 1), (1, 2), (1, 1)];

static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// Sets the folder of the cache, once, before the first renderer makes noise. With no
/// folder (the web page, the tests), [`cached_noise_tile`] makes each tile.
pub fn set_cache_folder(folder: PathBuf) {
    // A second call keeps the first folder: the tiles in it are still good.
    let _ = FOLDER.set(folder);
}

/// [`super::noise_tile`], from the cache folder when it has a good file for it. A tile that
/// the cache makes goes to the folder on another thread.
#[must_use]
pub fn cached_noise_tile(kind: NoiseKind, scale: f32) -> Pixmap {
    let Some(folder) = FOLDER.get() else {
        return super::noise_tile(kind, scale);
    };
    let (tile, made) = load_or_make(folder, kind, scale);
    if made {
        let file = tile_file(folder, kind, scale);
        let bytes = file_bytes(&tile);
        // The web has no threads (and no cache folder): there the write is on this thread.
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || store(&file, &bytes));
        #[cfg(target_arch = "wasm32")]
        store(&file, &bytes);
    }
    tile
}

/// The tile from its file in `folder`, or a new tile; `true` for a new one.
fn load_or_make(folder: &Path, kind: NoiseKind, scale: f32) -> (Pixmap, bool) {
    match load(&tile_file(folder, kind, scale), kind, scale) {
        Some(tile) => (tile, false),
        None => (super::noise_tile(kind, scale), true),
    }
}

fn tile_file(folder: &Path, kind: NoiseKind, scale: f32) -> PathBuf {
    let kind = match kind {
        NoiseKind::Leather => "leather",
    };
    folder.join(format!("noise-{kind}-{:08x}.bin", scale.to_bits()))
}

fn load(file: &Path, kind: NoiseKind, scale: f32) -> Option<Pixmap> {
    let mut bytes = std::fs::read(file).ok()?;
    let header = bytes.get(..HEADER)?;
    if &header[..MAGIC.len()] != MAGIC {
        return None;
    }
    let number = |at: usize| {
        header
            .get(at..at + 4)
            .and_then(|part| part.try_into().ok())
            .map(u32::from_le_bytes)
    };
    let size = IntSize::from_wh(number(MAGIC.len())?, number(MAGIC.len() + 4)?)?;
    let rows = CHECK_ROWS.map(|(part, of)| (size.height() - 1) * part / of);
    let expected = super::noise_tile_rows(kind, scale, &rows);
    let row_bytes = size.width() as usize * 4;
    if expected.len() != rows.len() * row_bytes {
        return None;
    }
    let data = &bytes[HEADER..];
    let same = rows
        .iter()
        .zip(expected.chunks_exact(row_bytes))
        .all(|(&row, expected)| {
            data.get(row as usize * row_bytes..)
                .and_then(|rest| rest.get(..row_bytes))
                == Some(expected)
        });
    if !same {
        return None;
    }
    bytes.drain(..HEADER);
    Pixmap::from_vec(bytes, size)
}

fn file_bytes(tile: &Pixmap) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER + tile.data().len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&tile.width().to_le_bytes());
    bytes.extend_from_slice(&tile.height().to_le_bytes());
    bytes.extend_from_slice(tile.data());
    bytes
}

/// Writes `bytes` as `file`. A cache that cannot write is only slower, so an error is
/// dropped.
fn store(file: &Path, bytes: &[u8]) {
    let temporary = file.with_extension("tmp");
    let written = file
        .parent()
        .is_some_and(|folder| std::fs::create_dir_all(folder).is_ok())
        && std::fs::write(&temporary, bytes).is_ok()
        && std::fs::rename(&temporary, file).is_ok();
    if !written {
        let _ = std::fs::remove_file(&temporary);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("da-noise-cache-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn a_stored_tile_loads_with_the_same_bytes() {
        let folder = folder("same");
        let (made, new) = load_or_make(&folder, NoiseKind::Leather, 0.25);
        assert!(new);
        let file = tile_file(&folder, NoiseKind::Leather, 0.25);
        store(&file, &file_bytes(&made));
        let (loaded, new) = load_or_make(&folder, NoiseKind::Leather, 0.25);
        assert!(!new);
        assert_eq!(loaded.data(), made.data());
        assert_eq!(
            (loaded.width(), loaded.height()),
            (made.width(), made.height())
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_wrong_file_is_not_used() {
        let folder = folder("wrong");
        let (made, _) = load_or_make(&folder, NoiseKind::Leather, 0.25);
        let file = tile_file(&folder, NoiseKind::Leather, 0.25);
        let good = file_bytes(&made);
        let last_row = good.len() - made.width() as usize * 4;
        let mut damaged_row = good.clone();
        damaged_row[last_row] ^= 1;
        let mut wrong_magic = good.clone();
        wrong_magic[0] ^= 1;
        let mut wrong_size = good.clone();
        wrong_size[MAGIC.len()] ^= 1;
        let short = good[..good.len() - 1].to_vec();
        for bytes in [damaged_row, wrong_magic, wrong_size, short, Vec::new()] {
            store(&file, &bytes);
            assert!(load_or_make(&folder, NoiseKind::Leather, 0.25).1);
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn check_rows_are_the_rows_of_the_tile() {
        let tile = crate::texture::noise_tile(NoiseKind::Leather, 0.5);
        let row_bytes = tile.width() as usize * 4;
        let rows = [0, 7, tile.height() - 1];
        let made = crate::texture::noise_tile_rows(NoiseKind::Leather, 0.5, &rows);
        for (row, bytes) in rows.iter().zip(made.chunks_exact(row_bytes)) {
            assert_eq!(
                &tile.data()[*row as usize * row_bytes..][..row_bytes],
                bytes
            );
        }
    }
}
