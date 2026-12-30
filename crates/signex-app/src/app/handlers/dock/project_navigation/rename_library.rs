//! Renaming a project library's `.snxlib` from the project tree (#739), with
//! the file move on a worker (#859). See `docs/architecture/path-ops.md`,
//! "Library rename".

use super::*;
use crate::app::handlers::document_files::store_create::StoreFiles;
use crate::app::path_op_jobs::{RetargetJob, run_blocking};
use crate::app::path_ops::{
    LibraryRenameDone, LibraryRenameRequest, LibraryRollbackDone, PathOpKind, RenameIoError,
};
use crate::app::project_entry_disk::EntryPatch;
use crate::app::state::{ErrorNotice, ProjectId};
use crate::library::access::library_parts;
use crate::library::state::rebase_path;
use crate::persist::ContentHash;
use signex_commands::admission::Subject;
use signex_i18n::RenderTranslatable;
use signex_types::project::LibraryEntryKind;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const NOT_PROJECT_LOCAL: &str = "Only libraries stored inside the project can be renamed from the \
     project tree. Shared and global libraries are referenced by path.";

/// Why a library rename is refused: the dialog's reason, plus the notice
/// raised beside it when the refusal has one.
struct LibraryRenameRefusal {
    reason: String,
    notice: Option<ErrorNotice>,
}

impl From<String> for LibraryRenameRefusal {
    fn from(reason: String) -> Self {
        Self {
            reason,
            notice: None,
        }
    }
}

impl Signex {
    /// The `.snxlib` the dialog targets, when it is one of its owning
    /// project's library entries (matched relative to the project dir or
    /// absolute). Returns the entry's kind.
    pub(super) fn project_library_kind(
        &self,
        state: &crate::app::RenameDialogState,
    ) -> Option<LibraryEntryKind> {
        project_library_kind(self, state)
    }

    /// Validate a library rename and start the worker that performs it.
    /// Nothing has changed on disk or in memory when this returns; the
    /// dialog stays open until [`Self::handle_library_renamed`] runs.
    pub(super) fn begin_library_rename(
        &mut self,
        state: &crate::app::RenameDialogState,
        new_path: PathBuf,
    ) -> iced::Task<Message> {
        begin_library_rename(self, state, new_path)
    }

    /// The library worker finished.
    pub(crate) fn handle_library_renamed(
        &mut self,
        done: LibraryRenameDone,
    ) -> iced::Task<Message> {
        handle_library_renamed(self, done)
    }

    fn close_library_dialog(&mut self, old: &Path) {
        close_library_dialog(self, old)
    }

    fn set_library_dialog_error(&mut self, old: &Path, message: &str) {
        set_library_dialog_error(self, old, message)
    }

    /// The Messages-panel lines and follow-up commit for a rename the app
    /// followed. The panel clips a record at 160 characters, so the
    /// instruction goes first and only file names follow.
    fn report_library_renamed(&mut self, request: &LibraryRenameRequest, patch: EntryPatch) {
        report_library_renamed(self, request, patch)
    }

    /// The file moved (and the project file may be patched), but the app
    /// could not follow. Start the worker that undoes both; until it reports
    /// back the path stays registered so nothing writes to either name.
    fn start_library_rollback(
        &mut self,
        request: LibraryRenameRequest,
        reason: String,
        patch: &EntryPatch,
    ) -> iced::Task<Message> {
        start_library_rollback(self, request, reason, patch)
    }

    /// The rollback worker finished.
    pub(crate) fn handle_library_rename_rolled_back(
        &mut self,
        done: LibraryRollbackDone,
    ) -> iced::Task<Message> {
        handle_library_rename_rolled_back(self, done)
    }

    /// Report the end of a rolled-back rename. `stale` is the saved project
    /// that still lists the new path, with the failure text to append; it is
    /// dirtied only once the file is back at `old`, so a save then writes the
    /// (old-path) in-memory entry. If the move-back failed the file stays at
    /// `new` and the old-path entry would be wrong.
    fn report_library_rollback(
        &mut self,
        old: &Path,
        new: &Path,
        reason: &str,
        moved_back: Result<(), String>,
        stale: Option<(PathBuf, String)>,
    ) {
        report_library_rollback(self, old, new, reason, moved_back, stale)
    }

    /// Why this library cannot be renamed right now, or `None` when it can.
    fn library_rename_refusal(
        &self,
        state: &crate::app::RenameDialogState,
        old_path: &Path,
    ) -> Option<LibraryRenameRefusal> {
        library_rename_refusal(self, state, old_path)
    }

    fn report_library_rename_failure(&mut self, old_path: &Path, reason: &str) {
        report_library_rename_failure(self, old_path, reason)
    }

    /// Re-point the mounted library, the project entry and every open
    /// document at the new path (the file is already there and the saved
    /// `.snxprj` already patched by the worker). All-or-nothing: an `Err`
    /// leaves every in-memory key on the old path; the caller then undoes the
    /// disk side.
    fn apply_library_rename(
        &mut self,
        request: &LibraryRenameRequest,
        is_patched: bool,
    ) -> Result<(), String> {
        let LibraryRenameRequest {
            project, asked_by, ..
        } = request;
        let (project, old_path, new_path) = (*project, &*request.old, &*request.new);
        let new_name = new_path
            .file_name()
            .ok_or_else(|| "the new library path has no file name".to_string())?;
        let project_idx = self
            .document_state
            .projects
            .iter()
            .position(|p| p.id == project)
            .ok_or_else(|| "the owning project was closed while the library moved".to_string())?;
        let (project_path, entry_idxs) = {
            let loaded = &self.document_state.projects[project_idx];
            let entry_idxs: Vec<usize> = loaded
                .data
                .libraries
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    e.kind == LibraryEntryKind::ProjectLocal
                        && loaded.data.resolve_library_path(e) == old_path
                })
                .map(|(i, _)| i)
                .collect();
            if entry_idxs.is_empty() {
                return Err("the project no longer lists this library".to_string());
            }
            (loaded.path.clone(), entry_idxs)
        };

        // As the rename was admitted: for the project's folder, both names.
        let stamp = self
            .path_op_files(project, old_path, "renamed", asked_by.clone())
            .map(StoreFiles::into_stamp);
        let (library, drafts, asker) = library_parts(self);
        library
            .relocate_library_with_drafts((old_path, new_path), drafts, &asker, stamp)
            .map_err(|e| format!("the mounted library could not follow the rename: {e}"))?;

        for idx in entry_idxs {
            let entry = &mut self.document_state.projects[project_idx].data.libraries[idx];
            entry.path = entry.path.with_file_name(new_name);
        }
        // A saved project was patched on disk and needs nothing more (its
        // other unsaved edits keep their own dirty flag). Without a saved
        // entry to patch, the project is marked dirty so Close Project and
        // quit prompt for the new path.
        if !is_patched {
            self.document_state.mark_document_dirty(&project_path);
        }

        let fold = self.document_state.fold_for_project(project);
        self.rekey_library_documents(old_path, new_path, fold);
        Ok(())
    }

    /// The symbol and footprint drafts open at or under `root`.
    fn library_draft_paths(
        &self,
        root: &Path,
        fold: crate::app::state::CaseFold,
    ) -> impl Iterator<Item = PathBuf> {
        library_draft_paths(self, root, fold)
    }

    /// Every path that a path-keyed record names at or under `root`, each
    /// once: tabs, schematic and board engines (open or parked), the editor
    /// maps, the active sheet, dirty marks, save revisions and save records,
    /// undo groups, output jobs, board sessions, undocked windows and the
    /// autosave keys (an open row's recovery copy included).
    fn library_keyed_paths(&self, root: &Path, fold: crate::app::state::CaseFold) -> Vec<PathBuf> {
        library_keyed_paths(self, root, fold)
    }

    /// Move every record keyed by a path at or under the library's old
    /// path: the library's own tabs, and for each document inside it what
    /// [`Self::rekey_document`] moves (engines and boards, active path,
    /// dirty marks, save revisions and records, undo groups, board
    /// sessions, autosave keys, undocked windows). Nothing here can fail,
    /// so once the mount has followed the move is whole (#2970).
    fn rekey_library_documents(
        &mut self,
        old_path: &Path,
        new_path: &Path,
        fold: crate::app::state::CaseFold,
    ) {
        rekey_library_documents(self, old_path, new_path, fold)
    }

    /// The open boards under `old_path` whose path under `new_path` another
    /// board already holds, each named in Messages (#2971).
    fn boards_clashing_under(&self, old_path: &Path, new_path: &Path) -> Vec<PathBuf> {
        boards_clashing_under(self, old_path, new_path)
    }
}

fn project_library_kind(
    app: &Signex,
    state: &crate::app::RenameDialogState,
) -> Option<LibraryEntryKind> {
    let loaded = state
        .tree_path
        .first()
        .and_then(|&idx| app.document_state.projects.get(idx))?;
    loaded
        .data
        .libraries
        .iter()
        .find(|e| loaded.data.resolve_library_path(e) == state.target_path)
        .map(|e| e.kind)
}

fn begin_library_rename(
    app: &mut Signex,
    state: &crate::app::RenameDialogState,
    new_path: PathBuf,
) -> iced::Task<Message> {
    let old_path = state.target_path.clone();
    if let Some(refusal) = app.library_rename_refusal(state, &old_path) {
        app.set_rename_error(&refusal.reason);
        crate::diagnostics::log_warning(format!("[rename] refused: {}", refusal.reason));
        if let Some(notice) = refusal.notice {
            app.document_view.error_notice = Some(notice);
        }
        return iced::Task::none();
    }
    let Some((project, project_path)) = state
        .tree_path
        .first()
        .and_then(|&idx| app.document_state.projects.get(idx))
        .map(|p| (p.id, p.path.clone()))
    else {
        app.set_rename_error("The owning project is no longer open.");
        return iced::Task::none();
    };
    let asked_by = app.command_subject();
    // The files beside the `.snxlib` that belong to the library.
    let roots = Signex::library_folder_roots(&old_path);
    let checked = check_library_start(app, (project, &project_path), &old_path, &roots, &asked_by);
    if let Err(reason) = checked {
        app.set_rename_error(&reason);
        crate::diagnostics::log_warning(format!("[rename] refused: {reason}"));
        return iced::Task::none();
    }
    // The project file is registered too: a project save, a project rename or
    // a reopen of the project in the window would race its patch.
    let dependents = [vec![project_path.clone()], roots].concat();
    let moved = vec![old_path.clone(), new_path.clone()];
    let files = [moved.clone(), dependents.clone()].concat();
    let fold = app.document_state.fold_for_project(project);
    let id = app.document_state.pending_path_ops.begin_with_dependents(
        PathOpKind::RenameLibrary,
        moved,
        dependents,
        fold,
    );
    app.document_state.note_documents_changed();
    let request = LibraryRenameRequest {
        id,
        old: old_path,
        new: new_path,
        project,
        project_path,
        asked_by,
    };
    app.start_once_saved(files, move |app| run_library_rename(app, request))
}

/// Why the rename of the library `old` cannot start; nothing has moved yet.
fn check_library_start(
    app: &Signex,
    (project, project_path): (ProjectId, &Path),
    old: &Path,
    roots: &[PathBuf],
    asked_by: &Subject,
) -> Result<(), String> {
    for path in std::iter::once(project_path).chain(roots.iter().map(PathBuf::as_path)) {
        (app.refuse_start_while_path_op(path, "renamed")).map_err(|error| error.to_string())?;
    }
    let saves = &app.document_state.document_saves;
    // Its save would put the old library path back.
    if saves.is_saving(project_path) {
        return Err("The project file is still being saved; try again in a moment.".into());
    }
    // A save of a document inside the library names the old path, and one
    // queued behind it would be lost when its records move (#2970).
    let fold = app.document_state.fold_for_project(project);
    let keyed = app.library_keyed_paths(old, fold);
    if let Some(saving) = keyed.iter().find(|path| saves.is_saving(path)) {
        let label = saving.file_name().unwrap_or(saving.as_os_str());
        return Err(format!(
            "{} is still being saved; try again in a moment.",
            label.to_string_lossy()
        ));
    }
    // A "Commit now" or a stock copy writes into the library on a worker
    // through its old path; moving the library would strand that work.
    if app.library_background_write_running(old, fold) {
        return Err(crate::app::dispatch::library::LIBRARY_BACKGROUND_WRITE_REFUSAL.into());
    }
    app.path_op_files(project, old, "renamed", asked_by.clone())
        .map(|_files| ())
}

/// Admit it again, now that the older saves ended, and hand it to a worker.
fn run_library_rename(app: &mut Signex, request: LibraryRenameRequest) -> iced::Task<Message> {
    let ended = |request, result| {
        let done = LibraryRenameDone { request, result };
        Message::Rename(RenameMsg::LibraryRenamed(Box::new(done)))
    };
    let asked_by = request.asked_by.clone();
    let files = match app.path_op_files(request.project, &request.old, "renamed", asked_by) {
        Ok(files) => files,
        Err(why) => return iced::Task::done(ended(request, Err(RenameIoError::Os(why)))),
    };
    let job = RetargetJob::of_library(
        [request.old.clone(), request.new.clone()],
        request.project_path.clone(),
        app.known_on_disk([request.old.as_path(), request.project_path.as_path()]),
        Signex::path_op_deadline(),
    );
    iced::Task::perform(
        run_blocking(move || job.run(&files).result),
        move |joined| {
            ended(
                request,
                joined.unwrap_or_else(|why| Err(RenameIoError::Os(why))),
            )
        },
    )
}

fn handle_library_renamed(app: &mut Signex, done: LibraryRenameDone) -> iced::Task<Message> {
    let LibraryRenameDone { request, result } = done;
    // A completion already handled finds its operation gone. Handling it
    // again would fail the re-point and roll the file back while memory
    // already names the new path.
    if !app
        .document_state
        .pending_path_ops
        .is_registered(request.id)
    {
        crate::diagnostics::log_warning(
            "A library rename completion arrived twice; the second copy was ignored.",
        );
        return iced::Task::none();
    }
    // The worker may have moved the library and rewritten the `.snxprj`.
    app.document_state.note_document_written_behind_engines();
    let patch = match result {
        Ok(patch) => patch,
        Err(error) => {
            app.document_state.pending_path_ops.finish(request.id);
            report_library_not_renamed(app, &request, error);
            return iced::Task::none();
        }
    };
    note_library_patch(app, &request, &patch);
    app.close_library_dialog(&request.old);
    let is_patched = matches!(patch, EntryPatch::Patched(..));
    match app.apply_library_rename(&request, is_patched) {
        Ok(()) => {
            app.document_state.pending_path_ops.finish(request.id);
            app.report_library_renamed(&request, patch);
            app.refresh_panel_ctx();
            app.sync_diagnostics_panel_ctx();
            // The recovery copies of the documents that moved follow
            // them now, not on the next autosave tick.
            app.autosave_flush_moves()
        }
        Err(reason) => app.start_library_rollback(request, reason, &patch),
    }
}

/// Nothing in memory moved: say why the library keeps its old name.
fn report_library_not_renamed(
    app: &mut Signex,
    request: &LibraryRenameRequest,
    error: RenameIoError,
) {
    let old = &request.old;
    match error {
        RenameIoError::TargetExists => {
            app.set_library_dialog_error(old, "A file with that name already exists.");
            return;
        }
        RenameIoError::ProjectNotPatched { reason, moved_back } => {
            app.close_library_dialog(old);
            app.report_library_rollback(old, &request.new, &reason, moved_back, None);
        }
        why => {
            app.report_library_rename_failure(
                old,
                &format!("the file could not be renamed: {why}"),
            );
            app.set_library_dialog_error(old, &format!("Rename failed: {why}"));
        }
    }
    app.sync_diagnostics_panel_ctx();
}

/// The project's next save compares with the file as the worker left it.
fn note_library_patch(app: &mut Signex, request: &LibraryRenameRequest, patch: &EntryPatch) {
    if let EntryPatch::Patched(bytes, read) = patch {
        (app.document_state).note_project_patched(&request.project_path, bytes, *read);
    }
}

fn close_library_dialog(app: &mut Signex, old: &Path) {
    if app
        .ui_state
        .rename_dialog
        .as_ref()
        .is_some_and(|d| d.target_path == old)
    {
        app.ui_state.rename_dialog = None;
    }
}

fn set_library_dialog_error(app: &mut Signex, old: &Path, message: &str) {
    let open_for_library = app
        .ui_state
        .rename_dialog
        .as_ref()
        .is_some_and(|d| d.target_path == old);
    if open_for_library {
        app.set_rename_error(message);
    }
}

fn report_library_renamed(app: &mut Signex, request: &LibraryRenameRequest, patch: EntryPatch) {
    let file_name = |p: &Path| {
        p.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    let (old, new) = (&request.old, &request.new);
    match patch {
        EntryPatch::Patched(bytes, _) => {
            crate::diagnostics::log_info(format!(
                "Library {} renamed to {}; the saved project now lists the new name.",
                file_name(old),
                file_name(new)
            ));
            // Best-effort follow-up commit of the patched `.snxprj`
            // (queued; the git work runs in a Task).
            app.commit_bytes_to_project_git(
                &request.project_path,
                &format!("Rename library {} to {}", file_name(old), file_name(new)),
                crate::app::state::CommitBytes {
                    bytes,
                    sequence: 0,
                    asked_by: Some(request.asked_by.clone()),
                },
            );
        }
        EntryPatch::ListedAsShared => {
            // Discard reloads the saved file, which still points at the
            // old (now missing) file.
            crate::diagnostics::log_warning(format!(
                "Saved project lists {} as a shared path, so it still names the old \
                     file. Save to write {}; Discard keeps the old name.",
                file_name(old),
                file_name(new)
            ));
        }
        EntryPatch::Unreadable(why) => {
            crate::diagnostics::log_warning(format!(
                "Save the project to keep the new path of library {} (renamed to {}); the saved \
                     project file could not be read: {why}.",
                file_name(old),
                file_name(new)
            ));
        }
        EntryPatch::NoProjectFile | EntryPatch::NotListed => {
            crate::diagnostics::log_warning(format!(
                "Save the project to keep the new path of library {} (renamed to {}).",
                file_name(old),
                file_name(new)
            ));
        }
    }
}

fn start_library_rollback(
    app: &mut Signex,
    request: LibraryRenameRequest,
    reason: String,
    patch: &EntryPatch,
) -> iced::Task<Message> {
    crate::diagnostics::log_warning(format!(
        "Library rename cancelled: {reason}. Moving {} back.",
        request
            .old
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    ));
    // The undo expects the project file as the rename left it (C5).
    let left = match patch {
        EntryPatch::Patched(bytes, _) => {
            HashMap::from([(request.project_path.clone(), ContentHash::of(bytes))])
        }
        _ => HashMap::new(),
    };
    let was_patched = !left.is_empty();
    let ended = move |request, result| {
        Message::Rename(RenameMsg::LibraryRenameRolledBack(Box::new(
            LibraryRollbackDone {
                request,
                reason,
                was_patched,
                result,
            },
        )))
    };
    let folder = request.project_path.parent().unwrap_or(Path::new(""));
    let files = app.undo_files(
        request.project,
        folder.to_path_buf(),
        &request.new,
        request.asked_by.clone(),
    );
    let files = match files {
        Ok(files) => files,
        Err(why) => return iced::Task::done(ended(request, Err(RenameIoError::Os(why)))),
    };
    let job = RetargetJob::of_library(
        [request.new.clone(), request.old.clone()],
        request.project_path.clone(),
        left,
        Signex::path_op_deadline(),
    );
    iced::Task::perform(
        run_blocking(move || job.run(&files).result),
        move |joined| {
            ended(
                request,
                joined.unwrap_or_else(|why| Err(RenameIoError::Os(why))),
            )
        },
    )
}

fn handle_library_rename_rolled_back(
    app: &mut Signex,
    done: LibraryRollbackDone,
) -> iced::Task<Message> {
    let LibraryRollbackDone {
        request,
        reason,
        was_patched,
        result,
    } = done;
    if let Ok(patch) = &result {
        note_library_patch(app, &request, patch);
    }
    app.document_state.pending_path_ops.finish(request.id);
    // The worker moved the library back and un-patched the project file.
    app.document_state.note_document_written_behind_engines();
    let (moved_back, stale) = undone(&request, was_patched, result);
    app.report_library_rollback(&request.old, &request.new, &reason, moved_back, stale);
    app.sync_diagnostics_panel_ctx();
    iced::Task::none()
}

/// Whether the library is back at its old name, and the saved project that
/// still lists the new one although it is, with the text that says so.
fn undone(
    request: &LibraryRenameRequest,
    was_patched: bool,
    result: Result<EntryPatch, RenameIoError>,
) -> (Result<(), String>, Option<(PathBuf, String)>) {
    let stale = |why: &str| {
        let text = format!(
            "; the project file {} still lists {}: {why}. Save the project to fix it",
            request.project_path.display(),
            request.new.display()
        );
        Some((request.project_path.clone(), text))
    };
    match result {
        Ok(EntryPatch::Unreadable(why)) if was_patched => (Ok(()), stale(&why)),
        Ok(_) => (Ok(()), None),
        // The store put the library where the project file names it: at the
        // new name. When it could not, the library is at the old one.
        Err(RenameIoError::ProjectNotPatched {
            reason,
            moved_back: Err(_),
        }) => (Ok(()), stale(&reason)),
        Err(why) => (Err(why.to_string()), None),
    }
}

fn report_library_rollback(
    app: &mut Signex,
    old: &Path,
    new: &Path,
    reason: &str,
    moved_back: Result<(), String>,
    stale: Option<(PathBuf, String)>,
) {
    let mut reason = reason.to_string();
    let mut stale_project = None;
    if let Some((project_path, suffix)) = stale {
        crate::diagnostics::log_error(
            "Library rename: project file still lists the new path",
            &anyhow::anyhow!("{}{suffix}", project_path.display()),
        );
        reason.push_str(&suffix);
        stale_project = Some(project_path);
    }
    match moved_back {
        Ok(()) => {
            let project_is_open =
                |path: &Path| app.document_state.projects.iter().any(|p| p.path == path);
            if let Some(project) = stale_project.filter(|p| project_is_open(p)) {
                app.document_state.mark_document_dirty(&project);
            }
            app.report_library_rename_failure(
                old,
                &format!("{reason}. The file was renamed back."),
            );
        }
        Err(back) => {
            let detail =
                signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_LIBRARY_RENAME_STRANDED)
                    .arg("new", new.display().to_string())
                    .arg("old", old.display().to_string())
                    .arg("error", back.to_string());
            crate::diagnostics::log_error(
                "Library rename rollback failed",
                &anyhow::anyhow!("{}", detail.render_en_us()),
            );
            app.document_view.error_notice = Some(ErrorNotice::rename_failed(detail));
        }
    }
}

fn library_rename_refusal(
    app: &Signex,
    state: &crate::app::RenameDialogState,
    old_path: &Path,
) -> Option<LibraryRenameRefusal> {
    if app.project_library_kind(state) != Some(LibraryEntryKind::ProjectLocal) {
        return Some(NOT_PROJECT_LOCAL.to_string().into());
    }
    let owner_idx = state.tree_path.first().copied();
    let also_listed_by = app
        .document_state
        .projects
        .iter()
        .enumerate()
        .find(|(i, p)| {
            Some(*i) != owner_idx
                && p.data
                    .libraries
                    .iter()
                    .any(|e| p.data.resolve_library_path(e) == old_path)
        });
    if let Some((_, other)) = also_listed_by {
        return Some(
                format!(
                    "This library is also used by project \"{}\"; renaming it would break that project.",
                    other.data.name
                )
                .into(),
            );
    }
    let registered = app
        .library
        .installed_libraries
        .iter()
        .any(|p| p == old_path)
        || app
            .library
            .global_libraries
            .iter()
            .any(|e| e.path == old_path);
    if registered {
        return Some(
            "This library is also registered globally; renaming it would leave that \
                 registration pointing at a missing file."
                .to_string()
                .into(),
        );
    }
    // No writes while it is open read-only for want of its Git history
    // (mockup row 138): moving its files is one.
    if let Some(library) = app.library.history_missing_library_touching(old_path) {
        return Some(LibraryRenameRefusal {
            reason: app.history_missing_reason(&library),
            notice: Some(ErrorNotice::history_missing(&library)),
        });
    }
    if app.library.writes.pending(old_path) > 0 {
        return Some(
            "A library edit is still being written; rename the library once it has finished."
                .to_string()
                .into(),
        );
    }
    if app.library.pending_mounts.contains_key(old_path) {
        return Some(
            "This library is still opening. Try again in a moment."
                .to_string()
                .into(),
        );
    }
    None
}

fn report_library_rename_failure(app: &mut Signex, old_path: &Path, reason: &str) {
    let detail = signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_LIBRARY_RENAME_FAILED)
        .arg("path", old_path.display().to_string())
        .arg("reason", reason);
    // The Messages panel clips a record at 160 characters, so the
    // reason goes first and only the file name follows.
    let name = old_path.file_name().map_or_else(
        || old_path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    crate::diagnostics::log_error(
        "Library rename failed",
        &anyhow::anyhow!("{reason} ({name})"),
    );
    app.document_view.error_notice = Some(ErrorNotice::rename_failed(detail));
}

fn library_draft_paths(
    app: &Signex,
    root: &Path,
    fold: crate::app::state::CaseFold,
) -> impl Iterator<Item = PathBuf> {
    let d = &app.document_state;
    d.symbol_editors
        .keys()
        .chain(d.footprint_editors.keys())
        .filter(|p| crate::app::state::scope::path_is_under(p, root, fold))
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
}

fn library_keyed_paths(
    app: &Signex,
    root: &Path,
    fold: crate::app::state::CaseFold,
) -> Vec<PathBuf> {
    let d = &app.document_state;
    let undo_sheets = d.undo_groups.values().flat_map(|s| {
        s.live
            .iter()
            .chain(&s.undone)
            .chain(&s.parked)
            .chain(&s.clean_before)
            .chain(&s.dropped)
            .chain(&s.boards)
    });
    let windows = app.ui_state.windows.values().filter_map(|kind| match kind {
        crate::app::state::WindowKind::UndockedTab { path, .. } => Some(path),
        _ => None,
    });
    let sessions = [
        app.interaction_state
            .board_sketch
            .as_ref()
            .map(|s| &s.board_path),
        app.interaction_state
            .board_3d
            .as_ref()
            .map(|s| &s.board_path),
    ];
    let dirty: Vec<PathBuf> = d.dirty_document_paths().into_iter().collect();
    let mut under: Vec<PathBuf> = d
        .tabs
        .iter()
        .map(|t| &t.path)
        .chain(d.engines.keys())
        .chain(d.symbol_editors.keys())
        .chain(d.footprint_editors.keys())
        .chain(d.boards.keys())
        .chain(d.parked_pcb_boards.keys())
        .chain(d.pcb_revisions.keys())
        .chain(d.output_jobs.keys())
        .chain(d.active_path.iter())
        .chain(undo_sheets)
        .chain(windows)
        .chain(sessions.into_iter().flatten())
        .chain(&dirty)
        .map(PathBuf::as_path)
        .chain(d.document_saves.record_paths())
        .chain(d.autosave.document_keys())
        .filter(|p| crate::app::state::scope::path_is_under(p, root, fold))
        .map(Path::to_path_buf)
        .collect();
    under.sort();
    under.dedup();
    under
}

fn rekey_library_documents(
    app: &mut Signex,
    old_path: &Path,
    new_path: &Path,
    fold: crate::app::state::CaseFold,
) {
    // Drafts first: `rekey_document` moves the editor, its tab (path
    // and kind), its stored dirty mark and its path-keyed records
    // together, so the dirty draft stays dirty at the new path.
    let drafts: Vec<(PathBuf, PathBuf)> = app
        .library_draft_paths(old_path, fold)
        .map(|p| {
            let to = crate::app::state::scope::rebase_under(&p, old_path, new_path);
            (p, to)
        })
        .collect();
    for (from, to) in drafts {
        app.rekey_document(&from, &to);
    }
    // Read before the tabs move below: a tab is one of the sources.
    let keyed = app.library_keyed_paths(old_path, fold);
    let new_title = new_path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_string);
    // A board under the library whose new path another board holds
    // stays whole at its old path, tabs and dirty mark included (#2971).
    let stays = app.boards_clashing_under(old_path, new_path);
    for tab in app.document_state.tabs.iter_mut() {
        // A board's tab is left to `rekey_document` below, which moves
        // it with its board: moved here first, it would read as another
        // board already at the new path, and the board would stay behind.
        if stays.contains(&tab.path) || matches!(tab.kind, crate::app::TabKind::Pcb) {
            continue;
        }
        if let Some(moved) = rebase_path(&tab.path, old_path, new_path) {
            let is_library_tab = tab.path == old_path;
            tab.path = moved;
            if let (true, Some(title)) = (is_library_tab, &new_title) {
                tab.title = title.clone();
            }
        }
        match &mut tab.kind {
            crate::app::TabKind::LibraryBrowser(p) => {
                if let Some(moved) = rebase_path(p, old_path, new_path) {
                    *p = moved;
                }
            }
            crate::app::TabKind::ComponentEditor(editor) => {
                if let Some(moved) = rebase_path(&editor.library_path, old_path, new_path) {
                    editor.library_path = moved;
                }
            }
            _ => {}
        }
    }
    // The tabs moved above keep their titles (a row tab is titled by its
    // row, not by its synthetic file name): `rekey_document` finds no tab
    // left at the old path and moves every other record. A path spelled
    // like the library's own key rebases as the mount did, so a row's
    // recovery copy lands on the key of its moved draft. A board that
    // stays (#2971) keeps every record at its old path.
    for from in keyed {
        if stays.contains(&from) {
            continue;
        }
        let to = rebase_path(&from, old_path, new_path)
            .unwrap_or_else(|| crate::app::state::scope::rebase_under(&from, old_path, new_path));
        app.rekey_document(&from, &to);
    }
}

fn boards_clashing_under(app: &Signex, old_path: &Path, new_path: &Path) -> Vec<PathBuf> {
    let docs = &app.document_state;
    let clashing: Vec<PathBuf> = docs
        .boards
        .keys()
        .filter(|from| {
            rebase_path(from, old_path, new_path).is_some_and(|to| docs.pcb_path_clash(from, &to))
        })
        .cloned()
        .collect();
    for from in &clashing {
        crate::diagnostics::log_warning(format!(
            "{} was not moved with its library: a board is already open at its new path",
            from.display()
        ));
    }
    clashing
}

#[cfg(test)]
mod tests;
