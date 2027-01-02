//! Compare Board with Schematic (#2462): every difference between the
//! project's schematic and its board, both ways, in one modal report. Each
//! row has its own direction (Update PCB, Update schematic or Skip);
//! Apply runs the PCB side as one labelled board step through Update PCB's
//! Execute path, then the schematic side (Back Annotate's edits and the
//! takes of #2691: parts added or removed, pins moved) as one undo group.
//!
//! The report is `signex_engine::pcb::eco::compare` over the two change
//! lists Update PCB (`app/update_pcb/design.rs`) and Back Annotate
//! (`app/back_annotate/read.rs`) read, with the takes (`takes.rs`); one
//! worker task runs the reads (`read.rs`). Entry points: Project ▸ Compare Board with Schematic…, the
//! board right-click menu, the palette. Behaviour and decisions:
//! `docs/UPDATE_PCB.md`, "Compare Board with Schematic".
//!
//! From the command line (`command.rs`, `job.rs`): the query
//! `check_board_against_schematic` and its apply form
//! `apply_board_schematic_differences` run the same reads, report and Apply
//! without the dialog; `board_status` reads the same report for its
//! board-against-schematic counter. `request.rs` holds what both share.

mod apply;
mod command;
mod job;
mod read;
mod request;
mod settled;
mod state;
mod takes;
mod update;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod job_tests;

use std::path::PathBuf;
use std::sync::Arc;

use signex_engine::pcb::eco::{CompareJump, CompareKind, CompareReport, CompareRowId, Direction};

pub(crate) use command::apply_board_schematic_differences;
pub use job::CompareJobMsg;
pub(crate) use job::JobMode;
pub use read::CompareRead;
pub use state::CompareBoardState;

impl From<CompareBoardMsg> for crate::app::Message {
    fn from(msg: CompareBoardMsg) -> Self {
        Self::Pcb(crate::app::PcbMsg::CompareBoard(msg))
    }
}

/// Which editor a jump link shows the object in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JumpSide {
    Schematic,
    Board,
}

/// What happened in the Compare Board with Schematic dialog, namespaced
/// under `PcbMsg::CompareBoard` and routed to
/// `dispatch_compare_board_message`.
#[derive(Debug, Clone, PartialEq)]
pub enum CompareBoardMsg {
    /// `compare_board_with_schematic` ran for the document in view.
    Requested,
    /// Both reads of job `job` landed.
    Read {
        job: u64,
        result: Result<Arc<CompareRead>, String>,
    },
    /// The net rows of job `job` were recomputed for the footprint
    /// directions chosen.
    NetsRefreshed {
        job: u64,
        report: Arc<CompareReport>,
    },
    /// A kind chip was clicked; `None`: All.
    KindFilterPicked(Option<CompareKind>),
    RowDirectionPicked {
        row: CompareRowId,
        direction: Direction,
    },
    /// "Remove from schematic" was ticked (`on`) or unticked on a row whose
    /// Update schematic removes a part: removal is opt-in per row (#3509).
    RemovalOptInToggled {
        row: CompareRowId,
        on: bool,
    },
    /// Update schematic on a footprint mismatch: close the dialog and open
    /// Assign Footprints with the row's part ticked (#2653).
    AssignFootprintsRequested(CompareRowId),
    /// "Set shown rows": every shown row that allows it takes `direction`.
    ShownRowsDirectionPicked(Direction),
    CompareAgainRequested,
    ExportRequested,
    /// The Export report… save dialog closed (`None`: cancelled).
    ExportPathPicked(Option<crate::io_ports::SavePick>),
    Exported(Result<PathBuf, String>),
    ApplyRequested,
    /// The confirmation listing the board deletions was answered.
    ApplyConfirmed,
    ApplyCancelled,
    /// The closed sheets of job `job` were stated again before Apply
    /// writes: the files that changed on disk since the read, or why the
    /// check failed.
    DiskChecked {
        job: u64,
        result: Result<Vec<PathBuf>, String>,
    },
    /// A jump link: show the row's object in one editor; the dialog stays.
    JumpRequested {
        side: JumpSide,
        target: CompareJump,
    },
    CloseRequested,
    /// A step of a command-line run (`check_board_against_schematic`,
    /// `apply_board_schematic_differences`, `board_status`) landed; the
    /// dialog is not involved.
    Job(CompareJobMsg),
}
