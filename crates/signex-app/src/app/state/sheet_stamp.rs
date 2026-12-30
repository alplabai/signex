//! The edit stamp of an open document (#859): what a read of its file
//! compares before its result replaces the document. Any difference means
//! the user edited it meanwhile, whichever route the edit took.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use super::DocumentState;
use crate::app::restore_job::EditStamp;

/// Hash `value` as it serializes.
fn feed<T: serde::Serialize>(hasher: &mut impl Hasher, value: &T) {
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

    /// Hash of everything an edit to `path` can change in memory: the engine
    /// document and its colours, the open editor's container and undo depth,
    /// an open block diagram and its undo depth, and a PCB tab's board. Dirty
    /// flags are left out: saving unchanged content clears them and is not an
    /// edit.
    pub(crate) fn edit_stamp(&self, path: &Path) -> EditStamp {
        // No other kind of document shares a sheet's path.
        if self.engines.contains_key(path) {
            return self.sheet_stamp(path);
        }
        let mut hasher = DefaultHasher::new();
        if let Some(editor) = self.symbol_editors.get(path) {
            feed(&mut hasher, &editor.draft.file);
            editor.draft.history.undo_len().hash(&mut hasher);
        }
        if let Some(editor) = self.footprint_editors.get(path) {
            feed(&mut hasher, &editor.draft.file);
            editor.draft.history.undo_len().hash(&mut hasher);
        }
        if let Some(editor) = self.block_diagrams.editors.get(path) {
            feed(&mut hasher, &editor.diagram);
            editor.undo.len().hash(&mut hasher);
        }
        let at_path = (0..self.tabs.len()).filter(|&idx| self.tabs[idx].path == path);
        for engine in at_path.filter_map(|idx| self.tab_board_engine(idx)) {
            feed(&mut hasher, engine.board());
        }
        EditStamp(hasher.finish())
    }
}
