//! The one read of a board's last DRC run (#3032). The layout plan,
//! `board_status`, the DRC panel and the status bar's DRC popover all ask
//! [`DocumentState::drc_run_for`], so they agree on what the run is and
//! whether the board, its project's net classes or its rules changed since.

use std::path::Path;

use super::DocumentState;
use crate::app::state::DrcDone;

/// The last finished DRC run of one board, with its state against the
/// board as it is now.
pub(crate) struct DrcRun<'a> {
    pub(crate) done: &'a DrcDone,
    /// The board's revision, its project's net classes or the rules a check
    /// applies changed since (#4259).
    pub(crate) stale: bool,
    /// The board's edits since the run (see [`DrcDone::edits_since`]).
    pub(crate) edits_since: u64,
}

impl DocumentState {
    /// The last finished run for the board at `path`; `None` before any
    /// run, or when the last run was of another board.
    pub(crate) fn drc_run_for(&self, path: &Path) -> Option<DrcRun<'_>> {
        let done = self.pcb_drc.done_for(path)?;
        let revision = self.pcb_revisions.get(path).copied().unwrap_or(0);
        Some(DrcRun {
            done,
            stale: self.is_drc_stale(done),
            edits_since: done.edits_since(revision),
        })
    }
}
