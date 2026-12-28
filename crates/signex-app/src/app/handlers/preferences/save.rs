//! Preferences Save (Apply, and OK with unsaved changes): commit every
//! draft, start its `prefs.json` writes, switch the language, and start the
//! keymap working copy's write (`keymap_save`). Split out of `mod.rs`.

use iced::Task;

use super::super::super::*;
use super::keymap_save::KeymapCommit;
use crate::app::state::editing_settings::EditingSettings;

impl Signex {
    pub(super) fn handle_preferences_save(&mut self) -> Task<Message> {
        handle_preferences_save(self)
    }

    /// Component classes: keep entries with non-empty keys and labels, and
    /// dedupe by key (last write wins), so the dropdown never shows blanks
    /// or duplicates; then commit them. The rule is the table's own
    /// (`preferences::saved_classes`).
    fn commit_component_class_drafts(&mut self) {
        commit_component_class_drafts(self)
    }
}

fn handle_preferences_save(app: &mut Signex) -> Task<Message> {
    // A draft that cannot be committed stops Save before anything is
    // committed; the dialog stays dirty and open.
    if app.refuse_invalid_save_drafts() {
        return Task::none();
    }
    // The values the core holds are checked before anything is committed.
    // The form cannot reach the refusal today: `refuse_invalid_save_drafts`
    // already stops a PCB Defaults field holding text it refuses, and the
    // draft only takes values that pass `is_sound`. It says so if that changes.
    let ui = &app.ui_state;
    let Ok(editing) = EditingSettings::new(
        ui.preferences_draft_annotate_undo,
        ui.preferences_draft_cross_out_not_fitted,
        ui.preferences_pcb_defaults.defaults.clone(),
        ui.preferences_draft_paste_designators,
    ) else {
        crate::diagnostics::log_warning(
            "Preferences were not saved: the PCB Defaults hold a value a dimension cannot have.",
        );
        app.recompute_preferences_dirty();
        return Task::none();
    };
    app.ui_state.theme_id = app.ui_state.preferences_draft_theme;
    app.ui_state.ui_font_name = app.ui_state.preferences_draft_font.clone();
    app.ui_state.grid_style = app.ui_state.preferences_draft_grid_style;
    app.ui_state.pcb_gpu_render = app.ui_state.preferences_draft_pcb_gpu_render;
    app.ui_state.schematic_gpu.saved = app.ui_state.schematic_gpu.draft;
    app.ui_state.antialiasing = app.ui_state.preferences_draft_antialiasing;
    // One operation commits the annotate scope, the cross-out, the PCB
    // dimension defaults and the paste designators default (#4201).
    app.document_state.commit_editing_settings(editing);
    app.ui_state.move_keeps_wires = app.ui_state.preferences_draft_move_keeps_wires;
    app.ui_state.net_hover_enabled = app.ui_state.preferences_draft_net_hover_enabled;
    app.ui_state.edge_pan = app.ui_state.preferences_draft_edge_pan;
    // Repainted by `sync_theme` below: the canvas colours carry it.
    app.ui_state.symbol_body_fill = app.ui_state.preferences_draft_symbol_body_fill;
    // #1294: the canvases redraw their parts with or without the cross.
    app.refresh_all_not_fitted();
    // #2868: the next dimension placed starts from the committed defaults.
    app.ui_state.preferences_pcb_defaults.texts.clear();
    // #2514: nets in focus redraw the board with the new amount; the
    // sync does nothing when no copper dims.
    app.ui_state.pcb_dim_others_percent = app.ui_state.preferences_draft_pcb_dim_others_percent;
    app.sync_board_net_focus();
    // #3983: the board already shows the draft width.
    app.ui_state.pcb_ratsnest_tenth_px = app.ui_state.preferences_draft_pcb_ratsnest_tenth_px;
    // #3217: so does a cross-probe from the notebook on the sheet.
    app.sync_probe_focus();
    app.ui_state.trackpad_pan = app.ui_state.preferences_draft_trackpad_pan;
    app.ui_state.wheel_mode = app.ui_state.preferences_draft_wheel_mode;
    app.ui_state.layer_switcher = app.ui_state.preferences_draft_layer_switcher;
    // Reaches the chrome through `sync_theme` below: the tokens carry it.
    app.ui_state.selected_segment = app.ui_state.preferences_draft_selected_segment;
    // #2710: every Active Bar, its flyouts and the canvas hit-test read
    // this on the next frame, so no restart is needed.
    app.ui_state.active_bar_size = app.ui_state.preferences_draft_active_bar_size;
    app.ui_state.remember_window_geometry = app.ui_state.preferences_draft_remember_window_geometry;
    app.ui_state.drag_direction_select = app.ui_state.preferences_draft_drag_direction_select;
    app.ui_state.increment_step = app.ui_state.preferences_draft_increment_step;
    app.refresh_paste_ghost();
    app.ui_state.window_controls_placement =
        app.ui_state.preferences_draft_window_controls_placement;
    app.ui_state.autosave_enabled = app.ui_state.preferences_draft_autosave_enabled;
    let check_cores = &mut app.ui_state.preferences_pages.check_cores;
    check_cores.saved = check_cores.draft;
    crate::io_ports::cores::use_check_cores(check_cores.saved);
    app.commit_agent_connections_pref();
    // #629 — the three Symbol Editor settings commit here like every
    // other appearance draft, instead of writing themselves to disk the
    // moment the picker moved.
    app.ui_state.symbol_grid_size_mm = app.ui_state.preferences_draft_symbol_grid_size_mm;
    app.ui_state.commit_fast_grid_drafts();
    app.ui_state.symbol_grid_style = app.ui_state.preferences_draft_symbol_grid_style;
    app.ui_state.symbol_pin_selection = app.ui_state.preferences_draft_symbol_pin_selection;
    app.ui_state.zoom_step_percent = app.ui_state.preferences_draft_zoom_step_percent;
    // Takes effect on every open window at once: the daemon's
    // `scale_factor` hook reads this field (#1228).
    let previous_ui_scale = app.ui_state.ui_scale;
    app.ui_state.ui_scale = crate::ui_scale::committed_scale(
        app.ui_state.ui_scale,
        app.ui_state.preferences_draft_ui_scale_percent,
    );
    let ui_scale_changed = app.ui_state.ui_scale != previous_ui_scale;
    // #4084: the previewed text size becomes the committed one.
    app.ui_state.text_size_px = app.ui_state.preferences_draft_text_size_px;
    app.ui_state.sync_text_scale();
    // The menu row is measured per interface scale (#4039).
    app.ui_state.refresh_menu_row_width();
    // The live-preview already pushed the draft into the widget;
    // re-assert it so the saved and effective flags can't diverge.
    app.set_pcb_gpu_render(app.ui_state.pcb_gpu_render);
    app.sync_theme();
    app.document_view.panel_ctx.ui_font_name = app.ui_state.ui_font_name.clone();
    // #1351 — every write is a background task, collected in `writes`
    // and never run inline in `update`. Each keeps its per-key ticket,
    // so a later toggle of the same key still wins over this Save.
    let mut writes: Vec<Task<Message>> = Vec::new();
    // #629 — re-assert the symbol grid style from the committed value so
    // the saved and effective styles cannot diverge (same rule as the
    // PCB GPU flag above).
    app.document_view.panel_ctx.symbol_grid_style = app.ui_state.symbol_grid_style;
    app.commit_component_class_drafts();
    // Everything committed above is in `ui_state` now: queue its writes,
    // and hand new libraries the same values so none of them reads
    // `prefs.json` while those writes are in flight.
    writes.extend(app.committed_pref_writes());
    // #2274: the agent permission mode of the project the page showed.
    writes.extend(app.commit_agent_mode_draft());
    // #2977: Notebook ▸ Python cells, written when it changed.
    writes.push(app.commit_notebook_cells_prefs());
    app.library.new_library_defaults = crate::library::NewLibraryDefaults {
        grid_size_mm: app.ui_state.symbol_grid_size_mm,
        pin_selection: app.ui_state.symbol_pin_selection,
        component_classes: app.ui_state.component_classes.clone(),
    };
    // Mockup row 144a — the drafted language: every window redraws in it from the
    // next frame, no restart. Its write is one more background task.
    // Before the keymap below, which compiles its labels in it.
    writes.push(app.set_language(app.ui_state.preferences_pages.draft_language.clone()));
    // A keymap write in flight reads as saving, not unsaved, and settles
    // the page when its result arrives (#2969).
    match app.commit_keymap_draft() {
        KeymapCommit::Unchanged => {}
        KeymapCommit::Writing(write) => writes.push(write),
        KeymapCommit::Refused => {
            // The prefs writes above are already started, so this early
            // return still has to report a file that broke since the
            // dialog opened (#602).
            app.recompute_preferences_dirty();
            return app.save_follow_up(writes, ui_scale_changed);
        }
    }
    // Every prefs write in this arm has been started, and
    // `save_follow_up` asks the file whether they landed once they all
    // finish (#602, #1351). It is the only probe on the path a user takes
    // when they break `prefs.json` beside the running app with
    // Preferences open: the open handler early-returns then.
    //
    // Limit: the dialog reports "Saved" from the committed model, before
    // the background writes finish. A write that fails (full disk) is
    // logged and shown in the Messages panel when it completes, and a
    // file broken beyond use raises the banner through the probe.
    app.ui_state.preferences_dirty = false;
    app.ui_state.preferences_pages.dirty_pages.clear();
    app.save_follow_up(writes, ui_scale_changed)
}

fn commit_component_class_drafts(app: &mut Signex) {
    app.ui_state.component_classes =
        crate::preferences::saved_classes(&app.ui_state.preferences_draft_component_classes);
    app.ui_state.preferences_draft_component_classes = app.ui_state.component_classes.clone();
    app.document_view.panel_ctx.component_classes = app.ui_state.component_classes.clone();
    // A saved row is no longer the added one: its key stops following
    // its label, and the dedupe above may have moved it (mockup row 150).
    app.ui_state.preferences_pages.classes_view.new_row = None;
}
