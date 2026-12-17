//! Export PDF… on the design report tab (mockup row 201, Caner
//! 2026-12-17): the report's pages, from the tab's newest good compile, as a
//! PDF in the file the save dialog names. Nothing is written until the
//! dialog answers with a path; a cancel writes nothing. The bytes are made
//! off the update thread and the file goes through the export write path
//! (`write_export`), as every other export's does.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_i18n::ids;
use signex_notebook::generate::generated_path;

use super::ReportTabMsg;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The PDF's id: the project's name and the report's path, so the same
/// report gives the same file in any folder.
fn report_ident(project_name: &str) -> String {
    format!("{project_name}/{}", generated_path())
}

/// The file the save dialog offers: `<project>-design-report.pdf`.
fn default_file_name(project_name: &str) -> String {
    format!("{project_name}-design-report.pdf")
}

impl Signex {
    /// Export PDF…: the save dialog, in the project folder. Nothing while
    /// the report has not compiled.
    pub(super) fn ask_report_pdf_path(&mut self, id: ProjectId) -> Task<Message> {
        let compiled = self
            .ui_state
            .notebook_generate
            .reports
            .get(&id)
            .is_some_and(|tab| tab.compiled.is_some());
        let Some(project) = self.document_state.project_by_id(id) else {
            return Task::none();
        };
        if !compiled {
            return Task::none();
        }
        let folder = project.dir().to_path_buf();
        let file_name = default_file_name(&project.data.name);
        let picker = self.ui_state.io.picker.clone();
        let i18n = self.ui_state.i18n.clone();
        Task::perform(
            async move {
                picker
                    .dialog()
                    .title_in(&i18n, ids::FILE_DIALOG_EXPORT_PDF)
                    .filter_in(&i18n, ids::FILE_FILTER_PDF, &["pdf"])
                    .set_directory(folder)
                    .set_file_name(file_name)
                    .save_file()
                    .await
            },
            move |path| match path {
                Some(path) => Message::from(ReportTabMsg::ExportPdfPathChosen {
                    project_id: id,
                    path,
                }),
                None => Message::noop(),
            },
        )
    }

    /// The dialog named `path`: make the PDF of the tab's compiled report
    /// off the update thread.
    pub(super) fn build_report_pdf(&mut self, id: ProjectId, path: PathBuf) -> Task<Message> {
        let Some(notebook) = self
            .ui_state
            .notebook_generate
            .reports
            .get(&id)
            .and_then(|tab| tab.compiled.clone())
        else {
            return Task::none();
        };
        let Some(project) = self.document_state.project_by_id(id) else {
            return Task::none();
        };
        let ident = report_ident(&project.data.name);
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || {
                    notebook
                        .pdf_pages(&ident, None)
                        .map_err(|why| why.join("; "))
                })
                .await
                .map_err(|error| format!("the PDF was not made: {error}"))
                .and_then(|made| made)
            },
            move |result| {
                Message::from(ReportTabMsg::ExportPdfBuilt {
                    project_id: id,
                    path,
                    result: Arc::new(result),
                })
            },
        )
    }

    /// The PDF was made: write it through the export write path, or say on
    /// the tab why it was not made.
    pub(super) fn write_report_pdf(
        &mut self,
        id: ProjectId,
        path: PathBuf,
        result: Arc<Result<Vec<u8>, String>>,
    ) -> Task<Message> {
        match Arc::try_unwrap(result).unwrap_or_else(|shared| (*shared).clone()) {
            Ok(pdf) => {
                let log = format!("Wrote {} ({} bytes)", path.display(), pdf.len());
                self.write_export(path, pdf, "PDF", log, None, Vec::new())
            }
            Err(why) => {
                if let Some(tab) = self.ui_state.notebook_generate.reports.get_mut(&id) {
                    tab.problem = Some(why);
                }
                Task::none()
            }
        }
    }
}
