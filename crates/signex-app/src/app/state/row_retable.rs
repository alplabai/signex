//! A table rename moves the open rows' drafts (#3260): the core holds the
//! drafts, so the move runs through it.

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
        library_state.retable_rows_with_drafts(library, old, new, &mut self.row_drafts)
    }
}
