//! The commands the shell registers itself: each changes only what the shell
//! holds (the view, the selection, a window's layout, the person's own
//! lists), never a document (ADR-0006, H7 and the note of 2026-12-30 under
//! "Contexts register"). A command that edits a document is planned in the
//! core and has no row here; `the_shell_registers_no_command_that_edits`
//! (`parity/tests.rs`) checks that.
//!
//! A row does not say whether the command needs a window: the catalog says
//! which ones a run without one refuses
//! (`signex_commands::catalog::window_only`).

use super::operand_handlers::{OperandHandler, highlight_board_net, select_board_net, view_rotate};
use super::{
    board_operands as board, board_view_operands as board_view, layer_strip_operands as strip,
    selection_filter_operands as filter, start_project_operands as start_rows,
};
use crate::app::gerber_viewer as gerber;

/// Each id with the handler of its operands; `None` when it takes none, so
/// the window's own message (`bridge.rs`) runs it.
pub(super) const SHELL_COMMANDS: &[(&str, Option<OperandHandler>)] = &[
    // The board view: its layers, its layer sets and its turn.
    ("hide_layer", Some(strip::hide_layer)),
    ("highlight_layer", Some(strip::highlight_layer)),
    ("hide_layer_group", Some(strip::hide_layer_group)),
    ("show_layer_group", Some(strip::show_layer_group)),
    ("show_layer_set", Some(strip::show_layer_set)),
    ("save_layer_set", Some(strip::save_layer_set)),
    ("delete_layer_set", Some(strip::delete_layer_set)),
    ("set_layer_tab_names", Some(strip::set_layer_tab_names)),
    ("set_layer_visible", Some(board_view::set_layer_visible)),
    ("set_active_layer", Some(board_view::set_active_layer)),
    (
        "show_used_layers_only",
        Some(board_view::show_used_layers_only),
    ),
    ("set_object_visible", Some(board_view::set_object_visible)),
    (
        "set_object_transparency",
        Some(board_view::set_object_transparency),
    ),
    ("view_rotate", Some(view_rotate)),
    // The notebook tab's view, and the dock.
    (
        "notebook_view",
        Some(crate::app::notebook_tab::notebook_view),
    ),
    (
        "set_dock_panel",
        Some(crate::app::handlers::dock::panel_command::set_dock_panel),
    ),
    // #2417: the schematic selection filter.
    ("set_selection_filters", Some(filter::set_selection_filters)),
    (
        "apply_selection_filter_preset",
        Some(filter::apply_selection_filter_preset),
    ),
    // #2896, mockup row 193: the Gerber Viewer, each answered with what it
    // shows. The files are read, never written.
    ("open_gerber_viewer", Some(gerber::open_gerber_viewer)),
    ("select_gerber_object", Some(gerber::select_gerber_object)),
    ("flip_gerber_view", Some(gerber::flip_gerber_view)),
    (
        "show_gerber_drills_on_top",
        Some(gerber::show_gerber_drills_on_top),
    ),
    ("highlight_gerber_net", Some(gerber::highlight_gerber_net)),
    ("show_gerber_open_menu", Some(gerber::show_gerber_open_menu)),
    ("measure_gerber", Some(gerber::measure_gerber)),
    (
        "compare_gerber_with_board",
        Some(gerber::compare_gerber_with_board),
    ),
    (
        "view_output_job_run",
        Some(crate::app::output_job::view_output_job_run),
    ),
    // #2696: the Start screen's project rows; #1116: an image's folder.
    (
        "show_project_in_folder",
        Some(start_rows::show_project_in_folder),
    ),
    ("copy_project_path", Some(start_rows::copy_project_path)),
    (
        "remove_recent_project",
        Some(start_rows::remove_recent_project),
    ),
    ("locate_project", Some(start_rows::locate_project)),
    (
        "show_image_in_folder",
        Some(super::image_operands::show_image_in_folder),
    ),
    // The board's DRC list, the routing tool's options and the selection.
    ("show_drc_violation", Some(board::show_drc_violation)),
    ("filter_drc_results", Some(board::filter_drc_results)),
    ("route_options", Some(board::route_options)),
    ("select_board_net", Some(select_board_net)),
    ("highlight_board_net", Some(highlight_board_net)),
    ("select_all", None),
    ("unselect_all", None),
    // #1114, mockup row 203: the note editor, short of the commit, and the
    // compile of a note.
    (
        "compile_rich_note",
        Some(
            // It leaves the note as it is. On a line of its own, as the IO
            // census lists it.
            crate::app::rich_note::compile_rich_note,
        ),
    ),
    (
        "cancel_rich_note_edit",
        Some(crate::app::rich_note::cancel_rich_note_edit),
    ),
    (
        "wrap_rich_note_selection",
        Some(crate::app::rich_note::wrap_rich_note_selection),
    ),
    (
        "open_rich_note_link",
        Some(crate::app::rich_note::open_rich_note_link),
    ),
];
