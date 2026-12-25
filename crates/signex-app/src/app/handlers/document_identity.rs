//! The one re-key gate (#661): when a document's path changes, every record
//! keyed by the old path moves to the new one here, so no record is orphaned.
//! Rename goes through [`Signex::rekey_document`]; Save As has its own flow
//! steps. Net colours and net-class pick markers live on the sheet's engine,
//! so they need no re-key.

use crate::app::Signex;

impl Signex {
    /// Move every path-keyed record of an open document from `old_path`
    /// to `new_path` after its file was renamed on disk: tab, engine map
    /// and the engine's own save target, active path, dirty marker, the
    /// symbol/footprint editor maps and any undocked window. Missing one
    /// leaves a key no engine backs, so closing the tab drops unsaved
    /// edits and Save All fails on the stale path.
    pub(crate) fn rekey_document(
        &mut self,
        old_path: &std::path::Path,
        new_path: &std::path::Path,
    ) {
        rekey_document(self, old_path, new_path)
    }

    /// [`Self::rekey_document`] once the real file `new_path` names is
    /// recorded already.
    pub(crate) fn rekey_to_recorded(
        &mut self,
        old_path: &std::path::Path,
        new_path: &std::path::Path,
    ) {
        rekey_document_to(self, old_path, new_path, None)
    }

    /// Extension marks on the document at `old_path` follow it to
    /// `new_path` (a rename or a Save As, #3068).
    pub(crate) fn rekey_canvas_marks(
        &mut self,
        old_path: &std::path::Path,
        new_path: &std::path::Path,
    ) {
        rekey_canvas_marks(self, old_path, new_path)
    }

    /// The last tab of the document at `path` closed: extension marks on it
    /// go, so a later open of the file starts unmarked (#3068), and so does
    /// the record of the extension that opened it from content (#4043).
    pub(crate) fn drop_canvas_marks(&mut self, path: &std::path::Path) {
        drop_canvas_marks(self, path)
    }

    /// Hand an extension message to the host, which keys a document a mark
    /// change names as every other path-keyed record of it is keyed. The
    /// New Project step hooks are asked again after it (#3889): the
    /// message may have changed what an extension holds.
    pub(crate) fn route_extension_message(
        &mut self,
        message: crate::extension::ExtensionMsg,
    ) -> iced::Task<crate::app::Message> {
        route_extension_message(self, message)
    }
}

fn rekey_document(app: &mut Signex, old_path: &std::path::Path, new_path: &std::path::Path) {
    rekey_document_to(
        app,
        old_path,
        new_path,
        std::fs::canonicalize(new_path).ok(),
    );
}

/// `new_real` is the real file `new_path` names, unless it is recorded.
fn rekey_document_to(
    app: &mut Signex,
    old_path: &std::path::Path,
    new_path: &std::path::Path,
    new_real: Option<std::path::PathBuf>,
) {
    // A board already held at `new_path`: moving this one there would
    // part it from its tab or lose one of the two, so nothing moves and
    // the board stays whole at its old path (#2971).
    if app.document_state.pcb_path_clash(old_path, new_path) {
        crate::diagnostics::log_warning(format!(
            "{} was not moved to {}: a board is already open there",
            old_path.display(),
            new_path.display()
        ));
        return;
    }
    let new_title = new_path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_string);
    for tab in app.document_state.tabs.iter_mut() {
        if tab.path != old_path {
            continue;
        }
        tab.path = new_path.to_path_buf();
        if tab.kind.is_project_page() {
            // A page tab is titled by its project's name, not the file
            // name; the project rename retitles it.
        } else if let Some(title) = &new_title {
            tab.title = title.clone();
        }
        match &mut tab.kind {
            crate::app::TabKind::SymbolEditor(p) | crate::app::TabKind::FootprintEditor(p) => {
                *p = new_path.to_path_buf();
            }
            _ => {}
        }
    }
    // A loose board's Layer Stack tab is titled by the board's file name.
    app.refresh_page_tab_titles();
    app.rekey_output_job(old_path, new_path);
    // Pending drafts belong to the sheet, not to the name it had.
    app.document_view.drafts.rekey(old_path, new_path);
    app.rekey_zone_drafts(old_path, new_path);
    app.rekey_note_drafts(old_path, new_path);
    // The channel the sheet shows goes with it (#2737).
    app.document_state.rekey_channel_view(old_path, new_path);
    app.rekey_timing_drafts(old_path, new_path);
    // So do a power rail rename waiting on its reads and a drawing value
    // still being typed: left at the old path, the rename would be refused
    // and the typed value would not be committed on the sheet (#3320).
    app.document_state.rekey_rail_renames(old_path, new_path);
    if let Some(live) = app.document_view.live_drawing_edit.as_mut()
        && live.path == old_path
    {
        live.path = new_path.to_path_buf();
    }
    // Before the engine moves: dropping it at the old path drops its preview.
    app.document_state.rekey_preview(old_path, new_path);
    if let Some(mut engine) = app.document_state.remove_engine(old_path) {
        // `Engine::save` writes to its own path; leaving the old one
        // would write the renamed sheet back under its old filename.
        engine.set_path(Some(new_path.to_path_buf()));
        app.document_state
            .insert_engine(new_path.to_path_buf(), engine);
    }
    if let Some(mut editor) = app.document_state.symbol_editors.remove(old_path) {
        editor.path = new_path.to_path_buf();
        app.document_state
            .symbol_editors
            .insert(new_path.to_path_buf(), editor);
    }
    if let Some(mut editor) = app.document_state.footprint_editors.remove(old_path) {
        editor.path = new_path.to_path_buf();
        app.document_state
            .footprint_editors
            .insert(new_path.to_path_buf(), editor);
    }
    app.document_state.rekey_undo_sheets(old_path, new_path);
    if app.document_state.active_path.as_deref() == Some(old_path) {
        app.document_state.active_path = Some(new_path.to_path_buf());
    }
    app.document_state.rekey_document_dirty(old_path, new_path);
    // A queued save names the file by its old path; a recorded failure
    // follows the document so its Save Failed card is not lost.
    let failure = app
        .document_state
        .document_saves
        .failure(old_path)
        .map(str::to_owned);
    let saves = &mut app.document_state.document_saves;
    saves.rekey_waiting_saves(old_path, new_path);
    saves.forget_where(|p| p == old_path);
    if let Some(reason) = failure {
        app.document_state
            .document_saves
            .record_failure(new_path.to_path_buf(), reason);
    }
    app.document_state
        .document_saves
        .rekey_disk_records(old_path, new_path, new_real);
    // A PCB's save revision is keyed by path (#1040); without the move
    // every later save would compare against a missing key.
    if let Some(revision) = app.document_state.pcb_revisions.remove(old_path) {
        app.document_state
            .pcb_revisions
            .insert(new_path.to_path_buf(), revision);
    }
    app.document_state.rekey_open_pcb_board(old_path, new_path);
    app.document_state
        .rekey_parked_pcb_board(old_path, new_path);
    app.rekey_board_sketch(old_path, new_path);
    app.rekey_footprint_dxf(old_path, new_path);
    app.rekey_board_3d(old_path, new_path);
    app.rekey_only_unrouted(old_path, new_path);
    app.document_state.autosave.rekey(old_path, new_path);
    app.rekey_page_setup(old_path, new_path);
    // Renaming does not rewrite the parents' sheet symbols, so the
    // placement no longer reaches this file.
    app.document_view.tab_placements.forget(old_path);
    app.rekey_undocked_windows(old_path, new_path);
    app.rekey_message_links(old_path, new_path);
    app.rekey_canvas_marks(old_path, new_path);
    // A DRC check an answer waits for follows its board (#4114).
    app.rekey_copper_checks(old_path, new_path);
}

fn rekey_canvas_marks(app: &mut Signex, old_path: &std::path::Path, new_path: &std::path::Path) {
    let docs = &app.document_state;
    app.extensions
        .move_canvas_marks(old_path, new_path, &|path| docs.document_path_key(path));
    app.extensions
        .move_canvas_overlays(old_path, new_path, &|path| docs.document_path_key(path));
    app.extensions
        .move_canvas_legends(old_path, new_path, &|path| docs.document_path_key(path));
    // The person moved the document: no extension owns what opens at
    // either path now (#4043).
    app.extensions.written.forget(old_path);
}

fn drop_canvas_marks(app: &mut Signex, path: &std::path::Path) {
    let docs = &app.document_state;
    app.extensions
        .drop_canvas_marks(path, &|path| docs.document_path_key(path));
    app.extensions
        .drop_canvas_overlays(path, &|path| docs.document_path_key(path));
    app.extensions
        .drop_canvas_legends(path, &|path| docs.document_path_key(path));
    app.extensions.written.forget(path);
}

fn route_extension_message(
    app: &mut Signex,
    message: crate::extension::ExtensionMsg,
) -> iced::Task<crate::app::Message> {
    // A write an extension asks for is the host's to run (#4043, #4045).
    if let Some(task) = app.run_extension_write(&message) {
        return task;
    }
    // So is a reveal (#3896).
    if let Some(task) = app.run_extension_reveal(&message) {
        return task;
    }
    // So is opening its Project Options section (#3902).
    if let Some(task) = app.run_project_options_request(&message) {
        return task;
    }
    let docs = &app.document_state;
    let task = app
        .extensions
        .route(message, &|path| docs.document_path_key(path));
    app.refresh_new_project_steps();
    task
}
