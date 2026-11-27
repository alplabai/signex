//! Who may run cells when a notebook PDF is exported (DECISIONS 2026-11-27,
//! Q66): the person (the dialog or a command in the window) and the CLI
//! export run them; an agent runs them only when Preferences ▸ Notebook
//! allows agents to. Each export runs them in the same sandboxed worker
//! processes as Run all.

use std::path::Path;

use signex_cell_runtime::{CellLimits, ProcessRunner, StopFlag};
use signex_notebook::cell::{CellRunner, NoRuntime, Trust, TrustAnswers, TrustSession, is_inside};

use super::jobs::{check_runtime, runtime_data_dir};
use super::state::{CellPrefs, RuntimeState};

/// Who started the export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellsRight {
    /// The person, in the window: the answers they gave decide.
    Person,
    /// `signex-cli notebook export-pdf`: the person at the command line.
    /// The project's own notebook runs; one from outside it does not.
    Headless,
    /// An agent allowed to run cells: the person's answers decide.
    AllowedAgent,
    /// An agent that may not run cells: the cached results print.
    Agent,
}

/// What an export's cells run under, captured in `update`.
#[derive(Debug, Clone)]
pub(crate) struct ExportCellsPlan {
    pub right: CellsRight,
    pub answers: TrustAnswers,
    pub limits: CellLimits,
}

impl ExportCellsPlan {
    /// The plan for an export `right` starts, with the person's
    /// preferences.
    pub(crate) fn new(right: CellsRight, prefs: &CellPrefs) -> Self {
        let right = match right {
            CellsRight::AllowedAgent | CellsRight::Agent if prefs.agents_may_run => {
                CellsRight::AllowedAgent
            }
            CellsRight::AllowedAgent | CellsRight::Agent => CellsRight::Agent,
            other => other,
        };
        ExportCellsPlan {
            right,
            answers: prefs.trust.clone(),
            limits: prefs.limits(),
        }
    }

    /// Whether the cells of `notebook` in `project_dir` may run.
    pub(super) fn trust(&self, notebook: &Path, project_dir: &Path) -> Trust {
        let (notebook, project) = (notebook.to_string_lossy(), project_dir.to_string_lossy());
        match self.right {
            CellsRight::Agent => Trust::Unasked,
            CellsRight::Headless if is_inside(&notebook, &project) => Trust::Trusted,
            CellsRight::Headless => Trust::Unasked,
            CellsRight::Person | CellsRight::AllowedAgent => {
                self.answers
                    .to_run(&notebook, &project, TrustSession::default())
                    .0
            }
        }
    }
}

/// Blocking: the runner an export uses, the trust it runs with, and
/// whether its results are written back to the project's cache file.
pub(crate) fn export_runner(
    plan: &ExportCellsPlan,
    project_dir: &Path,
    notebook: &Path,
) -> (Box<dyn CellRunner>, Trust, bool) {
    // A run that may not start still names the runtime, so its cells read
    // "waiting for permission", not "no Python runtime"; `run_cells` runs
    // nothing without trust.
    let trust = plan.trust(notebook, project_dir);
    match check_runtime(runtime_data_dir().as_deref()) {
        RuntimeState::Ready(runtime) => {
            let runner = ProcessRunner::new((*runtime).clone(), plan.limits, StopFlag::new());
            (Box::new(runner), trust, trust == Trust::Trusted)
        }
        RuntimeState::Unknown | RuntimeState::Checking | RuntimeState::Missing(_) => {
            (Box::new(NoRuntime), trust, false)
        }
    }
}
