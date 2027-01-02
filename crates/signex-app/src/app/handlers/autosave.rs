//! Autosave handlers (#104): the tick asks each kind of document
//! (`state/document_kinds`) for the copies due, the write runs off the UI
//! thread, a normal save removes the sidecar.
//! The decisions live in `crate::autosave`; see its module docs. The
//! recovery prompt is in `autosave_recovery.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::Task;
use signex_io::CopyMove;

use super::autosave_filing::{copy_refiled, file_copy_to};
use crate::app::core::recovery_names::CopyKey;
use crate::app::recovery_copies::RecoveryJob;
use crate::app::state::document_kinds::recovery_kinds;
use crate::app::{Message, Signex};
use crate::autosave::{
    AutosaveDone, AutosaveMoved, AutosaveMsg, AutosaveRemoved, AutosaveState, DocStamp, InFlight,
    QUIT_WAIT_LIMIT, SidecarMove, recovery,
};

impl Signex {
    pub(crate) fn dispatch_autosave_message(&mut self, msg: AutosaveMsg) -> Task<Message> {
        dispatch_autosave_message(self, msg)
    }

    /// Does `path` hold edits a recovery copy should protect, by the kinds
    /// that keep copies (`state/document_kinds`)?
    pub(crate) fn holds_recoverable_edits(&self, path: &Path) -> bool {
        holds_recoverable_edits(self, path)
    }

    /// Write `bytes` as the recovery copy of `path`, unless that exact
    /// content was the last one written. An encode failure is reported.
    pub(in crate::app) fn autosave_bytes_task(
        &mut self,
        path: &Path,
        bytes: Result<Vec<u8>, String>,
    ) -> Option<Task<Message>> {
        autosave_bytes_task(self, path, bytes)
    }

    /// The encoded bytes of `path`'s recovery copy; an encode failure is
    /// reported and gives `None`.
    pub(super) fn autosave_encoded(
        &mut self,
        path: &Path,
        bytes: Result<Vec<u8>, String>,
    ) -> Option<Vec<u8>> {
        autosave_encoded(self, path, bytes)
    }

    /// Write `bytes`, taken at `stamp`, as the recovery copy of `path`.
    pub(super) fn autosave_write_task(
        &mut self,
        path: &Path,
        stamp: DocStamp,
        bytes: Vec<u8>,
    ) -> Option<Task<Message>> {
        autosave_write_task(self, path, stamp, bytes)
    }

    /// Remove the sidecar of every document that is closed or no longer
    /// dirty. Cleanup never depends on the preference: a copy written
    /// while autosave was on must go even after it is turned off.
    pub(crate) fn autosave_sweep(&mut self) -> Task<Message> {
        autosave_sweep(self)
    }

    /// Remove every sidecar, for the quit that discards all unsaved work.
    pub(crate) fn autosave_discard_all(&mut self) -> Task<Message> {
        autosave_discard_all(self)
    }

    pub(crate) fn start_remove(&mut self, path: PathBuf) -> Task<Message> {
        start_remove(self, path)
    }

    /// Quit path: wait for every sidecar write and removal still running,
    /// then run `next`, so the process never exits mid-write and a late
    /// write cannot leave a sidecar of edits the user discarded.
    pub(crate) fn wait_for_autosave_then(&mut self, next: Task<Message>) -> Task<Message> {
        wait_for_autosave_then(self, next)
    }

    fn autosave_tick(&mut self) -> Task<Message> {
        autosave_tick(self)
    }

    pub(in crate::app) fn autosave_snapshot_task(&mut self, path: &Path) -> Option<Task<Message>> {
        autosave_snapshot_task(self, path)
    }

    fn autosave_written(&mut self, done: AutosaveDone) -> Task<Message> {
        autosave_written(self, done)
    }

    /// A normal save of `path` landed: drop its recovery copy. Runs
    /// whether or not the preference is still on, so turning autosave off
    /// never strands a sidecar behind a saved document.
    pub(crate) fn autosave_after_save(&mut self, path: &Path) -> Task<Message> {
        autosave_after_save(self, path)
    }

    /// [`Self::autosave_after_save`] for a document that may have been
    /// edited while its file was written: edits it still holds keep their
    /// copy.
    pub(crate) fn drop_copy_of_saved(&mut self, path: &Path) -> Task<Message> {
        drop_copy_of_saved(self, path)
    }

    /// The file at `path` was rewritten without going through a document
    /// save (a History restore, or a change from outside Signex). Only a
    /// copy this run wrote is removed. A copy an earlier
    /// run left may hold unsaved edits to a sheet nobody has opened yet, so
    /// it stays for the reconcile at the next open to compare bytes and
    /// offer it.
    pub(crate) fn autosave_after_disk_write(&mut self, path: &Path) -> Task<Message> {
        autosave_after_disk_write(self, path)
    }

    /// Start the sidecar renames owed by a document rename or folder move,
    /// including failed ones retried each tick. The new path is held as
    /// "removing" until the rename lands, so no autosave write races it. A
    /// copy of a document saved or closed since is removed instead.
    pub(crate) fn autosave_flush_moves(&mut self) -> Task<Message> {
        autosave_flush_moves(self)
    }

    /// Clear the journal entries of moves dropped since the last flush.
    fn autosave_flush_journal_clears(&mut self) -> Task<Message> {
        autosave_flush_journal_clears(self)
    }

    fn autosave_moved(&mut self, moved: AutosaveMoved) -> Task<Message> {
        autosave_moved(self, moved)
    }

    fn report_sweep_failures(&mut self, report: &recovery::SweepReport) {
        report_sweep_failures(self, report)
    }

    pub(crate) fn report_autosave_failure(&mut self, reason: &str) {
        report_autosave_failure(self, reason)
    }
}

fn dispatch_autosave_message(app: &mut Signex, msg: AutosaveMsg) -> Task<Message> {
    match msg {
        AutosaveMsg::Ticked => app.autosave_tick(),
        AutosaveMsg::Written(done) => app.autosave_written(done),
        AutosaveMsg::Discarded(removed) => {
            app.document_state.autosave.finish_remove(&removed.path);
            if let Err(reason) = removed.result {
                app.report_autosave_failure(&reason);
            }
            Task::none()
        }
        AutosaveMsg::Moved(moved) => app.autosave_moved(moved),
        AutosaveMsg::Refiled(done) => copy_refiled(app, done),
        AutosaveMsg::JournalCleared => Task::none(),
        AutosaveMsg::RecoveryChecked(checked) => app.recovery_checked(checked),
        AutosaveMsg::Recovery(choice) => app.recovery_answered(choice),
        AutosaveMsg::RestoreLoaded(loaded) => app.restore_loaded(loaded),
        AutosaveMsg::StartupSwept(result) => {
            match result {
                Ok(report) => app.report_sweep_failures(&report),
                Err(reason) => app.report_autosave_failure(&reason),
            }
            Task::none()
        }
    }
}

fn holds_recoverable_edits(app: &Signex, path: &Path) -> bool {
    recovery_kinds().any(|kind| kind.holds_edits(app, path))
}

fn autosave_bytes_task(
    app: &mut Signex,
    path: &Path,
    bytes: Result<Vec<u8>, String>,
) -> Option<Task<Message>> {
    let bytes = app.autosave_encoded(path, bytes)?;
    let stamp = DocStamp::of_bytes(&bytes);
    if !app.document_state.autosave.needs_write(path, stamp) {
        return None;
    }
    app.autosave_write_task(path, stamp, bytes)
}

fn autosave_encoded(
    app: &mut Signex,
    path: &Path,
    bytes: Result<Vec<u8>, String>,
) -> Option<Vec<u8>> {
    match bytes {
        Ok(bytes) => Some(bytes),
        Err(error) => {
            let reason = format!("could not encode {} for autosave: {error}", path.display());
            app.report_autosave_failure(&reason);
            None
        }
    }
}

fn autosave_write_task(
    app: &mut Signex,
    path: &Path,
    stamp: DocStamp,
    bytes: Vec<u8>,
) -> Option<Task<Message>> {
    let superseded = app.document_state.autosave.begin(path);
    let guard = app.document_state.autosave.track_job();
    let job = RecoveryJob::keeping(app, &[path]);
    Some(write_task(
        job,
        path.to_path_buf(),
        stamp,
        bytes,
        superseded,
        guard,
    ))
}

fn autosave_sweep(app: &mut Signex) -> Task<Message> {
    // A document without an engine or editor is gone. One whose tab was
    // closed while dirty keeps its engine parked and is still autosaved,
    // so its earlier-run copy stays protected until the engine goes too.
    let open: std::collections::HashSet<PathBuf> = recovery_kinds()
        .flat_map(|kind| kind.held_paths(app))
        .collect();
    app.document_state
        .autosave
        .retain_offers(|path| open.contains(path));
    app.document_state
        .autosave
        .retain_deferred(|path| open.contains(path));
    if app.document_state.autosave.dir().is_none() {
        return Task::none();
    }
    let stale = app
        .document_state
        .autosave
        .stale(|p| app.holds_recoverable_edits(p));
    let tasks: Vec<Task<Message>> = stale
        .into_iter()
        .map(|path| app.start_remove(path))
        .collect();
    Task::batch(tasks)
}

fn autosave_discard_all(app: &mut Signex) -> Task<Message> {
    if app.document_state.autosave.dir().is_none() {
        return Task::none();
    }
    // A write still running would land after the removal below and
    // leave a sidecar of the discarded edits; the task removes its own
    // result once it sees this flag.
    app.document_state.autosave.supersede_all_in_flight();
    let paths = app.document_state.autosave.take_all_written();
    let tasks: Vec<Task<Message>> = paths
        .into_iter()
        .map(|path| app.start_remove(path))
        .collect();
    Task::batch(tasks)
}

fn start_remove(app: &mut Signex, path: PathBuf) -> Task<Message> {
    let filed_as = app.document_state.autosave.copy_key(&path);
    let task = start_remove_under(app, path.clone(), filed_as);
    app.document_state.file_next_copy(&path);
    task
}

/// Remove the copy of `path` filed under `filed_as`, and no other.
pub(super) fn start_remove_under(
    app: &mut Signex,
    path: PathBuf,
    filed_as: CopyKey,
) -> Task<Message> {
    app.document_state.autosave.forget(&path);
    app.document_state.autosave.begin_remove(&path);
    let guard = app.document_state.autosave.track_job();
    let job = RecoveryJob::keeping(app, &[&path]).filed_as(&path, filed_as);
    remove_task(guard, path, move |path| job.remove(path))
}

fn wait_for_autosave_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    // A copy still owed its move after a rename would otherwise stay
    // under a key nothing looks for; the barrier waits for the moves.
    let moves = app.autosave_flush_moves();
    let barrier = app.document_state.autosave.barrier();
    let wait = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                if !barrier.wait_timeout(QUIT_WAIT_LIMIT) {
                    crate::diagnostics::log_error(
                        "Autosave cleanup did not finish before exit",
                        &anyhow::anyhow!(
                            "autosave work was still running after {} s, so the app exits \
                                 without waiting further; a recovery copy may be left behind",
                            QUIT_WAIT_LIMIT.as_secs()
                        ),
                    );
                }
            })
            .await
            .map_err(|e| format!("waiting for the autosave writes failed: {e}"))
        },
        |result| match result {
            Ok(()) => Message::noop(),
            Err(reason) => Message::File(crate::app::FileMsg::DocumentSaveWaitFailed(reason)),
        },
    )
    .chain(next);
    Task::batch([moves, wait])
}

fn autosave_tick(app: &mut Signex) -> Task<Message> {
    // The copies went with the work the quit discards (#4567): none may be
    // written again before the process ends.
    if app.ui_state.quit_end.is_final() {
        return Task::none();
    }
    let sweep = Task::batch([app.autosave_flush_moves(), app.autosave_sweep()]);
    // Re-checked here, not only in the subscription: a tick queued
    // just before the toggle went off must not write.
    if !app.ui_state.autosave_enabled {
        return sweep;
    }
    if app.document_state.autosave.dir().is_none() {
        return sweep;
    }
    let mut tasks = vec![sweep];
    for kind in recovery_kinds() {
        for path in kind.due_paths(app) {
            tasks.extend(kind.begin_copy(app, &path));
        }
    }
    Task::batch(tasks)
}

fn autosave_snapshot_task(app: &mut Signex, path: &Path) -> Option<Task<Message>> {
    let measure = crate::schematic_runtime::text_width::live_extent_measure();
    match app.document_state.sheet_copy_due(path, measure)? {
        Ok(copy) => app.autosave_write_task(path, copy.stamp, copy.bytes),
        Err(error) => {
            let reason = format!("could not encode {} for autosave: {error}", path.display());
            app.report_autosave_failure(&reason);
            None
        }
    }
}

fn autosave_written(app: &mut Signex, done: AutosaveDone) -> Task<Message> {
    let AutosaveDone {
        path,
        filed_as,
        stamp,
        result,
    } = done;
    let ok = result.is_ok();
    // Renamed while it ran: the copy moves to the new key, so nothing is
    // removed under this one.
    let moved_on = app.document_state.autosave.is_forwarded(&path);
    let superseded = app.document_state.autosave.finish(&path, stamp, ok);
    match result {
        Ok(()) => app.document_state.autosave.clear_error(),
        Err(reason) => app.report_autosave_failure(&reason),
    }
    // Saved or closed while the write ran: the copy just written is
    // stale or pointless.
    let nothing_to_recover = superseded || !app.holds_recoverable_edits(&path);
    if app.document_state.autosave.dir().is_none() {
        return Task::none();
    }
    if moved_on {
        return flush_untried_moves(app);
    }
    if ok && nothing_to_recover {
        return start_remove_under(app, path, filed_as);
    }
    if !ok {
        return Task::none();
    }
    // While the write ran the document was saved for the first time, and
    // edited since, or its project was saved with another id.
    let now = app.document_state.autosave.copy_key(&path);
    if now != filed_as {
        return file_copy_to(app, path, filed_as, now);
    }
    // The fresh copy at `path` is current, so the older copy a failing
    // move still owes it is obsolete (#1433). A move settled without a
    // removal (its old key is in use again) leaves a journal entry that
    // must not let the next start carry another copy over.
    match app.document_state.autosave.take_obsolete_released(&path) {
        Some(old) => app.start_remove(old),
        None => app.autosave_flush_journal_clears(),
    }
}

fn autosave_after_save(app: &mut Signex, path: &Path) -> Task<Message> {
    let on_disk = app.document_state.autosave.saved(path);
    if app.document_state.autosave.dir().is_none() {
        return Task::none();
    }
    let remove = on_disk.then(|| app.start_remove(path.to_path_buf()));
    // A copy of this run still owed a move into `path` is obsolete now
    // that the file holds the content; settle it here, not on a timer
    // that may never tick (autosave off, or the app quitting).
    let moves = app.autosave_flush_moves();
    Task::batch(remove.into_iter().chain([moves]))
}

/// The document at `path`, which New made, has a file now: its first save
/// landed, or it took a file that appeared there. From here on its copy is
/// filed by its path.
fn settle_copy_of_new_document(app: &mut Signex, path: &Path) -> Task<Message> {
    let autosave = &app.document_state.autosave;
    let filed_as = autosave.copy_key(path);
    let is_wanted = autosave.has_unanswered_copy(path)
        || (autosave.has_written(path) && app.holds_recoverable_edits(path));
    if is_wanted {
        // By the path, where the next open of the file looks.
        return file_copy_to(app, path.to_path_buf(), filed_as, CopyKey::Path);
    }
    let removed = app.autosave_after_save(path);
    app.document_state.file_copy_by_path(path);
    if !app.is_open_document(path) {
        return removed;
    }
    // A file that was here before may have left a copy, which the next
    // autosave would write over: it is offered, as when that file opens.
    removed.chain(app.autosave_check_recovery(path))
}

fn drop_copy_of_saved(app: &mut Signex, path: &Path) -> Task<Message> {
    if app.document_state.autosave.copy_key(path) != CopyKey::Path {
        return settle_copy_of_new_document(app, path);
    }
    if app.holds_recoverable_edits(path) {
        return Task::none();
    }
    app.autosave_after_save(path)
}

fn autosave_after_disk_write(app: &mut Signex, path: &Path) -> Task<Message> {
    // The file changed behind the engines; any earlier read of it is stale.
    app.document_state.note_document_written_behind_engines();
    let is_new = app.document_state.autosave.copy_key(path) != CopyKey::Path;
    if is_new && app.document_state.never_saved(path).is_none() {
        return settle_copy_of_new_document(app, path);
    }
    let ours = app.document_state.autosave.saved(path);
    if app.document_state.autosave.dir().is_none() {
        return Task::none();
    }
    if ours {
        return app.start_remove(path.to_path_buf());
    }
    Task::none()
}

fn autosave_flush_moves(app: &mut Signex) -> Task<Message> {
    flush_moves(app, AutosaveState::take_moves)
}

/// What waited for a copy that landed can start now, timer or not. A move
/// that failed before still waits for the timer.
fn flush_untried_moves(app: &mut Signex) -> Task<Message> {
    flush_moves(app, AutosaveState::take_untried_moves)
}

fn flush_moves(
    app: &mut Signex,
    take: fn(&mut AutosaveState) -> (Vec<SidecarMove>, Vec<PathBuf>),
) -> Task<Message> {
    let autosave = &mut app.document_state.autosave;
    if autosave.dir().is_none() {
        return Task::none();
    }
    let (start, obsolete) = take(autosave);
    let mut tasks: Vec<Task<Message>> = obsolete
        .into_iter()
        .map(|old| app.start_remove(old))
        .collect();
    for owed in start {
        let guard = app.document_state.autosave.track_job();
        let job = RecoveryJob::keeping(app, &[&owed.old, &owed.new]);
        tasks.push(move_task(job, owed, guard));
    }
    tasks.push(app.autosave_flush_journal_clears());
    Task::batch(tasks)
}

fn autosave_flush_journal_clears(app: &mut Signex) -> Task<Message> {
    let clears = app.document_state.autosave.take_journal_clears();
    Task::batch(clears.into_iter().map(|(old, targets)| {
        let guard = app.document_state.autosave.track_job();
        let documents: Vec<&Path> = std::iter::once(&old)
            .chain(&targets)
            .map(PathBuf::as_path)
            .collect();
        let job = RecoveryJob::keeping(app, &documents);
        clear_journal_task(job, old, targets, guard)
    }))
}

fn autosave_moved(app: &mut Signex, moved: AutosaveMoved) -> Task<Message> {
    let autosave = &mut app.document_state.autosave;
    let Err(reason) = moved.result else {
        autosave.move_landed(&moved.sidecar);
        let new = moved.sidecar.new;
        let now = autosave.copy_key(&new);
        if now == moved.filed_as {
            return flush_untried_moves(app);
        }
        // Its project was saved with another id while the copy moved.
        let refiled = file_copy_to(app, new, moved.filed_as, now);
        return Task::batch([refiled, flush_untried_moves(app)]);
    };
    let obsolete = autosave.move_failed(moved.sidecar);
    app.report_autosave_failure(&format!(
        "{reason}. The copy was kept under its old name and the move is retried."
    ));
    // A failed move is retried on the timer, which runs while a move is
    // owed (not here, or a lasting failure would spin).
    if app.document_state.autosave.dir().is_none() {
        return Task::none();
    }
    match obsolete {
        Some(old) => app.start_remove(old),
        // A move renamed back to its copy was dropped: clear its entry.
        None => app.autosave_flush_journal_clears(),
    }
}

fn report_sweep_failures(app: &mut Signex, report: &recovery::SweepReport) {
    let Some(first) = &report.first_failure else {
        return;
    };
    let reason = format!(
        "{first} ({} of the stranded temp files in the recovery folder could not be \
             cleared)",
        report.failed
    );
    app.report_autosave_failure(&reason);
}

fn report_autosave_failure(app: &mut Signex, reason: &str) {
    if app.document_state.autosave.should_report(reason) {
        crate::diagnostics::log_error("Autosave", &anyhow::anyhow!(reason.to_string()));
    }
}

fn write_task(
    job: RecoveryJob,
    path: PathBuf,
    stamp: DocStamp,
    bytes: Vec<u8>,
    superseded: Arc<AtomicBool>,
    guard: InFlight,
) -> Task<Message> {
    let target = path.clone();
    let filed_as = job.key_of(&path);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                job.write(&target, bytes)?;
                // Superseded while writing (saved, closed, or a discarding
                // quit): the copy just written is stale, and no completion
                // message may be left to remove it, so remove it here.
                if superseded.load(Ordering::SeqCst)
                    && let Err(reason) = job.remove(&target)
                {
                    // Reported here: after a quit nothing handles the
                    // completion message that would carry it.
                    crate::diagnostics::log_error(
                        "Autosave",
                        &anyhow::anyhow!("{reason} (a superseded recovery copy was left behind)"),
                    );
                }
                Ok(())
            })
            .await
            .map_err(|e| format!("the autosave task failed: {e}"))
            .and_then(|result| result)
        },
        move |result| {
            Message::Autosave(AutosaveMsg::Written(AutosaveDone {
                path: path.clone(),
                filed_as,
                stamp,
                result,
            }))
        },
    )
}

fn move_task(job: RecoveryJob, owed: SidecarMove, guard: InFlight) -> Task<Message> {
    let sidecar = owed.clone();
    let filed_as = job.key_of(&owed.new);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                let moved = job.move_copy(&owed.old, &owed.new);
                // A save or a discarding quit arrived while this ran: the copy
                // goes, wherever it sits, and its journal entry with it. The
                // new key is removed only when this move brought the copy in:
                // one already there (a fresh copy written after the save)
                // won the collision and is not this move's to delete.
                if owed.is_discarded() {
                    return match moved {
                        Ok(CopyMove::Landed) => job.remove(&owed.new),
                        Ok(CopyMove::NothingToMove | CopyMove::TakenResolved) => Ok(()),
                        Err(_) => job.remove(&owed.old),
                    };
                }
                moved.map(|_| ())
            })
            .await
            .map_err(|e| format!("the autosave move task failed: {e}"))
            .and_then(|result| result)
        },
        move |result| {
            Message::Autosave(AutosaveMsg::Moved(AutosaveMoved {
                sidecar: sidecar.clone(),
                filed_as,
                result,
            }))
        },
    )
}

fn clear_journal_task(
    job: RecoveryJob,
    old: PathBuf,
    targets: Vec<PathBuf>,
    guard: InFlight,
) -> Task<Message> {
    Task::perform(
        async move {
            // A failed join leaves the entry; the next start retries it.
            if let Err(e) = crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                if let Err(why) = job.forget_move(&old, &targets) {
                    crate::diagnostics::log_warning(why);
                }
            })
            .await
            {
                crate::diagnostics::log_warning(format!("the journal cleanup task failed: {e}"));
            }
        },
        |()| Message::Autosave(AutosaveMsg::JournalCleared),
    )
}

/// Run `remove`, which takes the copy of `path` away from its name; the
/// caller holds the path ([`AutosaveState::begin_remove`]).
fn remove_task(
    guard: InFlight,
    path: PathBuf,
    remove: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
) -> Task<Message> {
    let target = path.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                remove(&path)
            })
            .await
            .map_err(|e| format!("the autosave cleanup task failed: {e}"))
            .and_then(|result| result)
        },
        move |result| {
            Message::Autosave(AutosaveMsg::Discarded(AutosaveRemoved {
                path: target.clone(),
                result,
            }))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autosave::{recovery, sidecar};

    /// A job that moves the copy of `old` to `new` in `dir`.
    fn job_between(dir: &Path, old: &Path, new: &Path) -> RecoveryJob {
        RecoveryJob::in_folder(dir, &[old, new])
    }

    /// An earlier run's copy of a sheet that is not open must survive
    /// Annotate rewriting that sheet, and be offered when it opens.
    #[test]
    fn earlier_run_copy_of_an_unopened_sheet_survives_a_disk_write() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("recovery");
        let sheet = tmp.path().join("other.snxsch");
        std::fs::write(&sheet, b"annotated").unwrap();
        sidecar::write(&dir, &sheet, b"unsaved edits").unwrap();

        let (mut app, _boot) = Signex::new();
        app.document_state.autosave.set_dir(Some(dir.clone()));
        let task = app.autosave_after_disk_write(&sheet);
        assert!(
            iced_runtime::task::into_stream(task).is_none(),
            "no removal may be started for a copy this run did not write"
        );

        assert!(
            sidecar::sidecar_path(&dir, &sheet).exists(),
            "an earlier run's copy must not be deleted unseen"
        );
        let offered = recovery::reconcile(&dir, &sheet, std::time::SystemTime::now()).unwrap();
        assert!(offered.is_some(), "the differing copy is offered at open");
    }

    /// A discarding quit that arrives while a move runs and fails must
    /// remove the copy and its journal entry: the next start must not bring
    /// a discarded copy back.
    #[test]
    fn a_discarded_failing_move_removes_the_copy_and_its_journal_entry() {
        use futures::StreamExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("recovery");
        let (old, new) = (tmp.path().join("a.snxsch"), tmp.path().join("b.snxsch"));
        sidecar::write(&dir, &old, b"unsaved").unwrap();
        std::fs::create_dir_all(sidecar::sidecar_path(&dir, &new).join("blocker")).unwrap();

        let mut state = crate::autosave::AutosaveState::new(Some(dir.clone()));
        state.begin(&old);
        state.finish(&old, crate::autosave::DocStamp::of_bytes(b"unsaved"), true);
        state.rekey(&old, &new);
        let (start, _) = state.take_moves();
        state.supersede_all_in_flight();
        assert_eq!(start.len(), 1);
        let task = move_task(
            job_between(&dir, &old, &new),
            start[0].clone(),
            state.track_job(),
        );
        let mut stream = iced_runtime::task::into_stream(task).expect("stream");
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(async { while stream.next().await.is_some() {} });

        assert!(!sidecar::sidecar_path(&dir, &old).exists(), "copy removed");
        assert_eq!(
            crate::autosave::pending_move::finish_all(&dir),
            Default::default(),
            "no entry left to resurrect it"
        );
    }

    /// A folder rename moves two copies at once. The one that failed waits
    /// for the tick, whichever of the two ends first.
    #[test]
    fn a_copy_that_lands_starts_no_retry_of_a_move_that_failed() {
        use crate::autosave::AutosaveMoved;
        let tmp = tempfile::tempdir().unwrap();
        let [sheet, new_sheet, project, new_project] =
            ["a.snxsch", "b.snxsch", "a.snxprj", "b.snxprj"].map(|name| tmp.path().join(name));
        for failure_first in [false, true] {
            let (mut app, _boot) = Signex::new();
            let autosave = &mut app.document_state.autosave;
            autosave.set_dir(Some(tmp.path().join("recovery")));
            for (old, new) in [(&sheet, &new_sheet), (&project, &new_project)] {
                autosave.begin(old);
                autosave.finish(old, DocStamp::of_bytes(b"unsaved"), true);
                autosave.rekey(old, new);
            }
            let (mut running, _) = autosave.take_moves();
            running.sort_by_key(|owed| (owed.old == sheet) != failure_first);
            assert_eq!(running.len(), 2);

            for sidecar in running {
                let result = match sidecar.old == sheet {
                    true => Err("locked".to_string()),
                    false => Ok(()),
                };
                let _task = app.autosave_moved(AutosaveMoved {
                    sidecar,
                    filed_as: CopyKey::Path,
                    result,
                });
            }

            let autosave = &mut app.document_state.autosave;
            let newer = DocStamp::of_bytes(b"newer");
            assert!(!autosave.needs_write(&new_sheet, newer), "still held");
            let (retry, _) = autosave.take_moves();
            let retried: Vec<_> = retry.iter().map(|owed| &owed.old).collect();
            assert_eq!(retried, [&sheet], "failure first: {failure_first}");
        }
    }

    /// Nor does a write that ends under the old name of a renamed document.
    #[test]
    fn a_write_that_lands_after_a_rename_starts_no_retry_of_a_move_that_failed() {
        let tmp = tempfile::tempdir().unwrap();
        let [sheet, new_sheet, project, new_project] =
            ["a.snxsch", "b.snxsch", "a.snxprj", "b.snxprj"].map(|name| tmp.path().join(name));
        let stamp = DocStamp::of_bytes(b"unsaved");
        let (mut app, _boot) = Signex::new();
        let autosave = &mut app.document_state.autosave;
        autosave.set_dir(Some(tmp.path().join("recovery")));
        autosave.begin(&sheet);
        autosave.finish(&sheet, stamp, true);
        autosave.rekey(&sheet, &new_sheet);
        let (mut running, _) = autosave.take_moves();
        assert!(autosave.move_failed(running.remove(0)).is_none());
        autosave.begin(&project);
        autosave.rekey(&project, &new_project);

        let _task = autosave_written(
            &mut app,
            AutosaveDone {
                path: project,
                filed_as: CopyKey::Path,
                stamp,
                result: Ok(()),
            },
        );

        let (retry, _) = app.document_state.autosave.take_moves();
        let retried: Vec<_> = retry.iter().map(|owed| &owed.old).collect();
        assert_eq!(retried, [&sheet], "still owed");
    }

    /// A failing move whose document was renamed back to the copy's key is
    /// dropped, and the completion clears its journal entry: the next start
    /// must not move the copy away from the document it belongs to.
    #[test]
    fn a_move_renamed_back_while_it_fails_clears_its_journal_entry() {
        use crate::autosave::{
            AutosaveMoved, DocStamp, FAILED_MOVES_BEFORE_FRESH_COPY, pending_move,
        };
        use futures::StreamExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("recovery");
        let (a, t) = (tmp.path().join("a.snxsch"), tmp.path().join("t.snxsch"));
        sidecar::write(&dir, &a, b"unsaved").unwrap();
        pending_move::record(&dir, &a, &t).unwrap();

        let (mut app, _boot) = Signex::new();
        let autosave = &mut app.document_state.autosave;
        autosave.set_dir(Some(dir.clone()));
        autosave.begin(&a);
        autosave.finish(&a, DocStamp::of_bytes(b"unsaved"), true);
        autosave.rekey(&a, &t);
        for _ in 0..FAILED_MOVES_BEFORE_FRESH_COPY {
            let (mut start, _) = autosave.take_moves();
            assert!(autosave.move_failed(start.remove(0)).is_none());
        }
        let (mut start, _) = autosave.take_moves();
        let running = start.remove(0);
        autosave.rekey(&t, &a);
        let task = app.autosave_moved(AutosaveMoved {
            sidecar: running,
            filed_as: CopyKey::Path,
            result: Err("locked".to_string()),
        });
        let mut stream = iced_runtime::task::into_stream(task).expect("a journal clear");
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(async { while stream.next().await.is_some() {} });

        assert!(
            pending_move::owed(&dir).is_empty(),
            "no entry left to move the copy away at the next start"
        );
        assert!(sidecar::sidecar_path(&dir, &a).exists(), "the copy stays");
    }

    /// The record a refused move left goes after a rename back: the flush of
    /// the clears alone drops it, without a word in the Messages panel.
    #[test]
    fn the_flush_of_the_clears_drops_the_record_of_a_move_renamed_back() {
        use crate::autosave::{DocStamp, pending_move};
        use futures::StreamExt;
        let run = |task: Task<Message>| {
            let mut stream = iced_runtime::task::into_stream(task).expect("a real task");
            tokio::runtime::Runtime::new()
                .unwrap()
                .block_on(async { while stream.next().await.is_some() {} });
        };
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("recovery");
        let (a, t) = (tmp.path().join("a.snxsch"), tmp.path().join("t.snxsch"));
        sidecar::write(&dir, &a, b"unsaved").unwrap();
        std::fs::create_dir_all(sidecar::sidecar_path(&dir, &t).join("blocker")).unwrap();

        let (mut app, _boot) = Signex::new();
        let autosave = &mut app.document_state.autosave;
        autosave.set_dir(Some(dir.clone()));
        autosave.begin(&a);
        autosave.finish(&a, DocStamp::of_bytes(b"unsaved"), true);
        autosave.rekey(&a, &t);
        let (mut start, _) = autosave.take_moves();
        let owed = start.remove(0);
        let guard = autosave.track_job();
        let job = RecoveryJob::keeping(&app, &[&owed.old, &owed.new]);
        run(move_task(job, owed.clone(), guard));
        assert_eq!(pending_move::owed(&dir), [(a.clone(), t.clone())]);
        let autosave = &mut app.document_state.autosave;
        assert!(autosave.move_failed(owed).is_none());
        autosave.rekey(&t, &a);

        // Every line about these documents names the test's own folder.
        let folder = tmp.path().file_name().unwrap().to_string_lossy();
        let said = crate::diagnostics::logged_count(&folder);
        let clears = app.autosave_flush_journal_clears();
        run(clears);

        assert!(pending_move::owed(&dir).is_empty(), "the record is gone");
        assert!(sidecar::sidecar_path(&dir, &a).exists(), "the copy stays");
        assert_eq!(crate::diagnostics::logged_count(&folder), said);
    }

    /// A save of the new path while the rename into it runs: the task removes
    /// what it moved, so no outdated copy is offered at the next open.
    #[test]
    fn a_save_during_a_running_move_leaves_no_copy_at_the_new_key() {
        use futures::StreamExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("recovery");
        let (old, new) = (tmp.path().join("a.snxsch"), tmp.path().join("b.snxsch"));
        sidecar::write(&dir, &old, b"outdated").unwrap();

        let mut state = crate::autosave::AutosaveState::new(Some(dir.clone()));
        state.begin(&old);
        state.finish(&old, crate::autosave::DocStamp::of_bytes(b"outdated"), true);
        state.rekey(&old, &new);
        let (start, _) = state.take_moves();
        let task = move_task(
            job_between(&dir, &old, &new),
            start[0].clone(),
            state.track_job(),
        );
        // The save lands while the rename is still to run; its removal of
        // the new key finds nothing there yet.
        state.saved(&new);
        let mut stream = iced_runtime::task::into_stream(task).expect("stream");
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(async { while stream.next().await.is_some() {} });

        assert!(
            !sidecar::sidecar_path(&dir, &new).exists(),
            "no outdated copy"
        );
        assert!(!sidecar::sidecar_path(&dir, &old).exists());
    }

    /// A released move (no hold on the new key) is still running when the
    /// document is saved and autosave writes a fresh copy after the save: the
    /// move resolves onto that copy and must not delete it.
    #[test]
    fn a_save_during_a_released_move_keeps_the_copy_written_after_the_save() {
        use futures::StreamExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("recovery");
        let (old, new) = (tmp.path().join("a.snxsch"), tmp.path().join("b.snxsch"));
        sidecar::write(&dir, &old, b"outdated").unwrap();

        let mut state = crate::autosave::AutosaveState::new(Some(dir.clone()));
        state.begin(&old);
        state.finish(&old, crate::autosave::DocStamp::of_bytes(b"outdated"), true);
        state.rekey(&old, &new);
        for _ in 0..2 {
            let (mut start, _) = state.take_moves();
            assert!(state.move_failed(start.remove(0)).is_none());
        }
        let (start, _) = state.take_moves();
        assert!(start[0].is_released());
        let task = move_task(
            job_between(&dir, &old, &new),
            start[0].clone(),
            state.track_job(),
        );
        state.saved(&new);
        // Autosave writes after the save, before the slow rename runs.
        std::thread::sleep(std::time::Duration::from_millis(20));
        sidecar::write(&dir, &new, b"post-save edits").unwrap();
        let mut stream = iced_runtime::task::into_stream(task).expect("stream");
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(async { while stream.next().await.is_some() {} });

        assert_eq!(
            std::fs::read(sidecar::sidecar_path(&dir, &new)).unwrap(),
            b"post-save edits"
        );
    }

    /// The quit wait returns only once every tracked job is done: a held
    /// job keeps the `Task::done` marker that follows it from arriving.
    #[test]
    fn the_quit_wait_holds_back_what_follows_until_a_tracked_job_finishes() {
        use futures::StreamExt;
        let (mut app, _boot) = Signex::new();
        let guard = app.document_state.autosave.track_job();
        let marker = Message::File(crate::app::FileMsg::DocumentSaveWaitFailed(
            "marker".to_string(),
        ));
        let task = app.wait_for_autosave_then(Task::done(marker));
        let Some(mut stream) = iced_runtime::task::into_stream(task) else {
            panic!("the wait is a real task");
        };

        let (sender, receiver) = std::sync::mpsc::channel();
        let runner = std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime.block_on(async move {
                while let Some(action) = stream.next().await {
                    if let iced_runtime::Action::Output(message) = action
                        && sender.send(message).is_err()
                    {
                        break;
                    }
                }
            });
        });

        // Nothing may arrive while the job is held. The wait is far longer
        // than the stream needs to emit its first message when it does not
        // wait at all, so a broken barrier fails here every time.
        assert!(
            receiver
                .recv_timeout(std::time::Duration::from_millis(300))
                .is_err(),
            "the quit continued while an autosave job was still running"
        );
        drop(guard);
        let mut arrived = Vec::new();
        while let Ok(message) = receiver.recv_timeout(std::time::Duration::from_secs(10)) {
            arrived.push(message);
        }
        runner.join().unwrap();
        assert!(
            arrived.iter().any(|m| matches!(
                m,
                Message::File(crate::app::FileMsg::DocumentSaveWaitFailed(text)) if text == "marker"
            )),
            "the marker arrives once the job is released: {arrived:?}"
        );
    }
}
