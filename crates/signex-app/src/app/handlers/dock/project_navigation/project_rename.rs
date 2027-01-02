//! Rename Project (the project-tree dialog): rename the `.snxprj`, and the
//! project folder with it when the folder is named after the project
//! (#1221), then record the move in the project's version control (#1219).
//!
//! A rename that keeps the folder moves one small file and stays inside the
//! `update`, like a sheet rename. A folder move runs on the blocking pool and
//! lands in [`Signex::handle_project_folder_renamed`].

use std::path::{Path, PathBuf};

use super::project_rename_fs::{
    carry_closed_moves, folder_target, record_closed_moves, rename_project_on_disk,
    take_back_closed_moves,
};
use super::*;
use crate::app::contracts::ProjectFileRenameJob;
use crate::app::handlers::document_files::CommitRequest;
use crate::app::path_op_jobs::{rename_project_file, run_blocking};
use crate::app::path_ops::RenameIoError;
use crate::app::recovery_copies::RecoveryJob;
use crate::app::state::CommitBytes;
use crate::app::state::document_kinds::{document_kind_at, document_kinds, recovery_kinds};
use crate::persist::SharedBytes;

/// Why a folder rename is refused when the project's journal writes in
/// flight did not end in time: nothing has moved.
const JOURNAL_BUSY: &str =
    "An agent journal write is still running. Rename the project once it has finished.";

impl Signex {
    /// Project-root rename — `state.target_path` is the project's
    /// `.snxprj`; the buffer is the new *stem*. Companion schematic / pcb
    /// files keep their filenames (they may be shared or referenced by
    /// version control under those names); the `.snxprj`'s `schematic_root` /
    /// `pcb_file` strings keep pointing at them. When the folder holding the
    /// project is named after it, the folder is renamed too.
    pub(super) fn handle_project_rename_submit(
        &mut self,
        state: &crate::app::RenameDialogState,
    ) -> Task<Message> {
        handle_project_rename_submit(self, state)
    }

    /// Register the move and return the task that runs it. Nothing on disk or
    /// in memory has changed yet: the dialog stays open and
    /// [`Self::handle_project_file_renamed`] finishes the job.
    fn begin_project_file_rename(
        &mut self,
        project_id: crate::app::state::ProjectId,
        from: &Path,
        to: PathBuf,
        new_stem: &str,
        recent_key: PathBuf,
    ) -> Task<Message> {
        begin_project_file_rename(self, project_id, from, to, new_stem, recent_key)
    }

    /// The file move finished. On success the project, its tabs and the
    /// recent-projects list follow; on failure the disk is as it was and the
    /// dialog says why. A project closed meanwhile still gets its recent
    /// entry re-pointed, since the file did move.
    pub(crate) fn handle_project_file_renamed(
        &mut self,
        job: &ProjectFileRenameJob,
        result: Result<SharedBytes, String>,
    ) -> Task<Message> {
        handle_project_file_renamed(self, job, result)
    }

    /// Whether the folder of the project at `idx` may follow a rename:
    /// nothing in it is in the middle of a write, and nothing else points
    /// into it that this rename does not re-key (another open project, a
    /// mounted project library). In the second case the folder keeps its name
    /// and only the file is renamed, as before.
    fn project_folder_can_move(&self, idx: usize) -> bool {
        project_folder_can_move(self, idx)
    }

    /// Whether renaming the project file `target` (project `idx`) leaves its
    /// folder as it is: the folder is not named after the project, or it
    /// cannot move. The same two checks Submit makes; the Rename dialog says
    /// so (mockup row 23). The new name does not change the answer.
    pub(crate) fn project_rename_keeps_folder(&self, idx: usize, target: &Path) -> bool {
        project_rename_keeps_folder(self, idx, target)
    }

    /// Whether the Rename dialog `d` says the project folder is not renamed:
    /// a project rename whose folder keeps its name. Its view and its window
    /// height both ask this.
    pub(crate) fn rename_keeps_folder(&self, d: &crate::app::RenameDialogState) -> bool {
        rename_keeps_folder(self, d)
    }

    /// A library the app holds (mounted, Global, Installed, browser tab or
    /// mount in flight) that lies under the folder of the project at `idx`.
    /// The move does not re-key libraries, so one in there would be left
    /// pointing at a missing path.
    fn library_under_project_folder(&self, idx: usize) -> Option<PathBuf> {
        library_under_project_folder(self, idx)
    }

    /// Whether `path` lies in a project whose folder is being moved right
    /// now. A write or open there races the move: it can land in the old
    /// folder before the re-key, and the file then never reaches the new
    /// folder.
    pub(crate) fn path_is_in_moving_project(&self, path: &Path) -> bool {
        path_is_in_moving_project(self, path)
    }

    /// A background write to `target` starts; a rename of a folder holding
    /// it is refused until [`Self::end_project_write`].
    pub(crate) fn begin_project_write(&mut self, target: &Path) {
        begin_project_write(self, target)
    }

    /// The background write to `target` finished, whatever its result.
    pub(crate) fn end_project_write(&mut self, target: &Path) {
        end_project_write(self, target)
    }

    /// `Err` with a user-facing reason while `path` is in a moving project,
    /// or in a project folder a rename already moved away (a save dialog
    /// opened before the move and answered after it): the write would
    /// recreate the old folder.
    pub(crate) fn refuse_while_project_moves(&self, path: &Path, what: &str) -> anyhow::Result<()> {
        refuse_while_project_moves(self, path, what)
    }

    /// [`Self::refuse_while_project_moves`], with the refusal shown as
    /// `notice` and logged to the Messages panel. True when refused.
    pub(crate) fn refuse_with_notice_while_project_moves(
        &mut self,
        path: &Path,
        what: &str,
        notice: fn(signex_i18n::Translatable) -> crate::app::state::ErrorNotice,
    ) -> bool {
        refuse_with_notice_while_project_moves(self, path, what, notice)
    }

    /// The moved-away project folder `path` lies in, while it is still gone.
    /// Once it exists again (re-created by hand, a New Project there) or an
    /// open project lives there, writes and opens there are the user's own.
    fn moved_project_dir_holding(
        &self,
        path: &Path,
    ) -> Option<&crate::app::state::MovedProjectDir> {
        moved_project_dir_holding(self, path)
    }

    /// Remember that `job` moved its folder, for
    /// [`Self::moved_project_dir_holding`].
    fn record_moved_project_dir(
        &mut self,
        job: &ProjectRenameJob,
        fold: crate::app::state::CaseFold,
    ) {
        record_moved_project_dir(self, job, fold)
    }

    /// The reason a folder rename must not start now: a write into the
    /// project that is running or queued would land on a path that is about
    /// to vanish.
    fn project_folder_busy_reason(&self, job: &ProjectRenameJob) -> Option<&'static str> {
        project_folder_busy_reason(self, job)
    }

    fn begin_project_folder_rename(&mut self, job: ProjectRenameJob) -> Task<Message> {
        begin_project_folder_rename(self, job)
    }

    /// Every document open in a tab or an editor (a parked engine and a
    /// loaded project too). Their recovery copies follow through the re-key;
    /// the rest are carried on disk by [`carry_closed_copies`].
    fn open_document_paths(&self) -> std::collections::HashSet<PathBuf> {
        open_document_paths(self)
    }

    /// The folder move finished. On success every record keyed by a path
    /// under the old folder moves to the new one; on failure the disk is as
    /// it was and the dialog says why.
    pub(crate) fn handle_project_folder_renamed(
        &mut self,
        job: &ProjectRenameJob,
        result: Result<(), String>,
    ) -> Task<Message> {
        handle_project_folder_renamed(self, job, result)
    }

    /// Update the in-memory project and any tab / engine that referenced
    /// the `.snxprj` path itself after the file moved from `from` to `to`.
    /// The caller runs [`Self::autosave_flush_moves`] for its recovery copy.
    fn rekey_renamed_project_file(&mut self, idx: usize, from: &Path, to: &Path, new_stem: &str) {
        if let Some(loaded) = self.document_state.projects.get_mut(idx) {
            loaded.path = to.to_path_buf();
            loaded.data.name = new_stem.to_string();
        }
        // A failure or queued save names the file by its old path.
        let saves = &mut self.document_state.document_saves;
        saves.forget_where(|p| p == from);
        // The renamed file holds what it held: later saves compare with it.
        saves.rekey_disk_records(from, to, None);
        self.document_state.owe_recovery_copy_move(from, to);
        crate::diagnostics::log_info(format!(
            "[rename] Project file {} renamed to {}",
            from.display(),
            to.display()
        ));
        for tab in self.document_state.tabs.iter_mut() {
            if tab.path == from {
                tab.path = to.to_path_buf();
                // Page tabs are retitled from the project's new name below.
                if !tab.kind.is_project_page() {
                    tab.title = new_stem.to_string();
                }
            }
        }
        self.refresh_page_tab_titles();
        if let Some(engine) = self.document_state.remove_engine(from) {
            self.document_state.insert_engine(to.to_path_buf(), engine);
        }
        if self.document_state.active_path.as_deref() == Some(from) {
            self.document_state.active_path = Some(to.to_path_buf());
        }
        self.document_state.rekey_document_dirty(from, to);
        self.rekey_page_setup(from, to);
        self.rekey_undocked_windows(from, to);
    }

    /// Move every path-keyed record under the old project folder to the new
    /// one: open documents (tabs, engines, editors, dirty markers, page
    /// setup, undocked windows) and the project's own directory, which is
    /// the git root.
    pub(in crate::app) fn rekey_project_folder(&mut self, idx: usize, job: &ProjectRenameJob) {
        let fold = self
            .document_state
            .projects
            .get(idx)
            .map(|p| p.case_fold)
            .unwrap_or_default();
        let ds = &self.document_state;
        let mut under: Vec<PathBuf> = ds
            .tabs
            .iter()
            .map(|t| t.path.clone())
            .chain((document_kinds().into_iter()).flat_map(|kind| kind.folder_rename_paths(ds)))
            .chain(ds.dirty_document_paths())
            .chain(ds.active_path.iter().cloned())
            .chain(ds.autosave.document_keys().map(Path::to_path_buf))
            .filter(|p| crate::app::state::scope::path_is_under(p, &job.old_dir, fold))
            .collect();
        under.sort();
        under.dedup();
        for old in under {
            let new = crate::app::state::scope::rebase_under(&old, &job.old_dir, &job.new_dir);
            self.rekey_document(&old, &new);
        }
        self.document_state.rekey_board_faces(idx, &job.new_dir);
        if let Some(loaded) = self.document_state.projects.get_mut(idx) {
            loaded.path = job.new_project_file();
            loaded.data.dir = job.new_dir.to_string_lossy().into_owned();
        }
        let renamed_in_old_dir = job.old_dir.join(format!("{}.snxprj", job.new_stem));
        self.document_state
            .follow_moved_file(&renamed_in_old_dir, &job.new_project_file());
        self.agent
            .journal_folder_moved(job.project_id, &job.new_dir);
    }

    /// Run the commits asked for while `job` moved the folder. `moved` is
    /// the project's case rule when the folder now lives at `job.new_dir`,
    /// so paths under the old folder are rebased there first.
    fn run_deferred_git_commits(
        &mut self,
        job: &ProjectRenameJob,
        moved: Option<crate::app::state::CaseFold>,
    ) {
        run_deferred_git_commits(self, job, moved)
    }

    /// Queue the commit that records the rename: the old `.snxprj` removed,
    /// the new one added, in the project's repository (#1219). `from` and
    /// `to` lie under the project's directory as it is named now.
    fn queue_project_rename_commit(&mut self, from: &Path, to: &Path, old: &str, new: &str) {
        queue_project_rename_commit(self, from, to, old, new)
    }
}

fn handle_project_rename_submit(
    app: &mut Signex,
    state: &crate::app::RenameDialogState,
) -> Task<Message> {
    let new_stem = state.buffer.trim();
    if new_stem.is_empty() {
        app.set_rename_error("Name cannot be empty.");
        return Task::none();
    }
    if new_stem.contains(['/', '\\', '.']) {
        app.set_rename_error("Name cannot contain '/', '\\', or '.'.");
        return Task::none();
    }
    let dir = match state.target_path.parent() {
        Some(d) => d.to_path_buf(),
        None => {
            app.set_rename_error("Project file has no parent directory.");
            return Task::none();
        }
    };
    let old_stem = match state.target_path.file_stem().and_then(|s| s.to_str()) {
        Some(s) => s.to_string(),
        None => {
            app.set_rename_error("Project file has no stem.");
            return Task::none();
        }
    };
    if new_stem == old_stem {
        app.ui_state.rename_dialog = None;
        return Task::none();
    }
    let new_prj = dir.join(format!("{new_stem}.snxprj"));
    // A rename or delete still running under the project's folder (or of
    // the project file) would be moved from under its worker (#859).
    if let Err(refusal) = app
        .refuse_rename_overlap(&state.target_path, &new_prj)
        .and_then(|()| {
            app.refuse_start_while_path_op(&dir, "renamed")
                .map_err(|e| e.to_string())
        })
    {
        app.set_rename_error(&refusal);
        return Task::none();
    }
    // Whether the new name is taken is answered on the worker, right
    // before the move: a stat here would run inside `update`.
    let Some(idx) = state.tree_path.first().copied() else {
        return Task::none();
    };
    let Some(project) = app.document_state.projects.get(idx) else {
        return Task::none();
    };
    let project_id = project.id;
    let recent_key = crate::recent_projects::RecentProjects::spelling_of(&state.target_path);

    if let Some(new_dir) = folder_target(&dir, &old_stem, new_stem)
        && app.project_folder_can_move(idx)
    {
        if let Some(library) = app.library_under_project_folder(idx) {
            app.set_rename_error(&format!(
                "Cannot rename the project folder while the library {} inside it is in use \
                     (open, mounted, installed or built in). Close or remove it first, then \
                     rename the project.",
                library.display()
            ));
            return Task::none();
        }
        let job = ProjectRenameJob {
            project_id,
            old_dir: dir,
            new_dir,
            old_stem,
            new_stem: new_stem.to_string(),
            recent_key,
        };
        return app.begin_project_folder_rename(job);
    }

    // A write of the project file runs only after `update` returns, so
    // waiting for it here would hang the app, and letting it land after
    // the move would recreate the old file: refuse instead.
    if app
        .document_state
        .document_saves
        .is_saving(&state.target_path)
    {
        app.refuse_rename_while_project_saving();
        return Task::none();
    }

    // Only the file moves, on a worker; nothing else is written. The
    // project's in-memory record follows in the completion.
    app.begin_project_file_rename(
        project_id,
        &state.target_path,
        new_prj,
        new_stem,
        recent_key,
    )
}

fn begin_project_file_rename(
    app: &mut Signex,
    project_id: crate::app::state::ProjectId,
    from: &Path,
    to: PathBuf,
    new_stem: &str,
    recent_key: PathBuf,
) -> Task<Message> {
    let asked_by = app.command_subject();
    let files = match app.path_op_files(project_id, from, "renamed", asked_by.clone()) {
        Ok(files) => files,
        Err(refused) => {
            app.set_rename_error(&refused);
            crate::diagnostics::log_warning(format!("[rename] refused: {refused}"));
            return Task::none();
        }
    };
    let fold = app.fold_for_path(from);
    let guard = app.document_state.pending_path_ops.begin(
        crate::app::path_ops::PathOpKind::Rename,
        vec![from.to_path_buf(), to.clone()],
        fold,
    );
    // A read of the old file already in flight is out of date.
    app.document_state.note_documents_changed();
    let job = ProjectFileRenameJob {
        guard,
        project_id,
        from: from.to_path_buf(),
        to,
        new_stem: new_stem.to_string(),
        recent_key,
        asked_by,
    };
    let (source, target) = (job.from.clone(), job.to.clone());
    let deadline = Signex::path_op_deadline();
    Task::perform(
        run_blocking(move || {
            rename_project_file(&files, [&source, &target], deadline)
                .map(std::sync::Arc::new)
                .map_err(|error| not_renamed_text(&error))
        }),
        move |joined| {
            Message::Project(ProjectMsg::ProjectFileRenamed {
                job,
                result: joined.and_then(|moved| moved),
            })
        },
    )
}

/// Why the project file kept its name, as the dialog and Messages say it.
fn not_renamed_text(error: &RenameIoError) -> String {
    match error {
        RenameIoError::TargetExists => "A project with that name already exists.".into(),
        other => other.to_string(),
    }
}

fn handle_project_file_renamed(
    app: &mut Signex,
    job: &ProjectFileRenameJob,
    result: Result<SharedBytes, String>,
) -> Task<Message> {
    app.document_state.pending_path_ops.finish(job.guard);
    // The file moved or not, anything that read it before is out of date.
    app.document_state.note_documents_changed();
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(reason) => {
            report_project_file_not_renamed(app, job, &reason);
            return Task::none();
        }
    };
    let recent_task = app.replace_recent_project(&job.recent_key, &job.to);
    let Some(idx) = app
        .document_state
        .projects
        .iter()
        .position(|p| p.id == job.project_id && p.path == job.from)
    else {
        crate::diagnostics::log_warning(format!(
            "[rename] The project was closed or moved meanwhile, so nothing open was \
                 updated; the file is now {}",
            job.to.display()
        ));
        if app.dialog_targets(&job.from) {
            app.ui_state.rename_dialog = None;
        }
        return recent_task;
    };
    let old_stem = job
        .from
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    app.rekey_renamed_project_file(idx, &job.from, &job.to, &job.new_stem);
    let asked_by = Some(job.asked_by.clone());
    let content = CommitBytes {
        bytes,
        sequence: 0,
        asked_by: asked_by.clone(),
    };
    let message = rename_commit_message(&old_stem, &job.new_stem);
    app.queue_project_git_commit(CommitRequest {
        removed: Some(&job.from),
        content: Some(content),
        ..CommitRequest::of_write(&job.to, &message, asked_by)
    });
    if app.dialog_targets(&job.from) {
        app.ui_state.rename_dialog = None;
    }
    app.refresh_panel_ctx();
    Task::batch([recent_task, app.autosave_flush_moves()])
}

fn report_project_file_not_renamed(app: &mut Signex, job: &ProjectFileRenameJob, reason: &str) {
    crate::diagnostics::log_warning(format!(
        "[rename] Project file {} was not renamed: {reason}",
        job.from.display()
    ));
    let shown = signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_RENAME_FAILED_WHY)
        .arg("reason", reason.to_string());
    // Only a dialog still open for this file shows it; another dialog
    // (reopened for a sheet meanwhile) must not.
    if app.dialog_targets(&job.from) {
        // shortcut: the Rename dialog keeps its error as text, so a
        // language switch leaves it as it was; store the id with #2059.
        app.set_rename_error(&shown.render(&app.ui_state.i18n));
    } else {
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::rename_failed(shown));
    }
}

fn rename_commit_message(old: &str, new: &str) -> String {
    format!("Rename project {old} \u{2192} {new}")
}

fn project_folder_can_move(app: &Signex, idx: usize) -> bool {
    let Some(project) = app.document_state.projects.get(idx) else {
        return false;
    };
    let dir = project.dir();
    if !project.data.libraries.is_empty() || !project.pending_libraries.is_empty() {
        return false;
    }
    !app.document_state
        .projects
        .iter()
        .enumerate()
        .any(|(other, p)| {
            other != idx && crate::app::state::scope::path_is_under(&p.path, dir, project.case_fold)
        })
}

fn project_rename_keeps_folder(app: &Signex, idx: usize, target: &Path) -> bool {
    let (Some(dir), Some(stem)) = (target.parent(), target.file_stem().and_then(|s| s.to_str()))
    else {
        return true;
    };
    folder_target(dir, stem, stem).is_none() || !app.project_folder_can_move(idx)
}

fn rename_keeps_folder(app: &Signex, d: &crate::app::RenameDialogState) -> bool {
    d.is_project_rename
        && d.tree_path
            .first()
            .is_some_and(|&idx| app.project_rename_keeps_folder(idx, &d.target_path))
}

fn library_under_project_folder(app: &Signex, idx: usize) -> Option<PathBuf> {
    let project = app.document_state.projects.get(idx)?;
    let tabs = app
        .document_state
        .tabs
        .iter()
        .filter_map(|t| match &t.kind {
            crate::app::TabKind::LibraryBrowser(p) => Some(p.as_path()),
            _ => None,
        });
    app.library
        .held_library_paths()
        .chain(tabs)
        .find(|p| crate::app::state::scope::path_is_under(p, project.dir(), project.case_fold))
        .map(Path::to_path_buf)
}

fn path_is_in_moving_project(app: &Signex, path: &Path) -> bool {
    let ds = &app.document_state;
    !ds.project_folder_renames.is_empty()
        && ds.projects.iter().any(|p| {
            ds.project_folder_renames.contains(&p.id)
                && crate::app::state::scope::path_is_under(path, p.dir(), p.case_fold)
        })
}

fn begin_project_write(app: &mut Signex, target: &Path) {
    app.document_state.project_writes.push(target.to_path_buf());
}

fn end_project_write(app: &mut Signex, target: &Path) {
    let writes = &mut app.document_state.project_writes;
    if let Some(i) = writes.iter().position(|w| w == target) {
        writes.remove(i);
    }
}

fn refuse_while_project_moves(app: &Signex, path: &Path, what: &str) -> anyhow::Result<()> {
    if app.path_is_in_moving_project(path) {
        anyhow::bail!(
            "Cannot {what} {} while its project folder is being renamed. Try again once the rename has finished.",
            path.display()
        );
    }
    if let Some(moved) = app.moved_project_dir_holding(path) {
        anyhow::bail!(
            "Cannot {what} {}: its project folder was renamed to {}. Choose the location again.",
            path.display(),
            moved.new.display()
        );
    }
    Ok(())
}

fn refuse_with_notice_while_project_moves(
    app: &mut Signex,
    path: &Path,
    what: &str,
    notice: fn(signex_i18n::Translatable) -> crate::app::state::ErrorNotice,
) -> bool {
    let Err(e) = app.refuse_while_project_moves(path, what) else {
        return false;
    };
    crate::diagnostics::log_warning(e.to_string());
    app.document_view.error_notice = Some(notice(crate::app::state::untranslated(e.to_string())));
    true
}

fn moved_project_dir_holding<'app>(
    app: &'app Signex,
    path: &Path,
) -> Option<&'app crate::app::state::MovedProjectDir> {
    use crate::app::state::scope::path_is_under;
    let ds = &app.document_state;
    ds.moved_project_dirs
        .iter()
        .filter(|m| path_is_under(path, &m.old, m.fold))
        .find(|m| {
            !ds.projects
                    .iter()
                    .any(|p| path_is_under(p.dir(), &m.old, m.fold))
                    // One stat, cheap enough for the update thread.
                    && !m.old.is_dir()
        })
}

fn record_moved_project_dir(
    app: &mut Signex,
    job: &ProjectRenameJob,
    fold: crate::app::state::CaseFold,
) {
    let moved = &mut app.document_state.moved_project_dirs;
    // Moved back to an earlier name: that folder exists again.
    moved.retain(|m| !crate::app::state::scope::path_is_under(&job.new_dir, &m.old, m.fold));
    moved.push(crate::app::state::MovedProjectDir {
        old: job.old_dir.clone(),
        new: job.new_dir.clone(),
        fold,
    });
}

fn project_folder_busy_reason(app: &Signex, job: &ProjectRenameJob) -> Option<&'static str> {
    let ds = &app.document_state;
    if ds.project_folder_renames.contains(&job.project_id) {
        return Some("This project is already being renamed.");
    }
    let fold = ds
        .projects
        .iter()
        .find(|p| p.id == job.project_id)
        .map(|p| p.case_fold)
        .unwrap_or_default();
    let under = |p: &PathBuf| crate::app::state::scope::path_is_under(p, &job.old_dir, fold);
    // A new library file also counts as a save: its own reason goes first.
    if ds.project_writes.iter().any(under) {
        return Some(
            "A file is still being written into the project. Rename the project once it has finished.",
        );
    }
    if ds.document_saves.is_any_saving() {
        return Some("A save is still running. Rename the project once it has finished.");
    }
    // A recovery check still running for a file under the folder would
    // report for the old path and lose the copy it found.
    if ds.pending_opens.paths().any(under)
        || ds.recovery_check_due.iter().any(under)
        || ds.autosave.checking_paths().any(under)
    {
        return Some("A file is still opening. Rename the project once it has opened.");
    }
    if ds.pending_restores.paths().any(under) {
        return Some(
            "A History restore is still running. Rename the project once it has finished.",
        );
    }
    let git_busy = (ds.version_queue.files()).any(|file| under(&file.root));
    git_busy.then_some(
        "A version-control commit is still running. Rename the project once it has finished.",
    )
}

/// A document with a tab or with unsaved edits under the folder `job` would
/// make: the re-key would put the project's own document in its place. There
/// is one only when that folder is gone from the disk. The project's own
/// documents do not count: when only the letter case changes, they lie under
/// both names.
fn document_held_at_new_folder(app: &Signex, job: &ProjectRenameJob) -> Option<PathBuf> {
    use crate::app::state::scope::path_is_under;
    let docs = &app.document_state;
    let project = docs.projects.iter().find(|p| p.id == job.project_id)?;
    let fold = project.case_fold;
    let tabs = docs.tabs.iter().map(|tab| tab.path.clone());
    let mut held: Vec<PathBuf> = tabs
        .chain(docs.dirty_document_paths())
        .filter(|path| {
            path_is_under(path, &job.new_dir, fold) && !path_is_under(path, &job.old_dir, fold)
        })
        .filter(|path| document_kind_at(app, path).is_some())
        .collect();
    held.sort();
    held.into_iter().next()
}

/// Why the document at `held` stops the rename, and what to do about it.
fn held_at_new_folder_reason(app: &Signex, held: &Path, new_dir: &Path) -> String {
    let name = crate::app::state::sheet_refs::file_label(held);
    let folder = new_dir.display();
    let has_tab = (app.document_state.tabs.iter()).any(|tab| tab.path == held);
    let standing = if has_tab {
        "is open"
    } else {
        "has unsaved edits and no open tab,"
    };
    let way_out = way_out_of_new_folder(app, held, has_tab);
    format!("{name} {standing} in the folder this rename would make ({folder}). {way_out}")
}

/// What frees the new folder of the document at `held`. A closed tab does not
/// give up unsaved edits. Its file is gone with the folder, so without a tab
/// only the project tree opens the document, and no save makes the folder.
/// Closing its project is no way out: a board stays held then (#2149).
fn way_out_of_new_folder(app: &Signex, held: &Path, has_tab: bool) -> &'static str {
    use crate::app::state::scope::path_is_under;
    let docs = &app.document_state;
    let has_save_as = document_kind_at(app, held).is_some_and(|kind| kind.ask_save_as().is_some());
    if !docs.is_document_dirty(held) {
        return if has_save_as {
            "Close it, or put it in another folder with Save As. Then rename this project."
        } else {
            "Close it, then rename this project."
        };
    }
    let mut projects = docs.projects.iter();
    let is_project_open = projects.any(|p| path_is_under(held, p.dir(), p.case_fold));
    if has_save_as && has_tab {
        "Put it in another folder with Save As, then rename this project."
    } else if has_save_as && is_project_open {
        "Open it from its project in the Projects panel and put it in another folder with Save \
         As. Then rename this project."
    } else {
        "To keep its edits, put that folder back, choose Save All, and give this project another \
         name. Or save your other documents, quit with Discard All, then rename this project: its \
         unsaved edits are lost."
    }
}

fn begin_project_folder_rename(app: &mut Signex, job: ProjectRenameJob) -> Task<Message> {
    if let Some(reason) = app.project_folder_busy_reason(&job) {
        crate::diagnostics::log_warning(format!(
            "Rename of project {} refused: {reason}",
            job.old_stem
        ));
        app.set_rename_error(reason);
        return Task::none();
    }
    if let Some(held) = document_held_at_new_folder(app, &job) {
        let reason = held_at_new_folder_reason(app, &held, &job.new_dir);
        crate::diagnostics::log_warning(format!(
            "Rename of project {} refused: {reason}",
            job.old_stem
        ));
        app.set_rename_error(&reason);
        return Task::none();
    }
    // A taken folder or project name is refused by the worker, right
    // before the move (`rename_project_on_disk`).
    app.document_state
        .project_folder_renames
        .insert(job.project_id);
    // A sheet read already in flight must not land in the old folder.
    app.document_state.note_document_written_behind_engines();
    // The project's journal lines wait until the rename ends; its writes in
    // flight end before anything moves (docs/AGENT_JOURNALS.md, "Writing").
    let journal = app.journal_rename_started(job.project_id);
    let journal_wait = app.agent.rename_journal_wait;
    let run = job.clone();
    let fold = app.fold_for_path(&job.old_dir);
    let recovery = (app.document_state.autosave.dir().is_some())
        .then(|| RecoveryJob::carrying(app, &job.old_dir, &job.new_dir, fold));
    let open = app.open_document_paths();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                if !journal.wait(journal_wait) {
                    return Err(JOURNAL_BUSY.to_string());
                }
                let recorded = recovery.as_ref().map(|recovery| {
                    record_closed_moves(recovery, &run.old_dir, &run.new_dir, &open, fold)
                });
                if let Err(why) = rename_project_on_disk(&run) {
                    if let (Some(recovery), Some(recorded)) = (&recovery, recorded) {
                        take_back_closed_moves(recovery, &run.old_dir, &run.new_dir, recorded);
                    }
                    return Err(why);
                }
                if let Some(recovery) = &recovery {
                    carry_closed_moves(recovery, &run.old_dir, &run.new_dir, &open, fold);
                }
                Ok(())
            })
            .await
            .unwrap_or_else(Err)
        },
        move |result| {
            Message::Project(ProjectMsg::ProjectFolderRenamed {
                job: job.clone(),
                result,
            })
        },
    )
}

fn open_document_paths(app: &Signex) -> std::collections::HashSet<PathBuf> {
    (app.document_state.tabs.iter())
        .map(|t| t.path.clone())
        .chain(recovery_kinds().flat_map(|kind| kind.held_paths(app)))
        .collect()
}

fn handle_project_folder_renamed(
    app: &mut Signex,
    job: &ProjectRenameJob,
    result: Result<(), String>,
) -> Task<Message> {
    app.document_state
        .project_folder_renames
        .remove(&job.project_id);
    // Sheets moved on disk with no engine behind them.
    app.document_state.note_document_written_behind_engines();
    if let Err(reason) = result {
        crate::diagnostics::log_warning(format!(
            "Rename of project {} cancelled: {reason}",
            job.old_stem
        ));
        // Move failed AND putting the `.snxprj` back failed: the disk
        // has it under its new name in the old folder. Point the
        // in-memory project there so it does not reference a missing file.
        let old_file = job.old_project_file();
        let renamed_in_old_dir = job.old_dir.join(format!("{}.snxprj", job.new_stem));
        let mut recent_task = Task::none();
        if !old_file.exists()
            && renamed_in_old_dir.exists()
            && let Some(idx) = app
                .document_state
                .projects
                .iter()
                .position(|p| p.id == job.project_id)
        {
            app.rekey_renamed_project_file(idx, &old_file, &renamed_in_old_dir, &job.new_stem);
            recent_task = app.replace_recent_project(&job.recent_key, &renamed_in_old_dir);
            app.queue_project_rename_commit(
                &old_file,
                &renamed_in_old_dir,
                &job.old_stem,
                &job.new_stem,
            );
            app.refresh_panel_ctx();
        }
        app.run_deferred_git_commits(job, None);
        app.set_rename_error(&reason);
        // The folder is where it was: its journal lines go on there.
        let journal = app.journal_rename_ended(job.project_id);
        return Task::batch([recent_task, app.autosave_flush_moves(), journal]);
    }
    let old_file = job.old_project_file();
    let new_file = job.new_project_file();
    // In the old folder the file already has its new name.
    let renamed_in_old_dir = job.old_dir.join(format!("{}.snxprj", job.new_stem));
    if let Some(idx) = app
        .document_state
        .projects
        .iter()
        .position(|p| p.id == job.project_id)
    {
        app.rekey_renamed_project_file(idx, &old_file, &renamed_in_old_dir, &job.new_stem);
        let fold = app.document_state.projects[idx].case_fold;
        app.rekey_project_folder(idx, job);
        app.record_moved_project_dir(job, fold);
        // A font read in flight during the move looked in the old folder.
        app.document_state.owe_font_read(job.project_id);
        app.queue_project_rename_commit(
            &job.new_dir.join(format!("{}.snxprj", job.old_stem)),
            &new_file,
            &job.old_stem,
            &job.new_stem,
        );
        app.run_deferred_git_commits(job, Some(fold));
    } else {
        app.run_deferred_git_commits(job, None);
    }
    let recent_task = app.replace_recent_project(&job.recent_key, &new_file);
    app.ui_state.rename_dialog = None;
    app.refresh_panel_ctx();
    // The person authorised this rename: its store root follows the folder.
    let rebind = app.rebind_project_root(job.project_id, &job.new_dir);
    // A rebind issued keeps the journal lines waiting for its answer; one
    // not issued ends the wait here (refused, said).
    let journal = app.journal_rename_ended(job.project_id);
    Task::batch([recent_task, app.autosave_flush_moves(), rebind, journal])
}

fn run_deferred_git_commits(
    app: &mut Signex,
    job: &ProjectRenameJob,
    moved: Option<crate::app::state::CaseFold>,
) {
    let run = app.document_state.take_deferred_versions(job.project_id);
    let rebase = |p: PathBuf| match moved {
        Some(fold) if crate::app::state::scope::path_is_under(&p, &job.old_dir, fold) => {
            crate::app::state::scope::rebase_under(&p, &job.old_dir, &job.new_dir)
        }
        _ => p,
    };
    for commit in run {
        let (file, removed) = (rebase(commit.file), commit.removed.map(&rebase));
        app.queue_project_git_commit(CommitRequest {
            on_merge: commit.on_merge,
            removed: removed.as_deref(),
            may_summarise: commit.may_summarise,
            ..CommitRequest::of_write(&file, &commit.message, commit.asked_by)
        });
    }
}

fn queue_project_rename_commit(app: &mut Signex, from: &Path, to: &Path, old: &str, new: &str) {
    app.commit_project_rename_to_git(from, to, &rename_commit_message(old, new));
}
