//! History restore + reload-from-disk handlers. Split from `handlers/document_files.rs`.
//!
//! The restore itself (git rewrite plus re-reading the file) runs on a worker
//! (#859, `restore_job`); this file starts it and applies its result.

use iced::Task;
use signex_commands::admission::Subject;

use super::super::super::*;
use super::restore_store::{self, RestoreRoute};
use crate::app::document_read::{Finished, ReadRequest};
use crate::app::restore_job::{
    EditStamp, RestoreFailure, RestoreJob, RestoreJobDocument, RestoreKind, RestoredFile, Revision,
};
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
        // records the restored bytes under the save's label. Only the worker
        // that restores a symbol, a footprint or a library also waits for the
        // save, and waiting is not enough: the save's completion queues that
        // commit only after the wait returns.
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
    /// worker starts (see `DocumentState::unbound_git_commits`). Resolved the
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
        let Some(kind) = restore_kind_of(&tab.kind) else {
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
    /// Per-tab-kind:
    /// - **Schematic**: replace the engine's sheet without resetting the
    ///   camera (the user's pan/zoom is preserved across a restore).
    /// - **PCB**: replace the tab's cached board, refresh the renderer
    ///   snapshot, and commit the on-disk bytes as they are.
    /// - **FootprintEditor / SymbolEditor**: replace the editor state and
    ///   clear the canvas cache.
    /// - **BlockDiagram**: replace the held diagram with the restored one,
    ///   clean and with a new history (`install_restored_block_diagram`).
    /// - **LibraryBrowser / ComponentEditor**: reload from the mounted
    ///   library adapter (still on the UI thread; it needs the adapter).
    pub(crate) fn apply_reloaded(
        &mut self,
        idx: usize,
        outcome: Result<RestoreJobDocument, RestoreFailure>,
        restored_bytes: Option<crate::app::state::CommitBytes>,
    ) -> Task<Message> {
        apply_reloaded(self, idx, outcome, restored_bytes)
    }

    /// [`Self::apply_reloaded`] plus whether the reloaded document was
    /// installed (`commit` false installs without a "Restore" commit: a
    /// disk-conflict Reload restores nothing): false when a failure card replaced it or a schematic's new
    /// engine could not start and the older one was kept.
    pub(super) fn install_reload_outcome(
        &mut self,
        idx: usize,
        outcome: Result<RestoreJobDocument, RestoreFailure>,
        restored_bytes: Option<crate::app::state::CommitBytes>,
        commit: bool,
    ) -> (Task<Message>, bool, bool) {
        let Some(tab) = self.document_state.tabs.get(idx) else {
            return (Task::none(), false, false);
        };
        let mut document_installed = true;
        let mut document_repaired = false;
        let path = tab.path.clone();
        let kind = tab.kind.clone();
        match outcome {
            Err(RestoreFailure::NotReloaded { why, unreadable }) => {
                let mut closing = Task::none();
                match kind {
                    crate::app::TabKind::Schematic => {
                        self.fail_schematic_reload(&path, idx, &why, unreadable)
                    }
                    crate::app::TabKind::Pcb => self.fail_pcb_reload(&path, idx, &why, unreadable),
                    crate::app::TabKind::BlockDiagram(_) => {
                        closing = self.fail_block_diagram_reload(&path, idx, &why, unreadable)
                    }
                    _ => self.fail_primitive_reload(&path, &why, unreadable),
                }
                return (closing, false, false);
            }
            Err(failure) => {
                self.report_restore_failure(failure.reason());
                return (Task::none(), false, false);
            }
            Ok(RestoreJobDocument::Schematic(sheet)) => {
                (document_installed, document_repaired) =
                    self.install_reloaded_schematic(idx, &path, *sheet, commit, restored_bytes);
            }
            Ok(RestoreJobDocument::Pcb(mut board)) => {
                crate::app::load_gateway::report_unusable_zone_holes(&path, &board);
                let repaired = crate::app::sheet_repairs::take_and_log_board(&path, &mut board);
                document_repaired = repaired;
                // A board read from disk ends its sketch mode (#2234).
                self.end_board_sketch_of(&path);
                self.document_state.set_pcb_board(idx, *board);
                if idx == self.document_state.active_tab {
                    // Refresh canvas; preserve camera (don't fit-to-board).
                    self.show_loaded_board(false, false);
                }
                // The tab now matches disk. Leaving it dirty would let Ctrl+S
                // re-encode the board and drop the restored file's comments
                // and formatting, so commit the on-disk bytes as they are.
                // A board repaired on load (#1886) is the exception: the file
                // does not hold the repair, so the tab stays modified.
                self.set_reloaded_dirty(&path, repaired);
                if commit && !repaired {
                    self.commit_restore(&path, restored_bytes);
                }
            }
            Ok(RestoreJobDocument::Footprint(file)) => {
                let snap_disabled = !self.ui_state.snap_enabled;
                let state = crate::app::FootprintDocument::reloaded(path.clone(), *file)
                    .with_global_snap_disabled(snap_disabled);
                // A load repair makes the reloaded editor differ from disk, so
                // it is dirty; otherwise it matches disk and the stale marker
                // must go, or quit would not offer to save the repair (or
                // would ask about a file that matches disk).
                let dirty = state.is_dirty();
                // A disk-conflict Reload keeps it modified too (#3197).
                document_repaired = dirty;
                self.warn_if_cascade_owed(&path);
                self.document_state
                    .footprint_editors
                    .insert(path.clone(), state);
                self.set_reloaded_dirty(&path, dirty);
                if let Some(editor) = self.document_state.footprint_editors.get_mut(&path) {
                    editor.gui.canvas_cache.clear();
                }
                if commit {
                    self.commit_restore(&path, restored_bytes);
                }
            }
            Ok(RestoreJobDocument::Symbol(file)) => {
                let mut state = crate::app::SymbolDocument::new(path.clone(), *file);
                // Carry the counter over so a delete warning raised on the
                // replaced editor reads stale (#1903).
                let carried = self
                    .document_state
                    .symbol_editors
                    .get(&path)
                    .map(|old| old.draft.history_generation + 1);
                state.draft.history_generation =
                    carried.unwrap_or_else(|| self.document_state.next_symbol_history_base());
                self.warn_if_cascade_owed(&path);
                self.document_state
                    .symbol_editors
                    .insert(path.clone(), state);
                // The reloaded editor is clean, so the stale dirty marker must
                // go or quit asks about a file that matches disk.
                self.set_reloaded_dirty(&path, false);
                if commit {
                    self.commit_restore(&path, restored_bytes);
                }
            }
            Ok(RestoreJobDocument::BlockDiagram(read)) => {
                // The diagram now is the restored file: clean, with a new
                // history, and nothing for a save to put back.
                self.install_restored_block_diagram(&path, *read);
                if commit {
                    self.commit_restore(&path, restored_bytes);
                }
            }
            Ok(RestoreJobDocument::Library) => {
                return (self.reload_library_tab(&kind), true, false);
            }
        }
        (Task::none(), document_installed, document_repaired)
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

    /// A restored sheet was just installed (`installed`) or the install
    /// failed and an older engine still sits at `path`: only a fresh engine
    /// is marked saved, reads clean and gets its "Restore" commit (#2668).
    /// A sheet repaired on load stays modified: the caller marks it again.
    pub(crate) fn settle_restored_schematic(
        &mut self,
        path: &std::path::Path,
        installed: bool,
        commit: bool,
        restored_bytes: Option<crate::app::state::CommitBytes>,
    ) {
        settle_restored_schematic(self, path, installed, commit, restored_bytes)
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

    /// A restored footprint/symbol could not be loaded into its editor. The
    /// editor in memory is the pre-restore one, so drop it (a save then
    /// finds nothing to write and cannot overwrite the restored bytes), clear
    /// the dirty marker set for the restore, and raise the error card.
    /// `unreadable` is true for an IO error, where reopening can help.
    fn fail_primitive_reload(&mut self, path: &std::path::Path, why: &str, unreadable: bool) {
        fail_primitive_reload(self, path, why, unreadable)
    }

    /// Same as [`Self::fail_primitive_reload`] for a block diagram: the
    /// diagram in memory is the pre-restore one and is what a save would
    /// write over the restored file, so drop it and close its tab (a tab
    /// with no diagram shows nothing). The restored file is not touched.
    fn fail_block_diagram_reload(
        &mut self,
        path: &std::path::Path,
        idx: usize,
        why: &str,
        unreadable: bool,
    ) -> Task<Message> {
        fail_block_diagram_reload(self, path, idx, why, unreadable)
    }

    /// Same as [`Self::fail_primitive_reload`] for a schematic: the engine
    /// still holds the pre-restore sheet and is what Ctrl+S serialises, so
    /// drop it. Saving then has no open schematic to write.
    fn fail_schematic_reload(
        &mut self,
        path: &std::path::Path,
        active_idx: usize,
        why: &str,
        unreadable: bool,
    ) {
        fail_schematic_reload(self, path, active_idx, why, unreadable)
    }

    /// Same for a PCB: the tab's cached board is the pre-restore one and
    /// is what Ctrl+S would encode, so drop it (a save then refuses) and
    /// stop the canvas drawing it.
    fn fail_pcb_reload(
        &mut self,
        path: &std::path::Path,
        active_idx: usize,
        why: &str,
        unreadable: bool,
    ) {
        fail_pcb_reload(self, path, active_idx, why, unreadable)
    }

    /// Install a sheet read back from disk (Reload, History restore) into the
    /// tab at `idx`, report what loading repaired, and decide the dirty mark.
    /// Returns whether a repair left the sheet differing from its file, so a
    /// caller that cleans the document afterwards can keep it modified.
    pub(crate) fn install_reloaded_schematic(
        &mut self,
        idx: usize,
        path: &std::path::Path,
        sheet: signex_types::schematic::SchematicSheet,
        commit: bool,
        restored_bytes: Option<crate::app::state::CommitBytes>,
    ) -> (bool, bool) {
        install_reloaded_schematic(self, idx, path, sheet, commit, restored_bytes)
    }

    /// Records whether a document just reloaded from disk is dirty. Every
    /// reload arm goes through here so a stale marker cannot outlive the
    /// reload (#780).
    fn set_reloaded_dirty(&mut self, path: &std::path::Path, dirty: bool) {
        set_reloaded_dirty(self, path, dirty)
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
    let edit_stamp = app.edit_stamp(&path);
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
    let job = RestoreJob {
        revision,
        saves: app.document_state.document_saves.barrier(),
        claim,
    };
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
    app.document_state
        .unbound_git_commits
        .iter()
        .any(|(commit_root, commit_rel)| {
            commit_root == root && path_key_with(commit_rel, project.case_fold) == wanted
        })
}

fn refuse_save_while_restoring(app: &Signex, path: &std::path::Path) -> anyhow::Result<()> {
    app.refuse_during_branch_switch(path)?;
    if !app.document_state.pending_restores.contains(path) {
        return Ok(());
    }
    anyhow::bail!(
        "A History restore of {} is still running, so the save was refused",
        file_label(path)
    )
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
    // The restore wrote these exact bytes outside the save ledger: the
    // next save compares with them, not with what the sheet was opened from.
    if let Ok(restored) = &result
        && matches!(
            restored.document,
            RestoreJobDocument::Schematic(_)
                | RestoreJobDocument::Pcb(_)
                | RestoreJobDocument::BlockDiagram(_)
        )
    {
        app.record_disk_baseline(&path, crate::persist::ContentHash::of(&restored.bytes));
    }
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
    if finished == Finished::Current && wrote && app.edit_stamp(&path) != edit_stamp {
        app.report_restore_over_edits(&path, sha);
        return Task::none();
    }
    // `apply_reloaded` installs by tab index and path, so the user's
    // active tab, tool and half-finished input stay as they are.
    let mut tasks = Vec::new();
    match result {
        Err(RestoreFailure::NotRestored(message)) => app.report_restore_failure(message),
        Err(failure) => {
            app.note_restored(&path, sha);
            tasks.push(app.apply_reloaded(idx, Err(failure), None));
            app.refresh_panel_ctx();
        }
        Ok(restored) => {
            let RestoredFile { document, bytes } = *restored;
            app.note_restored(&path, sha);
            let restored = crate::app::state::CommitBytes {
                bytes,
                sequence: 0,
                asked_by: Some(asked_by),
            };
            tasks.push(app.apply_reloaded(idx, Ok(document), Some(restored)));
            app.refresh_panel_ctx();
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

fn report_restore_failure(app: &mut Signex, message: String) {
    crate::diagnostics::log_warning(format!("[git] restore: {message}"));
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::restore(
        crate::app::state::untranslated(message),
    ));
}

fn apply_reloaded(
    app: &mut Signex,
    idx: usize,
    outcome: Result<RestoreJobDocument, RestoreFailure>,
    restored_bytes: Option<crate::app::state::CommitBytes>,
) -> Task<Message> {
    app.apply_reloaded_reporting(idx, outcome, restored_bytes, true)
        .0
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
        &mut app.library,
        &lib_path,
        crate::library::refresh::RefreshFollowUp::HistoryRestored,
        crate::library::refresh::RefreshSource::Reopened,
    );
    app.refresh_panel_ctx();
    refresh
}

fn settle_restored_schematic(
    app: &mut Signex,
    path: &std::path::Path,
    installed: bool,
    commit: bool,
    restored_bytes: Option<crate::app::state::CommitBytes>,
) {
    // The restored bytes are on disk and are what the engine holds.
    app.mark_installed_engine_saved(path, installed);
    // The older engine still holds what it held before the restore.
    if !installed {
        return;
    }
    // The tab matches disk, editable or read-only (#1402), so it reads
    // clean and the restored bytes are committed as they are, as the
    // PCB, footprint and symbol restores do (#1025).
    app.set_reloaded_dirty(path, false);
    if commit {
        app.commit_restore(path, restored_bytes);
    }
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

fn fail_primitive_reload(app: &mut Signex, path: &std::path::Path, why: &str, unreadable: bool) {
    app.warn_if_cascade_owed(path);
    app.document_state.footprint_editors.remove(path);
    app.document_state.symbol_editors.remove(path);
    app.set_reloaded_dirty(path, false);
    app.report_restore_failure(restore_reload_card(path, why, unreadable));
}

fn fail_block_diagram_reload(
    app: &mut Signex,
    path: &std::path::Path,
    idx: usize,
    why: &str,
    unreadable: bool,
) -> Task<Message> {
    app.document_state.drop_block_diagram(path);
    app.document_view.block_diagrams.remove(path);
    app.report_restore_failure(restore_reload_card(path, why, unreadable));
    app.close_block_diagram_tab(idx, false)
}

fn fail_schematic_reload(
    app: &mut Signex,
    path: &std::path::Path,
    active_idx: usize,
    why: &str,
    unreadable: bool,
) {
    if active_idx == app.document_state.active_tab {
        app.discard_state_of_replaced_engine();
    }
    app.document_state.remove_engine(path);
    app.set_reloaded_dirty(path, false);
    app.report_restore_failure(restore_reload_card(path, why, unreadable));
}

fn fail_pcb_reload(
    app: &mut Signex,
    path: &std::path::Path,
    active_idx: usize,
    why: &str,
    unreadable: bool,
) {
    app.end_board_sketch_of(path);
    app.document_state.drop_pcb_board(active_idx);
    app.set_reloaded_dirty(path, false);
    if active_idx == app.document_state.active_tab {
        app.show_empty_document(false);
    }
    app.report_restore_failure(restore_reload_card(path, why, unreadable));
}

fn install_reloaded_schematic(
    app: &mut Signex,
    idx: usize,
    path: &std::path::Path,
    mut sheet: signex_types::schematic::SchematicSheet,
    commit: bool,
    restored_bytes: Option<crate::app::state::CommitBytes>,
) -> (bool, bool) {
    crate::app::load_gateway::report_unrecognized_sheet_size(path, &sheet.paper_size);
    let repaired = crate::app::sheet_repairs::log_sheet_repairs(path, &sheet.take_load_repairs())
        && !sheet.is_read_only();
    let installed = if idx == app.document_state.active_tab {
        app.discard_state_of_replaced_engine();
        let installed = app.apply_loaded_schematic(Some(sheet), true, false, false);
        // Undocked windows on this sheet were redrawn by that;
        // their selections point into the old engine too.
        app.refresh_slots_from_engine(
            path,
            false,
            crate::schematic_runtime::RenderInvalidation::FULL,
            true,
        );
        installed
    } else {
        let result = app.engine_for_sheet_behind_tab(path, sheet);
        let install = app.document_state.replace_engine_at(path, result);
        app.project_replaced_engine(path, install)
    };
    app.settle_restored_schematic(path, installed, commit, restored_bytes);
    // The file still holds what was repaired: not what the engine holds.
    let repaired = installed && repaired;
    if repaired {
        app.set_reloaded_dirty(path, true);
    }
    (installed, repaired)
}

fn set_reloaded_dirty(app: &mut Signex, path: &std::path::Path, dirty: bool) {
    if dirty {
        app.document_state.mark_document_dirty(path);
    } else {
        app.document_state.mark_document_clean(path);
    }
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

/// What a restore reads back for `kind`; `None` for a Project tab, whose
/// `.snxprj` is never restored from History.
fn restore_kind_of(kind: &crate::app::TabKind) -> Option<RestoreKind> {
    match kind {
        crate::app::TabKind::Schematic => Some(RestoreKind::Schematic),
        crate::app::TabKind::Pcb => Some(RestoreKind::Pcb),
        crate::app::TabKind::PolygonManager | crate::app::TabKind::LengthMatching => None,
        crate::app::TabKind::FootprintEditor(_) => Some(RestoreKind::Footprint),
        crate::app::TabKind::SymbolEditor(_) => Some(RestoreKind::Symbol),
        crate::app::TabKind::BlockDiagram(_) => Some(RestoreKind::BlockDiagram),
        // Fabrication files are read, never written: nothing to restore.
        crate::app::TabKind::GerberViewer | crate::app::TabKind::OutputJob => None,
        crate::app::TabKind::LibraryBrowser(_) | crate::app::TabKind::ComponentEditor(_) => {
            Some(RestoreKind::Library)
        }
        crate::app::TabKind::Project(_)
        | crate::app::TabKind::Rules(_)
        | crate::app::TabKind::LayerStack
        | crate::app::TabKind::PinTable
        | crate::app::TabKind::VariantManager(_)
        | crate::app::TabKind::BomStudio(_)
        | crate::app::TabKind::DesignChecklist(_)
        | crate::app::TabKind::Notebook(_)
        | crate::app::TabKind::DesignReport(_) => None,
    }
}

fn log_project_restore_unsupported(path: &std::path::Path) {
    crate::diagnostics::log_warning(format!(
        "[reload] {} was not restored: restoring a project file from History is not \
         supported; close and reopen the project",
        path.display()
    ));
}
