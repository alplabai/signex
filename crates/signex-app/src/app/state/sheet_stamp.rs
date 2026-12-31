//! The edit stamp of an open document (#859): what a read of its file
//! compares before its result replaces the document. Any difference means
//! the user edited it meanwhile, whichever route the edit took.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use super::DocumentState;
use super::document_kinds::document_kinds;
use crate::app::restore_job::EditStamp;

/// Hash `value` as it serializes.
fn feed<T: serde::Serialize>(hasher: &mut impl Hasher, value: &T) {
    // A value that fails to serialize hashes as empty and then compares equal
    // to itself; the engine revision and editor undo depth hashed alongside
    // still move on an edit.
    serde_json::to_vec(value).unwrap_or_default().hash(hasher);
}

/// The stamp of a `document` with `steps` undo steps.
pub(super) fn stamp_of<T: serde::Serialize>(document: &T, steps: usize) -> EditStamp {
    let mut hasher = DefaultHasher::new();
    feed(&mut hasher, document);
    steps.hash(&mut hasher);
    EditStamp(hasher.finish())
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

    /// Hash of everything an edit to `path` can change in memory, as its kind
    /// says ([`FileReader::edit_stamp`](super::document_kinds::FileReader));
    /// where no kind does, the hash of nothing.
    pub(crate) fn edit_stamp(&self, path: &Path) -> EditStamp {
        (document_kinds().into_iter())
            .filter_map(|kind| kind.file_reader())
            .find_map(|reader| reader.edit_stamp(self, path))
            .unwrap_or_else(|| EditStamp(DefaultHasher::new().finish()))
    }
}
