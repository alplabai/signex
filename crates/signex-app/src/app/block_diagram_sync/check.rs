//! The sync check (#3179, mockup row 171): whether an open diagram still
//! matches its sheet hierarchy. It is the listing regenerate run on a copy
//! of the diagram as its tab holds it, off the update thread; the answer
//! lands in the tab's view state (`BlockDiagramViewState::sync`) and the
//! diagram, its history and its file are never touched. The read also holds
//! each sheet's parts, which the linked blocks list from the first check
//! on, with no Re-sync (#3384). Each check has a
//! generation from one app-wide counter, and the answer of a check
//! overtaken by a newer one is dropped. When it runs: on open, when the tab
//! is picked in the tab strip, after a sheet save or a folder probe that
//! saw a change, and after a Re-sync lands or its review's Apply.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::Translatable;

use super::BlockDiagramSyncMsg;
use super::job::not_run;
use crate::app::block_diagram::SyncFound;
use crate::app::command::queries::ReadHold;
use crate::app::state::DocumentState;
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, ProjectMsg, Signex};

/// A finished check of the diagram at `path`.
#[derive(Debug, Clone)]
pub struct SyncChecked {
    pub(crate) path: PathBuf,
    pub(crate) generation: u64,
    pub(crate) result: Result<SyncFound, Translatable>,
}

/// The state of its project a check of the diagram at `path` reads (#4445).
fn reading_of(docs: &DocumentState, path: &Path) -> Option<Box<ReadHold>> {
    let project = crate::app::block_diagram::project_holding(docs, path)?;
    let read = WholeRead::of_project(project, ProjectReads::Sheets);
    Some(Box::new(ReadHold::now(docs, read)))
}

impl Signex {
    /// Check the open diagram at `path` against its hierarchy. Nothing runs
    /// for a diagram that is not open; a check that cannot start says why
    /// at once.
    pub(crate) fn check_block_diagram_sync(&mut self, path: &Path) -> Task<Message> {
        let Some(editor) = self.document_state.block_diagrams.editors.get(path) else {
            return Task::none();
        };
        let base = editor.diagram.clone();
        let job = self.sync_check_job(path);
        let reading = reading_of(&self.document_state, path);
        let views = &mut self.document_view;
        views.block_diagram_checks += 1;
        let next = views.block_diagram_checks;
        let sync = &mut crate::app::block_diagram::view_of(&mut views.block_diagrams, path).sync;
        let generation = sync.begin(next);
        sync.reading = reading;
        let job = match job {
            Ok(job) => job,
            Err(reason) => {
                sync.land(generation, Err(reason));
                return Task::none();
            }
        };
        let path = path.to_path_buf();
        Task::perform(
            crate::app::path_op_jobs::run_blocking(move || job.run_check(&base)),
            move |ran| {
                let checked = SyncChecked {
                    path: path.clone(),
                    generation,
                    result: ran.map_err(not_run).and_then(|found| found),
                };
                Message::Project(ProjectMsg::BlockDiagramSync(BlockDiagramSyncMsg::Checked(
                    Box::new(checked),
                )))
            },
        )
    }

    /// Check every diagram shown in a tab: after a sheet save or a folder
    /// probe that saw a change.
    pub(crate) fn check_open_block_diagrams(&mut self) -> Task<Message> {
        let shown: Vec<PathBuf> = (self.document_state.block_diagrams.editors.keys())
            .filter(|path| self.block_diagram_tab(path).is_some())
            .cloned()
            .collect();
        Task::batch(
            shown
                .iter()
                .map(|path| self.check_block_diagram_sync(path))
                .collect::<Vec<_>>(),
        )
    }

    /// Check the diagram the main window shows now, if it shows one: on tab
    /// focus.
    pub(crate) fn check_focused_block_diagram(&mut self) -> Task<Message> {
        match self.block_diagram_tab_in_window(true) {
            Some(path) => self.check_block_diagram_sync(&path),
            None => Task::none(),
        }
    }

    /// A check landed: the tab shows it, unless a newer check started or
    /// the diagram was closed.
    pub(super) fn land_sync_check(&mut self, checked: SyncChecked) -> Task<Message> {
        let SyncChecked {
            path,
            generation,
            result,
        } = checked;
        if let Some(tab) = self.open_diagram_view_mut(&path) {
            tab.sync.land(generation, result);
        }
        Task::none()
    }
}
