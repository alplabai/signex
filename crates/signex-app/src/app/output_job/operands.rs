//! `run_output_job path=<job.snxout> [name=<output>]` and
//! `export_sheet_png document=<sheet> path=<folder> [dpi=<n>]` from their
//! operands (#1299): a CLI or an agent names the job or the sheet and the
//! folder, and is answered with what was written.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, ids};
use signex_types::output_job::{OUTPUT_JOB_EXTENSION, RunTrigger};

use crate::app::command::queries::{Writes, export_settled};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document_ids::DocumentKind;
use crate::app::state::commands::job_edits::parse_dpi;
use crate::app::state::reads::ProjectReads;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

type Ran = (CommandOutcome, Task<Message>);

/// A refusal of a run of `job`, with the reason in English.
pub(super) fn job_refusal(job: &Path, reason: impl Into<String>) -> CommandOutcome {
    let reason: String = reason.into();
    CommandOutcome::Disabled {
        reason: Translatable::new(ids::NOTICE_OUTPUT_JOB_FAILED)
            .arg("job", job.display().to_string())
            .arg("reason", reason),
    }
}

/// A refusal of a PNG export, with the reason in English.
pub(super) fn png_refusal(reason: impl Into<String>) -> CommandOutcome {
    let reason: String = reason.into();
    CommandOutcome::Disabled {
        reason: Translatable::new(ids::NOTICE_SHEET_PNG_FAILED).arg("error", reason),
    }
}

pub(super) fn path_operand(args: &CommandArgs) -> Option<PathBuf> {
    match args.operand("path") {
        Some(OperandValue::Path(path)) => Some(PathBuf::from(path)),
        _ => None,
    }
}

pub(super) fn text_operand<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// Whether `path` names an Export Job file (`.snxout`, any case).
pub(super) fn is_job_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(OUTPUT_JOB_EXTENSION))
}

/// `Err` unless `path` names an Export Job file.
pub(super) fn check_job_file(path: &Path) -> Result<(), String> {
    match is_job_file(path) {
        true => Ok(()),
        false => Err(format!(
            "{} is not an Export Job (.snxout) file",
            path.display()
        )),
    }
}

/// `run_output_job path=<job> [name=<output>] [profile=<profile>]
/// [selected=<bool>]`: checked now, answered once the job file is read and
/// its run has ended ([`CommandOutcome::Deferred`]). A profile's Validate
/// that would ask stops the run instead: a command has no person to ask.
pub(crate) fn run_output_job(app: &mut Signex, args: &CommandArgs) -> Ran {
    let Some(job) = path_operand(args) else {
        return (
            job_refusal(Path::new(""), "needs the operand `path`"),
            Task::none(),
        );
    };
    if let Err(reason) = app.check_output_job_start(&job) {
        return (job_refusal(&job, reason), Task::none());
    }
    let command = match AppCommandId::new("run_output_job") {
        Ok(command) => command,
        Err(reason) => return (job_refusal(&job, reason), Task::none()),
    };
    let ask = super::run::RunAsk {
        profile: text_operand(args, "profile").map(str::to_string),
        only: text_operand(args, "name").map(str::to_string),
        selected: matches!(args.operand("selected"), Some(OperandValue::Bool(true))),
        trigger: Some(RunTrigger::Command),
        ..super::run::RunAsk::default()
    };
    // What the canvas shows is what is written: the project's pending
    // drafts are committed first, as `export_schematic_pdf` does (#3247).
    if let Ok(scope) = app.output_job_scope(&job) {
        app.commit_drafts_in_scope_of(Some(&scope.source));
    }
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let task = super::run::read_job(super::run::JobAsked {
        from: super::pipeline::JobFrom::file_now(app, &job),
        job,
        ask,
        asked_by: app.command_subject(),
        waiting: Some(waiting),
        hold: None,
    });
    (CommandOutcome::Deferred { ticket }, task)
}

/// `export_sheet_png document=<sheet> path=<folder> [dpi=<n>]`: the pages
/// of the sheet's project (or the open loose sheets) as PNG files in the
/// folder, drawn and written off the UI thread, then answered with the
/// files ([`CommandOutcome::Deferred`]). A folder no export writes into
/// ([`Signex::refuse_command_export_folder`]) is refused before anything is
/// made. While the project changes under a branch switch it waits first
/// (#4445).
pub(crate) fn export_sheet_png(app: &mut Signex, args: &CommandArgs) -> Ran {
    let reads = (ProjectReads::Sheets, Writes::AtOnce);
    export_settled(app, "export_sheet_png", args, reads, sheet_png_of)
}

fn sheet_png_of(app: &mut Signex, args: &CommandArgs) -> Ran {
    let refused = |reason: String| (png_refusal(reason), Task::none());
    let source = match app.named_png_sheet(args) {
        Ok(source) => source,
        Err(reason) => return refused(reason),
    };
    let Some(folder) = path_operand(args) else {
        return refused("needs the operand `path`".to_string());
    };
    if let Err(reason) = app.refuse_command_export_folder(&folder) {
        return (CommandOutcome::Disabled { reason }, Task::none());
    }
    let dpi = match parse_dpi(text_operand(args, "dpi")) {
        Ok(dpi) => dpi,
        Err(reason) => return refused(reason),
    };
    let command = match AppCommandId::new("export_sheet_png") {
        Ok(command) => command,
        Err(reason) => return refused(reason),
    };
    app.commit_drafts_in_scope_of(Some(&source));
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let target = app.admit_command_folder(&waiting, folder, None);
    match app.start_sheet_png(&source, target, dpi, Some(waiting)) {
        Ok(task) => (CommandOutcome::Deferred { ticket }, task),
        Err(reason) => refused(reason),
    }
}

impl Signex {
    /// The open schematic `document` names.
    fn named_png_sheet(&self, args: &CommandArgs) -> Result<PathBuf, String> {
        named_png_sheet(self, args)
    }

    /// Why a run of `job` cannot start now: not an Export Job file, not in
    /// an open project's folder with an open schematic, or in a project
    /// whose folder is being renamed.
    pub(super) fn check_output_job_start(&self, job: &Path) -> Result<(), String> {
        check_output_job_start(self, job)
    }
}

fn named_png_sheet(app: &Signex, args: &CommandArgs) -> Result<PathBuf, String> {
    let Some(OperandValue::Document(named)) = args.operand("document") else {
        return Err("needs the operand `document`".to_string());
    };
    let entry = app.resolve_document_target(named)?;
    if entry.kind != DocumentKind::Schematic {
        return Err(format!(
            "{} is a {}, not a schematic",
            entry.name,
            entry.kind.as_str()
        ));
    }
    let path = entry
        .path
        .ok_or_else(|| format!("{} has no file", entry.name))?;
    if !app.document_state.engines.contains_key(&path) {
        return Err(format!("{} is not open: open it first", entry.name));
    }
    Ok(path)
}

fn check_output_job_start(app: &Signex, job: &Path) -> Result<(), String> {
    if !is_job_file(job) {
        return Err(format!(
            "{} is not an Export Job (.snxout) file",
            job.display()
        ));
    }
    app.output_job_scope(job)?;
    app.refuse_while_project_moves(job, "run the Export Job")
        .map_err(|e| e.to_string())
}
