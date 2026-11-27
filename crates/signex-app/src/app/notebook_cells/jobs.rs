//! The off-thread work of a run: open the runtime, read the project's cell
//! results, run the cells in their worker processes, write the results
//! back atomically. Also where the runtime folder and the results file
//! are, for the compile and the export.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_cell_runtime::{CellLimits, ProcessRunner, RuntimeProblem, StopFlag, open_runtime};
use signex_notebook::attachment::DesignValues;
use signex_notebook::cell::{
    CELL_CACHE_PATH, CellCache, CellRunner, NoRuntime, PythonCell, RunContext, RunReport,
    SandboxPolicy, Trigger, Trust, run_cells,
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

/// Blocking: the runtime as it is on disk now.
pub(super) fn check_runtime(data_dir: Option<&Path>) -> RuntimeState {
    match data_dir {
        None => RuntimeState::Missing(RuntimeProblem::NotInstalled),
        Some(dir) => match open_runtime(dir) {
            Ok(runtime) => RuntimeState::Ready(Arc::new(runtime)),
            Err(problem) => RuntimeState::Missing(problem),
        },
    }
}

/// Blocking: the project's cell results; none when the file is missing or
/// this build cannot read it (it is a cache).
pub(crate) fn read_cache(project_dir: &Path) -> CellCache {
    std::fs::read(project_dir.join(CELL_CACHE_PATH))
        .map(|bytes| CellCache::read(&bytes).0)
        .unwrap_or_default()
}

/// Blocking: write the project's cell results, atomically.
pub(crate) fn write_cache(project_dir: &Path, cache: &CellCache) -> Result<(), String> {
    let path = project_dir.join(CELL_CACHE_PATH);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("{}: {error}", folder.display()))?;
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
}

/// What a run gave.
#[derive(Debug)]
pub struct RanCells {
    pub report: RunReport,
    /// The runtime as the run found it.
    pub runtime: RuntimeState,
    /// Whether the results were written to the project's cache file.
    pub saved: Result<(), String>,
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
                process = ProcessRunner::new((**installed).clone(), self.limits, self.stop);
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
        RanCells {
            report,
            runtime,
            saved,
        }
    }
}
