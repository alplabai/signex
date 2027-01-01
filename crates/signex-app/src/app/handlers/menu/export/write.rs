//! Off-thread export file writes (#859): the exporters build their bytes in
//! `update`, but a task asks the store to write them and its outcome comes
//! back as `ExportMsg::FileWritten`.

use signex_i18n::RenderTranslatable;
use std::path::PathBuf;

use iced::Task;

use super::super::super::super::*;
use super::command_file::{CommandFile, MadeFile};
use crate::app::agent::WaitingCommand;
use crate::app::command_export::CommandRoute;
use crate::app::contracts::ExportWriteOutcome;
use crate::app::picked_file::PickedFile;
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

/// What an export write says besides its outcome.
struct ExportNotes {
    success_log: String,
    advisory: Option<ErrorNotice>,
    warnings: Vec<String>,
}

/// Report `write`, which asks the store, as the write of `path`.
fn export_task(
    path: PathBuf,
    notes: ExportNotes,
    write: impl Future<Output = Result<(), String>> + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async move {
            let result = write.await;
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
        Self {
            route: app.admit_command_file(waiting, &path, rule.confine.as_deref()),
            replace: rule.replace,
            path,
        }
    }

    /// The target of a STEP or glTF model, kept in the app's state while
    /// the model is made: a quit waits only for its write.
    pub(crate) fn kept_while_made(mut self) -> Self {
        self.route.set_hold(None);
        self
    }

    /// [`Self::kept_while_made`]'s target, about to be written.
    pub(super) fn held(mut self, app: &Signex) -> Self {
        let hold = app.ui_state.running_exports.hold();
        self.route.set_hold(Some(hold));
        self
    }

    /// Land `bytes` crash-safely; `what` names the deliverable in the
    /// failure text ("PDF", "netlist", "BOM").
    async fn land(self, bytes: Vec<u8>, what: &str) -> Result<(), String> {
        let Self {
            path,
            route,
            replace,
        } = self;
        let written = route.write_file(&path, bytes, replace).await;
        written.map_err(|refusal| refusal.worded(|why| not_written(why, what, &path)))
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

    /// Land the made `bytes`.
    async fn land(self, bytes: Vec<u8>) -> Result<(), String> {
        match self {
            Self::Picked(file) => {
                let path = file.path().to_path_buf();
                let written = file.write(bytes).await;
                written.map_err(|why| not_written(why, "PDF", &path))
            }
            Self::Command(target) => target.land(bytes, "PDF").await,
        }
    }
}

/// A PDF's pages and options, ready to lay out, and its document.
pub(super) struct PdfJob {
    pub(super) ctx: signex_output::ExportContext,
    pub(super) options: signex_output::PdfOptions,
    pub(super) source: PathBuf,
    /// What the write says of the project's fonts (#4410).
    pub(super) fonts: super::ExportFontNotes,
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
        fonts,
    } = job;
    let path = file.path().to_path_buf();
    Task::perform(
        async move {
            let made = crate::io_ports::worker::run_job(move || {
                // The placed images' files are read here, off the UI thread
                // (#1116); a file left out is said, not hidden (#3249).
                let (options, image_warnings) = images.into_options(options);
                build_pdf(&ctx, &options, &fonts).map(|made| MadePdf {
                    warnings: made.warnings.into_iter().chain(image_warnings).collect(),
                    ..made
                })
            });
            let made = made.await.and_then(|made| made);
            let (result, wrote, warnings) = match made {
                Ok(made) => (file.land(made.bytes).await, made.wrote, made.warnings),
                Err(e) => (
                    Err(format!("PDF export failed: {e}")),
                    String::new(),
                    Vec::new(),
                ),
            };
            ExportWriteOutcome {
                success_log: format!("Wrote {} {wrote}", path.display()),
                path,
                result,
                advisory: None,
                warnings,
                preview_source: Some(source),
            }
        },
        |outcome| Message::Export(ExportMsg::FileWritten(Box::new(outcome))),
    )
}

/// A laid out PDF and what its write says besides its outcome.
struct MadePdf {
    bytes: Vec<u8>,
    /// How much it holds, for the line of a written file.
    wrote: String,
    warnings: Vec<String>,
}

fn build_pdf(
    ctx: &signex_output::ExportContext,
    options: &signex_output::PdfOptions,
    fonts: &super::ExportFontNotes,
) -> Result<MadePdf, String> {
    use signex_output::Exporter;
    let output = signex_output::PdfExporter
        .export(ctx, options)
        .map_err(|e| e.to_string())?;
    Ok(MadePdf {
        wrote: format!(
            "({} page(s), {} bytes)",
            output.page_count,
            output.bytes.len(),
        ),
        warnings: super::uncovered_chars_warning(&output.uncovered_chars)
            .into_iter()
            .chain(super::unfinished_notes_warning(output.unfinished_notes))
            .chain(crate::app::images::export::blank_images_warning(
                &output.blank_images,
            ))
            .chain(crate::app::timing::export::broken_timing_warning(
                &output.broken_timing_diagrams,
            ))
            .chain(
                (fonts.warnings(&output.undrawn_fonts)).map(|line| format!("PDF export: {line}")),
            )
            .collect(),
        bytes: output.bytes,
    })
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
    export_task(path.clone(), notes, async move {
        let written = file.write(bytes).await;
        written.map_err(|why| not_written(why, what, &path))
    })
}

fn write_to_command_target(
    app: &mut Signex,
    target: CommandTarget,
    made: MadeFile,
) -> Task<Message> {
    app.begin_project_write(&target.path);
    let MadeFile {
        what,
        bytes,
        success_log,
        warnings,
    } = made;
    let notes = ExportNotes {
        success_log,
        advisory: None,
        warnings,
    };
    export_task(target.path.clone(), notes, target.land(bytes, what))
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
    // Kept whole: the document a refusal names comes at the end of its line.
    crate::diagnostics::log_worded_warning(reason.render_en_us());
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
