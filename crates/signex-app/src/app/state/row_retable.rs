//! A table rename moves the open rows' drafts (#3260): the core holds the
//! drafts, so it re-keys them; the library state re-keys its own maps.

use std::collections::HashMap;
use std::path::Path;

use super::DocumentState;
use crate::library::state::{EditorAddress, LibraryState};

impl DocumentState {
    /// Move every open row of table `old` in `library` to table `new`: its
    /// draft here and its view and keys in `library_state`. Returns each
    /// moved row's old and new address.
    pub(crate) fn retable_rows(
        &mut self,
        library_state: &mut LibraryState,
        library: &Path,
        old: &str,
        new: &str,
    ) -> Vec<(EditorAddress, EditorAddress)> {
        let held: Vec<EditorAddress> = self.row_drafts.keys().cloned().collect();
        let moved = library_state.retable_rows(library, old, new, &held);
        let renamed: HashMap<EditorAddress, EditorAddress> = moved.iter().cloned().collect();
        self.row_drafts = std::mem::take(&mut self.row_drafts)
            .into_iter()
            .map(|(key, draft)| (renamed.get(&key).cloned().unwrap_or(key), draft))
            .collect();
        moved
    }
}
