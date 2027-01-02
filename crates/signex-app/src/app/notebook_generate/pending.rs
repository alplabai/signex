//! The report Generate made in the app (mockup row 201): held unsaved in
//! `DocumentState::generated_reports`, its path in the dirty set so Save
//! All and the close and quit prompts see it, and written by Save (Save
//! All, or Save in those prompts) through the document store to
//! `notebook/generated/design-report.snxnbk`, replacing the report made
//! before (Regenerate). Discard drops it.

use std::path::Path;

use iced::Task;
use signex_commands::admission::Subject;

use crate::app::handlers::document_files::begin_report_page;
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
    if let Some(why) = &failed {
        app.document_state.note_report_not_saved(id, why);
    }
    app.generated_report_saved(id, text, result);
    app.report_tab_saved(id, failed)
}

impl Signex {
    /// The project whose held report is written at `path`.
    pub(crate) fn generated_report_at(&self, path: &Path) -> Option<ProjectId> {
        self.document_state.generated_report_at(path)
    }

    /// The tab's Save, Save All and the close and quit prompts: write the
    /// report held at `path` for `asked_by`, through the document store,
    /// replacing the report made before.
    pub(crate) fn begin_generated_report_save_at(
        &mut self,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        begin_report_page(self, path, asked_by)
    }

    /// A report write landed: a failure is logged.
    pub(super) fn generated_report_saved(
        &mut self,
        id: ProjectId,
        text: &str,
        result: Result<(), String>,
    ) {
        match result {
            Ok(()) => self.document_state.report_written(id, text),
            Err(why) => {
                crate::diagnostics::log_warning(format!("[notebook] the design report: {why}"));
            }
        }
    }
}
