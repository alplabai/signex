//! Export PDF… on the design report tab (mockup row 201, Caner
//! 2026-12-17): the report's pages, from the compile the tab showed when
//! Export PDF… was pressed, as a PDF in the file the save dialog names.
//! Nothing is written until the dialog answers with a path; a cancel writes
//! nothing. The bytes are made off the update thread and the file goes
//! through the export write path (`write_export`), as every other export's
//! does; a PDF that could not be made is an export failure notice.

use std::sync::Arc;

use iced::Task;
use signex_i18n::{Translatable, ids};
use signex_notebook::CompiledNotebook;
use signex_notebook::generate::generated_path;

use super::ReportTabMsg;
use crate::app::state::{ErrorNotice, ProjectId};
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
    /// Export PDF…: the save dialog, in the project folder, holding the
    /// compiled report as it is now. Nothing while it has not compiled.
    pub(super) fn ask_report_pdf_path(&mut self, id: ProjectId) -> Task<Message> {
        ask_report_pdf_path(self, id)
    }

    /// The dialog named `path`: make the PDF of `notebook`, the report as
    /// it was when Export PDF… was pressed, off the update thread. A project
    /// closed while the dialog was up exports nothing and the notice says so.
    pub(super) fn build_report_pdf(
        &mut self,
        id: ProjectId,
        path: crate::io_ports::SavePick,
        notebook: Arc<CompiledNotebook>,
    ) -> Task<Message> {
        build_report_pdf(self, id, path, notebook)
    }

    /// The PDF was made: write it through the export write path. Or it was
    /// not: the export failure notice says why, whether or not the tab is
    /// still open.
    pub(super) fn write_report_pdf(
        &mut self,
        path: crate::io_ports::SavePick,
        result: Arc<Result<Vec<u8>, String>>,
    ) -> Task<Message> {
        write_report_pdf(self, path, result)
    }
}

fn ask_report_pdf_path(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(notebook) = app
        .ui_state
        .notebook_generate
        .reports
        .get(&id)
        .and_then(|tab| tab.compiled.clone())
    else {
        return Task::none();
    };
    let Some(project) = app.document_state.project_by_id(id) else {
        return Task::none();
    };
    let folder = project.dir().to_path_buf();
    let file_name = default_file_name(&project.data.name);
    let picker = app.ui_state.io.picker.clone();
    let i18n = app.ui_state.i18n.clone();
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
                notebook,
            }),
            None => Message::noop(),
        },
    )
}

fn build_report_pdf(
    app: &mut Signex,
    id: ProjectId,
    path: crate::io_ports::SavePick,
    notebook: Arc<CompiledNotebook>,
) -> Task<Message> {
    let Some(project) = app.document_state.project_by_id(id) else {
        crate::diagnostics::log_warning(format!(
            "[notebook] the design report PDF for {} was not made: the project was closed",
            path.display()
        ));
        app.document_view.error_notice = Some(ErrorNotice::export(Translatable::new(
            ids::NOTEBOOK_REPORT_EXPORT_PROJECT_CLOSED,
        )));
        return Task::none();
    };
    let ident = report_ident(&project.data.name);
    Task::perform(
        async move {
            crate::io_ports::worker::run_pure(move || {
                notebook
                    .pdf_pages(&ident, None)
                    .map_err(|why| why.join("; "))
            })
            .await
            .and_then(|made| made)
        },
        move |result| {
            Message::from(ReportTabMsg::ExportPdfBuilt {
                path,
                result: Arc::new(result),
            })
        },
    )
}

fn write_report_pdf(
    app: &mut Signex,
    path: crate::io_ports::SavePick,
    result: Arc<Result<Vec<u8>, String>>,
) -> Task<Message> {
    match Arc::try_unwrap(result).unwrap_or_else(|shared| (*shared).clone()) {
        Ok(pdf) => {
            let log = format!("Wrote {} ({} bytes)", path.display(), pdf.len());
            app.write_export(path, pdf, "PDF", log, None, Vec::new())
        }
        Err(why) => {
            crate::diagnostics::log_warning(format!(
                "[notebook] the design report PDF for {} was not made: {why}",
                path.display()
            ));
            app.document_view.error_notice = Some(ErrorNotice::export(
                Translatable::new(ids::NOTEBOOK_REPORT_EXPORT_FAILED).arg("why", why),
            ));
            Task::none()
        }
    }
}
