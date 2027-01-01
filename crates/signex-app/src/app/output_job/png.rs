//! `export_sheet_png`: the pages of a schematic's project as PNG files in a
//! folder, at the resolution asked (300 dpi from a key or the palette).

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, ids};
use signex_types::output_job::DEFAULT_PNG_DPI;

use super::write::{JobReport, build_and_write};
use super::{JobWritten, OutputJobMsg};
use crate::app::agent::WaitingCommand;
use crate::app::command::CommandOutcome;
use crate::app::command::queries::{ReadHold, SettledWork};
use crate::app::folder_export::FolderTarget;
use crate::app::state::reads::ProjectReads;
use crate::app::{Message, Signex};
use crate::io_ports::FolderPick;

impl Signex {
    /// `export_sheet_png` without operands: the folder picker for the pages
    /// of the schematic in view.
    pub(super) fn pick_sheet_png_folder(&mut self) -> Task<Message> {
        pick_sheet_png_folder(self)
    }

    /// The person picked `folder`: the drafts of the sheet's project are
    /// committed, then the pages are drawn at the default resolution.
    pub(super) fn start_picked_sheet_png(
        &mut self,
        source: &Path,
        folder: FolderPick,
    ) -> Task<Message> {
        start_picked_sheet_png(self, source, folder)
    }

    /// Draw the pages of `source`'s scope at `dpi` and write them into
    /// `target` off the UI thread; `waiting` is the call answered then.
    pub(super) fn start_sheet_png(
        &mut self,
        source: &Path,
        target: FolderTarget,
        dpi: u32,
        waiting: Option<WaitingCommand>,
    ) -> Result<Task<Message>, String> {
        start_sheet_png(self, source, target, dpi, waiting)
    }

    pub(super) fn handle_sheet_png_written(&mut self, written: JobWritten) -> Task<Message> {
        handle_sheet_png_written(self, written)
    }

    fn refuse_sheet_png(&mut self, reason: &str) {
        refuse_sheet_png(self, reason)
    }
}

fn pick_sheet_png_folder(app: &mut Signex) -> Task<Message> {
    let Some(source) = app
        .document_state
        .active_path
        .clone()
        .filter(|path| app.document_state.engines.contains_key(path))
    else {
        return Task::none();
    };
    let i18n = &app.ui_state.i18n;
    let mut dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::FILE_DIALOG_EXPORT_SHEET_PNG);
    if let Some(folder) = source.parent() {
        dialog = dialog.set_directory(folder);
    }
    Task::perform(dialog.pick_folder(), move |folder| {
        Message::from(OutputJobMsg::PngFolderPicked { source, folder })
    })
}

fn start_picked_sheet_png(app: &mut Signex, source: &Path, folder: FolderPick) -> Task<Message> {
    let read = (app.document_state).whole_read_of(source, ProjectReads::Sheets);
    let source = source.to_path_buf();
    app.start_settled(read, Box::new(PickedPng { source, folder }))
}

/// The pages of the sheets `source` belongs to, into the folder a person
/// picked. They are read in the step it starts in.
struct PickedPng {
    source: PathBuf,
    folder: FolderPick,
}

impl SettledWork for PickedPng {
    fn start(self: Box<Self>, app: &mut Signex, _hold: ReadHold) -> Task<Message> {
        let Self { source, folder } = *self;
        app.commit_drafts_in_scope_of(Some(&source));
        let target = app.admit_picked_folder(folder);
        match app.start_sheet_png(&source, target, DEFAULT_PNG_DPI, None) {
            Ok(task) => task,
            Err(reason) => {
                app.refuse_sheet_png(&reason);
                Task::none()
            }
        }
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        app.refuse_export(why);
        Task::none()
    }
}

fn start_sheet_png(
    app: &mut Signex,
    source: &Path,
    target: FolderTarget,
    dpi: u32,
    waiting: Option<WaitingCommand>,
) -> Result<Task<Message>, String> {
    let folder = target.folder().to_path_buf();
    let stem = app
        .document_state
        .document_project(source)
        .map(|project| project.path.as_path())
        .unwrap_or(source)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "sheet".to_string());
    app.read_clock();
    let (work, variant) = app.sheet_png_work(source, &format!("{stem}.png"), dpi)?;
    app.refuse_while_project_moves(&folder, "export PNG pages to")
        .map_err(|e| e.to_string())?;
    app.begin_project_write(&folder);
    let mut report = JobReport {
        folder: folder.display().to_string(),
        variant,
        ..JobReport::default()
    };
    Ok(Task::perform(
        build_and_write(target, work),
        move |written| {
            let result = written.map(|(outputs, said)| {
                report.outputs = outputs;
                report.warnings = said;
                report
            });
            Message::from(OutputJobMsg::PngWritten(Box::new(JobWritten {
                target: folder,
                waiting,
                result,
            })))
        },
    ))
}

fn handle_sheet_png_written(app: &mut Signex, written: JobWritten) -> Task<Message> {
    let JobWritten {
        target,
        waiting,
        result,
    } = written;
    app.end_project_write(&target);
    match &result {
        Ok(report) => super::run::log_report("PNG export", report),
        Err(reason) if waiting.is_none() => app.refuse_sheet_png(reason),
        Err(reason) => {
            crate::diagnostics::log_warning(format!("PNG export failed: {reason}"));
        }
    }
    let Some(waiting) = waiting else {
        return Task::none();
    };
    let outcome = match result {
        Ok(report) => CommandOutcome::Answered(
            serde_json::to_value(&report).unwrap_or(serde_json::Value::Null),
        ),
        Err(reason) => super::operands::png_refusal(reason),
    };
    app.finish_written_command(waiting, &target, move |_| outcome)
}

fn refuse_sheet_png(app: &mut Signex, reason: &str) {
    app.refuse_export(
        Translatable::new(ids::NOTICE_SHEET_PNG_FAILED).arg("error", reason.to_string()),
    );
}
