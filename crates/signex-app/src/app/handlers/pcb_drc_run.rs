//! The one read of a board's last Run DRC result (#3032). The layout plan,
//! `board_status`, the DRC panel and the status bar's DRC popover all ask
//! [`Signex::drc_run_for`], so they agree on what the run is and whether
//! the board or its project's net classes changed since.

use std::path::Path;

use crate::app::Signex;
use crate::app::state::DrcDone;

/// The last finished DRC run of one board, with its state against the
/// board as it is now.
pub(crate) struct DrcRun<'a> {
    pub done: &'a DrcDone,
    /// The board's revision or its project's net classes changed since.
    pub stale: bool,
    /// The board's edits since the run (see [`DrcDone::edits_since`]).
    pub edits_since: u64,
}

impl Signex {
    /// The last finished run for the board at `path`; `None` before any
    /// run, or when the last run was of another board.
    pub(crate) fn drc_run_for(&self, path: &Path) -> Option<DrcRun<'_>> {
        drc_run_for(self, path)
    }
}

fn drc_run_for<'app>(app: &'app Signex, path: &Path) -> Option<DrcRun<'app>> {
    let done = app.document_state.pcb_drc.done_for(path)?;
    let revision = app.board_revision(path);
    Some(DrcRun {
        done,
        stale: done.is_stale(revision, app.board_net_classes(path)),
        edits_since: done.edits_since(revision),
    })
}
