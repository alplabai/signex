//! Recovery of a sidecar an earlier run left behind (#1164, #1185): the check
//! when a schematic, PCB, symbol or footprint opens, the Restore / Discard prompt, and the startup
//! sweep. All disk work runs in `spawn_blocking`; the pure decisions are in
//! `crate::autosave::recovery`.

use signex_i18n::RenderTranslatable;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use iced::Task;
use signex_i18n::{Translatable, ids};

use crate::app::state::ErrorNotice;
use crate::app::state::document_kinds::recovery_kinds;
use crate::app::{Message, Signex};
use crate::autosave::recovery::LoadError;
use crate::autosave::{
    AutosaveMsg, InFlight, RecoveryChecked, RecoveryChoice, RecoveryOffer, RestoreLoaded,
    RestoredDocument, recovery,
};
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
    fn start_row_recovery_check(&mut self, dir: PathBuf, path: &Path) -> Task<Message> {
        start_row_recovery_check(self, dir, path)
    }

    /// Start the recovery check of every document opened since the last
    /// call (schematic, PCB, project, Component Preview row). The opening
    /// path already held autosave back for each of them.
    pub(crate) fn start_due_recovery_checks(&mut self) -> Task<Message> {
        start_due_recovery_checks(self)
    }

    /// Startup, before any document opens: finish the recovery-copy moves a
    /// previous run left journalled (#1510). A move that still fails stays
    /// journalled and its copy stays untouched at the old key, for the next
    /// start to retry. It is not handed to the live state: the recovery check
    /// of a document opened at the new path retries it first
    /// ([`recovery::reconcile`]), and a move landing later would put the copy
    /// under a key the session may already write to.
    pub(crate) fn autosave_finish_pending_moves(&mut self) {
        autosave_finish_pending_moves(self)
    }

    /// Startup: remove temp files a crashed write stranded in the
    /// recovery folder. Recovery copies themselves are reconciled when
    /// their document opens, never by age.
    pub(crate) fn autosave_startup_sweep(&mut self) -> Task<Message> {
        let Some(dir) = self.document_state.autosave.dir().map(Path::to_path_buf) else {
            return Task::none();
        };
        let guard = self.document_state.autosave.track_job();
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || {
                    let _guard = guard;
                    recovery::sweep_stranded_temp_files(
                        &dir,
                        SystemTime::now(),
                        recovery::STRANDED_TEMP_MIN_AGE,
                    )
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
        let RestoreLoaded {
            path,
            mut offer,
            result,
        } = loaded;
        let current = self.document_state.autosave.finish_restore(&path);
        if current != path {
            // Renamed while the copy was read: the copy moves to the new
            // path, so a read that missed it says nothing about it.
            offer.path = current.clone();
            if result.is_err() {
                let name = file_label(&current);
                self.document_state.autosave.offer(offer);
                self.report_recovery_failure(
                    Translatable::new(ids::NOTICE_RECOVERY_RENAMED_WHILE_READING).arg("name", name),
                );
                return Task::none();
            }
        }
        let path = current;
        let mut restored = match result {
            Ok(restored) => restored,
            Err(LoadError::Invalid(reason)) => {
                // A copy that cannot be parsed protects nothing, and keeping
                // autosave off for it would leave this session's edits
                // unprotected: autosave resumes and replaces it. The reason
                // already says so.
                self.document_state.autosave.allow_writes(&path);
                self.report_recovery_failure(crate::app::state::untranslated(reason));
                return Task::none();
            }
            Err(LoadError::Missing(reason)) => {
                // Nothing left to protect or offer: autosave resumes.
                self.document_state.autosave.allow_writes(&path);
                self.report_recovery_failure(
                    Translatable::new(ids::NOTICE_RECOVERY_COPY_GONE).arg("reason", reason),
                );
                return Task::none();
            }
            Err(LoadError::Unreadable(reason)) => {
                // The copy may be intact (a lock, permissions): do not let
                // autosave replace it. Offer it again and stay paused.
                self.document_state.autosave.offer(offer);
                self.report_recovery_failure(
                    Translatable::new(ids::NOTICE_RECOVERY_COPY_UNREADABLE).arg("reason", reason),
                );
                return Task::none();
            }
        };
        let is_open = match &restored {
            RestoredDocument::Schematic(_) => self.document_state.engines.contains_key(&path),
            RestoredDocument::Symbol(_) => self.document_state.symbol_editors.contains_key(&path),
            RestoredDocument::Footprint(_) => {
                self.document_state.footprint_editors.contains_key(&path)
            }
            RestoredDocument::Pcb(_) => self.is_open_pcb(&path),
            RestoredDocument::Project(_) => self.is_loaded_project(&path),
            RestoredDocument::Row(_) => self.row_draft_at(&path).is_some(),
        };
        if !is_open {
            // Closed while the copy was read; the copy stays for the next open.
            self.document_state.autosave.allow_writes(&path);
            self.report_restore_target_closed(&path);
            return Task::none();
        }
        if self.document_state.is_document_dirty(&path)
            || self.is_dirty_primitive_editor(&path)
            || self.is_dirty_pcb(&path)
            || self.is_dirty_row(&path)
        {
            // Both versions are worth keeping: the edits live in the open
            // document, the earlier ones in the copy. Autosave stays off for
            // this document (the one sidecar is that copy) and the prompt
            // comes back, so Discard (which resumes autosave) is one click away.
            self.document_state.autosave.offer(offer);
            self.report_recovery_failure(
                Translatable::new(ids::NOTICE_RECOVERY_EDITED_DURING_PROMPT)
                    .arg("name", file_label(&path)),
            );
            return Task::none();
        }
        // A held document takes no copy (#3076); the prompt comes back. A
        // row lives in its library, so a lease on the library holds it.
        let leased = match &restored {
            RestoredDocument::Row(_) => self.row_library_at(&path),
            _ => Some(path.clone()),
        };
        let held = leased
            .and_then(|leased| self.refuse_if_leased(&leased, crate::extension::EditKind::Edit));
        let needs_tab = !matches!(restored, RestoredDocument::Project(_));
        // A held document is refused before its tab is brought forward.
        if held.is_some() || (needs_tab && !self.activate_tab_for_path(&path)) {
            self.document_state.autosave.offer(offer);
            match held {
                Some(line) => {
                    self.document_view.error_notice =
                        Some(ErrorNotice::recovery(crate::app::state::untranslated(line)));
                }
                None => self.report_recovery_failure(
                    Translatable::new(ids::NOTICE_RECOVERY_TAB_NOT_ACTIVATED)
                        .arg("name", file_label(&path)),
                ),
            }
            return Task::none();
        }
        // Reads the open document, so before the copy is installed.
        self.document_state
            .keep_live_document_id(&path, &mut restored);
        match restored {
            RestoredDocument::Schematic(mut sheet) => {
                crate::app::sheet_repairs::log_sheet_repairs(&path, &sheet.take_load_repairs());
                // The selection, a move pick and inline text point into the
                // replaced engine, as on a History restore (#2667).
                self.discard_state_of_replaced_engine();
                self.apply_loaded_schematic(Some(*sheet), true, false, true);
                // Undocked windows on this sheet select into the old engine too.
                self.refresh_slots_from_engine(
                    &path,
                    false,
                    crate::schematic_runtime::RenderInvalidation::FULL,
                    true,
                );
                self.mark_active_document_dirty();
            }
            RestoredDocument::Symbol(file) => {
                self.restore_symbol_copy(&path, *file);
            }
            RestoredDocument::Footprint(file) => {
                self.restore_footprint_copy(&path, *file);
            }
            RestoredDocument::Pcb(mut board) => {
                crate::app::sheet_repairs::take_and_log_board(&path, &mut board);
                self.restore_pcb_copy(&path, *board);
            }
            RestoredDocument::Project(data) => {
                self.restore_project_copy(&path, *data);
            }
            RestoredDocument::Row(row) => {
                self.restore_row_copy(&path, *row);
            }
        }
        // The copy is still on disk and now describes the open document:
        // track it so the next save removes it.
        self.document_state.autosave.adopt_on_disk(&path);
        // The document now holds the copy, so autosave may write again.
        self.document_state.autosave.allow_writes(&path);
        Task::none()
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
    // Only when the document went on at `path`; it stays at `from` when it
    // was closed or `path` was opened during the write.
    if !app.is_open_document(path) || app.is_open_document(from) {
        return removed;
    }
    // Autosave is held from here on; the look itself waits for the removals.
    removed.chain(app.autosave_check_recovery(path))
}

fn start_recovery_check(app: &mut Signex, path: &Path) -> Task<Message> {
    let Some(dir) = app.document_state.autosave.dir().map(Path::to_path_buf) else {
        // Nothing can be on disk without a recovery folder.
        app.document_state.autosave.finish_check(path);
        return Task::none();
    };
    if EditorAddress::is_synthetic_tab_path(path) {
        return app.start_row_recovery_check(dir, path);
    }
    let guard = app.document_state.autosave.track_job();
    // A move the live state owns into this path finishes on its own.
    let finish_owed = !app.document_state.autosave.move_owed(path);
    check_task(dir, path.to_path_buf(), finish_owed, guard)
}

fn start_row_recovery_check(app: &mut Signex, dir: PathBuf, path: &Path) -> Task<Message> {
    match app.row_baseline_bytes(path) {
        Some(Ok(baseline)) => {
            let guard = app.document_state.autosave.track_job();
            row_check_task(dir, path.to_path_buf(), baseline, guard)
        }
        Some(Err(reason)) => {
            app.document_state.autosave.finish_check(path);
            app.document_state.autosave.defer(path);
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
    if app.document_state.recovery_check_due.is_empty() {
        return Task::none();
    }
    let due = std::mem::take(&mut app.document_state.recovery_check_due);
    Task::batch(due.iter().map(|path| app.start_recovery_check(path)))
}

fn autosave_finish_pending_moves(app: &mut Signex) {
    let Some(dir) = app.document_state.autosave.dir().map(Path::to_path_buf) else {
        return;
    };
    crate::autosave::pending_move::finish_all(&dir);
}

fn recovery_checked(app: &mut Signex, checked: RecoveryChecked) -> Task<Message> {
    let RecoveryChecked { path, result } = checked;
    // An offer queued below takes over the protection of the copy.
    app.document_state.autosave.finish_check(&path);
    match result {
        Ok(Some(copy)) => {
            // A parked engine (tab closed while dirty) is still open here.
            let still_open = app.is_open_document(&path);
            if still_open {
                app.document_state
                    .autosave
                    .offer(RecoveryOffer::new(path, &copy));
            }
        }
        Ok(None) => {}
        Err(reason) => {
            // The copy could not be judged, so it may hold edits nobody
            // has seen: no autosave write may replace it. Closing the
            // document drops the pause; reopening it checks again.
            app.document_state.autosave.defer(&path);
            app.report_autosave_failure(&format!(
                "{reason}. The recovery copy was not touched and autosave is paused for \
                     this document; close and reopen it to check the copy again."
            ));
        }
    }
    Task::none()
}

fn recovery_answered(app: &mut Signex, choice: RecoveryChoice) -> Task<Message> {
    let Some(offer) = app.document_state.autosave.pop_offer() else {
        return Task::none();
    };
    let Some(dir) = app.document_state.autosave.dir().map(Path::to_path_buf) else {
        return Task::none();
    };
    match choice {
        // Esc: nothing is deleted or loaded; the copy is offered again
        // the next time the document opens. Until then no autosave may
        // overwrite it, and a save must not drop it.
        RecoveryChoice::Later => {
            app.document_state.autosave.defer(&offer.path);
            Task::none()
        }
        RecoveryChoice::Discard => app.start_remove(&dir, offer.path),
        RecoveryChoice::Restore => {
            // A project has no tab of its own; every other kind does.
            if !app.is_loaded_project(&offer.path)
                && !app.document_state.tabs.iter().any(|t| t.path == offer.path)
            {
                // A dirty tab closed meanwhile leaves its engine parked
                // and still autosaved: keep the copy protected (the
                // offer blocks writes) and offered for the reopen.
                if app.is_open_document(&offer.path) {
                    let name = file_label(&offer.path);
                    app.document_state.autosave.offer(offer);
                    app.report_recovery_failure(
                        Translatable::new(ids::NOTICE_RECOVERY_NEEDS_OPEN).arg("name", name),
                    );
                } else {
                    app.report_restore_target_closed(&offer.path);
                }
                return Task::none();
            }
            // After a rename the copy may still sit under the old name.
            if app.document_state.autosave.move_owed(&offer.path) {
                let name = file_label(&offer.path);
                app.document_state.autosave.offer(offer);
                app.report_recovery_failure(
                    Translatable::new(ids::NOTICE_RECOVERY_STILL_MOVING).arg("name", name),
                );
                // Start the move now rather than on the next tick, which
                // never comes while autosave is off.
                return app.autosave_flush_moves();
            }
            app.document_state.autosave.begin_restore(&offer.path);
            // The copy is read off-thread; no write may replace it
            // meanwhile, and none may if the restore is then refused.
            app.document_state.autosave.defer(&offer.path);
            let guard = app.document_state.autosave.track_job();
            restore_task(dir, offer, guard)
        }
    }
}

impl Signex {
    /// A schematic engine (possibly parked), a symbol editor or a footprint
    /// editor holds `path`.
    fn is_open_document(&self, path: &Path) -> bool {
        is_open_document(self, path)
    }

    fn report_restore_target_closed(&mut self, path: &Path) {
        report_restore_target_closed(self, path)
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

fn report_restore_target_closed(app: &mut Signex, path: &Path) {
    app.report_recovery_failure(
        Translatable::new(ids::NOTICE_RECOVERY_TARGET_CLOSED).arg("name", file_label(path)),
    );
}

fn report_recovery_failure(app: &mut Signex, text: Translatable) {
    let line = text.render_en_us().replace('\n', " ");
    crate::diagnostics::log_warning(format!("Recovery: {line}"));
    app.document_view.error_notice = Some(ErrorNotice::recovery(text));
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn check_task(dir: PathBuf, path: PathBuf, finish_owed: bool, guard: InFlight) -> Task<Message> {
    let target = path.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                recovery::reconcile_with(&dir, &target, SystemTime::now(), finish_owed)
            })
            .await
            .map_err(|e| format!("the recovery check failed: {e}"))
            .and_then(|result| result)
        },
        move |result| {
            Message::Autosave(AutosaveMsg::RecoveryChecked(RecoveryChecked {
                path: path.clone(),
                result,
            }))
        },
    )
}

fn row_check_task(
    dir: PathBuf,
    path: PathBuf,
    baseline: Vec<u8>,
    guard: InFlight,
) -> Task<Message> {
    let target = path.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                recovery::reconcile_snapshot(&dir, &target, &baseline, SystemTime::now())
            })
            .await
            .map_err(|e| format!("the recovery check failed: {e}"))
            .and_then(|result| result)
        },
        move |result| {
            Message::Autosave(AutosaveMsg::RecoveryChecked(RecoveryChecked {
                path: path.clone(),
                result,
            }))
        },
    )
}

fn restore_task(dir: PathBuf, offer: RecoveryOffer, guard: InFlight) -> Task<Message> {
    let path = offer.path.clone();
    let target = path.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _guard = guard;
                recovery::load_document(&dir, &target)
            })
            .await
            .map_err(|e| LoadError::Unreadable(format!("the recovery read failed: {e}")))
            .and_then(|result| result)
        },
        move |result| {
            Message::Autosave(AutosaveMsg::RestoreLoaded(RestoreLoaded {
                path: path.clone(),
                offer: offer.clone(),
                result,
            }))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #1208 — a Restore that fails reaches the Messages panel as well as
    /// the dialog.
    #[test]
    fn a_failed_restore_is_logged_to_messages_and_shown_in_the_dialog() {
        let needle = "restore-failure-needle-1208";
        let before = crate::diagnostics::logged_count(needle);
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
            result: Err(LoadError::Invalid(format!(
                "{needle}: could not read recovery copy a.recovery"
            ))),
        });

        assert!(app.document_view.error_notice.is_some());
        assert_eq!(crate::diagnostics::logged_count(needle), before + 1);
    }

    /// A refused Restore into a tab that cannot be activated says so too.
    #[test]
    fn a_restore_into_a_missing_tab_is_logged_to_messages() {
        let before = crate::diagnostics::logged_count("closed, so its recovery copy");
        let (mut app, _boot) = Signex::new();
        app.report_restore_target_closed(Path::new("gone-1208.snxsch"));
        assert_eq!(
            crate::diagnostics::logged_count("closed, so its recovery copy"),
            before + 1
        );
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
        let before = crate::diagnostics::logged_count(needle);
        let _task = app.restore_loaded(RestoreLoaded {
            path: path.clone(),
            offer: RecoveryOffer {
                path: path.clone(),
                age_secs: 0,
                older_than_file: false,
                saved_age_secs: Some(0),
                checked_at: SystemTime::UNIX_EPOCH,
            },
            result: Ok(RestoredDocument::Pcb(Box::new(board))),
        });
        assert_eq!(crate::diagnostics::logged_count(needle), before + 1);
        let docs = &app.document_state;
        let last = docs.tabs.len().checked_sub(1);
        let Some(restored) = last.and_then(|idx| docs.tab_board_engine(idx)) else {
            panic!("pcb tab holds the restored board");
        };
        assert!(restored.board().unknown.load_repairs.is_empty());
    }
}
