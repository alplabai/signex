//! Component Preview handlers — the five preview tabs (Preview /
//! Parameters / Supply / Datasheet / Simulation): editor events, tab
//! selection, and saving a row.
//!
//! Extracted verbatim from the library dispatcher (`dispatch/library`);
//! pure code motion, zero behaviour change.

use super::*;
use crate::library::messages::DatasheetMsg;
use crate::library::refresh::RefreshFollowUp;
use crate::library::writes::{
    ModelSave, PreviewRowSave, RowEdit, RowStart, WriteFailure, WriteKind, WritePermit,
    row_edit_task,
};
use signex_commands::admission::Subject;

/// One Component Preview row save, ready to run.
struct RowWrite {
    library_path: std::path::PathBuf,
    table: String,
    /// The copy to write (hashed, stamped).
    row: signex_library::ComponentRow,
    /// Library-relative paths of the pinned PDFs committed with the row.
    needed: Vec<String>,
    /// Hashes of the staged PDFs the row pins.
    saved_hashes: Vec<String>,
    /// The edited SPICE model the row points at, written before it.
    sim: Option<ModelSave>,
}

/// What a row write is let in by.
pub(super) enum RowStamp {
    /// The permit the save got before its PDFs were stored.
    Admitted(WritePermit),
    /// Nothing yet: the write is admitted for who asked for the save.
    For(Subject),
}

impl Signex {
    /// Trace-only signal: a Component Preview tab was opened for the
    /// given address. Fired alongside `OpenComponentRow`.
    pub(super) fn handle_component_preview_opened(
        &mut self,
        path: std::path::PathBuf,
        table: String,
        row_id: RowId,
    ) -> Task<Message> {
        handle_component_preview_opened(self, path, table, row_id)
    }

    /// Component Preview event handler.
    pub(super) fn handle_editor_event(
        &mut self,
        address: EditorAddress,
        msg: EditorMsg,
    ) -> Task<Message> {
        handle_editor_event(self, address, msg)
    }

    /// Show `tab`, and look up off the UI thread whatever primitives it
    /// shows that the preview has not resolved yet (#859).
    fn handle_select_preview_tab(
        &mut self,
        address: &EditorAddress,
        tab: PreviewTab,
    ) -> Task<Message> {
        handle_select_preview_tab(self, address, tab)
    }

    /// The header's parse pill (mockup row 128): switch to the Parameters tab, where
    /// every field that can fail to parse lives, and focus the first one.
    fn show_first_unparsed_field(&mut self, address: &EditorAddress) -> Task<Message> {
        show_first_unparsed_field(self, address)
    }

    /// The Save button. A row that pins PDFs picked this session first has
    /// them written on a worker (`datasheet_save`), then saved when that
    /// finishes; any other row saves at once.
    pub(super) fn handle_save_row(&mut self, address: &EditorAddress) -> Task<Message> {
        handle_save_row(self, address)
    }

    /// Log a failed row save and raise the Save Failed card: the dirty
    /// flag stays set, so without the card the Save button looks like it
    /// worked (#110).
    pub(crate) fn report_save_row_failure(&mut self, error: &anyhow::Error) {
        report_save_row_failure(self, error)
    }

    /// Write the row on a worker, committing the PDFs it pins from this
    /// session (which must be among `written_assets`, the ones already
    /// stored beside the library) with it. The write takes its turn in the
    /// library's queue, so it neither overtakes nor is overtaken by the
    /// other row writes of that library (#893).
    ///
    /// The row saved is the copy in `saving_row`, taken when Save was
    /// pressed; edits made meanwhile stay unsaved. `batch` names the Save
    /// All whose settle step needs the outcome, recorded in
    /// `LibraryState::batch_row_failures` instead of raising a card.
    pub(super) fn begin_row_write(
        &mut self,
        address: &EditorAddress,
        written_assets: &[String],
        stamp: RowStamp,
        batch: Option<u64>,
    ) -> anyhow::Result<Task<Message>> {
        begin_row_write(self, address, written_assets, stamp, batch)
    }

    /// A row save finished.
    pub(in crate::app::dispatch::library) fn preview_row_saved(
        &mut self,
        address: EditorAddress,
        generation: u64,
        batch: Option<u64>,
        saved: PreviewRowSave,
        written: Option<Box<signex_library::ComponentRow>>,
        outcome: Result<Option<u64>, WriteFailure>,
    ) -> Task<Message> {
        preview_row_saved(self, address, generation, batch, saved, written, outcome)
    }

    /// Everything a row save needs, taken from the editor: the copy to
    /// write and the PDFs it pins. `Ok(None)` when the editor is gone.
    /// A failure leaves the editor as it was before the save, not saving.
    fn prepare_row_write(
        &mut self,
        address: &EditorAddress,
        written_assets: &[String],
        stamp: RowStamp,
    ) -> anyhow::Result<Option<(RowWrite, WritePermit)>> {
        prepare_row_write(self, address, written_assets, stamp)
    }

    /// The row write, and the edited model it points at (attached by the
    /// caller, which picks the library it is saved in).
    fn row_write_of(
        address: &EditorAddress,
        state: &mut RowEditorMut<'_>,
        written_assets: &[String],
        now: chrono::DateTime<chrono::Utc>,
    ) -> anyhow::Result<(RowWrite, Option<signex_library::SimModel>)> {
        use anyhow::Context as _;
        if state.draft.saving_row.is_none() {
            // A typed number still in its edit buffer is part of the row.
            crate::library::component_preview::updates::flush_edit_buffers(state)
                .map_err(anyhow::Error::msg)?;
        }
        let mut row = state
            .draft
            .saving_row
            .clone()
            .unwrap_or_else(|| state.draft.row.clone());
        let saved_hashes: Vec<String> = state
            .draft
            .staged_assets_pinned_by(&row)
            .into_iter()
            .map(|asset| asset.hash)
            .collect();
        let needed =
            super::datasheet_save::asset_rel_paths(&state.draft.staged_assets_pinned_by(&row));
        if let Some(missing) = needed.iter().find(|rel| !written_assets.contains(rel)) {
            anyhow::bail!("a datasheet PDF ({missing}) is not stored yet; save again");
        }
        let sim = super::sim_model_save::unsaved_sim_of(state.draft, &row);
        // A document added and never filled in is not saved (#1231).
        row.drop_empty_documents();
        row.updated = now;
        // A stale hash would be written alongside the new content, so a
        // hash failure fails the save instead of being warned past.
        row.refresh_content_hash()
            .context("refresh row content hash")?;
        let write = RowWrite {
            library_path: address.library_path.clone(),
            table: address.table.clone(),
            row,
            needed,
            saved_hashes,
            sim: None,
        };
        Ok((write, sim))
    }

    /// A row save was refused or failed: the editor is no longer saving, and
    /// offers "Reload saved version" when the row moved on.
    fn row_write_failed(&mut self, address: &EditorAddress, stale: bool) {
        row_write_failed(self, address, stale)
    }

    /// The row was written at `revision`: settle the editor.
    fn apply_row_written(
        &mut self,
        address: &EditorAddress,
        row: signex_library::ComponentRow,
        saved_hashes: &[String],
        saved_sim: Option<&signex_library::SimModel>,
        revision: Option<u64>,
    ) {
        apply_row_written(self, address, row, saved_hashes, saved_sim, revision)
    }

    /// Replace the working copy of one Component Preview with the row the
    /// library stores now (content and base revision), dropping its unsaved
    /// edits. A row that cannot be read keeps the working copy.
    ///
    /// `require_clean` is for a reload of a copy that was clean when asked:
    /// it yields to edits typed before the read lands. Without it the edits
    /// that existed when it was asked for are replaced, and newer ones are
    /// kept.
    pub(crate) fn reload_editor_from_server(
        &mut self,
        address: &EditorAddress,
        require_clean: bool,
    ) -> Task<Message> {
        reload_editor_from_server(self, address, require_clean)
    }

    /// After a write to `rows` that did not go through their Component
    /// Previews (browser cell or modal edit, primitive bind, cascade), bring
    /// every CLEAN preview of those rows to the stored content and revision.
    /// A DIRTY preview keeps its base revision so its own save is refused as
    /// stale (#115) instead of silently overwriting the write. The rows are
    /// read off the UI thread; a preview edited before its read lands keeps
    /// the edits.
    pub(crate) fn refresh_clean_editors(
        &mut self,
        library_path: &std::path::Path,
        rows: &[RowId],
    ) -> Task<Message> {
        refresh_clean_editors(self, library_path, rows)
    }

    /// [`Self::refresh_clean_editors`] on this thread, for the save that is
    /// blocking by design (`save_primitive_tab_blocking`, tests only).
    #[cfg(test)]
    pub(crate) fn refresh_clean_editors_blocking(
        &mut self,
        library_path: &std::path::Path,
        rows: &[RowId],
    ) {
        self.forget_dirty_editors_of(library_path, rows);
        for address in self.clean_editors_of(library_path, rows) {
            let (library, drafts, asker) = library_parts(self);
            library.reload_editor_blocking(drafts, &asker, &address, true);
        }
    }

    /// After a primitive save's cascade moved `rows`: every Component
    /// Preview of them with unsaved edits keeps those edits and takes the
    /// cascade's pins and the stored base revision, so its own save is not
    /// refused for a change this session made (#1840). Read off the UI
    /// thread.
    pub(crate) fn rebase_dirty_editors(
        &mut self,
        library_path: &std::path::Path,
        rows: &[RowId],
    ) -> Task<Message> {
        rebase_dirty_editors(self, library_path, rows)
    }

    /// [`Self::rebase_dirty_editors`] on this thread, for the blocking save
    /// (tests only).
    #[cfg(test)]
    pub(crate) fn rebase_dirty_editors_blocking(
        &mut self,
        library_path: &std::path::Path,
        rows: &[RowId],
    ) {
        for address in self.dirty_editors_of(library_path, rows) {
            let (library, drafts, asker) = library_parts(self);
            library.rebase_editor_blocking(drafts, &asker, &address);
        }
    }

    fn dirty_editors_of(
        &self,
        library_path: &std::path::Path,
        rows: &[RowId],
    ) -> Vec<EditorAddress> {
        dirty_editors_of(self, library_path, rows)
    }

    /// An editor of a written row keeps its old base until a reload lands
    /// (a clean one's reload yields to an edit typed first), so its saved
    /// position names disk content the library no longer stores: undo must
    /// not read it clean. An editor whose own save is in flight is left
    /// alone.
    fn forget_dirty_editors_of(&mut self, library_path: &std::path::Path, rows: &[RowId]) {
        forget_dirty_editors_of(self, library_path, rows)
    }

    fn clean_editors_of(
        &self,
        library_path: &std::path::Path,
        rows: &[RowId],
    ) -> Vec<EditorAddress> {
        clean_editors_of(self, library_path, rows)
    }

    /// Close one Component Preview editor, discarding its draft: closes
    /// the tab that shows it, or drops the orphan editor state when no
    /// tab does.
    pub(crate) fn close_component_preview(&mut self, address: &EditorAddress) -> Task<Message> {
        close_component_preview(self, address)
    }

    /// The user's own close (the header close button): a dirty row draft is
    /// parked like a tab bar close (#110). Without a tab it is the discard.
    pub(crate) fn close_component_preview_parking_dirty(
        &mut self,
        address: &EditorAddress,
    ) -> Task<Message> {
        close_component_preview_parking_dirty(self, address)
    }

    fn component_preview_tab(&self, address: &EditorAddress) -> Option<usize> {
        component_preview_tab(self, address)
    }

    /// Title every Component Preview tab with its row's current part
    /// number, so a part number set after the tab opened (a new component
    /// named in the browser, an edit in the preview) shows on the tab
    /// (#1844).
    pub(crate) fn sync_component_tab_titles(&mut self) {
        sync_component_tab_titles(self)
    }
}

fn handle_component_preview_opened(
    _app: &mut Signex,
    path: std::path::PathBuf,
    table: String,
    row_id: RowId,
) -> Task<Message> {
    tracing::debug!(
        target: "signex::library",
        path = %path.display(),
        table = %table,
        row_id = %row_id,
        "ComponentPreviewOpened — Component Preview tab opened"
    );
    Task::none()
}

fn handle_editor_event(app: &mut Signex, address: EditorAddress, msg: EditorMsg) -> Task<Message> {
    // The write the save started has finished: it must be settled
    // (and its in-flight mark released) whatever the mount has become.
    let msg = match msg {
        EditorMsg::Datasheet(DatasheetMsg::AssetsStored { generation, result }) => {
            return app.finish_staged_asset_store(&address, generation, result);
        }
        // A refused file is also reported to the Messages panel, not
        // only on the Datasheet tab.
        EditorMsg::Datasheet(DatasheetMsg::UploadResult(picked)) => {
            if let Some(Err(reason)) = &picked.file {
                crate::diagnostics::log_warning(format!(
                    "[library] datasheet PDF not pinned: {reason}"
                ));
                app.sync_diagnostics_panel_ctx();
            }
            EditorMsg::Datasheet(DatasheetMsg::UploadResult(picked))
        }
        other => other,
    };
    // Navigation stays available on a read-only mount (including
    // scroll / cursor / selection actions in the SPICE deck, which
    // never change its text); every other event edits or saves the
    // row, so it is refused with the explanation card before any
    // draft state changes.
    let navigates = match &msg {
        EditorMsg::CloseEditor
        | EditorMsg::SelectTab(_)
        | EditorMsg::OpenWhereUsedTab
        | EditorMsg::UnparsedFieldsPillPressed => true,
        EditorMsg::Datasheet(DatasheetMsg::Open(_)) => true,
        EditorMsg::SimBodyAction(action) => !action.is_edit(),
        _ => false,
    };
    // The lease hook is asked below, by `preview_edit_refusal`, which
    // keeps Save out of it.
    if !navigates && app.refuse_read_only_mount(&address.library_path) {
        return Task::none();
    }
    // A row another user holds opened read-only (#3425); the footer says
    // who. Reloading it is fine, it changes nothing stored.
    let reloads = matches!(
        msg,
        EditorMsg::ReloadRequested | EditorMsg::ReloadConfirmed | EditorMsg::ReloadCancelled
    );
    if !navigates && !reloads && app.row_is_read_only_for_lock(&address) {
        return Task::none();
    }
    // A delete of this library would discard the edit: refuse it with the
    // editors' one message, leaving the copy as it was (#2045).
    if let Some(refusal) = app.preview_edit_refusal(&address, &msg) {
        rename_guard::log_refusal_once(&mut app.library.last_refusal, &refusal);
        app.sync_diagnostics_panel_ctx();
        return Task::none();
    }
    if !rename_guard::editor_msg_is_view_only(&msg) {
        rename_guard::note_edit_went_ahead(&mut app.library.last_refusal);
    }
    match msg {
        EditorMsg::CloseEditor => return app.close_component_preview_parking_dirty(&address),
        EditorMsg::SaveDraft => return app.handle_save_row(&address),
        // Save & Close: the server releases the edit lock with this save.
        EditorMsg::Commit => {
            let saved = app.handle_save_row(&address);
            app.note_final_save(&address);
            return saved;
        }
        EditorMsg::ReloadRequested | EditorMsg::ReloadConfirmed
            if app.row_editor(&address).is_some_and(|state| {
                state.draft.saving_row.is_some() || state.draft.binding_primitive
            }) =>
        {
            // The row is being saved: reloading now would drop the copy
            // being saved. Reload once the save has finished.
            crate::diagnostics::log_info(
                "Reload was ignored: this row is being saved. Reload again once the save has finished.",
            );
            app.sync_diagnostics_panel_ctx();
            return Task::none();
        }
        EditorMsg::ReloadRequested => {
            // Nothing to lose when the copy is clean: reload at once.
            let needs_confirm = app.row_has_unsaved_edits(&address);
            if needs_confirm {
                if let Some(state) = app.row_editor_mut(&address) {
                    state.gui.reload_confirming = true;
                }
                return Task::none();
            }
            // Clean now, so a reload that lands after the user typed must
            // not replace what was typed.
            return app.reload_editor_from_server(&address, true);
        }
        EditorMsg::ReloadConfirmed => {
            // The bar goes at once; the read that replaces the copy
            // lands later (#1756).
            if let Some(state) = app.row_editor_mut(&address) {
                state.gui.reload_confirming = false;
            }
            return app.reload_editor_from_server(&address, false);
        }
        EditorMsg::ReloadCancelled => {
            if let Some(state) = app.row_editor_mut(&address) {
                state.gui.reload_confirming = false;
            }
            return Task::none();
        }
        EditorMsg::SelectTab(tab) => return app.handle_select_preview_tab(&address, tab),
        EditorMsg::UnparsedFieldsPillPressed => {
            return app.show_first_unparsed_field(&address);
        }
        EditorMsg::OpenWhereUsedTab => {
            if let Some(state) = app.row_editor_mut(&address) {
                state.gui.active_tab = PreviewTab::Preview;
            }
            return Task::none();
        }
        // Submit-for-review is dropped from the Component Preview
        // surface in v0.9-refactor-2 — review workflows happen
        // outside the row context. The variants stay in the message
        // tree for potential future revival.
        EditorMsg::SubmitForReview
        | EditorMsg::SubmitForReviewNotesChanged(_)
        | EditorMsg::SubmitForReviewCancel
        | EditorMsg::SubmitForReviewConfirm
        | EditorMsg::SubmitForReviewResult(_) => {
            // `warn!`, not `debug!`: the user pressed a control and it
            // did nothing. `debug!` is below the default
            // `LevelFilter::Info`, so in a shipped build that refusal
            // reached no one — the click looked like a hang.
            tracing::warn!(
                target: "signex::library",
                "submit for review did nothing: it is not wired up in the Component \
                 Preview surface"
            );
            return Task::none();
        }
        EditorMsg::Datasheet(DatasheetMsg::Open(index)) => {
            return app.open_datasheet_document(&address, index);
        }
        EditorMsg::Datasheet(DatasheetMsg::UploadDialog(index)) => {
            return app.begin_datasheet_pick(&address, index);
        }
        _ => {}
    }

    let home = app
        .library
        .library_at(&address.library_path)
        .map(|lib| lib.library_id);
    let Some(mut state) = app.row_editor_mut(&address) else {
        return Task::none();
    };
    state.draft.home_library_id = home;
    apply_inline_edit(&mut state, msg);
    Task::none()
}

fn handle_select_preview_tab(
    app: &mut Signex,
    address: &EditorAddress,
    tab: PreviewTab,
) -> Task<Message> {
    let Some(state) = app.row_editor_mut(address) else {
        return Task::none();
    };
    state.gui.active_tab = tab;
    let (library, drafts, asker) = library_parts(app);
    crate::library::preview_reads::tab_resolve_task(library, drafts, &asker, address, tab)
}

fn show_first_unparsed_field(app: &mut Signex, address: &EditorAddress) -> Task<Message> {
    let Some(name) = app.row_editor(address).and_then(|state| {
        state
            .first_unparsed_field()
            .map(|(name, _)| name.to_string())
    }) else {
        return Task::none();
    };
    let shown = app.handle_select_preview_tab(address, PreviewTab::Parameters);
    let field = crate::library::editor::unparsed_field_id(address, &name);
    Task::batch([shown, iced::widget::operation::focus(field)])
}

fn handle_save_row(app: &mut Signex, address: &EditorAddress) -> Task<Message> {
    match app.begin_save_row(address) {
        Ok(task) => task,
        Err(e) => {
            app.report_save_row_failure(&e);
            Task::none()
        }
    }
}

fn report_save_row_failure(app: &mut Signex, error: &anyhow::Error) {
    // An unbound project folder: its card has the way out.
    if crate::app::handlers::document_files::UnboundSave::find(error).is_some() {
        app.report_save_failure("save row failed", error);
        return;
    }
    crate::diagnostics::log_error("save row failed", error);
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::save(
        signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_ROW_NOT_SAVED)
            .arg("error", format!("{error:#}")),
    ));
}

fn begin_row_write(
    app: &mut Signex,
    address: &EditorAddress,
    written_assets: &[String],
    stamp: RowStamp,
    batch: Option<u64>,
) -> anyhow::Result<Task<Message>> {
    let Some((write, permit)) = app.prepare_row_write(address, written_assets, stamp)? else {
        return Ok(Task::none());
    };
    let generation = app
        .row_editor(address)
        .map_or(0, |state| state.draft.saving_generation);
    let RowWrite {
        library_path,
        table,
        row,
        needed,
        saved_hashes,
        sim,
    } = write;
    let kind = WriteKind::PreviewRowSaved {
        address: address.clone(),
        generation,
        batch,
        saved: Box::new(PreviewRowSave {
            row: row.clone(),
            saved_hashes,
            sim: sim.as_ref().and_then(ModelSave::edited).cloned(),
            cascaded_elsewhere: Default::default(),
        }),
    };
    let edit = RowEdit {
        table,
        row_id: address.row_id,
        start: RowStart::FullOverCascade(Box::new(row)),
        patch: None,
        assets: needed,
        sim,
        message: "edit row (signex-app)",
    };
    let library = &mut app.library;
    Ok(row_edit_task(library, &library_path, permit, kind, edit))
}

fn preview_row_saved(
    app: &mut Signex,
    address: EditorAddress,
    generation: u64,
    batch: Option<u64>,
    saved: PreviewRowSave,
    written: Option<Box<signex_library::ComponentRow>>,
    outcome: Result<Option<u64>, WriteFailure>,
) -> Task<Message> {
    // The save this result belongs to is gone when its editor was
    // closed (and maybe reopened, even saved again) meanwhile: the
    // editor then holds a different live row, which this result must
    // not settle.
    let current = app.row_editor(&address).is_some_and(|state| {
        state.draft.saving_row.is_some() && state.draft.saving_generation == generation
    });
    // A final save releases the edit lock with the write (#3425).
    app.library.database.locks.saved(&address, outcome.is_ok());
    let mut cleanup = Task::none();
    let model_refresh;
    match outcome {
        Ok(revision) => {
            let sim_ref = saved.row.sim_ref;
            app.settle_model_debt(sim_ref, &saved.cascaded_elsewhere);
            let moved = &saved.cascaded_elsewhere.moved;
            model_refresh = if saved.sim.is_some() {
                app.refresh_model_editors(&address, sim_ref, moved)
            } else {
                app.refresh_moved_elsewhere(&address, moved)
            };
            if current {
                let row = written.map_or(saved.row, |row| *row);
                let sim = saved.sim.as_ref();
                app.apply_row_written(&address, row, &saved.saved_hashes, sim, revision);
                // The library holds what the recovery copy held (#2141).
                if app.row_editor(&address).is_some_and(|s| !s.draft.dirty) {
                    cleanup = app.autosave_after_save(&address.synthetic_tab_path());
                }
            }
        }
        Err(failure) => {
            // The model was stored and its cascade ran before the row
            // was refused: a library it skipped is owed, and the rows
            // it moved are stale (#3351).
            app.settle_model_debt(saved.row.sim_ref, &saved.cascaded_elsewhere);
            model_refresh = app.refresh_moved_elsewhere(&address, &saved.cascaded_elsewhere.moved);
            if current {
                app.row_write_failed(&address, failure.row_changed);
            }
            let error =
                anyhow::anyhow!("update row in table {}: {}", address.table, failure.reason);
            app.record_row_failure(&address, batch, &error);
        }
    }
    // The batch's settle waits for this write, success or failure.
    app.library.batch_rows_in_flight.remove(&generation);
    // The editor stays dirty on its old base revision after a failure;
    // the refresh shows what is stored. Built before the resume: a
    // resumed Close Library unmounts at once.
    let refresh = app.refresh_library_task(&address.library_path, RefreshFollowUp::Nothing);
    Task::batch([
        refresh,
        model_refresh,
        cleanup,
        app.resume_parked_settle(batch),
    ])
}

fn prepare_row_write(
    app: &mut Signex,
    address: &EditorAddress,
    written_assets: &[String],
    stamp: RowStamp,
) -> anyhow::Result<Option<(RowWrite, WritePermit)>> {
    if !app.document_state.row_drafts.contains_key(address) {
        return Ok(None);
    }
    let library_path = address.library_path.clone();
    // The mounted adapter still points at the old path while the library
    // is being renamed (#859); a row write names its table, which a
    // table rename running would take away (#3260).
    let permitted = app
        .refuse_while_path_op(&library_path, "saved")
        .and_then(|()| app.refuse_while_table_renames(address))
        .and_then(|()| app.refuse_row_while_blocked(address))
        .and_then(|()| match stamp {
            RowStamp::Admitted(permit) => Ok(permit),
            RowStamp::For(asked_by) => app.admit_library_write(&library_path, asked_by),
        });
    let now = app.ui_state.io.clock.now().with_timezone(&chrono::Utc);
    let Some(mut state) = app.row_editor_mut(address) else {
        return Ok(None);
    };
    let prepared = permitted
        .and_then(|permit| {
            let write = Signex::row_write_of(address, &mut state, written_assets, now)?;
            Ok((write, permit))
        })
        .and_then(|((mut write, sim), permit)| {
            let asked_by = &permit.asked_by;
            write.sim = match (sim, write.row.sim_ref) {
                (Some(sim), Some(sim_ref)) => {
                    let base = app
                        .row_editor(address)
                        .and_then(|state| state.draft.sim_base.clone());
                    let model = app.model_write_of(&library_path, sim, base, sim_ref, asked_by)?;
                    Some(ModelSave::Edited(Box::new(model)))
                }
                // A model not edited again may still owe rows of another
                // library their update (#3271).
                (None, Some(sim_ref)) => app
                    .model_debt_of(&library_path, sim_ref, asked_by)
                    .map(ModelSave::Owed),
                _ => None,
            };
            Ok((write, permit))
        });
    if prepared.is_err()
        && let Some(state) = app.row_editor_mut(address)
    {
        state.draft.abort_save();
    }
    prepared.map(Some)
}

fn row_write_failed(app: &mut Signex, address: &EditorAddress, stale: bool) {
    if let Some(state) = app.row_editor_mut(address) {
        state.draft.abort_save();
        if stale {
            state.draft.stale_base = true;
        }
    }
}

fn apply_row_written(
    app: &mut Signex,
    address: &EditorAddress,
    mut row: signex_library::ComponentRow,
    saved_hashes: &[String],
    saved_sim: Option<&signex_library::SimModel>,
    revision: Option<u64>,
) {
    row.server_revision = revision;
    let Some(state) = app.row_editor_mut(address) else {
        return;
    };
    let snapshot = state.draft.saving_row.take();
    let edited_since_save = snapshot.is_some_and(|saved| saved != state.draft.row);
    state.draft.stale_base = false;
    state.gui.reload_confirming = false;
    if edited_since_save {
        // The saved copy is stored; what was typed since is not.
        // Only the new base revision is taken over, and the pins and
        // version a cascade moved the saved copy to (#1840).
        state.draft.rebase_onto_cascade(&row);
        // Whatever the history says, the row differs from the copy
        // stored: no undo may read it clean.
        if !state.draft.history.is_dirty() {
            state.draft.history.forget();
        }
        state.draft.dirty = true;
        super::sim_model_save::settle_saved_sim(state.draft, saved_sim, &row);
    } else {
        // The pins the write set (the SPICE model version) reach every
        // history state, so an undo cannot bring back an older pin.
        state.draft.history.rebase_onto_cascade(&row);
        super::sim_model_save::settle_saved_sim(state.draft, saved_sim, &row);
        state.draft.row = row;
        // Clean at the saved position; a position forgotten meanwhile
        // (an edit the history cannot reproduce) stays dirty.
        state.draft.sync_dirty();
        state.draft.dirty |= state.draft.has_unsaved_sim;
        state.gui.datasheet_errors.clear();
    }
    // Written and committed: those staged copies are spent (a PDF
    // picked since stays staged).
    state
        .draft
        .staged_datasheets
        .retain(|hash, _| !saved_hashes.contains(hash));
}

fn reload_editor_from_server(
    app: &mut Signex,
    address: &EditorAddress,
    require_clean: bool,
) -> Task<Message> {
    let (library, drafts, asker) = library_parts(app);
    let task = crate::library::preview_reads::reload_task(
        library,
        drafts,
        &asker,
        address,
        require_clean,
        true,
    );
    // A row whose library is gone logs a warning instead of reading.
    app.sync_diagnostics_panel_ctx();
    task
}

fn refresh_clean_editors(
    app: &mut Signex,
    library_path: &std::path::Path,
    rows: &[RowId],
) -> Task<Message> {
    app.forget_dirty_editors_of(library_path, rows);
    let clean = app.clean_editors_of(library_path, rows);
    let (library, drafts, asker) = library_parts(app);
    let tasks: Vec<_> = clean
        .iter()
        .map(|address| {
            crate::library::preview_reads::reload_task(
                library, drafts, &asker, address, true, false,
            )
        })
        .collect();
    app.sync_diagnostics_panel_ctx();
    Task::batch(tasks)
}

fn rebase_dirty_editors(
    app: &mut Signex,
    library_path: &std::path::Path,
    rows: &[RowId],
) -> Task<Message> {
    let dirty = app.dirty_editors_of(library_path, rows);
    let (library, drafts, asker) = library_parts(app);
    let tasks: Vec<_> = dirty
        .iter()
        .map(|address| crate::library::preview_reads::rebase_task(library, drafts, &asker, address))
        .collect();
    app.sync_diagnostics_panel_ctx();
    Task::batch(tasks)
}

fn dirty_editors_of(
    app: &Signex,
    library_path: &std::path::Path,
    rows: &[RowId],
) -> Vec<EditorAddress> {
    app.document_state
        .row_drafts
        .keys()
        .filter(|a| {
            a.library_path == library_path
                && rows.contains(&a.row_id)
                && app.row_has_unsaved_edits(a)
        })
        .cloned()
        .collect()
}

fn forget_dirty_editors_of(app: &mut Signex, library_path: &std::path::Path, rows: &[RowId]) {
    for (a, draft) in app.document_state.row_drafts.iter_mut() {
        if a.library_path == library_path && rows.contains(&a.row_id) && draft.saving_row.is_none()
        {
            draft.history.forget();
        }
    }
}

fn clean_editors_of(
    app: &Signex,
    library_path: &std::path::Path,
    rows: &[RowId],
) -> Vec<EditorAddress> {
    app.document_state
        .row_drafts
        .keys()
        .filter(|a| {
            a.library_path == library_path
                && rows.contains(&a.row_id)
                && !app.row_has_unsaved_edits(a)
        })
        .cloned()
        .collect()
}

fn close_component_preview(app: &mut Signex, address: &EditorAddress) -> Task<Message> {
    if let Some(idx) = app.component_preview_tab(address) {
        return app.close_tab_now(idx);
    }
    app.close_row_editor(address);
    app.library.alternate_generations.remove(address);
    Task::none()
}

fn close_component_preview_parking_dirty(
    app: &mut Signex,
    address: &EditorAddress,
) -> Task<Message> {
    match app.component_preview_tab(address) {
        Some(idx) => app.close_tab_parking_dirty(idx),
        None => app.close_component_preview(address),
    }
}

fn component_preview_tab(app: &Signex, address: &EditorAddress) -> Option<usize> {
    let synthetic = address.synthetic_tab_path();
    app.document_state
        .tabs
        .iter()
        .position(|t| t.path == synthetic)
}

fn sync_component_tab_titles(app: &mut Signex) {
    for tab in &mut app.document_state.tabs {
        let crate::app::TabKind::ComponentEditor(preview) = &tab.kind else {
            continue;
        };
        let address = EditorAddress::new(
            preview.library_path.clone(),
            preview.table.clone(),
            preview.row_id,
        );
        let Some(draft) = app.document_state.row_drafts.get(&address) else {
            continue;
        };
        let part_number = draft.row.internal_pn.as_str();
        if tab.title != part_number {
            tab.title = part_number.to_string();
        }
    }
}
