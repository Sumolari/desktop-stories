//! Which shadow masks the back ends keep. A mask is slow to make (a blur), and a screen that
//! closes and opens again (the journal) uses the same masks. So the back ends keep the masks
//! that the last frames used, up to a memory budget, and drop the masks that were not used for
//! the longest time first.

use std::collections::{HashMap, HashSet};

use da_ui_model::CacheKey;

/// The most bytes of shadow masks that a back end keeps.
pub const MASK_BUDGET_BYTES: usize = 64 << 20;

/// The frame in which each kept mask was last used.
#[derive(Debug, Default)]
pub struct Recent {
    frame: u64,
    last_used: HashMap<CacheKey, u64>,
}

impl Recent {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A frame used the masks `used`; `kept` gives the key and the size in bytes of each mask
    /// that the back end has (the masks of `used` that it makes later in the frame can be
    /// missing). Gives the keys of the masks to drop: the masks that were not
    /// used for the longest time, until the others fit in `budget`. A mask of this frame
    /// stays, even over the budget.
    pub fn end_frame(
        &mut self,
        used: &HashSet<CacheKey>,
        kept: impl Iterator<Item = (CacheKey, usize)>,
        budget: usize,
    ) -> HashSet<CacheKey> {
        self.frame += 1;
        for key in used {
            self.last_used.insert(*key, self.frame);
        }
        let mut kept: Vec<(u64, CacheKey, usize)> = kept
            .map(|(key, bytes)| (self.last_used.get(&key).copied().unwrap_or(0), key, bytes))
            .collect();
        let alive: HashSet<CacheKey> = kept.iter().map(|&(_, key, _)| key).collect();
        self.last_used
            .retain(|key, _| alive.contains(key) || used.contains(key));
        let mut total: usize = kept.iter().map(|&(_, _, bytes)| bytes).sum();
        kept.sort_unstable_by_key(|&(frame, _, _)| frame);
        let mut drop = HashSet::new();
        for (frame, key, bytes) in kept {
            if total <= budget || frame == self.frame {
                break;
            }
            total -= bytes;
            drop.insert(key);
            self.last_used.remove(&key);
        }
        drop
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_masks_that_were_not_used_for_the_longest_time_go_first() {
        let mut recent = Recent::new();
        let (a, b, c) = (CacheKey(1), CacheKey(2), CacheKey(3));
        let used = |keys: &[CacheKey]| keys.iter().copied().collect::<HashSet<_>>();
        let sizes = |keys: &[CacheKey]| keys.iter().map(|&key| (key, 10)).collect::<Vec<_>>();
        assert!(
            recent
                .end_frame(&used(&[a]), sizes(&[a]).into_iter(), 25)
                .is_empty()
        );
        assert!(
            recent
                .end_frame(&used(&[b]), sizes(&[a, b]).into_iter(), 25)
                .is_empty(),
            "a mask that this frame does not use stays while there is room"
        );
        assert_eq!(
            recent.end_frame(&used(&[c]), sizes(&[a, b, c]).into_iter(), 25),
            used(&[a])
        );
        assert!(
            recent
                .end_frame(&used(&[b, c]), sizes(&[b, c]).into_iter(), 5)
                .is_empty(),
            "the masks of this frame stay over the budget"
        );
    }
}
