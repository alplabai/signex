//! The cells' router: one arm per message, no wildcard.

use iced::Task;
use signex_notebook::cell::TrustQuestion;

use super::{NotebookCellsMsg, RuntimeState, TrustAnswer, prefs, run::Ask};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    pub(crate) fn dispatch_notebook_cells_message(
        &mut self,
        msg: NotebookCellsMsg,
    ) -> Task<Message> {
        use NotebookCellsMsg as M;
        match msg {
            M::RunCellPressed { project_id } => {
                self.run_notebook_cells(project_id, Ask::CursorCell)
            }
            M::RunAllPressed { project_id } => self.run_notebook_cells(project_id, Ask::All),
            M::StopPressed { project_id } => {
                self.stop_notebook_cells(project_id);
                Task::none()
            }
            M::Ran {
                project_id,
                generation,
                ran,
            } => self.notebook_cells_ran(project_id, generation, &ran),
            M::RunFailed {
                project_id,
                generation,
                why,
            } => self.notebook_cells_run_failed(project_id, generation, why),
            M::TrustAnswered { project_id, answer } => {
                self.notebook_cells_trust_answered(project_id, answer)
            }
            M::RuntimeChecked { state } => {
                self.ui_state.notebook_tabs.cells.runtime = (*state).clone();
                self.recompile_notebook_tabs()
            }
            M::InstallPressed => self.install_python_runtime(),
            M::InstallFinished { result } => self.python_runtime_installed(&result),
        }
    }

    /// The banner or the project question was answered: keep what is kept,
    /// and start the run it held when the answer allows it.
    fn notebook_cells_trust_answered(
        &mut self,
        id: ProjectId,
        answer: TrustAnswer,
    ) -> Task<Message> {
        let Some(project) = self.document_state.project_by_id(id) else {
            return Task::none();
        };
        let project_root = project.dir().to_string_lossy().into_owned();
        let Some(notebook) = self
            .document_state
            .notebooks
            .get(&id)
            .map(|doc| doc.path.to_string_lossy().into_owned())
        else {
            return Task::none();
        };
        let Some(tab) = self.ui_state.notebook_tabs.get_mut(&id) else {
            return Task::none();
        };
        let Some((question, trigger)) = tab.cells.asking.take() else {
            return Task::none();
        };
        // What the question was asked for: the cells, helpers and results
        // the answer is kept with (Caner, 2026-11-28).
        let asked = tab.cells.asked.take();
        let shared_prefs = &mut self.ui_state.notebook_tabs.cells.prefs;
        let kept = match answer {
            TrustAnswer::AlwaysForNotebook => {
                shared_prefs.trust.record(&notebook, true);
                true
            }
            TrustAnswer::AllowProject => match &asked {
                Some(inputs) => {
                    shared_prefs
                        .trust
                        .record_project(&project_root, inputs, true);
                    true
                }
                // Not asked about any inputs: nothing to keep.
                None => false,
            },
            TrustAnswer::AllowOnce | TrustAnswer::DontRun => false,
        };
        let write = if kept {
            prefs::write(shared_prefs)
        } else {
            Task::none()
        };
        let Some(tab) = self.ui_state.notebook_tabs.get_mut(&id) else {
            return write;
        };
        let allowed = answer != TrustAnswer::DontRun;
        match question {
            TrustQuestion::Notebook => tab.cells.session.notebook = Some(allowed),
            // Allowing is kept with these cells' hash, so cells that change
            // later in this session ask again; Don't run holds the session.
            TrustQuestion::Project if !allowed => tab.cells.session.project = Some(false),
            TrustQuestion::Project => {}
        }
        if !allowed {
            tab.cells.refused = true;
            return Task::batch([write, self.request_notebook_compile(id)]);
        }
        // Who answered runs the cells, whoever asked for the run.
        let asker = self.command_subject();
        Task::batch([write, self.start_cells_run(id, trigger, asker)])
    }

    /// Compile every open notebook tab again, for the cells' states.
    fn recompile_notebook_tabs(&mut self) -> Task<Message> {
        let ids: Vec<ProjectId> = self.ui_state.notebook_tabs.keys().copied().collect();
        Task::batch(ids.into_iter().map(|id| self.request_notebook_compile(id)))
    }

    /// The runtime is ready now: forget a check that found it missing.
    pub(super) fn set_cells_runtime(&mut self, state: RuntimeState) -> Task<Message> {
        self.ui_state.notebook_tabs.cells.runtime = state;
        self.recompile_notebook_tabs()
    }
}
