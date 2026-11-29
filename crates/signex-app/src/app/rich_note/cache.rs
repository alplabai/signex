//! The rich note compile cache (#1114, #3248): outcomes by key, kept for the
//! session. Past [`CACHE_LIMIT`] entries the least recently used one goes,
//! never one a note of an open sheet still shows: a cache that emptied
//! itself when full dropped those notes, the sync compiled them again,
//! filled it and emptied it again, for ever, with more than 512 notes open.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use signex_notebook::note::NoteKey;

use super::NoteOutcome;

/// Entries kept before the least recently used ones go.
pub(crate) const CACHE_LIMIT: usize = 512;

/// The compiles by key, each with the tick it was last used at.
#[derive(Debug, Default)]
pub(crate) struct NoteCache {
    entries: HashMap<NoteKey, (Arc<NoteOutcome>, u64)>,
    tick: u64,
    /// The keys the open sheets' rich notes compile to, as the last sync
    /// read them: never evicted.
    in_use: HashSet<NoteKey>,
}

impl NoteCache {
    #[must_use]
    pub(crate) fn contains_key(&self, key: &NoteKey) -> bool {
        self.entries.contains_key(key)
    }

    /// The outcome of `key`, marked as used now.
    pub(crate) fn get(&mut self, key: &NoteKey) -> Option<&Arc<NoteOutcome>> {
        self.tick += 1;
        let tick = self.tick;
        let entry = self.entries.get_mut(key)?;
        entry.1 = tick;
        Some(&entry.0)
    }

    /// The keys the open sheets' notes use now.
    pub(crate) fn set_in_use(&mut self, keys: HashSet<NoteKey>) {
        self.in_use = keys;
    }

    /// Keep `outcome` for `key`, then drop the least recently used entries
    /// no open sheet uses until at most [`CACHE_LIMIT`] are left (more stay
    /// when the open sheets use more).
    pub(crate) fn insert(&mut self, key: NoteKey, outcome: Arc<NoteOutcome>) {
        self.tick += 1;
        self.entries.insert(key, (outcome, self.tick));
        let excess = self.entries.len().saturating_sub(CACHE_LIMIT);
        if excess == 0 {
            return;
        }
        let mut idle: Vec<(u64, NoteKey)> = (self.entries.iter())
            .filter(|(k, _)| **k != key && !self.in_use.contains(*k))
            .map(|(k, (_, used))| (*used, *k))
            .collect();
        idle.sort_unstable();
        for (_, old) in idle.into_iter().take(excess) {
            self.entries.remove(&old);
        }
    }
}
