//! Regression tests for v0.10–v0.12 walkthrough findings, split by
//! subsystem (see #432 — the flat 6,475-line file grew append-site
//! conflicts on every parallel branch and had no answer to "where does
//! my test go").
//!
//! These exercise dispatchers without spinning up the iced runtime —
//! `Signex::new()` constructs the app, the test populates state
//! directly via the `pub` fields on `DocumentState` / `UiState`, then
//! `Signex::update(Message::*)` routes through the same handler the
//! UI would. State changes (file system effects, `dirty_paths`,
//! tree state, etc.) are observed afterwards.
//!
//! Closes the manual-walkthrough gap for items where the only
//! genuine UI dependency is the `rfd::AsyncFileDialog` picker — those
//! still need a human eye.
//!
//! One test binary: `signex-app` links `iced`/`wgpu`, so these stay
//! `mod`-included here rather than becoming separate
//! `tests/regression_*.rs` targets (each would be its own link step).
//! Each module below carries its own helpers and `use` lines — no
//! shared `support` module, since no helper is called from more than
//! one module (confirmed while doing the split).

// This integration-test binary discards fallible test-setup calls with
// `let _ = ...` routinely (not a production `Task` getting dropped — see
// GH #99 part 1 / crates/signex-app/src/lib.rs's crate-level suppression
// for the equivalent in-src-test-module allow). `[lints]` in Cargo.toml
// is package-scoped, not target-scoped, so each integration-test crate
// root needs its own allow.
#![expect(
    clippy::let_underscore_must_use,
    reason = "integration tests discard Results with `let _ = ...` routinely; this is test scaffolding, not a production `iced::Task` being dropped, and `[lints]` in Cargo.toml is package-scoped so each integration-test crate root needs its own"
)]

#[path = "support/drive.rs"]
mod drive;

#[path = "regression/shared_locks.rs"]
mod shared_locks;

#[path = "regression/close_support.rs"]
mod close_support;

#[path = "regression/settle_support.rs"]
mod settle_support;

#[path = "regression/menu_support.rs"]
mod menu_support;

#[path = "regression/delete_and_parent_refs_commit.rs"]
mod delete_and_parent_refs_commit;

#[path = "regression/pending_path_ops.rs"]
mod pending_path_ops;

#[path = "regression/sheet_entry_commits_project.rs"]
mod sheet_entry_commits_project;

#[path = "regression/replace_across_path_ops.rs"]
mod replace_across_path_ops;

#[path = "regression/project.rs"]
mod project;

#[path = "regression/bom_validation.rs"]
mod bom_validation;

#[path = "regression/pdf_page_setup.rs"]
mod pdf_page_setup;

#[path = "regression/paste_clipboard.rs"]
mod paste_clipboard;
#[path = "regression/paste_followups.rs"]
mod paste_followups;
#[path = "regression/paste_keep_if_free.rs"]
mod paste_keep_if_free;
#[path = "regression/paste_numbering_async.rs"]
mod paste_numbering_async;
#[path = "regression/paste_stamp_array.rs"]
mod paste_stamp_array;
#[path = "regression/paste_support.rs"]
mod paste_support;

#[path = "regression/paste_instance_entries.rs"]
mod paste_instance_entries;

#[path = "regression/annotate_undo_scope.rs"]
mod annotate_undo_scope;

#[path = "regression/prefs.rs"]
mod prefs;

#[path = "regression/gesture_prefs.rs"]
mod gesture_prefs;
#[path = "regression/net_nav.rs"]
mod net_nav;

// #1070 — the palette lists only commands that can act in the active editor.
#[path = "regression/palette_context_filter.rs"]
mod palette_context_filter;

// #2222 - the read-only design rule check, from the menu, palette and panel.
#[path = "regression/pcb_drc.rs"]
mod pcb_drc;

// #2192 - the PCB ratsnest reaches the canvas and a net can be hidden.
#[path = "regression/pcb_ratsnest.rs"]
mod pcb_ratsnest;

// #2223 - the board view: ratsnest, layer visibility, the active layer.
#[path = "regression/pcb_view.rs"]
mod pcb_view;

#[path = "regression/pcb_view_rotation.rs"]
mod pcb_view_rotation;

// #2390 - the board 3D view: the View row, the palette, the bar, pointer
// gestures and a click that selects in the flat view.
#[path = "regression/pcb_board_3d.rs"]
mod pcb_board_3d;

// #2622, mockup row 175 - the board 3D view's toolbar: Left and Right, Reset, Flip, Explode,
// lighting, screenshots, the unread toast; no undo step from any of them.
#[path = "regression/pcb_board_3d_toolbar.rs"]
mod pcb_board_3d_toolbar;

// #2240 / #2223 - the board menu's View group: Toggle Ratsnest.
#[path = "regression/pcb_board_menu_view.rs"]
mod pcb_board_menu_view;

// #2271 review - DRC pick and cross selection skip hidden layers; the
// Properties panel counts the active tab's board selection only.
#[path = "regression/pcb_hidden_layer_select.rs"]
mod pcb_hidden_layer_select;

// Decision 2 (2026-11-20) - board sketch targets Slot, Pour, Mechanical
// layer and Component anchor.
#[path = "regression/board_sketch_targets.rs"]
mod board_sketch_targets;

// #2234 - board sketch mode: entry points, commit, refused bake, Esc.
#[path = "regression/board_sketch.rs"]
mod board_sketch;

// #2271 review - a board sketch is applied before save, quit, close and
// undock, or they wait; Undo in the mode steps the sketch.
#[path = "regression/board_sketch_persist.rs"]
mod board_sketch_persist;

// #2331 review - a project's open board is its project's: Close Project
// applies or waits for its sketch, and its window asks for the project.
#[path = "regression/board_sketch_project.rs"]
mod board_sketch_project;

// #1245 - the Parameter Manager opens from a catalog command.
#[path = "regression/parameter_manager_open.rs"]
mod parameter_manager_open;

// #1783 - the Parameter Manager table's cell drafts and deletes.
#[path = "regression/parameter_manager_table.rs"]
mod parameter_manager_table;

// #1784 - Revert changes undoes the Parameter Manager session as one step.
#[path = "regression/parameter_manager_revert.rs"]
mod parameter_manager_revert;

#[path = "regression/preferences_dirty_guard.rs"]
mod preferences_dirty_guard;

#[path = "regression/detached_modal_os_close.rs"]
mod detached_modal_os_close;

#[path = "regression/diagnostics_routing.rs"]
mod diagnostics_routing;

#[path = "regression/autosave.rs"]
mod autosave;

#[path = "regression/pcb_canvas_select.rs"]
mod pcb_canvas_select;
#[path = "regression/pcb_carry_windows.rs"]
mod pcb_carry_windows;
#[path = "regression/pcb_placement.rs"]
mod pcb_placement;
// #2460 — the board counters of the status bar and their popovers.
#[path = "regression/pcb_status_counters.rs"]
mod pcb_status_counters;
// #2358 - press on an unselected footprint and drag: select and move.
#[path = "regression/pcb_drag_unselected.rs"]
mod pcb_drag_unselected;
// #2379: tracks and the ratsnest follow a dragged footprint's pads.
#[path = "regression/pcb_drag_follow.rs"]
mod pcb_drag_follow;
// #2364: a component placed from the Components panel onto a board.
#[path = "regression/board_part_place.rs"]
mod board_part_place;
// #2505: Place ▸ Component on a board opens the part picker.
#[path = "regression/board_place_component.rs"]
mod board_place_component;
// #1312 PR 1: board designators in Properties and Re-Annotate Board.
#[path = "regression/board_designators.rs"]
mod board_designators;
// #2388: File ▸ Fabrication Outputs and its dialog.
#[path = "regression/fab_outputs.rs"]
mod fab_outputs;
// Stock multi-pad lands placed on the top side, read back from the top
// copper Gerber: pin numbers run counter-clockwise seen from above.
#[path = "regression/stock_land_orientation.rs"]
mod stock_land_orientation;
// #4263: a placed pad keeps its footprint's mask and paste margins through
// saving and into the Gerbers.
#[path = "regression/footprint_margins.rs"]
mod footprint_margins;
// #2354: the board Component Properties view.
#[path = "regression/pcb_component_properties.rs"]
mod pcb_component_properties;
// #2366: swapping a placed component's footprint from the board.
#[path = "regression/pcb_footprint_swap.rs"]
mod pcb_footprint_swap;
// #2365, #2369: the Component view's stored settings, parameters and Comment.
#[path = "regression/pcb_component_settings.rs"]
mod pcb_component_settings;
// #2367, #2365: component identity from the schematic; Type and the BOM.
#[path = "regression/pcb_component_schematic.rs"]
mod pcb_component_schematic;
// #2355: the track, via and pad Properties panels.
#[path = "regression/board_primitive_properties.rs"]
mod board_primitive_properties;
// Mockup rows 96 and 97: via types, Override and the SMD pad's single
// copper row.
#[path = "regression/board_via_pad_panel.rs"]
mod board_via_pad_panel;
// #2373, #2393: free arcs, pads, strings and dimensions on a board.
#[path = "regression/board_free_primitives.rs"]
mod board_free_primitives;
// #2523: the track, arc and drawing panels' illustrations, Ends and arc
// Placement rows.
#[path = "regression/board_track_arc_graphic_panel.rs"]
mod board_track_arc_graphic_panel;
// #2523: a pour's Shelve and Repour, string quick rotation, dimension
// precision.
#[path = "regression/board_pour_text_dimension_panel.rs"]
mod board_pour_text_dimension_panel;
// #2868: a dimension's arrows, text, extension lines and number format in
// Properties, each one undo step and saved with the board.
#[path = "regression/board_dimension_settings.rs"]
mod board_dimension_settings;
// #2507: aligned, linear and radial dimensions; a radial one follows its
// arc in the same undo step.
#[path = "regression/board_dimension_kinds.rs"]
mod board_dimension_kinds;
// #2906: diameter, centre mark, angular, baseline, datum and leader
// dimensions placed, following what they measure, saved and read back.
#[path = "regression/board_dimension_kinds_2906.rs"]
mod board_dimension_kinds_2906;
// #3611: diameter and radial dimensions on a pad's rim and drill, following
// the footprint, saved and read back.
#[path = "regression/board_dimension_pads_3611.rs"]
mod board_dimension_pads_3611;
// #1312 PR 2: Back Annotate.
#[path = "regression/back_annotate.rs"]
mod back_annotate;
// #2462: Compare Board with Schematic.
#[path = "regression/compare_board.rs"]
mod compare_board;
// #2691: Compare Board with Schematic takes board changes into the schematic.
#[path = "regression/compare_board_take.rs"]
mod compare_board_take;

#[path = "regression/dock_layout_persist.rs"]
mod dock_layout_persist;

#[path = "regression/dock_side_width.rs"]
mod dock_side_width;

#[path = "regression/dock_tab_controls.rs"]
mod dock_tab_controls;

#[path = "regression/core_safety_net.rs"]
mod core_safety_net;

#[path = "regression/adapter_queries.rs"]
mod adapter_queries;

#[path = "regression/edit_tail_seam.rs"]
mod edit_tail_seam;
#[path = "regression/load_seam.rs"]
mod load_seam;

#[path = "regression/document_save_async.rs"]
mod document_save_async;
// #1826 / #1827 / #1828 — a save writes the file the document is.
#[path = "regression/external_save_target.rs"]
mod external_save_target;

#[path = "regression/quit_prompt_after_save.rs"]
mod quit_prompt_after_save;
// #859 — rename / History restore wait for an in-flight document write.
#[path = "regression/document_save_ordering.rs"]
mod document_save_ordering;
#[path = "regression/search_prefs_persist.rs"]
mod search_prefs_persist;

#[path = "regression/preferences_export_status.rs"]
mod preferences_export_status;

#[path = "regression/preferences_prefs_recovery.rs"]
mod preferences_prefs_recovery;
#[path = "regression/rule_profiles_ui.rs"]
mod rule_profiles_ui;

#[path = "regression/rule_profiles_page.rs"]
mod rule_profiles_page;

#[path = "regression/preferences_symbol_drafts.rs"]
mod preferences_symbol_drafts;

#[path = "regression/preferences_window_controls.rs"]
mod preferences_window_controls;

#[path = "regression/undo_marker_divergence.rs"]
mod undo_marker_divergence;

#[path = "regression/primitive_dirty_quit.rs"]
mod primitive_dirty_quit;

#[path = "regression/close_prompt_primitives.rs"]
mod close_prompt_primitives;

#[path = "regression/dirty_paths_gateway.rs"]
mod dirty_paths_gateway;

#[path = "regression/single_dirty_source.rs"]
mod single_dirty_source;

// #1716 — the drag ghost and the drop agree on what a lock holds back.
#[path = "regression/drag_ghost_lock_parity.rs"]
mod drag_ghost_lock_parity;

// #1250 — a locked symbol refuses delete and move, with a Messages note.
#[path = "regression/symbol_locked_enforced.rs"]
mod symbol_locked_enforced;

// #1573 — locked wires, labels, notes and drawings refuse delete, with a note.
#[path = "regression/object_locked_enforced.rs"]
mod object_locked_enforced;

// #768 — an over-cap foreign-column save names the objects to delete.
#[path = "regression/foreign_column_save_blocked.rs"]
mod foreign_column_save_blocked;

#[path = "regression/library_undo.rs"]
mod library_undo;

#[path = "regression/library_placement.rs"]
mod library_placement;

#[path = "regression/library_pad_geometry.rs"]
mod library_pad_geometry;

// #1718 — hand-placed silk survives a sketch re-bake and a save.
#[path = "regression/footprint_hand_silk_rebake.rs"]
mod footprint_hand_silk_rebake;
#[path = "regression/footprint_legacy_pad_stack.rs"]
mod footprint_legacy_pad_stack;
#[path = "regression/footprint_pad_fields_persist.rs"]
mod footprint_pad_fields_persist;
// Mockup row 126: the keepout layer and the sketch pad expansions of the role sub-forms.
#[path = "regression/footprint_role_subforms.rs"]
mod footprint_role_subforms;
// #2598 — a footprint sketch pour's Corners and Corner size.
#[path = "regression/footprint_pour_corners.rs"]
mod footprint_pour_corners;
// #2242 — a trapezoid delta without copper is named when the file opens.
#[path = "regression/footprint_trapezoid_warning.rs"]
mod footprint_trapezoid_warning;

#[path = "regression/library_cross_track.rs"]
mod library_cross_track;

#[path = "regression/library_pad_actions.rs"]
mod library_pad_actions;

#[path = "regression/symbol_status_bar.rs"]
mod symbol_status_bar;

#[path = "regression/library_bga.rs"]
mod library_bga;

#[path = "regression/sketch_state.rs"]
mod sketch_state;

#[path = "regression/file_open_async.rs"]
mod file_open_async;

#[path = "regression/open_format_integrity.rs"]
mod open_format_integrity;

#[path = "regression/startup_open.rs"]
mod startup_open;

#[path = "regression/history_load_failure.rs"]
mod history_load_failure;

#[path = "regression/history_reload_repair.rs"]
mod history_reload_repair;

#[path = "regression/library_browser_cell_commit.rs"]
mod library_browser_cell_commit;
#[path = "regression/library_range_filter.rs"]
mod library_range_filter;
#[path = "regression/library_row_base_local.rs"]
mod library_row_base_local;

#[path = "regression/library_create_refusal.rs"]
mod library_create_refusal;

#[path = "regression/library_uncommitted.rs"]
mod library_uncommitted;

#[path = "regression/library_read_only_mount.rs"]
mod library_read_only_mount;
#[path = "regression/library_rebind_footprint_pin.rs"]
mod library_rebind_footprint_pin;
#[path = "regression/library_relative_path.rs"]
mod library_relative_path;
// #1894 / #1895 — Library panel expand; a copied library is refused.
#[path = "regression/library_panel_and_ids.rs"]
mod library_panel_and_ids;

#[path = "regression/library_new_component.rs"]
mod library_new_component;

#[path = "regression/library_pricing_refresh.rs"]
mod library_pricing_refresh;

#[path = "regression/render_config_grid_style.rs"]
mod render_config_grid_style;

#[path = "regression/zoom_speed_pref.rs"]
mod zoom_speed_pref;

#[path = "regression/ui_scale_pref.rs"]
mod ui_scale_pref;

#[path = "regression/text_size_pref.rs"]
mod text_size_pref;

#[path = "regression/agent_connections_pref.rs"]
mod agent_connections_pref;

#[path = "regression/external_change_followups.rs"]
mod external_change_followups;

#[path = "regression/open_document_disk_poll.rs"]
mod open_document_disk_poll;

#[path = "regression/pcb_room_unknown_key.rs"]
mod pcb_room_unknown_key;

#[path = "regression/rename_preserves_references.rs"]
mod rename_preserves_references;

// `.standard_sch` and `.standard_pro` through open, recovery and save.
#[path = "regression/standard_extensions.rs"]
mod standard_extensions;

#[path = "regression/save_as_pending_open.rs"]
mod save_as_pending_open;

#[path = "regression/rename_save_as_rekey.rs"]
mod rename_save_as_rekey;

#[path = "regression/library_row_identity.rs"]
mod library_row_identity;

#[path = "regression/deleted_sheet_not_resaved.rs"]
mod deleted_sheet_not_resaved;
#[path = "regression/exclude_dirty_sheet_prompt.rs"]
mod exclude_dirty_sheet_prompt;
#[path = "regression/library_components_panel_actions.rs"]
mod library_components_panel_actions;
#[path = "regression/library_components_panel_layout.rs"]
mod library_components_panel_layout;
#[path = "regression/library_git_recovery.rs"]
mod library_git_recovery;

#[path = "regression/sync_sheet_pins.rs"]
mod sync_sheet_pins;

// #1061 — a net named differently on two sheets is reported by an ERC run.
#[path = "regression/cross_sheet_multiple_names.rs"]
mod cross_sheet_multiple_names;

// #1312 — cross probe and Cross Select Mode between the sheet and the board.
#[path = "regression/cross_probe.rs"]
mod cross_probe;

// #2907 — nets (wires, labels, sheet entries, pads, tracks, vias, copper
// zones) cross probe both ways, undocked windows included.
#[path = "regression/cross_probe_nets.rs"]
mod cross_probe_nets;

// #2232 — New PCB / New Schematic setup dialogs and saved profiles.
#[path = "regression/document_setup.rs"]
mod document_setup;

// #3475 — Add PCB from the project setup; New PCB with different setup….
#[path = "regression/add_pcb_direct.rs"]
mod add_pcb_direct;

// #1312 — Update PCB from schematic, its entry points and New PCB.
#[path = "regression/update_pcb.rs"]
mod update_pcb;

// #2350 — a new board in an unsaved project lists as unsaved, not missing.
#[path = "regression/new_pcb_unsaved.rs"]
mod new_pcb_unsaved;

// #1836 — hierarchy mistakes the project ERC must report.
#[path = "regression/hierarchy_checks.rs"]
mod hierarchy_checks;

#[path = "regression/start_screen.rs"]
mod start_screen;

// #2305 — Start screen Pinned Projects: pin, unpin, missing, saved.
#[path = "regression/pinned_projects.rs"]
mod pinned_projects;

#[path = "regression/command_enablement.rs"]
mod command_enablement;

#[path = "regression/dead_schematic_controls.rs"]
mod dead_schematic_controls;

#[path = "regression/fast_grids.rs"]
mod fast_grids;

#[path = "regression/file_menu_close.rs"]
mod file_menu_close;

#[path = "regression/idle_cursor_move.rs"]
mod idle_cursor_move;
#[path = "regression/library_dangling_refs.rs"]
mod library_dangling_refs;
#[path = "regression/library_delete_undo.rs"]
mod library_delete_undo;
#[path = "regression/managed_gitignore.rs"]
mod managed_gitignore;
#[path = "regression/new_project_dialog.rs"]
mod new_project_dialog;
#[path = "regression/new_project_fit.rs"]
mod new_project_fit;
#[path = "regression/new_project_folder.rs"]
mod new_project_folder;
#[path = "regression/newer_minor_read_only.rs"]
mod newer_minor_read_only;
#[path = "regression/number_schematic_sheets.rs"]
mod number_schematic_sheets;
#[path = "regression/primitive_container_merge.rs"]
mod primitive_container_merge;
#[path = "regression/primitive_disk_conflict.rs"]
mod primitive_disk_conflict;
#[path = "regression/primitive_save_cascade.rs"]
mod primitive_save_cascade;
#[path = "regression/primitive_save_undo_versions.rs"]
mod primitive_save_undo_versions;
#[path = "regression/reload_and_switch_state.rs"]
mod reload_and_switch_state;
#[path = "regression/save_all_menu.rs"]
mod save_all_menu;
#[path = "regression/save_as_by_document_kind.rs"]
mod save_as_by_document_kind;
#[path = "regression/stable_addressing.rs"]
mod stable_addressing;
#[path = "regression/symbol_body_style.rs"]
mod symbol_body_style;
#[path = "regression/text_extents_save.rs"]
mod text_extents_save;
#[path = "regression/window_tile_rows.rs"]
mod window_tile_rows;
// #2249: View ▸ Window ▸ Tile shows the documents in panes; Untile.
#[path = "regression/document_tiling.rs"]
mod document_tiling;

#[path = "regression/place_sheet_tool.rs"]
mod place_sheet_tool;
#[path = "regression/sheet_symbol_edit.rs"]
mod sheet_symbol_edit;

#[path = "regression/symbol_undo_steps.rs"]
mod symbol_undo_steps;

#[path = "regression/field_edit_support.rs"]
mod field_edit_support;
#[path = "regression/library_alternate_symbols.rs"]
mod library_alternate_symbols;
#[path = "regression/library_apply_midflight_edit.rs"]
mod library_apply_midflight_edit;
#[path = "regression/library_browser_row_delete.rs"]
mod library_browser_row_delete;
#[path = "regression/library_components_panel_details.rs"]
mod library_components_panel_details;
#[path = "regression/library_named_symbol_file.rs"]
mod library_named_symbol_file;
#[path = "regression/library_part_follows_row.rs"]
mod library_part_follows_row;
#[path = "regression/library_place_designator_standard.rs"]
mod library_place_designator_standard;
#[path = "regression/library_place_field_anchors.rs"]
mod library_place_field_anchors;
#[path = "regression/library_place_footprint.rs"]
mod library_place_footprint;
#[path = "regression/library_place_symbol.rs"]
mod library_place_symbol;
#[path = "regression/library_place_ui.rs"]
mod library_place_ui;
#[path = "regression/library_place_value.rs"]
mod library_place_value;
#[path = "regression/library_stock_copy.rs"]
mod library_stock_copy;
#[path = "regression/library_stock_editable.rs"]
mod library_stock_editable;
#[path = "regression/library_stock_place.rs"]
mod library_stock_place;
#[path = "regression/library_symbol_delete_closed.rs"]
mod library_symbol_delete_closed;
// #2572 — an in-use symbol Delete counts the rows and re-binds them.
#[path = "regression/library_symbol_delete_rebind.rs"]
mod library_symbol_delete_rebind;
#[path = "regression/library_symbol_drift.rs"]
mod library_symbol_drift;
#[path = "regression/library_symbol_missing.rs"]
mod library_symbol_missing;
#[path = "regression/library_symbol_versions.rs"]
mod library_symbol_versions;
#[path = "regression/pin_text_on_sheet.rs"]
mod pin_text_on_sheet;
// #1667 — Autoplace Fields, Copy Attributes, Place Design Block, Import Graphics.
#[path = "regression/placement_extras.rs"]
mod placement_extras;
// #2532 — the Tab form places the next object at a typed Position.
#[path = "regression/pre_placement_position.rs"]
mod pre_placement_position;
#[path = "regression/repeat_placement.rs"]
mod repeat_placement;
// #1258 — Properties edits the shared fields of a multi-selection.
#[path = "regression/multi_selection_edit.rs"]
mod multi_selection_edit;
#[path = "regression/selection_forms.rs"]
mod selection_forms;
// #1255, #1670 — in-place editing of a part's designator, value and footprint.
#[path = "regression/inplace_field_edit.rs"]
mod inplace_field_edit;
// 2026-11-07 decision — a power port's net-name text is fixed to the port.
#[path = "regression/power_port_text_fixed.rs"]
mod power_port_text_fixed;
// #1301, #1262, #1260 — Open Datasheet, Edit Symbol and Change Component
// on a placed part.
#[path = "regression/placed_part_actions.rs"]
mod placed_part_actions;
// #1231 — Properties lists a placed symbol's library row documents.
#[path = "regression/library_row_documents.rs"]
mod library_row_documents;
// #1338 — a placed symbol's library link survives save and reopen, and the
// open-time scan it switches on behaves.
#[path = "regression/library_link_reopen.rs"]
mod library_link_reopen;
#[path = "regression/library_update_apply.rs"]
mod library_update_apply;
// #4367 — the open-time Personal update leaves a body with a picture pending.
#[path = "regression/library_update_picture_skip.rs"]
mod library_update_picture_skip;
// #1234 — pick a row's footprint when placing and on a placed part.
#[path = "regression/assign_footprints.rs"]
mod assign_footprints;
#[path = "regression/library_footprint_pick.rs"]
mod library_footprint_pick;
#[path = "regression/library_value_stamp.rs"]
mod library_value_stamp;
#[path = "regression/net_inspector.rs"]
mod net_inspector;
#[path = "regression/non_finite_edits.rs"]
mod non_finite_edits;
#[path = "regression/numeric_drafts.rs"]
mod numeric_drafts;
#[path = "regression/paste_on_cursor.rs"]
mod paste_on_cursor;
#[path = "regression/placement_session.rs"]
mod placement_session;
// #114 — the Properties FOOTPRINT card of a placed part.
#[path = "regression/properties_footprint_card.rs"]
mod properties_footprint_card;
#[path = "regression/reprefix_standard.rs"]
mod reprefix_standard;

// #1966 — a Components row placed from an undocked window lands in its sheet.
#[path = "regression/components_row_in_window.rs"]
mod components_row_in_window;

#[path = "regression/canvas_editing_correctness.rs"]
mod canvas_editing_correctness;
#[path = "regression/schematic_field_drag.rs"]
mod schematic_field_drag;

// #4359: sheet directives ride Copy, Cut, Paste and Duplicate.
#[path = "regression/directive_clipboard.rs"]
mod directive_clipboard;

// #3397 — a directive's Display style: undo, dirty, read-only, save.
#[path = "regression/directive_display.rs"]
mod directive_display;

// #4358: a directive flag's own colour and direction: undo, dirty, save.
#[path = "regression/directive_look.rs"]
mod directive_look;

// #2420 — Blanket, Compile Mask and Differential Pair directives.
#[path = "regression/schematic_directives.rs"]
mod schematic_directives;

#[path = "regression/active_bar_overflow.rs"]
mod active_bar_overflow;

// #1280 — signal harnesses.
#[path = "regression/signal_harness.rs"]
mod signal_harness;

#[path = "regression/surface_failures.rs"]
mod surface_failures;
#[path = "regression/text_font_family.rs"]
mod text_font_family;

#[path = "regression/junction_tool.rs"]
mod junction_tool;
#[path = "regression/no_erc_directive.rs"]
mod no_erc_directive;
#[path = "regression/place_component_menu.rs"]
mod place_component_menu;

#[path = "regression/parameter_set_no_net_label.rs"]
mod parameter_set_no_net_label;

#[path = "regression/styled_power_port_not_flag.rs"]
mod styled_power_port_not_flag;

#[path = "regression/click_click_move.rs"]
mod click_click_move;
#[path = "regression/rubber_band_move.rs"]
mod rubber_band_move;
#[path = "regression/symbol_drag_entry_points.rs"]
mod symbol_drag_entry_points;
// Mockup rows 122 and 123 - the Pins tab of the symbol editor's Properties
// panel.
#[path = "regression/symbol_properties_pins_tab.rs"]
mod symbol_properties_pins_tab;

// #1057 - grid snapping lands on exact nm multiples (align / move).
#[path = "regression/grid_snap_exact.rs"]
mod grid_snap_exact;

// #1246 - the electrical-grid toggle snaps wire clicks onto pin ends.
#[path = "regression/hotspot_snap.rs"]
mod hotspot_snap;

// #925 — non-finite grid steps are refused into the Messages panel.
#[path = "regression/grid_step_refusal.rs"]
mod grid_step_refusal;

// #961 — the Annotate dialog's order of processing drives the numbering.
#[path = "regression/annotate_order.rs"]
mod annotate_order;

// #962 — Space / Shift+Space rotate in opposite directions, mirrored symbols included.
#[path = "regression/rotate_direction.rs"]
mod rotate_direction;

// #859 / #1068 — a document edited while Close Project Save All writes is asked about again.
#[path = "regression/save_all_race.rs"]
mod save_all_race;

// #1096 — Rename / Delete refuse a file whose open is still pending.
#[path = "regression/pending_open_rename_delete.rs"]
mod pending_open_rename_delete;

// #1050 — bus entries snap onto a bus at placement and rotate / mirror
// (Space / Shift+Space / X / Y), at placement and on a selected entry.
#[path = "regression/bus_entry.rs"]
mod bus_entry;
#[path = "regression/bus_style.rs"]
mod bus_style;

// #1404 — the X / Y keys, context-menu Mirror X / Y and the active bar's
// Flip Along X / Y all flip a symbol the same way.
#[path = "regression/drag_direction_select.rs"]
mod drag_direction_select;

#[path = "regression/measure_and_zoom_selection.rs"]
mod measure_and_zoom_selection;

#[path = "regression/mirror_axis_entry_points.rs"]
mod mirror_axis_entry_points;

// #1039 — rotate / mirror act on any selection, about its centre, as one undo step.
#[path = "regression/rotate_mirror_selection.rs"]
mod rotate_mirror_selection;

// #1080 — the sheet's title block is edited from the Properties panel.
#[path = "regression/document_options_persist.rs"]
mod document_options_persist;
#[path = "regression/page_origin_readout.rs"]
mod page_origin_readout;
// Document Options rows (General, Page Options) hold one steady hover.
#[path = "regression/properties_row_hover.rs"]
mod properties_row_hover;
#[path = "regression/sample_title_block.rs"]
mod sample_title_block;
#[path = "regression/title_block_fields.rs"]
mod title_block_fields;

// #1042 — the Properties panel edits the project's net-class table through
// undoable engine commands.
#[path = "regression/net_class_rendering.rs"]
mod net_class_rendering;
#[path = "regression/net_classes_panel.rs"]
mod net_classes_panel;

// #3682 — labels join by their name without surrounding whitespace; the
// label text and the class's saved name stay as written.
#[path = "regression/padded_net_names.rs"]
mod padded_net_names;

// #1079 — the canvas draws the sheet frame, zones and title block.
#[path = "regression/sheet_frame_canvas.rs"]
mod sheet_frame_canvas;
// #4304 — a frame value this build cannot use is saved back unchanged.
#[path = "regression/sheet_frame_unread.rs"]
mod sheet_frame_unread;

// #1249 / #1251 — planned Active Bar tools arm and place nothing; Generate
// BOM opens the BOM dialog.
#[path = "regression/planned_tools.rs"]
mod planned_tools;

// #1202 — the Project document tab replaces the Project Options modal.
#[path = "regression/page_tab_titles.rs"]
mod page_tab_titles;
#[path = "regression/project_parameters.rs"]
mod project_parameters;
#[path = "regression/project_tab.rs"]
mod project_tab;
#[path = "regression/project_tab_rename.rs"]
mod project_tab_rename;
#[path = "regression/project_tab_saves.rs"]
mod project_tab_saves;
#[path = "regression/project_tab_support.rs"]
mod project_tab_support;
#[path = "regression/sheet_variables.rs"]
mod sheet_variables;

#[path = "regression/navigator_async.rs"]
mod navigator_async;

#[path = "regression/paste_array_count_up.rs"]
mod paste_array_count_up;

#[path = "regression/net_color_palette_clear_all.rs"]
mod net_color_palette_clear_all;

#[path = "regression/placement_pause_esc.rs"]
mod placement_pause_esc;

#[path = "regression/annotate_graphite.rs"]
mod annotate_graphite;
#[path = "regression/erc_dialog_graphite.rs"]
mod erc_dialog_graphite;
#[path = "regression/illustration_hover.rs"]
mod illustration_hover;
#[path = "regression/setup_profile_cards.rs"]
mod setup_profile_cards;
#[path = "regression/sketch_host.rs"]
mod sketch_host;
#[path = "regression/smart_paste_dialog.rs"]
mod smart_paste_dialog;
#[path = "regression/stroke_law_source_guard.rs"]
mod stroke_law_source_guard;
#[path = "regression/stroke_zoom_law.rs"]
mod stroke_zoom_law;
#[path = "regression/unions.rs"]
mod unions;
#[path = "regression/validation_panels_graphite.rs"]
mod validation_panels_graphite;
#[path = "regression/wire_inherit_style.rs"]
mod wire_inherit_style;
#[path = "regression/wire_tab_options.rs"]
mod wire_tab_options;

// #2621, mockup rows 143 and 144a — Preferences shell (nav, dirty dots, Open folder)
// and the Language page (a draft applied on Apply or OK).
#[path = "regression/preferences_language.rs"]
mod preferences_language;
#[path = "regression/preferences_shell.rs"]
mod preferences_shell;

// #2621, mockup rows 144 and 147 — Preferences Appearance and Editing pages: the fast grid row
// error, the snap preview's pitch labels and the Increment step stepper.
#[path = "regression/preferences_pages.rs"]
mod preferences_pages;

// #2621, mockup row 145 — Preferences ▸ Keyboard shortcuts page: context chips, the
// conflict banner's Show, Delete on a built-in profile.
#[path = "regression/preferences_keymap_page.rs"]
mod preferences_keymap_page;

// #2621 — Preferences ▸ Library: Distributor APIs and Component Classes pages.
#[path = "regression/preferences_library_pages.rs"]
mod preferences_library_pages;

// #1267, #1300: Bezier, dimension and table tools; schematic tables.
#[path = "regression/drawing_tools.rs"]
mod drawing_tools;
#[path = "regression/multi_channel.rs"]
mod multi_channel;
#[path = "regression/schematic_tables.rs"]
mod schematic_tables;
// Graphite mockup #55: the Filter panel edits the filter a box select picks with.
#[path = "regression/selection_filter_panels.rs"]
mod selection_filter_panels;
// #1259 - the Object List lists the sheet's objects; a row click selects.
#[path = "regression/object_list.rs"]
mod object_list;

// #2267 — a canvas menu row runs against the window the menu opened in.
#[path = "regression/context_menu_in_window.rs"]
mod context_menu_in_window;

#[path = "regression/floating_panel_menu.rs"]
mod floating_panel_menu;

#[path = "regression/rules_grid.rs"]
mod rules_grid;

// #2523 (mockup row 93) - the board Properties panel: Edit board shape, the materials
// link, the bounding-box size row and the tile-callout hover.
#[path = "regression/board_options_panel.rs"]
mod board_options_panel;

// #2525 — Find and Replace: Whole word renames only the exact net.
#[path = "regression/find_replace_whole_word.rs"]
mod find_replace_whole_word;

// Move Selection offsets are typed in the display unit.
#[path = "regression/move_selection_unit.rs"]
mod move_selection_unit;

#[path = "regression/command_log.rs"]
mod command_log;

// Mockup row 165 — the Annotations panel and its notebook scan.
#[path = "regression/annotations_panel.rs"]
mod annotations_panel;

// Mockup row 166 — workspace layouts: apply, Save Layout and Manage Layouts.
#[path = "regression/workspace_layouts.rs"]
mod workspace_layouts;

// Graphite #78 / #80 - Number Schematic Sheets greys Apply on a clash, gap
// or high number; Assign Footprints filter chips, ticked bar and reason pills.
#[path = "regression/sheet_tools_graphite.rs"]
mod sheet_tools_graphite;

// #2533: the Graphite Update PCB dialog keeps a blocked row out and runs the rest.
#[path = "regression/board_sync_graphite.rs"]
mod board_sync_graphite;

// Mockup row 6: Find and Replace, Paste Array and the Parameter Manager close
// the status-bar Grid & Snap popover.
#[path = "regression/grid_snap_popover_dialogs.rs"]
mod grid_snap_popover_dialogs;

// mockup row 189: the sketch parameters table, rename / delete with the in-use prompt
// (Caner 2026-11-20) and Make parameter, each one undo step.
#[path = "regression/sketch_parameters.rs"]
mod sketch_parameters;
// mockup row 187 / mockup row 191: the sketch canvas's pattern values and instance suppression.
#[path = "regression/sketch_canvas_values.rs"]
mod sketch_canvas_values;
// #2688: a linear pattern's Mask field, as a polar pattern's.
#[path = "regression/sketch_linear_mask.rs"]
mod sketch_linear_mask;
// #2518 / Graphite mockup row 179: a board sketch snaps to the board under it; Snap ▾
// board rows turn that off without an undo step.
#[path = "regression/sketch_snap_board.rs"]
mod sketch_snap_board;
// mockup row 179d / mockup row 190 - board sketch outline checks in Properties and the bake
// preview drawn on the canvas.
#[path = "regression/board_sketch_checks.rs"]
mod board_sketch_checks;
// mockup rows 179 and 179-slot - board sketch Bake as picks and the Slot header's size.
#[path = "regression/board_sketch_bake_as.rs"]
mod board_sketch_bake_as;
// mockup row 187 / mockup row 191 / mockup row 192: Chamfer, Extend, Linear Pattern, Mirror about a
// centerline, and the pad link of Edit in Sketch.
#[path = "regression/sketch_tools_padlink.rs"]
mod sketch_tools_padlink;
// mockup row 191: Mirror and the pattern tools with a pattern selected keep live
// pattern links; a loop is refused.
#[path = "regression/sketch_pattern_links.rs"]
mod sketch_pattern_links;
// mockup row 191: the Mirror options card on footprint and board hosts.
#[path = "regression/sketch_mirror_card.rs"]
mod sketch_mirror_card;
// mockup row 192, item D1: an edit of a patterned pad asks This pad / All pads.
#[path = "regression/sketch_pad_scope.rs"]
mod sketch_pad_scope;
// mockup row 187 / mockup row 188 (decision 5): Convert to reference and Make driving.
#[path = "regression/sketch_reference.rs"]
mod sketch_reference;
// Caner (2026-11-20) items 1 and 6: Create ▾ Slot and Polygon, and the
// Midpoint / Centre / Intersection snaps that land their constraint.
#[path = "regression/sketch_create_inference.rs"]
mod sketch_create_inference;
// Decisions 3 and 4 (mockup row 179d, mockup row 190): the router tool of the project's fab tier
// and the inside-corner check, and Close gap on both hosts.
#[path = "regression/board_sketch_router.rs"]
mod board_sketch_router;
// mockup row 187 (decision 8): the footprint editor bar's Footprint / Sketch switch and
// the 3D toggle that returns to the mode it came from.
#[path = "regression/editor_mode_switch.rs"]
mod editor_mode_switch;
// #2596: a footprint pattern switches kind with its count, and the
// instances that keep a place keep their skips and overrides.
#[path = "regression/pattern_kind_switch.rs"]
mod pattern_kind_switch;
// #3665: the layout ERC rules over the bundled sample project, on its own
// frame and on every built-in template.
#[path = "regression/sample_layout_erc.rs"]
mod sample_layout_erc;
// #3665: the layout measurement timed on the sample (ignored; run by hand).
#[path = "regression/layout_timing.rs"]
mod layout_timing;
// #4201: Apply and Cancel of the editing and placement values slice 4c classifies.
#[path = "regression/core_settings_candidates.rs"]
mod core_settings_candidates;
