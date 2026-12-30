//! The commands that need a window (#2170, epic #2326): the ones that belong
//! to the window alone, and the ones that run from operands but change only
//! what a window shows. `CommandMetadata::window_only_refusal` reads both.

use super::CommandMetadata;

/// The commands of the window alone, one list per area: each only changes
/// what the window shows, or opens a tool or dialog whose edit has its own
/// command (docs/architecture/adr-0006-command-inventory.md, question 2).
/// None runs from operands.
pub const GUI_ONLY: &[&[&str]] = &[
    BOARD, CHECKLIST, CLIPBOARD, DOCUMENTS, DRAWING, DRC, ERC, GRID, HIERARCHY, HISTORY, LAYERS,
    LIBRARY, NETS, NOTEBOOK, PCB_SYNC, PLACEMENT, PROPERTIES, SEARCH, SELECTION, TOOL, TRANSFORM,
    VIEW, WIRING, WORKSPACE,
];

/// The commands that run from operands and change only what a window shows,
/// one list per area. A caller with no window is refused. One attached to a
/// window runs those that name a document or lay the window out; the agent
/// channel refuses the rest, so only a person at the window runs them. A
/// window keeps the layer view and the dock layout in the person's
/// preferences; a run with no window keeps neither.
pub const SHOWN_IN_A_WINDOW: &[&[&str]] = &[
    SHOWN_GERBER,
    SHOWN_LAYERS,
    SHOWN_NETS,
    SHOWN_NOTEBOOK,
    SHOWN_WORKSPACE,
];

impl CommandMetadata {
    /// Does the command belong to the window alone? A built-in one says so in
    /// [`GUI_ONLY`] or, while its edit has no command, by its flag; an
    /// extension's by its flag.
    pub fn is_gui_only(&self) -> bool {
        self.flags.gui_only || lists(GUI_ONLY, self.id)
    }

    /// Does the command run from operands, but only to change what a window
    /// shows ([`SHOWN_IN_A_WINDOW`])?
    pub fn is_shown_in_a_window(&self) -> bool {
        lists(SHOWN_IN_A_WINDOW, self.id)
    }
}

fn lists(areas: &[&[&str]], id: &str) -> bool {
    areas.iter().any(|area| area.contains(&id))
}

const BOARD: &[&str] = &[
    "place_board_slice_pour",
    "polygon_manager",
    "set_board_origin",
    "snap_board_origin_to_corner",
];

const CHECKLIST: &[&str] = &["open_design_checklist"];

const CLIPBOARD: &[&str] = &["paste_array", "rubber_stamp_copy"];

const DOCUMENTS: &[&str] = &[
    "board_print",
    "export_net_lengths_csv",
    "new_pcb_with_different_setup",
    "open_project_options",
    "print",
    "report_manager_bom",
];

const DRAWING: &[&str] = &[
    "draw_arc",
    "draw_bezier",
    "draw_full_circle",
    "draw_polygon",
    "place_board_arc",
    "place_board_circle",
    "place_board_dimension",
    "place_board_dimension_angular",
    "place_board_dimension_baseline",
    "place_board_dimension_center_mark",
    "place_board_dimension_datum",
    "place_board_dimension_diameter",
    "place_board_dimension_horizontal",
    "place_board_dimension_leader",
    "place_board_dimension_radial",
    "place_board_dimension_vertical",
    "place_board_graphic_arc",
    "place_board_line",
    "place_board_rectangle",
    "place_board_string",
    "place_board_text_frame",
    "place_table",
];

const DRC: &[&str] = &["open_drc_panel", "open_rules"];

const ERC: &[&str] = &["open_erc_dialog"];

const GRID: &[&str] = &[
    "cycle_board_snapping",
    "cycle_fast_grid",
    "cycle_snap_grid_backward",
    "cycle_snap_grid_forward",
    "fast_grid_1",
    "fast_grid_2",
    "next_grid",
    "open_grid_picker",
    "open_grid_properties",
    "previous_grid",
    "toggle_electrical_grid",
    "toggle_visible_grid",
];

const HISTORY: &[&str] = &["repeat_last_item"];

const HIERARCHY: &[&str] = &[
    "draw_hierarchical_sheet",
    "leave_sheet",
    "navigate_up_hierarchy",
    "next_sheet",
    "open_child_sheet",
    "previous_sheet",
    "sheet_navigation_back",
    "sheet_navigation_forward",
];

const LAYERS: &[&str] = &[
    "board_layer_stack",
    "edit_layer_color",
    "next_layer",
    "next_signal_layer",
    "prev_layer",
    "show_all_layers",
    "toggle_layer_numbers",
    "toggle_layer_visibility",
    "toggle_layers_panel",
    "toggle_ratsnest",
    "toggle_single_layer_mode",
];

const LIBRARY: &[&str] = &[
    "edit_library_symbol",
    "edit_selected_symbol_in_symbol_editor",
    "footprint_mode_pads",
    "footprint_mode_sketch",
    "footprint_mode_view_3d",
    "footprint_recompute_courtyard_outline",
    "open_components_panel",
    "open_library_browser",
];

const NETS: &[&str] = &[
    "clear_net_highlighting",
    "go_to_net_partner",
    "highlight_net_under_cursor",
    "highlight_related_net_objects",
    "next_highlighted_net_item",
    "open_compiled_design",
    "open_diff_pair_classes",
    "open_harness_definitions",
    "open_net_classes",
    "open_net_classes_panel",
    "open_net_color_palette",
    "open_net_inspector",
    "previous_highlighted_net_item",
];

const NOTEBOOK: &[&str] = &["open_design_notebook", "toggle_notebook_badges"];

const PCB_SYNC: &[&str] = &["assign_footprints", "compare_board_with_schematic"];

const PLACEMENT: &[&str] = &[
    "place_board_pad",
    "place_note",
    "place_reuse_block",
    "place_symbol",
    "place_text_frame",
];

const PROPERTIES: &[&str] = &[
    "edit_footprint_field",
    "edit_object_properties",
    "edit_reference_designator",
    "edit_selected_object_properties",
    "edit_text_in_place",
    "edit_value",
    "open_datasheet",
    "open_parameter_manager",
];

const SEARCH: &[&str] = &[
    "find",
    "find_next",
    "find_previous",
    "find_text",
    "toggle_search_panel",
];

const SELECTION: &[&str] = &[
    "cross_probe",
    "cycle_selection_mode",
    "find_similar_objects",
    "lasso_select",
    "open_selection_filter",
    "select_connection",
    "select_expand_connection",
    "select_node_or_connection_item",
    "toggle_cross_select_mode",
    "toggle_selection",
    "tool_select",
];

const TOOL: &[&str] = &[
    "cancel_current_tool",
    "cycle_wire_bus_graphic_mode",
    "cycle_wiring_mode",
    "placement_properties",
    "switch_segment_posture",
    "undo_last_segment",
];

const TRANSFORM: &[&str] = &[
    "drag",
    "drag_keep_connections",
    "drag_selection",
    "move_object",
    "move_selection",
    "move_selection_xy",
];

const VIEW: &[&str] = &[
    "center_on_cursor",
    "center_view_at_cursor",
    "copy_board_3d_screenshot",
    "cycle_board_3d_lighting",
    "cycle_unit",
    "flip_board_3d",
    "flip_board_view",
    "home_view",
    "measure_distance",
    "refresh_view",
    "reset_local_coordinates",
    "show_all_design_objects",
    "toggle_auto_focus",
    "toggle_origin_marker",
    "view_board_3d",
    "view_board_3d_angled",
    "view_board_3d_bottom",
    "view_board_3d_left",
    "view_board_3d_right",
    "view_rotate_180",
    "view_rotate_ccw",
    "view_rotate_reset",
    "zoom_in_at_cursor",
    "zoom_out_at_cursor",
    "zoom_to_all_objects",
    "zoom_to_fit",
    "zoom_to_selection_area",
];

const WIRING: &[&str] = &[
    "break_wire",
    "cycle_arc_mode",
    "cycle_route_mode",
    "place_bus_entry",
    "place_harness_connector",
    "place_harness_entry",
    "place_off_sheet_connector",
    "place_port",
    "place_signal_harness",
    "place_wire_to_bus_entry",
    "toggle_route_clearance",
    "toggle_route_length_gauge",
];

const WORKSPACE: &[&str] = &[
    "apply_layout_board",
    "apply_layout_notebook",
    "apply_layout_review",
    "apply_layout_schematic",
    "close_pane",
    "equalize_panes",
    "keep_workspace_snapshot",
    "leave_full_window_surface",
    "manage_workspace_layouts",
    "move_tab_to_other_pane",
    "next_document_tab",
    "open_annotations_panel",
    "open_command_palette",
    "open_preferences",
    "open_schematic_preferences",
    "open_second_view",
    "previous_document_tab",
    "reset_workspace_layout",
    "restore_workspace_snapshot",
    "save_workspace_layout",
    "show_current_command_hotkeys",
    "show_current_command_shortcuts",
    "split_pane_down",
    "split_pane_right",
    "sync_pane_zoom",
    "tile_windows_grid",
    "tile_windows_horizontally",
    "tile_windows_vertically",
    "toggle_floating_panels",
    "toggle_properties_panel",
    "toggle_schematic_filter_panel",
    "toggle_schematic_list_panel",
    "untile_documents",
];

/// The viewer's other commands are not here: they answer with what the
/// package holds (docs/GERBER_VIEWER.md, "Setting the view by id").
const SHOWN_GERBER: &[&str] = &["show_gerber_open_menu"];

/// `select_board_net` is not here: a later command acts on the selection.
const SHOWN_NETS: &[&str] = &["highlight_board_net"];

/// The commands that show or hide a layer or a kind of object are not here:
/// Select All leaves out what the view hides, with a window or without.
const SHOWN_LAYERS: &[&str] = &[
    "highlight_layer",
    "set_object_transparency",
    "show_used_layers_only",
];

const SHOWN_NOTEBOOK: &[&str] = &["notebook_view"];

const SHOWN_WORKSPACE: &[&str] = &["set_dock_panel"];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::catalog::{HeadlessUse, metadata_for_str};

    /// An id is in one list once, is a catalog row, is refused without a
    /// window, and leans on the table alone: its flag is gone.
    #[test]
    fn each_id_is_listed_once_and_needs_no_flag() {
        let mut seen = BTreeSet::new();
        for id in GUI_ONLY.iter().chain(SHOWN_IN_A_WINDOW).copied().flatten() {
            assert!(seen.insert(id), "{id} is listed twice");
            let row = metadata_for_str(id).unwrap_or_else(|| panic!("{id} is not in the catalog"));
            assert!(!row.flags.gui_only, "{id} still has the flag");
            assert_eq!(row.headless_use(), Some(HeadlessUse::WindowOnly), "{id}");
        }
    }

    #[test]
    fn a_command_of_the_window_alone_has_no_operands_and_a_shown_one_has() {
        let declares = |id: &str| metadata_for_str(id).is_some_and(|row| !row.operands.is_empty());
        for id in GUI_ONLY.iter().copied().flatten() {
            assert!(!declares(id), "{id}");
        }
        for id in SHOWN_IN_A_WINDOW.iter().copied().flatten() {
            assert!(declares(id), "{id}");
        }
    }
}
