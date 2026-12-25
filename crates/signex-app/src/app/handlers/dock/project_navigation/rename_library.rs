//! Renaming a project library's `.snxlib` from the project tree (#739), with
//! the file move on a worker (#859). See `docs/architecture/path-ops.md`,
//! "Library rename".

use super::*;
use crate::app::path_op_jobs::{LibraryRenameJob, LibraryRollbackJob, run_blocking};
use crate::app::path_ops::{
    LibraryRenameDone, LibraryRenameIo, LibraryRenameRequest, LibraryRollbackDone, PathOpKind,
};
use crate::app::state::ErrorNotice;
use crate::io_ports::LocalSavedProject;
use crate::library::state::rebase_path;
use crate::persist::ContentHash;
use signex_i18n::RenderTranslatable;
use signex_types::project::{LibraryEntryKind, LibraryRetarget};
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
    fn report_library_renamed(&mut self, request: &LibraryRenameRequest, outcome: LibraryRetarget) {
        report_library_renamed(self, request, outcome)
    }

    /// The file moved (and the project file may be patched), but the app
    /// could not follow. Start the worker that undoes both; until it reports
    /// back the path stays registered so nothing writes to either name.
    fn start_library_rollback(
        &mut self,
        request: LibraryRenameRequest,
        reason: String,
        outcome: LibraryRetarget,
    ) -> iced::Task<Message> {
        start_library_rollback(self, request, reason, outcome)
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
    /// document at `new_path` (the file is already there and the saved
    /// `.snxprj` already patched by the worker). All-or-nothing: an `Err`
    /// leaves every in-memory key on `old_path`; the caller then undoes the
    /// disk side.
    fn apply_library_rename(
        &mut self,
        project: crate::app::ProjectId,
        old_path: &Path,
        new_path: &Path,
        outcome: LibraryRetarget,
    ) -> Result<(), String> {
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

        self.library
            .relocate_library_with_drafts(old_path, new_path, &mut self.document_state.row_drafts)
            .map_err(|e| format!("the mounted library could not follow the rename: {e}"))?;

        for idx in entry_idxs {
            let entry = &mut self.document_state.projects[project_idx].data.libraries[idx];
            entry.path = entry.path.with_file_name(new_name);
        }
        // A saved project was patched on disk and needs nothing more (its
        // other unsaved edits keep their own dirty flag). Without a saved
        // entry to patch, the project is marked dirty so Close Project and
        // quit prompt for the new path.
        if outcome != LibraryRetarget::Patched {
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
    // The worker reads, patches and rewrites the owning `.snxprj`, so it
    // is registered too: a project save, a project rename or a reopen of
    // the project in the window would race that read-modify-write.
    if let Err(refusal) = app
        .refuse_start_while_path_op(&project_path, "renamed")
        .map_err(|e| e.to_string())
    {
        app.set_rename_error(&refusal);
        return iced::Task::none();
    }
    // The worker rewrites the `.snxprj` directly. An off-thread write of
    // it still in flight would land afterwards and put the old library
    // path back; it runs only after `update` returns, so refuse (before
    // anything moves) rather than wait.
    if app.document_state.document_saves.is_saving(&project_path) {
        app.refuse_rename_while_project_saving();
        return iced::Task::none();
    }
    // The same holds for any document inside the library (a draft, a
    // board, a sheet): its write names the old path, its completion would
    // find nothing behind it, and a save queued behind it would be lost
    // when its records move (#2970).
    let fold = app.document_state.fold_for_project(project);
    let saving = app
        .library_keyed_paths(&old_path, fold)
        .into_iter()
        .find(|path| app.document_state.document_saves.is_saving(path));
    if let Some(saving) = saving {
        app.refuse_rename_while_library_saving(&saving);
        return iced::Task::none();
    }
    // A "Commit now" or a stock copy writes into the library on a worker
    // through its old path; moving the folder would strand that work.
    if app.library_background_write_running(&old_path, fold) {
        let reason = crate::app::dispatch::library::LIBRARY_BACKGROUND_WRITE_REFUSAL;
        app.set_rename_error(reason);
        crate::diagnostics::log_warning(format!("[rename] refused: {reason}"));
        return iced::Task::none();
    }
    let id = app.document_state.pending_path_ops.begin_with_dependents(
        PathOpKind::RenameLibrary,
        vec![old_path.clone(), new_path.clone()],
        vec![project_path.clone()],
        fold,
    );
    app.document_state.note_documents_changed();
    let job = LibraryRenameJob {
        old: old_path.clone(),
        new: new_path.clone(),
        project_path: project_path.clone(),
        saves: app.document_state.document_saves.barrier(),
    };
    let request = LibraryRenameRequest {
        id,
        old: old_path,
        new: new_path,
        project,
        project_path,
    };
    let work = move || {
        let saved = LocalSavedProject::default();
        let io = job.run(&saved);
        (io, saved.rewrite())
    };
    iced::Task::perform(run_blocking(work), move |joined| {
        let (io, rewrite) = joined.unwrap_or_else(|why| (LibraryRenameIo::NotRenamed(why), None));
        Message::Rename(RenameMsg::LibraryRenamed(Box::new(LibraryRenameDone {
            request,
            io,
            rewrite,
        })))
    })
}

fn handle_library_renamed(app: &mut Signex, done: LibraryRenameDone) -> iced::Task<Message> {
    let LibraryRenameDone {
        request,
        io,
        rewrite,
    } = done;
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
    note_project_rewrite(app, &request, rewrite);
    // The worker may have moved the library and rewritten the `.snxprj`.
    app.document_state.note_document_written_behind_engines();
    let (old, new) = (request.old.clone(), request.new.clone());
    let outcome = match io {
        LibraryRenameIo::Moved(outcome) => outcome,
        LibraryRenameIo::TargetExists => {
            app.document_state.pending_path_ops.finish(request.id);
            app.set_library_dialog_error(&old, "A file with that name already exists.");
            return iced::Task::none();
        }
        LibraryRenameIo::NotRenamed(e) => {
            app.document_state.pending_path_ops.finish(request.id);
            app.report_library_rename_failure(&old, &format!("the file could not be renamed: {e}"));
            app.set_library_dialog_error(&old, &format!("Rename failed: {e}"));
            app.sync_diagnostics_panel_ctx();
            return iced::Task::none();
        }
        LibraryRenameIo::ProjectNotPatched { reason, moved_back } => {
            app.document_state.pending_path_ops.finish(request.id);
            app.close_library_dialog(&old);
            app.report_library_rollback(&old, &new, &reason, moved_back, None);
            app.sync_diagnostics_panel_ctx();
            return iced::Task::none();
        }
    };
    app.close_library_dialog(&old);
    match app.apply_library_rename(request.project, &old, &new, outcome) {
        Ok(()) => {
            app.document_state.pending_path_ops.finish(request.id);
            app.report_library_renamed(&request, outcome);
            app.refresh_panel_ctx();
            app.sync_diagnostics_panel_ctx();
            // The recovery copies of the documents that moved follow
            // them now, not on the next autosave tick.
            app.autosave_flush_moves()
        }
        Err(reason) => app.start_library_rollback(request, reason, outcome),
    }
}

/// The worker rewrote the saved project outside the save ledger: its next
/// save compares with the file as the worker left it.
fn note_project_rewrite(
    app: &mut Signex,
    request: &LibraryRenameRequest,
    rewrite: Option<(ContentHash, ContentHash)>,
) {
    if let Some((read, written)) = rewrite {
        (app.document_state).note_project_rewritten(&request.project_path, read, written);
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

fn report_library_renamed(
    app: &mut Signex,
    request: &LibraryRenameRequest,
    outcome: LibraryRetarget,
) {
    let file_name = |p: &Path| {
        p.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    let (old, new) = (&request.old, &request.new);
    match outcome {
        LibraryRetarget::Patched => {
            crate::diagnostics::log_info(format!(
                "Library {} renamed to {}; the saved project now lists the new name.",
                file_name(old),
                file_name(new)
            ));
            // Best-effort follow-up commit of the patched `.snxprj`
            // (queued; the git work runs in a Task).
            app.commit_save_to_project_git(
                &request.project_path,
                &format!("Rename library {} to {}", file_name(old), file_name(new)),
            );
        }
        LibraryRetarget::ListedAsDifferentKind => {
            // Discard reloads the saved file, which still points at the
            // old (now missing) file.
            crate::diagnostics::log_warning(format!(
                "Saved project lists {} as a shared path, so it still names the old \
                     file. Save to write {}; Discard keeps the old name.",
                file_name(old),
                file_name(new)
            ));
        }
        LibraryRetarget::NoProjectFile | LibraryRetarget::NotListed => {
            crate::diagnostics::log_warning(format!(
                "Save the project to keep the new path of library {} (renamed to {}).",
                file_name(old),
                file_name(new)
            ));
        }
    }
}

fn start_library_rollback(
    _app: &mut Signex,
    request: LibraryRenameRequest,
    reason: String,
    outcome: LibraryRetarget,
) -> iced::Task<Message> {
    crate::diagnostics::log_warning(format!(
        "Library rename cancelled: {reason}. Moving {} back.",
        request
            .old
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    ));
    let patched = outcome == LibraryRetarget::Patched;
    let job = LibraryRollbackJob {
        old: request.old.clone(),
        new: request.new.clone(),
        project_path: request.project_path.clone(),
        patched,
    };
    let work = move || {
        let saved = LocalSavedProject::default();
        let (patch_undo, moved_back) = job.run(&saved);
        (patch_undo, moved_back, saved.rewrite())
    };
    iced::Task::perform(run_blocking(work), move |joined| {
        let (patch_undo, moved_back, rewrite) = joined.unwrap_or_else(|e| (Ok(()), Err(e), None));
        Message::Rename(RenameMsg::LibraryRenameRolledBack(Box::new(
            LibraryRollbackDone {
                request,
                reason,
                patch_undo,
                moved_back,
                rewrite,
            },
        )))
    })
}

fn handle_library_rename_rolled_back(
    app: &mut Signex,
    done: LibraryRollbackDone,
) -> iced::Task<Message> {
    let LibraryRollbackDone {
        request,
        reason,
        patch_undo,
        moved_back,
        rewrite,
    } = done;
    note_project_rewrite(app, &request, rewrite);
    app.document_state.pending_path_ops.finish(request.id);
    // The worker moved the library back and un-patched the project file.
    app.document_state.note_document_written_behind_engines();
    let stale = patch_undo
        .err()
        .map(|suffix| (request.project_path.clone(), suffix));
    app.report_library_rollback(&request.old, &request.new, &reason, moved_back, stale);
    app.sync_diagnostics_panel_ctx();
    iced::Task::none()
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
