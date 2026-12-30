//! Primitive-editor handlers — opening `.snxsym` / `.snxfpt` document
//! tabs, routing symbol / footprint edit events, saving primitive
//! tabs, and the associated canvas-cache / external-change plumbing.
//!
//! Extracted verbatim from the library dispatcher (`dispatch/library`);
//! pure code motion, zero behaviour change.

use signex_commands::admission::Subject;

use super::*;
use crate::library::access::LibraryAsker;
use crate::library::refresh::RefreshFollowUp;

#[cfg(test)]
mod cache_refresh_tests;
mod cascade;
pub(super) use cascade::{OtherLibrary, cascade_saved_model, other_library};
pub(crate) use primitive_save::SaveCause;
mod container_save;
#[cfg(test)]
mod footprint_preset_tests;
#[cfg(test)]
mod nested_owner_tests;
mod primitive_conflict;
#[cfg(test)]
mod primitive_conflict_tests;
mod primitive_refresh;
mod primitive_save;
#[cfg(test)]
mod primitive_save_fold_tests;
#[cfg(test)]
mod primitive_save_models_tests;
#[cfg(test)]
mod primitive_save_refresh_tests;
#[cfg(test)]
mod primitive_save_tests;
mod primitive_write;
mod project_local;
#[cfg(test)]
mod project_local_symbol_tests;
#[cfg(test)]
mod project_local_tests;
#[cfg(test)]
mod symbol_repair_save_tests;

impl Signex {
    /// Open a `.snxsym` or `.snxfpt` as a main-window document tab.
    /// The file is read on a worker (#859); its completion builds the
    /// matching editor state and pushes a `TabKind::SymbolEditor(path)` /
    /// `FootprintEditor(path)` tab into `DocumentState.tabs`.
    ///
    /// Activates an existing tab when the same path is already open
    /// instead of duplicating.
    ///
    /// The error boundary for [`Self::open_primitive`] (#532). Every
    /// failure leg used to be a `tracing::warn!` and a bare return: the
    /// user double-clicked a corrupt `.snxsym` in the project tree and
    /// **nothing happened** — no tab, no card, indistinguishable from a
    /// mis-click. The warning did reach the Messages panel, but that is
    /// a panel you have to already suspect something to open.
    ///
    /// Routes the failure the way `handle_document_file_opened` already
    /// does, plus the shared error card so it is impossible to miss.
    pub(crate) fn handle_open_primitive(&mut self, path: std::path::PathBuf) -> Task<Message> {
        handle_open_primitive(self, path)
    }

    /// Give the Renumber Pads session of the editor at `path` the pins a
    /// symbol read found, unless the tool has finished or restarted for
    /// another row since (#3286). A read that died counts as a failure.
    pub(crate) fn handle_renumber_symbol_read(
        &mut self,
        path: &std::path::Path,
        asked: &(EditorAddress, signex_library::PrimitiveRef),
        readout: crate::library::shared_resolver::OneShotCell<
            crate::library::editor::footprint::PinNames,
        >,
    ) {
        handle_renumber_symbol_read(self, path, asked, readout)
    }

    /// Open a footprint from a Component Preview row and remember the row,
    /// for the pin names of Renumber Pads (#3286). Runtime only.
    pub(crate) fn handle_open_footprint_from_row(
        &mut self,
        path: std::path::PathBuf,
        row: EditorAddress,
    ) -> Task<Message> {
        handle_open_footprint_from_row(self, path, row)
    }

    /// [`Self::handle_open_primitive`]; `from_tree` keeps the project tree's
    /// "file does not exist" wording for a missing file, and the file is read
    /// for `asked_by`.
    pub(crate) fn handle_open_primitive_from(
        &mut self,
        path: std::path::PathBuf,
        from_tree: bool,
        asked_by: &Subject,
    ) -> Task<Message> {
        handle_open_primitive_from(self, path, from_tree, asked_by)
    }

    /// Open a `.snxsym` / `.snxfpt` tab, or say why it could not be
    /// opened. Never surfaces anything itself — see the boundary above.
    fn open_primitive(
        &mut self,
        path: std::path::PathBuf,
        from_tree: bool,
        asked_by: &Subject,
    ) -> anyhow::Result<Task<Message>> {
        open_primitive(self, path, from_tree, asked_by)
    }

    /// Apply a primitive-editor inner message to the matching tab's
    /// editor state. Path-keyed lookup distinguishes Symbol vs
    /// Footprint; the dispatcher routes to the existing canvas-state
    /// helpers so the standalone tab behaviour matches the in-Component
    /// Editor experience verbatim.
    pub(crate) fn handle_primitive_editor_event(
        &mut self,
        path: std::path::PathBuf,
        msg: PrimitiveEdit,
    ) -> Task<Message> {
        handle_primitive_editor_event(self, path, msg)
    }

    /// Symbol-tab branch of [`Self::handle_primitive_editor_event`].
    /// Per-library display settings (sheet color, grid, unit) mutate the
    /// shared `OpenLibrary.display`; everything else routes to the
    /// standalone symbol editor keyed by `path`.
    fn handle_symbol_primitive_edit(
        &mut self,
        path: std::path::PathBuf,
        msg: SymbolEditorMsg,
    ) -> Task<Message> {
        handle_symbol_primitive_edit(self, path, msg)
    }

    /// Footprint-tab branch of [`Self::handle_primitive_editor_event`].
    /// Clipboard ops split-borrow `pad_clipboard` alongside the editor;
    /// everything else routes to the standalone footprint editor keyed
    /// by `path`.
    fn handle_footprint_primitive_edit(
        &mut self,
        path: std::path::PathBuf,
        msg: FootprintEditorMsg,
    ) -> Task<Message> {
        handle_footprint_primitive_edit(self, path, msg)
    }

    /// The right-click menu's Grid ▸ (#2599): the grid step list opens on
    /// the editor at `path`, where its menu stood, owned by the window the
    /// row was clicked in, as `UiMsg::GridPickerOpen` owns it. The editor
    /// then closes the menu.
    fn open_grid_picker_from_context_menu(&mut self, path: &std::path::Path) {
        open_grid_picker_from_context_menu(self, path)
    }

    /// Task 6 / #1639 — capture the editor's current selection filter as a
    /// new preset. The list is seeded from `interaction_state` (never the
    /// disk), the new chip shows on the next `refresh_panel_ctx`, and the
    /// `prefs.json` write runs on the ordered background writer.
    fn capture_footprint_filter_preset(&mut self, path: &std::path::Path) -> Task<Message> {
        capture_footprint_filter_preset(self, path)
    }

    /// Clear the canvas cache for the primitive editor tab keyed by
    /// `path`. Used by the per-library display-settings handlers so
    /// the visible canvas redraws as soon as the user flips bg /
    /// grid / etc.
    fn invalidate_primitive_canvas_cache(&mut self, path: &std::path::Path) {
        invalidate_primitive_canvas_cache(self, path)
    }

    /// The library a draft at `path` is saved through: the deepest one whose
    /// directory contains it ([`LibraryState::write_target_library`]).
    /// `None` when `path` lives outside any mounted library.
    fn library_root_containing(&self, path: &std::path::Path) -> Option<std::path::PathBuf> {
        library_root_containing(self, path)
    }

    /// Refresh the matching library's caches so the picker modal sees the
    /// just-saved primitive without waiting for the next full
    /// `refresh_components` round-trip, and re-resolve the open Component
    /// Previews that show it. The listings and file reads run on the
    /// blocking pool (#859); `update` only plans them. No-op when `path`
    /// lives outside any mounted library.
    ///
    /// A failing listing must not blank the caches (#599): the refresh
    /// keeps each previous cache on error and reports the failure to the
    /// Messages panel at `warn` (`LibraryState::apply_snapshot`).
    pub(super) fn refresh_primitive_cache_for(&mut self, path: &std::path::Path) -> Task<Message> {
        refresh_primitive_cache_for(self, path)
    }

    /// [`Self::refresh_primitive_cache_for`] on this thread, for the save
    /// that is blocking by design (`save_primitive_tab_blocking`, tests
    /// only), which has no task to return.
    #[cfg(test)]
    fn refresh_primitive_cache_blocking(&mut self, path: &std::path::Path) {
        let Some(root) = self.library_root_containing(path) else {
            return;
        };
        let fold = self.identity_fold_for(path);
        let (library, drafts, asker) = library_parts(self);
        // Listings only, as before.
        library.refresh_primitives(&root, &asker);
        library.refresh_loaded_previews(drafts, &asker, path, fold);
        // Rows bound to a symbol this save removed now read as missing.
        self.library.sweep_dangling_refs();
        self.library.drift.check_pending = true;
    }
}

fn handle_open_primitive(app: &mut Signex, path: std::path::PathBuf) -> Task<Message> {
    let asked_by = app.command_subject();
    app.handle_open_primitive_from(path, false, &asked_by)
}

fn handle_renumber_symbol_read(
    app: &mut Signex,
    path: &std::path::Path,
    asked: &(EditorAddress, signex_library::PrimitiveRef),
    readout: crate::library::shared_resolver::OneShotCell<
        crate::library::editor::footprint::PinNames,
    >,
) {
    let pins = match readout.take() {
        Some(Some(pins)) => pins,
        Some(None) => crate::library::editor::footprint::PinNames::failed(),
        None => return,
    };
    let landed = app
        .document_state
        .footprint_editors
        .get_mut(path)
        .and_then(|editor| {
            let session = editor.gui.state.renumber.as_mut()?;
            session.land_pins(asked, pins).then_some(())
        });
    if landed.is_some() {
        app.refresh_panel_ctx();
    }
}

fn handle_open_footprint_from_row(
    app: &mut Signex,
    path: std::path::PathBuf,
    row: EditorAddress,
) -> Task<Message> {
    let path = app.resolve_held_spelling_now(path);
    app.library.footprint_origins.insert(path.clone(), row);
    app.handle_open_primitive(path)
}

fn handle_open_primitive_from(
    app: &mut Signex,
    path: std::path::PathBuf,
    from_tree: bool,
    asked_by: &Subject,
) -> Task<Message> {
    match app.open_primitive(path, from_tree, asked_by) {
        Ok(task) => task,
        Err(error) => {
            crate::diagnostics::log_error("Failed to open primitive", &error);
            app.document_view.error_notice = Some(crate::app::state::ErrorNotice::open(
                crate::app::state::verbatim(format!("{error:#}")),
            ));
            Task::none()
        }
    }
}

fn open_primitive(
    app: &mut Signex,
    path: std::path::PathBuf,
    from_tree: bool,
    asked_by: &Subject,
) -> anyhow::Result<Task<Message>> {
    let path = app.resolve_held_spelling_now(path);
    // A stock primitive is read-only: edit a copy in the user's library
    // instead of opening the stock file (#813).
    if let Some(kind) = app
        .library
        .stock_primitive_kind(&path, app.identity_fold_for(&path))
    {
        // The footprint editor release gate applies to the copy too.
        if kind == crate::library::stock_copy::StockPrimitiveKind::Footprint
            && !crate::feature_flags::FOOTPRINT_EDITOR_ENABLED
        {
            return Ok(Task::none());
        }
        return Ok(app.request_stock_copy(path, kind, asked_by));
    }
    // Already open? Just activate the existing tab.
    if let Some(idx) = app.document_state.tabs.iter().position(|t| t.path == path) {
        if idx != app.document_state.active_tab {
            if app.sheet_switch_refused_in_window("Opening a symbol or footprint") {
                return Ok(Task::none());
            }
            app.park_active_schematic_session();
            app.document_state.active_tab = idx;
            app.sync_active_tab();
        }
        return Ok(Task::none());
    }

    // A dirty draft parked by a tab close wins over the disk copy, and
    // is reachable even if the file has since vanished or broke. A
    // parked editor that is clean is stale and is replaced below.
    if app.document_state.is_document_dirty(&path) {
        let parked_kind = if app.document_state.symbol_editors.contains_key(&path) {
            Some(crate::app::TabKind::SymbolEditor(path.clone()))
        } else if app.document_state.footprint_editors.contains_key(&path) {
            Some(crate::app::TabKind::FootprintEditor(path.clone()))
        } else {
            None
        };
        if let Some(kind) = parked_kind {
            let title = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let project_id = app.document_state.project_for_path(&path).map(|p| p.id);
            app.park_active_schematic_session();
            app.document_state.tabs.push(crate::app::TabInfo {
                title,
                path: path.clone(),
                project_id,
                kind,
            });
            app.document_state.active_tab = app.document_state.tabs.len() - 1;
            app.document_state.active_path = None;
            app.refresh_panel_ctx();
            return Ok(Task::none());
        }
    }

    // Dispatch on extension. `.snxsym` → Symbol; `.snxfpt` →
    // Footprint. Anything else is rejected with a tracing warn so
    // a stray dispatch from the project tree doesn't push a
    // bogus tab.
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let job = match ext.as_str() {
        // The project tree's open reads through its admitted command.
        "snxsym" if from_tree => return Ok(app.begin_tree_symbol_read(path)),
        "snxsym" => crate::app::document_read::ReadJob::DirectSymbol,
        "snxfpt" => {
            // Footprint editor gated off for release.
            // A `.snxfpt` opened from the tree / file dialog must
            // not push an editable FootprintEditor tab. Read-only
            // preview + Pick-Footprint binding of existing files
            // stay available elsewhere. Flip
            // `feature_flags::FOOTPRINT_EDITOR_ENABLED` to re-enable.
            if !crate::feature_flags::FOOTPRINT_EDITOR_ENABLED {
                // A deliberate release gate, not a failure — stays
                // silent, and must not raise the error card.
                tracing::info!(
                    target: "signex::library",
                    path = %path.display(),
                    "open primitive: footprint editor disabled (release gate) — ignoring .snxfpt open",
                );
                return Ok(Task::none());
            }
            crate::app::document_read::ReadJob::Footprint { from_tree }
        }
        other => anyhow::bail!(
            "{} is not a symbol or footprint file (.{other})",
            path.display()
        ),
    };
    // The read + parse run off the UI thread; the tab is installed by
    // `handle_document_read_finished` (#859).
    Ok(app.begin_document_read(path, job, asked_by))
}

fn handle_primitive_editor_event(
    app: &mut Signex,
    path: std::path::PathBuf,
    msg: PrimitiveEdit,
) -> Task<Message> {
    match msg {
        // Save is a sibling of the canvas-mutation messages — route
        // through the standalone save path which writes JSON back to
        // disk and (when applicable) reloads its open library. When
        // the file doesn't exist on disk yet (newly-minted in-memory
        // tab from `Add New ▸ Symbol` / `Add New ▸ Footprint`), spawn
        // the Save-As dialog instead so the user picks where it lands
        // — same gate as the top-level `Message::File(FileMsg::Save)` path uses.
        PrimitiveEdit::Save => {
            if crate::io_ports::is_nothing_at(&path) {
                return crate::app::handlers::document_files::spawn_save_as_for_primitive(
                    app.ui_state.io.picker.clone(),
                    &app.ui_state.i18n,
                    path,
                );
            }
            match app.save_primitive_tab_explicitly(&path) {
                Ok(task) => task,
                Err(e) => {
                    app.report_save_failure("Save failed", &e);
                    Task::none()
                }
            }
        }
        PrimitiveEdit::Symbol(msg) => app.handle_symbol_primitive_edit(path, msg),
        PrimitiveEdit::Footprint(msg) => app.handle_footprint_primitive_edit(path, msg),
    }
}

fn handle_symbol_primitive_edit(
    app: &mut Signex,
    path: std::path::PathBuf,
    msg: SymbolEditorMsg,
) -> Task<Message> {
    // Per-library display settings (sheet color, grid, unit)
    // mutate `OpenLibrary.display` rather than the per-tab editor
    // state — every primitive editor opened from the same
    // `.snxlib` shares the same view settings, as one set of document
    // options per library. Run these before the editor-level
    // dispatch so the editor closure doesn't see them.
    let fold = app.identity_fold_for(&path);
    match &msg {
        SymbolEditorMsg::SetSheetColor(color) => {
            let color = *color;
            if let Some(lib) = app.library.containing_library_mut_with(&path, fold) {
                lib.display.sheet_color = color;
            }
            app.invalidate_primitive_canvas_cache(&path);
            return Task::none();
        }
        SymbolEditorMsg::ToggleGrid => {
            if let Some(lib) = app.library.containing_library_mut_with(&path, fold) {
                lib.display.grid_visible = !lib.display.grid_visible;
            }
            app.invalidate_primitive_canvas_cache(&path);
            return Task::none();
        }
        SymbolEditorMsg::CycleUnit => {
            if let Some(lib) = app.library.containing_library_mut_with(&path, fold) {
                use signex_types::coord::Unit;
                lib.display.unit = lib.display.unit.next_in(&Unit::SCHEMATIC);
            }
            // The unit only changes the status bar text: no canvas redraw.
            return Task::none();
        }
        _ => {}
    }

    // Symbol-only mutations.
    let replay_probe = app.probe_symbol_edit(&path, &msg);
    if let Some(editor) = app.document_state.symbol_editors.get_mut(&path) {
        let move_by_was_open = editor.gui.move_by.is_some();
        crate::library::editor::symbol::apply_symbol_primitive_edit(editor, msg);
        // The Move Selection By dialog opens with its X field focused.
        let focus = if !move_by_was_open && editor.gui.move_by.is_some() {
            crate::library::editor::symbol::move_by_modal::focus_x_field()
        } else {
            Task::none()
        };
        // v0.20 — primitive editor edits (designator/size/etc, and
        // critically `placement_paused`) need the panel context
        // rebuilt so the right-dock view reads the new value next
        // frame. Without this the panel renders against stale
        // `FootprintEditorPanelContext` and TAB-pause-driven UI
        // changes (Pad form vs no Pad form) silently miss.
        app.refresh_panel_ctx();
        app.finish_editor_edit(&path, replay_probe);
        return focus;
    }

    tracing::warn!(
        target: "signex::library",
        path = %path.display(),
        "primitive editor event: no matching tab state",
    );
    Task::none()
}

fn handle_footprint_primitive_edit(
    app: &mut Signex,
    path: std::path::PathBuf,
    msg: FootprintEditorMsg,
) -> Task<Message> {
    // A board in sketch mode hosts the same sketch editor (#2234).
    let on_board = app.board_sketch_takes(&path, &msg);
    // The Mirror card answers its own messages and Mirror's picks beside
    // the editor, on either host (mockup row 191).
    let editor = if on_board {
        app.interaction_state
            .board_sketch
            .as_ref()
            .map(|session| &*session.editor)
    } else {
        app.document_state.footprint_editors.get(&path)
    };
    let msg = match editor {
        Some(editor) => {
            use crate::library::editor::footprint::sketch_mode::mirror_card;
            match mirror_card::route(editor, &mut app.library.mirror_cards, msg) {
                Some(msg) => msg,
                None => return Task::none(),
            }
        }
        None => msg,
    };
    if on_board {
        return app.apply_board_sketch_edit(msg);
    }
    // Import DXF… in the sketch bar needs the file dialog and a read, as
    // on a board (mockup row 219, #2818).
    if matches!(msg, FootprintEditorMsg::SketchImportDxfRequested) {
        return app.request_footprint_sketch_dxf_file(path);
    }
    // The Import DXF card holds the sketch; only the answer of work
    // already running still lands: a solve, or that solve would never
    // finish, and a STEP model's picked file and read, which attach a
    // model and leave the sketch alone (#2818).
    use crate::library::editor::footprint::step_attach::StepModelMsg;
    let answer = matches!(
        msg,
        FootprintEditorMsg::SketchSolved { .. }
            | FootprintEditorMsg::RedundancyChecked { .. }
            | FootprintEditorMsg::StepModel(
                StepModelMsg::FilePicked { .. } | StepModelMsg::FileRead { .. }
            )
    );
    if !answer && app.footprint_dxf_holds(&path) {
        return Task::none();
    }
    // The STEP model flow needs the file dialog, a read and the catalog.
    let msg = match msg {
        FootprintEditorMsg::StepModel(step) => {
            return app.handle_footprint_step_model(path, step);
        }
        other => other,
    };
    use crate::library::editor::footprint::FootprintContextAction as MenuAction;
    // What the dispatcher answers beside the editor's own edit.
    let mut answered = Task::none();
    // v0.26-E — clipboard ops need both `pad_clipboard` and the
    // editor mutable simultaneously, so split-borrow at the call
    // site instead of routing through `apply_footprint_primitive_edit`.
    match &msg {
        FootprintEditorMsg::CopyPad
        | FootprintEditorMsg::CutPad
        | FootprintEditorMsg::PastePad
        | FootprintEditorMsg::ContextMenuAction(MenuAction::Clipboard(_)) => {
            let footprint_editors = &mut app.document_state.footprint_editors;
            let pad_clipboard = &mut app.document_view.pad_clipboard;
            if let Some(editor) = footprint_editors.get_mut(&path) {
                // A menu row closes the menu; a key leaves it as it is.
                let op = match &msg {
                    FootprintEditorMsg::ContextMenuAction(MenuAction::Clipboard(op)) => {
                        editor.gui.state.context_menu = None;
                        op.message()
                    }
                    key => key.clone(),
                };
                apply_footprint_clipboard_op(editor, pad_clipboard, &op);
            }
            app.refresh_panel_ctx();
            return Task::none();
        }
        FootprintEditorMsg::ApplyFilterPreset(idx) => {
            let idx = *idx;
            if let Some(editor) = app.document_state.footprint_editors.get_mut(&path) {
                crate::library::editor::footprint::updates::apply_filter_preset(
                    editor,
                    &app.interaction_state.footprint_filter_presets,
                    idx,
                );
            }
            app.refresh_panel_ctx();
            return Task::none();
        }
        FootprintEditorMsg::CaptureFilterPreset => {
            return app.capture_footprint_filter_preset(&path);
        }
        FootprintEditorMsg::ContextMenuAction(MenuAction::OpenGridPicker) => {
            app.open_grid_picker_from_context_menu(&path);
        }
        // Suppress or Restore instance (mockup row 221): the pattern's
        // own edit, one undo step, as its Suppressed chip.
        FootprintEditorMsg::ContextMenuAction(MenuAction::ToggleInstance(instance)) => {
            app.document_state.close_footprint_context_menu(&path);
            app.fp_editor_toggle_array_instance(
                instance.array_id,
                instance.i,
                instance.j,
                instance.is_suppressed,
            );
            return Task::none();
        }
        // The Properties row (#2599): the panel the selection is edited
        // in, as the board menu's Properties row shows it.
        FootprintEditorMsg::ContextMenuAction(MenuAction::OpenProperties) => {
            answered = app.handle_menu_message(crate::menu_bar::MenuMessage::OpenPropertiesPanel);
        }
        _ => {}
    }

    // A solve answer finds its editor by the slot's instance, not by the
    // path the task was started under: Save As and a project-tree rename
    // re-key a live editor while its solve is still running.
    let path = match &msg {
        FootprintEditorMsg::SketchSolved { instance, .. }
        | FootprintEditorMsg::RedundancyChecked { instance, .. } => app
            .document_state
            .footprint_editors
            .iter()
            .find_map(|(p, e)| {
                (e.draft.content.sketch_solve.instance() == *instance).then(|| p.clone())
            })
            .unwrap_or(path),
        _ => path,
    };

    // Footprint-only mutations.
    let replay_probe = app.probe_footprint_edit(&path, &msg);
    let starts_renumber = matches!(
        &msg,
        FootprintEditorMsg::Renumber(crate::library::editor::footprint::RenumberMsg::Started)
    );
    let asked_by = app.command_subject();
    // What a landing solve logged, on its worker and here, goes to the
    // moves that owed it (#3687).
    let landing = match &msg {
        FootprintEditorMsg::SketchSolved { logged, .. } => {
            Some((logged.clone(), crate::app::agent::RequestMessages::begin()))
        }
        _ => None,
    };
    if let Some(editor) = app.document_state.footprint_editors.get_mut(&path) {
        let move_by_was_open = editor.gui.state.move_by_modal.is_some();
        apply_footprint_primitive_edit(editor, msg);
        // The tool reads the symbol pins once, as it starts: off loaded
        // library state, else by a read on a worker (#3286).
        let pins = if starts_renumber {
            // Field by field: `editor` borrows the document state too.
            let asker = LibraryAsker::new(
                &app.document_state.admission,
                &app.document_state.projects,
                asked_by,
            );
            crate::library::renumber_pins::fill_session(editor, &mut app.library, &asker)
        } else {
            Task::none()
        };
        // The Move Selection By dialog opens with its X field focused.
        let focus = if !move_by_was_open && editor.gui.state.move_by_modal.is_some() {
            crate::library::editor::footprint::move_by_modal::focus_x_field()
        } else {
            Task::none()
        };
        // A drag tick owes a solve, and a finished one may owe the
        // follow-up for the ticks that arrived while it ran (#1047).
        let solve = dispatch_pending(editor, &path).map(Message::Library);
        // A solve run in `update` owes the redundancy pass (#1685).
        let redundancy = dispatch_redundancy(editor, &path).map(Message::Library);
        app.refresh_panel_ctx();
        app.finish_editor_edit(&path, replay_probe);
        if let Some((worker, caught)) = landing {
            app.owed_solve_landed_said(&path, &worker, caught);
        }
        return Task::batch([answered, solve, redundancy, focus, pins]);
    }

    // A solve that lands after its tab's editor is gone has nothing to
    // apply to; that is the expected end of a closed tab, not a fault.
    if matches!(
        &msg,
        FootprintEditorMsg::SketchSolved { .. } | FootprintEditorMsg::RedundancyChecked { .. }
    ) {
        tracing::debug!(
            target: "signex::library",
            path = %path.display(),
            "sketch solve answer dropped: no editor has its instance",
        );
        return Task::none();
    }

    tracing::warn!(
        target: "signex::library",
        path = %path.display(),
        "primitive editor event: no matching tab state",
    );
    Task::none()
}

fn open_grid_picker_from_context_menu(app: &mut Signex, path: &std::path::Path) {
    let Some(menu) = app
        .document_state
        .footprint_editors
        .get(path)
        .and_then(|editor| editor.gui.state.context_menu.as_ref())
    else {
        return;
    };
    let (x, y) = (menu.x, menu.y);
    app.interaction_state.grid_picker = Some(crate::app::GridPickerState {
        x,
        y,
        target: path.to_path_buf(),
        owner: app.interaction_state.acting_window,
        hovered_step_mm: None,
        opens_upward: false,
    });
}

fn capture_footprint_filter_preset(app: &mut Signex, path: &std::path::Path) -> Task<Message> {
    let Some(editor) = app.document_state.footprint_editors.get_mut(path) else {
        return Task::none();
    };
    let captured = crate::library::editor::footprint::updates::capture_filter_preset(
        editor,
        &app.interaction_state.footprint_filter_presets,
    );
    let save = match captured {
        Some(presets) => {
            app.interaction_state.footprint_filter_presets = presets.clone();
            crate::fonts::background_pref_write("footprint_filter_presets", move || {
                crate::fonts::write_footprint_filter_presets(&presets)
            })
        }
        None => Task::none(),
    };
    app.refresh_panel_ctx();
    save
}

fn invalidate_primitive_canvas_cache(app: &mut Signex, path: &std::path::Path) {
    if let Some(editor) = app.document_state.symbol_editors.get_mut(path) {
        editor.gui.canvas_cache.clear();
    }
    if let Some(editor) = app.document_state.footprint_editors.get_mut(path) {
        editor.gui.canvas_cache.clear();
    }
}

fn library_root_containing(app: &Signex, path: &std::path::Path) -> Option<std::path::PathBuf> {
    app.library
        .write_target_library(path, app.identity_fold_for(path))
        .map(|lib| lib.root.clone())
}

fn refresh_primitive_cache_for(app: &mut Signex, path: &std::path::Path) -> Task<Message> {
    let Some(root) = app.library_root_containing(path) else {
        return Task::none();
    };
    // A saved primitive may be the symbol an open sheet embeds (#912).
    // Set now, not only when the read lands: a failed read must still
    // trigger the check.
    app.library.drift.check_pending = true;
    let fold = app.identity_fold_for(path);
    let refresh = app.refresh_library_task(&root, RefreshFollowUp::Nothing);
    let (library, drafts, asker) = library_parts(app);
    let previews =
        crate::library::preview_refresh::preview_refresh_task(library, drafts, &asker, path, fold);
    Task::batch([refresh, previews])
}
