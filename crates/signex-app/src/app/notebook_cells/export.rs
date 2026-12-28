//! Who may run cells when a notebook PDF is exported (DECISIONS 2026-11-27,
//! Q66, Q67): the person (the dialog or a command in the window) runs them
//! by the answers they gave; the CLI export runs them only when the run
//! holds the `run-cells` capability and the person's kept answer allows
//! these cells in this project folder; an agent runs them only when
//! Preferences ▸ Notebook allows agents to. Otherwise the cached results
//! print and a run off the window says why. Each export runs them in the
//! same sandboxed worker processes as Run all.

use std::path::Path;

use signex_cell_runtime::{CellLimits, ProcessRunner, RuntimeProblem, StopFlag};
use signex_i18n::{Translatable, ids};
use signex_notebook::cell::{
    CellRunner, NoRuntime, PythonCell, RunInputs, Trust, TrustAnswers, TrustSession,
};

use super::jobs::{check_runtime, runtime_data_dir};
use super::record::RecordUse;
use super::state::{CellPrefs, RuntimeState};

/// Who started the export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellsRight {
    /// The person, in the window: the answers they gave decide.
    Person,
    /// `signex-cli notebook export-pdf`: cells run only when the run holds
    /// `run-cells` ([`crate::app::Signex::allow_headless_cells`]) and the
    /// person's kept answers allow them.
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
    /// A headless run holds `run-cells`.
    pub headless_may_run: bool,
}

impl ExportCellsPlan {
    /// The plan for an export `right` starts, with the person's
    /// preferences; `headless` is the person's kept answers when a
    /// headless run holds `run-cells`, `None` when it does not.
    pub(crate) fn new(
        right: CellsRight,
        prefs: &CellPrefs,
        headless: Option<&TrustAnswers>,
    ) -> Self {
        let right = match right {
            CellsRight::AllowedAgent | CellsRight::Agent if prefs.agents_may_run => {
                CellsRight::AllowedAgent
            }
            CellsRight::AllowedAgent | CellsRight::Agent => CellsRight::Agent,
            other => other,
        };
        let answers = match (right, headless) {
            (CellsRight::Headless, Some(kept)) => kept.clone(),
            (CellsRight::Headless, None) => TrustAnswers::default(),
            _ => prefs.trust.clone(),
        };
        ExportCellsPlan {
            right,
            answers,
            limits: prefs.limits(),
            headless_may_run: right == CellsRight::Headless && headless.is_some(),
        }
    }

    /// Whether a run with `inputs` (its cells, helpers and results) of
    /// `notebook` in `project_dir` may run. Nothing asks off the window,
    /// so an answer not kept is no.
    pub(super) fn trust(&self, notebook: &Path, project_dir: &Path, inputs: &RunInputs) -> Trust {
        let (notebook, project) = (notebook.to_string_lossy(), project_dir.to_string_lossy());
        match self.right {
            CellsRight::Agent => Trust::Unasked,
            CellsRight::Headless if !self.headless_may_run => Trust::Unasked,
            CellsRight::Headless | CellsRight::Person | CellsRight::AllowedAgent => {
                self.answers
                    .to_run(&notebook, &project, inputs, TrustSession::default())
                    .0
            }
        }
    }

    /// What this export may do with this computer's record of the results.
    /// A headless run saves none (Hakan, 2026-12-28): what its cells give
    /// goes into the PDF only.
    pub(crate) fn record_use(&self) -> RecordUse {
        match self.right {
            CellsRight::Person | CellsRight::AllowedAgent => RecordUse::Save,
            CellsRight::Headless | CellsRight::Agent => RecordUse::Read,
        }
    }

    /// Why a run off the window prints the cached results, as a catalog
    /// line; `None` when the cells run or the person is in the window (the
    /// page says why there).
    pub(super) fn not_run(&self, trust: Trust, runtime: &RuntimeState) -> Option<Translatable> {
        if self.right == CellsRight::Person {
            return None;
        }
        let id = match runtime {
            RuntimeState::Missing(RuntimeProblem::NoConfinement) => {
                ids::NOTEBOOK_CELLS_EXPORT_NO_CONFINEMENT
            }
            _ if self.right == CellsRight::Headless && !self.headless_may_run => {
                ids::NOTEBOOK_CELLS_EXPORT_NO_CAPABILITY
            }
            _ if trust != Trust::Trusted => ids::NOTEBOOK_CELLS_EXPORT_NOT_ALLOWED,
            RuntimeState::Ready(_) => return None,
            RuntimeState::Unknown | RuntimeState::Checking | RuntimeState::Missing(_) => {
                ids::NOTEBOOK_CELLS_NOT_INSTALLED
            }
        };
        Some(Translatable::new(id))
    }
}

/// The runner an export uses and what it runs with.
pub(crate) struct ExportRunner {
    pub runner: Box<dyn CellRunner>,
    pub trust: Trust,
    /// Whether it runs the cells, so that there may be new results.
    pub runs_cells: bool,
    /// Why the cells print their cached results, for a run off the window.
    pub not_run: Option<Translatable>,
    /// The helper files' hash the run started with, kept with the results.
    pub helpers: String,
}

/// Blocking: the runner an export of `notebook` with `cells` uses, the
/// trust it runs with, and why it does not run them when it does not.
/// `on_disk` is the project's cells as the export read them, once
/// (review of the 2026-11-28 rulings, m1): helper files that could not be
/// checked run no cell (fail closed).
pub(crate) fn export_runner(
    plan: &ExportCellsPlan,
    project_dir: &Path,
    notebook: &Path,
    cells: &[PythonCell],
    on_disk: &super::results::CellsOnDisk,
) -> ExportRunner {
    // A run that may not start still names the runtime, so its cells read
    // "waiting for permission", not "no Python runtime"; `run_cells` runs
    // nothing without trust.
    let trust = if let Some(problem) = &on_disk.problem {
        crate::diagnostics::log_warning(format!("[notebook] {problem}"));
        Trust::Unasked
    } else {
        plan.trust(notebook, project_dir, &on_disk.inputs)
    };
    let helpers = on_disk.inputs.helpers.clone();
    let runtime = check_runtime(runtime_data_dir().as_deref());
    let not_run = if cells.is_empty() {
        None
    } else {
        plan.not_run(trust, &runtime)
    };
    match runtime {
        RuntimeState::Ready(runtime) => {
            // The notebook being exported is never moved by the sweep.
            let runner = ProcessRunner::new((*runtime).clone(), plan.limits, StopFlag::new())
                .protecting([notebook.to_path_buf()])
                .approving_helpers(helpers.clone());
            ExportRunner {
                runner: Box::new(runner),
                trust,
                runs_cells: trust == Trust::Trusted,
                not_run,
                helpers,
            }
        }
        RuntimeState::Unknown | RuntimeState::Checking | RuntimeState::Missing(_) => ExportRunner {
            runner: Box::new(NoRuntime),
            trust,
            runs_cells: false,
            not_run,
            helpers,
        },
    }
}
