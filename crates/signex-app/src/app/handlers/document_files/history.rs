//! History restore + reload-from-disk handlers. Split from `handlers/document_files.rs`.
//!
//! The restore itself (git rewrite plus re-reading the file) runs on a worker
//! (#859, `restore_job`); this file starts it and applies its result.

use iced::Task;
use signex_commands::admission::Subject;

use super::super::super::*;
use super::reload_sheet::{FinishedRead, ReadSource};
use super::restore_store::{self, RestoreRoute};
use crate::app::document_read::{Finished, ReadRequest};
use crate::app::restore_job::{
    EditStamp, RestoreFailure, RestoreJob, RestoreJobDocument, RestoreKind, RestoredFile, Revision,
};
use crate::app::state::document_kinds::{ReadAs, ReadTarget, document_kind_shown, install_read};
use crate::library::server_gate::ServerFeature;

#[cfg(any(test, feature = "__internal_tests"))]
impl Signex {
    /// Test seam: show the active tab's history as a finished load leaves it,
    /// then click Restore, so a test of the restore itself need not load a
    /// repository first. The guard has its own tests. The test adapter's
    /// `restore` gesture clicks through it (`crate::test_adapter`).
    pub(crate) fn click_restore_on_listed_history(&mut self, sha: &str) -> Task<Message> {
        let target = self.history_target_path();
        self.document_view.history.active_path = target;
        self.document_view.history.mode = crate::panels::history::HistoryRenderMode::Ready;
        self.handle_history_restore_clicked(sha)
    }
}

impl Signex {
    /// v0.22 Phase 8.5 — Resolve the active tab's path and project, then
    /// restore the user-picked SHA on a worker. Per kind: a schematic ends
    /// dirty, so the next Ctrl+S captures the restored content; a PCB ends
    /// clean and commits "Restore X"; so does a footprint or symbol. A
    /// restore whose file cannot be re-read drops the stale copy so a save
    /// cannot undo it.
    ///
    /// Best-effort: failures log a warning and surface as an error card;
    /// nothing destructive runs (the working tree changes only on a
    /// successful blob read + atomic write). The result is applied by
    /// [`Self::handle_history_restore_finished`].
    pub(crate) fn handle_history_restore_clicked(&mut self, sha: &str) -> Task<Message> {
        // Inside an undocked window's swap this is the window's tab, never
        // main's active one.
        let Some(active) = self.history_tab() else {
            return Task::none();
        };
        let full_path = active.path.clone();
        let Some(kind) = restore_kind_of(&active.kind) else {
            // The History panel offers no restore for a Project tab
            // (`history_target`); one that arrives anyway is refused before
            // anything is written, since the loaded project would not follow.
            log_project_restore_unsupported(&full_path);
            return Task::none();
        };
        if full_path.as_os_str().is_empty() {
            return Task::none();
        }
        // The panel lists no history for a library-server library; a restore
        // that arrives anyway has no git history to read from.
        if let Some(root) = server_library_of(&self.library, &active.kind) {
            self.refuse_server_library(&root, ServerFeature::HistoryRestore);
            return Task::none();
        }
        // A sha is only meaningful for the file whose list it came from:
        // restore only from a loaded list that was issued for this very
        // target (a window's panel can briefly show another file's rows).
        if !self.history_lists_target() {
            self.report_restore_failure(format!(
                "The history of {} is not loaded, so the restore was refused.",
                full_path.display()
            ));
            return Task::none();
        }
        // Rewriting a file that is being renamed or deleted would recreate it.
        if let Err(refusal) = self
            .refuse_while_path_op(&full_path, "restored")
            .and_then(|()| self.refuse_during_branch_switch(&full_path))
        {
            self.report_restore_failure(refusal.to_string());
            return Task::none();
        }
        // A restore rewrites a held file and replaces its document (#3076).
        if let Some(why) = self.refuse_if_leased(&full_path, crate::extension::EditKind::Edit) {
            self.report_restore_failure(why);
            return Task::none();
        }

        // Restoring replaces the in-memory document and its undo stack, so
        // unsaved edits would be gone for good: ask first (#110). The first
        // click arms the row's confirmation, the second one restores.
        if self.document_state.is_document_dirty(&full_path)
            && self.document_view.history.pending_restore.as_deref() != Some(sha)
        {
            self.document_view.history.pending_restore = Some(sha.to_owned());
            self.document_view.panel_ctx.history = self.document_view.history.clone();
            return Task::none();
        }
        self.document_view.history.pending_restore = None;
        self.document_view.panel_ctx.history = self.document_view.history.clone();

        // A restore writes the file; refuse while its project folder moves.
        if let Err(error) = self.refuse_while_project_moves(&full_path, "restore") {
            self.report_restore_failure(error.to_string());
            return Task::none();
        }

        // The repo the file's commits go to: the same project the commit queue
        // and the commit guard resolve, so a non-git project holding the file
        // further out never gets a repository started in it. A file no
        // git-enabled project holds falls back to the project that contains it
        // (a repository that exists with auto-commit off).
        let Some((project_root, rel_path)) = self
            .git_project_for(&full_path)
            .or_else(|| self.document_state.project_owning(&full_path))
            .and_then(|project| {
                // The path inside the folder is matched under the project's
                // own case folding, like the commit queue does.
                Some((
                    std::path::PathBuf::from(&project.data.dir),
                    Self::path_in_project(project, &full_path)?,
                ))
            })
        else {
            self.report_restore_failure(format!(
                "{} does not belong to an open project, so it has no history to restore.",
                full_path.display()
            ));
            return Task::none();
        };
        // A save still writing would be followed by its "Save X" commit,
        // which reads the file after this restore's write has landed and so
        // records the restored bytes under the save's label. Waiting for the
        // write is not enough: the save's completion queues that commit.
        // A restore through the store is registered as a save too: a second
        // click during it is answered below.
        let is_restoring = self.document_state.pending_restores.contains(&full_path);
        if !is_restoring && self.document_state.document_saves.is_saving(&full_path) {
            self.report_restore_failure(format!(
                "{} is still saving, so the restore was refused. Try again later",
                file_label(&full_path)
            ));
            return Task::none();
        }
        // A commit that holds the bytes it records (a document save, a
        // restore) is unaffected by this restore, but one that reads the file
        // when its worker starts (a primitive-editor save, say) would record
        // the restored bytes under its own label. Refuse until this file's
        // such commits are done; other files and bound commits do not matter.
        if self.has_unbound_commit_of(&full_path) {
            self.report_restore_failure(format!(
                "{} cannot be restored yet: a save is still being committed. Try again in a moment.",
                file_label(&full_path)
            ));
            return Task::none();
        }
        // Picked here: the worker cannot reach the kinds.
        let Some(kind) = ReadAs::of(kind) else {
            self.report_restore_failure(format!("{} was not restored", file_label(&full_path)));
            return Task::none();
        };
        let revision = Revision {
            project_root,
            rel_path,
            full_path,
            sha: sha.to_owned(),
            kind,
        };
        start_restore(self, revision)
    }

    /// Whether a queued or running commit of `path` reads the file when its
    /// worker starts (`VersionQueue::files_read_from_disk`). Resolved the
    /// way the commit queue resolves it: the deepest git-enabled owner of the
    /// file, compared under that project's case folding.
    fn has_unbound_commit_of(&self, path: &std::path::Path) -> bool {
        has_unbound_commit_of(self, path)
    }

    /// Refuse a save of a document whose History restore is still running:
    /// the write would race the restore's rewrite and re-read, and the
    /// loser's bytes would be installed or committed as the other's.
    pub(crate) fn refuse_save_while_restoring(&self, path: &std::path::Path) -> anyhow::Result<()> {
        refuse_save_while_restoring(self, path)
    }

    /// Re-read the active tab's file and apply it as a restore would. Tests
    /// only: the app itself reads on a worker.
    #[cfg(test)]
    pub(crate) fn reload_active_tab_from_disk(&mut self) {
        let idx = self.document_state.active_tab;
        let Some(tab) = self.document_state.tabs.get(idx) else {
            return;
        };
        let Some(kind) = restore_kind_of(&tab.kind).and_then(ReadAs::of) else {
            log_project_restore_unsupported(&tab.path);
            return;
        };
        let outcome = crate::app::restore_job::read_back(kind, &tab.path);
        let task = self.apply_reloaded(idx, outcome, None);
        crate::app::path_ops::settle_task(self, task);
    }

    /// Apply a finished restore - unless it went stale while it ran (the
    /// project or all documents were closed, or it was superseded). The
    /// result is installed into the restored file's own tab by index, so a
    /// tab the user switched away from is not activated and the active
    /// tab, tool and half-finished input stay as they are; the in-memory
    /// copy still follows the restored file, or the next save would undo it.
    pub(crate) fn handle_history_restore_finished(
        &mut self,
        request: ReadRequest,
        sha: &str,
        edit_stamp: EditStamp,
        result: Result<Box<RestoredFile>, RestoreFailure>,
        asked_by: Subject,
    ) -> Task<Message> {
        restore_finished(self, request, sha, edit_stamp, result, asked_by)
    }

    /// Apply the outcome of a restore whose read just finished, with no edit
    /// since it started.
    #[cfg(test)]
    pub(crate) fn apply_reloaded(
        &mut self,
        idx: usize,
        outcome: Result<RestoreJobDocument, RestoreFailure>,
        restored_bytes: Option<crate::app::state::CommitBytes>,
    ) -> Task<Message> {
        let path = self.document_state.tabs[idx].path.clone();
        let read = FinishedRead {
            read_from: self.document_state.edit_stamp(&path),
            source: ReadSource::Restore(restored_bytes),
        };
        self.apply_reloaded_reporting(idx, outcome, read).0
    }

    /// Whether the tab at `idx` has nothing unsaved.
    fn tab_holds_no_edits(&self, idx: usize) -> bool {
        tab_holds_no_edits(self, idx)
    }

    /// The file is back on disk: mark it dirty (the reload clears that where
    /// the loaded document matches disk) and log it.
    fn note_restored(&mut self, path: &std::path::Path, sha: &str) {
        note_restored(self, path, sha)
    }

    /// The tab was edited while the restore ran. The restored file is on
    /// disk; the unsaved edits stay in the tab rather than being replaced, and
    /// nothing is committed. The user chooses by saving or closing.
    fn report_restore_over_edits(&mut self, path: &std::path::Path, sha: &str) {
        report_restore_over_edits(self, path, sha)
    }

    /// The restore's result was not applied: its tab (or project) closed
    /// while it ran, or the document has unsaved edits (`has_edits`: a
    /// reopened tab, or a draft parked when its tab closed). Nothing in memory follows the file, so say what the file
    /// is and what a save would do.
    fn report_restore_without_tab(
        &self,
        path: &std::path::Path,
        sha: &str,
        result: &Result<Box<RestoredFile>, RestoreFailure>,
        has_edits: bool,
    ) {
        report_restore_without_tab(self, path, sha, result, has_edits)
    }

    /// A History restore did not happen: log it and raise the error card
    /// so the click is not silently ignored (#110).
    fn report_restore_failure(&mut self, message: String) {
        report_restore_failure(self, message)
    }

    /// Install the restored file into the tab at `idx` (the restored file's
    /// own tab, which need not be the active one), or drop the stale copy
    /// when it could not be loaded.
    ///
    /// The kind of document does both (`FileReader`, `reload_install.rs`). A
    /// Library Browser and a Component Editor reload from the mounted
    /// library adapter (still on the UI thread; it needs the adapter).
    ///
    /// Returns whether the document was installed (false when a failure card
    /// replaced it or a schematic's new engine could not start and the older
    /// one was kept) and whether a repair left it differing from its file.
    pub(super) fn install_reload_outcome(
        &mut self,
        idx: usize,
        outcome: Result<RestoreJobDocument, RestoreFailure>,
        read: FinishedRead,
    ) -> (Task<Message>, bool, bool) {
        install_reload_outcome(self, idx, outcome, read)
    }

    /// Reload-after-restore for `.snxlib` tabs. The restore rewrote the
    /// library's files, so the tables are re-read on the blocking pool
    /// through a freshly opened `LocalGitAdapter` (the mounted adapter's
    /// git2 caches are stale); the caches update when the read lands
    /// (`handle_refresh_finished`, `RefreshFollowUp::HistoryRestored`).
    /// Bails early if no library is open at this path; failures log and
    /// leave the cache as it was.
    fn reload_library_tab(&mut self, kind: &crate::app::TabKind) -> Task<Message> {
        reload_library_tab(self, kind)
    }

    /// Queue the project git commit for the restore, so a clean tab does not
    /// leave the restored revision uncommitted. With the bytes the restore
    /// wrote the commit records exactly that revision; without them (a test
    /// re-reading the file) it commits the file as it is when the worker runs.
    fn commit_restore(
        &mut self,
        path: &std::path::Path,
        restored: Option<crate::app::state::CommitBytes>,
    ) {
        commit_restore(self, path, restored)
    }
}

/// Claim the document of `revision` and restore it on a worker, by the route
/// its kind writes through.
fn start_restore(app: &mut Signex, revision: Revision) -> Task<Message> {
    let path = revision.full_path.clone();
    let still_running = |path: &std::path::Path| {
        crate::diagnostics::log_warning(format!(
            "[git] restore: A History restore of {} is still running",
            file_label(path)
        ));
        Task::none()
    };
    // A second click while this document's restore is running does
    // nothing; the first one's completion is the only one applied.
    if app.document_state.pending_restores.contains(&path) {
        return still_running(&path);
    }
    let route = match restore_store::admit_restore(app, &path, revision.kind) {
        Ok(route) => route,
        Err(refused) => {
            restore_store::report_refused(app, &refused);
            return Task::none();
        }
    };
    let Some(generation) = app.document_state.pending_restores.begin(path.clone()) else {
        return still_running(&path);
    };
    let edit_stamp = app.document_state.edit_stamp(&path);
    let request = ReadRequest { path, generation };
    let (asked_by, claim) = match route {
        RestoreRoute::Library(asked_by, claim) => (asked_by, claim),
        RestoreRoute::Store(save) => {
            let asked = restore_store::AskedRestore {
                request,
                edit_stamp,
                revision,
            };
            return restore_store::begin_store_restore(app, *save, asked);
        }
    };
    let sha = revision.sha.clone();
    let job = RestoreJob { revision, claim };
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || job.run())
                .await
                .unwrap_or_else(|e| {
                    Err(RestoreFailure::NotRestored(format!(
                        "The restore worker failed: {e}"
                    )))
                })
        },
        move |result| {
            Message::File(FileMsg::HistoryRestoreFinished {
                request,
                sha,
                edit_stamp,
                result,
                asked_by,
            })
        },
    )
}

fn refuse_save_while_restoring(app: &Signex, path: &std::path::Path) -> anyhow::Result<()> {
    app.document_state.refuse_save_while_restoring(path)
}

fn has_unbound_commit_of(app: &Signex, path: &std::path::Path) -> bool {
    use crate::app::state::scope::path_key_with;
    let Some(project) = app.git_project_for(path) else {
        return false;
    };
    let root = std::path::Path::new(&project.data.dir);
    let Some(rel) = Signex::path_in_project(project, path) else {
        return false;
    };
    let wanted = path_key_with(&rel, project.case_fold);
    (app.document_state.version_queue.files_read_from_disk())
        .any(|file| file.root == root && path_key_with(&file.path, project.case_fold) == wanted)
}

/// Apply a finished restore ([`Signex::handle_history_restore_finished`]);
/// its commit goes as `asked_by`.
pub(super) fn restore_finished(
    app: &mut Signex,
    request: ReadRequest,
    sha: &str,
    edit_stamp: EditStamp,
    result: Result<Box<RestoredFile>, RestoreFailure>,
    asked_by: Subject,
) -> Task<Message> {
    let path = request.path;
    let finished = app
        .document_state
        .pending_restores
        .finish_claim(&path, request.generation);
    if finished == Finished::Cancelled {
        log_cancelled_restore_finished(&path, sha, &result);
    }
    let tab_idx = app.document_state.tabs.iter().position(|t| t.path == path);
    let wrote = (result.as_ref()).map_or_else(RestoreFailure::may_have_written, |_| true);
    // A cancelled restore may meet a tab reopened for the same file. If
    // that tab holds no edits, the restored file is what it should show:
    // apply the result to it. An edited one keeps its edits.
    let reopened_clean = finished == Finished::Cancelled
        && wrote
        && tab_idx.is_some_and(|i| app.tab_holds_no_edits(i));
    let Some(idx) = tab_idx.filter(|_| finished == Finished::Current || reopened_clean) else {
        restore_not_applied(app, &path, sha, &result, tab_idx.is_some());
        return Task::none();
    };
    match &result {
        Err(RestoreFailure::DiskChanged(drift)) => {
            restore_found_disk_drift(app, path, *drift);
            return Task::none();
        }
        Err(RestoreFailure::Unanswered(why)) => {
            restore_not_answered(app, &path, why);
            return Task::none();
        }
        _ => {}
    }
    if finished == Finished::Current && wrote && app.document_state.edit_stamp(&path) != edit_stamp
    {
        app.report_restore_over_edits(&path, sha);
        return Task::none();
    }
    // A tab reopened while the cancelled restore ran holds no edits: what it
    // shows now is what the restored file replaces.
    let read_from = if reopened_clean {
        app.document_state.edit_stamp(&path)
    } else {
        edit_stamp
    };
    let land = |app: &mut Signex, outcome, restored| {
        app.note_restored(&path, sha);
        let read = FinishedRead {
            read_from,
            source: ReadSource::Restore(restored),
        };
        // Installs by tab index and path, so the user's active tab, tool and
        // half-finished input stay as they are.
        let (task, ..) = app.apply_reloaded_reporting(idx, outcome, read);
        app.refresh_panel_ctx();
        task
    };
    let mut tasks = Vec::new();
    match result {
        Err(RestoreFailure::NotRestored(message)) => app.report_restore_failure(message),
        Err(failure) => tasks.push(land(app, Err(failure), None)),
        Ok(restored) => {
            let RestoredFile { document, bytes } = *restored;
            let restored = crate::app::state::CommitBytes {
                bytes,
                sequence: 0,
                asked_by: Some(asked_by),
            };
            tasks.push(land(app, Ok(document), Some(restored)));
        }
    }
    // The file was rewritten and the document replaced, so a recovery
    // copy this run wrote holds the edits the restore discarded, and so
    // does one an earlier run left that a recovery Restore adopted
    // (`adopt_on_disk`). An earlier run's copy nobody adopted, deferred
    // or not, is left for the next open to compare. The replacement
    // engine has its own revision, so the next tick writes the restored
    // document without waiting on the old stamp.
    if wrote {
        tasks.push(app.autosave_after_disk_write(&path));
    }
    Task::batch(tasks)
}

/// The restore's tab, project or all documents closed while it ran: the file
/// may still have been rewritten, so say so.
fn restore_not_applied(
    app: &mut Signex,
    path: &std::path::Path,
    sha: &str,
    result: &Result<Box<RestoredFile>, RestoreFailure>,
    is_open: bool,
) {
    tracing::debug!(path = %path.display(), "stale history restore");
    let wrote = (result.as_ref()).map_or_else(RestoreFailure::may_have_written, |_| true);
    // Edits survive a closed tab as a parked draft, so unsaved work
    // is judged by the dirty marker, not only by an open tab.
    let has_edits = wrote && (is_open || app.document_state.is_document_dirty(path));
    if wrote {
        keep_as_unsaved(app, path);
        // Held or not, the rewritten file is a change (ADR-0008 D7).
        app.document_state.note_document_changed(path);
    }
    app.report_restore_without_tab(path, sha, result, has_edits);
}

/// The file holds, or may hold, the restored revision, but the sheet, board
/// or block diagram that survives (open, or parked with its edits) was not given it:
/// its save point names the file as it was before the restore, so undoing
/// back to it must not read clean.
fn keep_as_unsaved(app: &mut Signex, path: &std::path::Path) {
    if let Some(engine) = app.document_state.engines.get_mut(path) {
        engine.forget_save_point();
        app.document_state.mark_document_dirty(path);
    }
    if app.document_state.holds_pcb(path) {
        app.document_state.forget_board_save_point(path);
        app.document_state.mark_document_dirty(path);
    }
    app.document_state.forget_block_diagram_save_point(path);
}

/// The file is not the version the open document was read from or saved as:
/// nothing was restored, and the card asks as it does for a save.
fn restore_found_disk_drift(
    app: &mut Signex,
    path: std::path::PathBuf,
    drift: crate::persist::DiskDrift,
) {
    crate::diagnostics::log_warning(format!(
        "[git] restore: {} {}; not restored, the open document is kept",
        file_label(&path),
        drift.describe()
    ));
    let card = crate::app::state::ErrorNotice::disk_changed(path, drift);
    app.document_view.raise_or_queue_notice(card);
}

/// Whether the file was restored is not known: the open document is kept as
/// unsaved, so neither version is taken for the other.
fn restore_not_answered(app: &mut Signex, path: &std::path::Path, why: &str) {
    keep_as_unsaved(app, path);
    app.document_state.note_document_changed(path);
    app.report_restore_failure(format!(
        "It is not known whether {} was restored. The open document was kept, unsaved: \
             save it to keep it, or close it without saving to see what the file holds. {why}",
        file_label(path)
    ));
}

fn tab_holds_no_edits(app: &Signex, idx: usize) -> bool {
    let Some(tab) = app.document_state.tabs.get(idx) else {
        return false;
    };
    !app.document_state.is_document_dirty(&tab.path)
}

fn note_restored(app: &mut Signex, path: &std::path::Path, sha: &str) {
    app.document_state.mark_document_dirty(path);
    let shown = app
        .document_state
        .project_owning(path)
        .and_then(|project| Signex::path_in_project(project, path))
        .unwrap_or_else(|| path.to_path_buf());
    crate::diagnostics::log_info(format!("[git] restored {} to {sha}", shown.display()));
}

fn report_restore_over_edits(app: &mut Signex, path: &std::path::Path, sha: &str) {
    // The file holds the restored revision, not the one the engine's save
    // point names.
    if let Some(engine) = app.document_state.engines.get_mut(path) {
        engine.forget_save_point();
    }
    app.document_state.forget_board_save_point(path);
    app.document_state.forget_block_diagram_save_point(path);
    app.document_state.mark_document_dirty(path);
    app.report_restore_failure(format!(
        "{} was edited while its restore to {sha} ran, so the unsaved edits were kept and \
             the restored file was not loaded or committed. The file on disk is the restored \
             revision: saving will overwrite it, closing without saving keeps it.",
        path.display()
    ));
}

fn report_restore_without_tab(
    _app: &Signex,
    path: &std::path::Path,
    sha: &str,
    result: &Result<Box<RestoredFile>, RestoreFailure>,
    has_edits: bool,
) {
    let name = file_label(path);
    let text = match result {
        Err(RestoreFailure::NotRestored(message)) => message.clone(),
        Err(failure @ RestoreFailure::DiskChanged(_)) => {
            format!("{name} {}; it was not restored", failure.reason())
        }
        Err(RestoreFailure::Unanswered(why)) => {
            format!("it is not known whether {name} was restored to {sha}: {why}")
        }
        _ if has_edits => format!(
            "{name} has unsaved edits but its file is now at {sha}; saving overwrites that restore"
        ),
        _ => format!(
            "{} was restored to {sha} on disk, but its tab or project was closed before the restore \
                 finished. The restored file was not committed to version control.",
            path.display()
        ),
    };
    crate::diagnostics::log_warning(format!("[git] restore: {text}"));
}

pub(super) fn report_restore_failure(app: &mut Signex, message: String) {
    crate::diagnostics::log_warning(format!("[git] restore: {message}"));
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::restore(
        crate::app::state::untranslated(message),
    ));
}

fn install_reload_outcome(
    app: &mut Signex,
    idx: usize,
    outcome: Result<RestoreJobDocument, RestoreFailure>,
    read: FinishedRead,
) -> (Task<Message>, bool, bool) {
    let Some(tab) = app.document_state.tabs.get(idx) else {
        return (Task::none(), false, false);
    };
    let (path, kind) = (tab.path.clone(), tab.kind.clone());
    let document = match outcome {
        Ok(document) => document,
        Err(RestoreFailure::NotReloaded { why, unreadable }) => {
            let card = restore_reload_card(&path, &why, unreadable);
            return (drop_unread(app, idx, &path, &kind, card), false, false);
        }
        Err(failure) => {
            app.report_restore_failure(failure.reason());
            return (Task::none(), false, false);
        }
    };
    // A library is no document: its tab reads it again.
    if matches!(document, RestoreJobDocument::Library) {
        return (app.reload_library_tab(&kind), true, false);
    }
    let (restored, disk) = match read.source {
        ReadSource::Restore(bytes) => (Some(bytes), None),
        ReadSource::Disk(hash) => (None, Some(hash)),
    };
    let at = ReadTarget {
        path: &path,
        tab: idx,
        read_from: read.read_from,
        disk,
    };
    let Ok(landed) = install_read(app, document, at) else {
        crate::diagnostics::log_warning(format!(
            "[reload] {} was read, but no kind of document takes it; nothing was replaced",
            file_label(&path)
        ));
        return (Task::none(), false, false);
    };
    if let Some(bytes) = restored
        && landed.commits
    {
        app.commit_restore(&path, bytes);
    }
    (Task::none(), landed.is_installed, landed.is_repaired)
}

/// The file of the tab at `idx`, a tab of `kind`, was restored and cannot be
/// read: its kind drops the open document and says `card`.
fn drop_unread(
    app: &mut Signex,
    idx: usize,
    path: &std::path::Path,
    kind: &crate::app::TabKind,
    card: String,
) -> Task<Message> {
    if let Some(ReadAs::File(reader)) = restore_kind_of(kind).and_then(ReadAs::of) {
        return reader.drop_unread(app, idx, path, card);
    }
    super::reload_install::drop_unread_primitive(app, path, card);
    Task::none()
}

fn reload_library_tab(app: &mut Signex, kind: &crate::app::TabKind) -> Task<Message> {
    let lib_path = match kind {
        crate::app::TabKind::LibraryBrowser(p) => p.clone(),
        crate::app::TabKind::ComponentEditor(c) => c.library_path.clone(),
        _ => return Task::none(),
    };
    if app.library.library_at(&lib_path).is_none() {
        crate::diagnostics::log_warning(format!(
            "[reload] LibraryBrowser tab {} has no open library to refresh",
            lib_path.display()
        ));
        return Task::none();
    }
    let refresh = crate::library::refresh::refresh_task_from(
        app,
        &lib_path,
        crate::library::refresh::RefreshFollowUp::HistoryRestored,
        crate::library::refresh::RefreshSource::Reopened,
    );
    app.refresh_panel_ctx();
    refresh
}

fn commit_restore(
    app: &mut Signex,
    path: &std::path::Path,
    restored: Option<crate::app::state::CommitBytes>,
) {
    let label = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let message = format!("Restore {label}");
    app.commit_restore_to_project_git(path, &message, restored);
}

/// Error-card text for a restore whose file could not be loaded back.
/// Reopening only helps when the read failed; a parse or empty-content
/// failure would read the same bytes again.
fn restore_reload_card(path: &std::path::Path, why: &str, unreadable: bool) -> String {
    let advice = if unreadable {
        "Close and reopen the tab once the file can be read."
    } else {
        "Reopening would read the same bytes again; restore a different revision instead."
    };
    format!(
        "{} was restored but {why}. The restored file was not committed to version control. {advice}",
        path.display()
    )
}

/// The `.snxlib` of the library-server library a Library Browser or
/// Component Editor tab belongs to; `None` for any other tab or library.
fn server_library_of(
    library: &crate::library::state::LibraryState,
    kind: &crate::app::TabKind,
) -> Option<std::path::PathBuf> {
    let root = match kind {
        crate::app::TabKind::LibraryBrowser(path) => path,
        crate::app::TabKind::ComponentEditor(editor) => &editor.library_path,
        _ => return None,
    };
    library.is_server_library_at(root).then(|| root.clone())
}

/// The file's name for a Messages line, or the whole path without one.
fn file_label(path: &std::path::Path) -> String {
    path.file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// A cancelled restore's worker has reported, so saves of the file are
/// allowed again. Short: the Messages panel keeps only the first 157 bytes.
fn log_cancelled_restore_finished(
    path: &std::path::Path,
    sha: &str,
    result: &Result<Box<RestoredFile>, RestoreFailure>,
) {
    let name = file_label(path);
    let outcome = match result {
        Err(RestoreFailure::Unanswered(_)) => "without an answer",
        Err(failure) if !failure.may_have_written() => "without writing",
        _ => "after writing",
    };
    crate::diagnostics::log_warning(format!(
        "[git] restore: A cancelled restore of {name} to {sha} finished {outcome}; saves are allowed again"
    ));
}

/// What a restore reads back for a tab of `kind`, as its document kind says.
/// A Library Browser shows no document and is restored as its library; a
/// Gerber Viewer shows none either, and its files are only read.
pub(crate) fn restore_kind_of(kind: &crate::app::TabKind) -> Option<RestoreKind> {
    if matches!(kind, crate::app::TabKind::LibraryBrowser(_)) {
        return Some(RestoreKind::Library);
    }
    document_kind_shown(kind)?.restored_as(kind)
}

fn log_project_restore_unsupported(path: &std::path::Path) {
    crate::diagnostics::log_warning(format!(
        "[reload] {} was not restored: restoring a project file from History is not \
         supported; close and reopen the project",
        path.display()
    ));
}
