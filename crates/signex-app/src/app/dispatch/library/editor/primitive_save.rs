//! Off-thread symbol / footprint container saves (#859).
//!
//! `update` stamps and snapshots the editor's container and returns a
//! `Task`; the blocking part runs on a worker ([`PrimitiveWrite`]). The
//! draft is not marked clean until the completion arrives: the editor's own
//! `dirty` flag is cleared when the snapshot is taken, so an edit made while
//! the write ran sets it again and the draft stays dirty. A failed write
//! sets it back. Each snapshot stamps the editor with a fresh save
//! generation; a completion only touches an editor still wearing it, so a
//! draft discarded and reopened (or History-restored) meanwhile is left
//! alone. Saving a path whose write is still running queues one follow-up
//! save instead. The quit barrier waits for the write through
//! [`crate::persist::InFlight`].

use super::container_save::ContainerWrite;
use super::primitive_write::{PrimitiveWrite, Snapshot};
use super::*;
use crate::app::core::ports::admission::Admitted;
use crate::app::core::version_queue::OnMerge;
use crate::app::handlers::document_files::CommitRequest;
use crate::library::server_gate::ServerFeature;
use crate::persist::{
    PrimitiveSaveDone, PrimitiveSaveOutcome, PrimitiveWritten, SaveAsOrigin, WrittenContainer,
};
use signex_commands::admission::Subject;

/// How a finished primitive write brings the library caches and open
/// previews up to date.
enum PostSaveRefresh<'a> {
    /// Off the UI thread; the tasks are collected for the caller to run.
    Background(&'a mut Vec<Task<Message>>),
    /// On this thread, for the blocking save (tests only), which has no task
    /// to return.
    #[cfg(test)]
    Inline,
}

/// The save a finished write belongs to.
struct SaveEnd {
    generation: u64,
    was_save_as: bool,
    asked_by: Subject,
}

/// Who asked for a primitive save. Only an explicit Save of the document
/// writes a file that opened repaired (#3129); Save All, closes, follow-ups
/// and command or agent saves are refused for it until then.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveCause {
    /// The person's Save (Ctrl+S, the editor's Save button) or Save As.
    Explicit,
    /// Any other write: Save All, a close prompt, a follow-up, a command.
    Other,
}

/// How long the blocking save waits for the reads queued ahead of it.
#[cfg(test)]
const BLOCKING_SAVE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

impl Signex {
    /// Write the primitive at `path` back to disk as JSON: snapshot the
    /// editor now, return the task that does the blocking write. The
    /// completion ([`Self::handle_primitive_saved`]) marks the draft clean,
    /// queues the project git commit and refreshes the library caches.
    ///
    /// While a write to `path` is still running this queues one follow-up
    /// save, run when that write completes, and returns no task. Errors name
    /// WHY nothing was started (no editor) so the caller can surface them.
    pub(crate) fn save_primitive_tab_at(
        &mut self,
        path: &std::path::Path,
    ) -> anyhow::Result<Task<Message>> {
        save_primitive_tab_at(self, path)
    }

    /// [`Self::save_primitive_tab_at`] for the person's own Save of this
    /// document, the one save that writes a load repair (#3129).
    pub(crate) fn save_primitive_tab_explicitly(
        &mut self,
        path: &std::path::Path,
    ) -> anyhow::Result<Task<Message>> {
        save_primitive_tab_explicitly(self, path)
    }

    fn save_primitive_tab_for(
        &mut self,
        path: &std::path::Path,
        cause: SaveCause,
    ) -> anyhow::Result<Task<Message>> {
        save_primitive_tab_for(self, path, cause)
    }

    /// [`Self::save_primitive_tab_at`] for a command client's ask: the save
    /// meets the rules a client's save meets, whatever origin runs now.
    pub(crate) fn save_primitive_tab_for_client(
        &mut self,
        path: &std::path::Path,
    ) -> anyhow::Result<Task<Message>> {
        save_primitive_tab_for_client(self, path)
    }

    /// Save As: write the editor's container to `path` whole, replacing
    /// whatever file the user chose to overwrite there. `origin` is where
    /// the editor was re-keyed from, put back if the write fails.
    pub(crate) fn save_primitive_tab_replacing(
        &mut self,
        path: &std::path::Path,
        origin: SaveAsOrigin,
    ) -> anyhow::Result<Task<Message>> {
        save_primitive_tab_replacing(self, path, origin)
    }

    /// `overwrite_their_changes`: the conflict card's Overwrite (#3197).
    /// `agent_asked`: an agent asked for this save (#3835).
    pub(super) fn begin_primitive_save(
        &mut self,
        path: &std::path::Path,
        mode: ContainerWrite,
        save_as: Option<SaveAsOrigin>,
        cause: SaveCause,
        overwrite_their_changes: bool,
        agent_asked: bool,
    ) -> anyhow::Result<Task<Message>> {
        begin_primitive_save(
            self,
            path,
            mode,
            save_as,
            cause,
            overwrite_their_changes,
            agent_asked,
        )
    }

    /// Save the primitive at `path` now, on this thread, for the tests that
    /// drive one write synchronously; the app's saves all run off the UI
    /// thread (#3734). The caller waits on the `document_saves` barrier
    /// first, which is what orders this write after any running one.
    #[cfg(test)]
    pub(crate) fn save_primitive_tab_blocking(
        &mut self,
        path: &std::path::Path,
    ) -> anyhow::Result<()> {
        self.save_primitive_tab_blocking_within(path, BLOCKING_SAVE_WAIT)
    }

    /// [`Self::save_primitive_tab_blocking`] waiting at most `limit` for the
    /// reads ahead of it. A save that cannot get its turn in time is refused,
    /// never written out of order (#1756).
    #[cfg(test)]
    pub(crate) fn save_primitive_tab_blocking_within(
        &mut self,
        path: &std::path::Path,
        limit: std::time::Duration,
    ) -> anyhow::Result<()> {
        self.save_primitive_tab_blocking_for(path, limit, SaveCause::Other)
    }

    /// The person's own Save, on this thread, for tests of the repair write.
    #[cfg(test)]
    pub(crate) fn save_primitive_tab_blocking_explicitly(
        &mut self,
        path: &std::path::Path,
    ) -> anyhow::Result<()> {
        self.save_primitive_tab_blocking_for(path, BLOCKING_SAVE_WAIT, SaveCause::Explicit)
    }

    #[cfg(test)]
    fn save_primitive_tab_blocking_for(
        &mut self,
        path: &std::path::Path,
        limit: std::time::Duration,
        cause: SaveCause,
    ) -> anyhow::Result<()> {
        // This write runs on the UI thread, so it cannot wait for a library
        // write a worker still has: refuse instead of freezing the window.
        if let Some(library) = self
            .library
            .write_target_library(path, self.identity_fold_for(path))
            && self.library.writes.pending_writes(&library.root) > 0
        {
            anyhow::bail!(
                "{}: a library write is still running; try again once it finishes",
                path.display()
            );
        }
        let asked_by = self.command_subject();
        let (write, generation, guard) =
            self.prepare_primitive_save(path, ContainerWrite::Merge, cause, &asked_by, None)?;
        let result = {
            let _in_flight = guard;
            write.run_within(limit)
        };
        let failure = match &result {
            Err(reason) => Some(reason.clone()),
            Ok(PrimitiveSaveOutcome::SamePrimitiveChanged(conflict)) => {
                Some(super::primitive_conflict::refusal(path, conflict))
            }
            Ok(PrimitiveSaveOutcome::Written(_)) => None,
        };
        // This save covers whatever a follow-up would have written, and an
        // unrun follow-up task would leave the path marked as saving.
        self.document_state.document_saves.discard_follow_up(path);
        let done = PrimitiveSaveDone {
            path: path.to_path_buf(),
            generation,
            save_as: None,
            asked_by,
            result,
        };
        // Nothing is queued, so there is no follow-up task to run: settle
        // without the follow-up step instead of discarding a `Task`.
        self.settle_primitive_save(done);
        if failure.is_none() {
            // No async completion will clear the bookkeeping, so a quit
            // right after this save must not find a stale recovery copy;
            // callers chain `autosave_sweep` to remove it on disk. Only
            // supersede a running write: `saved` would also drop the path
            // from the written set the sweep reads, leaving the sidecar.
            self.document_state.autosave.supersede_in_flight(path);
        }
        failure.map_or(Ok(()), |reason| Err(anyhow::anyhow!(reason)))
    }

    /// Snapshot the editor and register the write: the pieces of one
    /// container save, ready to run. The library it goes through, and each
    /// one its cascade reaches, is admitted for `asked_by`; `stamp` is the
    /// file's own admission.
    fn prepare_primitive_save(
        &mut self,
        path: &std::path::Path,
        mode: ContainerWrite,
        cause: SaveCause,
        asked_by: &Subject,
        stamp: Option<Admitted>,
    ) -> anyhow::Result<(PrimitiveWrite, u64, crate::persist::InFlight)> {
        prepare_primitive_save(self, path, mode, cause, asked_by, stamp)
    }

    /// Stamp the changed primitives and the save `generation`, then clone
    /// the editor's container. Clears the editor's dirty flag and makes the
    /// snapshot's undo depth its save point: any edit from here on sets the
    /// flag again, and Undo back to the depth clears it (#1854).
    fn snapshot_primitive(
        &mut self,
        path: &std::path::Path,
        now: chrono::DateTime<chrono::Utc>,
        generation: u64,
    ) -> anyhow::Result<Snapshot> {
        snapshot_primitive(self, path, now, generation)
    }

    /// The save generation of the editor at `path`, if one is open.
    pub(crate) fn primitive_save_generation(&self, path: &std::path::Path) -> Option<u64> {
        primitive_save_generation(self, path)
    }

    /// A container write finished. Success clears the draft's dirty markers
    /// unless it was edited meanwhile; failure puts the dirty flag back (and
    /// undoes a Save As re-key) and reaches the Messages panel and the Save
    /// Failed card. Either way a queued follow-up save then starts.
    pub(crate) fn handle_primitive_saved(&mut self, done: PrimitiveSaveDone) -> Task<Message> {
        handle_primitive_saved(self, done)
    }

    /// Settle a finished write that has no follow-up to start: the
    /// synchronous save paths use this, so no `Task` is produced to drop.
    #[cfg(test)]
    fn settle_primitive_save(&mut self, done: PrimitiveSaveDone) {
        self.settle_primitive_save_state(done, PostSaveRefresh::Inline);
        self.refresh_panel_ctx();
    }

    /// The state half of a completion: release the path, then apply the
    /// success or failure to the draft.
    fn settle_primitive_save_state(
        &mut self,
        done: PrimitiveSaveDone,
        refresh: PostSaveRefresh<'_>,
    ) {
        settle_primitive_save_state(self, done, refresh)
    }

    /// Run the saves queued while the write to `path` (or a case variant of
    /// its name) was running, each for the spelling that asked and only if
    /// that editor is still the one that asked and still has something to
    /// write. Only one starts now; the others find the file busy and queue
    /// again, so they run one after another as each write completes.
    fn start_follow_up_save(&mut self, path: &std::path::Path) -> Task<Message> {
        start_follow_up_save(self, path)
    }

    fn finish_primitive_save(
        &mut self,
        path: &std::path::Path,
        end: SaveEnd,
        written: PrimitiveWritten,
        refresh: PostSaveRefresh<'_>,
    ) {
        finish_primitive_save(self, path, end, written, refresh)
    }

    /// The library a write went through when it is not the one this app
    /// would pick for `path` (`LibraryState::write_target_library`).
    fn written_elsewhere(
        &self,
        path: &std::path::Path,
        through: Option<&std::path::Path>,
    ) -> Option<std::path::PathBuf> {
        written_elsewhere(self, path, through)
    }

    /// The editor the snapshot came from takes the written baseline and
    /// versions, and is marked clean unless it was edited meanwhile.
    fn settle_saved_editor(
        &mut self,
        path: &std::path::Path,
        file: WrittenContainer,
        versions: &std::collections::HashMap<uuid::Uuid, String>,
        owed: &[uuid::Uuid],
    ) {
        settle_saved_editor(self, path, file, versions, owed)
    }

    /// The write finished for an editor that was replaced meanwhile. If the
    /// replacement was handed the debt this write paid ([`Self::seed_owed_cascade`]),
    /// drop what is paid, and let it read clean when that debt was all that
    /// kept it unsaved. Edits it holds stay unsaved (#2004).
    fn pay_debt_of_replacement(&mut self, path: &std::path::Path, still_owed: &[uuid::Uuid]) {
        pay_debt_of_replacement(self, path, still_owed)
    }

    /// An editor that owes row updates is closed: the file keeps owing them,
    /// and its next save carries them out (#2004).
    pub(crate) fn keep_owed_cascade(&mut self, path: &std::path::Path) {
        keep_owed_cascade(self, path)
    }

    /// At quit: name the files whose rows still await an update, since the
    /// record does not survive the process (#2004).
    pub(crate) fn warn_owed_cascades_at_quit(&self) {
        warn_owed_cascades_at_quit(self)
    }

    /// A reopened editor takes back the row updates its file still owes, and
    /// is unsaved until a save moves them (#2004).
    pub(crate) fn seed_owed_cascade(&mut self, path: &std::path::Path) {
        seed_owed_cascade(self, path)
    }

    /// Say so when a History restore replaces an editor that still owes row
    /// updates: the restored file is not the one they were owed for, so they
    /// are dropped and the user has to re-bind by hand. (Closing an editor
    /// keeps the debt instead: [`Self::keep_owed_cascade`].)
    pub(crate) fn warn_if_cascade_owed(&self, path: &std::path::Path) {
        warn_if_cascade_owed(self, path)
    }

    /// The file at `path` is saved but its rows are not all moved: keep the
    /// draft marked unsaved.
    fn mark_primitive_owes_cascade(&mut self, path: &std::path::Path) {
        mark_primitive_owes_cascade(self, path)
    }

    /// The draft at `path` matches disk: drop its dirty markers, and the
    /// editor itself when it was closed while dirty and parked for Save All.
    fn mark_primitive_clean(&mut self, path: &std::path::Path) {
        mark_primitive_clean(self, path)
    }

    /// The draft at `path` has no state known to match disk.
    pub(super) fn forget_draft_save_point(&mut self, path: &std::path::Path) {
        forget_draft_save_point(self, path)
    }

    fn fail_primitive_save(
        &mut self,
        path: &std::path::Path,
        generation: u64,
        save_as: Option<SaveAsOrigin>,
        reason: String,
    ) {
        fail_primitive_save(self, path, generation, save_as, reason)
    }

    /// Undo a failed Save As re-key from `to` back to `origin.from`. Returns
    /// where the unsaved draft now is and the reason to report. When `from`
    /// was reopened while the write ran, the draft stays at `to`: moving it
    /// back would overwrite that editor and leave two tabs on one file.
    pub(super) fn roll_back_save_as(
        &mut self,
        to: &std::path::Path,
        origin: SaveAsOrigin,
        ours: bool,
        reason: String,
    ) -> (Option<std::path::PathBuf>, String) {
        roll_back_save_as(self, to, origin, ours, reason)
    }
}

fn save_primitive_tab_at(
    app: &mut Signex,
    path: &std::path::Path,
) -> anyhow::Result<Task<Message>> {
    app.save_primitive_tab_for(path, SaveCause::Other)
}

fn save_primitive_tab_explicitly(
    app: &mut Signex,
    path: &std::path::Path,
) -> anyhow::Result<Task<Message>> {
    app.save_primitive_tab_for(path, SaveCause::Explicit)
}

fn save_primitive_tab_for(
    app: &mut Signex,
    path: &std::path::Path,
    cause: SaveCause,
) -> anyhow::Result<Task<Message>> {
    // Who asks is read once here (#3835); a follow-up carries it on its
    // queued ask. SS-1 removes the read when it threads the subject into
    // saves (ADR-0008 D3).
    let agent_asked = super::super::save_admission::is_agent(&app.command_subject());
    save_primitive_tab_asked(app, path, cause, agent_asked)
}

fn save_primitive_tab_for_client(
    app: &mut Signex,
    path: &std::path::Path,
) -> anyhow::Result<Task<Message>> {
    save_primitive_tab_asked(app, path, SaveCause::Other, true)
}

/// [`Signex::save_primitive_tab_at`] for an ask whose origin is known:
/// `agent_asked` reaches the write, or the follow-up queued for it.
fn save_primitive_tab_asked(
    app: &mut Signex,
    path: &std::path::Path,
    cause: SaveCause,
    agent_asked: bool,
) -> anyhow::Result<Task<Message>> {
    app.refuse_save_while_restoring(path)?;
    if app.document_state.document_saves.is_saving(path) {
        let Some(asker) = app.primitive_save_generation(path) else {
            anyhow::bail!(
                "no open editor backs {}; close the tab and reopen it",
                path.display()
            );
        };
        if app.document_state.document_saves.queue_follow_up_asked(
            path.to_path_buf(),
            asker,
            agent_asked,
        ) {
            crate::diagnostics::log_info(format!(
                "[save] {} is still being written; it saves again when that write finishes",
                path.display()
            ));
        }
        return Ok(Task::none());
    }
    app.begin_primitive_save(path, ContainerWrite::Merge, None, cause, false, agent_asked)
}

fn save_primitive_tab_replacing(
    app: &mut Signex,
    path: &std::path::Path,
    origin: SaveAsOrigin,
) -> anyhow::Result<Task<Message>> {
    app.refuse_save_while_restoring(path)?;
    if app.document_state.document_saves.is_saving(path) {
        anyhow::bail!(
            "{}: a save is still running; try again once it finishes",
            path.display()
        );
    }
    app.begin_primitive_save(
        path,
        ContainerWrite::Replace,
        Some(origin),
        SaveCause::Explicit,
        false,
        // Save As of a library file comes from the person's dialog only.
        false,
    )
}

fn begin_primitive_save(
    app: &mut Signex,
    path: &std::path::Path,
    mode: ContainerWrite,
    save_as: Option<SaveAsOrigin>,
    cause: SaveCause,
    overwrite_their_changes: bool,
    agent_asked: bool,
) -> anyhow::Result<Task<Message>> {
    // A queued follow-up runs with no origin of its own; it carries its asker.
    let asked_by = if agent_asked {
        app.agent_subject()
    } else {
        app.window_subject()
    };
    let save_as_from = save_as.as_ref().map(|origin| origin.from.as_path());
    let stamp = (app.admit_into_project_folder(path, &asked_by))
        .map_err(|error| super::super::save_admission::for_save_as(error, save_as_from))?;
    let (mut write, generation, guard) =
        app.prepare_primitive_save(path, mode, cause, &asked_by, stamp)?;
    write.origin = save_as.as_ref().map(|origin| origin.from.clone());
    write.overwrite_their_changes = overwrite_their_changes;
    write.project_local = super::project_local::project_local_check(app, path, agent_asked);
    let target = path.to_path_buf();
    let done_for = asked_by.clone();
    Ok(Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _in_flight = guard;
                write.run()
            })
            .await
            .map_err(|join_error| format!("the save task failed: {join_error}"))
            .and_then(|result| result)
        },
        move |result| {
            Message::File(FileMsg::PrimitiveSaved(Box::new(PrimitiveSaveDone {
                path: target.clone(),
                generation,
                save_as: save_as.clone(),
                asked_by: done_for.clone(),
                result,
            })))
        },
    ))
}

fn prepare_primitive_save(
    app: &mut Signex,
    path: &std::path::Path,
    mode: ContainerWrite,
    cause: SaveCause,
    asked_by: &Subject,
    stamp: Option<Admitted>,
) -> anyhow::Result<(PrimitiveWrite, u64, crate::persist::InFlight)> {
    // A rename or delete still moving this file would recreate it (#859).
    app.refuse_while_path_op(path, "saved")?;
    app.refuse_save_while_restoring(path)?;
    // A write into a project whose folder is being renamed races the
    // move: it can land in the old folder before the re-key and never
    // reach the new one.
    app.refuse_while_project_moves(path, "save")?;
    // A checkout still running would be raced by the write.
    app.refuse_during_branch_switch(path)?;
    // The editors write the container file themselves, bypassing the
    // adapter, so the read-only mount is enforced here (#329).
    if let Some(error) = app.read_only_write_error(path) {
        return Err(error);
    }
    // A library on a server keeps no container files: a save aimed into
    // its folder would write a file the library never reads.
    if let Some(server) = app
        .library
        .server_library_owning(path, app.identity_fold_for(path))
    {
        let root = server.root.clone();
        anyhow::bail!(app.server_refusal_line(&root, ServerFeature::PrimitiveFiles));
    }
    // A file that opened repaired is written only by the person's Save.
    if cause != SaveCause::Explicit
        && let Some(refusal) = app.repaired_symbol_write_refusal(path)
    {
        anyhow::bail!(refusal);
    }
    let fold = app.identity_fold_for(path);
    let target = app.library.write_target_library(path, fold);
    let mounted_library = target.map(|lib| lib.root.clone());
    let mounted_alias = alias_under(path, target);
    // Before the snapshot, which marks the draft saved.
    let permit = (mounted_library.as_deref())
        .map(|library| app.admit_library_write(library, asked_by.clone()))
        .transpose()?;
    let now = app.ui_state.io.clock.now().with_timezone(&chrono::Utc);
    let generation = app.document_state.document_saves.mint_generation();
    let snapshot = app.snapshot_primitive(path, now, generation)?;
    // The container write may add or replace a listed `.snxsym` /
    // `.snxfpt` without changing the path set (#111).
    app.document_state.project_fs.invalidate();
    if mounted_library.is_some() && app.library.libraries_share_folder_of(path, fold) {
        crate::diagnostics::log_warning(format!(
            "{}: several libraries share its folder; saved through {}.",
            path.display(),
            app.library
                .library_label(mounted_library.as_deref().unwrap_or(path)),
        ));
    }
    let turn = (mounted_library.as_deref().zip(permit))
        .map(|(library, permit)| app.library.writes.library_write_turn(library, permit));
    // Only a Merge save cascades.
    let others = if mode == ContainerWrite::Merge {
        app.cascade_targets(mounted_library.as_deref().as_slice(), asked_by)
    } else {
        Vec::new()
    };
    let write = PrimitiveWrite {
        path: path.to_path_buf(),
        mounted_alias,
        mode,
        mounted_library,
        now,
        snapshot,
        turn,
        claim: app.document_state.document_saves.claim(path, stamp),
        others,
        origin: None,
        overwrite_their_changes: false,
        // Set by the caller, which knows who asked.
        project_local: None,
    };
    let guard = app
        .document_state
        .document_saves
        .begin_work(path.to_path_buf());
    Ok((write, generation, guard))
}

fn snapshot_primitive(
    app: &mut Signex,
    path: &std::path::Path,
    now: chrono::DateTime<chrono::Utc>,
    generation: u64,
) -> anyhow::Result<Snapshot> {
    if let Some(editor) = app.document_state.symbol_editors.get_mut(path) {
        // Stamp the changed symbols so downstream consumers can
        // detect the rewrite.
        let changed = editor.draft.file.changed_since(&editor.draft.baseline);
        for symbol in &mut editor.draft.file.symbols {
            if changed.contains(&symbol.uuid) {
                symbol.updated = now;
            }
        }
        // A retry with no edit writes nothing, so it is not a change.
        if !changed.is_empty() {
            editor.draft.file.updated = now;
        }
        editor.mark_saved();
        editor.draft.save_generation = generation;
        let snapshot = Snapshot::Symbol {
            // Only an explicit Save reaches here for a repaired draft.
            write_repair: editor.draft.is_read_only(),
            file: editor.draft.file.clone(),
            baseline: editor.draft.baseline.clone(),
            name: editor.primitive().name.clone(),
            owed: with_kept(
                &editor.draft.cascade_owed,
                app.library.owed_cascades.of(path),
            ),
        };
        app.document_state.keep_document_dirty_until_saved(path);
        return Ok(snapshot);
    }
    if let Some(editor) = app.document_state.footprint_editors.get_mut(path) {
        // A drag solve still owed would be written unsolved, with the
        // pads of the previous solve, and the dirty flag cleared under
        // it: finish it first, rejection included.
        editor.settle_pending_solve();
        // The draft's `content.pads` is authoritative; without this
        // sync, in-editor pad edits would not persist.
        {
            let (content, primitive) = editor.draft.content_and_primitive_mut();
            crate::app::FootprintContent::sync_pads_to_primitive(content, primitive);
        }
        // Only the changed footprints are merged into the file on
        // disk, as for symbols (#902).
        let changed = editor.draft.file.changed_since(&editor.draft.baseline);
        for footprint in &mut editor.draft.file.footprints {
            if changed.contains(&footprint.uuid) {
                footprint.updated = now;
            }
        }
        if !changed.is_empty() {
            editor.draft.file.updated = now;
        }
        editor.mark_saved();
        editor.draft.save_generation = generation;
        let snapshot = Snapshot::Footprint {
            file: editor.draft.file.clone(),
            baseline: editor.draft.baseline.clone(),
            name: editor.primitive().name.clone(),
            owed: with_kept(
                &editor.draft.cascade_owed,
                app.library.owed_cascades.of(path),
            ),
        };
        app.document_state.keep_document_dirty_until_saved(path);
        return Ok(snapshot);
    }
    // Reporting success here would log a write that never happened.
    anyhow::bail!(
        "no open editor backs {}; close the tab and reopen it",
        path.display()
    )
}

fn primitive_save_generation(app: &Signex, path: &std::path::Path) -> Option<u64> {
    let document = &app.document_state;
    document
        .symbol_editors
        .get(path)
        .map(|editor| editor.draft.save_generation)
        .or_else(|| {
            document
                .footprint_editors
                .get(path)
                .map(|editor| editor.draft.save_generation)
        })
}

fn handle_primitive_saved(app: &mut Signex, done: PrimitiveSaveDone) -> Task<Message> {
    let path = done.path.clone();
    let written = matches!(done.result, Ok(PrimitiveSaveOutcome::Written(_)));
    let mut tasks = Vec::new();
    app.settle_primitive_save_state(done, PostSaveRefresh::Background(&mut tasks));
    tasks.push(app.start_follow_up_save(&path));
    app.refresh_panel_ctx();
    if written {
        // The container is on disk: its recovery copy is stale (#1185).
        // An edit made while the write ran is copied again by the next
        // tick.
        tasks.push(app.autosave_after_save(&path));
    }
    Task::batch(tasks)
}

fn settle_primitive_save_state(
    app: &mut Signex,
    done: PrimitiveSaveDone,
    refresh: PostSaveRefresh<'_>,
) {
    app.document_state.document_saves.finish(&done.path);
    let PrimitiveSaveDone {
        path,
        generation,
        save_as,
        asked_by,
        result,
    } = done;
    match result {
        Ok(PrimitiveSaveOutcome::SamePrimitiveChanged(conflict)) => {
            app.stop_primitive_save_for_conflict(&path, generation, save_as, conflict);
        }
        Ok(PrimitiveSaveOutcome::Written(written)) => {
            let docs = &mut app.document_state;
            docs.document_saves.clear_failure(&path);
            // The repair is on disk now: the draft takes edits again.
            if let Some(editor) = docs.symbol_editors.get_mut(&path)
                && editor.draft.save_generation == generation
            {
                editor.draft.repair_written();
            }
            // A Save As moved the draft off `from`: a failure recorded
            // there (a save refused over a changed file) is not its own.
            if let Some(from) = save_as.as_ref().map(|origin| &origin.from)
                && !docs.symbol_editors.contains_key(from)
                && !docs.footprint_editors.contains_key(from)
            {
                docs.document_saves.clear_failure(from);
            }
            let end = SaveEnd {
                generation,
                was_save_as: save_as.is_some(),
                asked_by,
            };
            app.finish_primitive_save(&path, end, *written, refresh);
        }
        Err(reason) => app.fail_primitive_save(&path, generation, save_as, reason),
    }
    // The write's turn is released and the draft settled (a draft with a
    // save in flight counts as unsaved): a close that waited for it is
    // due, and a failed write holds it.
    app.close_libraries_whose_writes_are_done();
}

fn start_follow_up_save(app: &mut Signex, path: &std::path::Path) -> Task<Message> {
    if app.document_state.document_saves.is_saving(path) {
        return Task::none();
    }
    let asked = app
        .document_state
        .document_saves
        .take_asked_follow_ups(path);
    let mut started = Vec::new();
    for ask in asked {
        let asking = ask.path;
        // Only the editor that asked may be saved: one that replaced it
        // since holds a draft nobody asked to save.
        if app.primitive_save_generation(&asking) != Some(ask.generation)
            || !app.document_state.is_document_dirty(&asking)
        {
            continue;
        }
        // Runs after the asking request returned: the ask says who it
        // was, never the origin of whatever runs now (#3835).
        match save_primitive_tab_asked(app, &asking, SaveCause::Other, ask.agent_asked) {
            Ok(task) => started.push(task),
            Err(error) => app.report_save_failure("Save failed", &error),
        }
    }
    Task::batch(started)
}

fn finish_primitive_save(
    app: &mut Signex,
    path: &std::path::Path,
    end: SaveEnd,
    written: PrimitiveWritten,
    refresh: PostSaveRefresh<'_>,
) {
    let SaveEnd {
        generation,
        was_save_as,
        asked_by,
    } = end;
    let label = if was_save_as { "save-as" } else { "save" };
    // The picker and open Component Previews read the new bytes. Rows
    // the cascade moved changed under their open previews: clean ones
    // reload, dirty ones keep their draft and are refused as stale on
    // save (#1072).
    // The refresh follows the library the worker wrote through, which
    // is not always the one the UI thread picked (#1972): an open one
    // is refreshed as the cascade's own, an unmounted one has no cache.
    let elsewhere = app.written_elsewhere(path, written.library.as_deref());
    match refresh {
        PostSaveRefresh::Background(tasks) => {
            match &elsewhere {
                None => {
                    tasks.push(app.refresh_primitive_cache_for(path));
                    tasks.push(app.refresh_editors_after_cascade(path, &written.cascaded_rows));
                }
                Some(root) if app.library.library_at(root).is_some() => {
                    tasks.push(app.refresh_cascaded_library(root, &written.cascaded_rows));
                }
                Some(_) => {}
            }
            for (root, rows) in &written.cascaded_elsewhere {
                tasks.push(app.refresh_cascaded_library(root, rows));
            }
        }
        #[cfg(test)]
        PostSaveRefresh::Inline => {
            match &elsewhere {
                None => {
                    app.refresh_primitive_cache_blocking(path);
                    app.refresh_editors_after_cascade_blocking(path, &written.cascaded_rows);
                }
                Some(root) if app.library.library_at(root).is_some() => {
                    app.refresh_cascaded_library_blocking(root, &written.cascaded_rows);
                }
                Some(_) => {}
            }
            for (root, rows) in &written.cascaded_elsewhere {
                app.refresh_cascaded_library_blocking(root, rows);
            }
        }
    }
    // The editor the snapshot came from is gone: closed, discarded and
    // reopened, or History-restored while the write ran. The bytes
    // landed, but its baseline, versions and dirty state are not this
    // save's to set, and "Save X" would mislabel what is committed.
    let edited_in_place = app.primitive_save_generation(path) == Some(generation);
    // What the write still owes follows the file, not the editor.
    app.library.owed_cascades.set(
        path,
        if edited_in_place {
            &[]
        } else {
            &written.cascade_owed
        },
    );
    if !edited_in_place {
        crate::diagnostics::log_info(format!(
            "[{label}] Wrote {}; the editor it was saved from is no longer open, \
                 so the open document was left as it is",
            path.display()
        ));
        app.pay_debt_of_replacement(path, &written.cascade_owed);
    } else {
        app.settle_saved_editor(path, written.file, &written.versions, &written.cascade_owed);
        crate::diagnostics::log_info(format!("[{label}] Wrote {}", path.display()));
    }
    // The bytes landed either way: commit them into the owning
    // project's git repo when its `enable_git` is on (the library's own
    // commit happened inside the write, under its lock, #904), and
    // attach the library a Save As wrote into.
    // A History "Restore X" queued meanwhile keeps its message.
    let on_merge = if edited_in_place {
        OnMerge::Relabel
    } else {
        OnMerge::KeepMessage
    };
    app.queue_project_git_commit(CommitRequest {
        on_merge,
        ..CommitRequest::of_write(path, &written.commit_message, Some(asked_by))
    });
    if was_save_as {
        app.attach_library_for_path(path);
    }
}

fn written_elsewhere(
    app: &Signex,
    path: &std::path::Path,
    through: Option<&std::path::Path>,
) -> Option<std::path::PathBuf> {
    let through = through?;
    let picked = app.library_root_containing(path);
    (picked.as_deref() != Some(through)).then(|| through.to_path_buf())
}

fn settle_saved_editor(
    app: &mut Signex,
    path: &std::path::Path,
    file: WrittenContainer,
    versions: &std::collections::HashMap<uuid::Uuid, String>,
    owed: &[uuid::Uuid],
) {
    let edited_since = match file {
        WrittenContainer::Symbol(saved) => {
            app.document_state
                .symbol_editors
                .get_mut(path)
                .map(|editor| {
                    // Every undo step takes the bump too, so the saved depth
                    // still reproduces the file (#3935).
                    editor.draft.take_saved_versions(versions);
                    editor.draft.baseline = saved;
                    editor.draft.cascade_owed = owed.to_vec();
                    editor.is_dirty()
                })
        }
        WrittenContainer::Footprint(saved) => app
            .document_state
            .footprint_editors
            .get_mut(path)
            .map(|editor| {
                editor.draft.take_saved_versions(versions);
                editor.draft.take_saved_models(&saved.models);
                editor.draft.baseline = saved;
                editor.draft.cascade_owed = owed.to_vec();
                editor.is_dirty()
            }),
    };
    // Rows a failed cascade left behind are an unsaved obligation: the
    // tab dot, the close prompt and the quit guard cover it, and the
    // prompt's Save is the retry.
    match edited_since {
        Some(_) if !owed.is_empty() => app.mark_primitive_owes_cascade(path),
        Some(false) => app.mark_primitive_clean(path),
        Some(true) => app.document_state.release_save_hold(path),
        None => {}
    }
}

fn pay_debt_of_replacement(app: &mut Signex, path: &std::path::Path, still_owed: &[uuid::Uuid]) {
    let document = &mut app.document_state;
    let settled = if let Some(editor) = document.symbol_editors.get_mut(path) {
        let owed = !editor.draft.cascade_owed.is_empty();
        editor
            .draft
            .cascade_owed
            .retain(|id| still_owed.contains(id));
        owed && editor.draft.cascade_owed.is_empty()
            && editor
                .draft
                .file
                .changed_since(&editor.draft.baseline)
                .is_empty()
    } else if let Some(editor) = document.footprint_editors.get_mut(path) {
        let owed = !editor.draft.cascade_owed.is_empty();
        editor
            .draft
            .cascade_owed
            .retain(|id| still_owed.contains(id));
        owed && editor.draft.cascade_owed.is_empty()
            && editor
                .draft
                .file
                .changed_since(&editor.draft.baseline)
                .is_empty()
    } else {
        false
    };
    if settled {
        app.mark_primitive_clean(path);
    }
}

fn keep_owed_cascade(app: &mut Signex, path: &std::path::Path) {
    let document = &app.document_state;
    let owed = document
        .symbol_editors
        .get(path)
        .map(|e| e.draft.cascade_owed.clone())
        .or_else(|| {
            document
                .footprint_editors
                .get(path)
                .map(|e| e.draft.cascade_owed.clone())
        })
        .unwrap_or_default();
    if owed.is_empty() {
        return;
    }
    app.library.owed_cascades.set(path, &owed);
    let name = path.file_stem().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let line = format!(
        "Rows that use {name} still await their update; the next save of it moves them, \
             but only while Signex stays open"
    );
    crate::diagnostics::log_warning(crate::text_trunc::prefix_within_bytes(&line, 157));
}

fn warn_owed_cascades_at_quit(app: &Signex) {
    let document = &app.document_state;
    let mut files: Vec<&std::path::Path> = app.library.owed_cascades.files().collect();
    files.extend(
        document
            .symbol_editors
            .iter()
            .filter(|(_, e)| !e.draft.cascade_owed.is_empty())
            .map(|(path, _)| path.as_path()),
    );
    files.extend(
        document
            .footprint_editors
            .iter()
            .filter(|(_, e)| !e.draft.cascade_owed.is_empty())
            .map(|(path, _)| path.as_path()),
    );
    files.sort();
    files.dedup();
    if files.is_empty() {
        return;
    }
    let names: Vec<String> = files
        .iter()
        .map(|p| {
            p.file_stem().map_or_else(
                || p.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            )
        })
        .collect();
    let line = format!(
        "Quit with rows still awaiting an update from: {}; save those files again to move them",
        names.join(", ")
    );
    crate::diagnostics::log_warning(crate::text_trunc::prefix_within_bytes(&line, 157));
}

fn seed_owed_cascade(app: &mut Signex, path: &std::path::Path) {
    let owed = app.library.owed_cascades.take(path);
    if owed.is_empty() {
        return;
    }
    let document = &mut app.document_state;
    if let Some(editor) = document.symbol_editors.get_mut(path) {
        editor.draft.cascade_owed = owed;
    } else if let Some(editor) = document.footprint_editors.get_mut(path) {
        editor.draft.cascade_owed = owed;
    } else {
        app.library.owed_cascades.set(path, &owed);
        return;
    }
    app.mark_primitive_owes_cascade(path);
}

fn warn_if_cascade_owed(app: &Signex, path: &std::path::Path) {
    let document = &app.document_state;
    let owes = document
        .symbol_editors
        .get(path)
        .map(|e| !e.draft.cascade_owed.is_empty())
        .or_else(|| {
            document
                .footprint_editors
                .get(path)
                .map(|e| !e.draft.cascade_owed.is_empty())
        })
        .unwrap_or(false);
    if !owes {
        return;
    }
    let name = path.file_stem().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    // A restore replaces the file, so what the old editor owed no longer
    // describes it: unlike a close, nothing is kept (#2004).
    let line = format!(
        "{name} was restored from history, so its pending row updates are void; \
             re-bind the rows that use it by hand"
    );
    crate::diagnostics::log_warning(crate::text_trunc::prefix_within_bytes(&line, 157));
}

fn mark_primitive_owes_cascade(app: &mut Signex, path: &std::path::Path) {
    app.document_state.mark_document_dirty(path);
    // The editor flag carries the dirt now; the snapshot's hold is done.
    app.document_state.release_save_hold(path);
}

fn mark_primitive_clean(app: &mut Signex, path: &std::path::Path) {
    app.document_state.mark_landed_draft_clean(path);
    if !app.document_is_held_open(path) {
        app.document_state.symbol_editors.remove(path);
        app.document_state.footprint_editors.remove(path);
    }
}

fn forget_draft_save_point(app: &mut Signex, path: &std::path::Path) {
    let document = &mut app.document_state;
    if let Some(editor) = document.symbol_editors.get_mut(path) {
        editor.draft.history.forget();
    } else if let Some(editor) = document.footprint_editors.get_mut(path) {
        editor.draft.history.forget();
    }
}

fn fail_primitive_save(
    app: &mut Signex,
    path: &std::path::Path,
    generation: u64,
    save_as: Option<SaveAsOrigin>,
    reason: String,
) {
    // Only the editor the snapshot came from holds this unsaved draft.
    let ours = app.primitive_save_generation(path) == Some(generation);
    let (context, draft, reason) = match save_as {
        Some(origin) => {
            let (draft, reason) = app.roll_back_save_as(path, origin, ours, reason);
            ("Save As failed", draft, reason)
        }
        None => ("Save failed", ours.then(|| path.to_path_buf()), reason),
    };
    // The snapshot cleared the flag; the draft is still unsaved. Its
    // save point named content that never reached disk, so Undo back to
    // that depth must not read clean.
    if let Some(draft) = &draft {
        app.forget_draft_save_point(draft);
        app.document_state.mark_document_dirty(draft);
    }
    let failed_path = draft.unwrap_or_else(|| path.to_path_buf());
    app.document_state
        .document_saves
        .record_failure(failed_path, reason.clone());
    app.report_save_failure(context, &anyhow::anyhow!(reason));
}

fn roll_back_save_as(
    app: &mut Signex,
    to: &std::path::Path,
    origin: SaveAsOrigin,
    ours: bool,
    reason: String,
) -> (Option<std::path::PathBuf>, String) {
    if !ours {
        return (
            None,
            format!(
                "save as {}: write failed, and the draft was closed meanwhile: {reason}",
                to.display()
            ),
        );
    }
    match app.retarget_primitive(to, &origin.from, origin.title) {
        Ok(_) => (
            Some(origin.from.clone()),
            format!(
                "save as {}: write failed, document left at {}: {reason}",
                to.display(),
                origin.from.display()
            ),
        ),
        Err(error) => (
            Some(to.to_path_buf()),
            format!(
                "save as {}: write failed: {reason}. The draft stays unsaved in its tab \
                     at {} because {error:#}",
                to.display(),
                to.display()
            ),
        ),
    }
}

/// What the editor owes plus what the file kept after an editor of it closed.
fn with_kept(editor: &[uuid::Uuid], kept: &[uuid::Uuid]) -> Vec<uuid::Uuid> {
    let mut all = editor.to_vec();
    all.extend(kept.iter().filter(|id| !editor.contains(id)));
    all
}

/// `path` spelled under the mounted library's own folder, when the library
/// holds it under another spelling (`..`, case). Only a guess from the text:
/// the worker checks on disk that it is the same directory
/// (`PrimitiveWrite::route`) before writing through it.
fn alias_under(
    path: &std::path::Path,
    library: Option<&crate::library::state::OpenLibrary>,
) -> Option<std::path::PathBuf> {
    let dir = library?.root_dir()?;
    (!path.starts_with(dir)).then(|| crate::app::state::scope::rebase_under(path, dir, dir))
}
