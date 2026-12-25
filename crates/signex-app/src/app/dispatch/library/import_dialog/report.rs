//! The loss report's actions (mockup row 211, "Done: loss report", #3121):
//! Save report… copies the library's `import-report.md` to a file the user
//! picks, Open report opens it in the system viewer, Open in Library
//! Browser opens the library. The Library Browser's library menu opens the
//! same view on a library's stored `import-report.json`. Every read, copy
//! and launch runs on a worker.

use std::path::{Path, PathBuf};

use super::*;
use crate::library::import_dialog::result::ReportNote;
use crate::library_import::ImportReport;
use crate::library_import::report::{MAX_REPORT_BYTES, REPORT_MD, read_stored_report};

impl Signex {
    /// Save report…: ask where; nothing is written until a file is picked.
    pub(super) fn pick_import_report_target(&mut self) -> Task<Message> {
        pick_import_report_target(self)
    }

    /// Copy the readable report to `target` on a worker, under the picked
    /// file's grant; a failed copy leaves `target` as it was.
    pub(super) fn save_import_report(
        &mut self,
        target: Option<crate::io_ports::SavePick>,
    ) -> Task<Message> {
        save_import_report(self, target)
    }

    pub(super) fn import_report_saved(
        &mut self,
        saved: Result<PathBuf, (PathBuf, String)>,
    ) -> Task<Message> {
        import_report_saved(self, saved)
    }

    /// Open report: the readable report in the system viewer.
    pub(super) fn open_import_report(&mut self) -> Task<Message> {
        open_import_report(self)
    }

    pub(super) fn import_report_opened(&mut self, opened: Result<(), String>) -> Task<Message> {
        import_report_opened(self, opened)
    }

    /// Open in Library Browser: the dialog closes and the library's
    /// browser tab opens.
    pub(super) fn open_imported_library(&mut self) -> Task<Message> {
        open_imported_library(self)
    }

    /// View import report in the Library Browser's library menu: read the
    /// library's stored report on a worker. An open dialog stays as it is,
    /// as File ▸ Import ▸ Library… leaves it.
    pub(super) fn read_stored_import_report(&mut self, file: PathBuf) -> Task<Message> {
        read_stored_import_report(self, file)
    }

    /// The stored report was read: the dialog opens on it, or on why it
    /// could not be read.
    pub(super) fn stored_import_report_read(
        &mut self,
        library_file: PathBuf,
        report: Result<Box<ImportReport>, String>,
    ) -> Task<Message> {
        stored_import_report_read(self, library_file, report)
    }
}

fn pick_import_report_target(app: &mut Signex) -> Task<Message> {
    let Some(result) = app
        .library
        .import_dialog
        .as_deref()
        .and_then(|d| d.finished())
    else {
        return Task::none();
    };
    let name = format!("{}-{REPORT_MD}", result.library_name());
    let picker = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(
            &app.ui_state.i18n,
            ids::LIBRARY_IMPORT_DIALOG_SAVE_REPORT_TITLE,
        )
        .set_file_name(name);
    Task::perform(picker.save_file(), |target| {
        dialog_message(ImportDialogMsg::ReportSavePicked(target))
    })
}

fn save_import_report(
    app: &mut Signex,
    target: Option<crate::io_ports::SavePick>,
) -> Task<Message> {
    let Some(target) = target else {
        return Task::none();
    };
    let Some(dir) = app
        .library
        .import_dialog
        .as_deref()
        .and_then(|d| d.finished())
        .map(|r| r.library_dir.clone())
    else {
        return Task::none();
    };
    let file = app.admit_picked_file(&target);
    let target = target.into_path();
    Task::perform(
        async move {
            let saved = crate::io_ports::worker::run_job(move || {
                readable_report(&dir).and_then(|report| file.write(&report))
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
            match saved {
                Ok(()) => Ok(target),
                Err(why) => Err((target, why)),
            }
        },
        |saved| dialog_message(ImportDialogMsg::ReportSaved(saved)),
    )
}

/// Blocking: the stored readable report of `library_dir`, whole.
fn readable_report(library_dir: &Path) -> Result<Vec<u8>, String> {
    use crate::app::state::untrusted_file::UntrustedRead;
    use crate::io_ports::{LocalRegularFiles, RegularFileRead};
    let disk: &dyn RegularFileRead = &LocalRegularFiles;
    disk.read_capped(&library_dir.join(REPORT_MD), MAX_REPORT_BYTES)
        .map_err(|error| match error {
            UntrustedRead::Io(error) => error.to_string(),
            UntrustedRead::NotARegularFile => "not a regular file".to_string(),
            UntrustedRead::TooLarge { .. } => format!("larger than {MAX_REPORT_BYTES} bytes"),
        })
}

fn import_report_saved(
    app: &mut Signex,
    saved: Result<PathBuf, (PathBuf, String)>,
) -> Task<Message> {
    let note = match saved {
        Ok(path) => ReportNote::Saved(path),
        Err((path, why)) => {
            log::warn!(
                "Library import: report not saved to {}: {why}",
                path.display()
            );
            ReportNote::Failed(
                Translatable::new(ids::LIBRARY_IMPORT_DIALOG_REPORT_SAVE_FAILED)
                    .arg("path", path.display().to_string())
                    .arg("error", why),
            )
        }
    };
    app.edit_import_dialog(|d| d.report_note = Some(note))
}

fn open_import_report(app: &mut Signex) -> Task<Message> {
    let Some(md) = app
        .library
        .import_dialog
        .as_deref()
        .and_then(|d| d.finished())
        .map(|r| r.report_md())
    else {
        return Task::none();
    };
    let opener = app.ui_state.io.opener;
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || opener.view(&md).map_err(|e| e.to_string()))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
        },
        |opened| dialog_message(ImportDialogMsg::ReportOpened(opened)),
    )
}

fn import_report_opened(app: &mut Signex, opened: Result<(), String>) -> Task<Message> {
    let Err(why) = opened else {
        return Task::none();
    };
    app.edit_import_dialog(|d| {
        let path = d.finished().map(|r| r.report_md()).unwrap_or_default();
        log::warn!("Library import: could not open {}: {why}", path.display());
        d.report_note = Some(ReportNote::Failed(
            Translatable::new(ids::LIBRARY_IMPORT_DIALOG_REPORT_OPEN_FAILED)
                .arg("path", path.display().to_string())
                .arg("error", why),
        ));
    })
}

fn open_imported_library(app: &mut Signex) -> Task<Message> {
    let file = app
        .library
        .import_dialog
        .as_deref()
        .and_then(|d| d.finished())
        .and_then(|r| r.library_file.clone());
    let Some(file) = file.filter(|f| app.library.library_at(f).is_some()) else {
        return Task::none();
    };
    app.library.import_dialog = None;
    Task::done(Message::Library(LibraryMessage::OpenLibraryBrowser(file)))
}

fn read_stored_import_report(app: &mut Signex, file: PathBuf) -> Task<Message> {
    app.library.import_menu = None;
    if app.library.import_dialog.is_some() {
        return Task::none();
    }
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
    Task::perform(
        async move {
            let read = crate::io_ports::worker::run_job(move || read_stored_report(&dir))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            (file, read)
        },
        |(library_file, read)| {
            dialog_message(ImportDialogMsg::StoredReportRead {
                library_file,
                report: read.map(Box::new),
            })
        },
    )
}

fn stored_import_report_read(
    app: &mut Signex,
    library_file: PathBuf,
    report: Result<Box<ImportReport>, String>,
) -> Task<Message> {
    if app.library.import_dialog.is_some() {
        return Task::none();
    }
    let result = ImportResult::stored(library_file, report.map(|r| *r));
    app.library.import_dialog = Some(Box::new(ImportDialogState::for_stored_report(result)));
    Task::none()
}
