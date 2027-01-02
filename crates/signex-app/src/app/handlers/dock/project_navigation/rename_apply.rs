//! Completion of a file or project rename (#859): the worker moved the file
//! (or failed), and this re-keys everything that knew the old path in one
//! `update`, so no state ever points at a path that does not exist.
//!
//! A project closed, a tab closed or a document edited while the worker ran
//! is handled by keying on what is open *now*: tabs, engines and dirty markers
//! are moved by path, so edits travel with the document; the project record
//! is found by id, and a project that is gone is reported instead of guessed.

use super::*;
use crate::app::parent_reference_disk::ParentDiskOutcomes;
use crate::app::path_ops::{
    FileRenameDone, FileRenameKind, FileRenameRequest, ParentSheets, RenameIoError,
};
use crate::app::project_entry_disk::EntryPatch;
use crate::app::state::RenamedFile;
use crate::app::state::file_rename::{ParentsFollow, RenameLanded};

impl Signex {
    pub(crate) fn handle_file_renamed(&mut self, done: FileRenameDone) -> iced::Task<Message> {
        handle_file_renamed(self, done)
    }

    /// Does the open rename dialog still name `path`? It may have been closed
    /// or reopened for another file while the worker ran.
    pub(super) fn dialog_targets(&self, path: &std::path::Path) -> bool {
        dialog_targets(self, path)
    }

    /// The move did not happen: nothing in memory changed. The dialog shows
    /// the reason when it is still open for this file; the Messages panel
    /// always gets it, reason first.
    fn report_file_rename_failure(&mut self, request: &FileRenameRequest, error: &RenameIoError) {
        report_file_rename_failure(self, request, error)
    }

    /// The file moved but its project was closed meanwhile, so the project
    /// record and the parent-sheet references cannot be updated.
    fn warn_project_closed_during_rename(&self, request: &FileRenameRequest) {
        warn_project_closed_during_rename(self, request)
    }

    /// Tell the user what the rename wrote, or what a save of the project
    /// still has to (a project never saved, or one that does not list the
    /// file). A rename that touched no entry (a footprint, say) says nothing.
    fn report_entry_patch(
        &mut self,
        request: &FileRenameRequest,
        renamed: &RenamedFile,
        patch: EntryPatch,
    ) {
        report_entry_patch(self, request, renamed, patch)
    }

    /// Carry the remembered PDF page setup (and an open preview's source)
    /// over to the document's new path.
    pub(crate) fn rekey_page_setup(
        &mut self,
        old_path: &std::path::Path,
        new_path: &std::path::Path,
    ) {
        rekey_page_setup(self, old_path, new_path)
    }

    /// Point undocked-tab windows at the renamed path so the window keeps
    /// rendering its sheet instead of going blank.
    pub(crate) fn rekey_undocked_windows(
        &mut self,
        old_path: &std::path::Path,
        new_path: &std::path::Path,
    ) {
        rekey_undocked_windows(self, old_path, new_path)
    }
}

fn handle_file_renamed(app: &mut Signex, done: FileRenameDone) -> iced::Task<Message> {
    let FileRenameDone {
        request,
        result,
        parents,
        parent_disk,
    } = done;
    let landed = match (app.document_state).rename_landed(&request, result, &parent_disk) {
        Ok(landed) => landed,
        Err(error) => {
            app.report_file_rename_failure(&request, &error);
            return iced::Task::none();
        }
    };
    follow_document_rename(app, &request, landed, parents, &parent_disk);
    if app.dialog_targets(&request.from) {
        app.ui_state.rename_dialog = None;
    }
    app.refresh_panel_ctx();
    app.autosave_flush_moves()
}

/// The project lists the new name: say so, then move the open documents and
/// the sheets that place the file to it.
fn follow_document_rename(
    app: &mut Signex,
    request: &FileRenameRequest,
    landed: RenameLanded,
    parents: ParentSheets,
    parent_disk: &ParentDiskOutcomes,
) {
    let was_closed = matches!(
        landed.parents,
        ParentsFollow::Written {
            was_closed: true,
            ..
        }
    );
    if was_closed {
        app.warn_project_closed_during_rename(request);
    }
    if let Some(renamed) = landed.renamed {
        app.report_entry_patch(request, &renamed, landed.patch);
        if renamed.moved_prefix {
            crate::diagnostics::log_info(format!(
                "The sheet prefix of {} now follows its new name; save the project to keep it.",
                request.to.display()
            ));
        }
    }
    // Before `refresh_panel_ctx`, so the tree rebuild sees the new names.
    app.rekey_document(&request.from, &request.to);
    let new_name =
        (request.to.file_name()).map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    app.commit_written_parents(
        parent_disk,
        &format!("Re-point sheet reference to {new_name}"),
        &request.asked_by,
    );
    let plan = match landed.parents {
        ParentsFollow::All(plan) => plan,
        ParentsFollow::Written { plan, .. } => {
            app.apply_reference_rewrites(&plan, parents, parent_disk);
            return;
        }
    };
    let outcome = app.apply_reference_rewrites(&plan, parents, parent_disk);
    if !outcome.is_clean() {
        let detail =
            super::sheet_references::rename_incomplete_detail(&outcome.failed, &outcome.unchecked);
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::rename(detail));
    }
}

fn dialog_targets(app: &Signex, path: &std::path::Path) -> bool {
    app.ui_state
        .rename_dialog
        .as_ref()
        .is_some_and(|d| d.target_path == path)
}

fn report_file_rename_failure(
    app: &mut Signex,
    request: &FileRenameRequest,
    error: &RenameIoError,
) {
    let (shown, reason) = match (error, &request.kind) {
        (RenameIoError::TargetExists, FileRenameKind::Document(_)) => (
            "A file with that name already exists.".to_string(),
            "A file with that name already exists".to_string(),
        ),
        (RenameIoError::Linked | RenameIoError::ChangedOutside(_), _) => (
            format!("Rename cancelled: {error}. Nothing was changed."),
            format!("Rename cancelled: {error}. Nothing was changed"),
        ),
        (RenameIoError::Os(e), _) => (format!("Rename failed: {e}"), format!("Rename failed: {e}")),
        (RenameIoError::ProjectNotPatched { reason, moved_back }, _) => {
            let shown = match moved_back {
                Ok(()) => format!("Rename cancelled: {reason}. Nothing was changed."),
                Err(back) => format!(
                    "Rename failed: {reason}, and the file could not be moved back ({back}). \
                         It is now at {} while the project still lists {}. Move it back by hand.",
                    request.to.display(),
                    request.from.display()
                ),
            };
            (shown.clone(), shown)
        }
    };
    let name = request
        .from
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    crate::diagnostics::log_error("Rename failed", &anyhow::anyhow!("{reason} ({name})"));
    if app.dialog_targets(&request.from) {
        app.set_rename_error(&shown);
    } else {
        // The Rename dialog shows the same text (#2059).
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::rename_failed(
            crate::app::state::untranslated(shown),
        ));
    }
}

fn warn_project_closed_during_rename(_app: &Signex, request: &FileRenameRequest) {
    let name = |p: &std::path::Path| {
        p.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    crate::diagnostics::log_warning(format!(
        "Its project was closed while {} was renamed to {}; open documents follow the \
             new name, but sheets that reference it were not updated.",
        name(&request.from),
        name(&request.to)
    ));
}

fn report_entry_patch(
    app: &mut Signex,
    request: &FileRenameRequest,
    renamed: &RenamedFile,
    patch: EntryPatch,
) {
    let old =
        (request.from.file_name()).map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let new = request.new_name.as_str();
    if let EntryPatch::Patched(bytes, _) = patch {
        crate::diagnostics::log_info(format!(
            "Renamed {old} to {new}; the saved project file now lists the new name{}.",
            if renamed.has_other_edits {
                " (its other unsaved changes were not written)"
            } else {
                ""
            }
        ));
        app.commit_bytes_to_project_git(
            &renamed.project_file,
            &format!("Rename sheet {old} to {new}"),
            crate::app::state::CommitBytes {
                bytes,
                sequence: 0,
                asked_by: Some(request.asked_by.clone()),
            },
        );
    } else if renamed.is_listed {
        let why = match &patch {
            EntryPatch::NoProjectFile => "the project has not been saved yet",
            EntryPatch::Unreadable(_) => "the saved project file could not be read",
            _ => "the saved project file does not list it",
        };
        crate::diagnostics::log_warning(format!(
            "Save the project to keep the new name of {old} (renamed to {new}); {why}."
        ));
    }
}

fn rekey_page_setup(app: &mut Signex, old_path: &std::path::Path, new_path: &std::path::Path) {
    crate::app::state::rekey_page_setup(
        &mut app.document_view.page_setup_memory,
        app.document_view.preview.as_mut(),
        old_path,
        new_path,
    );
}

fn rekey_undocked_windows(
    app: &mut Signex,
    old_path: &std::path::Path,
    new_path: &std::path::Path,
) {
    // A part on the cursor follows its sheet to the new path.
    if let Some(session) = app.interaction_state.placement.as_mut()
        && session.target_sheet == old_path
    {
        session.target_sheet = new_path.to_path_buf();
    }
    for kind in app.ui_state.windows.values_mut() {
        if let crate::app::state::WindowKind::UndockedTab { path, .. } = kind
            && path == old_path
        {
            *path = new_path.to_path_buf();
        }
    }
}
