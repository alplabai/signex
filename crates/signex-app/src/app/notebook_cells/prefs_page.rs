//! Preferences ▸ Notebook's draft: what its controls change, whether it
//! differs from the saved preferences, and what Save commits and writes.

use iced::Task;

use super::prefs;
use super::state::CellPrefsDraft;
use crate::app::{Message, Signex};

/// What the page's controls do.
#[derive(Debug, Clone)]
pub enum NotebookPrefsMsg {
    CellSecondsChanged(u32),
    RunSecondsChanged(u32),
    AgentsToggled(bool),
    /// Forget answers: Save forgets the run answers.
    ForgetAnswersPressed,
    InstallPressed,
}

impl Signex {
    pub(crate) fn handle_notebook_prefs_message(&mut self, msg: NotebookPrefsMsg) -> Task<Message> {
        let draft = &mut self.ui_state.notebook_tabs.cells.draft;
        match msg {
            NotebookPrefsMsg::CellSecondsChanged(seconds) => draft.cell_seconds = seconds,
            NotebookPrefsMsg::RunSecondsChanged(seconds) => draft.run_seconds = seconds,
            NotebookPrefsMsg::AgentsToggled(on) => draft.agents_may_run = on,
            NotebookPrefsMsg::ForgetAnswersPressed => draft.forget_answers = true,
            NotebookPrefsMsg::InstallPressed => return self.install_python_runtime(),
        }
        self.recompute_preferences_dirty();
        Task::none()
    }

    /// The draft as the saved preferences are, when the dialog opens or
    /// discards.
    pub(crate) fn seed_notebook_cells_draft(&mut self) {
        let cells = &mut self.ui_state.notebook_tabs.cells;
        cells.draft = CellPrefsDraft::of(&cells.prefs);
    }

    /// Save: the draft becomes the preferences, written off the UI thread.
    pub(crate) fn commit_notebook_cells_prefs(&mut self) -> Task<Message> {
        let cells = &mut self.ui_state.notebook_tabs.cells;
        if !cells.draft.differs_from(&cells.prefs) {
            return Task::none();
        }
        cells.prefs = cells.draft.applied_to(&cells.prefs);
        cells.draft = CellPrefsDraft::of(&cells.prefs);
        prefs::write(&cells.prefs)
    }
}
