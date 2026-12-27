//! The edit target of a run from operands (#2704, ADR-0006 command inventory
//! row 23): whether an edit may start on it.

use std::path::{Path, PathBuf};

use super::EditRefusal;
use crate::app::state::DocumentState;

impl DocumentState {
    /// The sheet an edit may start on: the edit target's path, or why not (no
    /// schematic open, or a read-only sheet). The lease is not asked here: the
    /// caller asks it for the returned path, before it runs the edit.
    pub(crate) fn admit_edit(&mut self) -> Result<PathBuf, EditRefusal> {
        let open = self
            .edit_path()
            .filter(|path| self.engines.contains_key(*path));
        let Some(path) = open.map(Path::to_path_buf) else {
            return Err(EditRefusal {
                reason: "no schematic is open".to_string(),
                notice: None,
            });
        };
        match self.refuse_read_only_at(&path) {
            Some(refusal) => Err(refusal),
            None => Ok(path),
        }
    }
}
