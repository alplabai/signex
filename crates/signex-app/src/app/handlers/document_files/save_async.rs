//! Off-thread schematic save (#859).
//!
//! `update` serialises the document (a cheap, consistent snapshot) and
//! returns a `Task` that does the blocking write. Until the completion
//! message arrives nothing is marked clean: the dirty flag clears only when
//! the engine is still at the revision the snapshot was taken at, so an
//! edit made while the write ran keeps the document dirty. A failed write
//! never touches the flag and reaches the Messages panel.

use std::path::PathBuf;

use anyhow::{Context, Result};
use iced::Task;
use signex_commands::admission::Subject;

use super::save_port::{SaveRoute, SheetSave};
use super::store_write::SaveExpect;
use crate::app::images::reencode::{Reencode, ReencodedWrite};
use crate::app::path_ops::PathOpId;
use crate::app::{FileMsg, Message, Signex, TabKind};
use crate::persist::{ContentHash, DocumentSaveDone, SaveOutcome};
use signex_types::pcb::PcbBoard;

/// How a schematic write is compared with its file before it lands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DiskCheck {
    /// Refuse when the file changed or is gone (Ctrl+S). A Save As to
    /// another file replaces what is there when it runs: the dialog asked.
    Compare,
    /// Refuse when the file changed or its folder is gone; write it when only
    /// the file is gone.
    CompareWritingMissing,
    /// Write over what the refused save found, as the person chose on its
    /// card; a later change asks again.
    Overwrite,
}

/// One save of a sheet as it was asked.
struct SaveRequest {
    target: PathBuf,
    /// The sheet's own path, under a Save As.
    save_as_from: Option<PathBuf>,
    check: DiskCheck,
    asked_by: Subject,
    /// Path operations registered from this mark on wait for the save
    /// (write-ledger M1).
    queued_before: Option<PathOpId>,
}

/// A sheet encoded for one save.
struct EncodedSheet {
    bytes: Vec<u8>,
    revision: u64,
    /// Names a picture copy that took a free name; `None` when no copy is
    /// owed.
    reencode: Option<Reencode>,
}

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

    /// [`Self::begin_schematic_save_asked`] of a save that was queued behind
    /// a store write while path operation ids below `queued_before` were
    /// pending: an operation registered after it waits for it instead of
    /// refusing it (write-ledger M1).
    pub(crate) fn begin_schematic_save_queued(
        &mut self,
        target: PathBuf,
        asked_by: Subject,
        queued_before: PathOpId,
    ) -> Result<Task<Message>> {
        begin_schematic_save_queued(self, target, asked_by, queued_before)
    }

    /// Snapshot the board of the PCB at `path` (its tab's, or the one parked
    /// when its dirty tab closed) and return the task that writes it
    /// atomically to its `.snxpcb`. `Ok(None)` means there is nothing to
    /// write: a clean tab must not rewrite the open-time snapshot over a file
    /// another tool or a git operation changed, and a board opened read-only
    /// (newer minor) is refused with an error. The completion routes through the
    /// same `DocumentSaved` message as a schematic save.
    pub(crate) fn begin_pcb_save(&mut self, path: PathBuf) -> Result<Option<Task<Message>>> {
        begin_pcb_save(self, path)
    }

    /// [`Self::begin_pcb_save`] asked by `asked_by`.
    pub(crate) fn begin_pcb_save_asked(
        &mut self,
        path: PathBuf,
        asked_by: Subject,
    ) -> Result<Option<Task<Message>>> {
        begin_pcb_save_asked(self, path, asked_by)
    }

    /// The PCB twin of [`Self::begin_schematic_save_queued`].
    pub(crate) fn begin_pcb_save_queued(
        &mut self,
        path: PathBuf,
        asked_by: Subject,
        queued_before: PathOpId,
    ) -> Result<Option<Task<Message>>> {
        begin_pcb_save_queued(self, path, asked_by, queued_before)
    }

    /// The PCB twin of [`Self::begin_schematic_save_unchecked`].
    pub(crate) fn begin_pcb_save_unchecked(
        &mut self,
        path: PathBuf,
    ) -> Result<Option<Task<Message>>> {
        begin_pcb_save_unchecked(self, path)
    }

    /// Run `job` off the UI thread. When the save's copies renamed one, the
    /// job's sheet is encoded again there and written instead (#3275).
    fn spawn_document_write(
        job: ReencodedWrite,
        target: PathBuf,
        revision: u64,
        save_as_from: Option<PathBuf>,
        hold: crate::autosave::SaveHold,
    ) -> Task<Message> {
        let sequence = job.sequence();
        let handed = job.bytes();
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || job.run())
                    .await
                    .unwrap_or_else(|join_error| {
                        (Err(format!("the save task failed: {join_error}")), handed)
                    })
            },
            move |(result, bytes)| {
                Message::File(FileMsg::DocumentSaved(DocumentSaveDone {
                    path: target.clone(),
                    revision,
                    save_as_from: save_as_from.clone(),
                    bytes,
                    sequence,
                    result,
                    recovery_hold: Some(hold.clone()),
                }))
            },
        )
    }

    /// A schematic write finished. Success clears the dirty marker only if
    /// the document is unchanged since the snapshot; the project git commit
    /// is queued here, after the file is on disk.
    pub(crate) fn handle_document_saved(&mut self, done: DocumentSaveDone) -> Task<Message> {
        handle_document_saved(self, done, None)
    }

    /// [`Self::handle_document_saved`] for a save `asked_by` asked: what the
    /// save triggers (its commit's summary read) goes as that subject.
    pub(crate) fn handle_document_saved_by(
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

    /// Once no write to the file `path` names (under any spelling) is still owed, warn about
    /// every spelling whose snapshot lost the ordering race and is still
    /// modified: a sibling spelling's newer bytes are on disk instead of its
    /// own, so it must be saved again. A same-document rapid Ctrl+S loser is
    /// not listed: its winner's completion has cleaned it by now. Runs from
    /// both completions, so the warning fires in either completion order.
    pub(crate) fn warn_unwritten_spellings(&mut self, path: &std::path::Path) {
        warn_unwritten_spellings(self, path)
    }

    /// Wait for every document write already in flight, then run `next`.
    /// Quit goes through here so the process never exits mid-write.
    pub(crate) fn wait_for_document_saves_then(&mut self, next: Task<Message>) -> Task<Message> {
        wait_for_document_saves_then(self, next)
    }

    pub(crate) fn mark_saved(
        &mut self,
        path: &std::path::Path,
        revision: u64,
        saved: crate::app::state::CommitBytes,
    ) {
        mark_saved(self, path, revision, saved)
    }

    /// A PCB write landed. Like `mark_saved`, a changed board revision means
    /// the bytes are stale: stay dirty and queue no "Save" commit. Routed by
    /// path, so a tab closed mid-write (no tab left) still commits.
    fn mark_pcb_saved(
        &mut self,
        path: &std::path::Path,
        revision: u64,
        saved: crate::app::state::CommitBytes,
    ) {
        mark_pcb_saved(self, path, revision, saved)
    }

    /// The bytes for `path` landed and match the document: clear its dirty
    /// markers, release a parked engine nothing holds open, and queue the
    /// project git commit.
    fn finish_clean_save(&mut self, path: &std::path::Path, saved: crate::app::state::CommitBytes) {
        finish_clean_save(self, path, saved)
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
    ) -> Task<Message> {
        apply_saved_as(self, from, to, revision)
    }

    fn apply_saved_as_to_active(
        &mut self,
        from: &std::path::Path,
        to: PathBuf,
        revision: u64,
    ) -> Task<Message> {
        apply_saved_as_to_active(self, from, to, revision)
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
        ..SaveRequest::plain(target, app.window_subject())
    };
    begin_schematic_save_checked(app, request)
}

fn begin_schematic_save_unchecked(app: &mut Signex, target: PathBuf) -> Result<Task<Message>> {
    let request = SaveRequest {
        check: DiskCheck::Overwrite,
        ..SaveRequest::plain(target, app.window_subject())
    };
    begin_schematic_save_checked(app, request)
}

fn begin_schematic_save_asked(
    app: &mut Signex,
    target: PathBuf,
    asked_by: Subject,
) -> Result<Task<Message>> {
    begin_schematic_save_checked(app, SaveRequest::plain(target, asked_by))
}

fn begin_schematic_save_queued(
    app: &mut Signex,
    target: PathBuf,
    asked_by: Subject,
    queued_before: PathOpId,
) -> Result<Task<Message>> {
    let request = SaveRequest {
        queued_before: Some(queued_before),
        ..SaveRequest::plain(target, asked_by)
    };
    begin_schematic_save_checked(app, request)
}

fn begin_sheet_save_as(
    app: &mut Signex,
    from: PathBuf,
    target: PathBuf,
    asked_by: Subject,
) -> Result<Task<Message>> {
    let is_own_file = app.is_save_as_onto_own_file(&from, &target);
    let request = SaveRequest {
        check: if is_own_file {
            DiskCheck::CompareWritingMissing
        } else {
            DiskCheck::Compare
        },
        save_as_from: (from != target).then_some(from),
        ..SaveRequest::plain(target, asked_by)
    };
    if is_pcb_path(&request.target) {
        let begun = begin_pcb_save_checked(app, request)?;
        return Ok(begun.unwrap_or_else(Task::none));
    }
    begin_schematic_save_checked(app, request)
}

impl SaveRequest {
    /// A plain save of the sheet at `target`, as Ctrl+S asks it.
    fn plain(target: PathBuf, asked_by: Subject) -> Self {
        Self {
            target,
            save_as_from: None,
            check: DiskCheck::Compare,
            asked_by,
            queued_before: None,
        }
    }
}

fn begin_schematic_save_checked(app: &mut Signex, request: SaveRequest) -> Result<Task<Message>> {
    let SaveRequest {
        target,
        save_as_from,
        check,
        asked_by,
        queued_before,
    } = request;
    let source = save_as_from.clone().unwrap_or_else(|| target.clone());
    refuse_while_files_move(app, &source, &target, queued_before)?;
    let store = match app.store_route(&target, save_as_from.as_deref(), asked_by)? {
        SaveRoute::Sink => None,
        SaveRoute::Store(store) => Some(*store),
        SaveRoute::Held(task) => return Ok(task),
    };
    let sheet = encode_sheet(app, &source, &target, save_as_from.is_some())?;
    let renamed = sheet.reencode.as_ref().map(Reencode::renamed);
    let expect = expectation(app, check, &target, save_as_from.is_some());
    // What the file held when the sheet was loaded or last saved.
    let recorded = recorded_version(app, expect, &source);
    let image_copies = app.begin_image_copies(&source, &target);
    let save = SheetSave {
        target,
        save_as_from,
        bytes: sheet.bytes,
        reencode: sheet.reencode,
        revision: sheet.revision,
        expect,
        recorded,
    };
    // The write's token is taken here, before its picture copies run, so
    // the quit waits for both, and its completion keeps the sheet unsaved
    // while a copy is still owed (#3249).
    let write = match store {
        Some(store) => app.begin_store_write(store, save),
        None => begin_sink_write(app, save),
    };
    Ok(Signex::noting_renamed_copies(image_copies, renamed).chain(write))
}

/// Refuse a save while something moves either of its files: a rename or
/// delete that would recreate one or lose these bytes (#859), a project
/// folder's move, or a checkout the write would race.
fn refuse_while_files_move(
    app: &mut Signex,
    source: &std::path::Path,
    target: &std::path::Path,
    queued_before: Option<PathOpId>,
) -> Result<()> {
    for path in [source, target] {
        app.refuse_save_while_path_op_before(path, queued_before)?;
        app.refuse_while_project_moves(path, "save")?;
        app.refuse_during_branch_switch(path)?;
    }
    Ok(())
}

/// What a save checked as `check` expects at `target`.
fn expectation(
    app: &Signex,
    check: DiskCheck,
    target: &std::path::Path,
    is_save_as: bool,
) -> SaveExpect {
    let saves = &app.document_state.document_saves;
    match check {
        DiskCheck::Compare if is_save_as => SaveExpect::Found,
        DiskCheck::Compare => SaveExpect::Recorded,
        DiskCheck::CompareWritingMissing => SaveExpect::RecordedOrAbsent,
        // No refusal recorded what was found: compared again, so the
        // person sees what they would replace.
        DiskCheck::Overwrite if app.effect_ports.is_some() => saves
            .seen_version(target)
            .map_or(SaveExpect::Recorded, SaveExpect::Seen),
        DiskCheck::Overwrite => SaveExpect::Found,
    }
}

/// The bytes the sheet at `source` is saved to `target` as.
fn encode_sheet(
    app: &mut Signex,
    source: &std::path::Path,
    target: &std::path::Path,
    is_save_as: bool,
) -> Result<EncodedSheet> {
    // A plain save of a project sheet may leave its library symbol
    // bodies in the project's table (#2212); a Save As embeds them.
    let refs_only = (!is_save_as)
        .then(|| app.prepare_project_bodies(source))
        .flatten();
    let engine = app
        .document_state
        .engines
        .get(source)
        .with_context(|| format!("no open schematic at {}", source.display()))?;
    let measure = crate::schematic_runtime::text_width::live_extent_measure();
    // A Save As makes a new document: the copy is written with an id of
    // its own, and the document takes it when the write lands (#2172). A
    // Save As onto another spelling of its own file (a case variant) is
    // the same document: it keeps its id.
    let new_document = is_save_as && !app.is_same_document_file(source, target);
    let encoded = if new_document {
        engine.serialize_as_copy_with_extents(
            signex_types::document_id::DocumentId::new().as_uuid(),
            measure,
        )
    } else {
        app.encode_sheet_for_save(engine, refs_only.as_ref(), measure)
    };
    let bytes = encoded
        .with_context(|| format!("encode schematic {}", source.display()))?
        .into_bytes();
    // Picked images the sheet places are copied into the target's
    // project before the write (#1116). The copies say which were renamed;
    // the write encodes the sheet again so it names them, or is refused
    // when it cannot (#3275).
    let copies_owed = !app.image_copies_for_save(source, target).is_empty();
    let reencode = copies_owed
        .then(|| app.reencode_for(engine, new_document, &bytes, refs_only.as_ref(), target));
    Ok(EncodedSheet {
        revision: engine.revision(),
        bytes,
        reencode,
    })
}

/// Write `save` through the sink: only a shell without ports.
fn begin_sink_write(app: &mut Signex, save: SheetSave) -> Task<Message> {
    let SheetSave {
        target,
        save_as_from,
        bytes,
        reencode,
        revision,
        expect,
        recorded,
    } = save;
    let mut job = app
        .document_state
        .document_saves
        .begin(target.clone(), bytes)
        .expecting(recorded);
    if expect == SaveExpect::RecordedOrAbsent {
        job = job.writing_a_missing_file();
        // A twin spelling that is a separate file is not the sheet's
        // own file to compare (#3301).
        if let Some(own) = &save_as_from {
            job = job.onto_a_spelling_of(own.clone());
        }
    }
    let hold = app.document_state.autosave.hold_for_save();
    let job = ReencodedWrite::new(job, reencode);
    Signex::spawn_document_write(job, target, revision, save_as_from, hold)
}

fn begin_pcb_save(app: &mut Signex, path: PathBuf) -> Result<Option<Task<Message>>> {
    let person = app.window_subject();
    begin_pcb_save_asked(app, path, person)
}

fn begin_pcb_save_asked(
    app: &mut Signex,
    path: PathBuf,
    asked_by: Subject,
) -> Result<Option<Task<Message>>> {
    begin_pcb_save_checked(app, SaveRequest::plain(path, asked_by))
}

fn begin_pcb_save_queued(
    app: &mut Signex,
    path: PathBuf,
    asked_by: Subject,
    queued_before: PathOpId,
) -> Result<Option<Task<Message>>> {
    let request = SaveRequest {
        queued_before: Some(queued_before),
        ..SaveRequest::plain(path, asked_by)
    };
    begin_pcb_save_checked(app, request)
}

fn begin_pcb_save_unchecked(app: &mut Signex, path: PathBuf) -> Result<Option<Task<Message>>> {
    let request = SaveRequest {
        check: DiskCheck::Overwrite,
        ..SaveRequest::plain(path, app.window_subject())
    };
    begin_pcb_save_checked(app, request)
}

fn begin_pcb_save_checked(app: &mut Signex, request: SaveRequest) -> Result<Option<Task<Message>>> {
    let SaveRequest {
        target,
        save_as_from,
        check,
        asked_by,
        queued_before,
    } = request;
    let is_save_as = save_as_from.is_some();
    let source = save_as_from.clone().unwrap_or_else(|| target.clone());
    refuse_while_files_move(app, &source, &target, queued_before)?;
    if !app.document_state.holds_pcb(&source) {
        anyhow::bail!("no open PCB at {}", source.display());
    }
    if !is_save_as && !app.document_state.is_document_dirty(&source) {
        return Ok(None);
    }
    // Refused before it waits for a bind or a running write.
    saveable_board(app, &source)?;
    let store = match app.store_route(&target, save_as_from.as_deref(), asked_by)? {
        SaveRoute::Sink => None,
        SaveRoute::Store(store) => Some(*store),
        SaveRoute::Held(task) => return Ok(Some(task)),
    };
    let expect = expectation(app, check, &target, is_save_as);
    let is_copy = is_save_as && !app.is_same_document_file(&source, &target);
    let save = SheetSave {
        bytes: encode_board(app, &source, is_copy)?,
        revision: (app.document_state.pcb_revisions.get(&source))
            .copied()
            .unwrap_or(0),
        recorded: recorded_version(app, expect, &source),
        expect,
        save_as_from,
        // A board has no pictures to copy, so nothing is re-encoded.
        reencode: None,
        target,
    };
    Ok(Some(match store {
        Some(store) => app.begin_store_write(store, save),
        None => begin_sink_write(app, save),
    }))
}

/// What the file held when the document at `source` was loaded or last
/// saved, for a write that compares with it.
fn recorded_version(
    app: &Signex,
    expect: SaveExpect,
    source: &std::path::Path,
) -> Option<ContentHash> {
    match expect {
        SaveExpect::Seen(_) | SaveExpect::Found => None,
        SaveExpect::Recorded | SaveExpect::RecordedOrAbsent => {
            app.document_state.document_saves.baseline(source)
        }
    }
}

/// The board of the PCB at `path`, unless it is stale or read-only.
fn saveable_board<'a>(app: &'a Signex, path: &std::path::Path) -> Result<&'a PcbBoard> {
    let board = app.document_state.pcb_board(path).with_context(|| {
        format!(
            "{} could not be re-read after a History restore, so the board in memory \
             is stale; close and reopen the tab (saving now would undo the restore)",
            path.display()
        )
    })?;
    if board.unknown.newer_minor_source.is_some() {
        anyhow::bail!(
            "{} opened read-only (newer format) — not saved",
            path.display()
        );
    }
    Ok(board)
}

/// The bytes of the board at `path`; a copy gets an id of its own (#2172).
fn encode_board(app: &Signex, path: &std::path::Path, is_copy: bool) -> Result<Vec<u8>> {
    let mut board = saveable_board(app, path)?.clone();
    if is_copy {
        board.uuid = signex_types::document_id::DocumentId::new().as_uuid();
    }
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .with_context(|| format!("encode PCB {}", path.display()))?;
    Ok(text.into_bytes())
}

fn handle_document_saved(
    app: &mut Signex,
    done: DocumentSaveDone,
    asked_by: Option<Subject>,
) -> Task<Message> {
    app.document_state.document_saves.finish(&done.path);
    // A lane scope's read of this file is read again (#3626).
    app.forget_saved_closed_sheet(&done.path);
    let outcome_path = done.path.clone();
    let DocumentSaveDone {
        path,
        revision,
        save_as_from,
        bytes,
        sequence,
        result,
        // Dropped when this function returns, i.e. after the copy
        // removal below was registered with the quit barrier.
        recovery_hold: _recovery_hold,
    } = done;
    let runs_for = asked_by.clone();
    let saved = crate::app::state::CommitBytes {
        bytes,
        sequence,
        asked_by,
    };
    // The copies a Save As landed, released whether or not it wrote.
    let landed = if save_as_from.is_some() {
        app.take_save_as_landed(&path)
    } else {
        Vec::new()
    };
    let reason = match result {
        Ok(SaveOutcome::Written) => None,
        // A newer snapshot of this path reached disk first; its own
        // completion decides dirty/git. Nothing of ours landed.
        Ok(SaveOutcome::Superseded) if save_as_from.is_none() => {
            app.document_state.document_saves.defer_superseded(path);
            app.warn_unwritten_spellings(&outcome_path);
            return Task::none();
        }
        Ok(SaveOutcome::Superseded) => Some(format!(
            "{} was not written: a newer write to it landed first",
            path.display()
        )),
        // Only a save onto the sheet's own file compares, so a Save As
        // under another spelling names the document by the key it holds.
        Ok(SaveOutcome::DiskChanged(drift)) => {
            app.handle_save_found_disk_drift(save_as_from.unwrap_or(path), drift);
            return Task::none();
        }
        Err(reason) => Some(reason),
    };
    if let Some(reason) = reason {
        let context = if save_as_from.is_some() {
            "Failed to save active document as"
        } else {
            "Failed to save active document"
        };
        app.document_state
            .document_saves
            .record_failure(path.clone(), reason.clone());
        app.report_write_failure(&path, context, &anyhow::anyhow!(reason));
        // The file is unchanged, so an Undo back to the save point that
        // the write was holding dirty may now read clean.
        app.document_state.sync_history_dirty(&outcome_path);
        return Task::none();
    }
    app.document_state.document_saves.clear_failure(&path);
    app.note_written_baseline(&path, &saved);
    // The real file is now at least as new as any recovery copy of
    // the document it was saved from (or over).
    let recovery_keys = [Some(path.clone()), save_as_from.clone()];
    // Where the sheet's pictures belong, judged before a Save As moves
    // its project's entry (#3275).
    let source = save_as_from.as_deref().unwrap_or(path.as_path());
    let picture_root = app.save_image_root(source, &path);
    let mut project_write = Task::none();
    match save_as_from {
        None if is_pcb_path(&path) => app.mark_pcb_saved(&path, revision, saved),
        None => app.mark_saved(&path, revision, saved),
        Some(from) if is_pcb_path(&path) => {
            super::board_save_as::apply_board_saved_as(app, &from, &path, revision, &saved);
        }
        Some(from) => {
            app.document_state.document_saves.forget_disk_records(&from);
            app.record_real_path_of(&path);
            let owner = app.waiver_owner_of(&from);
            project_write = app.apply_saved_as(&from, path.clone(), revision);
            // Only when the tab was re-keyed onto the copy; a Save As
            // that bailed leaves the document, and the id, as they were.
            let rekeyed = app.document_state.engines.contains_key(&path)
                && !app.document_state.engines.contains_key(&from);
            if rekeyed {
                // The document left `from`; a failure recorded for it
                // (a save refused over a changed file) is not its own now.
                app.document_state.document_saves.clear_failure(&from);
                app.adopt_saved_copy_id(&path, &saved, owner);
                // A project held since the copies started does not list
                // the sheet: its pictures are owed beside it (#3275).
                app.owe_landed_copies_at(landed, &picture_root);
            }
        }
    }
    // A picture the sheet shows whose copy failed (a Save As included).
    app.keep_unsaved_while_copy_owed_into(&path, &picture_root);
    app.warn_unwritten_spellings(&outcome_path);
    app.refresh_panel_ctx();
    let mut tasks: Vec<Task<Message>> = recovery_keys
        .iter()
        .flatten()
        .map(|key| app.autosave_after_save(key))
        .collect();
    tasks.push(project_write);
    tasks.push(app.refresh_project_thumbnail(&path));
    // Export Job profiles that run on save (mockup row 114).
    tasks.push(app.auto_runs_after_save(&path, runs_for));
    Task::batch(tasks)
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
    let Some(id) = signex_types::format::document_id_in_header("snxsch", &saved.bytes) else {
        return;
    };
    let Some(engine) = app.document_state.engines.get_mut(path) else {
        return;
    };
    let old = engine.document().uuid;
    engine.reassign_document_id(id.as_uuid());
    // The project follows the copy; its net waivers name the sheet by id.
    if !old.is_nil() && old != id.as_uuid() {
        app.follow_waivers(
            owner,
            old,
            id.as_uuid(),
            crate::app::document_ids::Follow::Move,
        );
    }
}

fn warn_unwritten_spellings(app: &mut Signex, path: &std::path::Path) {
    for path in app.document_state.document_saves.take_superseded(path) {
        if app.document_state.is_document_dirty(&path) {
            crate::diagnostics::log_warning(format!(
                "[save] {} was not written: a newer write to the same file landed first; \
                     it stays modified",
                path.display()
            ));
        }
    }
}

fn wait_for_document_saves_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    let barrier = app.document_state.document_saves.barrier();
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

fn mark_saved(
    app: &mut Signex,
    path: &std::path::Path,
    revision: u64,
    saved: crate::app::state::CommitBytes,
) {
    crate::diagnostics::log_info(format!("[save] Wrote {}", path.display()));
    // The file on disk now differs from what any earlier read saw.
    app.document_state.note_documents_changed();
    // Whatever revision this was, the file no longer holds what the run
    // that parked the sheet read: an undo cannot read clean (#2760).
    app.document_state.forget_parked_mark(path);
    // No engine backs `path` any more (renamed or closed meanwhile): the
    // bytes landed, but there is nothing to mark clean or to commit
    // under a name that no longer describes the document.
    let Some(engine) = app.document_state.engines.get(path) else {
        return;
    };
    // A different revision means the engine was replaced (History
    // restore) or edited; "Save X" would mislabel what is committed.
    if engine.revision() != revision {
        // The bytes that landed are a snapshot the document has moved
        // past: no undo or redo step reproduces the file now.
        // An undo during the write may have cleared the mark against the
        // old save point: the file holds the snapshot, the document
        // does not, so it is dirty again.
        if let Some(engine) = app.document_state.engines.get_mut(path) {
            engine.forget_save_point();
        }
        app.document_state.sync_history_dirty(path);
        return;
    }
    app.finish_clean_save(path, saved);
}

fn mark_pcb_saved(
    app: &mut Signex,
    path: &std::path::Path,
    revision: u64,
    saved: crate::app::state::CommitBytes,
) {
    crate::diagnostics::log_info(format!("[save] Wrote {}", path.display()));
    // A missing key reads as 0 on both sides (begin uses the same
    // fallback), so it can never pin a tab dirty.
    let current = app
        .document_state
        .pcb_revisions
        .get(path)
        .copied()
        .unwrap_or(0);
    if current != revision {
        // The file now holds a snapshot the board has moved past: no
        // history step reproduces it, so undo must not read clean.
        app.document_state.forget_board_save_point(path);
        app.document_state.sync_history_dirty(path);
        return;
    }
    app.finish_clean_save(path, saved);
}

fn finish_clean_save(
    app: &mut Signex,
    path: &std::path::Path,
    saved: crate::app::state::CommitBytes,
) {
    // A picture the sheet shows still owes its copy: the sheet stays
    // unsaved and its engine stays, so a later save can write it (#3249).
    let owes_copy = app.sheet_owes_image_copy(path);
    if !owes_copy {
        app.document_state.mark_document_clean(path);
    }
    // The tab closed mid-save and parked the engine because it was
    // dirty; now it is clean nothing needs it. A group undo that needed
    // it is then refused whole (#2760).
    if !owes_copy && !app.document_is_held_open(path) {
        app.document_state.remove_engine(path);
        app.document_state.document_saves.forget_disk_records(path);
    }
    let label = crate::app::state::sheet_refs::file_label(path);
    app.commit_bytes_to_project_git(path, &format!("Save {label}"), saved);
}

fn document_is_held_open(app: &Signex, path: &std::path::Path) -> bool {
    app.document_state.tabs.iter().any(|tab| tab.path == path)
        || app.undocked_sheet_paths().contains(path)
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
) -> Task<Message> {
    // The window that started the Save As shows the document, whichever
    // tab the main window has active now (#1794).
    if let Some(window) = app.undocked_schematic_window(from) {
        return app.run_in_window_document(window, |app| {
            app.apply_saved_as_to_active(from, to.clone(), revision)
        });
    }
    app.apply_saved_as_to_active(from, to, revision)
}

fn apply_saved_as_to_active(
    app: &mut Signex,
    from: &std::path::Path,
    to: PathBuf,
    revision: u64,
) -> Task<Message> {
    let still_active = matches!(
        app.document_state.tabs.get(app.document_state.active_tab),
        Some(tab) if matches!(tab.kind, TabKind::Schematic) && tab.path == from
    );
    if !still_active || app.save_as_target_is_other_open_document(&to) {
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
        if app.save_as_target_is_other_open_document(&to) {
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
        return app.follow_save_as_in_project(owner, from, &to);
    }
    Task::none()
}

/// Routed by extension, not by an open tab, so a PCB whose tab closed
/// mid-write still logs and commits. Any letter case, as open accepts it, so
/// a board opened as `Board.SNXPCB` completes as a board (#1832).
pub(crate) fn is_pcb_path(path: &std::path::Path) -> bool {
    use crate::app::file_extension::has_extension;
    has_extension(path, "snxpcb") || has_extension(path, "standard_pcb")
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
