//! Restore defaults (#2627): set one Preferences page's draft to the values
//! a fresh install starts with. Only the draft changes, so Apply or OK
//! saves the reset and Cancel discards it, as with any other draft edit.
//!
//! A default is what the page's `prefs.json` reader returns with no file
//! (`None`), so the reset and a fresh install cannot drift apart.

use crate::app::Signex;
use crate::preferences::PrefNav;

impl Signex {
    /// Set `page`'s draft to its defaults, keep the live previews in step
    /// and recompute the unsaved-changes dot. Other pages' drafts are left
    /// as they are. A page without Restore defaults is left alone.
    pub(super) fn restore_preferences_page_defaults(&mut self, page: PrefNav) {
        restore_preferences_page_defaults(self, page)
    }

    /// System ▸ Appearance. The theme, the grid styles and the PCB GPU
    /// render preview live, so the canvases are brought in line with the
    /// reset draft as the draft messages do.
    fn restore_appearance_defaults(&mut self) {
        restore_appearance_defaults(self)
    }

    /// Schematic ▸ Editing, the fast grids included.
    fn restore_editing_defaults(&mut self) {
        restore_editing_defaults(self)
    }
}

fn restore_preferences_page_defaults(app: &mut Signex, page: PrefNav) {
    if !page.restores_defaults() {
        tracing::error!(
            target: "signex::prefs",
            "Restore defaults reached a page that has none: {page:?}"
        );
        return;
    }
    match page {
        PrefNav::Appearance => app.restore_appearance_defaults(),
        PrefNav::Language => {
            app.ui_state.preferences_pages.draft_language =
                crate::fonts::read_language_pref_from(None);
            app.refresh_language_preview();
        }
        PrefNav::General => {
            let ui = &mut app.ui_state;
            ui.preferences_draft_autosave_enabled =
                crate::fonts::read_autosave_enabled_pref_from(None);
            ui.preferences_draft_agent_connections_enabled =
                crate::fonts::read_agent_connections_pref_from(None);
            ui.preferences_pages.check_cores.draft = crate::fonts::read_check_cores_pref_from(None);
        }
        PrefNav::Annotation => {
            app.ui_state.preferences_draft_annotate_undo =
                crate::fonts::read_annotate_undo_pref_from(None);
        }
        PrefNav::Editing => app.restore_editing_defaults(),
        PrefNav::SchematicDisplay => {
            let ui = &mut app.ui_state;
            ui.preferences_draft_symbol_body_fill =
                crate::symbol_fill_prefs::SymbolBodyFill::from_prefs(None);
            ui.preferences_body_fill_palette_open = false;
            ui.preferences_body_fill_picker_open = false;
            ui.preferences_draft_cross_out_not_fitted =
                crate::fonts::read_cross_out_not_fitted_pref_from(None);
        }
        PrefNav::PcbDefaults => {
            *app.ui_state.preferences_pcb_defaults =
                crate::pcb_defaults_prefs::PcbDefaultsDraft::of(
                    &crate::pcb_defaults_prefs::from_prefs(None),
                );
        }
        PrefNav::PcbDisplay => {
            app.ui_state.preferences_draft_pcb_dim_others_percent =
                crate::fonts::read_pcb_dim_others_pref_from(None);
            app.ui_state.preferences_draft_pcb_ratsnest_tenth_px =
                crate::fonts::read_pcb_ratsnest_width_pref_from(None);
            app.sync_pcb_canvas_from_visible_board();
        }
        PrefNav::ComponentClasses => {
            app.ui_state.preferences_draft_component_classes =
                crate::fonts::read_component_classes_pref_from(None);
        }
        PrefNav::Notebook => {
            app.ui_state.notebook_tabs.cells.draft =
                crate::app::notebook_cells::CellPrefsDraft::default();
        }
        PrefNav::Keyboard
        | PrefNav::RuleProfiles
        | PrefNav::LibraryDistributors
        | PrefNav::Extension(_) => {}
    }
    app.recompute_preferences_dirty();
}

fn restore_appearance_defaults(app: &mut Signex) {
    use crate::fonts as f;
    let ui = &mut app.ui_state;
    ui.preferences_draft_theme = f::read_theme_pref_from(None);
    ui.preferences_draft_font = f::read_ui_font_pref_from(None);
    ui.preferences_draft_grid_style = f::read_grid_style_pref_from(None);
    ui.preferences_draft_symbol_grid_style = f::read_symbol_grid_style_pref_from(None);
    ui.preferences_draft_symbol_grid_size_mm = f::read_symbol_grid_size_mm_pref_from(None);
    ui.preferences_draft_symbol_pin_selection = f::read_symbol_pin_selection_pref_from(None);
    ui.preferences_draft_pcb_gpu_render = f::read_pcb_gpu_render_pref_from(None);
    // Only where its row shows, or the page would change unseen (#199).
    if ui.schematic_gpu.is_offered() {
        ui.schematic_gpu.draft = f::read_hardware_acceleration_pref_from(None);
    }
    ui.preferences_draft_antialiasing = f::read_antialiasing_pref_from(None);
    ui.preferences_draft_ui_scale_percent =
        crate::ui_scale::scale_to_percent(crate::ui_scale::parse_ui_scale(None).scale);
    // `parse_ui_scale(None)` is the reader's no-file answer, as for the
    // rest; `read_ui_scale_pref_from` only adds a log line on top.
    ui.preferences_draft_text_size_px = crate::text_size::parse_text_size(None).px;
    ui.sync_text_scale();
    ui.preferences_draft_wheel_mode = f::read_wheel_mode_pref_from(None);
    ui.preferences_draft_layer_switcher = f::read_layer_switcher_pref_from(None);
    ui.preferences_draft_selected_segment = f::read_selected_segment_pref_from(None);
    ui.preferences_draft_active_bar_size = f::read_active_bar_size_pref_from(None);
    ui.preferences_draft_trackpad_pan = f::read_trackpad_pan_pref_from(None);
    ui.preferences_draft_zoom_step_percent = f::read_zoom_step_percent_pref_from(None);
    ui.preferences_draft_window_controls_placement =
        f::read_window_controls_placement_pref_from(None);
    ui.preferences_draft_remember_window_geometry =
        f::read_remember_window_geometry_pref_from(None);

    app.set_pcb_gpu_render(app.ui_state.preferences_draft_pcb_gpu_render);
    app.document_view.panel_ctx.symbol_grid_style =
        app.ui_state.preferences_draft_symbol_grid_style;
    // Recolours every canvas from the draft theme and drops the
    // background caches, which also repaints the grid style.
    app.sync_theme();
}

fn restore_editing_defaults(app: &mut Signex) {
    use crate::fonts as f;
    let ui = &mut app.ui_state;
    ui.preferences_draft_move_keeps_wires = f::read_move_keeps_wires_pref_from(None);
    ui.preferences_draft_drag_direction_select = f::read_drag_direction_select_pref_from(None);
    ui.preferences_draft_net_hover_enabled = f::read_net_hover_pref_from(None);
    ui.preferences_draft_edge_pan = f::read_edge_pan_pref_from(None);
    ui.preferences_draft_increment_step = f::read_increment_step_pref_from(None);
    ui.preferences_draft_paste_designators = f::read_paste_designators_pref_from(None);
    ui.restore_fast_grid_draft_defaults();
}
