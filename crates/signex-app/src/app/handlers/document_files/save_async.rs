//! Off-thread schematic save (#859).
//!
//! `update` serialises the document (a cheap, consistent snapshot) and
//! returns a `Task` that does the blocking write. Until the completion
//! message arrives nothing is marked clean: the dirty flag clears only when
//! the engine is still at the revision the snapshot was taken at, so an
//! edit made while the write ran keeps the document dirty. A failed write
//! never touches the flag and reaches the Messages panel.

use std::path::{Path, PathBuf};

use anyhow::Result;
use iced::Task;
use signex_commands::admission::Subject;
use signex_types::image_asset::PendingImageCopy;

use super::board_save::begin_board_save;
use super::external_change::say_disk_drift;
use super::sheet_save::begin_sheet_save;
use crate::app::document_lease::LeaseHook;
use crate::app::state::document_kinds::{LandedSaveAs, save_as_of};
use crate::app::state::{
    CommitBytes, DocumentLanding, LandingAnswers, SaveEnd, SaveRequest, SaveTurn, StepLease,
    WrittenDocument,
};
use crate::app::{DocumentState, FileMsg, Message, Signex, TabKind};
use crate::extension::EditKind;
use crate::persist::{DocumentSaveDone, SaveOutcome};

impl Signex {
    /// Snapshot the engine behind `save_as_from` (or `target` for a plain
    /// save) and return the task that writes it to `target`.
    #[cfg(test)]
    pub(crate) fn begin_schematic_save(
        &mut self,
        target: PathBuf,
        save_as_from: Option<PathBuf>,
    ) -> Result<Task<Message>> {
        begin_schematic_save(self, target, save_as_from)
    }

    /// A plain save the user chose to run over a changed file: it replaces
    /// what the refused save found, and asks again when the file changed
    /// since. A failure leaves the baseline as it was.
    pub(crate) fn begin_schematic_save_unchecked(
        &mut self,
        target: PathBuf,
    ) -> Result<Task<Message>> {
        begin_schematic_save_unchecked(self, target)
    }

    /// A plain save of the sheet at `target` asked by `asked_by`: through the
    /// document store when its project's folder is bound
    /// (`save_port.rs`).
    pub(crate) fn begin_schematic_save_asked(
        &mut self,
        target: PathBuf,
        asked_by: Subject,
    ) -> Result<Task<Message>> {
        begin_schematic_save_asked(self, target, asked_by)
    }

    /// Save As of the sheet or board at `from` to `target`, asked by `asked_by`. Onto
    /// its own file, in any spelling (#2677), it is compared like Ctrl+S
    /// except that a file deleted or moved away is written; any other file
    /// gets a copy.
    pub(crate) fn begin_sheet_save_as(
        &mut self,
        from: PathBuf,
        target: PathBuf,
        asked_by: Subject,
    ) -> Result<Task<Message>> {
        begin_sheet_save_as(self, from, target, asked_by)
    }

    /// Snapshot the board of the PCB at `path` (its tab's, or the one parked
    /// when its dirty tab closed) and return the task that writes it
    /// atomically to its `.snxpcb`. `Ok(None)` means there is nothing to
    /// write: a clean tab must not rewrite the open-time snapshot over a file
    /// another tool or a git operation changed, and a board opened read-only
    /// (newer minor) is refused with an error. The completion routes through the
    /// same `PortSaveMsg::Ended` as a schematic save.
    pub(crate) fn begin_pcb_save_asked(
        &mut self,
        path: PathBuf,
        asked_by: Subject,
    ) -> Result<Option<Task<Message>>> {
        begin_pcb_save_asked(self, path, asked_by)
    }

    /// [`Self::begin_pcb_save_asked`] by the window's person, for tests.
    #[cfg(test)]
    pub(crate) fn begin_pcb_save(&mut self, path: PathBuf) -> Result<Option<Task<Message>>> {
        self.begin_pcb_save_asked(path, self.window_subject())
    }

    /// The PCB twin of [`Self::begin_schematic_save_unchecked`].
    pub(crate) fn begin_pcb_save_unchecked(
        &mut self,
        path: PathBuf,
    ) -> Result<Option<Task<Message>>> {
        begin_pcb_save_unchecked(self, path)
    }

    /// A schematic write finished. Success clears the dirty marker only if
    /// the document is unchanged since the snapshot; the project git commit
    /// is queued here, after the file is on disk. What the save triggers (its
    /// commit's summary read) goes as `asked_by`, the subject that asked it.
    pub(super) fn handle_document_saved(
        &mut self,
        done: DocumentSaveDone,
        asked_by: Option<Subject>,
    ) -> Task<Message> {
        handle_document_saved(self, done, asked_by)
    }

    /// The Start screen preview of the project that owns the document just
    /// saved at `saved` (mockup row 1): the project's board when it has one and
    /// that board was saved, else its root sheet when that is loaded. The
    /// render is kept at once and written to the cache in a task; any other
    /// save leaves the preview as it is.
    pub(crate) fn refresh_project_thumbnail(&mut self, saved: &std::path::Path) -> Task<Message> {
        refresh_project_thumbnail(self, saved)
    }

    /// A Save As landed and the engine now stands for the new file: it takes
    /// the document id the written copy carries, so the document in memory is
    /// the one on disk (#2172).
    fn adopt_saved_copy_id(
        &mut self,
        path: &std::path::Path,
        saved: &crate::app::state::CommitBytes,
        owner: Option<crate::app::state::ProjectId>,
    ) {
        adopt_saved_copy_id(self, path, saved, owner)
    }

    /// Warn about each spelling of the file `path` that lost the ordering
    /// race (`DocumentState::take_unwritten_spellings`). Runs from both
    /// completions, so the warning fires in either completion order.
    pub(crate) fn warn_unwritten_spellings(&mut self, path: &std::path::Path) {
        warn_unwritten_spellings(self, path)
    }

    /// Wait for every document write already in flight, then run `next`.
    /// Quit goes through here so the process never exits mid-write.
    pub(crate) fn wait_for_document_saves_then(&mut self, next: Task<Message>) -> Task<Message> {
        wait_for_document_saves_then(self, next)
    }

    /// A write of `path` landed. When the document moved on from `revision`
    /// the bytes are stale: it stays dirty and no "Save" commit is queued.
    /// Routed by path, so a board whose tab closed mid-write still commits.
    /// For tests that write the file themselves.
    #[cfg(test)]
    pub(crate) fn mark_saved(&mut self, path: &Path, revision: u64, saved: CommitBytes) {
        mark_saved(self, path, revision, saved)
    }

    pub(crate) fn document_is_held_open(&self, path: &std::path::Path) -> bool {
        document_is_held_open(self, path)
    }

    /// The documents an undocked window shows: with the tabs, what holds a
    /// document open.
    pub(crate) fn undocked_sheet_paths(&self) -> std::collections::HashSet<PathBuf> {
        undocked_sheet_paths(self)
    }

    /// Save As landed: re-key and retitle the tab, but only if it is still
    /// the schematic the dialog was opened for.
    fn apply_saved_as(
        &mut self,
        from: &std::path::Path,
        to: PathBuf,
        revision: u64,
        asked_by: Subject,
    ) -> Task<Message> {
        apply_saved_as(self, from, to, revision, asked_by)
    }

    fn apply_saved_as_to_active(
        &mut self,
        from: &std::path::Path,
        to: PathBuf,
        revision: u64,
        asked_by: Subject,
    ) -> Task<Message> {
        apply_saved_as_to_active(self, from, to, revision, asked_by)
    }
}

#[cfg(test)]
fn begin_schematic_save(
    app: &mut Signex,
    target: PathBuf,
    save_as_from: Option<PathBuf>,
) -> Result<Task<Message>> {
    let request = SaveRequest {
        save_as_from,
        ..SaveRequest::plain(target, app.window_subject(), SaveTurn::Direct)
    };
    begin_sheet_save(app, request)
}

fn begin_schematic_save_unchecked(app: &mut Signex, target: PathBuf) -> Result<Task<Message>> {
    let person = app.window_subject();
    begin_sheet_save(app, SaveRequest::overwriting(target, person))
}

fn begin_schematic_save_asked(
    app: &mut Signex,
    target: PathBuf,
    asked_by: Subject,
) -> Result<Task<Message>> {
    let request = SaveRequest::plain(target, asked_by, SaveTurn::Direct);
    begin_sheet_save(app, request)
}

fn begin_sheet_save_as(
    app: &mut Signex,
    from: PathBuf,
    target: PathBuf,
    asked_by: Subject,
) -> Result<Task<Message>> {
    let request = SaveRequest::save_as(from, target, asked_by);
    (save_as_of(&request.target)?.begin)(app, request)
}

fn begin_pcb_save_asked(
    app: &mut Signex,
    path: PathBuf,
    asked_by: Subject,
) -> Result<Option<Task<Message>>> {
    begin_board_save(app, SaveRequest::plain(path, asked_by, SaveTurn::Direct))
}

fn begin_pcb_save_unchecked(app: &mut Signex, path: PathBuf) -> Result<Option<Task<Message>>> {
    let person = app.window_subject();
    begin_board_save(app, SaveRequest::overwriting(path, person))
}

fn handle_document_saved(
    app: &mut Signex,
    done: DocumentSaveDone,
    asked_by: Option<Subject>,
) -> Task<Message> {
    let DocumentSaveDone {
        path,
        revision,
        save_as_from,
        bytes,
        sequence,
        result,
        // Dropped when this function returns, i.e. after the copy
        // removal below was registered for quit to wait on.
        recovery_hold: _recovery_hold,
    } = done;
    let written = WrittenDocument {
        path: path.clone(),
        save_as_from,
        revision,
        saved: CommitBytes {
            bytes,
            sequence,
            asked_by,
        },
    };
    let mut project_write = Task::none();
    let unwritten = match land_document(app, &written, result) {
        DocumentLanding::NotWritten { end, unwritten } => {
            say_not_written(app, &written, end);
            say_unwritten(unwritten);
            return Task::none();
        }
        DocumentLanding::Saved {
            is_clean,
            unwritten,
        } => {
            say_written(app, &written.path, is_clean, written.saved.clone());
            unwritten
        }
        DocumentLanding::Copied {
            pictures,
            picture_root,
        } => {
            app.record_real_path_of(&path);
            project_write = follow_copy(app, &written, pictures, &picture_root);
            (app.document_state).settle_landed_save(&written.path, &picture_root)
        }
    };
    say_unwritten(unwritten);
    app.refresh_panel_ctx();
    let WrittenDocument {
        save_as_from,
        saved,
        ..
    } = written;
    let mut tasks = vec![app.autosave_after_landed_save(&path, save_as_from.as_deref())];
    tasks.push(project_write);
    tasks.push(app.refresh_project_thumbnail(&path));
    // Export Job profiles that run on save (mockup row 114).
    tasks.push(app.auto_runs_after_save(&path, saved.asked_by));
    Task::batch(tasks)
}

/// The core's landing of `written`, its questions answered: the clock, the
/// lease hook and the windows that show a document.
fn land_document(
    app: &mut Signex,
    written: &WrittenDocument,
    result: Result<SaveOutcome, String>,
) -> DocumentLanding {
    let now = app.ui_state.io.clock.now().into();
    let undocked = app.undocked_sheet_paths();
    let hook = LeaseHook::new(&app.extensions, &app.library, &app.ui_state.i18n);
    let lease = |docs: &DocumentState, path: &Path| {
        StepLease::of((hook.lease_refusal_line(docs, path, EditKind::Edit)).is_none())
    };
    let answers = LandingAnswers {
        now,
        lease: &lease,
        undocked: &undocked,
    };
    (app.document_state).land_document_save(written, result, &answers)
}

/// Tell the person why nothing of `written` is on disk.
fn say_not_written(app: &mut Signex, written: &WrittenDocument, end: SaveEnd) {
    match end {
        SaveEnd::Written | SaveEnd::Superseded => {}
        SaveEnd::DiskChanged { path, drift } => say_disk_drift(app, path, drift),
        SaveEnd::Failed(reason) => {
            let context = if written.save_as_from.is_some() {
                "Failed to save active document as"
            } else {
                "Failed to save active document"
            };
            app.report_write_failure(&written.path, context, &anyhow::anyhow!(reason));
        }
    }
}

/// The document at `path` is in its own file: the project's history records
/// it when it still is what was written.
fn say_written(app: &mut Signex, path: &Path, is_clean: bool, saved: CommitBytes) {
    crate::diagnostics::log_info(format!("[save] Wrote {}", path.display()));
    if is_clean {
        let label = crate::app::state::sheet_refs::file_label(path);
        app.commit_bytes_to_project_git(path, &format!("Save {label}"), saved);
    }
}

/// A Save As landed: its kind says what the open document does now.
fn follow_copy(
    app: &mut Signex,
    written: &WrittenDocument,
    pictures: Vec<PendingImageCopy>,
    picture_root: &Path,
) -> Task<Message> {
    let Some(from) = written.save_as_from.as_deref() else {
        return Task::none();
    };
    let copy = LandedSaveAs {
        from,
        to: &written.path,
        revision: written.revision,
        saved: &written.saved,
        asked_by: written.saved.asked_by.clone(),
        pictures,
        picture_root,
    };
    match save_as_of(&written.path) {
        Ok(kind) => (kind.landed)(app, copy),
        Err(error) => {
            crate::diagnostics::log_error("[save] Save As", &error);
            Task::none()
        }
    }
}

/// The copy of a sheet landed: the open sheet follows it, in its project too.
pub(crate) fn apply_sheet_saved_as(app: &mut Signex, copy: LandedSaveAs<'_>) -> Task<Message> {
    let LandedSaveAs { from, to, .. } = copy;
    app.document_state.document_saves.forget_disk_records(from);
    let owner = app.waiver_owner_of(from);
    let asker = copy.asked_by.unwrap_or_else(|| app.window_subject());
    let project_write = app.apply_saved_as(from, to.to_path_buf(), copy.revision, asker);
    // Only when the tab was re-keyed onto the copy; a Save As
    // that bailed leaves the document, and the id, as they were.
    let rekeyed = app.document_state.engines.contains_key(to)
        && !app.document_state.engines.contains_key(from);
    if rekeyed {
        // The document left `from`; a failure recorded for it
        // (a save refused over a changed file) is not its own now.
        app.document_state.document_saves.clear_failure(from);
        app.adopt_saved_copy_id(to, copy.saved, owner);
        // A project held since the copies started does not list
        // the sheet: its pictures are owed beside it (#3275).
        app.owe_landed_copies_at(copy.pictures, copy.picture_root);
    }
    project_write
}

fn refresh_project_thumbnail(app: &mut Signex, saved: &std::path::Path) -> Task<Message> {
    let Some(project) = app.owning_project(saved) else {
        return Task::none();
    };
    let fold = project.case_fold;
    let same = |a: &std::path::Path, b: &std::path::Path| {
        crate::app::state::scope::path_key_with(a, fold)
            == crate::app::state::scope::path_key_with(b, fold)
    };
    let thumbnail = match Signex::project_board(project) {
        // The first board in project order: a project names one board.
        Some(board_path) if same(saved, board_path.as_path()) => app
            .document_state
            .pcb_board(saved)
            .map(crate::project_thumbnail::snapshot::board),
        Some(_) => None,
        None => crate::app::project_sheets::project_root_sheet_path(project).and_then(|root| {
            app.document_state
                .engines
                .iter()
                .find(|(path, _)| same(path.as_path(), root.as_path()))
                .map(|(_, engine)| crate::project_thumbnail::snapshot::sheet(engine.document()))
        }),
    };
    let project_path = project.path.clone();
    match thumbnail {
        Some(thumbnail) => app.keep_project_thumbnail(project_path, thumbnail),
        None => Task::none(),
    }
}

fn adopt_saved_copy_id(
    app: &mut Signex,
    path: &std::path::Path,
    saved: &crate::app::state::CommitBytes,
    owner: Option<crate::app::state::ProjectId>,
) {
    // The project follows the copy; its net waivers name the sheet by id.
    if let Some((old, new)) = (app.document_state).take_saved_copy_id(path, &saved.bytes) {
        app.follow_waivers(owner, old, new, crate::app::state::WaiverFollow::Move);
    }
}

fn warn_unwritten_spellings(app: &mut Signex, path: &std::path::Path) {
    say_unwritten(app.document_state.take_unwritten_spellings(path));
}

fn say_unwritten(unwritten: Vec<PathBuf>) {
    for path in unwritten {
        crate::diagnostics::log_warning(format!(
            "[save] {} was not written: a newer write to the same file landed first; \
                 it stays modified",
            path.display()
        ));
    }
}

fn wait_for_document_saves_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    let barrier = app.document_state.document_saves.quit_drain();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || barrier.wait())
                .await
                .map_err(|join_error| {
                    format!("waiting for the document write failed: {join_error}")
                })
        },
        |result| match result {
            Ok(()) => Message::noop(),
            Err(reason) => Message::File(FileMsg::DocumentSaveWaitFailed(reason)),
        },
    )
    .chain(next)
}

#[cfg(test)]
fn mark_saved(app: &mut Signex, path: &Path, revision: u64, saved: CommitBytes) {
    let undocked = app.undocked_sheet_paths();
    let is_clean = (app.document_state).own_file_landed(path, revision, &undocked);
    say_written(app, path, is_clean, saved);
}

fn document_is_held_open(app: &Signex, path: &std::path::Path) -> bool {
    (app.document_state).is_held_open(path, &app.undocked_sheet_paths())
}

fn undocked_sheet_paths(app: &Signex) -> std::collections::HashSet<PathBuf> {
    (app.ui_state.windows.values())
        .filter_map(|kind| match kind {
            crate::app::state::WindowKind::UndockedTab { path, .. } => Some(path.clone()),
            _ => None,
        })
        .collect()
}

fn apply_saved_as(
    app: &mut Signex,
    from: &std::path::Path,
    to: PathBuf,
    revision: u64,
    asked_by: Subject,
) -> Task<Message> {
    // The window that started the Save As shows the document, whichever
    // tab the main window has active now (#1794).
    if let Some(window) = app.undocked_schematic_window(from) {
        return app.run_in_window_document(window, |app| {
            app.apply_saved_as_to_active(from, to.clone(), revision, asked_by)
        });
    }
    app.apply_saved_as_to_active(from, to, revision, asked_by)
}

fn apply_saved_as_to_active(
    app: &mut Signex,
    from: &std::path::Path,
    to: PathBuf,
    revision: u64,
    asked_by: Subject,
) -> Task<Message> {
    let still_active = matches!(
        app.document_state.tabs.get(app.document_state.active_tab),
        Some(tab) if matches!(tab.kind, TabKind::Schematic) && tab.path == from
    );
    let docs = &app.document_state;
    let target_is_open = docs.is_copy_target_open(&to, docs.active_path.as_deref());
    if !still_active || target_is_open {
        app.report_save_failure(
            "Failed to save active document as",
            &anyhow::anyhow!(
                "the file was written, but the tab was switched or the target is being \
                     opened or was opened meanwhile, so the tab stays at {} (written: {})",
                super::save::file_label(from),
                super::save::file_label(&to)
            ),
        );
        // The panel keeps ~160 bytes of a record, so the consequence gets
        // its own short line. An open that read `to` before the write
        // shows the old bytes; saving that tab would overwrite this write.
        // Only when such a tab exists: a plain tab switch leaves none.
        if target_is_open {
            crate::diagnostics::log_warning(format!(
                "[save-as] A tab for {} may show its previous content, not what was \
                     just written; do not save it over the Save As result",
                super::save::file_label(&to)
            ));
        }
        return Task::none();
    }
    // The project that listed the sheet, found while the engine is still
    // keyed by the old path.
    let owner = app.document_state.document_project(from).map(|p| p.id);
    // Saved only if the document has not changed since the snapshot
    // taken at `revision`.
    let renamed = app.rekey_active_schematic(to.clone(), |engine| {
        if engine.revision() == revision {
            engine.mark_saved();
            false
        } else {
            // The new file holds a snapshot the document has moved past (an
            // undo back to an older state counts), so no undo or redo step
            // reproduces it and the document is not saved.
            engine.forget_save_point();
            true
        }
    });
    if renamed {
        crate::diagnostics::log_info(format!("[save-as] Wrote {}", to.display()));
        return app.follow_save_as_in_project(owner, from, &to, asked_by);
    }
    Task::none()
}

/// Routed by extension, not by an open tab, so a PCB whose tab closed
/// mid-write still logs and commits. Any letter case, as open accepts it, so
/// a board opened as `Board.SNXPCB` completes as a board (#1832).
pub(crate) fn is_pcb_path(path: &std::path::Path) -> bool {
    use crate::app::restore_job::RestoreKind;
    use crate::app::state::document_kinds::claimed_reader;
    claimed_reader(path).is_some_and(|reader| reader.reads() == RestoreKind::Pcb)
}

/// The project preview a save rebuilds (mockup row 1).
#[cfg(test)]
mod thumbnail_tests {
    use std::path::PathBuf;

    use signex_types::schematic::SchematicSheet;

    use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
    use crate::project_thumbnail::tests::small_sheet;
    use crate::project_thumbnail::{Ink, ThumbnailKind};

    fn project_path() -> PathBuf {
        PathBuf::from("/w/thumb/ProjectA.snxprj")
    }

    #[test]
    fn saving_a_sheet_of_a_project_without_a_board_renders_its_root_sheet() {
        let mut app = app_workspace("/w/thumb", &["Top.snxsch", "Sub.snxsch"]);
        let root = PathBuf::from("/w/thumb/Top.snxsch");
        let sub = PathBuf::from("/w/thumb/Sub.snxsch");
        open_with(&mut app.document_state, &root, small_sheet());
        open_with(&mut app.document_state, &sub, SchematicSheet::default());
        let _task = app.refresh_project_thumbnail(&sub);
        let kept = app
            .ui_state
            .project_thumbnails
            .get(&project_path())
            .expect("rendered");
        assert_eq!(kept.kind, ThumbnailKind::Sheet);
        let wires = kept.primitives.iter().filter(|p| p.ink == Ink::Wire);
        assert_eq!(
            wires.count(),
            1,
            "the root sheet's wire, not the empty sub-sheet"
        );
        assert!(kept.primitives.iter().any(|p| p.ink == Ink::PowerPort));
    }

    #[test]
    fn a_sheet_save_leaves_the_preview_of_a_project_with_a_board() {
        let mut app = app_workspace("/w/thumb", &["Top.snxsch"]);
        app.document_state.projects[0].data.pcb_file = Some("Board.snxpcb".to_string());
        let root = PathBuf::from("/w/thumb/Top.snxsch");
        open_with(&mut app.document_state, &root, small_sheet());
        let _task = app.refresh_project_thumbnail(&root);
        assert!(app.ui_state.project_thumbnails.is_empty());
    }

    #[test]
    fn a_root_sheet_that_is_not_loaded_renders_nothing() {
        let mut app = app_workspace("/w/thumb", &["Top.snxsch", "Sub.snxsch"]);
        let sub = PathBuf::from("/w/thumb/Sub.snxsch");
        open_with(&mut app.document_state, &sub, small_sheet());
        let _task = app.refresh_project_thumbnail(&sub);
        assert!(app.ui_state.project_thumbnails.is_empty());
    }

    #[test]
    fn a_loose_sheet_renders_nothing() {
        let mut app = app_workspace("/w/thumb", &["Top.snxsch"]);
        let loose = PathBuf::from("/w/elsewhere/Loose.snxsch");
        open_with(&mut app.document_state, &loose, small_sheet());
        let _task = app.refresh_project_thumbnail(&loose);
        assert!(app.ui_state.project_thumbnails.is_empty());
    }
}
