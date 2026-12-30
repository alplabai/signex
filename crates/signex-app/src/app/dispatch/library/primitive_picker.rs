//! Primitive-picker handlers — routing the symbol / footprint picker
//! modal and applying a pick to either a browser row or the active
//! Component Preview.
//!
//! Extracted verbatim from the library dispatcher (`dispatch/library`);
//! pure code motion, zero behaviour change.

use super::*;
use crate::library::refresh::RefreshFollowUp;
use crate::library::resolve::{ResolvedKind, report_read_failure};
use crate::library::writes::{RowEdit, RowPatch, RowStart, WriteFailure, WriteKind, row_edit_task};

impl Signex {
    /// Open the Symbol/Footprint primitive picker modal. `target`
    /// determines what happens when the user picks something.
    pub(super) fn handle_open_primitive_picker(
        &mut self,
        kind: PrimitiveKind,
        target: PrimitivePickerTarget,
    ) -> Task<Message> {
        handle_open_primitive_picker(self, kind, target)
    }

    /// Apply a primitive picker sub-message. Most variants close the
    /// modal once the pick lands.
    pub(super) fn handle_primitive_picker_msg(&mut self, msg: PrimitivePickerMsg) -> Task<Message> {
        handle_primitive_picker_msg(self, msg)
    }

    /// A primitive ref has been picked — apply it to the picker's
    /// configured target and close the modal.
    fn apply_primitive_pick(&mut self, primitive_ref: PrimitiveRef) -> Task<Message> {
        apply_primitive_pick(self, primitive_ref)
    }

    /// Import from another footprint (mockup row 189): hand the picked
    /// footprint's parameters to the sketch table at `editor`. Copies
    /// nothing yet; the table's list asks which to take.
    fn offer_parameters_of(
        &mut self,
        editor: std::path::PathBuf,
        primitive_ref: PrimitiveRef,
    ) -> Task<Message> {
        offer_parameters_of(self, editor, primitive_ref)
    }

    /// F15 — Library Browser row binding. Same shape as
    /// `apply_primitive_pick_to_preview` but reads/writes the row
    /// through the cache directly because there's no Component
    /// Preview tab open (the user picked from the inline preview /
    /// Properties area). Updates the row, re-hashes, persists via
    /// `adapter.update_row`, refreshes the cache.
    ///
    /// A symbol bound with `symbol_version` is pinned at it (#2572): the
    /// picked symbol's current version, read by `read_symbol_version_then`.
    /// `None` leaves the row's pin as it is.
    pub(super) fn apply_primitive_pick_to_browser_row(
        &mut self,
        address: EditorAddress,
        kind: PrimitiveKind,
        primitive_ref: PrimitiveRef,
        symbol_version: Option<String>,
    ) -> Task<Message> {
        apply_primitive_pick_to_browser_row(self, address, kind, primitive_ref, symbol_version)
    }

    /// The row at `address` as the library cache holds it.
    fn cached_browser_row(&self, address: &EditorAddress) -> Option<signex_library::ComponentRow> {
        cached_browser_row(self, address)
    }

    /// The in-use symbol Delete's Re-bind (#2572): `new`, pinned at
    /// `version`, takes the place of `old` in the row at `address`, as
    /// default and as alternate (`ComponentRow::replace_symbol`), written
    /// like a browser row's bind. A row that no longer binds `old` is not
    /// written.
    fn replace_symbol_in_browser_row(
        &mut self,
        address: EditorAddress,
        old: PrimitiveRef,
        new: PrimitiveRef,
        version: String,
    ) -> Task<Message> {
        replace_symbol_in_browser_row(self, address, old, new, version)
    }

    /// Read the current version of the picked `symbol` on a worker, then
    /// bind it to the rows of `target` pinned at it (`symbol_version_read`).
    fn read_symbol_version_then(
        &mut self,
        target: PrimitivePickerTarget,
        symbol: PrimitiveRef,
    ) -> Task<Message> {
        read_symbol_version_then(self, target, symbol)
    }

    /// The picked symbol's version was read: bind it, pinned at that
    /// version. An unreadable version binds nothing.
    fn symbol_version_read(
        &mut self,
        target: PrimitivePickerTarget,
        symbol: PrimitiveRef,
        version: Result<String, String>,
    ) -> Task<Message> {
        symbol_version_read(self, target, symbol, version)
    }

    /// The browser row's primitive bind finished.
    pub(super) fn browser_row_bound(
        &mut self,
        address: EditorAddress,
        outcome: Result<Option<u64>, WriteFailure>,
    ) -> Task<Message> {
        browser_row_bound(self, address, outcome)
    }

    /// Component Preview tab — apply a freshly-picked primitive ref to
    /// the row, resolve through the open libraries, save via update_row.
    pub(super) fn apply_primitive_pick_to_preview(
        &mut self,
        address: EditorAddress,
        kind: PrimitiveKind,
        primitive_ref: PrimitiveRef,
    ) -> Task<Message> {
        apply_primitive_pick_to_preview(self, address, kind, primitive_ref)
    }

    /// The Component Preview's primitive bind finished.
    pub(super) fn preview_row_bound(
        &mut self,
        address: EditorAddress,
        outcome: Result<Option<u64>, WriteFailure>,
    ) -> Task<Message> {
        preview_row_bound(self, address, outcome)
    }

    /// Filesystem-picked primitive. A file of a MOUNTED library binds from
    /// that library (`library_holding`, built on the one ownership rule); a symbol
    /// file of an unmounted one is classified off-thread with
    /// `enclosing_snxlib`.
    fn handle_primitive_picker_browse_result(&mut self, file: std::path::PathBuf) -> Task<Message> {
        handle_primitive_picker_browse_result(self, file)
    }
}

fn handle_open_primitive_picker(
    app: &mut Signex,
    kind: PrimitiveKind,
    target: PrimitivePickerTarget,
) -> Task<Message> {
    // Every pick except the New Component form ends in an
    // `update_row` on the target's library; a read-only mount
    // refuses up front with the plain-language card instead of
    // opening a picker whose result could only fail silently.
    if target
        .library_paths()
        .into_iter()
        .any(|library_path| app.refuse_read_only_write(library_path))
    {
        return Task::none();
    }
    app.library.primitive_picker = Some(PrimitivePickerState {
        kind,
        target,
        filter: String::new(),
        error: None,
        scroll_y: 0.0,
        loose: Vec::new(),
        copy_confirm: None,
        copying: false,
        opening_library: None,
        selection: Default::default(),
    });
    app.list_loose_symbols_task(kind)
}

fn handle_primitive_picker_msg(app: &mut Signex, msg: PrimitivePickerMsg) -> Task<Message> {
    match msg {
        PrimitivePickerMsg::SetFilter(s) => {
            if let Some(picker) = app.library.primitive_picker.as_mut() {
                picker.filter = s;
                picker.error = None;
            }
            Task::none()
        }
        PrimitivePickerMsg::Scrolled(offset_y) => {
            if let Some(picker) = app.library.primitive_picker.as_mut() {
                picker.scroll_y = offset_y;
            }
            Task::none()
        }
        PrimitivePickerMsg::Cancel => {
            app.library.primitive_picker = None;
            Task::none()
        }
        PrimitivePickerMsg::Pick(primitive_ref) => app.apply_primitive_pick(primitive_ref),
        PrimitivePickerMsg::Browse => {
            let kind = app
                .library
                .primitive_picker
                .as_ref()
                .map(|p| p.kind)
                .unwrap_or(PrimitiveKind::Symbol);
            use signex_i18n::ids;
            let (label, ext) = match kind {
                PrimitiveKind::Symbol => (ids::FILE_DIALOG_PICK_SYMBOL, "snxsym"),
                PrimitiveKind::Footprint => (ids::FILE_DIALOG_PICK_FOOTPRINT, "snxfpt"),
                PrimitiveKind::Sim => (ids::FILE_DIALOG_PICK_SIM_MODEL, "snxsim"),
                _ => (ids::FILE_DIALOG_PICK_PRIMITIVE, ""),
            };
            let dialog = app
                .ui_state
                .io
                .picker
                .dialog()
                .title_in(&app.ui_state.i18n, label);
            Task::perform(
                async move {
                    // The filter is named by its extension, not a label.
                    dialog.add_filter(ext, &[ext]).pick_file().await
                },
                |path| {
                    Message::Library(LibraryMessage::PrimitivePicker(
                        PrimitivePickerMsg::BrowseResult(path),
                    ))
                },
            )
        }
        PrimitivePickerMsg::BrowseResult(None) => Task::none(),
        PrimitivePickerMsg::BrowseResult(Some(path)) => {
            app.handle_primitive_picker_browse_result(path)
        }
        PrimitivePickerMsg::LooseListed { read, from_browse } => {
            app.handle_loose_listed(&read, from_browse)
        }
        PrimitivePickerMsg::RowHighlighted(choice) => app.handle_picker_row_highlighted(choice),
        PrimitivePickerMsg::PreviewLoaded { generation, result } => {
            app.handle_picker_preview_loaded(generation, result)
        }
        PrimitivePickerMsg::PickLoose(symbol) => app.handle_loose_chosen(symbol),
        PrimitivePickerMsg::CopyConfirmed => app.handle_copy_confirmed(),
        PrimitivePickerMsg::OpenLibraryConfirmed => app.handle_open_library_confirmed(),
        PrimitivePickerMsg::CopyDeclined => app.handle_copy_declined(),
        PrimitivePickerMsg::CopyFinished {
            pick,
            result,
            commits,
        } => {
            app.library.note_commits(commits);
            app.handle_copy_finished(pick, result)
        }
        PrimitivePickerMsg::SymbolVersionRead {
            target,
            symbol,
            version,
        } => app.symbol_version_read(target, symbol, version),
    }
}

fn apply_primitive_pick(app: &mut Signex, primitive_ref: PrimitiveRef) -> Task<Message> {
    let Some(picker) = app.library.primitive_picker.take() else {
        return Task::none();
    };
    if picker
        .target
        .library_paths()
        .into_iter()
        .any(|library_path| app.refuse_read_only_write(library_path))
    {
        return Task::none();
    }
    match picker.target {
        PrimitivePickerTarget::PreviewRow(address) => {
            return app.apply_primitive_pick_to_preview(address, picker.kind, primitive_ref);
        }
        PrimitivePickerTarget::EditRowModal(address) => {
            if let Some(state) = app.library.library_browsers.get_mut(&address.library_path)
                && let Some(modal) = state.edit_modal.as_mut()
                && modal.address == address
            {
                match picker.kind {
                    PrimitiveKind::Symbol => {
                        modal.draft.bind_default_symbol(primitive_ref);
                    }
                    PrimitiveKind::Footprint => {
                        modal.draft.bind_footprint(primitive_ref);
                    }
                    PrimitiveKind::Sim => {
                        modal.draft.sim_ref = Some(primitive_ref);
                    }
                    _ => {}
                }
                modal.error = None;
            }
        }
        // A symbol is pinned at its current version, read first (#2572).
        target @ (PrimitivePickerTarget::BrowserRow(_)
        | PrimitivePickerTarget::BrowserRows { .. })
            if picker.kind == PrimitiveKind::Symbol =>
        {
            return app.read_symbol_version_then(target, primitive_ref);
        }
        PrimitivePickerTarget::BrowserRow(address) => {
            return app.apply_primitive_pick_to_browser_row(
                address,
                picker.kind,
                primitive_ref,
                None,
            );
        }
        // Only a symbol pick re-binds rows.
        PrimitivePickerTarget::BrowserRows { .. } => {}
        PrimitivePickerTarget::PreviewAlternate(address) => {
            return app.add_alternate_symbol_from_pick(address, primitive_ref);
        }
        PrimitivePickerTarget::DesignPart { sheet, part } => {
            return Task::done(Message::from(crate::app::UpdatePcbMsg::FootprintChosen {
                sheet,
                part,
                footprint: primitive_ref,
            }));
        }
        PrimitivePickerTarget::BoardFootprint {
            board, footprints, ..
        } => {
            return Task::done(Message::Pcb(crate::app::PcbMsg::FootprintSwap(
                crate::app::FootprintSwapMsg::Picked {
                    board,
                    footprints,
                    footprint: primitive_ref,
                },
            )));
        }
        PrimitivePickerTarget::SketchParameters { editor } => {
            return app.offer_parameters_of(editor, primitive_ref);
        }
    }
    Task::none()
}

fn offer_parameters_of(
    app: &mut Signex,
    editor: std::path::PathBuf,
    primitive_ref: PrimitiveRef,
) -> Task<Message> {
    use crate::library::editor::footprint::parameters_table::SketchParametersMsg;
    let libraries = app.library.shared_resolver(&asker_of(app));
    let Some(footprint) = report_read_failure(
        libraries.resolve_footprint(&primitive_ref),
        ResolvedKind::Footprint,
        &primitive_ref,
        "sketch parameters import",
    ) else {
        crate::diagnostics::log_warning(
            "No parameters were imported: the footprint could not be read.",
        );
        app.sync_diagnostics_panel_ctx();
        return Task::none();
    };
    let parameters: Vec<(String, String)> = footprint
        .sketch
        .as_ref()
        .map(|sketch| {
            sketch
                .parameters
                .iter()
                .map(|(name, expr)| (name.clone(), expr.clone()))
                .collect()
        })
        .unwrap_or_default();
    Task::done(Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path: editor,
        msg: crate::library::messages::PrimitiveEdit::Footprint(
            crate::library::messages::FootprintEditorMsg::SketchParameters(
                SketchParametersMsg::ImportSourcePicked {
                    source: footprint.name,
                    parameters,
                },
            ),
        ),
    }))
}

fn apply_primitive_pick_to_browser_row(
    app: &mut Signex,
    address: EditorAddress,
    kind: PrimitiveKind,
    primitive_ref: PrimitiveRef,
    symbol_version: Option<String>,
) -> Task<Message> {
    if app.say_bind_table_renaming(&address).is_some() {
        return Task::none();
    }
    // 1. Read the row from the library cache.
    let Some(mut row) = app.cached_browser_row(&address) else {
        return Task::none();
    };
    // 2. Apply.
    match kind {
        PrimitiveKind::Symbol => {
            row.bind_default_symbol(primitive_ref);
            if let Some(version) = &symbol_version {
                row.symbol_version = version.clone();
            }
        }
        PrimitiveKind::Footprint => {
            row.bind_footprint(primitive_ref);
        }
        PrimitiveKind::Sim => row.sim_ref = Some(primitive_ref),
        _ => return Task::none(),
    }
    // 3. Re-hash.
    match signex_library::hash_row_content(&row) {
        Ok(h) => row.content_hash = h,
        Err(e) => {
            tracing::warn!(
                target: "signex::library",
                error = %e,
                "browser-row primitive pick: hash failed"
            );
            return Task::none();
        }
    }
    // 4. Persist via the adapter, on a worker.
    let Ok(permit) = app.permit_library_write(&address.library_path) else {
        return Task::none();
    };
    let commit_msg = bind_message(kind);
    let table = address.table.clone();
    let library_path = address.library_path.clone();
    let row_id = address.row_id;
    let bound = row.clone();
    let patch: RowPatch = Box::new(move |stored| match kind {
        PrimitiveKind::Symbol => {
            stored.bind_default_symbol(primitive_ref);
            if let Some(version) = symbol_version {
                stored.symbol_version = version;
            }
        }
        PrimitiveKind::Footprint => {
            if let Some(footprint) = bound.footprint_ref {
                stored.bind_footprint(footprint);
            }
        }
        _ => stored.sim_ref = bound.sim_ref,
    });
    let kind_done = WriteKind::BrowserRowBound { address, kind };
    let edit = RowEdit {
        table,
        row_id,
        start: RowStart::Full(Box::new(row)),
        patch: Some(patch),
        assets: Vec::new(),
        sim: None,
        message: commit_msg,
    };
    row_edit_task(&mut app.library, &library_path, permit, kind_done, edit)
}

fn cached_browser_row(
    app: &Signex,
    address: &EditorAddress,
) -> Option<signex_library::ComponentRow> {
    let row = app
        .library
        .library_at(&address.library_path)
        .and_then(|lib| lib.tables.get(&address.table))
        .and_then(|rows| {
            rows.iter()
                .find(|r| RowId::from_uuid(r.row_id) == address.row_id)
        })
        .cloned();
    if row.is_none() {
        tracing::warn!(
            target: "signex::library",
            library = %address.library_path.display(),
            table = %address.table,
            row_id = %address.row_id,
            "primitive pick: row not found in cache"
        );
    }
    row
}

fn replace_symbol_in_browser_row(
    app: &mut Signex,
    address: EditorAddress,
    old: PrimitiveRef,
    new: PrimitiveRef,
    version: String,
) -> Task<Message> {
    if app.say_bind_table_renaming(&address).is_some() {
        return Task::none();
    }
    let Some(mut row) = app.cached_browser_row(&address) else {
        return Task::none();
    };
    if !row.replace_symbol(&old, new, &version) {
        return Task::none();
    }
    match signex_library::hash_row_content(&row) {
        Ok(h) => row.content_hash = h,
        Err(e) => {
            crate::diagnostics::log_warning(format!(
                "Row {} was not re-bound: its content could not be hashed ({e}).",
                address.row_id
            ));
            return Task::none();
        }
    }
    let library_path = address.library_path.clone();
    let Ok(permit) = app.permit_library_write(&library_path) else {
        return Task::none();
    };
    let patch: RowPatch = Box::new(move |stored| {
        stored.replace_symbol(&old, new, &version);
    });
    let edit = RowEdit {
        table: address.table.clone(),
        row_id: address.row_id,
        start: RowStart::Full(Box::new(row)),
        patch: Some(patch),
        assets: Vec::new(),
        sim: None,
        message: bind_message(PrimitiveKind::Symbol),
    };
    let done = WriteKind::BrowserRowBound {
        address,
        kind: PrimitiveKind::Symbol,
    };
    row_edit_task(&mut app.library, &library_path, permit, done, edit)
}

fn read_symbol_version_then(
    app: &mut Signex,
    target: PrimitivePickerTarget,
    symbol: PrimitiveRef,
) -> Task<Message> {
    let library = (app.library.mounts).access(symbol.library_id, &asker_of(app));
    let Some(library) = library else {
        crate::diagnostics::log_warning(
            "The symbol was not bound: the library that holds it is not open.",
        );
        app.sync_diagnostics_panel_ctx();
        return Task::none();
    };
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                library
                    .get_symbol(symbol.uuid)
                    .map(|s| s.version)
                    .map_err(|e| e.to_string())
            })
            .await
            .unwrap_or_else(|e| Err(format!("the read task failed: {e}")))
        },
        move |version| {
            Message::Library(LibraryMessage::PrimitivePicker(
                PrimitivePickerMsg::SymbolVersionRead {
                    target: target.clone(),
                    symbol,
                    version,
                },
            ))
        },
    )
}

fn symbol_version_read(
    app: &mut Signex,
    target: PrimitivePickerTarget,
    symbol: PrimitiveRef,
    version: Result<String, String>,
) -> Task<Message> {
    let version = match version {
        Ok(version) => version,
        Err(why) => {
            crate::diagnostics::log_warning(format!(
                "The symbol was not bound: its current version could not be read ({why})."
            ));
            app.sync_diagnostics_panel_ctx();
            return Task::none();
        }
    };
    // The library may have become read-only while the version was read.
    if target
        .library_paths()
        .into_iter()
        .any(|library_path| app.refuse_read_only_write(library_path))
    {
        return Task::none();
    }
    match target {
        PrimitivePickerTarget::BrowserRow(address) => app.apply_primitive_pick_to_browser_row(
            address,
            PrimitiveKind::Symbol,
            symbol,
            Some(version),
        ),
        PrimitivePickerTarget::BrowserRows { rows, replacing } => {
            let binds: Vec<_> = rows
                .into_iter()
                .map(|address| {
                    app.replace_symbol_in_browser_row(address, replacing, symbol, version.clone())
                })
                .collect();
            Task::batch(binds)
        }
        // A symbol's version is read only for a Library Browser row
        // pick; any other target reaching here is a bug, said in the
        // log rather than dropped silently.
        other @ (PrimitivePickerTarget::PreviewRow(_)
        | PrimitivePickerTarget::EditRowModal(_)
        | PrimitivePickerTarget::PreviewAlternate(_)
        | PrimitivePickerTarget::DesignPart { .. }
        | PrimitivePickerTarget::BoardFootprint { .. }
        | PrimitivePickerTarget::SketchParameters { .. }) => {
            tracing::warn!(
                target: "signex::library",
                "symbol version read for a picker target that does not bind by version: {other:?}"
            );
            Task::none()
        }
    }
}

fn browser_row_bound(
    app: &mut Signex,
    address: EditorAddress,
    outcome: Result<Option<u64>, WriteFailure>,
) -> Task<Message> {
    if let Err(failure) = &outcome {
        crate::diagnostics::log_warning(format!(
            "Primitive binding for row {} was not saved: {}",
            address.row_id, failure.reason
        ));
        // A refused write leaves the cache on the stale base, so every
        // retry would be refused again: re-read the rows.
        let refresh = app.refresh_library_task(&address.library_path, RefreshFollowUp::Nothing);
        app.sync_diagnostics_panel_ctx();
        return refresh;
    }
    // 5. Refresh cache.
    app.refresh_library_task(
        &address.library_path,
        RefreshFollowUp::CleanEditors(vec![address.row_id]),
    )
}

fn apply_primitive_pick_to_preview(
    app: &mut Signex,
    address: EditorAddress,
    kind: PrimitiveKind,
    primitive_ref: PrimitiveRef,
) -> Task<Message> {
    // The bind names its table, and its result settles the draft by its
    // address: a table rename meanwhile strands both (#3260). Nothing is
    // changed, so the draft stays as it was and can still be saved.
    if app.say_bind_table_renaming(&address).is_some() {
        return Task::none();
    }
    let Ok(permit) = app.permit_library_write(&address.library_path) else {
        return Task::none();
    };
    let libraries = app.library.shared_resolver(&asker_of(app));
    let Some(state) = row_editor_mut(
        &mut app.document_state.row_drafts,
        &mut app.library.editors,
        &address,
    ) else {
        return Task::none();
    };
    if state.draft.binding_primitive {
        crate::diagnostics::log_warning(
            "The primitive was not bound: another bind of this row is still being saved. Bind it again once that has finished.",
        );
        app.sync_diagnostics_panel_ctx();
        return Task::none();
    }
    if state.draft.saving_row.is_some() {
        // The bind would move the row's revision under the running
        // save and fail it as stale: ask for it again afterwards.
        crate::diagnostics::log_warning(
            "The primitive was not bound: this row is being saved. Bind it again once the save has finished.",
        );
        app.sync_diagnostics_panel_ctx();
        return Task::none();
    }
    match kind {
        PrimitiveKind::Symbol => {
            state.draft.row.bind_default_symbol(primitive_ref);
            state.gui.set_symbol(report_read_failure(
                libraries.resolve_symbol(&primitive_ref),
                ResolvedKind::Symbol,
                &primitive_ref,
                "primitive pick",
            ));
        }
        PrimitiveKind::Footprint => {
            state.draft.row.bind_footprint(primitive_ref);
            state.gui.set_footprint(report_read_failure(
                libraries.resolve_footprint(&primitive_ref),
                ResolvedKind::Footprint,
                &primitive_ref,
                "primitive pick",
            ));
        }
        PrimitiveKind::Sim => {
            state.draft.row.sim_ref = Some(primitive_ref);
            state.draft.sim = report_read_failure(
                libraries.resolve_sim(&primitive_ref),
                ResolvedKind::Sim,
                &primitive_ref,
                "primitive pick",
            );
            // The picked model is the stored one: nothing owed, and the
            // deck shows its text, not the one it replaced (#3259).
            state.draft.has_unsaved_sim = false;
            state.draft.sim_base.clone_from(&state.draft.sim);
            state.gui.sim_body = state
                .draft
                .sim
                .as_ref()
                .map(|sim| iced::widget::text_editor::Content::with_text(&sim.body));
        }
        _ => return Task::none(),
    }
    // Only the bound field is persisted: the working copy may pin a
    // datasheet PDF that is staged and not on disk yet (#1332), and the
    // preview's other unsaved edits are saved by its own Save. The
    // stored row keeps the editor's base revision, so a row that moved
    // on is still refused as stale.
    let base_revision = state.draft.row.server_revision;
    state.draft.binding_primitive = true;
    // The row changed under any reload still being read.
    state.draft.note_edit();
    // No snapshot holds the resolved primitive: undo cannot cross a bind.
    state.draft.restart_history();
    let table = address.table.clone();
    let row_id = address.row_id;
    let msg = bind_message(kind);
    let library_path = address.library_path.clone();
    let done = WriteKind::PreviewRowBound { address, kind };
    let patch: RowPatch = Box::new(move |stored| match kind {
        PrimitiveKind::Symbol => stored.bind_default_symbol(primitive_ref),
        PrimitiveKind::Footprint => {
            stored.bind_footprint(primitive_ref);
        }
        _ => stored.sim_ref = Some(primitive_ref),
    });
    let edit = RowEdit {
        table,
        row_id,
        start: RowStart::FromStored { base_revision },
        patch: Some(patch),
        assets: Vec::new(),
        sim: None,
        message: msg,
    };
    row_edit_task(&mut app.library, &library_path, permit, done, edit)
}

fn preview_row_bound(
    app: &mut Signex,
    address: EditorAddress,
    outcome: Result<Option<u64>, WriteFailure>,
) -> Task<Message> {
    if let Some(state) = app.row_editor_mut(&address) {
        state.draft.binding_primitive = false;
    }
    match outcome {
        // Keep the editor's base revision current, or its next save
        // would be refused as stale.
        Ok(revision) => {
            if let Some(state) = app.row_editor_mut(&address) {
                state.draft.row.server_revision = revision;
            }
        }
        Err(failure) => {
            if let Some(state) = app.row_editor_mut(&address) {
                // The bound row never reached disk: no clean mark holds.
                state.draft.history.forget();
                state.draft.dirty = true;
                // Offer "Reload saved version" when the row moved on.
                if failure.row_changed {
                    state.draft.stale_base = true;
                }
            }
            crate::diagnostics::log_warning(format!(
                "Primitive binding for row {} was not saved: {}",
                address.row_id, failure.reason
            ));
            app.sync_diagnostics_panel_ctx();
            return Task::none();
        }
    }
    app.refresh_library_task(&address.library_path, RefreshFollowUp::Nothing)
}

fn handle_primitive_picker_browse_result(
    app: &mut Signex,
    file: std::path::PathBuf,
) -> Task<Message> {
    let Some(kind) = app.library.primitive_picker.as_ref().map(|p| p.kind) else {
        return Task::none();
    };
    if kind == PrimitiveKind::Symbol {
        // The read answers mounted (bind) or unmounted (copy / open the
        // library, #1841) off-thread; see `handle_loose_listed`.
        return app.read_browsed_loose_symbol(file);
    }
    let Some(library_id) = app
        .library
        .library_holding_with(&file, kind, app.identity_fold_for(&file))
        .map(|lib| lib.library_id)
    else {
        let folder = match kind {
            PrimitiveKind::Footprint => "footprints",
            _ => "sims",
        };
        let message = format!(
            "{}: not in the `{folder}/` folder of an open library.",
            file.display()
        );
        crate::diagnostics::log_warning(&message);
        if let Some(picker) = app.library.primitive_picker.as_mut() {
            picker.error = Some(message);
        }
        return Task::none();
    };
    let uuid = match app.library.primitive_uuid_in_file(library_id, &file) {
        Ok(uuid) => uuid,
        Err(why) => {
            if let Some(picker) = app.library.primitive_picker.as_mut() {
                picker.error = Some(why);
            }
            return Task::none();
        }
    };
    Task::done(Message::Library(LibraryMessage::PrimitivePicker(
        PrimitivePickerMsg::Pick(PrimitiveRef::new(library_id, uuid)),
    )))
}

/// The commit message of binding a primitive of `kind` to a row.
fn bind_message(kind: PrimitiveKind) -> &'static str {
    match kind {
        PrimitiveKind::Symbol => "bind symbol",
        PrimitiveKind::Footprint => "bind footprint",
        PrimitiveKind::Sim => "bind sim",
        _ => "bind primitive",
    }
}
