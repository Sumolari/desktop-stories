//! The saved games of the save picker (decision 76): the list that the host gives with
//! [`crate::ui::Ui::set_saves`], newest first, with a thumbnail of the game area and a label
//! from the game for each one.
//!
//! The host keeps the files and a cache of the thumbnails. A save without a cached
//! thumbnail gets one from its bytes ([`Saves::next_missing`], one save for each frame), and
//! the UI gives it to the host to cache ([`crate::ui::HostRequest::CacheSavePicture`]).

use std::sync::Arc;

use da_frontend::{RgbImage, WorldSummary};

use crate::TextureId;
use crate::autosave::{AutosaveFile, is_autosave};
use crate::ui::GamePicture;

/// The side of a thumbnail in pixels: the game area (288 px) at half size.
pub const PICTURE_SIDE: u32 = 144;

/// The texture ids of the thumbnails: `SAVE_TEXTURE_BASE + row`.
pub const SAVE_TEXTURE_BASE: u32 = 0x5341_0000;

/// The most saves that the picker lists.
pub const MAX_SAVES: usize = 200;

/// The file name of a new save: `SAVE` and 4 digits.
const PREFIX: &str = "SAVE";
const EXTENSION: &str = ".WLD";

/// A thumbnail: straight RGBA8, `width × height` pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavePicture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl SavePicture {
    /// The game area of the engine (RGB, 288 px) at [`PICTURE_SIDE`]: each pixel is the
    /// mean of 2 × 2 pixels.
    #[must_use]
    pub fn from_game_area(image: &RgbImage) -> Self {
        let (width, height) = (image.width / 2, image.height / 2);
        let mut rgba = Vec::with_capacity(width * height * 4);
        let at = |x: usize, y: usize, channel: usize| {
            u32::from(
                image
                    .pixels
                    .get((y * image.width + x) * 3 + channel)
                    .copied()
                    .unwrap_or(0),
            )
        };
        for y in 0..height {
            for x in 0..width {
                for channel in 0..3 {
                    let sum = at(2 * x, 2 * y, channel)
                        + at(2 * x + 1, 2 * y, channel)
                        + at(2 * x, 2 * y + 1, channel)
                        + at(2 * x + 1, 2 * y + 1, channel);
                    rgba.push(u8::try_from(sum / 4).unwrap_or(u8::MAX));
                }
                rgba.push(u8::MAX);
            }
        }
        Self {
            width: u32::try_from(width).unwrap_or(0),
            height: u32::try_from(height).unwrap_or(0),
            rgba,
        }
    }

    /// The picture has the size of its pixels.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.rgba.len() == (self.width * self.height * 4) as usize
    }
}

/// One saved game as the host gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFile {
    /// The file name, for example `SAVE0001.WLD`.
    pub name: String,
    /// The last change of the file, in ms since 1970-01-01 UTC.
    pub modified_ms: i64,
    pub bytes: Vec<u8>,
    /// The cached thumbnail, if the host has one for this name and this time.
    pub picture: Option<SavePicture>,
}

/// One row of the picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveRow {
    pub name: String,
    pub modified_ms: i64,
    pub bytes: Vec<u8>,
    pub picture: Option<SavePicture>,
    /// Changes when the picture changes (the texture version).
    pub version: u64,
    /// The label from the game; `None` until the UI reads the file.
    pub label: Option<String>,
    /// The date and time of the save, in the time zone of the host.
    pub when: String,
    /// The UI read the file, and it is not a world.
    pub broken: bool,
}

impl SaveRow {
    #[must_use]
    pub fn is_autosave(&self) -> bool {
        is_autosave(&self.name)
    }

    /// The UI still has to read the file (for the label, and the picture if none).
    #[must_use]
    pub const fn needs_reading(&self) -> bool {
        self.label.is_none() && !self.broken
    }
}

/// The saved games and the state of the picker.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saves {
    /// Shared: the UI compares the screens of each frame with a copy of the last ones, and
    /// a row holds the bytes of its file.
    rows: Arc<Vec<SaveRow>>,
    /// The rows that the list shows, as places in `rows`: no autosaves in Save.
    shown: Vec<usize>,
    /// The autosave that the player opened, until [`Self::take_opened`].
    opened: Option<AutosaveFile>,
    /// The names of the saves of the other game, which the list does not show.
    other_names: Vec<String>,
    /// The host gave the list at least once.
    listed: bool,
    next_version: u64,
    /// The pictures that the host has: (row, version).
    uploaded: Vec<(usize, u64)>,
    /// The row that the footer buttons use: in Save, 0 is "New save" and `n` is shown save
    /// `n - 1`; in Open, `n` is shown save `n`.
    pub(crate) selected: usize,
    /// The name for the next file that the game saves (a replaced save), else a new name.
    target: Option<String>,
    /// The picker shows Save ("New save" is row 0), else Open.
    saving: bool,
}

impl Saves {
    #[must_use]
    pub fn rows(&self) -> &[SaveRow] {
        &self.rows
    }

    /// The host gave the list at least once.
    #[must_use]
    pub const fn listed(&self) -> bool {
        self.listed
    }

    /// The names of the saves of the other game: a new save must not take one of them.
    pub fn set_other_names(&mut self, names: Vec<String>) {
        self.other_names = names;
    }

    /// Takes the list of the host, newest first, and keeps the labels and the pictures of
    /// the files that did not change. `utc_offset_minutes`: the time zone of the host.
    pub fn set(&mut self, mut files: Vec<SaveFile>, utc_offset_minutes: i32) {
        files.sort_by(|a, b| {
            b.modified_ms
                .cmp(&a.modified_ms)
                .then_with(|| a.name.cmp(&b.name))
        });
        files.truncate(MAX_SAVES);
        let selected_name = self.selected_name(self.saving).map(str::to_owned);
        let old = std::mem::take(&mut self.rows);
        let mut rows = Vec::with_capacity(files.len());
        for file in files {
            let kept = old
                .iter()
                .find(|row| row.name == file.name && row.modified_ms == file.modified_ms);
            let picture = file
                .picture
                .filter(SavePicture::is_valid)
                .or_else(|| kept.and_then(|row| row.picture.clone()));
            self.next_version += 1;
            rows.push(SaveRow {
                when: when_text(file.modified_ms, utc_offset_minutes),
                label: kept.and_then(|row| row.label.clone()),
                broken: kept.is_some_and(|row| row.broken),
                name: file.name,
                modified_ms: file.modified_ms,
                bytes: file.bytes,
                picture,
                version: self.next_version,
            });
        }
        self.rows = Arc::new(rows);
        self.show_rows();
        self.uploaded.clear();
        self.listed = true;
        // A save that is gone (deleted): the row at its place, or the last row.
        self.selected = self
            .selected
            .min(self.row_count(self.saving).saturating_sub(1));
        if let Some(name) = selected_name {
            self.select_name(&name, self.saving);
        }
    }

    fn show_rows(&mut self) {
        let shows = |row: &SaveRow| !(self.saving && row.is_autosave());
        let rows = self.rows.iter().enumerate();
        self.shown = rows
            .filter(|(_, row)| shows(row))
            .map(|(at, _)| at)
            .collect();
    }

    /// The save at place `index` of the list, and its place in [`Self::rows`].
    #[must_use]
    pub fn shown_row(&self, index: usize) -> Option<(usize, &SaveRow)> {
        let at = *self.shown.get(index)?;
        Some((at, self.rows.get(at)?))
    }

    /// Notes that the game opens the selected save: an autosave goes on in its file.
    pub fn note_opened(&mut self) {
        self.opened = self
            .selected_save(false)
            .filter(|row| row.is_autosave())
            .map(|row| AutosaveFile {
                name: row.name.clone(),
                modified_ms: Some(row.modified_ms),
            });
    }

    /// The game opens the autosave `file`.
    pub fn set_opened(&mut self, file: AutosaveFile) {
        self.opened = Some(file);
    }

    pub const fn take_opened(&mut self) -> Option<AutosaveFile> {
        self.opened.take()
    }

    /// The first row that the UI still has to read.
    #[must_use]
    pub fn next_missing(&self) -> Option<usize> {
        self.rows.iter().position(SaveRow::needs_reading)
    }

    /// The UI read row `index`: its summary (`None`: not a world) and, if the row had no
    /// picture, the one made from the file. Gives the picture to cache, if new.
    pub fn read(
        &mut self,
        index: usize,
        summary: Option<&WorldSummary>,
        picture: Option<SavePicture>,
    ) -> Option<SavePicture> {
        let row = Arc::make_mut(&mut self.rows).get_mut(index)?;
        match summary {
            Some(summary) => row.label = Some(label(summary)),
            None => row.broken = true,
        }
        if row.picture.is_some() {
            return None;
        }
        let picture = picture?;
        row.picture = Some(picture.clone());
        self.next_version += 1;
        row.version = self.next_version;
        Some(picture)
    }

    /// The texture of the thumbnail of row `index`, if it has one.
    #[must_use]
    pub fn texture(&self, index: usize) -> Option<TextureId> {
        let row = self.rows.get(index)?;
        row.picture.as_ref()?;
        Some(TextureId::Picture {
            id: SAVE_TEXTURE_BASE + u32::try_from(index).ok()?,
            version: row.version,
        })
    }

    /// Whether the host needs the picture of row `index` now; notes that it gets it.
    pub fn needs_upload(&mut self, index: usize) -> bool {
        let Some(row) = self.rows.get(index) else {
            return false;
        };
        if row.picture.is_none() || self.uploaded.contains(&(index, row.version)) {
            return false;
        }
        self.uploaded.retain(|&(other, _)| other != index);
        self.uploaded.push((index, row.version));
        true
    }

    /// [`Self::needs_upload`] for the texture `id` (see [`Self::texture`]).
    pub fn needs_upload_id(&mut self, id: u32) -> bool {
        id.checked_sub(SAVE_TEXTURE_BASE)
            .and_then(|index| usize::try_from(index).ok())
            .is_some_and(|index| self.needs_upload(index))
    }

    /// The renderer lost its textures.
    pub fn textures_lost(&mut self) {
        self.uploaded.clear();
    }

    /// The pixels of the texture `id` (see [`Self::texture`]).
    #[must_use]
    pub fn picture(&self, id: u32) -> Option<GamePicture> {
        let index = usize::try_from(id.checked_sub(SAVE_TEXTURE_BASE)?).ok()?;
        let picture = self.rows.get(index)?.picture.as_ref()?;
        Some(GamePicture {
            texture: self.texture(index)?,
            width: picture.width,
            height: picture.height,
            rgba: picture.rgba.clone(),
        })
    }

    /// A file name that no save has: `SAVE` and the next number.
    #[must_use]
    pub fn new_name(&self) -> String {
        let number = |name: &str| -> Option<u32> {
            let upper = name.to_ascii_uppercase();
            upper
                .strip_prefix(PREFIX)?
                .strip_suffix(EXTENSION)?
                .parse()
                .ok()
        };
        let next = self
            .rows
            .iter()
            .map(|row| &row.name)
            .chain(&self.other_names)
            .filter_map(|name| number(name))
            .max()
            .map_or(1, |max| max + 1);
        format!("{PREFIX}{next:04}{EXTENSION}")
    }

    /// The name for the next file that the game saves: the save that the player chose to
    /// replace, else a new name.
    pub fn take_target(&mut self) -> String {
        self.target.take().unwrap_or_else(|| self.new_name())
    }

    /// The player chose to save into `name` (`None`: a new file).
    pub fn set_target(&mut self, name: Option<String>) {
        self.target = name;
    }

    fn index_of(&self, name: &str) -> Option<usize> {
        self.shown.iter().position(|&at| self.rows[at].name == name)
    }

    /// The save of the selected row, if it is a save: in Save (`saving`), row 0 is "New
    /// save".
    #[must_use]
    pub fn selected_save(&self, saving: bool) -> Option<&SaveRow> {
        let index = if saving {
            self.selected.checked_sub(1)?
        } else {
            self.selected
        };
        self.shown_row(index).map(|(_, row)| row)
    }

    fn selected_name(&self, saving: bool) -> Option<&str> {
        self.selected_save(saving).map(|row| row.name.as_str())
    }

    /// Selects the row of the save `name`.
    pub fn select_name(&mut self, name: &str, saving: bool) {
        if let Some(index) = self.index_of(name) {
            self.selected = index + usize::from(saving);
        }
    }

    /// The count of rows of the picker: the saves, and "New save" in Save.
    #[must_use]
    pub fn row_count(&self, saving: bool) -> usize {
        self.shown.len() + usize::from(saving)
    }

    /// The picker opens: Save (`saving`) or Open, on the first row.
    pub fn open(&mut self, saving: bool) {
        self.saving = saving;
        self.selected = 0;
        self.show_rows();
    }

    /// The picker shows Save, else Open.
    #[must_use]
    pub const fn saving(&self) -> bool {
        self.saving
    }

    /// Selects row `row`. True when it changed.
    pub fn select(&mut self, row: usize, saving: bool) -> bool {
        let row = row.min(self.row_count(saving).saturating_sub(1));
        let changed = self.selected != row;
        if changed {
            self.selected = row;
        }
        changed
    }
}

/// The label of a save: the goal of its world, its solved puzzles and its play time.
#[must_use]
pub fn label(summary: &WorldSummary) -> String {
    let (solved, puzzles) = (summary.solved.to_string(), summary.puzzles.to_string());
    let played = played_text(summary.played);
    let counts = [
        ("solved", solved.as_str().into()),
        ("puzzles", puzzles.as_str().into()),
        ("played", played.as_str().into()),
    ];
    match &summary.goal {
        Some(goal) => {
            let mut args = counts.to_vec();
            args.push(("goal", goal.as_str().into()));
            da_i18n::text_with("saves-label", &args)
        }
        None => da_i18n::text_with("saves-label-no-goal", &counts),
    }
}

/// A play time in hours and minutes ("1 h 05 min"), or in minutes under an hour.
#[must_use]
pub fn played_text(played: std::time::Duration) -> String {
    let minutes = played.as_secs() / 60;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    if hours == 0 {
        let minutes = minutes.to_string();
        return da_i18n::text_with(
            "saves-played-minutes",
            &[("minutes", minutes.as_str().into())],
        );
    }
    let (hours, minutes) = (hours.to_string(), format!("{minutes:02}"));
    da_i18n::text_with(
        "saves-played",
        &[
            ("hours", hours.as_str().into()),
            ("minutes", minutes.as_str().into()),
        ],
    )
}

/// The date and time `ms` (ms since 1970 UTC) in a time zone `offset_minutes` east of UTC,
/// in the form of the language.
#[must_use]
pub fn when_text(ms: i64, offset_minutes: i32) -> String {
    let minutes = ms.div_euclid(60_000) + i64::from(offset_minutes);
    let days = minutes.div_euclid(24 * 60);
    let in_day = minutes.rem_euclid(24 * 60);
    let (year, month, day) = civil_from_days(days);
    let parts = [
        year.to_string(),
        format!("{month:02}"),
        format!("{day:02}"),
        format!("{:02}", in_day / 60),
        format!("{:02}", in_day % 60),
    ];
    let names = ["year", "month", "day", "hour", "minute"];
    let args: Vec<(&str, da_i18n::Value<'_>)> = names
        .iter()
        .zip(&parts)
        .map(|(&name, part)| (name, part.as_str().into()))
        .collect();
    da_i18n::text_with("saves-when", &args)
}

/// The note of a game that the player played last at `ms`, as [`when_text`].
#[must_use]
pub fn last_played_text(ms: i64, offset_minutes: i32) -> String {
    let minutes = ms.div_euclid(60_000) + i64::from(offset_minutes);
    let (_, month, day) = civil_from_days(minutes.div_euclid(24 * 60));
    #[expect(clippy::cast_precision_loss, reason = "a month and a day are small")]
    let number = |value: i64| da_i18n::Value::Number(value as f64);
    da_i18n::text_with(
        "dialog-game-last-played",
        &[("month", number(month)), ("day", number(day))],
    )
}

/// The year, month and day of `days` since 1970-01-01 (the civil calendar; Howard
/// Hinnant, "chrono-Compatible Low-Level Date Algorithms").
const fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, modified_ms: i64) -> SaveFile {
        SaveFile {
            name: name.to_owned(),
            modified_ms,
            bytes: vec![1, 2, 3],
            picture: None,
        }
    }

    #[test]
    fn the_list_is_newest_first_and_new_names_count_up() {
        let mut saves = Saves::default();
        assert_eq!(saves.new_name(), "SAVE0001.WLD");
        saves.set(
            vec![
                file("SAVE0001.WLD", 10),
                file("save0007.wld", 30),
                file("MINE.WLD", 20),
            ],
            0,
        );
        let names: Vec<&str> = saves.rows().iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["save0007.wld", "MINE.WLD", "SAVE0001.WLD"]);
        assert_eq!(saves.new_name(), "SAVE0008.WLD");
        assert_eq!(saves.take_target(), "SAVE0008.WLD");
        saves.set_target(Some("MINE.WLD".to_owned()));
        assert_eq!(saves.take_target(), "MINE.WLD");
        assert_eq!(saves.take_target(), "SAVE0008.WLD");
    }

    #[test]
    fn autosaves_are_only_in_open() {
        let mut saves = Saves::default();
        saves.set(vec![file("A.WLD", 10), file("AUTO0000000A.WLD", 20)], 0);
        saves.open(false);
        assert_eq!(saves.row_count(false), 2);
        saves.note_opened();
        let opened = saves.take_opened().expect("an autosave");
        assert_eq!(
            (opened.name.as_str(), opened.modified_ms),
            ("AUTO0000000A.WLD", Some(20))
        );
        assert_eq!(saves.take_opened(), None);
        saves.select(1, false);
        saves.note_opened();
        assert_eq!(saves.take_opened(), None, "a save of the player");
        saves.open(true);
        assert_eq!(saves.row_count(true), 2, "New save and A");
        saves.select(1, true);
        let selected = saves.selected_save(true).map(|row| row.name.as_str());
        assert_eq!(selected, Some("A.WLD"));
    }

    /// The play time shows in minutes under an hour, else in hours and minutes.
    #[test]
    fn the_play_time_shows_in_hours_and_minutes() {
        let text = |seconds| played_text(std::time::Duration::from_secs(seconds));
        assert_eq!(
            text(59),
            da_i18n::text_with("saves-played-minutes", &[("minutes", "0".into())])
        );
        assert_eq!(
            text(754),
            da_i18n::text_with("saves-played-minutes", &[("minutes", "12".into())])
        );
        assert_eq!(
            text(3900),
            da_i18n::text_with(
                "saves-played",
                &[("hours", "1".into()), ("minutes", "05".into())]
            )
        );
    }

    #[test]
    fn a_new_list_keeps_the_labels_of_files_that_did_not_change_and_the_selection() {
        let mut saves = Saves::default();
        saves.set(vec![file("A.WLD", 10), file("B.WLD", 20)], 0);
        assert_eq!(saves.next_missing(), Some(0));
        let summary = WorldSummary {
            goal: None,
            puzzles: 3,
            solved: 1,
            played: std::time::Duration::from_secs(754),
        };
        saves.read(0, Some(&summary), None);
        saves.read(1, None, None);
        assert_eq!(saves.next_missing(), None);
        saves.select(2, false);
        assert_eq!(
            saves.selected_save(false).map(|r| r.name.as_str()),
            Some("A.WLD")
        );
        saves.set(
            vec![file("B.WLD", 20), file("A.WLD", 15), file("C.WLD", 5)],
            0,
        );
        assert!(saves.rows()[0].label.is_some(), "B did not change");
        assert!(saves.rows()[1].label.is_none(), "A changed");
        assert_eq!(
            saves.selected_save(false).map(|r| r.name.as_str()),
            Some("A.WLD")
        );
    }

    /// A deleted save: the row at its place is selected, or the last row ("New save" when
    /// Save has no saves left), so that a row always shows as selected.
    #[test]
    fn after_a_delete_a_row_that_exists_is_selected() {
        let mut saves = Saves::default();
        saves.open(true);
        saves.set(vec![file("A.WLD", 10)], 0);
        saves.select(1, true);
        saves.set(Vec::new(), 0);
        assert_eq!(saves.selected, 0, "New save");
        saves.open(false);
        saves.set(
            vec![file("A.WLD", 30), file("B.WLD", 20), file("C.WLD", 10)],
            0,
        );
        saves.select(2, false);
        saves.set(vec![file("A.WLD", 30), file("B.WLD", 20)], 0);
        assert_eq!(
            saves.selected_save(false).map(|r| r.name.as_str()),
            Some("B.WLD")
        );
        saves.select(0, false);
        saves.set(
            vec![file("C.WLD", 40), file("A.WLD", 30), file("B.WLD", 20)],
            0,
        );
        assert_eq!(
            saves.selected_save(false).map(|r| r.name.as_str()),
            Some("A.WLD"),
            "Open keeps the selected save when a new one comes first"
        );
    }

    #[test]
    fn a_picture_made_from_a_file_goes_to_the_cache_once_and_to_the_host_once() {
        let mut saves = Saves::default();
        saves.set(vec![file("A.WLD", 10)], 0);
        assert_eq!(saves.texture(0), None);
        let picture = SavePicture {
            width: 1,
            height: 1,
            rgba: vec![1, 2, 3, 255],
        };
        let summary = WorldSummary {
            goal: Some("Pala".to_owned()),
            puzzles: 2,
            solved: 2,
            played: std::time::Duration::from_mins(65),
        };
        assert_eq!(
            saves.read(0, Some(&summary), Some(picture.clone())),
            Some(picture)
        );
        assert!(saves.texture(0).is_some());
        assert!(saves.needs_upload(0));
        assert!(!saves.needs_upload(0));
        let Some(TextureId::Picture { id, .. }) = saves.texture(0) else {
            panic!("a picture texture");
        };
        assert_eq!(saves.picture(id).map(|p| p.rgba), Some(vec![1, 2, 3, 255]));
        saves.textures_lost();
        assert!(saves.needs_upload(0));
    }

    #[test]
    fn the_last_day_of_a_game_shows_in_the_time_zone_of_the_host() {
        // 2026-12-27 23:30 UTC.
        let ms = 1_798_414_200_000;
        assert_eq!(last_played_text(ms, 0), "Last played Dec 27");
        assert_eq!(last_played_text(ms, 60), "Last played Dec 28");
    }

    #[test]
    fn dates_show_in_the_time_zone_of_the_host() {
        // 2026-12-22 23:30 UTC.
        let ms = 1_797_982_200_000;
        assert_eq!(when_text(ms, 0), "12/22/2026 23:30");
        assert_eq!(when_text(ms, 60), "12/23/2026 00:30");
        assert_eq!(when_text(0, -60), "12/31/1969 23:00");
    }

    #[test]
    fn a_game_area_shrinks_to_half_size() {
        let image = RgbImage {
            width: 2,
            height: 2,
            pixels: vec![0, 0, 0, 100, 100, 100, 0, 0, 0, 100, 100, 100],
        };
        let picture = SavePicture::from_game_area(&image);
        assert_eq!((picture.width, picture.height), (1, 1));
        assert_eq!(picture.rgba, [50, 50, 50, 255]);
    }
}
