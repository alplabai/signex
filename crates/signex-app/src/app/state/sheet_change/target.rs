//! The edit target of a run from operands (#2704, ADR-0006 command inventory
//! rows 22 and 23): setting it for one run, and whether an edit may start on
//! it.

use std::path::{Path, PathBuf};

use signex_engine::DocumentPatch;

use super::EditRefusal;
use crate::app::core::event::{ChangeCause, CoreEvent};
use crate::app::state::DocumentState;

/// A run on a named sheet, from [`DocumentState::begin_edit_target`] to
/// [`DocumentState::finish_edit_target`].
#[derive(Debug)]
#[must_use = "finish it, or the edit target stays on this sheet"]
pub(crate) struct TargetTurn {
    path: PathBuf,
    /// The target to put back. `None` when no edit list was running: the run
    /// then owns the repaint; inside a list the list does.
    previous: Option<PathBuf>,
}

impl DocumentState {
    /// Make the sheet at `path` the edit target, as an agent's edit list sets
    /// it.
    pub(crate) fn begin_edit_target(&mut self, path: &Path) -> TargetTurn {
        let previous = self.agent_edits.target.replace(path.to_path_buf());
        if previous.is_none() {
            self.agent_edits.owed = DocumentPatch::NONE;
        }
        TargetTurn {
            path: path.to_path_buf(),
            previous,
        }
    }

    /// Put the edit target back as it was before `turn`, and settle what the
    /// run owes its sheet unless an edit list around it owes that.
    #[must_use = "project the events"]
    pub(crate) fn finish_edit_target(&mut self, turn: TargetTurn) -> Vec<CoreEvent> {
        let owed = match turn.previous {
            None => std::mem::take(&mut self.agent_edits.owed),
            Some(_) => DocumentPatch::NONE,
        };
        // Before the settle, which owes a patch on the target to its list.
        self.agent_edits.target = turn.previous;
        self.settle_sheet_at(&turn.path, owed, ChangeCause::Edit)
    }

    /// `sheet`, when an edit may start on it, or why not (no schematic open, or
    /// a read-only sheet). The caller names the sheet, and `None` is refused:
    /// the core picks none. The lease is not asked here: the caller asks it
    /// for the returned path, before it runs the edit.
    pub(crate) fn admit_edit(&mut self, sheet: Option<PathBuf>) -> Result<PathBuf, EditRefusal> {
        let open = sheet.filter(|path| self.engines.contains_key(path));
        let Some(path) = open else {
            return Err(EditRefusal {
                reason: "no schematic is open".to_string(),
                notice: None,
            });
        };
        self.admit_sheet(&path).map(|()| path)
    }

    /// Whether an edit may start on the sheet at `path`, or why not: it is
    /// read-only. Like [`Self::admit_edit`] it does not ask the lease; a
    /// sheet that is not loaded passes, and the caller says so.
    pub(crate) fn admit_sheet(&mut self, path: &Path) -> Result<(), EditRefusal> {
        self.refuse_read_only_at(path).map_or(Ok(()), Err)
    }
}
