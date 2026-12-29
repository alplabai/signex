//! Tools ▸ Reports ▸ ERC Report — text, CSV, JSON, HTML or PDF of the cached
//! ERC results, with the project's waivers (#1287).
//!
//! Rows come from `build_erc_diagnostic_entries`, the Messages panel's own row
//! model, so the file matches the panel in count, order, severity and message.
//! ERC is never run from here: a project whose ERC has not been run is refused
//! with a visible message, and nothing is written until the user has picked a
//! path in the save dialog.

use iced::Task;
use signex_output::erc::run_facts;
use signex_output::{
    ErcReportExporter, ErcReportFormat, ErcReportOptions, ErcReportRow, ExportContext, Exporter,
    ProjectMetadata,
};

use super::super::super::super::*;
use super::super::save_target::SaveTarget;
use crate::app::contracts::ExportWriteOutcome;
use crate::app::picked_file::PickedFile;
use crate::panels::ErcDiagnosticEntry;

#[cfg(test)]
#[path = "erc_report_tests.rs"]
mod tests;

/// One Messages-panel row as a report row, by the mapping the headless
/// `erc` report shares (`run_facts`). The Y is the one the panel shows: from
/// the sheet's page origin (#2034).
fn report_row(entry: &ErcDiagnosticEntry, project_dir: Option<&std::path::Path>) -> ErcReportRow {
    run_facts::row(
        &entry.sheet_path,
        project_dir,
        &entry.sheet_name,
        entry.severity.as_severity(),
        &entry.rule_label,
        &entry.message,
        (entry.world_x, entry.shown_y),
    )
}

/// Format the report and write it, both off the UI thread: a PDF or a large
/// HTML report takes long enough to stall `update`. The outcome comes back as
/// `ExportMsg::FileWritten`, like every other export write.
fn export_erc_report_task(opts: ErcReportOptions, file: PickedFile) -> Task<Message> {
    let path = file.path().to_path_buf();
    Task::perform(
        async move {
            let built = crate::io_ports::worker::run_job(move || build_erc_report(&opts))
                .await
                .and_then(|built| built)
                .map_err(|e| format!("ERC report export failed: {e}"));
            let result = match built {
                Ok(bytes) => file.write(bytes).await.map_err(|why| {
                    format!("{why}: could not write ERC report to {}", path.display())
                }),
                Err(why) => Err(why),
            };
            ExportWriteOutcome {
                success_log: format!("Wrote ERC report {}", path.display()),
                path,
                result,
                advisory: None,
                warnings: Vec::new(),
                preview_source: None,
            }
        },
        |outcome| Message::Export(ExportMsg::FileWritten(Box::new(outcome))),
    )
}

/// The bytes of the report `opts` asks for.
fn build_erc_report(opts: &ErcReportOptions) -> Result<Vec<u8>, String> {
    // The exporter formats pre-derived rows and ignores the context.
    let ctx = ExportContext {
        sheets: Vec::new(),
        metadata: ProjectMetadata::default(),
        netlist: None,
        netlist_sheets: Vec::new(),
        current_sheet: None,
        netlist_placements: Vec::new(),
    };
    ErcReportExporter
        .export(&ctx, opts)
        .map(|output| output.bytes)
        .map_err(|e| e.to_string())
}

impl Signex {
    /// Whether ERC was run for the document in view; a run of another project
    /// does not count (`DocumentState::erc_was_run_here`, #4387).
    fn erc_has_been_run(&self) -> bool {
        erc_has_been_run(self)
    }

    /// The ERC panel's rows, or `None` when ERC was not run for the document
    /// in view.
    fn erc_report_rows(&self) -> Option<Vec<ErcReportRow>> {
        erc_report_rows(self)
    }

    /// The report's content: the cached rows, and the rule set the newest run
    /// used so the header can name the profile and hash (#1085).
    pub(crate) fn erc_report_options(&self, format: ErcReportFormat) -> ErcReportOptions {
        erc_report_options(self, format)
    }

    /// Where the report's save panel starts and the name it proposes.
    pub(crate) fn erc_report_save_target(&self) -> SaveTarget {
        erc_report_save_target(self)
    }

    fn refuse_erc_report_before_run(&mut self) {
        refuse_erc_report_before_run(self)
    }

    /// Menu entry: refuse if ERC never ran, otherwise ask where to save.
    pub(crate) fn handle_erc_report_requested(&mut self) -> Task<Message> {
        handle_erc_report_requested(self)
    }

    /// The user picked a path: format the cached rows and write them off the
    /// update thread. The format follows the saved-as extension.
    pub(crate) fn handle_erc_report_path_chosen(
        &mut self,
        result: Result<crate::io_ports::SavePick, String>,
    ) -> Task<Message> {
        handle_erc_report_path_chosen(self, result)
    }
}

fn erc_has_been_run(app: &Signex) -> bool {
    app.document_state.erc_was_run_here()
}

fn erc_report_rows(app: &Signex) -> Option<Vec<ErcReportRow>> {
    let project_dir = app
        .document_state
        .erc_project_in_view()
        .map(|p| p.dir().to_path_buf());
    app.erc_has_been_run().then(|| {
        app.build_erc_diagnostic_entries()
            .iter()
            .map(|e| report_row(e, project_dir.as_deref()))
            .collect()
    })
}

fn erc_report_options(app: &Signex, format: ErcReportFormat) -> ErcReportOptions {
    ErcReportOptions {
        format,
        violations: app.erc_report_rows(),
        rule_set: app.document_state.erc.rule_set.clone(),
        results_stale: app.erc_results_stale(),
        waivers: run_facts::waivers(
            app.document_state
                .erc_project_in_view()
                .and_then(|p| p.data.rules.as_ref()),
            &app.document_state.erc.waived_findings,
            &app.document_state.erc.lapsed_waivers,
            &app.document_state.erc.waived_hidden,
        ),
        ..ErcReportOptions::default()
    }
}

fn erc_report_save_target(app: &Signex) -> SaveTarget {
    let docs = &app.document_state;
    let project = docs.erc_project_in_view().map(|p| p.path.as_path());
    SaveTarget::new(project, docs.active_path.as_deref())
}

fn refuse_erc_report_before_run(app: &mut Signex) {
    // The menu path nests as a message, so the card renders it in the view.
    app.refuse_export(
        signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_ERC_REPORT_NOT_RUN)
            .arg("menu", crate::menu_bar::erc_menu_path()),
    );
}

fn handle_erc_report_requested(app: &mut Signex) -> Task<Message> {
    let anchor = app.document_state.active_path.clone();
    app.commit_drafts_in_scope_of(anchor.as_deref());
    if !app.erc_has_been_run() {
        app.refuse_erc_report_before_run();
        return Task::none();
    }
    let target = app.erc_report_save_target();
    let picker = app.ui_state.io.picker.clone();
    let i18n = app.ui_state.i18n.clone();
    let file_name = target.file_name("erc-report", "-erc-report", "html");
    Task::perform(
        async move {
            use signex_i18n::ids;
            target
                .dialog(
                    picker
                        .dialog()
                        .title_in(&i18n, ids::FILE_DIALOG_EXPORT_ERC_REPORT),
                )
                .await
                .filter_in(&i18n, ids::FILE_FILTER_HTML_EXT, &["html", "htm"])
                .filter_in(&i18n, ids::FILE_FILTER_PDF_EXT, &["pdf"])
                .filter_in(&i18n, ids::FILE_FILTER_JSON_EXT, &["json"])
                .filter_in(&i18n, ids::FILE_FILTER_CSV_EXT, &["csv"])
                .filter_in(&i18n, ids::FILE_FILTER_TEXT_EXT, &["txt"])
                .set_file_name(file_name)
                .save_file()
                .await
        },
        |path| match path {
            Some(path) => Message::Export(ExportMsg::ErcReportPathChosen(Ok(path))),
            None => Message::noop(),
        },
    )
}

fn handle_erc_report_path_chosen(
    app: &mut Signex,
    result: Result<crate::io_ports::SavePick, String>,
) -> Task<Message> {
    let path = match result {
        Ok(p) => p,
        Err(e) => {
            log::info!("ERC report export cancelled: {e}");
            return Task::none();
        }
    };
    // Before formatting, so a moving project gets that reason.
    if app.refuse_with_notice_while_project_moves(
        &path,
        "export to",
        crate::app::state::ErrorNotice::export,
    ) {
        return Task::none();
    }
    // Checked here, not left to the exporter, so the refusal shows now
    // rather than as a failed write.
    if !app.erc_has_been_run() {
        app.refuse_erc_report_before_run();
        return Task::none();
    }
    let opts = app.erc_report_options(ErcReportFormat::from_output_path(&path));
    if opts.results_stale {
        crate::diagnostics::log_warning(
            "The ERC report is written from results that may be out of date: the sheet changed after the last run. Run ERC again for a current report.",
        );
    }
    // Held like any export write, so a folder rename waits for it.
    app.begin_project_write(&path);
    let file = app.admit_picked_file(&path);
    export_erc_report_task(opts, file)
}
