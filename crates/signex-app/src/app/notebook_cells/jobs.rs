//! The off-thread work of a run: open the runtime, read the project's cell
//! results, run the cells in their worker processes, write the results
//! back atomically. Also where the runtime folder and the results file
//! are, for the compile and the export.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_cell_runtime::{
    CellLimits, ProcessRunner, RuntimeProblem, StopFlag, cells_run_here, open_runtime,
};
use signex_notebook::cell::{
    CellCache, CellError, CellRunner, CellState, CellSummary, NoRuntime, PythonCell, RunContext,
    RunInputs, RunReport, SandboxPolicy, Trigger, Trust, WorkerProblem, run_cells,
};

use super::record::{RecordRead, ResultRecord};
use super::results::{read_cells_on_disk, write_cache};
use super::state::RuntimeState;
use crate::app::notebook_measurements::DesignInputs;

/// The folder the Python runtime is installed in, inside the person's own
/// data folder (Q61). A test build uses its throwaway config folder.
pub(crate) fn runtime_data_dir() -> Option<PathBuf> {
    crate::config_root::data_root()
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
    /// The inputs the questions were answered for; the run starts only if
    /// the project on disk still has them (`None`: not read yet).
    pub checked: Option<RunInputs>,
    /// The project folder of a run while an agent is served (#3080): only
    /// cells of a file whose place resolves inside it run.
    pub confine: Option<PathBuf>,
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
    /// The cells, helpers or results changed since the questions were
    /// answered: nothing ran, and the run is checked again with these.
    pub changed: Option<RunInputs>,
}

/// The results a run ended with, not in the project yet.
#[derive(Debug)]
pub(crate) struct NewResults {
    pub project_dir: PathBuf,
    pub cache: CellCache,
    /// The helper files' hash the run started with.
    pub helpers: String,
}

impl NewResults {
    /// Blocking: write them to the project's results file, then keep
    /// `record` of them.
    pub(crate) fn save(&self, record: &ResultRecord) -> Result<(), String> {
        write_cache(&self.project_dir, &self.cache, &self.helpers, record)
    }
}

/// Read this computer's record, `run` the cells, and save what they gave:
/// the results file, then the record. One job on a worker, so a run that
/// started is saved even when this future is dropped.
pub(super) async fn run_and_save(
    run: impl FnOnce(&RecordRead) -> (RanCells, Option<NewResults>) + Send + 'static,
    record: ResultRecord,
) -> Result<RanCells, String> {
    let job = move || {
        let kept = record.read();
        kept.warn_unread();
        let (ran, results) = run(&kept);
        let saved = results.map_or(Ok(()), |results| results.save(&record));
        RanCells { saved, ..ran }
    };
    // ast-grep-ignore: no-raw-blocking-spawn (RunJob::run reads the clock itself; census edit rule)
    let ended = tokio::task::spawn_blocking(job).await;
    ended.map_err(|error| error.to_string())
}

impl RunJob {
    /// Blocking: run the cells, as the person asked (the tab asked any
    /// question first, so the run is trusted), against the record `kept`.
    /// With the results to save, when a runtime was there to make some.
    pub(super) fn run(self, kept: &RecordRead) -> (RanCells, Option<NewResults>) {
        let runtime = check_runtime(self.data_dir.as_deref());
        let values = self
            .design
            .as_ref()
            .map(DesignInputs::values)
            .unwrap_or_default();
        let on_disk = read_cells_on_disk(&self.project_dir, &self.cells, kept);
        // The helpers could not be checked (bytecode, a link out, too many,
        // unreadable): nothing runs, and the tab says why (fail closed).
        let refused = on_disk.problem.clone();
        let changed = (self.checked.as_ref() != Some(&on_disk.inputs) && refused.is_none())
            .then(|| on_disk.inputs.clone());
        if refused.is_some() || changed.is_some() {
            let ran = RanCells {
                report: RunReport {
                    trigger: self.trigger,
                    runtime: runtime.status(),
                    needs_trust: changed.is_some(),
                    unknown_cell: None,
                    cells: Vec::new(),
                    summary: CellSummary::of(&[]),
                },
                runtime,
                saved: Ok(()),
                worker_problem: refused,
                changed,
            };
            return (ran, None);
        }
        let cells = self.cells_inside();
        // Only results the app wrote, with these helpers (Caner, 2026-11-28).
        let mut cache = on_disk.cache;
        let policy = SandboxPolicy::new(&self.project_dir.to_string_lossy());
        let now = chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string();
        let process;
        let runner: &dyn CellRunner = match &runtime {
            RuntimeState::Ready(installed) => {
                process = ProcessRunner::new((**installed).clone(), self.limits, self.stop)
                    .protecting(self.protected)
                    .approving_helpers(on_disk.inputs.helpers.clone());
                &process
            }
            RuntimeState::Unknown | RuntimeState::Checking | RuntimeState::Missing(_) => &NoRuntime,
        };
        let context = RunContext {
            cells: &cells,
            design: &values,
            runner,
            policy: &policy,
            trust: Trust::Trusted,
            now: &now,
        };
        let report = run_cells(&context, &mut cache, self.trigger);
        let worker_problem = first_worker_problem(&report, &cache);
        let results = matches!(runtime, RuntimeState::Ready(_)).then_some(NewResults {
            project_dir: self.project_dir,
            cache,
            helpers: on_disk.inputs.helpers,
        });
        let ran = RanCells {
            report,
            runtime,
            saved: Ok(()),
            worker_problem,
            changed: None,
        };
        (ran, results)
    }

    /// Blocking: the cells this run may run. With `confine`, a cell of a
    /// chapter the person's read took through a link out of the project
    /// (or that is gone now) is left out, as the confined compile leaves
    /// the chapter out (#3080).
    pub(super) fn cells_inside(&self) -> Vec<PythonCell> {
        let Some(dir) = &self.confine else {
            return self.cells.clone();
        };
        let folder = self.project_dir.join(signex_notebook::NOTEBOOK_DIR);
        let main = signex_notebook::DEFAULT_NOTEBOOK_FILE;
        self.cells
            .iter()
            .filter(|cell| {
                crate::app::notebook_project::held_inside(dir, &folder, main, &cell.file).is_ok()
            })
            .cloned()
            .collect()
    }
}

/// The first worker problem a cell of `report` ended with, for the tab's
/// line; the page names each cell's own.
pub(super) fn first_worker_problem(report: &RunReport, cache: &CellCache) -> Option<WorkerProblem> {
    report
        .cells
        .iter()
        .filter(|status| matches!(&status.state, CellState::Failed { .. }))
        .find_map(
            |status| match cache.get(&status.label)?.output.error.as_ref()? {
                CellError::Worker { problem } => Some(problem.clone()),
                _ => None,
            },
        )
}
