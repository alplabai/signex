//! An export that makes several files in one folder: one write under one
//! grant, reported per file like any other export.

use std::path::{Path, PathBuf};

use iced::Task;

use super::command_file::OwedExport;
use super::write::not_written;
use crate::app::contracts::ExportWriteOutcome;
use crate::app::folder_export::{FolderFile, FolderRefusal, FolderTarget};
use crate::app::state::ErrorNotice;
use crate::app::{ExportMsg, Message, Signex};

/// A made file and the Messages line once it is written.
pub(crate) struct ExportedFile {
    pub(crate) file: FolderFile,
    pub(crate) success_log: String,
}

impl Signex {
    /// Write `files` into `target` off the UI thread, refused with a notice
    /// while its project folder is being renamed. `what` names the
    /// deliverable in the failure text.
    pub(crate) fn write_folder_files(
        &mut self,
        target: FolderTarget,
        what: &'static str,
        files: Vec<ExportedFile>,
    ) -> Task<Message> {
        write_folder_files(self, target, what, files)
    }

    /// [`Self::write_folder_files`] for a command, with one file or more:
    /// `owed` is settled last, by the first file that was not written, else
    /// by the last one. The caller has checked the folder is not being
    /// renamed (`refuse_while_project_moves`).
    pub(crate) fn write_owed_folder(
        &mut self,
        owed: OwedExport,
        target: FolderTarget,
        what: &'static str,
        files: Vec<ExportedFile>,
    ) -> Task<Message> {
        write_owed_folder(self, owed, target, what, files)
    }

    /// Write `files` into `target` off the UI thread: what came of each.
    fn land_folder_files(
        &mut self,
        target: FolderTarget,
        what: &'static str,
        files: Vec<ExportedFile>,
    ) -> Task<Vec<ExportWriteOutcome>> {
        let folder = target.folder().to_path_buf();
        let (files, reports): (Vec<FolderFile>, Vec<(PathBuf, String)>) = files
            .into_iter()
            .map(|made| {
                let path = folder.join(&made.file.name);
                (made.file, (path, made.success_log))
            })
            .unzip();
        for (path, _) in &reports {
            self.begin_project_write(path);
        }
        Task::perform(
            async move {
                let written = crate::io_ports::worker::run_job(move || target.write(files))
                    .await
                    .unwrap_or_else(|why| Err(did_not_finish(&folder, why)));
                outcomes(reports, what, &written)
            },
            |outcomes| outcomes,
        )
    }
}

fn write_folder_files(
    app: &mut Signex,
    target: FolderTarget,
    what: &'static str,
    files: Vec<ExportedFile>,
) -> Task<Message> {
    let folder = target.folder();
    if app.refuse_with_notice_while_project_moves(folder, "export to", ErrorNotice::export) {
        return Task::none();
    }
    app.land_folder_files(target, what, files)
        .then(|outcomes| Task::batch(outcomes.into_iter().map(reported)))
}

fn write_owed_folder(
    app: &mut Signex,
    owed: OwedExport,
    target: FolderTarget,
    what: &'static str,
    files: Vec<ExportedFile>,
) -> Task<Message> {
    app.land_folder_files(target, what, files)
        .then(move |mut outcomes| {
            let failed = outcomes.iter().position(|file| file.result.is_err());
            let decisive = failed.or(outcomes.len().checked_sub(1));
            let Some(decisive) = decisive.map(|at| outcomes.remove(at)) else {
                return Task::none();
            };
            Task::batch(outcomes.into_iter().map(reported))
                .chain(Task::done(owed.clone().settled(decisive)))
        })
}

fn reported(outcome: ExportWriteOutcome) -> Task<Message> {
    Task::done(Message::Export(ExportMsg::FileWritten(Box::new(outcome))))
}

fn did_not_finish(folder: &Path, why: String) -> FolderRefusal {
    FolderRefusal {
        at: folder.to_path_buf(),
        why,
        landed: 0,
    }
}

/// What came of each file: the first ones landed, the others were not
/// written for the one reason the export stopped.
fn outcomes(
    reports: Vec<(PathBuf, String)>,
    what: &str,
    written: &Result<(), FolderRefusal>,
) -> Vec<ExportWriteOutcome> {
    reports
        .into_iter()
        .enumerate()
        .map(|(index, (path, success_log))| ExportWriteOutcome {
            result: match written {
                Err(stopped) if index >= stopped.landed => Err(not_written(stopped, what, &path)),
                _ => Ok(()),
            },
            path,
            success_log,
            advisory: None,
            warnings: Vec::new(),
            preview_source: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stopped export never calls a file written that was not, nor the
    /// reverse.
    #[test]
    fn only_the_files_before_the_stop_are_reported_written() {
        let names = ["top.svg", "bottom.svg", "side.svg"];
        let reports = names.map(|name| (PathBuf::from(name), String::new()));
        let stopped = FolderRefusal {
            at: PathBuf::from("bottom.svg"),
            why: "the disk is full".into(),
            landed: 1,
        };

        let outcomes = outcomes(reports.into(), "SVG", &Err(stopped));

        let written = outcomes.iter().map(|file| file.result.is_ok());
        assert_eq!(written.collect::<Vec<_>>(), [true, false, false]);
    }
}
