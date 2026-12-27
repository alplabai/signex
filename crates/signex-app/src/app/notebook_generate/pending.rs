//! The report Generate made in the app (mockup row 201): held unsaved in
//! `DocumentState::generated_reports`, its path in the dirty set so Save
//! All and the close and quit prompts see it, and written by Save (Save
//! All, or Save in those prompts) through the document store to
//! `notebook/generated/design-report.snxnbk`, replacing the report made
//! before (Regenerate). Discard drops it.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use crate::app::handlers::document_files::{
    PageExpect, PageFile, PageLanded, PageRoute, begin_page_save,
};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The document store answered the save of `id`'s report: a failure is kept
/// for Save All to name and shows on the report's tab.
pub(crate) fn generated_report_landed(
    app: &mut Signex,
    id: ProjectId,
    text: &str,
    result: Result<(), String>,
) -> Task<Message> {
    let failed = result.as_ref().err().cloned();
    if let (Some(why), Some(path)) = (&failed, app.generated_report_path(id)) {
        app.document_state.note_report_not_saved(&path, why);
    }
    app.generated_report_saved(id, text, result);
    app.report_tab_saved(id, failed)
}

impl Signex {
    /// Where `id`'s held report is written.
    fn generated_report_path(&self, id: ProjectId) -> Option<PathBuf> {
        let report = self.document_state.generated_reports.get(&id)?;
        let project = self.document_state.project_by_id(id)?;
        Some(project.dir().join(&report.path))
    }

    /// The project whose held report is written at `path`.
    pub(crate) fn generated_report_at(&self, path: &Path) -> Option<ProjectId> {
        self.document_state
            .generated_reports
            .keys()
            .copied()
            .find(|id| self.generated_report_path(*id).is_some_and(|at| at == path))
    }

    /// Hold `report` for the project at `project`, unsaved: its path joins
    /// the dirty set. The project it is held for, if it is open.
    pub(super) fn hold_generated_report(
        &mut self,
        project: &Path,
        report: signex_notebook::generate::GeneratedNotebook,
    ) -> Option<ProjectId> {
        let id = self
            .document_state
            .projects
            .iter()
            .find(|loaded| loaded.path == project)
            .map(|loaded| loaded.id)?;
        self.document_state.generated_reports.insert(id, report);
        if let Some(path) = self.generated_report_path(id) {
            self.document_state.mark_document_dirty(&path);
        }
        Some(id)
    }

    /// The tab's Save, Save All and the close and quit prompts: write the
    /// report held at `path` for `asked_by`, through the document store,
    /// replacing the report made before.
    pub(crate) fn begin_generated_report_save_at(
        &mut self,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        let id = self
            .generated_report_at(path)
            .ok_or_else(|| anyhow::anyhow!("no design report is held at {}", path.display()))?;
        let text = self.document_state.generated_reports[&id].text.clone();
        let path = path.to_path_buf();

        let file = PageFile {
            path,
            bytes: text.clone().into_bytes(),
            expect: PageExpect::Found,
        };
        let landed = PageLanded::Report {
            project_id: id,
            text,
        };
        Ok(match begin_page_save(self, file, asked_by, landed)? {
            PageRoute::Begun(task) | PageRoute::Held(task) => task,
        })
    }

    /// A report write landed: written, it is no longer held, unless a newer
    /// run replaced it meanwhile.
    pub(super) fn generated_report_saved(
        &mut self,
        id: ProjectId,
        text: &str,
        result: Result<(), String>,
    ) {
        if let Err(why) = result {
            crate::diagnostics::log_warning(format!("[notebook] the design report: {why}"));
            return;
        }
        let Some(path) = self.generated_report_path(id) else {
            return;
        };
        let same = self
            .document_state
            .generated_reports
            .get(&id)
            .is_some_and(|held| held.text == text);
        if same {
            self.document_state.generated_reports.remove(&id);
            // A save that landed: no change (ADR-0008 D7).
            self.document_state.clear_saved_document_dirty(&path);
        }
    }

    /// Discard All: the held report goes, and its dirty mark.
    pub(crate) fn discard_generated_report_at(&mut self, path: &Path) {
        if let Some(id) = self.generated_report_at(path) {
            self.document_state.generated_reports.remove(&id);
            self.document_state.clear_document_dirty(path);
        }
    }
}
