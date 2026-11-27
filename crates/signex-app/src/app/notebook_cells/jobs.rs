//! The off-thread work of a run: open the runtime, read the project's cell
//! results, run the cells in their worker processes, write the results
//! back atomically. Also where the runtime folder and the results file
//! are, for the compile and the export.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_cell_runtime::{
    CellLimits, ProcessRunner, RuntimeProblem, StopFlag, cells_run_here, is_link,
    linked_cell_folder, make_real_folder, open_runtime,
};
use signex_notebook::attachment::DesignValues;
use signex_notebook::cell::{
    CELL_CACHE_PATH, CellCache, CellError, CellRunner, CellState, NoRuntime, PythonCell,
    RunContext, RunReport, SandboxPolicy, Trigger, Trust, WorkerProblem, run_cells,
};

use super::state::RuntimeState;
use crate::app::notebook_measurements::DesignInputs;

/// The folder the Python runtime is installed in, inside the person's own
/// data folder (Q61). A test build uses its throwaway config folder.
pub(crate) fn runtime_data_dir() -> Option<PathBuf> {
    if crate::config_root::is_test_redirect_active() {
        return crate::config_root::config_root();
    }
    dirs::data_local_dir().map(|dir| dir.join("signex"))
}

/// Blocking: the runtime as it is on disk now. Where the OS cannot confine
/// a worker no runtime is ready, whatever is installed
/// (`signex_cell_runtime::cells_run_here`, #3215).
pub(super) fn check_runtime(data_dir: Option<&Path>) -> RuntimeState {
    if !cells_run_here() {
        return RuntimeState::Missing(RuntimeProblem::NoConfinement);
    }
    match data_dir {
        None => RuntimeState::Missing(RuntimeProblem::NotInstalled),
        Some(dir) => match open_runtime(dir) {
            Ok(runtime) => RuntimeState::Ready(Arc::new(runtime)),
            Err(problem) => RuntimeState::Missing(problem),
        },
    }
}

/// Blocking: the project's cell results; none when the file is missing,
/// is a link, or this build cannot read it (it is a cache).
pub(crate) fn read_cache(project_dir: &Path) -> CellCache {
    let path = project_dir.join(CELL_CACHE_PATH);
    if linked_cell_folder(project_dir).is_some() || is_link(&path) {
        return CellCache::default();
    }
    std::fs::read(path)
        .map(|bytes| CellCache::read(&bytes).0)
        .unwrap_or_default()
}

/// Blocking: write the project's cell results, atomically, never through
/// a link a received project planted (`.signex/` or the file itself).
pub(crate) fn write_cache(project_dir: &Path, cache: &CellCache) -> Result<(), String> {
    let path = project_dir.join(CELL_CACHE_PATH);
    let folder = Path::new(CELL_CACHE_PATH)
        .parent()
        .map(|folder| folder.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    make_real_folder(project_dir, &folder).map_err(|error| error.to_string())?;
    if is_link(&path) {
        return Err(format!(
            "{} is a link; the results are not written through it",
            path.display()
        ));
    }
    signex_types::atomic_io::atomic_write(&path, &cache.to_bytes())
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// What a run of the tab works with, gathered in `update`.
pub(super) struct RunJob {
    pub project_dir: PathBuf,
    pub cells: Vec<PythonCell>,
    pub trigger: Trigger,
    pub design: Option<DesignInputs>,
    pub limits: CellLimits,
    pub stop: StopFlag,
    pub data_dir: Option<PathBuf>,
    /// The notebook's files the app has open: the sweep never moves them.
    pub protected: Vec<PathBuf>,
}

/// What a run gave.
#[derive(Debug)]
pub struct RanCells {
    pub report: RunReport,
    /// The runtime as the run found it.
    pub runtime: RuntimeState,
    /// Whether the results were written to the project's cache file.
    pub saved: Result<(), String>,
    /// Why a cell's worker failed, the first of the run's.
    pub worker_problem: Option<WorkerProblem>,
}

impl RunJob {
    /// Blocking: run the cells, as the person asked (the tab asked any
    /// question first, so the run is trusted).
    pub(super) fn run(self) -> RanCells {
        let runtime = check_runtime(self.data_dir.as_deref());
        let values = self
            .design
            .as_ref()
            .map(DesignInputs::values)
            .unwrap_or_else(DesignValues::new);
        let mut cache = read_cache(&self.project_dir);
        let policy = SandboxPolicy::new(&self.project_dir.to_string_lossy());
        let now = chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string();
        let process;
        let runner: &dyn CellRunner = match &runtime {
            RuntimeState::Ready(installed) => {
                process = ProcessRunner::new((**installed).clone(), self.limits, self.stop)
                    .protecting(self.protected);
                &process
            }
            RuntimeState::Unknown | RuntimeState::Checking | RuntimeState::Missing(_) => &NoRuntime,
        };
        let context = RunContext {
            cells: &self.cells,
            design: &values,
            runner,
            policy: &policy,
            trust: Trust::Trusted,
            now: &now,
        };
        let report = run_cells(&context, &mut cache, self.trigger);
        let saved = match runtime {
            RuntimeState::Ready(_) => write_cache(&self.project_dir, &cache),
            RuntimeState::Unknown | RuntimeState::Checking | RuntimeState::Missing(_) => Ok(()),
        };
        let worker_problem = first_worker_problem(&report, &cache);
        RanCells {
            report,
            runtime,
            saved,
            worker_problem,
        }
    }
}

/// The first worker problem a cell of `report` ended with, for the tab's
/// line; the page names each cell's own.
pub(super) fn first_worker_problem(report: &RunReport, cache: &CellCache) -> Option<WorkerProblem> {
    report
        .cells
        .iter()
        .filter(|status| {
            matches!(&status.state, CellState::Failed { kind, .. } if kind == "WorkerError")
        })
        .find_map(|status| match cache.get(&status.label)?.output.error.as_ref()? {
            CellError::Worker { problem } => Some(problem.clone()),
            _ => None,
        })
}
