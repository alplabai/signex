pub mod active_bar;
pub(crate) mod annotations;
pub mod autosave;
mod autosave_filing;
#[cfg(test)]
mod autosave_install_tests;
#[cfg(test)]
mod autosave_lease_tests;
pub mod autosave_pcb;
pub mod autosave_primitives;
pub mod autosave_project;
#[cfg(test)]
mod autosave_project_font_tests;
#[cfg(test)]
mod autosave_project_tests;
pub mod autosave_recovery;
#[cfg(test)]
mod autosave_repair_tests;
pub mod autosave_row;
#[cfg(test)]
mod autosave_slice_docs_tests;
pub(crate) mod board_3d;
#[cfg(test)]
pub(crate) mod board_3d_model_tests;
mod board_3d_screenshot;
#[cfg(test)]
mod board_font_wait_tests;
mod board_glyphs;
pub(crate) mod board_net_classes;
mod board_sketch;
mod board_sketch_refusal;
pub mod canvas;
pub mod clipboard_workflows;
pub(crate) mod command_log;
mod component_history;
mod cross_probe;
#[cfg(test)]
mod detached_confirm_tests;
#[cfg(test)]
mod detached_library_tests;
pub mod detached_modals;
#[cfg(test)]
mod detached_new_project_tests;
#[cfg(test)]
mod detached_wrap_tests;
mod dialog_window;
pub mod dock;
pub mod document_files;
mod document_identity;
pub(crate) mod document_pane_actions;
#[cfg(test)]
mod document_pane_actions_tests;
pub(crate) mod document_panes;
#[cfg(test)]
pub(crate) mod document_panes_tests;
pub mod document_tabs;
#[cfg(test)]
mod document_tabs_tests;
mod document_tiling;
pub mod drawing_order;
pub(crate) mod dxf_text;
pub mod editing_commands;
pub mod erc;
pub mod find_replace;
pub mod find_similar;
#[cfg(test)]
mod footprint_canvas_click;
mod footprint_layer_notice;
#[cfg(test)]
mod footprint_select_all_tests;
pub(crate) mod grid_snap_popover;
#[cfg(feature = "input-bench")]
mod input_bench;
mod intro_wrap;
pub(in crate::app) mod keymap_mod_prompt;
pub(crate) mod length_matching;
pub mod library_drift;
pub mod library_footprint_choice;
pub mod library_place;
pub mod library_symbol_choice;
#[cfg(test)]
mod mechanical_pairs_tests;
pub mod menu;
pub mod missing_fonts;
mod mixed_versions;
pub(crate) mod modal_sizing;
pub mod native_menu;
pub mod net_nav;
mod object_list;
mod object_list_edit;
mod pan_zoom_bench;
pub(crate) mod pane_views;
#[cfg(test)]
mod pane_views_tests;
mod parameter_closed_sheets;
pub mod parameter_manager;
mod parameter_rename;
pub mod paste;
mod pcb_board_job;
#[cfg(test)]
mod pcb_board_job_drop_tests;
#[cfg(test)]
mod pcb_board_job_failure_tests;
#[cfg(test)]
mod pcb_board_job_panel_tests;
#[cfg(test)]
mod pcb_board_job_tab_tests;
#[cfg(test)]
pub(crate) mod pcb_board_job_tests;
pub mod pcb_drc;
pub(crate) mod pcb_drc_bodies;
mod pcb_drc_check;
#[cfg(test)]
mod pcb_drc_courtyard_tests;
#[cfg(test)]
mod pcb_drc_edge_gap_tests;
#[cfg(test)]
mod pcb_drc_filter_command_tests;
pub(crate) mod pcb_drc_fix;
#[cfg(test)]
mod pcb_drc_length_tests;
#[cfg(test)]
mod pcb_drc_note_parity_tests;
mod pcb_drc_results;
#[cfg(test)]
mod pcb_drc_results_tests;
#[cfg(test)]
mod pcb_drc_room_tests;
pub(crate) mod pcb_drc_run;
#[cfg(test)]
mod pcb_drc_run_tests;
#[cfg(test)]
mod pcb_drc_status_edit_tests;
#[cfg(test)]
pub(crate) mod pcb_drc_status_tests;
#[cfg(test)]
mod pcb_drc_waiver_command_tests;
pub(crate) mod pcb_dxf_import;
pub(crate) mod pcb_dxf_sketch;
pub(crate) use pcb_drc_check::DRC_CHECK;
pub(crate) use pcb_drc_check::DrcRunOutput;
pub(crate) use pcb_drc_check::LOOSE_BOARD_WARNING;
pub(crate) use pcb_drc_check::last_drc_status;
#[cfg(test)]
mod held_rotate_window_tests;
mod home_view;
#[cfg(test)]
mod home_view_tests;
mod pcb_align;
mod pcb_board_options;
mod pcb_board_panel;
#[cfg(test)]
mod pcb_board_store_tests;
mod pcb_clipboard;
#[cfg(test)]
mod pcb_clipboard_footprint_layer_tests;
#[cfg(test)]
mod pcb_clipboard_kinds_tests;
#[cfg(test)]
mod pcb_clipboard_tests;
pub(crate) mod pcb_component;
#[cfg(test)]
mod pcb_drag_first_step_tests;
#[cfg(test)]
mod pcb_drc_tests;
mod pcb_edit;
#[cfg(test)]
mod pcb_edit_tests;
mod pcb_filter_presets;
mod pcb_footprint_place;
pub(crate) mod pcb_footprint_text;
pub(crate) mod pcb_item_edits;
mod pcb_item_move;
#[cfg(test)]
mod pcb_item_move_tests;
pub(crate) mod pcb_layer_stack;
pub(crate) mod pcb_layer_strip;
mod pcb_layers_panel;
mod pcb_move_refusal;
mod pcb_net_focus;
#[cfg(test)]
mod pcb_net_focus_tests;
#[cfg(test)]
mod pcb_net_focus_window_tests;
mod pcb_nets_panel;
#[cfg(test)]
mod pcb_nets_panel_tests;
#[cfg(test)]
mod pcb_one_grid_tests;
mod pcb_origin;
#[cfg(test)]
mod pcb_origin_tests;
mod pcb_parking;
mod pcb_part_place;
#[cfg(test)]
mod pcb_pick_order_tests;
pub(crate) mod pcb_placement;
#[cfg(test)]
mod pcb_placement_tests;
#[cfg(test)]
mod pcb_placement_window_tests;
pub(crate) mod pcb_pour;
pub(crate) mod pcb_primitive;
pub(crate) mod pcb_query;
pub mod pcb_select;
#[cfg(test)]
mod pcb_select_tests;
#[cfg(test)]
mod pcb_snap_options_tests;
mod pcb_text_move;
#[cfg(test)]
mod pcb_text_pick_tests;
pub(crate) mod pcb_tool;
pub(crate) mod pcb_tune;
#[cfg(test)]
mod pcb_tune_operand_tests;
#[cfg(test)]
mod pcb_tune_selection_tests;
#[cfg(test)]
mod pcb_tune_tests;
#[cfg(test)]
mod pcb_unselected_drag_tests;
mod pcb_via_move;
#[cfg(test)]
mod pcb_via_move_tests;
pub mod pcb_view;
mod pcb_view_persist;
pub mod pcb_view_rotation;
pub mod placed_part;
pub(crate) mod placement_extras;
pub mod placement_session;
mod polygon_manager;
pub mod preferences;
pub mod project_case;
mod project_fs;
mod repeat_placement;
mod requirements_check;
pub(crate) use requirements_check::REQUIREMENTS_CHECK;
pub(crate) use requirements_check::board_path as project_board_path;
pub(crate) use requirements_check::bom::{BomInputs, project_boms};
#[cfg(test)]
mod pipeline_check_tests;
mod schematic_gpu;
#[cfg(test)]
mod schematic_gpu_tests;
#[cfg(test)]
mod selection_hit_tests;
mod selection_targets;
pub mod selection_transform;
pub mod selection_workflow;
pub mod window_controls;
pub mod window_geometry_events;
pub mod window_placement;
pub mod window_tiling;
pub(crate) mod workspace_layouts;
#[cfg(test)]
mod workspace_layouts_undo_tests;
mod workspace_snapshot;
#[cfg(test)]
mod workspace_snapshot_tests;
