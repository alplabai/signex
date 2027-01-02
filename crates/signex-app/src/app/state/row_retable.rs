//! A table rename moves the open rows (#3260): the core holds their drafts
//! and tabs, so it re-keys them; the library state re-keys its own maps.

use std::collections::HashMap;
use std::path::Path;

use super::DocumentState;
use crate::app::TabKind;
use crate::library::state::{EditorAddress, LibraryState};

impl DocumentState {
    /// Move every open row of table `old` in `library` to table `new`: its
    /// draft and tab here and its view and keys in `library_state`. Returns
    /// each moved row's old and new address.
    ///
    /// The caller re-keys what else is kept by a row's tab path after this,
    /// never before: that re-key titles a tab it finds at the old path by
    /// the file stem of the new one, and a row tab is titled by its part.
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
        for (from, to) in &moved {
            self.retable_row_tab(from, to);
        }
        moved
    }

    /// Move the tab of the row at `from` to `to`; it keeps its title.
    fn retable_row_tab(&mut self, from: &EditorAddress, to: &EditorAddress) {
        let old_path = from.synthetic_tab_path();
        for tab in self.tabs.iter_mut().filter(|tab| tab.path == old_path) {
            tab.path = to.synthetic_tab_path();
            if let TabKind::ComponentEditor(editor) = &mut tab.kind {
                editor.table = to.table.clone();
            }
        }
    }
}
