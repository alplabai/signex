//! Recovery of a sidecar an earlier run left behind (#1164, #1185): the check
//! when a document that keeps copies opens, the Restore / Discard prompt, and
//! the startup sweep. The recovery store does the disk work on a worker, asked through
//! `app/recovery_copies.rs`; the pure decisions are in
//! `crate::autosave::recovery`, and what a copy means for the open document
//! is decided by the core operations in `app/state/recovery_landing.rs`.

use signex_i18n::RenderTranslatable;
use std::path::Path;
use std::time::SystemTime;

use iced::Task;
use signex_i18n::Translatable;

use super::autosave_filing::file_copy_to;
use crate::app::recovery_copies::RecoveryJob;
use crate::app::state::document_kinds::{InstalledCopy, copy_kind, recovery_kinds};
use crate::app::state::{CheckEnd, CopyNotTaken, CopyPlace, CopyRead, ErrorNotice, RecoveryAnswer};
use crate::app::{Message, Signex};
use crate::autosave::recovery::{LoadError, Recoverable};
use crate::autosave::{
    AutosaveMsg, InFlight, RecoveryChecked, RecoveryChoice, RecoveryOffer, RestoreLoaded, recovery,
};
use crate::io_ports::Clock;
use crate::library::state::EditorAddress;

impl Signex {
    /// A document just opened from disk (a symbol or footprint editor):
    /// hold autosave back and start the recovery check. Held until the
    /// check reports, so no autosave write lands first and a rename waits
    /// for it (#1323).
    pub(crate) fn autosave_check_recovery(&mut self, path: &Path) -> Task<Message> {
        autosave_check_recovery(self, path)
    }

    /// A save of `path` landed; a Save As names the file its document left.
    /// The recovery copies this run wrote go. A copy an earlier run left of
    /// the file a Save As replaced is offered as when that file opens;
    /// otherwise the next autosave of the document would overwrite it.
    pub(crate) fn autosave_after_landed_save(
        &mut self,
        path: &Path,
        save_as_from: Option<&Path>,
    ) -> Task<Message> {
        autosave_after_landed_save(self, path, save_as_from)
    }

    /// Look, off the UI thread, for a recovery copy of `path` that differs
    /// from its file; the caller already holds the check. A copy
    /// byte-identical to the file is removed by the same task; a differing
    /// copy is offered whatever its mtime, so a prompt is only ever shown
    /// for edits the file lacks.
    fn start_recovery_check(&mut self, path: &Path) -> Task<Message> {
        start_recovery_check(self, path)
    }

    /// The recovery check of a Component Preview row (#2141): its copy is
    /// judged against the row as the open editor holds it. An editor that
    /// is gone or already edited has nothing to compare, so the copy stays.
    fn start_row_recovery_check(&mut self, path: &Path) -> Task<Message> {
        start_row_recovery_check(self, path)
    }

    /// Start the recovery check of every document opened since the last
    /// call (schematic, PCB, project, Component Preview row, block diagram,
    /// Export Job). The opening path already held autosave back for each.
    pub(crate) fn start_due_recovery_checks(&mut self) -> Task<Message> {
        start_due_recovery_checks(self)
    }

    /// Startup, before any document opens: finish the recovery-copy moves a
    /// previous run left journalled (#1510). A move that still fails stays
    /// journalled and its copy stays untouched at the old key, for the next
    /// start to retry. It is not handed to the live state: the recovery check
    /// of a document opened at the new path retries it first
    /// ([`RecoveryJob::check`]), and a move landing later would put the copy
    /// under a key the session may already write to.
    pub(crate) fn autosave_finish_pending_moves(&mut self) {
        autosave_finish_pending_moves(self)
    }

    /// Startup: remove temp files a crashed write stranded in the
    /// recovery folder. Recovery copies themselves are reconciled when
    /// their document opens, never by age.
    pub(crate) fn autosave_startup_sweep(&mut self) -> Task<Message> {
        if self.document_state.autosave.dir().is_none() {
            return Task::none();
        }
        let guard = self.document_state.autosave.track_job();
        let job = RecoveryJob::tidying(self);
        let clock: Clock = self.ui_state.io.clock;
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || {
                    let _guard = guard;
                    let now = SystemTime::from(clock.now());
                    job.sweep(recovery::STRANDED_TEMP_MIN_AGE, now)
                })
                .await
                .map_err(|e| format!("the recovery sweep failed: {e}"))
                .and_then(|result| result)
            },
            |result| Message::Autosave(AutosaveMsg::StartupSwept(result)),
        )
    }

    pub(super) fn recovery_checked(&mut self, checked: RecoveryChecked) -> Task<Message> {
        recovery_checked(self, checked)
    }

    pub(super) fn recovery_answered(&mut self, choice: RecoveryChoice) -> Task<Message> {
        recovery_answered(self, choice)
    }

    /// The copy was read: load it into the open document as unsaved edits.
    /// Nothing is written to the real file.
    pub(super) fn restore_loaded(&mut self, loaded: RestoreLoaded) -> Task<Message> {
        let owed_sketch = self.board_sketch_owed();
        let read = (self.document_state).recovery_copy_read(loaded, owed_sketch.as_deref());
        let (path, offer, mut restored) = match read {
            CopyRead::Fits {
                path,
                offer,
                document,
            } => (path, offer, document),
            CopyRead::Refused(text) => {
                self.report_recovery_failure(text);
                return Task::none();
            }
            CopyRead::LookAgain { path } => return self.autosave_check_recovery(&path),
        };
        let kind = copy_kind(&path);
        // A held document takes no copy (#3076); the prompt comes back.
        let held = (kind.leased_path(self, &path))
            .and_then(|leased| self.refuse_if_leased(&leased, crate::extension::EditKind::Edit));
        match self.document_state.place_copy(&path, &offer, held) {
            CopyPlace::InItsTab => {
                self.activate_tab_for_path(&path);
            }
            CopyPlace::BehindTheView => {}
            CopyPlace::Held(text) => {
                self.document_view.error_notice = Some(ErrorNotice::recovery(text));
                return Task::none();
            }
            CopyPlace::NoTab(text) => {
                self.report_recovery_failure(text);
                return Task::none();
            }
        }
        // Reads the open document, so before the copy is installed.
        self.document_state
            .keep_live_document_id(&path, &mut restored);
        let mut shown = Task::none();
        match kind.install_copy(self, &path, restored) {
            Ok(InstalledCopy::Done) => {}
            Ok(InstalledCopy::NotebookText(id)) => shown = self.show_restored_notebook(id),
            Ok(InstalledCopy::SheetInView(sheet)) => {
                // The selection, a move pick and inline text point into the
                // replaced engine, as on a History restore (#2667).
                self.discard_state_of_replaced_engine();
                if !self.apply_loaded_schematic(Some(*sheet), true, false, true) {
                    // The sheet already open was kept; Messages says why.
                    let why = CopyNotTaken::NotLoaded;
                    let text = self.document_state.copy_not_taken(&path, offer, why);
                    self.report_recovery_failure(text);
                    return Task::none();
                }
                // Undocked windows on this sheet select into the old engine too.
                self.refresh_slots_from_engine(
                    &path,
                    false,
                    crate::schematic_runtime::RenderInvalidation::FULL,
                    true,
                );
                self.mark_active_document_dirty();
            }
            Err(_) => {
                let why = CopyNotTaken::OfAnotherKind;
                let text = self.document_state.copy_not_taken(&path, offer, why);
                self.report_recovery_failure(text);
                return Task::none();
            }
        }
        let left_behind = self.document_state.copy_taken(&path);
        let settled = match left_behind {
            // It brought no unsaved edits back, so it is removed now.
            _ if !self.holds_recoverable_edits(&path) => self.autosave_sweep(),
            Some((from, to)) => file_copy_to(self, path, from, to),
            None => Task::none(),
        };
        Task::batch([shown, settled])
    }
}

fn autosave_check_recovery(app: &mut Signex, path: &Path) -> Task<Message> {
    app.document_state.autosave.begin_check(path);
    app.start_recovery_check(path)
}

fn autosave_after_landed_save(
    app: &mut Signex,
    path: &Path,
    save_as_from: Option<&Path>,
) -> Task<Message> {
    let own = app.autosave_after_save(path);
    let Some(from) = save_as_from else {
        return own;
    };
    let removed = Task::batch([own, app.autosave_after_save(from)]);
    // Closed during the write: the next open of `path` looks.
    if !app.is_open_document(path) {
        return removed;
    }
    // Autosave is held from here on; the look itself waits for the removals.
    removed.chain(app.autosave_check_recovery(path))
}

fn start_recovery_check(app: &mut Signex, path: &Path) -> Task<Message> {
    if app.document_state.autosave.dir().is_none() {
        // Nothing can be on disk without a recovery folder.
        app.document_state.autosave.finish_check(path);
        return Task::none();
    }
    if EditorAddress::is_synthetic_tab_path(path) {
        return app.start_row_recovery_check(path);
    }
    // A move the live state owns into this path finishes on its own.
    let finish_owed = !app.document_state.autosave.move_owed(path);
    let has_no_file = app.document_state.never_saved(path).is_some();
    check_task(app, path, move |job, path, now| {
        if has_no_file {
            return job.check_unsaved(path, now);
        }
        job.check(path, finish_owed, now)
    })
}

fn start_row_recovery_check(app: &mut Signex, path: &Path) -> Task<Message> {
    match app.row_baseline_bytes(path) {
        Some(Ok(baseline)) => check_task(app, path, move |job, path, now| {
            job.check_row(path, baseline, now)
        }),
        Some(Err(reason)) => {
            app.document_state.keep_unjudged_copy(path);
            app.report_autosave_failure(&format!(
                "{reason}. The recovery copy of this row was not touched and autosave is \
                     paused for it; close and reopen the row to check the copy again."
            ));
            Task::none()
        }
        None => {
            app.document_state.autosave.finish_check(path);
            Task::none()
        }
    }
}

fn start_due_recovery_checks(app: &mut Signex) -> Task<Message> {
    let due = app.document_state.take_due_recovery_checks();
    if due.is_empty() {
        return Task::none();
    }
    Task::batch(due.iter().map(|path| app.start_recovery_check(path)))
}

fn autosave_finish_pending_moves(app: &mut Signex) {
    if app.document_state.autosave.dir().is_some() {
        RecoveryJob::tidying(app).finish_moves();
    }
}

fn recovery_checked(app: &mut Signex, checked: RecoveryChecked) -> Task<Message> {
    let is_held = app.is_open_document(&checked.path);
    match app.document_state.recovery_check_ended(checked, is_held) {
        CheckEnd::Settled => Task::none(),
        CheckEnd::Unjudged(reason) => {
            app.report_autosave_failure(&format!(
                "{reason}. The recovery copy was not touched and autosave is paused for \
                     this document; close and reopen it to check the copy again."
            ));
            Task::none()
        }
        CheckEnd::KeyChanged { path, from, to } => {
            let filed = file_copy_to(app, path.clone(), from, to);
            // Autosave is held from here on; the look waits for the move.
            filed.chain(app.autosave_check_recovery(&path))
        }
        CheckEnd::LookAgain { path } => app.autosave_check_recovery(&path),
    }
}

fn recovery_answered(app: &mut Signex, choice: RecoveryChoice) -> Task<Message> {
    let shown = app.document_state.autosave.current_offer();
    let is_held = shown.is_some_and(|offer| app.is_open_document(&offer.path));
    match app.document_state.answer_recovery_offer(choice, is_held) {
        RecoveryAnswer::Nothing => Task::none(),
        RecoveryAnswer::Remove { path } => app.start_remove(path),
        RecoveryAnswer::Read { offer } => {
            let guard = app.document_state.autosave.track_job();
            let job = RecoveryJob::checking(app, &offer.path);
            restore_task(job, offer, guard)
        }
        RecoveryAnswer::Refused(text) => {
            app.report_recovery_failure(text);
            Task::none()
        }
        RecoveryAnswer::StillMoving(text) => {
            app.report_recovery_failure(text);
            // Start the move now rather than on the next tick, which never
            // comes while autosave is off.
            app.autosave_flush_moves()
        }
    }
}

impl Signex {
    /// A schematic engine (possibly parked), a symbol editor or a footprint
    /// editor holds `path`.
    pub(super) fn is_open_document(&self, path: &Path) -> bool {
        is_open_document(self, path)
    }

    /// A Restore that did not happen: the dialog tells the user, and the
    /// Messages panel keeps the record (in en-US) after the dialog is dismissed.
    fn report_recovery_failure(&mut self, text: Translatable) {
        report_recovery_failure(self, text)
    }
}

fn is_open_document(app: &Signex, path: &Path) -> bool {
    recovery_kinds().any(|kind| kind.held_paths(app).iter().any(|held| held == path))
}

fn report_recovery_failure(app: &mut Signex, text: Translatable) {
    let line = text.render_en_us().replace('\n', " ");
    crate::diagnostics::log_warning(format!("Recovery: {line}"));
    app.document_view.error_notice = Some(ErrorNotice::recovery(text));
}

/// Check the copy of `path` with `check` on a worker, which is handed the
/// time of the shell's clock there.
fn check_task(
    app: &mut Signex,
    path: &Path,
    check: impl FnOnce(&RecoveryJob, &Path, SystemTime) -> Result<Option<Recoverable>, String>
    + Send
    + 'static,
) -> Task<Message> {
    let guard = app.document_state.autosave.track_job();
    let job = RecoveryJob::checking(app, path);
    let looked_under = job.key_of(path);
    let clock: Clock = app.ui_state.io.clock;
    let path = path.to_path_buf();
    let target = path.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                check(&job, &target, SystemTime::from(clock.now()))
            })
            .await
            .map_err(|e| format!("the recovery check failed: {e}"))
            .and_then(|result| result)
        },
        move |result| {
            Message::Autosave(AutosaveMsg::RecoveryChecked(RecoveryChecked {
                path: path.clone(),
                looked_under,
                result,
            }))
        },
    )
}

fn restore_task(job: RecoveryJob, offer: RecoveryOffer, guard: InFlight) -> Task<Message> {
    let path = offer.path.clone();
    let target = path.clone();
    let looked_under = job.key_of(&path);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                job.load(&target)
            })
            .await
            .map_err(|e| LoadError::Unreadable(format!("the recovery read failed: {e}")))
            .and_then(|result| result)
        },
        move |result| {
            Message::Autosave(AutosaveMsg::RestoreLoaded(RestoreLoaded {
                path: path.clone(),
                offer: offer.clone(),
                looked_under,
                result,
            }))
        },
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::autosave::RestoredDocument;

    /// #1208 — a Restore that fails reaches the Messages panel as well as
    /// the dialog.
    #[test]
    fn a_failed_restore_is_logged_to_messages_and_shown_in_the_dialog() {
        let needle = "restore-failure-needle-1208";
        // The load result is handled directly, on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        let (mut app, _boot) = Signex::new();

        let _task = app.restore_loaded(RestoreLoaded {
            path: PathBuf::from("a.snxsch"),
            offer: RecoveryOffer {
                path: PathBuf::from("a.snxsch"),
                age_secs: 0,
                older_than_file: false,
                saved_age_secs: Some(0),
                checked_at: SystemTime::UNIX_EPOCH,
            },
            looked_under: Default::default(),
            result: Err(LoadError::Invalid(format!(
                "{needle}: could not read recovery copy a.recovery"
            ))),
        });

        assert!(app.document_view.error_notice.is_some());
        assert_eq!(caught.count(needle), 1);
    }

    /// A refused Restore into a tab that cannot be activated says so too.
    #[test]
    fn a_restore_into_a_missing_tab_is_logged_to_messages() {
        // The answer is handled directly, on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        let (mut app, _boot) = Signex::new();
        let path = PathBuf::from("gone-1208.snxsch");
        let autosave = &mut app.document_state.autosave;
        autosave.set_dir(Some(PathBuf::from("recovery-1208")));
        autosave.offer(RecoveryOffer {
            path,
            age_secs: 0,
            older_than_file: false,
            saved_age_secs: Some(0),
            checked_at: SystemTime::UNIX_EPOCH,
        });

        let _task = app.recovery_answered(RecoveryChoice::Restore);

        assert!(app.document_view.error_notice.is_some());
        assert_eq!(caught.count("closed, so its recovery copy"), 1);
    }

    /// #1886 — a recovery copy of a board with a repeated id is repaired in
    /// memory, so Messages says so and the tab does not keep the report.
    #[test]
    fn restoring_a_board_copy_logs_and_clears_its_repairs() {
        use signex_types::format::{RepairedObject, SheetLoadRepair};
        let needle = "restore-board-needle-1886";
        let path = PathBuf::from("restore-1886.snxpcb");
        let mut board = signex_types::pcb::PcbBoard {
            sketch: None,
            stackup: None,
            rooms: Vec::new(),
            options: Default::default(),
            unknown: Default::default(),
            uuid: uuid::Uuid::now_v7(),
            version: 1,
            generator: "signex-test".into(),
            thickness: 1.6,
            outline: vec![],
            layers: vec![],
            setup: None,
            nets: vec![],
            footprints: vec![],
            segments: vec![],
            vias: vec![],
            zones: vec![],
            graphics: vec![],
            texts: vec![],
            free: Default::default(),
        };
        board
            .unknown
            .load_repairs
            .push(SheetLoadRepair::CopyDropped {
                object: RepairedObject {
                    kind: "track",
                    name: needle.into(),
                    position: 1,
                },
                uuid: uuid::Uuid::now_v7(),
            });
        let (mut app, _boot) = Signex::new();
        app.open_pcb_tab(path.clone(), "board".into(), {
            let mut b = board.clone();
            b.unknown.load_repairs.clear();
            b
        });
        // The load result is handled directly, on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        let _task = app.restore_loaded(RestoreLoaded {
            path: path.clone(),
            offer: RecoveryOffer {
                path: path.clone(),
                age_secs: 0,
                older_than_file: false,
                saved_age_secs: Some(0),
                checked_at: SystemTime::UNIX_EPOCH,
            },
            looked_under: Default::default(),
            result: Ok(RestoredDocument::Pcb(Box::new(board))),
        });
        assert_eq!(caught.count(needle), 1);
        let docs = &app.document_state;
        let last = docs.tabs.len().checked_sub(1);
        let Some(restored) = last.and_then(|idx| docs.tab_board_engine(idx)) else {
            panic!("pcb tab holds the restored board");
        };
        assert!(restored.board().unknown.load_repairs.is_empty());
    }
}
