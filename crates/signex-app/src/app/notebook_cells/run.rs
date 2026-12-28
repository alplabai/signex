//! Starting, stopping and landing a run of the tab's cells. Before a run:
//! an unlabelled cell gets a label written by the editor (DECISIONS
//! 2026-11-27, Q71), as one edit the person can undo, and the questions
//! of Q67 are asked (a notebook from outside the project, then the
//! project folder's first run). Only then does the run start, off the UI
//! thread.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_cell_runtime::RuntimeProblem;
use signex_commands::admission::Subject;
use signex_i18n::{Translatable, ids};
use signex_notebook::NotebookLoad;
use signex_notebook::cell::{
    PythonCell, RunInputs, Trigger, Trust, cells_hash, label_unlabelled, notebook_cells,
};

use super::jobs::{RunJob, run_and_save, runtime_data_dir};
use super::record::{RecordUse, result_record};
use super::state::Running;
use super::{NotebookCellsMsg, RuntimeState};
use crate::app::notebook_measurements::DesignInputs;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use signex_notebook::DEFAULT_NOTEBOOK_FILE as MAIN_FILE;

/// What Run cell or Run all asks for, before the cells are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ask {
    /// The cell under the cursor.
    CursorCell,
    All,
}

/// The cell of `cells` whose call spans file line `line` of the main file.
pub(super) fn cell_at(cells: &[PythonCell], line: u32) -> Option<&PythonCell> {
    cells
        .iter()
        .find(|cell| cell.file == MAIN_FILE && cell.line <= line && line <= last_line(cell))
}

/// The file line of `cell`'s closing fence.
pub(super) fn last_line(cell: &PythonCell) -> u32 {
    let lines = u32::try_from(cell.source.lines().count()).unwrap_or(u32::MAX);
    cell.source_line.saturating_add(lines)
}

/// The message a run's worker lands as: its result, or, when the worker
/// ended without one (it panicked), why.
pub(super) fn cells_run_landed(
    id: ProjectId,
    generation: u64,
    ran: Result<super::RanCells, String>,
) -> Message {
    match ran {
        Ok(ran) => Message::from(NotebookCellsMsg::Ran {
            project_id: id,
            generation,
            ran: Arc::new(ran),
        }),
        Err(why) => Message::from(NotebookCellsMsg::RunFailed {
            project_id: id,
            generation,
            why,
        }),
    }
}

fn start_cells_run(
    app: &mut Signex,
    id: ProjectId,
    trigger: Trigger,
    asker: Subject,
) -> Task<Message> {
    let Some(project) = app.document_state.project_by_id(id) else {
        return Task::none();
    };
    // An agent's run reads the design's sheets, and runs the cells of held
    // chapters, only inside the project (#3080).
    let confine = app.read_confinement(project.dir());
    app.start_cells_run_inside(id, trigger, asker, confine)
}

impl Signex {
    /// Run cell or Run all on `id`'s notebook.
    pub(super) fn run_notebook_cells(&mut self, id: ProjectId, ask: Ask) -> Task<Message> {
        if self.cells_do_not_run_here(id) {
            return Task::none();
        }
        // The cell under the cursor is found before the label is written:
        // the edit may move the cursor.
        let trigger = self.cells_trigger(id, ask);
        let (labelled, written) = self.label_cells_before_run(id, ask);
        let trigger = match (trigger, ask, written.first()) {
            (Ok(trigger), ..) => trigger,
            (Err(_), Ask::CursorCell, Some(label)) => Trigger::Cell(label.clone()),
            (Err(notice), ..) => {
                self.cells_notice(id, notice);
                return labelled;
            }
        };
        let asker = self.command_subject();
        Task::batch([labelled, self.start_cells_run(id, trigger, asker)])
    }

    /// Run `trigger` for `asker` once the questions are answered: ask the
    /// next one, or start the run.
    pub(super) fn start_cells_run(
        &mut self,
        id: ProjectId,
        trigger: Trigger,
        asker: Subject,
    ) -> Task<Message> {
        start_cells_run(self, id, trigger, asker)
    }

    /// [`Self::start_cells_run`] with the folder the run stays inside.
    fn start_cells_run_inside(
        &mut self,
        id: ProjectId,
        trigger: Trigger,
        asker: Subject,
        confine: Option<PathBuf>,
    ) -> Task<Message> {
        let Some(project) = self.document_state.project_by_id(id) else {
            return Task::none();
        };
        let project_dir = project.dir().to_path_buf();
        let design = DesignInputs::of(
            project,
            crate::app::project_sheets::open_sheets_snapshot(&self.document_state),
        )
        .map(|design| design.confined(confine.clone()));
        let Some(doc) = self.document_state.notebooks.get(&id) else {
            return Task::none();
        };
        if doc.load != NotebookLoad::Open {
            return Task::none();
        }
        let notebook = doc.path.to_string_lossy().into_owned();
        let sources = doc.compile_sources();
        let (cells, _) = notebook_cells(&sources);
        // The notebook and its chapters: the app's own files, which the
        // sweep after a run never moves.
        let folder = project_dir.join(signex_notebook::NOTEBOOK_DIR);
        let protected: Vec<std::path::PathBuf> = std::iter::once(doc.path.clone())
            .chain(sources.paths().map(|path| folder.join(path)))
            .collect();
        let prefs = &self.ui_state.notebook_tabs.cells.prefs;
        let limits = prefs.limits();
        let answers = prefs.trust.clone();
        let record = result_record(self, &asker, &project_dir, RecordUse::Save);
        let Some(tab) = self.ui_state.notebook_tabs.get_mut(&id) else {
            return Task::none();
        };
        if tab.cells.is_running() {
            return Task::none();
        }
        // The helper files could not be checked when the page last read the
        // project: ask nothing; the job looks on disk again, says why if it
        // still is so, and otherwise hands back the inputs to ask about. A
        // job with nothing checked never runs a cell.
        let unchecked = tab.cells.found.is_none()
            && tab
                .compile
                .last
                .as_ref()
                .is_some_and(|last| last.cells.problem.is_some());
        let project_root = project_dir.to_string_lossy();
        // A project folder's answer holds for these cells, helpers and
        // results only (Q67 as refined 2026-11-27 and 2026-11-28): what
        // changed asks once more. The helpers and results as the run job
        // last found them, else as the last compile read them; the job
        // checks them again on disk before anything runs.
        let mut inputs = tab
            .cells
            .found
            .take()
            .or_else(|| {
                tab.compile
                    .last
                    .as_ref()
                    .and_then(|last| last.cells.inputs.clone())
            })
            .unwrap_or_else(|| RunInputs::of_cells(&cells));
        inputs.cells = cells_hash(&cells);
        let (trust, question) = if unchecked {
            (Trust::Trusted, None)
        } else {
            answers.to_run(&notebook, &project_root, &inputs, tab.cells.session)
        };
        tab.cells.asking = question.map(|question| (question, trigger.clone()));
        tab.cells.asked = question.map(|_| inputs.clone());
        tab.cells.refused = trust == Trust::Refused;
        if trust != Trust::Trusted {
            // The banner asks, or the page shows the cells not allowed.
            return self.request_notebook_compile(id);
        }
        tab.cells.generation += 1;
        let generation = tab.cells.generation;
        let stop = signex_cell_runtime::StopFlag::new();
        tab.cells.running = Some(Running {
            generation,
            trigger: trigger.clone(),
            asker,
            confine: confine.clone(),
            stop: stop.clone(),
        });
        tab.cells.notice = None;
        let job = RunJob {
            project_dir,
            cells,
            trigger,
            design,
            limits,
            stop,
            data_dir: runtime_data_dir(),
            protected,
            checked: (!unchecked).then_some(inputs),
            confine,
            clock: self.ui_state.io.clock,
        };
        let run = run_and_save(move |kept| job.run(kept), record);
        Task::perform(run, move |ran| cells_run_landed(id, generation, ran))
    }

    /// Q71: write a label into the cell under the cursor (Run cell) or into
    /// every unlabelled cell (Run all), as one edit of the notebook text.
    fn label_cells_before_run(&mut self, id: ProjectId, ask: Ask) -> (Task<Message>, Vec<String>) {
        let none = || (Task::none(), Vec::new());
        let Some((doc, tab)) = self.notebook_parts(id) else {
            return none();
        };
        if doc.is_read_only() {
            return none();
        }
        let line = match ask {
            Ask::All => None,
            Ask::CursorCell => {
                let (cursor, _) = tab.text.as_ref().map_or((0, 0), |text| text.cursor());
                Some(doc.file_line(cursor))
            }
        };
        let taken: BTreeSet<String> = notebook_cells(&doc.compile_sources())
            .0
            .into_iter()
            .filter(|cell| cell.file != MAIN_FILE)
            .map(|cell| cell.label)
            .collect();
        let Some(text) = self.notebook_tab_file_text(id) else {
            return none();
        };
        let Some(edit) = label_unlabelled(&text, line, &taken) else {
            return none();
        };
        match self.replace_notebook_tab_file_text(id, &edit.text) {
            Ok(task) => {
                let notice = Translatable::new(ids::NOTEBOOK_CELLS_LABELLED)
                    .arg("count", edit.labels.len())
                    .arg("labels", edit.labels.join(", "));
                self.cells_notice(id, notice);
                (task, edit.labels)
            }
            Err(why) => {
                self.cells_notice(id, why);
                none()
            }
        }
    }

    /// The trigger `ask` stands for on `id`'s notebook as it is now.
    fn cells_trigger(&self, id: ProjectId, ask: Ask) -> Result<Trigger, Translatable> {
        let Some((doc, tab)) = self.notebook_parts(id) else {
            return Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_NOT_OPEN));
        };
        match ask {
            Ask::All => Ok(Trigger::All),
            Ask::CursorCell => {
                let (cursor, _) = tab.text.as_ref().map_or((0, 0), |text| text.cursor());
                let (cells, _) = notebook_cells(&doc.compile_sources());
                cell_at(&cells, doc.file_line(cursor))
                    .map(|cell| Trigger::Cell(cell.label.clone()))
                    .ok_or_else(|| Translatable::new(ids::NOTEBOOK_CELLS_NO_CELL_HERE))
            }
        }
    }

    /// Run the cell labelled `label`, or all, for the command.
    pub(crate) fn run_notebook_cells_by_label(
        &mut self,
        id: ProjectId,
        label: Option<String>,
    ) -> Task<Message> {
        if self.cells_do_not_run_here(id) {
            return Task::none();
        }
        let trigger = label.map_or(Trigger::All, Trigger::Cell);
        let labelled = match trigger {
            Trigger::All => self.label_cells_before_run(id, Ask::All).0,
            Trigger::Cell(_) | Trigger::Export => Task::none(),
        };
        let asker = self.command_subject();
        Task::batch([labelled, self.start_cells_run(id, trigger, asker)])
    }

    /// Esc or Stop: the running cell's worker is killed, the run ends.
    pub(super) fn stop_notebook_cells(&mut self, id: ProjectId) {
        if let Some(tab) = self.ui_state.notebook_tabs.get_mut(&id)
            && let Some(running) = &tab.cells.running
        {
            running.stop.stop();
        }
    }

    /// A run landed: keep its states, the runtime it found, and say when
    /// the results could not be written.
    pub(super) fn notebook_cells_ran(
        &mut self,
        id: ProjectId,
        generation: u64,
        ran: &super::RanCells,
    ) -> Task<Message> {
        self.ui_state.notebook_tabs.cells.runtime = ran.runtime.clone();
        let Some(tab) = self.ui_state.notebook_tabs.get_mut(&id) else {
            return Task::none();
        };
        if tab.cells.running.as_ref().map(|running| running.generation) != Some(generation) {
            return Task::none();
        }
        let running = tab.cells.running.take();
        // The project changed between the question and the run (a helper
        // edited, results written by someone else): nothing ran; check
        // again with what the job found, which may ask again.
        if let (Some(found), Some(running)) = (&ran.changed, running) {
            tab.cells.found = Some(found.clone());
            let Running {
                trigger,
                asker,
                confine,
                ..
            } = running;
            return self.start_cells_run_inside(id, trigger, asker, confine);
        }
        tab.cells.last_run = Some(Arc::new(ran.report.clone()));
        // Refused before any cell ran (the helper files could not be
        // checked): that reason, whatever the runtime.
        let refused_before = ran.report.cells.is_empty() && ran.worker_problem.is_some();
        tab.cells.notice = match (&ran.saved, &ran.runtime) {
            (Ok(()), _) if refused_before => ran
                .worker_problem
                .as_ref()
                .map(super::lines::worker_problem_line),
            (Err(why), _) => Some(
                Translatable::new(ids::NOTEBOOK_CELLS_RESULTS_NOT_SAVED).arg("why", why.clone()),
            ),
            (Ok(()), RuntimeState::Missing(RuntimeProblem::NoConfinement)) => {
                Some(Translatable::new(ids::NOTEBOOK_CELLS_NO_CONFINEMENT))
            }
            (Ok(()), RuntimeState::Missing(_)) => {
                Some(Translatable::new(ids::NOTEBOOK_CELLS_NOT_INSTALLED))
            }
            (Ok(()), _) => ran
                .worker_problem
                .as_ref()
                .map(super::lines::worker_problem_line),
        };
        self.request_notebook_compile(id)
    }

    /// A run's worker ended without a result: the run is over, so the next
    /// one can start, and the tab says why. An older run's end is dropped.
    pub(super) fn notebook_cells_run_failed(
        &mut self,
        id: ProjectId,
        generation: u64,
        why: String,
    ) -> Task<Message> {
        crate::diagnostics::log_warning(format!("[notebook] the cell run did not finish: {why}"));
        let Some(tab) = self.ui_state.notebook_tabs.get_mut(&id) else {
            return Task::none();
        };
        if tab.cells.running.as_ref().map(|running| running.generation) != Some(generation) {
            return Task::none();
        }
        tab.cells.running = None;
        tab.cells.notice = Some(Translatable::new(ids::NOTEBOOK_CELLS_RUN_FAILED).arg("why", why));
        self.request_notebook_compile(id)
    }

    fn cells_notice(&mut self, id: ProjectId, notice: Translatable) {
        if let Some(tab) = self.ui_state.notebook_tabs.get_mut(&id) {
            tab.cells.notice = Some(notice);
        }
    }

    /// Where cells do not run (Windows, macOS: #3215) a run is not even
    /// begun: no label is written into the notebook (which would mark it
    /// changed) and the tab says why (review of PR #3276, minor 7).
    fn cells_do_not_run_here(&mut self, id: ProjectId) -> bool {
        if self.ui_state.notebook_tabs.cells.runs_here() {
            return false;
        }
        self.cells_notice(id, Translatable::new(ids::NOTEBOOK_CELLS_NO_CONFINEMENT));
        true
    }

    /// The runtime as the run or the check found it; look once when it was
    /// never looked at.
    pub(crate) fn check_cells_runtime_once(&mut self) -> Task<Message> {
        let shared = &mut self.ui_state.notebook_tabs.cells;
        if !matches!(shared.runtime, RuntimeState::Unknown) {
            return Task::none();
        }
        shared.runtime = RuntimeState::Checking;
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(|| {
                    super::jobs::check_runtime(runtime_data_dir().as_deref())
                })
                .await
                .unwrap_or_default()
            },
            |state| {
                Message::from(NotebookCellsMsg::RuntimeChecked {
                    state: Arc::new(state),
                })
            },
        )
    }
}
