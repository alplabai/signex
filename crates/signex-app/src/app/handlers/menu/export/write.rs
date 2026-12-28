//! Off-thread export file writes (#859): the exporters build their bytes in
//! `update`, but the disk write runs on a blocking task and its outcome comes
//! back as `ExportMsg::FileWritten`.

use signex_i18n::RenderTranslatable;
use std::path::PathBuf;

use iced::Task;

use super::super::super::super::*;
use super::command_file::{CommandFile, MadeFile};
use crate::app::agent::WaitingCommand;
use crate::app::command_export::{CommandRoute, write_admitted};
use crate::app::contracts::ExportWriteOutcome;
use crate::app::picked_file::PickedFile;
use crate::app::state::ErrorNotice;
use crate::app::state::untrusted_file::UntrustedRead;
use crate::io_ports::{LocalRegularFiles, RegularFileRead};
use signex_i18n::Translatable;

/// How a command's export may land (#2470): with `confine` (an agent's
/// write) only inside that folder, links followed; without `replace` only
/// where no file is, decided when the file is created.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct WriteRule {
    pub(crate) confine: Option<PathBuf>,
    pub(crate) replace: bool,
}

/// What an export write says besides its outcome.
struct ExportNotes {
    success_log: String,
    advisory: Option<ErrorNotice>,
    warnings: Vec<String>,
}

/// Run `write` off the UI thread and report it as the write of `path`.
/// `what` names the deliverable in the failure text ("PDF", "netlist",
/// "BOM").
fn export_task(
    path: PathBuf,
    what: &'static str,
    notes: ExportNotes,
    write: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async move {
            let result = crate::io_ports::worker::run_job(write)
                .await
                .unwrap_or_else(|e| Err(format!("Could not write {what}: {e}")));
            ExportWriteOutcome {
                path,
                result,
                success_log: notes.success_log,
                advisory: notes.advisory,
                warnings: notes.warnings,
                preview_source: None,
            }
        },
        |outcome| Message::Export(ExportMsg::FileWritten(Box::new(outcome))),
    )
}

/// Write a command's `bytes` off the UI thread to `target`.
fn write_export_task(
    target: CommandTarget,
    bytes: Vec<u8>,
    what: &'static str,
    notes: ExportNotes,
) -> Task<Message> {
    export_task(target.path.clone(), what, notes, move || {
        target.land(bytes, what)
    })
}

/// The file a command's export goes to and how it lands there. An export
/// that takes a while to make holds it from its start, so a project closed
/// meanwhile refuses the write.
pub(crate) struct CommandTarget {
    path: PathBuf,
    route: CommandRoute,
    replace: bool,
}

impl CommandTarget {
    /// The target of the export `waiting` asked for, landing as `rule` says.
    pub(crate) fn of(
        app: &Signex,
        waiting: &WaitingCommand,
        path: PathBuf,
        rule: WriteRule,
    ) -> Self {
        let folder = path.parent().unwrap_or(&path);
        Self {
            route: app.admit_command_export(waiting, folder, rule.confine.as_deref()),
            replace: rule.replace,
            path,
        }
    }

    /// Blocking: land `bytes` crash-safely.
    fn land(self, bytes: Vec<u8>, what: &str) -> Result<(), String> {
        let Self {
            path,
            route,
            replace,
        } = self;
        match route {
            CommandRoute::Project(export) => write_admitted(export, &path, &bytes, replace)
                .map_err(|refusal| refusal.worded(|why| not_written(why, what, &path))),
            // Outside every open project, as the rule says.
            CommandRoute::Direct { confine } => {
                let rule = WriteRule { confine, replace };
                crate::app::notebook_project::confined_write(rule.confine.as_deref(), &path)?;
                // A folder, a device or a pipe is never replaced (#3250).
                let disk: &dyn RegularFileRead = &LocalRegularFiles;
                let is_no_file = || {
                    matches!(
                        disk.read_head(&path, 0),
                        Err(UntrustedRead::NotARegularFile)
                    )
                };
                if is_no_file() {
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
                        && !is_no_file();
                    if taken {
                        Translatable::new(signex_i18n::ids::NOTEBOOK_TAB_CMD_TARGET_EXISTS)
                            .arg("value", path.display().to_string())
                            .render_en_us()
                    } else {
                        not_written(&e, what, &path)
                    }
                })
            }
        }
    }
}

/// Where a PDF built off the UI thread goes.
enum PdfTarget {
    /// The file a person picked, under the grant of that file.
    Picked(PickedFile),
    /// A command's file.
    Command(CommandTarget),
}

impl PdfTarget {
    fn path(&self) -> &std::path::Path {
        match self {
            Self::Picked(file) => file.path(),
            Self::Command(target) => &target.path,
        }
    }

    /// Blocking: land the made `bytes`.
    fn land(self, bytes: Vec<u8>) -> Result<(), String> {
        match self {
            Self::Picked(file) => {
                let path = file.path().to_path_buf();
                file.write(&bytes)
                    .map_err(|why| not_written(why, "PDF", &path))
            }
            Self::Command(target) => target.land(bytes, "PDF"),
        }
    }
}

/// A PDF's pages and options, ready to lay out, and its document.
pub(super) struct PdfJob {
    pub(super) ctx: signex_output::ExportContext,
    pub(super) options: signex_output::PdfOptions,
    pub(super) source: PathBuf,
}

/// The failure text of an export write.
pub(super) fn not_written(
    why: impl std::fmt::Display,
    what: &str,
    path: &std::path::Path,
) -> String {
    format!("{why}: could not write {what} to {}", path.display())
}

/// Build the PDF and write it to its target, both off the UI thread:
/// laying out and encoding a many-page document takes long enough to freeze
/// the window if it ran inside `update`. The outcome comes back as
/// `ExportMsg::FileWritten`, like every other export write.
fn export_pdf_task(
    job: PdfJob,
    file: PdfTarget,
    images: crate::app::images::export::ExportImageReads,
) -> Task<Message> {
    let PdfJob {
        ctx,
        options,
        source,
    } = job;
    let target = file.path().to_path_buf();
    let failed_source = source.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                // The placed images' files are read here, off the UI thread
                // (#1116); a file left out is said, not hidden (#3249).
                let (options, image_warnings) = images.into_options(options);
                let mut outcome = build_and_write_pdf(&ctx, &options, file, &source);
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
    file: PdfTarget,
    source: &std::path::Path,
) -> ExportWriteOutcome {
    use signex_output::Exporter;
    let path = file.path().to_path_buf();
    let failed = |reason: String| ExportWriteOutcome {
        path: path.clone(),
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
    let result = file.land(output.bytes);
    ExportWriteOutcome {
        path,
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
    /// Write `bytes` to `path`, the file the person picked, under the grant
    /// of that one file ([`Signex::admit_picked_file`]), unless `path` lies
    /// in a project whose folder is being renamed: the write would run during
    /// the move and land in the old folder before the re-key, so the export
    /// is refused with a notice instead.
    pub(crate) fn write_export(
        &mut self,
        path: crate::io_ports::SavePick,
        bytes: Vec<u8>,
        what: &'static str,
        success_log: String,
        advisory: Option<ErrorNotice>,
        warnings: Vec<String>,
    ) -> Task<Message> {
        write_export(self, path, bytes, what, success_log, advisory, warnings)
    }

    /// Write `file`, made for the command `waiting` (#2470), as the subject
    /// that asked for it, with no notice and no advisory. The caller has
    /// checked its folder is not being renamed (`refuse_while_project_moves`).
    pub(crate) fn write_command_export(
        &mut self,
        waiting: &WaitingCommand,
        file: CommandFile,
    ) -> Task<Message> {
        write_command_export(self, waiting, file)
    }

    /// [`Self::write_command_export`] of `made` to the `target` decided
    /// before.
    pub(super) fn write_to_command_target(
        &mut self,
        target: CommandTarget,
        made: MadeFile,
    ) -> Task<Message> {
        write_to_command_target(self, target, made)
    }

    /// [`export_pdf_task`] to the picked `path`, refused like
    /// [`Self::write_export`] while the target's project folder is being
    /// renamed.
    pub(super) fn export_pdf(
        &mut self,
        job: PdfJob,
        path: crate::io_ports::SavePick,
    ) -> Task<Message> {
        export_pdf(self, job, path)
    }

    /// [`export_pdf_task`] to the `path` of the command `waiting`, landing as
    /// `rule` says. The caller has checked the folder is not being renamed.
    pub(super) fn export_command_pdf(
        &mut self,
        waiting: &WaitingCommand,
        job: PdfJob,
        path: PathBuf,
        rule: WriteRule,
    ) -> Task<Message> {
        export_command_pdf(self, waiting, job, path, rule)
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
    path: crate::io_ports::SavePick,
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
    let file = app.admit_picked_file(&path);
    let notes = ExportNotes {
        success_log,
        advisory,
        warnings,
    };
    let path = path.into_path();
    export_task(path.clone(), what, notes, move || {
        file.write(&bytes)
            .map_err(|why| not_written(why, what, &path))
    })
}

fn write_to_command_target(
    app: &mut Signex,
    target: CommandTarget,
    made: MadeFile,
) -> Task<Message> {
    app.begin_project_write(&target.path);
    let notes = ExportNotes {
        success_log: made.success_log,
        advisory: None,
        warnings: made.warnings,
    };
    write_export_task(target, made.bytes, made.what, notes)
}

fn export_command_pdf(
    app: &mut Signex,
    waiting: &WaitingCommand,
    job: PdfJob,
    path: PathBuf,
    rule: WriteRule,
) -> Task<Message> {
    app.begin_project_write(&path);
    let images = app.export_image_reads(&job.ctx, &job.options);
    let target = CommandTarget::of(app, waiting, path, rule);
    export_pdf_task(job, PdfTarget::Command(target), images)
}

fn write_command_export(
    app: &mut Signex,
    waiting: &WaitingCommand,
    file: CommandFile,
) -> Task<Message> {
    let CommandFile {
        what,
        path,
        rule,
        bytes,
        success_log,
        warnings,
    } = file;
    let target = CommandTarget::of(app, waiting, path, rule);
    let made = MadeFile {
        what,
        bytes,
        success_log,
        warnings,
    };
    app.write_to_command_target(target, made)
}

fn export_pdf(app: &mut Signex, job: PdfJob, path: crate::io_ports::SavePick) -> Task<Message> {
    if app.refuse_with_notice_while_project_moves(&path, "export to", ErrorNotice::export) {
        return Task::none();
    }
    // Held like any export write, so a folder rename waits for it.
    app.begin_project_write(&path);
    let images = app.export_image_reads(&job.ctx, &job.options);
    let file = app.admit_picked_file(&path);
    export_pdf_task(job, PdfTarget::Picked(file), images)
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
