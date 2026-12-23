//! An export that makes several files in one folder: one write under one
//! grant, reported per file like any other export.

use std::path::{Path, PathBuf};

use iced::Task;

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
        let folder = target.folder().to_path_buf();
        if self.refuse_with_notice_while_project_moves(&folder, "export to", ErrorNotice::export) {
            return Task::none();
        }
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
        .then(|outcomes| {
            Task::batch(outcomes.into_iter().map(|outcome| {
                Task::done(Message::Export(ExportMsg::FileWritten(Box::new(outcome))))
            }))
        })
    }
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
