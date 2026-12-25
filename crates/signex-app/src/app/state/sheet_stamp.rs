//! The sheet's part of the edit stamp (#859): what a read of a sheet's file
//! compares before its result replaces the open sheet.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use super::DocumentState;
use crate::app::restore_job::EditStamp;

/// Hash `value` as it serializes.
pub(in crate::app) fn feed<T: serde::Serialize>(hasher: &mut impl Hasher, value: &T) {
    // A value that fails to serialize hashes as empty and then compares equal
    // to itself; the engine revision and editor undo depth hashed alongside
    // still move on an edit.
    serde_json::to_vec(value).unwrap_or_default().hash(hasher);
}

impl DocumentState {
    /// Hash of everything an edit to the sheet at `path` can change in
    /// memory: its document, revision and net colours. With no sheet held
    /// there it is the hash of nothing.
    pub(crate) fn sheet_stamp(&self, path: &Path) -> EditStamp {
        let mut hasher = DefaultHasher::new();
        if let Some(engine) = self.engines.get(path) {
            feed(&mut hasher, engine.document());
            engine.revision().hash(&mut hasher);
            // Sorted: a map's iteration order is not part of its value.
            let mut colours: Vec<_> = engine.document().net_colors.iter().collect();
            colours.sort_by_key(|(id, _)| **id);
            feed(&mut hasher, &colours);
        }
        EditStamp(hasher.finish())
    }
}
