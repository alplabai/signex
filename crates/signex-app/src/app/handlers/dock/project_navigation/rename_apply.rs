//! Completion of a file or project rename (#859): the worker moved the file
//! (or failed), and this re-keys everything that knew the old path in one
//! `update`, so no state ever points at a path that does not exist.
//!
//! A project closed, a tab closed or a document edited while the worker ran
//! is handled by keying on what is open *now*: tabs, engines and dirty markers
//! are moved by path, so edits travel with the document; the project record
//! is found by id, and a project that is gone is reported instead of guessed.

use super::*;
use crate::app::path_ops::{
    FileRenameDone, FileRenameKind, FileRenameRequest, ParentSheets, ReferencePlan, RenameIoError,
};
use crate::app::project_entry_disk::{EntryPatch, repoint_entries};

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

    fn owner_index(&self, request: &FileRenameRequest) -> Option<usize> {
        owner_index(self, request)
    }

    /// The file moved but its project was closed meanwhile, so the project
    /// record and the parent-sheet references cannot be updated.
    fn warn_project_closed_during_rename(&self, request: &FileRenameRequest) {
        warn_project_closed_during_rename(self, request)
    }

    fn apply_document_rename(
        &mut self,
        request: &FileRenameRequest,
        plan: &ReferencePlan,
        parents: ParentSheets,
        parent_disk: &crate::app::parent_reference_disk::ParentDiskOutcomes,
        patch: EntryPatch,
    ) {
        let new_name = request.new_name.as_str();
        let owner_idx = self.owner_index(request);
        if request.owner.is_some() && owner_idx.is_none() {
            self.warn_project_closed_during_rename(request);
        }
        // Update in-memory project data (page list + schematic root);
        // parent-sheet references are re-pointed through the engine
        // below. The worker already re-pointed the saved `.snxprj` entry
        // (#1821), so the move and the project commit together; only when
        // the saved project had nothing to patch is the in-memory change
        // left dirty for the user to save.
        // Mutate the *owning* project's data, not the active project:
        // renaming a sheet of project B while project A is active should
        // still touch B. (#54)
        if let Some(idx) = owner_idx
            && let Some(loaded) = self.document_state.projects.get_mut(idx)
        {
            let (dir, fold) = (loaded.dir().to_path_buf(), loaded.case_fold);
            let repointed = repoint_entries(&mut loaded.data, &dir, &request.from, new_name, fold);
            // The sheet's custom prefix (#3458) follows it to its new key.
            let prefix_moved = crate::app::handlers::erc::rekey_sheet_prefix(
                &mut loaded.data,
                &dir,
                fold,
                &request.from,
                &request.to,
            );
            let project_file = loaded.path.clone();
            self.report_entry_patch(request, &project_file, repointed, patch);
            if prefix_moved {
                // The saved project file was patched for the page list only:
                // the re-keyed prefix is unsaved until the project is saved.
                self.document_state.mark_document_dirty(&project_file);
                crate::diagnostics::log_info(format!(
                    "The sheet prefix of {} now follows its new name; save the project to keep it.",
                    request.to.display()
                ));
            }
        }

        // Update any open tabs + engine-map keys that pointed at the
        // old path. Do this before `refresh_panel_ctx` so the tree
        // rebuild sees the new filenames.
        self.rekey_document(&request.from, &request.to);

        self.commit_written_parents(
            parent_disk,
            &format!(
                "Re-point sheet reference to {}",
                request
                    .to
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            ),
            &request.asked_by,
        );
        if owner_idx.is_none() {
            // The project closed meanwhile, but the saved parents already name
            // the new file and a sheet another open project reaches may still
            // hold an engine with the old name: follow on disk's side so
            // memory equals disk and a later save cannot write the old name back.
            let written = ReferencePlan {
                rewrites: plan
                    .rewrites
                    .iter()
                    .filter(|r| parent_disk.get(&r.parent).is_some_and(|d| d.is_written()))
                    .cloned()
                    .collect(),
                ..Default::default()
            };
            self.apply_reference_rewrites(&written, parents, parent_disk);
            return;
        }
        let outcome = self.apply_reference_rewrites(plan, parents, parent_disk);
        if !outcome.is_clean() {
            self.document_view.error_notice = Some(crate::app::state::ErrorNotice::rename(
                super::sheet_references::rename_incomplete_detail(
                    &outcome.failed,
                    &outcome.unchecked,
                ),
            ));
        }
    }

    /// Tell the user what the rename wrote. A change the saved project did
    /// not take (a project never saved, or one that does not list the file)
    /// dirties the project so a save keeps it; a rename that touched no entry
    /// (a footprint, say) leaves the project file as it was.
    fn report_entry_patch(
        &mut self,
        request: &FileRenameRequest,
        project_file: &std::path::Path,
        repointed: bool,
        patch: EntryPatch,
    ) {
        report_entry_patch(self, request, project_file, repointed, patch)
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
    app.document_state.pending_path_ops.finish(request.id);
    let patch = match result {
        Ok(patch) => patch,
        Err(error) => {
            app.report_file_rename_failure(&request, &error);
            return iced::Task::none();
        }
    };
    // The file moved on disk: a background read of it is out of date.
    app.document_state.note_document_written_behind_engines();
    match &request.kind {
        FileRenameKind::Document(plan) => {
            app.apply_document_rename(&request, plan, parents, &parent_disk, patch)
        }
    }
    if app.dialog_targets(&request.from) {
        app.ui_state.rename_dialog = None;
    }
    app.refresh_panel_ctx();
    app.autosave_flush_moves()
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

fn owner_index(app: &Signex, request: &FileRenameRequest) -> Option<usize> {
    let id = request.owner?;
    app.document_state.projects.iter().position(|p| p.id == id)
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
    project_file: &std::path::Path,
    repointed: bool,
    patch: EntryPatch,
) {
    let leaf = |p: &std::path::Path| {
        p.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    let (old, new) = (leaf(&request.from), leaf(&request.to));
    if let EntryPatch::Patched(bytes, read) = patch {
        app.document_state
            .note_project_patched(project_file, &bytes, read);
        let other_edits = app.document_state.is_document_dirty(project_file);
        crate::diagnostics::log_info(format!(
            "Renamed {old} to {new}; the saved project file now lists the new name{}.",
            if other_edits {
                " (its other unsaved changes were not written)"
            } else {
                ""
            }
        ));
        app.commit_bytes_to_project_git(
            project_file,
            &format!("Rename sheet {old} to {new}"),
            crate::app::state::CommitBytes {
                bytes,
                sequence: 0,
                asked_by: Some(request.asked_by.clone()),
            },
        );
    } else if repointed {
        app.document_state.mark_document_dirty(project_file);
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
