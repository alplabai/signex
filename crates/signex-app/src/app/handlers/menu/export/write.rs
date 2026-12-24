//! Off-thread export file writes (#859): the exporters build their bytes in
//! `update`, but the disk write runs on a blocking task and its outcome comes
//! back as `ExportMsg::FileWritten`.

use signex_i18n::RenderTranslatable;
use std::path::PathBuf;

use iced::Task;

use super::super::super::super::*;
use crate::app::contracts::ExportWriteOutcome;
use crate::app::state::ErrorNotice;
use signex_i18n::Translatable;

/// How a command's export may land (#2470): with `confine` (an agent's
/// write) only inside that folder, links followed; without `replace` only
/// where no file is, decided when the file is created.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct WriteRule {
    pub(crate) confine: Option<PathBuf>,
    pub(crate) replace: bool,
}

impl WriteRule {
    /// A dialog's export: the person picked the file, so it is replaced.
    fn dialog() -> Self {
        Self {
            confine: None,
            replace: true,
        }
    }
}

/// Write `bytes` to `path` crash-safely off the UI thread. `what` names the
/// deliverable in the failure text ("PDF", "netlist", "BOM"); `rule` says
/// where the file may land.
fn write_export_task(
    path: PathBuf,
    bytes: Vec<u8>,
    what: &'static str,
    success_log: String,
    advisory: Option<ErrorNotice>,
    warnings: Vec<String>,
    rule: WriteRule,
) -> Task<Message> {
    Task::perform(
        async move {
            let target = path.clone();
            let result = crate::io_ports::worker::run_job(move || {
                crate::app::notebook_project::confined_write(rule.confine.as_deref(), &path)?;
                // A folder, a device or a pipe is never replaced (#3250).
                if std::fs::metadata(&path).is_ok_and(|meta| !meta.is_file()) {
                    return Err(Translatable::new(
                        signex_i18n::ids::NOTEBOOK_TAB_CMD_TARGET_NOT_FILE,
                    )
                    .arg("value", path.display().to_string())
                    .render_en_us());
                }
                // Confined, the opened folder decides where it lands (#3443).
                let landing = if rule.replace {
                    crate::app::document_ids::Landing::Replace
                } else {
                    crate::app::document_ids::Landing::New
                };
                let written = crate::app::document_ids::write_file_in(
                    rule.confine.as_deref(),
                    &path,
                    &bytes,
                    landing,
                );
                written.map_err(|e| {
                    // Only the claim of a new file says the file is there;
                    // a folder in the way of a replace is a plain failure.
                    let taken = !rule.replace
                        && e.kind() == std::io::ErrorKind::AlreadyExists
                        && path.is_file();
                    if taken {
                        Translatable::new(signex_i18n::ids::NOTEBOOK_TAB_CMD_TARGET_EXISTS)
                            .arg("value", path.display().to_string())
                            .render_en_us()
                    } else {
                        format!("{e}: could not write {what} to {}", path.display())
                    }
                })
            })
            .await
            .unwrap_or_else(|e| Err(format!("Could not write {what}: {e}")));
            ExportWriteOutcome {
                path: target,
                result,
                success_log,
                advisory,
                warnings,
                preview_source: None,
            }
        },
        |outcome| Message::Export(ExportMsg::FileWritten(Box::new(outcome))),
    )
}

/// Build the PDF and write it to `path`, both off the UI thread: laying out
/// and encoding a many-page document takes long enough to freeze the window
/// if it ran inside `update`. The outcome comes back as
/// `ExportMsg::FileWritten`, like every other export write.
fn export_pdf_task(
    ctx: signex_output::ExportContext,
    options: signex_output::PdfOptions,
    path: PathBuf,
    source: PathBuf,
    images: crate::app::images::export::ExportImageReads,
) -> Task<Message> {
    let target = path.clone();
    let failed_source = source.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                // The placed images' files are read here, off the UI thread
                // (#1116); a file left out is said, not hidden (#3249).
                let (options, image_warnings) = images.into_options(options);
                let mut outcome = build_and_write_pdf(&ctx, &options, &path, &source);
                outcome.warnings.extend(image_warnings);
                outcome
            })
            .await
            .unwrap_or_else(|e| ExportWriteOutcome {
                path: target,
                result: Err(format!("PDF export failed: {e}")),
                success_log: String::new(),
                advisory: None,
                warnings: Vec::new(),
                preview_source: Some(failed_source),
            })
        },
        |outcome| Message::Export(ExportMsg::FileWritten(Box::new(outcome))),
    )
}

fn build_and_write_pdf(
    ctx: &signex_output::ExportContext,
    options: &signex_output::PdfOptions,
    path: &std::path::Path,
    source: &std::path::Path,
) -> ExportWriteOutcome {
    use signex_output::Exporter;
    let failed = |reason: String| ExportWriteOutcome {
        path: path.to_path_buf(),
        result: Err(reason),
        success_log: String::new(),
        advisory: None,
        warnings: Vec::new(),
        preview_source: Some(source.to_path_buf()),
    };
    let output = match signex_output::PdfExporter.export(ctx, options) {
        Ok(output) => output,
        Err(e) => return failed(format!("PDF export failed: {e}")),
    };
    let success_log = format!(
        "Wrote {} ({} page(s), {} bytes)",
        path.display(),
        output.page_count,
        output.bytes.len(),
    );
    let result = signex_types::atomic_io::atomic_write(path, &output.bytes)
        .map_err(|e| format!("{e}: could not write PDF to {}", path.display()));
    ExportWriteOutcome {
        path: path.to_path_buf(),
        result,
        success_log,
        advisory: None,
        warnings: super::uncovered_chars_warning(&output.uncovered_chars)
            .into_iter()
            .chain(super::unfinished_notes_warning(output.unfinished_notes))
            .chain(crate::app::images::export::blank_images_warning(
                &output.blank_images,
            ))
            .chain(crate::app::timing::export::broken_timing_warning(
                &output.broken_timing_diagrams,
            ))
            .collect(),
        preview_source: Some(source.to_path_buf()),
    }
}

/// The Export window's one-line outcome for a PDF export.
pub(crate) fn export_status_line(path: &std::path::Path, result: &Result<(), String>) -> String {
    match result {
        Ok(()) => format!("Exported {}", elide_middle(&path.display().to_string())),
        Err(e) => format!(
            "Export failed: {}",
            elide_middle(&e.split_whitespace().collect::<Vec<_>>().join(" "))
        ),
    }
}

/// Longest text a status line shows before its middle is elided.
const STATUS_TEXT_MAX_CHARS: usize = 72;

/// `text` shortened to [`STATUS_TEXT_MAX_CHARS`] by replacing its middle with
/// an ellipsis, so a path keeps its root and its file name.
fn elide_middle(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= STATUS_TEXT_MAX_CHARS {
        return text.to_string();
    }
    let tail = STATUS_TEXT_MAX_CHARS * 2 / 3;
    let head = STATUS_TEXT_MAX_CHARS - tail - 1;
    let head: String = chars[..head].iter().collect();
    let tail: String = chars[chars.len() - tail..].iter().collect();
    format!("{head}…{tail}")
}

/// Run `task` and every task its messages produce to completion, feeding
/// each message back through `update` (what the iced runtime does).
#[cfg(test)]
pub(crate) fn settle(app: &mut Signex, task: Task<Message>) {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task chain settled");
}

impl Signex {
    /// [`write_export_task`], unless `path` lies in a project whose folder is
    /// being renamed: the write would run during the move and either land in
    /// the old folder before the re-key or recreate it as an orphan, so the
    /// export is refused with a notice instead.
    pub(crate) fn write_export(
        &mut self,
        path: PathBuf,
        bytes: Vec<u8>,
        what: &'static str,
        success_log: String,
        advisory: Option<ErrorNotice>,
        warnings: Vec<String>,
    ) -> Task<Message> {
        write_export(self, path, bytes, what, success_log, advisory, warnings)
    }

    /// [`Self::write_export`] of a command's file (#2470), with no notice
    /// and no advisory, landing as `rule` says. The caller has checked the
    /// folder is not being renamed (`refuse_while_project_moves`).
    pub(crate) fn write_command_export(
        &mut self,
        rule: WriteRule,
        path: PathBuf,
        bytes: Vec<u8>,
        what: &'static str,
        success_log: String,
        warnings: Vec<String>,
    ) -> Task<Message> {
        write_command_export(self, rule, path, bytes, what, success_log, warnings)
    }

    /// [`export_pdf_task`], refused like [`Self::write_export`] while the
    /// target's project folder is being renamed.
    pub(crate) fn export_pdf(
        &mut self,
        ctx: signex_output::ExportContext,
        options: signex_output::PdfOptions,
        path: PathBuf,
        source: PathBuf,
    ) -> Task<Message> {
        export_pdf(self, ctx, options, path, source)
    }

    /// An export failed for real (building or writing the file): the notice
    /// card plus an error line in the Messages panel, so the failure outlives
    /// the card.
    pub(crate) fn report_export_failure(&mut self, detail: impl Into<Translatable>) {
        report_export_failure(self, detail)
    }

    /// An export was refused up front (a precondition or an input of the
    /// user's): the notice card plus a warning line in the Messages panel.
    pub(crate) fn refuse_export(&mut self, reason: impl Into<Translatable>) {
        refuse_export(self, reason)
    }

    /// Refuse an output of `issues`' scope when its channel names are not the
    /// project's, with the unreadable-settings banner; nothing is written.
    pub(super) fn refused_for_channel_naming(&mut self, issues: &super::ExportIssues) -> bool {
        refused_for_channel_naming(self, issues)
    }

    pub(crate) fn handle_export_written(&mut self, outcome: ExportWriteOutcome) -> Task<Message> {
        handle_export_written(self, outcome)
    }
}

fn write_export(
    app: &mut Signex,
    path: PathBuf,
    bytes: Vec<u8>,
    what: &'static str,
    success_log: String,
    advisory: Option<ErrorNotice>,
    warnings: Vec<String>,
) -> Task<Message> {
    if app.refuse_with_notice_while_project_moves(&path, "export to", ErrorNotice::export) {
        return Task::none();
    }
    app.begin_project_write(&path);
    write_export_task(
        path,
        bytes,
        what,
        success_log,
        advisory,
        warnings,
        WriteRule::dialog(),
    )
}

fn write_command_export(
    app: &mut Signex,
    rule: WriteRule,
    path: PathBuf,
    bytes: Vec<u8>,
    what: &'static str,
    success_log: String,
    warnings: Vec<String>,
) -> Task<Message> {
    app.begin_project_write(&path);
    write_export_task(path, bytes, what, success_log, None, warnings, rule)
}

fn export_pdf(
    app: &mut Signex,
    ctx: signex_output::ExportContext,
    options: signex_output::PdfOptions,
    path: PathBuf,
    source: PathBuf,
) -> Task<Message> {
    if app.refuse_with_notice_while_project_moves(&path, "export to", ErrorNotice::export) {
        return Task::none();
    }
    // Held like any export write, so a folder rename waits for it.
    app.begin_project_write(&path);
    let images = app.export_image_reads(&ctx);
    export_pdf_task(ctx, options, path, source, images)
}

fn report_export_failure(app: &mut Signex, detail: impl Into<Translatable>) {
    let detail = detail.into();
    log::error!("{}", detail.render_en_us());
    app.document_view.error_notice = Some(ErrorNotice::export(detail));
}

fn refuse_export(app: &mut Signex, reason: impl Into<Translatable>) {
    let reason = reason.into();
    crate::diagnostics::log_warning(reason.render_en_us());
    app.document_view.error_notice = Some(ErrorNotice::export(reason));
}

fn refused_for_channel_naming(app: &mut Signex, issues: &super::ExportIssues) -> bool {
    if issues.channel_naming_unreadable {
        app.refuse_export(signex_i18n::ids::DIALOG_SCHEMATIC_DESIGN_UNREADABLE);
    }
    issues.channel_naming_unreadable
}

fn handle_export_written(app: &mut Signex, outcome: ExportWriteOutcome) -> Task<Message> {
    app.end_project_write(&outcome.path);
    if let Some(preview) = app.document_view.preview.as_mut()
        && outcome.preview_source.as_ref() == Some(&preview.source)
    {
        preview.export_status = Some(export_status_line(&outcome.path, &outcome.result));
    }
    match outcome.result {
        Ok(()) => {
            log::info!("{}", outcome.success_log);
            if let Some(notice) = outcome.advisory {
                if app.document_view.card_slot_free() {
                    app.document_view.error_notice = Some(notice);
                } else {
                    crate::diagnostics::log_warning(format!(
                        "Export advisory dropped, a notice is already showing: {}",
                        notice.detail.render_en_us()
                    ));
                }
            }
            for warning in outcome.warnings {
                crate::diagnostics::log_warning(warning);
            }
        }
        Err(e) => {
            app.report_export_failure(crate::app::state::untranslated(e));
        }
    }
    Task::none()
}
