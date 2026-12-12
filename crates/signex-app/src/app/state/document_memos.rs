//! Data the views derive from an open document, kept by the document's
//! revision so a view pass reads it instead of deriving it again (#3740).
//! Filled on demand from `&self`, like `DocumentState::ownership`. A
//! revision names one content of its document, so an entry is never stale:
//! an edit, an undo or a reload moves the revision and the next read
//! derives afresh.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::PcbLayer;

#[cfg(test)]
thread_local! {
    /// Test probe: how many times this thread walked a board for the layers
    /// it uses.
    pub(crate) static USED_LAYER_WALKS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// The memos, one per kind of derived data.
#[derive(Default)]
pub(crate) struct DocumentMemos {
    /// The layers each board uses (Used On), by path, with the board
    /// revision they were read at. Board revisions are unique per path.
    used_layers: RefCell<HashMap<PathBuf, (u64, Arc<HashSet<PcbLayer>>)>>,
}

impl DocumentMemos {
    /// The layers `board` uses, `board` being the board at `path` at
    /// `revision`: walked once per revision, then shared by the Layers
    /// panel, the layer strip and the Layer dropdown.
    pub(crate) fn used_layers(
        &self,
        path: &Path,
        revision: u64,
        board: &PcbBoard,
    ) -> Arc<HashSet<PcbLayer>> {
        let mut boards = self.used_layers.borrow_mut();
        if let Some((at, used)) = boards.get(path)
            && *at == revision
        {
            return Arc::clone(used);
        }
        #[cfg(test)]
        USED_LAYER_WALKS.with(|n| n.set(n.get() + 1));
        let used = Arc::new(signex_renderer::pcb::used_layers(board));
        boards.insert(path.to_path_buf(), (revision, Arc::clone(&used)));
        used
    }
}
