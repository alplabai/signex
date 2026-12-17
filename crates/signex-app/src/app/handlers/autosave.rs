//! Autosave handlers (#104): the tick snapshots dirty schematics (and, in
//! `autosave_pcb.rs` / `autosave_primitives.rs`, PCBs and symbol and footprint editors), the
//! write runs off the UI thread, a normal save removes the sidecar.
//! The decisions live in `crate::autosave`; see its module docs. The
//! recovery prompt is in `autosave_recovery.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::Task;

use crate::app::document::DocumentKey;
use crate::app::{Message, Signex};
use crate::autosave::{
    AutosaveDone, AutosaveMoved, AutosaveMsg, AutosaveRemoved, DocStamp, InFlight, QUIT_WAIT_LIMIT,
    SidecarMove, recovery, sidecar,
};

impl Signex {
    pub(crate) fn dispatch_autosave_message(&mut self, msg: AutosaveMsg) -> Task<Message> {
        match msg {
            AutosaveMsg::Ticked => self.autosave_tick(),
            AutosaveMsg::Written(done) => self.autosave_written(done),
            AutosaveMsg::Discarded(removed) => {
                self.document_state.autosave.finish_remove(&removed.path);
                if let Err(reason) = removed.result {
                    self.report_autosave_failure(&reason);
                }
                Task::none()
            }
            AutosaveMsg::Moved(moved) => self.autosave_moved(moved),
            AutosaveMsg::JournalCleared => Task::none(),
            AutosaveMsg::RecoveryChecked(checked) => self.recovery_checked(checked),
            AutosaveMsg::Recovery(choice) => self.recovery_answered(choice),
            AutosaveMsg::RestoreLoaded(loaded) => self.restore_loaded(loaded),
            AutosaveMsg::StartupSwept(result) => {
                match result {
                    Ok(report) => self.report_sweep_failures(&report),
                    Err(reason) => self.report_autosave_failure(&reason),
                }
                Task::none()
            }
        }
    }

    fn is_dirty_schematic(&self, path: &Path) -> bool {
        self.document_state.engines.contains_key(path)
            && self.document_state.is_document_dirty(path)
    }

    /// Does `path` hold edits a recovery copy should protect: a dirty
    /// schematic, PCB, symbol editor, footprint editor, project or
    /// Component Preview row?
    pub(crate) fn holds_recoverable_edits(&self, path: &Path) -> bool {
        let kinds: [fn(PathBuf) -> DocumentKey; 4] = [
            DocumentKey::Schematic,
            DocumentKey::Pcb,
            DocumentKey::Symbol,
            DocumentKey::Footprint,
        ];
        let project = (self.document_state.projects.iter())
            .find(|project| project.path == path)
            .map(|project| DocumentKey::Project(project.id));
        let row = (self.document_state.row_drafts.keys())
            .find(|address| address.synthetic_tab_path() == path)
            .map(|address| DocumentKey::Row(address.clone()));
        kinds
            .into_iter()
            .map(|key| key(path.to_path_buf()))
            .chain(project)
            .chain(row)
            .any(|key| self.key_holds_recoverable_edits(&key))
    }

    /// Does the document `key` names hold edits a recovery copy protects?
    fn key_holds_recoverable_edits(&self, key: &DocumentKey) -> bool {
        match key {
            DocumentKey::Schematic(path) => self.is_dirty_schematic(path),
            DocumentKey::Pcb(path) => self.is_dirty_pcb(path),
            DocumentKey::Symbol(path) | DocumentKey::Footprint(path) => {
                self.is_dirty_primitive_editor(path)
            }
            DocumentKey::Project(id) => self
                .document_state
                .project_by_id(*id)
                .is_some_and(|project| self.is_dirty_project(&project.path)),
            DocumentKey::Row(address) => self.is_dirty_row(&address.synthetic_tab_path()),
            // A diagram keeps no recovery copy: nothing writes or reads one.
            DocumentKey::BlockDiagram(_) => false,
        }
    }

    /// The documents a tick writes a copy for: dirty sheets, PCBs, symbol
    /// and footprint drafts, projects and Component rows, in that order.
    fn autosave_candidates(&self) -> Vec<DocumentKey> {
        let docs = &self.document_state;
        let sheets = docs
            .engines
            .keys()
            .filter(|path| self.is_dirty_schematic(path))
            .cloned()
            .map(DocumentKey::Schematic);
        let pcbs = self.dirty_pcb_paths().into_iter().map(DocumentKey::Pcb);
        let drafts = self.dirty_primitive_editor_paths().into_iter().map(|path| {
            match docs.symbol_editors.contains_key(&path) {
                true => DocumentKey::Symbol(path),
                false => DocumentKey::Footprint(path),
            }
        });
        let projects = docs
            .projects
            .iter()
            .filter(|project| self.is_dirty_project(&project.path))
            // Read-only (newer minor): it cannot be encoded, and its banner
            // already says so; autosave stays quiet (#2904).
            .filter(|project| !project.data.is_from_newer_minor())
            .map(|project| DocumentKey::Project(project.id));
        let rows = self
            .document_state
            .row_drafts
            .iter()
            .filter(|(_, draft)| draft.dirty || draft.saving_row.is_some())
            .map(|(address, _)| DocumentKey::Row(address.clone()));
        sheets
            .chain(pcbs)
            .chain(drafts)
            .chain(projects)
            .chain(rows)
            .collect()
    }

    /// The write of `key`'s recovery copy, by the kind of document.
    fn autosave_snapshot_for(&mut self, dir: &Path, key: &DocumentKey) -> Option<Task<Message>> {
        match key {
            DocumentKey::Schematic(path) => self.autosave_snapshot_task(dir, path),
            DocumentKey::Pcb(path) => self.autosave_pcb_snapshot_task(dir, path),
            DocumentKey::Symbol(path) | DocumentKey::Footprint(path) => {
                self.autosave_primitive_snapshot_task(dir, path)
            }
            DocumentKey::Project(id) => {
                let path = self.document_state.project_by_id(*id)?.path.clone();
                let bytes = self.project_autosave_bytes(&path)?;
                self.autosave_bytes_task(dir, &path, bytes)
            }
            DocumentKey::Row(address) => {
                let path = address.synthetic_tab_path();
                let bytes = self.row_autosave_bytes(&path)?;
                self.autosave_bytes_task(dir, &path, bytes)
            }
            // Never a candidate (`autosave_candidates`): no recovery copy.
            DocumentKey::BlockDiagram(_) => None,
        }
    }

    /// Write `bytes` as the recovery copy of `path`, unless that exact
    /// content was the last one written. An encode failure is reported.
    pub(super) fn autosave_bytes_task(
        &mut self,
        dir: &Path,
        path: &Path,
        bytes: Result<Vec<u8>, String>,
    ) -> Option<Task<Message>> {
        let bytes = self.autosave_encoded(path, bytes)?;
        let stamp = DocStamp::of_bytes(&bytes);
        if !self.document_state.autosave.needs_write(path, stamp) {
            return None;
        }
        self.autosave_write_task(dir, path, stamp, bytes)
    }

    /// The encoded bytes of `path`'s recovery copy; an encode failure is
    /// reported and gives `None`.
    pub(super) fn autosave_encoded(
        &mut self,
        path: &Path,
        bytes: Result<Vec<u8>, String>,
    ) -> Option<Vec<u8>> {
        match bytes {
            Ok(bytes) => Some(bytes),
            Err(error) => {
                let reason = format!("could not encode {} for autosave: {error}", path.display());
                self.report_autosave_failure(&reason);
                None
            }
        }
    }

    /// Write `bytes`, taken at `stamp`, as the recovery copy of `path`.
    pub(super) fn autosave_write_task(
        &mut self,
        dir: &Path,
        path: &Path,
        stamp: DocStamp,
        bytes: Vec<u8>,
    ) -> Option<Task<Message>> {
        let superseded = self.document_state.autosave.begin(path);
        let guard = self.document_state.autosave.track_job();
        Some(write_task(
            dir.to_path_buf(),
            path.to_path_buf(),
            stamp,
            bytes,
            superseded,
            guard,
        ))
    }

    /// Remove the sidecar of every document that is closed or no longer
    /// dirty. Cleanup never depends on the preference: a copy written
    /// while autosave was on must go even after it is turned off.
    pub(crate) fn autosave_sweep(&mut self) -> Task<Message> {
        // A document without an engine or editor is gone. One whose tab was
        // closed while dirty keeps its engine parked and is still autosaved,
        // so its earlier-run copy stays protected until the engine goes too.
        let open: std::collections::HashSet<PathBuf> = self
            .document_state
            .engines
            .keys()
            .chain(self.document_state.symbol_editors.keys())
            .chain(self.document_state.footprint_editors.keys())
            .cloned()
            .chain(self.open_pcb_paths())
            .chain(self.document_state.projects.iter().map(|p| p.path.clone()))
            .chain(
                self.document_state
                    .row_drafts
                    .keys()
                    .map(|a| a.synthetic_tab_path()),
            )
            .collect();
        self.document_state
            .autosave
            .retain_offers(|path| open.contains(path));
        self.document_state
            .autosave
            .retain_deferred(|path| open.contains(path));
        let Some(dir) = self.document_state.autosave.dir().map(Path::to_path_buf) else {
            return Task::none();
        };
        let stale = self
            .document_state
            .autosave
            .stale(|p| self.holds_recoverable_edits(p));
        let tasks: Vec<Task<Message>> = stale
            .into_iter()
            .map(|path| self.start_remove(&dir, path))
            .collect();
        Task::batch(tasks)
    }

    /// Remove every sidecar, for the quit that discards all unsaved work.
    pub(crate) fn autosave_discard_all(&mut self) -> Task<Message> {
        let Some(dir) = self.document_state.autosave.dir().map(Path::to_path_buf) else {
            return Task::none();
        };
        // A write still running would land after the removal below and
        // leave a sidecar of the discarded edits; the task removes its own
        // result once it sees this flag.
        self.document_state.autosave.supersede_all_in_flight();
        let paths = self.document_state.autosave.take_all_written();
        let tasks: Vec<Task<Message>> = paths
            .into_iter()
            .map(|path| self.start_remove(&dir, path))
            .collect();
        Task::batch(tasks)
    }

    pub(crate) fn start_remove(&mut self, dir: &Path, path: PathBuf) -> Task<Message> {
        self.document_state.autosave.forget(&path);
        self.document_state.autosave.begin_remove(&path);
        let guard = self.document_state.autosave.track_job();
        remove_task(dir.to_path_buf(), path, guard)
    }

    /// Quit path: wait for every sidecar write and removal still running,
    /// then run `next`, so the process never exits mid-write and a late
    /// write cannot leave a sidecar of edits the user discarded.
    pub(crate) fn wait_for_autosave_then(&mut self, next: Task<Message>) -> Task<Message> {
        // A copy still owed its move after a rename would otherwise stay
        // under a key nothing looks for; the barrier waits for the moves.
        let moves = self.autosave_flush_moves();
        let barrier = self.document_state.autosave.barrier();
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

    fn autosave_tick(&mut self) -> Task<Message> {
        let sweep = Task::batch([self.autosave_flush_moves(), self.autosave_sweep()]);
        // Re-checked here, not only in the subscription: a tick queued
        // just before the toggle went off must not write.
        if !self.ui_state.autosave_enabled {
            return sweep;
        }
        let Some(dir) = self.document_state.autosave.dir().map(Path::to_path_buf) else {
            return sweep;
        };
        let mut tasks = vec![sweep];
        for key in self.autosave_candidates() {
            if let Some(task) = self.autosave_snapshot_for(&dir, &key) {
                tasks.push(task);
            }
        }
        Task::batch(tasks)
    }

    fn autosave_snapshot_task(&mut self, dir: &Path, path: &Path) -> Option<Task<Message>> {
        let engine = self.document_state.engines.get(path)?;
        // A value still being typed is not an edit yet: the copy holds the
        // sheet without it, stamped by content because the revision moves
        // with each keystroke and does not move again on the commit (#2768).
        if engine.live_edit_drawing().is_some() {
            let bytes = engine
                .serialize_committed_with_extents(
                    crate::schematic_runtime::text_width::live_extent_measure(),
                )
                .map(String::into_bytes)
                .map_err(|error| error.to_string());
            return self.autosave_bytes_task(dir, path, bytes);
        }
        let stamp = DocStamp {
            revision: engine.revision(),
        };
        if !self.document_state.autosave.needs_write(path, stamp) {
            return None;
        }
        let bytes = match engine
            .serialize_with_extents(crate::schematic_runtime::text_width::live_extent_measure())
        {
            Ok(text) => text.into_bytes(),
            Err(error) => {
                let reason = format!(
                    "could not encode {} for autosave: {error:#}",
                    path.display()
                );
                self.report_autosave_failure(&reason);
                return None;
            }
        };
        let superseded = self.document_state.autosave.begin(path);
        let guard = self.document_state.autosave.track_job();
        Some(write_task(
            dir.to_path_buf(),
            path.to_path_buf(),
            stamp,
            bytes,
            superseded,
            guard,
        ))
    }

    fn autosave_written(&mut self, done: AutosaveDone) -> Task<Message> {
        let AutosaveDone {
            path,
            stamp,
            result,
        } = done;
        let ok = result.is_ok();
        // Renamed while it ran: the copy moves to the new key, so nothing is
        // removed under this one.
        let moved_on = self.document_state.autosave.is_forwarded(&path);
        let superseded = self.document_state.autosave.finish(&path, stamp, ok);
        match result {
            Ok(()) => self.document_state.autosave.clear_error(),
            Err(reason) => self.report_autosave_failure(&reason),
        }
        // Saved or closed while the write ran: the copy just written is
        // stale or pointless.
        let nothing_to_recover = superseded || !self.holds_recoverable_edits(&path);
        let Some(dir) = self.document_state.autosave.dir().map(Path::to_path_buf) else {
            return Task::none();
        };
        if moved_on {
            return self.autosave_flush_moves();
        }
        if ok && nothing_to_recover {
            return self.start_remove(&dir, path);
        }
        if !ok {
            return Task::none();
        }
        // The fresh copy at `path` is current, so the older copy a failing
        // move still owes it is obsolete (#1433). A move settled without a
        // removal (its old key is in use again) leaves a journal entry that
        // must not let the next start carry another copy over.
        match self.document_state.autosave.take_obsolete_released(&path) {
            Some(old) => self.start_remove(&dir, old),
            None => self.autosave_flush_journal_clears(&dir),
        }
    }

    /// A normal save of `path` landed: drop its recovery copy. Runs
    /// whether or not the preference is still on, so turning autosave off
    /// never strands a sidecar behind a saved document.
    pub(crate) fn autosave_after_save(&mut self, path: &Path) -> Task<Message> {
        let on_disk = self.document_state.autosave.saved(path);
        let Some(dir) = self.document_state.autosave.dir().map(Path::to_path_buf) else {
            return Task::none();
        };
        let remove = on_disk.then(|| self.start_remove(&dir, path.to_path_buf()));
        // A copy of this run still owed a move into `path` is obsolete now
        // that the file holds the content; settle it here, not on a timer
        // that may never tick (autosave off, or the app quitting).
        let moves = self.autosave_flush_moves();
        Task::batch(remove.into_iter().chain([moves]))
    }

    /// The file at `path` was rewritten without going through a document
    /// save (a History restore, or a change from outside Signex). Only a
    /// copy this run wrote is removed. A copy an earlier
    /// run left may hold unsaved edits to a sheet nobody has opened yet, so
    /// it stays for the reconcile at the next open to compare bytes and
    /// offer it.
    pub(crate) fn autosave_after_disk_write(&mut self, path: &Path) -> Task<Message> {
        // The file changed behind the engines; any earlier read of it is stale.
        self.document_state.note_document_written_behind_engines();
        let ours = self.document_state.autosave.saved(path);
        let Some(dir) = self.document_state.autosave.dir().map(Path::to_path_buf) else {
            return Task::none();
        };
        if ours {
            return self.start_remove(&dir, path.to_path_buf());
        }
        Task::none()
    }

    /// Start the sidecar renames owed by a document rename or folder move,
    /// including failed ones retried each tick. The new path is held as
    /// "removing" until the rename lands, so no autosave write races it. A
    /// copy of a document saved or closed since is removed instead.
    pub(crate) fn autosave_flush_moves(&mut self) -> Task<Message> {
        let Some(dir) = self.document_state.autosave.dir().map(Path::to_path_buf) else {
            return Task::none();
        };
        let (start, obsolete) = self.document_state.autosave.take_moves();
        let mut tasks: Vec<Task<Message>> = obsolete
            .into_iter()
            .map(|old| self.start_remove(&dir, old))
            .collect();
        for owed in start {
            let guard = self.document_state.autosave.track_job();
            tasks.push(move_task(dir.clone(), owed, guard));
        }
        tasks.push(self.autosave_flush_journal_clears(&dir));
        Task::batch(tasks)
    }

    /// Clear the journal entries of moves dropped since the last flush.
    fn autosave_flush_journal_clears(&mut self, dir: &Path) -> Task<Message> {
        let clears = self.document_state.autosave.take_journal_clears();
        Task::batch(clears.into_iter().map(|(old, targets)| {
            let guard = self.document_state.autosave.track_job();
            clear_journal_task(dir.to_path_buf(), old, targets, guard)
        }))
    }

    fn autosave_moved(&mut self, moved: AutosaveMoved) -> Task<Message> {
        let autosave = &mut self.document_state.autosave;
        let Err(reason) = moved.result else {
            autosave.move_landed(&moved.sidecar);
            // A move waiting on this one can start now, timer or not.
            return self.autosave_flush_moves();
        };
        let obsolete = autosave.move_failed(moved.sidecar);
        self.report_autosave_failure(&format!(
            "{reason}. The copy was kept under its old name and the move is retried."
        ));
        // A failed move is retried on the timer, which runs while a move is
        // owed (not here, or a lasting failure would spin).
        let Some(dir) = self.document_state.autosave.dir().map(Path::to_path_buf) else {
            return Task::none();
        };
        match obsolete {
            Some(old) => self.start_remove(&dir, old),
            // A move renamed back to its copy was dropped: clear its entry.
            None => self.autosave_flush_journal_clears(&dir),
        }
    }

    fn report_sweep_failures(&mut self, report: &recovery::SweepReport) {
        let Some(first) = &report.first_failure else {
            return;
        };
        let reason = format!(
            "{first} ({} of the stranded temp files in the recovery folder could not be \
             cleared)",
            report.failed
        );
        self.report_autosave_failure(&reason);
    }

    pub(crate) fn report_autosave_failure(&mut self, reason: &str) {
        if self.document_state.autosave.should_report(reason) {
            crate::diagnostics::log_error("Autosave", &anyhow::anyhow!(reason.to_string()));
        }
    }
}

pub(super) fn write_task(
    dir: PathBuf,
    path: PathBuf,
    stamp: DocStamp,
    bytes: Vec<u8>,
    superseded: Arc<AtomicBool>,
    guard: InFlight,
) -> Task<Message> {
    let target = path.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                sidecar::write(&dir, &target, &bytes)?;
                // Superseded while writing (saved, closed, or a discarding
                // quit): the copy just written is stale, and no completion
                // message may be left to remove it, so remove it here.
                if superseded.load(Ordering::SeqCst)
                    && let Err(reason) = sidecar::remove(&dir, &target)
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
                stamp,
                result,
            }))
        },
    )
}

fn move_task(dir: PathBuf, owed: SidecarMove, guard: InFlight) -> Task<Message> {
    let sidecar = owed.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                let moved = sidecar::rename_landing(&dir, &owed.old, &owed.new);
                // A save or a discarding quit arrived while this ran: the copy
                // goes, wherever it sits, and its journal entry with it. The
                // new key is removed only when this move brought the copy in:
                // one already there (a fresh copy written after the save)
                // won the collision and is not this move's to delete.
                if owed.is_discarded() {
                    return match moved {
                        Ok(true) => sidecar::remove(&dir, &owed.new),
                        Ok(false) => Ok(()),
                        Err(_) => sidecar::remove(&dir, &owed.old),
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
                result,
            }))
        },
    )
}

fn clear_journal_task(
    dir: PathBuf,
    old: PathBuf,
    targets: Vec<PathBuf>,
    guard: InFlight,
) -> Task<Message> {
    Task::perform(
        async move {
            // A failed join leaves the entry; the next start retries it.
            if let Err(e) = crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                crate::autosave::pending_move::clear_if(&dir, &old, &targets);
            })
            .await
            {
                crate::diagnostics::log_warning(format!("the journal cleanup task failed: {e}"));
            }
        },
        |()| Message::Autosave(AutosaveMsg::JournalCleared),
    )
}

fn remove_task(dir: PathBuf, path: PathBuf, guard: InFlight) -> Task<Message> {
    let target = path.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                sidecar::remove(&dir, &path)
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
    use crate::autosave::recovery;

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
        let task = move_task(dir.clone(), start[0].clone(), state.track_job());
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
        let task = move_task(dir.clone(), start[0].clone(), state.track_job());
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
        let task = move_task(dir.clone(), start[0].clone(), state.track_job());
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
