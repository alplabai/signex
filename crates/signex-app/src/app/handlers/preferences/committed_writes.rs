//! The `prefs.json` writes a committed Save Preferences hands to background
//! workers (#1351).

use iced::Task;

use super::super::super::*;

impl Signex {
    /// One background write per preference the Save arm commits, each
    /// snapshotting its value from `ui_state`, or from the core settings for
    /// the four values they hold (#4201), now, at dispatch time. Call after
    /// the draft has been committed there.
    pub(in crate::app::handlers) fn committed_pref_writes(&self) -> Vec<Task<Message>> {
        let ui = &self.ui_state;
        let core = &self.document_state.settings;
        let font = ui.ui_font_name.clone();
        let classes = ui.component_classes.clone();
        let drag_direction = ui.drag_direction_select;
        let net_hover = ui.net_hover_enabled;
        let edge_pan = ui.edge_pan;
        let body_fill = ui.symbol_body_fill;
        let cross_out_not_fitted = core.cross_out_not_fitted;
        let pcb_defaults = core.pcb_dimension_defaults.clone();
        let pcb_dim_others = ui.pcb_dim_others_percent;
        let ratsnest_tenth_px = ui.pcb_ratsnest_tenth_px;
        let (trackpad_pan, remember_geometry) = (ui.trackpad_pan, ui.remember_window_geometry);
        let wheel_mode = ui.wheel_mode;
        let layer_switcher = ui.layer_switcher;
        let selected_segment = ui.selected_segment;
        let active_bar_size = ui.active_bar_size;
        let (increment_step, paste_designators) = (ui.increment_step, core.paste_designators);
        let antialiasing = ui.antialiasing;
        let fast_grids = ui.fast_grids_mm;
        let agent_connections = ui.agent_connections_enabled;
        let check_cores = ui.preferences_pages.check_cores.saved;
        let (grid_style, annotate_undo, keeps_wires, placement, autosave, gpu, theme) = (
            ui.grid_style,
            core.annotate_undo,
            ui.move_keeps_wires,
            ui.window_controls_placement,
            ui.autosave_enabled,
            ui.pcb_gpu_render,
            ui.theme_id,
        );
        let (sym_size, sym_style, sym_pins, zoom, scale) = (
            ui.symbol_grid_size_mm,
            ui.symbol_grid_style,
            ui.symbol_pin_selection,
            ui.zoom_step_percent,
            ui.ui_scale,
        );
        let text_size_px = ui.text_size_px;
        fn write(key: &'static str, job: impl FnOnce() + Send + 'static) -> Task<Message> {
            crate::fonts::background_pref_write(key, job)
        }
        let mut writes = vec![
            write("ui_font", move || crate::fonts::write_ui_font_pref(&font)),
            write("grid_style", move || {
                crate::fonts::write_grid_style_pref(grid_style)
            }),
            write("annotate_undo", move || {
                crate::fonts::write_annotate_undo_pref(annotate_undo)
            }),
            write("move_keeps_wires", move || {
                crate::fonts::write_move_keeps_wires_pref(keeps_wires)
            }),
            write("net_hover_enabled", move || {
                crate::fonts::write_net_hover_pref(net_hover)
            }),
            write("edge_pan_enabled", move || {
                crate::fonts::write_edge_pan_pref(edge_pan)
            }),
            write(crate::symbol_fill_prefs::ENABLED_KEY, move || {
                crate::fonts::write_symbol_body_fill_pref(body_fill)
            }),
            write(crate::fonts::CROSS_OUT_NOT_FITTED_KEY, move || {
                crate::fonts::write_cross_out_not_fitted_pref(cross_out_not_fitted)
            }),
            write(crate::pcb_defaults_prefs::KEY, move || {
                crate::fonts::write_pcb_dimension_defaults_pref(&pcb_defaults)
            }),
            write(crate::fonts::PCB_DIM_OTHERS_KEY, move || {
                crate::fonts::write_pcb_dim_others_pref(pcb_dim_others)
            }),
            write(crate::fonts::PCB_RATSNEST_WIDTH_KEY, move || {
                crate::fonts::write_pcb_ratsnest_width_pref(ratsnest_tenth_px)
            }),
            write("trackpad_pan", move || {
                crate::fonts::write_trackpad_pan_pref(trackpad_pan)
            }),
            write("mouse_wheel", move || {
                crate::fonts::write_wheel_mode_pref(wheel_mode)
            }),
            write("pcb_layer_switcher", move || {
                crate::fonts::write_layer_switcher_pref(layer_switcher)
            }),
            write("selected_segment", move || {
                crate::fonts::write_selected_segment_pref(selected_segment)
            }),
            write("active_bar_size", move || {
                crate::fonts::write_active_bar_size_pref(active_bar_size)
            }),
            write("remember_window_geometry", move || {
                crate::fonts::write_remember_window_geometry_pref(remember_geometry)
            }),
            write("drag_direction_select", move || {
                crate::fonts::write_drag_direction_select_pref(drag_direction)
            }),
            write("increment_step", move || {
                crate::fonts::write_increment_step_pref(increment_step)
            }),
            write("paste_designators", move || {
                crate::fonts::write_paste_designators_pref(paste_designators)
            }),
            write("window_controls_placement", move || {
                crate::fonts::write_window_controls_placement_pref(placement)
            }),
            write("autosave_enabled", move || {
                crate::fonts::write_autosave_enabled_pref(autosave)
            }),
            write(crate::fonts::CHECK_CORES_KEY, move || {
                crate::fonts::write_check_cores_pref(check_cores)
            }),
            write("agent_connections_enabled", move || {
                crate::fonts::write_agent_connections_pref(agent_connections)
            }),
            write("antialiasing", move || {
                crate::fonts::write_antialiasing_pref(antialiasing)
            }),
            write("pcb_gpu_render", move || {
                crate::fonts::write_pcb_gpu_render_pref(gpu)
            }),
            write("theme", move || crate::fonts::write_theme_pref(theme)),
            write("symbol_grid_size_mm", move || {
                crate::fonts::write_symbol_grid_size_mm_pref(sym_size)
            }),
            write("fast_grids_mm", move || {
                crate::fonts::write_fast_grids_mm_pref(fast_grids)
            }),
            write("symbol_grid_style", move || {
                crate::fonts::write_symbol_grid_style_pref(sym_style)
            }),
            write("symbol_pin_selection", move || {
                crate::fonts::write_symbol_pin_selection_pref(sym_pins)
            }),
            write("zoom_step_percent", move || {
                crate::fonts::write_zoom_step_percent_pref(zoom)
            }),
            write("ui_scale", move || crate::fonts::write_ui_scale_pref(scale)),
            write(crate::fonts::TEXT_SIZE_KEY, move || {
                crate::fonts::write_text_size_pref(text_size_px)
            }),
            write("component_classes", move || {
                crate::fonts::write_component_classes_pref(&classes)
            }),
        ];
        // Only where its row shows: a build that does not offer it writes no
        // value for it (#199).
        if ui.schematic_gpu.is_offered() {
            let hardware_acceleration = ui.schematic_gpu.saved;
            writes.push(write(crate::fonts::HARDWARE_ACCELERATION_KEY, move || {
                crate::fonts::write_hardware_acceleration_pref(hardware_acceleration)
            }));
        }
        writes
    }
}
