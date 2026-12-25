//! Remove-from-project / delete-file flow for the project-navigation dock.
//!
//! The delete itself runs on a worker (#859, `path_op_jobs::DeleteJob`); the
//! completion forgets the documents of what it removed. While it runs the path
//! is registered in `pending_path_ops`.

use super::*;
use crate::app::path_op_jobs::{DeleteJob, run_blocking};
use crate::app::path_ops::{DeleteDone, DeleteIo, DeleteRequest, PathOpKind};
use crate::app::project_entry_disk::{EntryPatch, remove_entries};
use crate::app::state::scope::{CaseFold, path_is_under, path_key_with};
use crate::io_ports::BinRefusal;
use signex_i18n::RenderTranslatable;

#[cfg(test)]
#[path = "remove_choice_tests.rs"]
mod choice_tests;

impl Signex {
    pub(super) fn open_remove_dialog(&mut self, tree_path: Vec<usize>) {
        open_remove_dialog(self, tree_path)
    }

    /// Open the Remove dialog for the library `row` names (#742).
    pub(super) fn open_library_remove_dialog(&mut self, row: crate::app::LibraryRowRef) {
        open_library_remove_dialog(self, row)
    }

    /// Refuse a Remove the sheet hierarchy makes unsafe (#1618): excluding a
    /// sheet that is not a `.snxprj` page does nothing yet would discard its
    /// unsaved edits, and deleting a file other sheets place leaves their
    /// symbols dangling. Said in the Messages panel and a notice.
    pub(super) fn refuse_remove(
        &mut self,
        state: &crate::app::RemoveDialogState,
        choice: crate::app::RemoveChoice,
    ) -> bool {
        use crate::app::RemoveChoice;
        use crate::app::state::ErrorNotice;
        // A read-only project's file list cannot change: nothing is excluded,
        // moved or deleted (#2904).
        if self.refuse_remove_in_read_only_project(state, choice == RemoveChoice::DeleteFile) {
            self.refresh_panel_ctx();
            return true;
        }
        // No writes into a library open read-only for want of its Git
        // history (mockup row 138): deleting its files is one.
        if matches!(choice, RemoveChoice::DeleteFile)
            && let Some(library) = self
                .library
                .history_missing_library_touching(&state.target_path)
        {
            crate::diagnostics::log_warning(format!(
                "[remove] refused: {library} is open read-only without its Git history"
            ));
            self.document_view.error_notice = Some(ErrorNotice::history_missing(&library));
            self.refresh_panel_ctx();
            return true;
        }
        let blockers = self.remove_blockers(state);
        use signex_i18n::{Translatable, ids};
        let (notice, why): (fn(Translatable) -> ErrorNotice, Translatable) = match choice {
            RemoveChoice::ExcludeFromProject if blockers.unlisted => (
                ErrorNotice::exclude_refused,
                Translatable::new(ids::NOTICE_EXCLUDE_NOT_A_PAGE),
            ),
            RemoveChoice::DeleteFile if !blockers.other_parents.is_empty() => (
                ErrorNotice::delete,
                Translatable::new(ids::NOTICE_DELETE_PLACED_ELSEWHERE)
                    .arg("parents", blockers.parent_names()),
            ),
            RemoveChoice::DeleteFile
                if blockers.unknown.is_some() && !state.target_path.is_dir() =>
            {
                (
                    ErrorNotice::delete,
                    Translatable::new(ids::NOTICE_DELETE_PLACEMENT_UNKNOWN)
                        .arg("reason", blockers.unknown.as_deref().unwrap_or_default()),
                )
            }
            _ => return false,
        };
        let why = why.arg("name", state.display_name.as_str());
        crate::diagnostics::log_warning(why.render_en_us());
        self.document_view.error_notice = Some(notice(why));
        // Into the Messages panel snapshot now, whichever path asked.
        self.refresh_panel_ctx();
        true
    }

    /// Folder holding the `.snxprj` that owns the tree row at `tree_path`.
    fn project_root_for_tree_path(&self, tree_path: &[usize]) -> Option<std::path::PathBuf> {
        project_root_for_tree_path(self, tree_path)
    }

    /// Is the tree row's target a Shared / Global library entry?
    fn is_shared_library_target(&self, tree_path: &[usize], target: &std::path::Path) -> bool {
        is_shared_library_target(self, tree_path, target)
    }

    /// Kind-aware outside check: a Shared / Global library entry is outside
    /// the project whatever its path says; otherwise fall back to path
    /// containment (#139).
    fn is_outside_project_target(&self, tree_path: &[usize], target: &std::path::Path) -> bool {
        is_outside_project_target(self, tree_path, target)
    }

    /// Start deleting the dialog's target from disk. The worker deletes it
    /// only if it is provably inside the owning project's folder (#139); a
    /// Shared / Global library lives outside it and belongs to other
    /// projects too, so a refusal is surfaced to the user rather than only
    /// logged. This holds even when the dialog state's `is_outside_project`
    /// is wrong.
    ///
    /// Nothing is touched here: the checks that stat or canonicalise the path
    /// run on the worker, and [`Self::handle_path_deleted`] forgets the
    /// documents once it reports back.
    fn begin_delete(
        &mut self,
        state: &crate::app::RemoveDialogState,
        fold: CaseFold,
    ) -> iced::Task<Message> {
        begin_delete(self, state, fold)
    }

    /// The delete worker finished. A file that is gone (or was never there)
    /// takes every document held for it with it, and its project entry goes
    /// too; a failure keeps the entry, since pruning it would hide a file that
    /// is still on disk, and says why. A refusal (shared library, outside the
    /// project) removes the entry only.
    pub(crate) fn handle_path_deleted(&mut self, done: DeleteDone) -> iced::Task<Message> {
        handle_path_deleted(self, done)
    }

    /// Close the tabs of the file being removed. A delete also closes tabs
    /// of anything under it (a `.snxlib` directory's editors); an exclude
    /// only closes the file's own tabs.
    pub(super) fn close_tabs_of_removed(
        &mut self,
        target: &std::path::Path,
        include_descendants: bool,
        fold: CaseFold,
    ) -> Vec<iced::Task<Message>> {
        close_tabs_of_removed(self, target, include_descendants, fold)
    }

    /// Close every tab whose file `matches`.
    pub(super) fn close_tabs_where(
        &mut self,
        matches: impl Fn(&std::path::Path) -> bool,
    ) -> Vec<iced::Task<Message>> {
        close_tabs_where(self, matches)
    }

    /// Forget the in-memory documents of a file (or `.snxlib` directory)
    /// the user just deleted. A parked dirty engine or draft would
    /// otherwise survive as a dirty mark and be written back by Save All.
    pub(crate) fn drop_deleted_documents(&mut self, deleted: &std::path::Path, fold: CaseFold) {
        drop_deleted_documents(self, deleted, fold)
    }

    /// [`Self::drop_deleted_documents`] for every document `gone` matches;
    /// `deleted` names the removal in the log.
    pub(super) fn drop_documents_where(
        &mut self,
        deleted: &std::path::Path,
        gone: impl Fn(&std::path::Path) -> bool,
    ) {
        drop_documents_where(self, deleted, gone)
    }

    pub(crate) fn handle_remove_confirm(
        &mut self,
        choice: crate::app::RemoveChoice,
    ) -> iced::Task<Message> {
        handle_remove_confirm(self, choice)
    }

    /// A pending open of `target` itself or of a file under it (a library
    /// directory or a folder).
    pub(super) fn pending_open_under(
        &self,
        target: &std::path::Path,
    ) -> Option<std::path::PathBuf> {
        pending_open_under(self, target)
    }

    /// Carry out a confirmed Remove: close the file's tabs, delete it from
    /// disk for `DeleteFile`, and drop it from the owning project.
    pub(super) fn apply_remove(
        &mut self,
        state: &crate::app::RemoveDialogState,
        choice: crate::app::RemoveChoice,
    ) -> iced::Task<Message> {
        apply_remove(self, state, choice)
    }

    /// Unmount the library a Remove took out of the project, so its symbols
    /// and editors stop being served. A delete drops the editors outright and
    /// unmounts whatever else lists it (the files are gone); an exclude is left
    /// mounted while another open project still lists it, and goes through the
    /// Close Library path, which asks first when an editor holds unsaved edits.
    fn unmount_removed_library(
        &mut self,
        dialog: &crate::app::RemoveDialogState,
        deleted: bool,
    ) -> iced::Task<Message> {
        unmount_removed_library(self, dialog, deleted)
    }

    /// The file is gone: bring the in-memory project in line with what the
    /// worker did to the saved one. A patched project already lists the change
    /// on disk, so the project is not dirtied and its other unsaved edits stay
    /// unsaved (#1849); anything else leaves the removal for the user to save.
    fn settle_removed_entry(&mut self, request: &DeleteRequest, entry: EntryPatch) {
        settle_removed_entry(self, request, entry)
    }

    /// Drop the removed file from its owning project's in-memory lists (page
    /// list, root, PCB, libraries, pending registrations) and, when
    /// `mark_dirty`, dirty the project. Re-resolves the dialog's project
    /// first: it may have moved or closed while a delete worker ran. Returns
    /// whether anything was dropped.
    fn prune_removed_entry(
        &mut self,
        dialog: &crate::app::RemoveDialogState,
        mark_dirty: bool,
    ) -> bool {
        let Some(state) = self.repointed_dialog(dialog) else {
            return false;
        };
        // Resolves the project via the dialog's `tree_path[0]` so removing a
        // sheet of project B doesn't mutate active project A. (#54)
        let Some(idx) = state.tree_path.first().copied() else {
            return false;
        };
        let Some(loaded) = self.document_state.projects.get_mut(idx) else {
            return false;
        };
        let project_path = loaded.path.clone();
        let (dir, fold) = (loaded.dir().to_path_buf(), loaded.case_fold);
        // By resolved path, not file name: a sheet registered from a
        // subdirectory is `sub/Power.snxsch` (#1367).
        let mut mutated = remove_entries(&mut loaded.data, &dir, &state.target_path, fold);
        // A pending registration too, in case the user saved-then-removed
        // within a single session before materialise ran.
        let pending_before = loaded.pending_libraries.len();
        loaded
            .pending_libraries
            .retain(|_, spec| spec.lib_path != state.target_path);
        mutated |= loaded.pending_libraries.len() != pending_before;
        if mutated && mark_dirty {
            // Remove from Project also dirties the .snxprj so the project root
            // row gets the red dot until the metadata change is saved.
            self.document_state.mark_document_dirty(&project_path);
        }
        mutated
    }
}

fn open_remove_dialog(app: &mut Signex, tree_path: Vec<usize>) {
    if app.refuse_on_missing_child(&tree_path, "Remove", true) {
        return;
    }
    let Some(target_path) = app.tree_path_to_file_path(&tree_path) else {
        crate::diagnostics::log_warning(
            "Remove cancelled: the selected project-tree row no longer resolves to a file.",
        );
        return;
    };
    let display_name = target_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let is_outside_project = app.is_outside_project_target(&tree_path, &target_path);
    let project_id = app.project_id_at_tree_path(&tree_path);
    let is_directory_package = target_path.is_dir();
    app.ui_state.remove_dialog = Some(crate::app::RemoveDialogState {
        target_path,
        tree_path,
        project_id,
        display_name,
        is_outside_project,
        unsaved_prompt: false,
        is_directory_package,
        choice: None,
    });
    app.preselect_lone_delete();
}

fn open_library_remove_dialog(app: &mut Signex, row: crate::app::LibraryRowRef) {
    let Some(project_idx) = app.resolve_library_row(&row, "Remove") else {
        return;
    };
    let display_name = row
        .root
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let tree_path = vec![project_idx];
    let is_outside_project = app.is_outside_project_target(&tree_path, &row.root);
    let is_directory_package = row.root.is_dir();
    app.ui_state.remove_dialog = Some(crate::app::RemoveDialogState {
        target_path: row.root,
        tree_path,
        project_id: Some(row.project_id),
        display_name,
        is_outside_project,
        unsaved_prompt: false,
        is_directory_package,
        choice: None,
    });
    app.preselect_lone_delete();
}

fn project_root_for_tree_path(app: &Signex, tree_path: &[usize]) -> Option<std::path::PathBuf> {
    let project = app.document_state.projects.get(*tree_path.first()?)?;
    project.path.parent().map(std::path::Path::to_path_buf)
}

fn is_shared_library_target(app: &Signex, tree_path: &[usize], target: &std::path::Path) -> bool {
    tree_path
        .first()
        .and_then(|i| app.document_state.projects.get(*i))
        .is_some_and(|p| super::remove_guard::is_shared_or_global_library(&p.data, target))
}

fn is_outside_project_target(app: &Signex, tree_path: &[usize], target: &std::path::Path) -> bool {
    app.is_shared_library_target(tree_path, target)
        || super::remove_guard::is_outside_project(
            target,
            app.project_root_for_tree_path(tree_path).as_deref(),
        )
}

fn begin_delete(
    app: &mut Signex,
    state: &crate::app::RemoveDialogState,
    fold: CaseFold,
) -> iced::Task<Message> {
    // F23 — three cases, decided on the worker:
    //   1. Regular file (sheets, pcbs, primitives) → the OS bin (#2652).
    //   2. `.snxlib` directory package → the OS bin, whole.
    //   3. Orphan entry (missing on disk) → no-op; the caller still
    //      prunes the in-memory entry.
    let Some(loaded) = owning_project(app, state) else {
        return iced::Task::none();
    };
    let (project, project_file) = (loaded.id, loaded.path.clone());
    // The worker also removes the owning project's saved `.snxprj` entry
    // (#1849), a read-modify-write: a project save in flight would land
    // afterwards and put the entry back, so refuse before anything moves.
    let busy = app
        .refuse_start_while_path_op(&project_file, "deleted")
        .err()
        .map(|e| crate::app::state::untranslated(e.to_string()))
        .or_else(|| {
            app.document_state
                .document_saves
                .is_saving(&project_file)
                .then(|| signex_i18n::ids::NOTICE_PROJECT_STILL_SAVING.into())
        });
    if let Some(refusal) = busy {
        crate::diagnostics::log_warning(refusal.render_en_us());
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(refusal));
        return iced::Task::none();
    }
    // A library's delete also clears its known folders: a save of a
    // primitive there must wait, or it is deleted after "saved" or
    // recreates an orphan.
    let mut guarded = vec![state.target_path.clone()];
    guarded.extend(Signex::library_folder_roots(&state.target_path));
    let id = app.document_state.pending_path_ops.begin_with_dependents(
        PathOpKind::Delete,
        guarded.clone(),
        vec![project_file],
        fold,
    );
    // A background read of the file (project Replace) is out of date.
    app.document_state.note_documents_changed();
    let request = DeleteRequest {
        id,
        placing: app.sheet_users(&state.target_path, None).symbols,
        target: state.target_path.clone(),
        display_name: state.display_name.clone(),
        fold,
        dialog: state.clone(),
        project,
        asked_by: app.command_subject(),
    };
    app.start_once_saved(guarded, move |app| run_delete(app, request))
}

fn owning_project<'a>(
    app: &'a Signex,
    state: &crate::app::RemoveDialogState,
) -> Option<&'a crate::app::LoadedProject> {
    let idx = *state.tree_path.first()?;
    app.document_state.projects.get(idx)
}

/// The delete's worker, its older saves done.
fn run_delete(app: &mut Signex, request: DeleteRequest) -> iced::Task<Message> {
    let started = (app.delete_files(request.project, &request.target, &request.asked_by))
        .and_then(|files| Ok((files, delete_job(app, &request).ok_or(PROJECT_CLOSED)?)));
    let (files, job) = match started {
        Ok(started) => started,
        Err(why) => {
            let (io, entry) = (DeleteIo::Failed(why), EntryPatch::NotListed);
            return handle_path_deleted(app, DeleteDone { request, io, entry });
        }
    };
    iced::Task::perform(run_blocking(move || job.run(&files)), move |joined| {
        let (io, entry) = joined.unwrap_or_else(|e| (DeleteIo::Failed(e), EntryPatch::NotListed));
        Message::Remove(RemoveMsg::Deleted(Box::new(DeleteDone {
            request,
            io,
            entry,
        })))
    })
}

const PROJECT_CLOSED: &str = "its project is not open any more";

fn delete_job(app: &Signex, request: &DeleteRequest) -> Option<DeleteJob> {
    let loaded = app.document_state.project_by_id(request.project)?;
    let shared_libraries = (loaded.data.libraries.iter())
        .filter(|e| e.kind != signex_types::project::LibraryEntryKind::ProjectLocal)
        .map(|e| loaded.data.resolve_library_path(e))
        .collect();
    Some(DeleteJob {
        target: request.target.clone(),
        is_package: request.dialog.is_directory_package,
        project_root: loaded.dir().to_path_buf(),
        shared_libraries,
        project_file: loaded.path.clone(),
        fold: request.fold,
        known: app.document_state.document_saves.baseline(&loaded.path),
        deadline: Signex::path_op_deadline(),
    })
}

fn handle_path_deleted(app: &mut Signex, done: DeleteDone) -> iced::Task<Message> {
    let DeleteDone { request, io, entry } = done;
    app.document_state.pending_path_ops.finish(request.id);
    let target = request.target.as_path();
    let mut tasks = Vec::new();
    let stale_project = matches!(io, DeleteIo::FailedProjectStale(_));
    match io {
        // A tab may still hold the target (#736), and one opened by a
        // route that does not consult the pending set must not outlive
        // the file.
        DeleteIo::Orphan | DeleteIo::Deleted | DeleteIo::DeletedLibrary { .. } => {
            if let DeleteIo::DeletedLibrary { left, .. } = &io
                && !left.is_empty()
            {
                report_library_leftovers(&request.display_name, left);
            }
            report_moved_to_bin(target, &io);
            let removed_file = matches!(io, DeleteIo::Deleted | DeleteIo::DeletedLibrary { .. });
            if removed_file && !request.placing.is_empty() {
                crate::diagnostics::log_warning(format!(
                    "Deleted {}: {} sheet symbol(s) still point at it and now show a missing \
                         sheet ({}). Remove or re-point them; ERC and netlist export report them.",
                    request.display_name,
                    request.placing.len(),
                    crate::app::path_ops::PlacingSymbol::describe_all(&request.placing)
                ));
            }
            tasks = app.close_tabs_of_removed(target, true, request.fold);
            app.drop_deleted_documents(target, request.fold);
            // The clean-up also removed primitives from the library's
            // known folders: their tabs and drafts go with them.
            if let DeleteIo::DeletedLibrary {
                cleaned: Some(dir),
                left,
            } = &io
            {
                tasks.extend(app.forget_deleted_library_folders(dir, left, request.fold));
            }
            // The unmount below drops dirty previews either way; an
            // orphan only words it differently.
            if matches!(io, DeleteIo::DeletedLibrary { .. })
                || (matches!(io, DeleteIo::Orphan)
                    && crate::app::file_extension::has_extension(target, "snxlib"))
            {
                let deleted = matches!(io, DeleteIo::DeletedLibrary { .. });
                app.report_editors_lost_to_delete(target, request.fold, deleted);
            }
            tasks.push(app.unmount_removed_library(&request.dialog, true));
            app.settle_removed_entry(&request, entry);
        }
        DeleteIo::Refused => {
            app.prune_removed_entry(&request.dialog, true);
            app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(
                signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_DELETE_OUTSIDE_PROJECT)
                    .arg("name", request.display_name.as_str()),
            ));
        }
        // The bin refused: nothing moved and there is no permanent
        // fallback (#2652). The worker put the saved entry back.
        DeleteIo::NotBinned(refusal) => {
            let why = not_binned_text(&refusal, &request.display_name);
            crate::diagnostics::log_warning(why.render_en_us());
            let notice = crate::app::state::ErrorNotice::delete(why);
            app.document_view.error_notice = Some(notice);
        }
        DeleteIo::Failed(e) | DeleteIo::FailedProjectStale(e) => {
            if stale_project {
                // The saved project lost the entry: only a save of the
                // in-memory project (which still lists it) repairs that.
                let project_file = app
                    .repointed_dialog(&request.dialog)
                    .and_then(|d| d.tree_path.first().copied())
                    .and_then(|idx| app.document_state.projects.get(idx))
                    .map(|p| p.path.clone());
                if let Some(project_file) = project_file {
                    app.document_state.mark_document_dirty(&project_file);
                }
            }
            crate::diagnostics::log_error(
                "Failed to delete project file",
                &anyhow::anyhow!("{}: {e}", target.display()),
            );
            app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(
                signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_DELETE_FAILED)
                    .arg("name", request.display_name.as_str())
                    .arg("error", e.to_string()),
            ));
        }
        DeleteIo::CheckFailed(e) => {
            crate::diagnostics::log_error(
                "Could not check whether the project file exists",
                &anyhow::anyhow!("{}: {e}", target.display()),
            );
            app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(
                signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_DELETE_FAILED)
                    .arg("name", request.display_name.as_str())
                    .arg("error", e.to_string()),
            ));
        }
    }
    app.refresh_panel_ctx();
    iced::Task::batch(tasks)
}

fn close_tabs_of_removed(
    app: &mut Signex,
    target: &std::path::Path,
    include_descendants: bool,
    fold: CaseFold,
) -> Vec<iced::Task<Message>> {
    let matches_target = |p: &std::path::Path| {
        if include_descendants {
            path_is_under(p, target, fold)
        } else {
            path_key_with(p, fold) == path_key_with(target, fold)
        }
    };
    app.close_tabs_where(matches_target)
}

fn close_tabs_where(
    app: &mut Signex,
    matches: impl Fn(&std::path::Path) -> bool,
) -> Vec<iced::Task<Message>> {
    let mut tasks = Vec::new();
    while let Some(idx) = app
        .document_state
        .tabs
        .iter()
        .position(|t| matches(&t.path))
    {
        tasks.push(app.close_tab_now(idx));
    }
    tasks
}

fn drop_deleted_documents(app: &mut Signex, deleted: &std::path::Path, fold: CaseFold) {
    app.drop_documents_where(deleted, |p| path_is_under(p, deleted, fold));
}

fn drop_documents_where(
    app: &mut Signex,
    deleted: &std::path::Path,
    gone: impl Fn(&std::path::Path) -> bool,
) {
    // The file is gone: a replace that read it earlier must not bring it back.
    app.document_state.note_document_written_behind_engines();
    let doc = &mut app.document_state;
    let discarded = doc
        .dirty_document_paths()
        .iter()
        .filter(|p| gone(p))
        .count();
    doc.engines.retain(|p, _| !gone(p));
    doc.forget_previews_where(&gone);
    doc.symbol_editors.retain(|p, _| !gone(p));
    doc.footprint_editors.retain(|p, _| !gone(p));
    doc.discard_documents_where(&gone);
    doc.document_saves.forget_where(&gone);
    if discarded > 0 {
        crate::diagnostics::log_warning(format!(
            "Deleted {}: discarded {discarded} unsaved document(s)",
            deleted.display()
        ));
    }
}

fn handle_remove_confirm(
    app: &mut Signex,
    choice: crate::app::RemoveChoice,
) -> iced::Task<Message> {
    use crate::app::RemoveChoice;

    // Refused before the unsaved-edits prompt, so Discard is never offered
    // for a removal that would not happen.
    if let Some(dialog) = app.ui_state.remove_dialog.clone()
        && app.refuse_remove(&dialog, choice)
    {
        app.ui_state.remove_dialog = None;
        return iced::Task::none();
    }

    // Typed timing sources land first, so the prompt below sees them; a
    // refused one asks, the dialog waiting (#3579).
    if let Some(target) = (app.ui_state.remove_dialog.as_ref()).map(|d| d.target_path.clone())
        && app.ask_before_removing(&target, choice)
    {
        return iced::Task::none();
    }

    // Excluding a document (or a library / folder holding documents) with
    // unsaved edits asks first (#738): the modal stays open and moves to
    // its Save / Discard / Cancel stage.
    if choice == RemoveChoice::ExcludeFromProject
        && let Some(dialog) = app.ui_state.remove_dialog.clone()
        && app.has_unsaved_edits(&dialog.target_path, app.dialog_fold(&dialog))
    {
        let Some(dialog) = app.repointed_dialog(&dialog) else {
            app.ui_state.remove_dialog = None;
            app.refresh_panel_ctx();
            return iced::Task::none();
        };
        if app.discard_blocked_by_other_project(&dialog) {
            crate::diagnostics::log_warning(format!(
                "{} has unsaved edits and another open project also uses it: \
                     Discard is not offered, only Save or Cancel.",
                dialog.display_name
            ));
            app.refresh_panel_ctx();
        }
        if let Some(dialog) = app.ui_state.remove_dialog.as_mut() {
            dialog.unsaved_prompt = true;
        }
        return iced::Task::none();
    }

    // An open still reading a file being deleted would land on a path
    // that no longer exists, and a save of that tab would recreate it
    // (#1096). The dialog stays open so the delete can be confirmed
    // again once the file has opened.
    if choice == RemoveChoice::DeleteFile
        && let Some(dialog) = app.ui_state.remove_dialog.as_ref()
        && let Some(opening) = app.pending_open_under(&dialog.target_path)
    {
        let detail = signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_DELETE_STILL_OPENING)
            .arg("path", opening.display().to_string())
            .arg("name", dialog.display_name.as_str());
        crate::diagnostics::log_worded_warning(detail.render_en_us());
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(detail));
        return iced::Task::none();
    }

    // A restore still running for a file being deleted would write it
    // back (or leave a stray file) when its worker finishes.
    if choice == RemoveChoice::DeleteFile
        && let Some(dialog) = app.ui_state.remove_dialog.as_ref()
        && let Some(restoring) = app
            .document_state
            .pending_restores
            .find_under(&dialog.target_path)
    {
        let detail =
            signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_DELETE_STILL_RESTORING)
                .arg("path", restoring.display().to_string())
                .arg("name", dialog.display_name.as_str());
        crate::diagnostics::log_worded_warning(detail.render_en_us());
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(detail));
        return iced::Task::none();
    }

    let Some(state) = app.ui_state.remove_dialog.take() else {
        return iced::Task::none();
    };
    app.apply_remove(&state, choice)
}

fn pending_open_under(app: &Signex, target: &std::path::Path) -> Option<std::path::PathBuf> {
    app.document_state.pending_opens.find_under(target)
}

fn apply_remove(
    app: &mut Signex,
    state: &crate::app::RemoveDialogState,
    choice: crate::app::RemoveChoice,
) -> iced::Task<Message> {
    use crate::app::RemoveChoice;
    let Some(state) = app.repointed_dialog(state) else {
        return iced::Task::none();
    };
    if app.refuse_remove(&state, choice) {
        return iced::Task::none();
    }

    let is_delete = matches!(choice, RemoveChoice::DeleteFile);
    // A move or delete still running for this path (or one inside it)
    // owns it: refuse before closing anything.
    if let Err(refusal) = app.refuse_start_while_path_op(&state.target_path, "deleted") {
        crate::diagnostics::log_warning(refusal.to_string());
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(
            crate::app::state::untranslated(refusal.to_string()),
        ));
        return iced::Task::none();
    }

    // A "Commit now" or a stock copy writing into this library on a worker
    // would recreate it, or fail, once the folder is gone.
    if is_delete
        && app.library_background_write_running(&state.target_path, app.dialog_fold(&state))
    {
        let refusal = crate::app::dispatch::library::LIBRARY_BACKGROUND_WRITE_REFUSAL;
        crate::diagnostics::log_warning(format!("[delete] refused: {refusal}"));
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(
            crate::app::state::untranslated(refusal.to_string()),
        ));
        return iced::Task::none();
    }

    // A mount still preparing, or a draft in the library's folders, is
    // lost or recreated by the delete.
    if is_delete
        && let Some(refusal) =
            app.library_delete_refusal(&state.target_path, app.dialog_fold(&state))
    {
        crate::diagnostics::log_warning(format!("[delete] refused: {refusal}"));
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(
            crate::app::state::untranslated(refusal),
        ));
        return iced::Task::none();
    }

    // A project folder being renamed would move the file from under the
    // delete worker.
    if is_delete && let Err(refusal) = app.refuse_while_project_moves(&state.target_path, "delete")
    {
        crate::diagnostics::log_warning(refusal.to_string());
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(
            crate::app::state::untranslated(refusal.to_string()),
        ));
        return iced::Task::none();
    }

    // A folder that is not bound is refused with its reason, as its saves
    // are, while the tabs are still open.
    if is_delete
        && let Some(project) = owning_project(app, &state).map(|project| project.id)
        && let Err(refusal) = app.delete_files(project, &state.target_path, &app.command_subject())
    {
        crate::diagnostics::log_warning(format!("[delete] refused: {refusal}"));
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(
            crate::app::state::untranslated(refusal),
        ));
        return iced::Task::none();
    }

    // Close any tab backed by this file before we touch disk or
    // drop it from the project's in-memory list — otherwise the
    // tab would keep referring to a file that no longer exists.
    let fold = app.dialog_fold(&state);
    let mut tasks = app.close_tabs_of_removed(&state.target_path, is_delete, fold);

    if is_delete {
        // The worker reports back; the completion drops what is held for
        // the file and prunes the project entry, or keeps the entry when
        // the delete failed (the tabs stay closed; unsaved edits were
        // gated by the unsaved prompt, so nothing is lost).
        tasks.push(app.begin_delete(&state, fold));
        return iced::Task::batch(tasks);
    }
    tasks.push(app.unmount_removed_library(&state, false));
    app.prune_removed_entry(&state, true);
    app.refresh_panel_ctx();
    iced::Task::batch(tasks)
}

fn unmount_removed_library(
    app: &mut Signex,
    dialog: &crate::app::RemoveDialogState,
    deleted: bool,
) -> iced::Task<Message> {
    let target = &dialog.target_path;
    let is_library = crate::app::file_extension::has_extension(target, "snxlib");
    if !is_library || app.library.library_at(target).is_none() {
        return iced::Task::none();
    }
    // The files are gone: another project listing it cannot keep it served.
    if deleted {
        app.library
            .close_library_with_drafts(target, &mut app.document_state.row_drafts);
        return iced::Task::none();
    }
    let Some(state) = app.repointed_dialog(dialog) else {
        return iced::Task::none();
    };
    let Some(owner) = state.tree_path.first().copied() else {
        return iced::Task::none();
    };
    let fold = app.shared_use_fold(&state);
    if app.library_listed_by_other_project(owner, target, fold) {
        return iced::Task::none();
    }
    app.handle_close_library(target.clone())
}

fn settle_removed_entry(app: &mut Signex, request: &DeleteRequest, entry: EntryPatch) {
    let project_file = app
        .repointed_dialog(&request.dialog)
        .and_then(|d| d.tree_path.first().copied())
        .and_then(|idx| app.document_state.projects.get(idx))
        .map(|p| p.path.clone());
    let name = &request.display_name;
    let why = match entry {
        EntryPatch::Patched(bytes, read) => {
            app.prune_removed_entry(&request.dialog, false);
            if let Some(project_file) = project_file {
                app.document_state
                    .note_project_patched(&project_file, &bytes, read);
                let other_edits = app.document_state.is_document_dirty(&project_file);
                crate::diagnostics::log_info(format!(
                    "Deleted {name}; the saved project file no longer lists it{}.",
                    if other_edits {
                        " (its other unsaved changes were not written)"
                    } else {
                        ""
                    }
                ));
                app.commit_bytes_to_project_git(
                    &project_file,
                    &format!("Delete {name}"),
                    crate::app::state::CommitBytes {
                        bytes,
                        sequence: 0,
                        asked_by: Some(request.asked_by.clone()),
                    },
                );
            }
            return;
        }
        EntryPatch::NotListed | EntryPatch::ListedAsShared => None,
        EntryPatch::NoProjectFile => Some("the project has not been saved yet"),
        EntryPatch::Unreadable(_) => Some("the saved project file could not be updated"),
    };
    let changed = app.prune_removed_entry(&request.dialog, true);
    if let Some(why) = why
        && changed
    {
        crate::diagnostics::log_warning(format!("Save the project to drop {name} from it; {why}."));
    }
}

/// Say in Messages where a delete put the files (#2652): the platform's bin.
/// An orphan entry had nothing on disk, so it says nothing.
fn report_moved_to_bin(target: &std::path::Path, io: &DeleteIo) {
    use signex_i18n::{Translatable, ids};
    let folder = match io {
        DeleteIo::Deleted => None,
        DeleteIo::DeletedLibrary { cleaned, .. } => cleaned.as_deref(),
        _ => return,
    };
    let line = if let Some(dir) = folder {
        Translatable::new(ids::NOTICE_DELETE_LIBRARY_MOVED_TO_BIN)
            .arg("folder", dir.display().to_string())
    } else {
        Translatable::new(ids::NOTICE_DELETE_MOVED_TO_BIN)
    };
    let line = line
        .arg("path", target.display().to_string())
        .arg("bin", Translatable::new(crate::io_ports::bin_name()));
    crate::diagnostics::log_info(line.render_en_us());
}

/// Why a delete the bin refused did not happen: the volume has no bin, or
/// the move failed with the platform's reason. Either way nothing moved.
fn not_binned_text(refusal: &BinRefusal, name: &str) -> signex_i18n::Translatable {
    use signex_i18n::{Translatable, ids};
    let why = match refusal {
        BinRefusal::NoBin => Translatable::new(ids::NOTICE_DELETE_NO_BIN),
        BinRefusal::Failed(reason) => {
            let why = Translatable::new(ids::NOTICE_DELETE_NOT_BINNED);
            why.arg("reason", reason.as_str())
        }
    };
    why.arg("name", name)
        .arg("bin", Translatable::new(crate::io_ports::bin_name()))
}

#[cfg(test)]
#[path = "remove_bin_tests.rs"]
mod bin_tests;

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use crate::app::handlers::editing_commands::net_color_driver::{colour_of, paint_on};
    use crate::app::state::scope::CaseFold;
    use crate::app::{FootprintDocument, Signex, TabInfo, TabKind};

    fn sheet() -> signex_types::schematic::SchematicSheet {
        signex_types::schematic::SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            paper_size: "A4".to_string(),
            ..Default::default()
        }
    }

    fn dirty_engine(app: &mut Signex, path: &Path) {
        let engine = signex_engine::Engine::new(sheet()).expect("engine");
        app.document_state
            .engines
            .insert(path.to_path_buf(), engine);
        app.document_state.mark_document_dirty(path);
    }

    #[test]
    fn delete_drops_an_engine_keyed_with_different_case_on_a_folding_host() {
        let (mut app, _task) = Signex::new();
        let keyed = PathBuf::from("/w/top.snxsch");
        dirty_engine(&mut app, &keyed);

        app.drop_deleted_documents(Path::new("/w/Top.snxsch"), CaseFold::FOLD);

        assert!(!app.document_state.engines.contains_key(&keyed));
        assert!(!app.document_state.is_document_dirty(&keyed));
    }

    #[test]
    fn delete_drops_the_removed_sheets_net_colours() {
        let (mut app, _task) = Signex::new();
        let gone = PathBuf::from("/w/gone.snxsch");
        let kept = PathBuf::from("/w/kept.snxsch");
        let wire_of = |id| signex_types::schematic::Wire {
            uuid: id,
            ..Default::default()
        };
        let (gone_wire, kept_wire) = (uuid::Uuid::now_v7(), uuid::Uuid::now_v7());
        for (path, id) in [(&gone, gone_wire), (&kept, kept_wire)] {
            let mut s = sheet();
            s.wires.push(wire_of(id));
            app.document_state
                .engines
                .insert(path.clone(), signex_engine::Engine::new(s).expect("engine"));
            paint_on(
                &mut app,
                path,
                &[id],
                signex_types::theme::Color {
                    r: 1,
                    g: 0,
                    b: 0,
                    a: 255,
                },
            );
        }

        app.drop_deleted_documents(&gone, CaseFold::PRESERVE);

        assert!(!colour_of(&app, gone_wire).is_some());
        assert!(colour_of(&app, kept_wire).is_some());
    }

    #[test]
    fn delete_keeps_an_engine_whose_case_differs_on_a_preserving_host() {
        let (mut app, _task) = Signex::new();
        let keyed = PathBuf::from("/w/top.snxsch");
        dirty_engine(&mut app, &keyed);

        app.drop_deleted_documents(Path::new("/w/Top.snxsch"), CaseFold::PRESERVE);

        assert!(app.document_state.engines.contains_key(&keyed));
    }

    fn footprint_tab(app: &mut Signex, path: &Path) {
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("fp"));
        app.document_state.footprint_editors.insert(
            path.to_path_buf(),
            FootprintDocument::new(path.to_path_buf(), file),
        );
        app.document_state.tabs.push(TabInfo {
            title: "fp".into(),
            path: path.to_path_buf(),
            project_id: None,
            kind: TabKind::FootprintEditor(path.to_path_buf()),
        });
    }

    #[test]
    fn delete_closes_tabs_of_everything_under_the_deleted_directory() {
        let (mut app, _task) = Signex::new();
        footprint_tab(&mut app, Path::new("/w/lib.snxlib/footprints/g.snxfpt"));
        footprint_tab(&mut app, Path::new("/w/other.snxlib/footprints/h.snxfpt"));

        let _ = app.close_tabs_of_removed(Path::new("/w/Lib.snxlib"), true, CaseFold::FOLD);

        let left: Vec<_> = app.document_state.tabs.iter().map(|t| &t.path).collect();
        assert_eq!(left, [Path::new("/w/other.snxlib/footprints/h.snxfpt")]);
    }

    #[test]
    fn exclude_closes_only_the_files_own_tabs() {
        let (mut app, _task) = Signex::new();
        footprint_tab(&mut app, Path::new("/w/lib.snxlib/footprints/g.snxfpt"));

        let _ = app.close_tabs_of_removed(Path::new("/w/lib.snxlib"), false, CaseFold::FOLD);

        assert_eq!(app.document_state.tabs.len(), 1);
    }
}
