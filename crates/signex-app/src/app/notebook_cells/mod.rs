//! Python cells in the Design Notebook tab (#2977, mockup row 200): Run
//! cell (Shift+Enter), Run all (Ctrl+Shift+Enter) and Esc to stop, the
//! status-bar line, the questions asked before cells run (a notebook from
//! outside the project, and every project folder's first run), Install
//! Python runtime…, Preferences ▸ Notebook, and the cells an export runs.
//!
//! The rules are `signex_notebook::cell`'s and the runtime is
//! `signex_cell_runtime`'s; this slice holds the tab's run state, starts
//! the runs off the UI thread, and draws. The security boundary is not
//! here: `docs/NOTEBOOK_CELLS.md`, "Security boundary".

mod command;
mod export;
mod install;
mod jobs;
pub(crate) mod keys;
mod lines;
mod page;
mod prefs;
mod prefs_page;
mod record;
mod results;
mod run;
mod state;
mod update;
pub(crate) mod views;

#[cfg(test)]
mod tests;
#[cfg(all(test, unix))]
mod tests_confine;
#[cfg(test)]
mod tests_record;

use std::sync::Arc;

pub(crate) use command::run_notebook_cells;
pub(crate) use export::{CellsRight, ExportCellsPlan, export_runner};
pub(crate) use jobs::NewResults;
pub use jobs::RanCells;
pub use page::CellsOutcome;
pub(crate) use page::{CellsInput, page_cells};
pub(crate) use prefs::from_prefs as prefs_from_json;
pub use prefs_page::NotebookPrefsMsg;
pub(crate) use record::{RecordRead, RecordUse, ResultRecord, result_record};
pub(crate) use results::read_cells_on_disk;
pub use state::{CellPrefs, CellPrefsDraft, CellsShared, CellsTab, Running, RuntimeState};

use crate::app::state::ProjectId;

/// An answer to a question asked before cells run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustAnswer {
    /// The notebook's question: run this time only.
    AllowOnce,
    /// The notebook's question: kept with the preferences.
    AlwaysForNotebook,
    /// The project folder's question: kept with the preferences.
    AllowProject,
    /// Either question: not this session.
    DontRun,
}

/// What happened to a notebook's cells. Namespaced under
/// `NotebookMsg::Cells`.
#[derive(Debug, Clone)]
pub enum NotebookCellsMsg {
    /// Run cell: the toolbar, Shift+Enter or the command.
    RunCellPressed { project_id: ProjectId },
    /// Run all: the toolbar, Ctrl+Shift+Enter or the command.
    RunAllPressed { project_id: ProjectId },
    /// Stop, or Esc while cells run.
    StopPressed { project_id: ProjectId },
    /// A run finished.
    Ran {
        project_id: ProjectId,
        generation: u64,
        ran: Arc<RanCells>,
    },
    /// A run's worker ended without a result (it panicked): why.
    RunFailed {
        project_id: ProjectId,
        generation: u64,
        why: String,
    },
    /// A question asked before a run was answered.
    TrustAnswered {
        project_id: ProjectId,
        answer: TrustAnswer,
    },
    /// The runtime folder was looked at.
    RuntimeChecked { state: Arc<RuntimeState> },
    /// Install Python runtime…
    InstallPressed,
    /// The install finished.
    InstallFinished {
        result: Arc<Result<RuntimeState, String>>,
    },
}

impl NotebookCellsMsg {
    /// The project the message is for; `None` for the app-wide runtime.
    pub fn project_id(&self) -> Option<ProjectId> {
        use NotebookCellsMsg as M;
        match self {
            M::RunCellPressed { project_id }
            | M::RunAllPressed { project_id }
            | M::StopPressed { project_id }
            | M::Ran { project_id, .. }
            | M::RunFailed { project_id, .. }
            | M::TrustAnswered { project_id, .. } => Some(*project_id),
            M::RuntimeChecked { .. } | M::InstallPressed | M::InstallFinished { .. } => None,
        }
    }
}

impl From<NotebookCellsMsg> for crate::app::Message {
    fn from(msg: NotebookCellsMsg) -> Self {
        crate::app::notebook_tab::NotebookMsg::Cells(msg).into()
    }
}
