//! What the preview prints for each cell: its state from the project's
//! cached results (compiling never runs a cell), with the last run's
//! "ran" and stop states, and the waiting or refused state while a
//! question is open or was answered Don't run, and the dashed preview of a
//! changed value on an out-of-date plot. Runs on the compile's worker,
//! which reads the cache file.

use std::path::PathBuf;
use std::sync::Arc;

use signex_notebook::NotebookSources;
use signex_notebook::cell::{
    CellCache, CellState, CellStatus, CellSummary, DesignValues, PageCells, PythonCell, RunInputs,
    RunReport, RuntimeStatus, cell_states, notebook_cells,
};

use super::record::RecordRead;
use super::results::read_cells_on_disk;

/// What the compile needs of the tab's cells, captured in `update`.
#[derive(Debug, Clone)]
pub(crate) struct CellsInput {
    pub project_dir: PathBuf,
    pub runtime: RuntimeStatus,
    pub last_run: Option<Arc<RunReport>>,
    /// A question is open before a run.
    pub waiting: bool,
    /// The person said Don't run.
    pub refused: bool,
}

/// What one compile read of the cells, for the status bar and the
/// toolbar.
#[derive(Debug, Clone, Default)]
pub struct CellsOutcome {
    pub summary: CellSummary,
    /// The first and last file line of each cell of the main file: the
    /// toolbar offers Run cell while the cursor is on one.
    pub spans: Vec<(u32, u32)>,
    /// The inputs a run's answer covers, as this compile read them; the
    /// run checks them again before it starts.
    pub inputs: Option<RunInputs>,
    /// Why no cell may run, as this compile found it (the helper files
    /// could not be checked): Run says so before it asks anything.
    pub problem: Option<signex_notebook::cell::WorkerProblem>,
}

impl CellsOutcome {
    pub fn spans_line(&self, line: u32) -> bool {
        self.spans
            .iter()
            .any(|&(first, last)| first <= line && line <= last)
    }
}

/// Blocking: the page content of every cell, and what the status bar and
/// the toolbar read, with this computer's record of the results as `kept`
/// holds it.
pub(crate) fn page_cells(
    input: &CellsInput,
    sources: &NotebookSources,
    values: &dyn DesignValues,
    kept: &RecordRead,
) -> (PageCells, CellsOutcome) {
    let (cells, _) = notebook_cells(sources);
    let on_disk = read_cells_on_disk(&input.project_dir, &cells, kept);
    let cache = on_disk.cache;
    let statuses = shown_states(&cells, &cache, values, input);
    let outcome = CellsOutcome {
        summary: CellSummary::of(&statuses),
        spans: cells
            .iter()
            .filter(|cell| cell.file == signex_notebook::DEFAULT_NOTEBOOK_FILE)
            .map(|cell| (cell.line, super::run::last_line(cell)))
            .collect(),
        inputs: Some(on_disk.inputs),
        problem: on_disk.problem,
    };
    // The tab's preview draws a changed value over an out-of-date plot
    // (#3214); the PDF export builds its page without it.
    let page =
        PageCells::build(&cells, &statuses, &cache, false).with_change_previews(&cache, values);
    (page, outcome)
}

/// Each cell's state as the page shows it.
pub(super) fn shown_states(
    cells: &[PythonCell],
    cache: &CellCache,
    values: &dyn DesignValues,
    input: &CellsInput,
) -> Vec<CellStatus> {
    let mut statuses = cell_states(cells, cache, values, &input.runtime);
    for status in &mut statuses {
        let ran = input
            .last_run
            .as_ref()
            .and_then(|report| report.cells.iter().find(|cell| cell.label == status.label))
            .map(|cell| &cell.state);
        let not_current = matches!(
            status.state,
            CellState::NeverRun | CellState::OutOfDate { .. }
        );
        match ran {
            // Just ran, and nothing changed since: "ran in 212 ms".
            Some(ran @ CellState::Ran { .. })
                if matches!(status.state, CellState::Cached { .. }) =>
            {
                status.state = ran.clone();
            }
            // Stopped or past its time: the last result stays cached, the
            // page says why it did not finish.
            Some(stopped @ CellState::Failed { kind, .. })
                if kind == "TimeoutError" || kind == "KeyboardInterrupt" =>
            {
                status.state = stopped.clone();
            }
            _ if not_current && input.refused => status.state = CellState::TrustRefused,
            _ if not_current && input.waiting => status.state = CellState::AwaitingTrust,
            _ => {}
        }
    }
    statuses
}
