//! The cache keys of the journal pictures (`Ui::keep_journal_pictures`): a hash of the
//! items of a part. The last keys stay with their items, so that a part that did not change
//! (each frame of a lifted tab) needs no new hash.

use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hasher};

use crate::{CacheKey, DrawItem, PartId};

/// The keys that stay: a few journal parts (its cover, and its sections).
const KEPT: usize = 8;

#[derive(Default)]
pub struct PictureKeys {
    /// Most recent last.
    kept: Vec<(PartId, Vec<DrawItem>, CacheKey)>,
}

/// Writes text into a hash.
struct HashWriter(DefaultHasher);

impl std::fmt::Write for HashWriter {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.0.write(text.as_bytes());
        Ok(())
    }
}

impl PictureKeys {
    /// The key of `items` of the part `id`: equal items give equal keys.
    pub fn key(&mut self, id: PartId, items: &[DrawItem]) -> CacheKey {
        if let Some(at) = self
            .kept
            .iter()
            .position(|(kept_id, kept, _)| *kept_id == id && kept.as_slice() == items)
        {
            let entry = self.kept.remove(at);
            let key = entry.2;
            self.kept.push(entry);
            return key;
        }
        let mut writer = HashWriter(DefaultHasher::new());
        // The text of each item holds all its fields.
        let _ = write!(writer, "{id:?}{items:?}");
        let key = CacheKey(writer.0.finish());
        if self.kept.len() >= KEPT {
            self.kept.remove(0);
        }
        self.kept.push((id, items.to_vec(), key));
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{IntRect, Rgba};

    fn rect(x: i32) -> DrawItem {
        DrawItem::FillRect {
            rect: IntRect::new(x, 0, 4, 4),
            color: Rgba::rgb(1, 2, 3),
        }
    }

    #[test]
    fn equal_items_give_equal_keys_and_other_items_other_keys() {
        let mut keys = PictureKeys::default();
        let first = keys.key(PartId(1), &[rect(0)]);
        assert_eq!(keys.key(PartId(1), &[rect(0)]), first);
        assert_ne!(keys.key(PartId(1), &[rect(1)]), first);
        assert_ne!(keys.key(PartId(2), &[rect(0)]), first);
        let mut fresh = PictureKeys::default();
        assert_eq!(
            fresh.key(PartId(1), &[rect(0)]),
            first,
            "the key comes from the items"
        );
    }
}
