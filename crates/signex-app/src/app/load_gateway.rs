use std::path::PathBuf;

use signex_types::pcb::PcbBoard;
use signex_types::schematic::SchematicSheet;

use super::*;

impl Signex {
    pub(crate) fn active_schematic(&self) -> Option<&SchematicSheet> {
        self.document_state
            .active_engine()
            .map(|engine| engine.document())
    }

    /// The active tab's own board: `None` on a Layer Stack tab, though it
    /// shares the board's path.
    pub(crate) fn active_pcb(&self) -> Option<&PcbBoard> {
        let docs = &self.document_state;
        docs.tab_board_engine(docs.active_tab)
            .map(|engine| engine.board())
    }

    pub(crate) fn has_active_schematic(&self) -> bool {
        self.active_schematic().is_some()
    }

    pub(crate) fn has_active_pcb(&self) -> bool {
        self.active_pcb().is_some()
    }

    pub(crate) fn active_pcb_snapshot(&self) -> Option<&PcbBoard> {
        self.active_pcb()
    }

    /// Move the active schematic to `to` once a Save As wrote it there.
    /// `finish` settles the engine where it is and returns whether the
    /// document is still dirty; only then is the engine moved, with no other
    /// code between its removal and its reinsertion, so a panic in `finish`
    /// leaves it at its old path. `false`, with nothing changed, when there
    /// is no active schematic tab.
    pub(crate) fn rekey_active_schematic(
        &mut self,
        to: PathBuf,
        finish: impl FnOnce(&mut signex_engine::Engine) -> bool,
    ) -> bool {
        let Some(old_path) = self.document_state.active_path.clone() else {
            return false;
        };
        if self
            .document_state
            .tabs
            .get(self.document_state.active_tab)
            .is_none()
        {
            return false;
        }
        let was_dirty = self.document_state.is_document_dirty(&old_path);
        let Some(engine) = self.document_state.engines.get_mut(&old_path) else {
            return false;
        };
        let dirty = finish(engine);
        let Some(mut engine) = self.document_state.engines.remove(&old_path) else {
            return false;
        };
        engine.set_path(Some(to.clone()));
        self.document_state.insert_engine(to.clone(), engine);

        if let Some(tab) = self
            .document_state
            .tabs
            .get_mut(self.document_state.active_tab)
        {
            tab.title = to
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_else(|| "Schematic".to_string());
            tab.path = to.clone();
        }
        if to != old_path {
            // The old key no longer has an engine, so a lingering dirty
            // marker would make every later Save All fail on it.
            self.document_state.clear_document_dirty(&old_path);
            self.document_state.rekey_undo_sheets(&old_path, &to);
            self.document_state.rekey_preview(&old_path, &to);
            self.document_state.forget_parked_mark(&to);
            self.rekey_page_setup(&old_path, &to);
            // The new file is not what any sheet symbol places.
            self.document_view.tab_placements.forget(&old_path);
            self.rekey_undocked_windows(&old_path, &to);
            self.rekey_message_links(&old_path, &to);
            self.rekey_canvas_marks(&old_path, &to);
        }
        // Write back only a change `finish` made: a dirty mark re-written
        // here would count as one from outside the history and keep undo
        // from ever clearing it.
        if to != old_path || dirty != was_dirty {
            if dirty {
                self.document_state.mark_document_dirty(&to);
            } else {
                self.document_state.mark_document_clean(&to);
            }
        }
        self.document_state.active_path = Some(to);
        true
    }

    pub(crate) fn park_active_schematic_session(&mut self) {
        // HashMap storage means engines never move — every schematic
        // tab's engine lives keyed by its on-disk path regardless of
        // which tab is active. Kept as an API seam so callers about to
        // swap `active_tab` don't need to know the storage changed.
    }

    pub(crate) fn active_tab_path(&self) -> Option<PathBuf> {
        self.document_state
            .tabs
            .get(self.document_state.active_tab)
            .map(|tab| tab.path.clone())
    }

    /// Install a reloaded `sheet` as the engine of the (non-active) schematic
    /// at `path`, leaving the canvas and the user's tool alone. A sheet the
    /// engine rejects drops the stale engine, so a save cannot undo it.
    /// Returns whether the new engine was installed.
    #[cfg(test)]
    pub(crate) fn install_schematic_at(
        &mut self,
        path: &std::path::Path,
        sheet: SchematicSheet,
    ) -> bool {
        // The non-active arm of `install_reloaded_schematic`, without its
        // repair reports and settle steps, as on trunk: the pre-step, the core
        // call and the projection repeat the wrapper's three lines.
        let result = self.engine_for_sheet_behind_tab(path, sheet);
        let install = self.document_state.replace_engine_at(path, result);
        self.project_replaced_engine(path, install)
    }

    /// The GUI pre-step of an install behind a tab not in view, and the engine
    /// to install. Inline text typed into a window on this sheet targets an
    /// object of the engine being replaced: it ends before the install.
    pub(crate) fn engine_for_sheet_behind_tab(
        &mut self,
        path: &std::path::Path,
        sheet: SchematicSheet,
    ) -> Result<signex_engine::Engine, signex_engine::EngineError> {
        if self.text_edit_targets_sheet_at(path) {
            self.interaction_state.editing_text = None;
        }
        signex_engine::Engine::new_with_path(sheet, Some(path.to_path_buf()))
            .map(super::engine_ids::with_app_ids)
    }

    /// Make `result` the engine of the active tab at `p`; a failure reaches
    /// the Messages panel. The core half, then the step
    /// `apply_loaded_schematic` ships. Returns whether it was installed.
    #[cfg(test)]
    fn install_active_engine(
        &mut self,
        p: PathBuf,
        result: Result<signex_engine::Engine, signex_engine::EngineError>,
    ) -> bool {
        logged_active_install(
            &self.ui_state.i18n,
            self.document_state.install_active(p, result),
        )
    }

    /// The engine at `path` holds what was just read from disk: its history
    /// position is the clean point. Only when `installed`: a failed install
    /// leaves the older engine at `path`, which is not known to equal the file.
    pub(crate) fn mark_installed_engine_saved(&mut self, path: &std::path::Path, installed: bool) {
        self.document_state
            .mark_installed_engine_saved(path, installed);
    }

    /// The board shown in `window_id`: the active tab's in the main window,
    /// the undocked tab's in an undocked one.
    pub(crate) fn pcb_for_window(&self, window_id: iced::window::Id) -> Option<&PcbBoard> {
        if self.ui_state.main_window_id == Some(window_id) {
            return self.active_pcb();
        }
        let Some(super::state::WindowKind::UndockedTab { path, .. }) =
            self.ui_state.windows.get(&window_id)
        else {
            return None;
        };
        self.document_state
            .first_tab_board_engine(path)
            .map(|engine| engine.board())
    }

    /// Whether `window_id` shows a sheet canvas, the view's first canvas
    /// choice: the active schematic in the main window, and in an undocked
    /// window a tab whose path still has a live engine (a window already
    /// dropped from the windows map, mid-close, falls back to the main
    /// window's answer).
    pub(crate) fn window_shows_sheet(&self, window_id: iced::window::Id) -> bool {
        if self.ui_state.main_window_id == Some(window_id) {
            return self.has_active_schematic();
        }
        self.document_state
            .engine_for_window(window_id, &self.ui_state)
            .is_some()
    }

    /// A PCB canvas for an undocked window showing the PCB tab at `path`,
    /// or `None` when that tab is not a PCB. It starts with the app-wide
    /// settings the main canvas carries and its own camera, fitted to the
    /// board.
    pub(crate) fn new_pcb_canvas_for(
        &self,
        path: &std::path::Path,
    ) -> Option<crate::pcb_canvas::PcbCanvas> {
        let board = self.document_state.first_tab_board_engine(path)?.board();
        let main = &self.interaction_state.pcb_canvas;
        let mut canvas = crate::pcb_canvas::PcbCanvas::new();
        canvas.gpu_render = main.gpu_render;
        canvas.set_theme_colors(main.canvas_colors);
        canvas.set_grid(main.grid_visible, main.visible_grid_mm);
        canvas.set_board_grid(Some(signex_engine::pcb::placement::grid_step_mm(board)));
        let view = self.pcb_layer_view(path);
        canvas.set_board_marks(crate::pcb_canvas::BoardMarks::of(board).shown_in(&view));
        canvas.set_origin_marker_visible(view.origin_marker_visible());
        canvas.set_view_flipped(view.flipped());
        // A new window has no tool or carry of its own yet: only a
        // highlighted net dims the rest of its copper (#2514).
        let snapshot = self.with_focus_on(
            self.undocked_pcb_snapshot(path, board),
            &self.board_highlight_nets(path),
        );
        canvas.set_renderer_snapshot(Some(snapshot));
        canvas.fit_to_board();
        Some(canvas)
    }

    pub(crate) fn open_schematic_tab(
        &mut self,
        path: PathBuf,
        title: String,
        sheet: SchematicSheet,
    ) {
        open_schematic_tab(self, path, title, sheet, true)
    }

    /// [`Self::open_schematic_tab`] behind the person's tab (#4147): the
    /// sheet's engine and tab are added; the active tab, the canvas, the
    /// selection, the text being typed and focus stay as they are.
    pub(crate) fn open_schematic_tab_behind(
        &mut self,
        path: PathBuf,
        title: String,
        sheet: SchematicSheet,
    ) {
        open_schematic_tab(self, path, title, sheet, false)
    }

    /// Reattach a tab to a schematic engine that's already parked in
    /// `document_state.engines`. Used when the user reopens a file
    /// that was closed while dirty — we kept the engine alive in
    /// `close_tab_now` precisely so the in-memory edits survive the
    /// reopen. Re-parsing from disk would discard those edits.
    ///
    /// Pre-condition: `document_state.engines.contains_key(&path)`.
    /// Post-condition: a new tab exists pointing at `path` with
    /// the parked entry's dirty mark, the active engine is the parked entry, and the
    /// canvas reflects the parked sheet's current state.
    pub(crate) fn attach_parked_schematic_tab(&mut self, path: PathBuf, title: String) {
        attach_parked_schematic_tab(self, path, title, true)
    }

    /// [`Self::attach_parked_schematic_tab`] behind the person's tab
    /// (#4147): the tab is added and the active one stays.
    pub(crate) fn attach_parked_schematic_tab_behind(&mut self, path: PathBuf, title: String) {
        attach_parked_schematic_tab(self, path, title, false)
    }

    pub(crate) fn open_pcb_tab(&mut self, path: PathBuf, title: String, board: PcbBoard) {
        self.install_pcb_tab(path, title, board, true);
    }

    /// [`Self::open_pcb_tab`] behind the person's tab (#2984): the tab is
    /// added, the view and the text being typed stay as they are.
    pub(crate) fn open_pcb_tab_behind(&mut self, path: PathBuf, title: String, board: PcbBoard) {
        self.install_pcb_tab(path, title, board, false);
    }

    fn install_pcb_tab(&mut self, path: PathBuf, title: String, mut board: PcbBoard, front: bool) {
        report_unusable_zone_holes(&path, &board);
        let repaired = super::sheet_repairs::take_and_log_board(&path, &mut board);
        warn_if_read_only(
            &self.ui_state.branding.product_name,
            &path,
            board.unknown.newer_minor_source.as_deref(),
        );
        if front {
            self.park_active_schematic_session();
        }
        let project_id = self.document_state.project_for_path(&path).map(|p| p.id);
        let engine = self.document_state.new_board_engine(&path, board);
        // A board already open at `path` is kept and no second tab aliases
        // it; the copy just read is dropped (no path reaches it, #2971).
        if self
            .document_state
            .push_pcb_tab(title, path.clone(), project_id, engine)
            .is_err()
        {
            return;
        }
        // A board just opened may warn about its oversize text again, as a
        // sheet does (#2728).
        crate::oversize_text::rearm_warning();
        // An earlier run's recovery copy of this board (#1185): hold
        // autosave back and let `update` start the check, as for a sheet.
        self.document_state.autosave.begin_check(&path);
        self.document_state.recovery_check_due.push(path.clone());
        let awaiting_fit = &mut self.interaction_state.boards_awaiting_fit;
        if front {
            awaiting_fit.remove(&path);
        } else {
            // It fits when its tab first shows (#3474).
            awaiting_fit.insert(path.clone());
        }
        let dirty_path = path;
        if front {
            self.document_state.active_tab = self.document_state.tabs.len() - 1;
            self.apply_loaded_pcb_document(true, true);
        }
        if repaired {
            // The file on disk still holds what was repaired (#1886).
            self.document_state.mark_document_dirty(&dirty_path);
        }
        self.reconcile_document_ids();
    }

    pub(crate) fn sync_visible_document_from_active_tab(&mut self) {
        self.interaction_state.editing_text = None;

        // Schematic tabs store their engine in `document_state.engines`,
        // keyed by the tab's path. A PCB tab's board is read through the
        // `state/pcb_board.rs` accessors. Dispatch on whichever backing
        // storage owns the active tab's document.
        let active_path = self.active_tab_path();
        let is_schematic = active_path
            .as_ref()
            .map(|p| self.document_state.engines.contains_key(p))
            .unwrap_or(false);
        let is_pcb = self.has_active_pcb();
        if !is_pcb {
            // The status bar's board angle field goes with the board (#2316).
            self.close_view_angle_entry_in(None);
        }

        if is_schematic {
            // Selection UUIDs belong to the document they were picked in;
            // carrying them to another schematic tab leaves ghost
            // selections that delete/move would target (#102).
            let previous_path = self.document_state.active_path.clone();
            if self.document_state.activate_tab_engine() {
                if previous_path != self.document_state.active_path {
                    self.interaction_state.active_canvas_mut().selected.clear();
                    self.interaction_state
                        .active_canvas_mut()
                        .clear_overlay_cache();
                    // In-flight drawing buffers belong to the document too.
                    self.clear_drawing_buffers_of_main();
                    // So does a part on the cursor: it was armed for the
                    // sheet that is no longer showing.
                    self.cancel_placement_session();
                    self.cancel_move_pick();
                    // Also resets the mirrored panel_ctx selection fields.
                    self.update_selection_info();
                }
                self.apply_loaded_schematic(None, true, false, false);
            }
        } else if is_pcb {
            // A board opened behind fits when its tab first shows (#3474).
            let first_show = active_path
                .as_ref()
                .is_some_and(|path| self.interaction_state.boards_awaiting_fit.remove(path));
            self.apply_loaded_pcb_document(first_show, false);
        } else {
            self.apply_loaded_empty_document(false);
        }
    }

    fn clear_schematic_ui_state(&mut self) {
        // The engine stays resident; only closing its tab removes it
        // (`close_tab_at_index` in `handlers/document_tabs.rs`, #51).
        self.document_state.detach_active_schematic();
        self.cancel_placement_session();
        // The tool goes back to Select here, so no wire can go on, in any window.
        self.clear_drawing_buffers();
        self.end_every_sheet_pause();
        self.interaction_state
            .active_canvas_mut()
            .set_render_cache(None);
        self.interaction_state.active_canvas_mut().selected.clear();
        self.interaction_state
            .active_canvas_mut()
            .wire_preview
            .clear();
        self.interaction_state.active_canvas_mut().drawing_mode = false;
        self.interaction_state
            .active_canvas_mut()
            .clear_content_cache();
        self.interaction_state
            .active_canvas_mut()
            .clear_overlay_cache();
        self.interaction_state.current_tool = Tool::Select;
    }

    /// The sheet tool ended for every window, so no canvas stays frozen.
    fn end_every_sheet_pause(&mut self) {
        let state = &mut self.interaction_state;
        if matches!(
            state.placement_pause,
            Some(super::state::SheetPlacementPause::Sheet { .. })
        ) {
            state.placement_pause = None;
            let unfreeze = |canvas: &mut crate::canvas::CanvasSlot| {
                canvas.placement_paused = false;
                canvas.tool_preview = None;
                canvas.ghost_label = None;
                canvas.ghost_symbol = None;
                canvas.ghost_text = None;
                canvas.ghost_bus_entry = None;
                canvas.clear_overlay_cache();
            };
            unfreeze(&mut state.canvas);
            state.canvases.values_mut().for_each(unfreeze);
        }
    }

    pub(crate) fn apply_loaded_pcb_document(
        &mut self,
        fit_to_board: bool,
        refresh_panel_ctx: bool,
    ) {
        self.clear_schematic_ui_state();
        self.show_loaded_board(fit_to_board, refresh_panel_ctx);
    }

    /// Draw the active board. A reload of the board main already shows comes
    /// here directly: main did not move, so a window's placement goes on.
    pub(crate) fn show_loaded_board(&mut self, fit_to_board: bool, refresh_panel_ctx: bool) {
        self.sync_pcb_canvas_from_visible_board();
        if fit_to_board {
            // A board opened into the tab starts upright (#2316).
            if self.interaction_state.pcb_canvas.set_view_rotation(0.0) {
                self.close_view_angle_entry_in(None);
            }
            self.interaction_state.pcb_canvas.fit_to_board();
        }
        self.interaction_state.pcb_canvas.clear_bg_cache();
        self.interaction_state.pcb_canvas.clear_content_cache();

        if refresh_panel_ctx {
            self.refresh_panel_ctx();
        } else {
            self.sync_panel_ctx_from_visible_document();
        }
    }

    pub(crate) fn apply_loaded_empty_document(&mut self, refresh_panel_ctx: bool) {
        self.clear_schematic_ui_state();
        self.show_empty_document(refresh_panel_ctx);
    }

    /// Draw no document. A board whose reload failed comes here directly:
    /// main stays on its tab, so a window's placement goes on.
    pub(crate) fn show_empty_document(&mut self, refresh_panel_ctx: bool) {
        self.interaction_state
            .pcb_canvas
            .set_renderer_snapshot(None);
        self.note_pcb_board_changed();
        self.interaction_state.pcb_canvas.clear_bg_cache();
        self.interaction_state.pcb_canvas.clear_content_cache();

        if refresh_panel_ctx {
            self.refresh_panel_ctx();
        } else {
            self.sync_panel_ctx_from_visible_document();
        }
    }

    /// Refresh the canvas and panel context against the active schematic
    /// engine, optionally installing `schematic` as that engine's document
    /// first. `fit_sheet` queues a fit of the paper at the next canvas event
    /// (the sheet's first show).
    ///
    /// There is no "commit to the active tab" step: since the parked-session
    /// refactor, schematic tabs keep their document in
    /// `document_state.engines` (keyed by path), a tab holds no document to
    /// write back to, and the mutation gateway derives the dirty mark from
    /// the engine history (`mark_active_document_dirty`).
    /// Returns whether `schematic` was installed as a new active engine.
    pub(crate) fn apply_loaded_schematic(
        &mut self,
        schematic: Option<SchematicSheet>,
        clear_bg_cache: bool,
        fit_sheet: bool,
        refresh_panel_ctx: bool,
    ) -> bool {
        let installed = match schematic {
            Some(mut schematic) => {
                // A 1.6 sheet whose project file is not where it says takes
                // its bodies from the open project that owns it (#2212).
                self.hydrate_from_owning_project(&mut schematic);
                logged_active_install(
                    &self.ui_state.i18n,
                    self.document_state
                        .sync_engine_from_schematic(Some(schematic)),
                )
            }
            None => false,
        };
        if !self.document_state.has_active_engine() {
            return installed;
        }
        self.sync_canvas_from_visible_schematic(crate::schematic_runtime::RenderInvalidation::FULL);
        if let Some(snapshot) = self.active_render_snapshot() {
            for lib_id in crate::schematic_runtime::symbols_without_geometry(snapshot) {
                crate::diagnostics::log_warning(format!(
                    "Library entry for symbol '{lib_id}' is missing on this sheet; it is drawn as a crossed-out placeholder box"
                ));
            }
        }

        // The first time a sheet is shown it opens fitted and centred, whatever
        // it holds; the fit is taken at the next canvas event (#1941).
        if fit_sheet {
            self.interaction_state.active_canvas().fit_to_sheet();
        }
        if clear_bg_cache {
            self.interaction_state.active_canvas_mut().clear_bg_cache();
        }
        self.interaction_state
            .active_canvas_mut()
            .clear_content_cache();

        if refresh_panel_ctx {
            self.refresh_panel_ctx();
        } else {
            self.sync_panel_ctx_from_visible_document();
        }
        installed
    }
}

fn open_schematic_tab(
    app: &mut Signex,
    path: PathBuf,
    title: String,
    mut sheet: SchematicSheet,
    front: bool,
) {
    let repaired = report_opened_sheet(app, &path, &mut sheet);
    let opened = !app.document_state.holds_document(&path);
    if !front {
        // Behind the person's tab (#4147): the engine is installed as behind
        // a tab not in view, then its tab is added. Nothing the person sees
        // or holds moves. The sheet's Library Updates scan, which may open a
        // dialog, is left out: its offer comes when one of its libraries
        // mounts or the sheet is opened again after its tab closed, not when
        // the tab is first shown (DECISIONS 2026-12-21, #4147).
        // The bodies of the project owning this sheet, not the active one's.
        app.hydrate_from_project_of(&mut sheet, &path);
        let result = app.engine_for_sheet_behind_tab(&path, sheet);
        let install = app.document_state.replace_engine_at(&path, result);
        if !logged_active_install(&app.ui_state.i18n, install) {
            return;
        }
        app.document_state
            .register_schematic_tab_behind(path.clone(), title);
        if opened {
            app.document_state.note_document_opened(&path);
        }
        app.document_state
            .settle_opened_sheet(&path, true, repaired);
        crate::oversize_text::rearm_warning();
        app.forget_missing_font_reports(&path);
        app.report_missing_fonts(&path);
        app.library.drift.check_pending = true;
        app.reconcile_document_ids();
        return;
    }
    app.park_active_schematic_session();
    let scan_path = path.clone();
    let previous_path = app.document_state.active_path.clone();
    app.document_state.register_schematic_tab(path, title);

    let installed = app.apply_loaded_schematic(Some(sheet), true, true, true);
    // Over a held engine this is a reload, a change (ADR-0008 D7).
    if opened {
        app.document_state.note_document_opened(&scan_path);
    }
    // The selection belongs to the sheet it was picked in, as on a tab
    // switch (#102).
    if previous_path != app.document_state.active_path {
        app.interaction_state.active_canvas_mut().selected.clear();
        app.update_selection_info();
    }
    // Read from disk: the opened document is the saved state, so undoing
    // every edit made since returns to a clean sheet. (A recovery copy
    // is installed by a different path and stays dirty-safe.) Every
    // schematic open funnels through here: File > Open, the project
    // tree, a child sheet and ERC navigation (#1208), so here autosave
    // is held for an earlier run's recovery copy and the per-placement
    // designator note is queued.
    app.document_state
        .settle_opened_sheet(&scan_path, installed, repaired);
    app.note_sheet_focused();
    crate::oversize_text::rearm_warning();

    // A document naming a font this machine lacks is told to the user
    // once per open (#510); until the scan lands this is a no-op and
    // the scan's completion reports instead.
    app.forget_missing_font_reports(&scan_path);
    app.report_missing_fonts(&scan_path);

    // Stage 16 §3.5 — Library Updates Available scan.
    // Walks placed Symbols whose `library_id` is set and
    // surfaces drift against the source library row's current
    // version. Personal-mode libraries auto-apply silently; Team
    // mode opens the "Library Updates Available" modal on the
    // next view tick.
    app.scan_library_updates_for_open_schematic(scan_path);
    app.library.drift.check_pending = true;
    // A copied file that repeats an id is told and repaired as it opens,
    // not when an agent first asks (#2172).
    app.reconcile_document_ids();
}

fn attach_parked_schematic_tab(app: &mut Signex, path: PathBuf, title: String, front: bool) {
    if !front {
        app.document_state
            .register_schematic_tab_behind(path, title);
        return;
    }
    app.park_active_schematic_session();
    app.document_state.reattach_parked_sheet(path, title);
    // `apply_loaded_schematic` with `schematic = None` skips the
    // `engines.insert` overwrite path and just refreshes the canvas /
    // panel against the existing engine.
    app.apply_loaded_schematic(None, true, true, true);
    app.note_sheet_focused();
}

/// Tell the user, once per open or reload, about zone holes the renderer
/// will not cut out, naming each zone and why (#897). Both render paths skip
/// them, so without this the zone would just look solid there.
pub(crate) fn report_unusable_zone_holes(path: &std::path::Path, board: &PcbBoard) {
    let zones: Vec<String> = board
        .zones
        .iter()
        .filter_map(|zone| {
            let problems = zone.hole_problems();
            if problems.is_empty() {
                return None;
            }
            let holes: Vec<String> = problems
                .iter()
                .map(|(i, problem)| format!("hole {i} {}", problem.describe()))
                .collect();
            let net = if zone.net_name.is_empty() {
                format!("net {}", zone.net)
            } else {
                zone.net_name.clone()
            };
            Some(format!(
                "zone {net} on {}: {}",
                zone.layer,
                holes.join(", ")
            ))
        })
        .collect();
    if !zones.is_empty() {
        // Details first: the Messages panel truncates long entries.
        crate::diagnostics::log_warning(format!(
            "{}: {}; drawn as solid copper (a hole must be a simple ring strictly inside \
             its outline, apart from the other holes)",
            path.display(),
            zones.join("; ")
        ));
    }
}

/// Tell the user, once per sheet load, that the sheet's `paper_size` names no
/// size this build knows. The token is kept as written, so a save does not
/// rewrite it, but the page is drawn and printed as A4 landscape meanwhile.
pub(crate) fn report_unrecognized_sheet_size(path: &std::path::Path, paper_size: &str) {
    let (size, _) = signex_types::schematic::SheetSize::parse(paper_size);
    if !size.is_recognized() {
        crate::diagnostics::log_warning(format!(
            "{} has the paper size {paper_size:?}, which this build does not recognise; \
             it is drawn and printed as A4 landscape and the stored value is left unchanged",
            path.display()
        ));
    }
}

/// The reports a sheet just read from disk gets as it opens, in front of
/// the person's tab or behind it (#4147): read-only, paper size, bare pin
/// taps, reserved and unnamed variables, load repairs. Takes the repairs off
/// `sheet`; whether one left it differing from its file.
fn report_opened_sheet(app: &Signex, path: &std::path::Path, sheet: &mut SchematicSheet) -> bool {
    warn_if_read_only(
        &app.ui_state.branding.product_name,
        path,
        sheet.unknown.newer_minor_source.as_deref(),
    );
    report_unrecognized_sheet_size(path, &sheet.paper_size);
    // Pins touching a wire with no dot are reported, never fixed on open.
    super::pin_junction_repair::report_bare_pin_taps(path, sheet);
    // A variable named `pi` keeps its value and is said once (#2684).
    let reserved =
        super::reserved_variables::sheet_lines(path, &sheet.variables, &app.ui_state.i18n);
    super::reserved_variables::report(reserved);
    // Rows kept under a net number no label names load as they are (#3529).
    let unnamed = super::unnamed_net_parameters::sheet_lines(path, sheet, &app.ui_state.i18n);
    super::reserved_variables::report(unnamed);
    // A frame value this build cannot use is kept and said once (#4304).
    super::sheet_frame_notes::report(path, sheet, &app.ui_state.i18n);
    // A read-only sheet cannot be saved, so a repair to it stays a report.
    super::sheet_repairs::log_sheet_repairs(path, &sheet.take_load_repairs())
        && !sheet.is_read_only()
}

/// A document written by a newer Signex loads for viewing only: saving it
/// would drop content this build cannot represent (the writer refuses).
fn warn_if_read_only(product_name: &str, path: &std::path::Path, newer_minor_source: Option<&str>) {
    if let Some(token) = newer_minor_source {
        crate::diagnostics::log_warning(format!(
            "{} was written by a newer {product_name} ({token}); it is read-only in this build -- saving is refused",
            path.display()
        ));
    }
}

/// An install at the active tab with its notices sent to Messages in
/// `i18n`'s language; returns whether it went in. The test seam
/// `install_active_engine` shares it.
fn logged_active_install(i18n: &signex_i18n::I18n, install: super::state::SheetInstall) -> bool {
    super::projector::log_notices(i18n, &install.notices);
    install.installed
}

#[cfg(test)]
#[path = "load_seam_tests.rs"]
mod load_seam_tests;

#[cfg(test)]
#[path = "board_first_fit_tests.rs"]
mod board_first_fit_tests;

#[cfg(test)]
mod sheet_size_report_tests {
    use crate::app::handlers::menu::export::tests::app_workspace;

    fn mentions(marker: &str) -> usize {
        let _ = crate::diagnostics::init_logging();
        crate::diagnostics::recent_entries()
            .iter()
            .filter(|entry| entry.message.contains(marker))
            .count()
    }

    /// Opens a sheet named `<name>_<uuid>` and counts only the diagnostics
    /// that mention that unique name, so entries logged by tests running in
    /// parallel cannot change the count.
    fn open(paper_size: &str, name: &str) -> usize {
        // Install the logger before the sheet opens: the warning is emitted
        // during `open_schematic_tab`, and without a logger it is dropped,
        // which would make this test depend on which test ran first.
        let _ = crate::diagnostics::init_logging();
        let name = format!("{name}_{}", uuid::Uuid::now_v7().simple());
        let mut app = app_workspace("/w/proj", &[]);
        let path = std::path::PathBuf::from(format!("/w/proj/{name}.snxsch"));
        let sheet = signex_types::schematic::SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            paper_size: paper_size.to_string(),
            ..Default::default()
        };
        app.open_schematic_tab(path, name.clone(), sheet);
        mentions(&name)
    }

    /// #1082 — an unknown size is told to the Messages panel once per load
    /// instead of silently becoming A4.
    #[test]
    fn an_unrecognised_paper_size_is_reported_once_per_load() {
        assert_eq!(open("Foolscap", "unknown_size_sheet"), 1);
    }

    #[test]
    fn a_recognised_paper_size_is_not_reported() {
        for token in ["A4", "A3 portrait", "ANSI C", "Custom 300x200"] {
            let name = format!("known_size_{}", token.replace(' ', "_"));
            assert_eq!(open(token, &name), 0, "{token}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #1470 — an engine that fails to start must not displace the open one
    /// (and its unsaved edits); the failure reaches the Messages panel.
    #[test]
    fn a_failed_engine_keeps_the_open_one_and_is_logged() {
        let path = PathBuf::from("keep-1470.snxsch");
        let needle = "keep-1470.snxsch could not be loaded";
        let before = crate::diagnostics::logged_count(needle);
        let (mut app, _boot) = Signex::new();
        let engine =
            signex_engine::Engine::new_with_path(SchematicSheet::default(), Some(path.clone()))
                .unwrap();
        app.document_state.engines.insert(path.clone(), engine);
        app.document_state.active_path = Some(path.clone());

        let failure = signex_engine::EngineError::MissingPath;
        app.install_active_engine(path.clone(), Err(failure));

        assert!(app.document_state.engines.contains_key(&path));
        assert_eq!(app.document_state.active_path, Some(path));
        assert_eq!(crate::diagnostics::logged_count(needle), before + 1);
    }

    /// #1854 — a restore whose install failed keeps a read-only older
    /// engine dirty instead of reading it as matching the disk.
    #[test]
    fn a_failed_restore_install_keeps_the_old_read_only_sheet_dirty() {
        let path = PathBuf::from("readonly-1854.snxsch");
        let (mut app, _boot) = Signex::new();
        let mut sheet = SchematicSheet::default();
        sheet.unknown.newer_minor_source = Some("1.99".to_string());
        let engine = signex_engine::Engine::new_with_path(sheet, Some(path.clone())).unwrap();
        assert!(engine.document().is_read_only());
        app.document_state.engines.insert(path.clone(), engine);
        app.document_state.mark_document_dirty(&path);

        app.settle_restored_schematic(&path, false, false, None);
        assert!(app.document_state.is_document_dirty(&path));
        assert!(!app.document_state.engines[&path].is_at_save_point());

        app.settle_restored_schematic(&path, true, false, None);
        assert!(!app.document_state.is_document_dirty(&path));
    }

    /// #1854 — a failed install must not mark the older, edited engine saved.
    #[test]
    fn a_failed_install_does_not_mark_the_old_engine_saved() {
        let path = PathBuf::from("stale-1854.snxsch");
        let (mut app, _boot) = Signex::new();
        let engine =
            signex_engine::Engine::new_with_path(SchematicSheet::default(), Some(path.clone()))
                .unwrap();
        app.document_state.engines.insert(path.clone(), engine);
        app.document_state.active_path = Some(path.clone());

        let installed =
            app.install_active_engine(path.clone(), Err(signex_engine::EngineError::MissingPath));
        assert!(!installed);
        app.mark_installed_engine_saved(&path, installed);
        assert!(!app.document_state.engines[&path].is_at_save_point());

        let fresh =
            signex_engine::Engine::new_with_path(SchematicSheet::default(), Some(path.clone()));
        let installed = app.install_active_engine(path.clone(), fresh);
        assert!(installed);
        app.mark_installed_engine_saved(&path, installed);
        assert!(app.document_state.engines[&path].is_at_save_point());
    }

    /// #1916 — a disk-conflict Reload whose install failed keeps the older
    /// edited sheet dirty, the old baseline and the save failure; an installed
    /// one is clean and adopts the disk hash. Covers only the settle rule:
    /// `Engine::new_with_path` cannot fail, so no seam makes the real
    /// `apply_reloaded_reporting` install fail.
    #[test]
    fn a_failed_disk_reload_install_keeps_the_conflict_state() {
        use crate::persist::ContentHash;
        let path = PathBuf::from("reload-1916.snxsch");
        let (mut app, _boot) = Signex::new();
        let engine =
            signex_engine::Engine::new_with_path(SchematicSheet::default(), Some(path.clone()))
                .unwrap();
        app.document_state.engines.insert(path.clone(), engine);
        app.document_state.active_path = Some(path.clone());
        app.document_state.mark_document_dirty(&path);
        let old = ContentHash::of(b"old");
        let disk = ContentHash::of(b"external");
        app.record_disk_baseline(&path, old);
        app.document_state
            .document_saves
            .record_failure(path.clone(), "disk changed".into());

        assert!(!app.settle_disk_reload(&path, disk, false, false));
        assert!(app.document_state.is_document_dirty(&path));
        assert_eq!(app.document_state.document_saves.baseline(&path), Some(old));
        assert!(app.document_state.document_saves.failure(&path).is_some());

        assert!(app.settle_disk_reload(&path, disk, true, false));
        assert!(!app.document_state.is_document_dirty(&path));
        assert!(app.document_state.engines[&path].is_at_save_point());
        assert_eq!(
            app.document_state.document_saves.baseline(&path),
            Some(disk)
        );
        assert!(app.document_state.document_saves.failure(&path).is_none());
    }
}
