//! The commands that run their operands (#1934, #2155): a command acts on the
//! operands a caller parsed ([`CommandArgs::parse_operands`]) only if it has
//! a handler here, or in the core (`state/commands/`). One that declares operands and has none is refused
//! ([`Signex::run_operands`]), so no caller is ever told `Ran` for operands
//! nobody read. There is no flag to switch: a handler is code that reads them.
//!
//! A handler runs the same app commit path as the click or the button of the
//! same id, so one command id has one behaviour on every surface. A command
//! that names a document (`document_operands`) acts on that document alone and
//! is not gated by what the active tab can do.

use iced::Task;
use signex_engine::StepOrigin;

use super::agent_edits as agent;
use super::board_area_operands as area;
use super::board_edit_operands as board_edit;
use super::board_graphic_operands as graphic;
use super::board_operands as board;
use super::board_route_operands as route;
use super::board_rule_operands as board_rule;
use super::board_view_operands as board_view;
use super::core_route::{NOT_RUN, run_route};
use super::curve_operands as curve;
use super::dimension_operands as dimension;
use super::directive_operands as directive;
use super::document_operands as doc;
use super::file_operands as file;
use super::footprint_assign_operands as fp_assign;
use super::footprint_pad_operands as fp_pads;
use super::footprint_place_operands as fp_place;
use super::footprint_sketch_operands as fp_sketch;
use super::footprint_text_operands as fp_text;
use super::hierarchy_operands as hierarchy;
use super::layer_strip_operands as strip;
use super::library_dialog_operands as lib_dialog;
use super::library_recovery_operands as lib_recovery;
use super::library_row_operands as lib_rows;
use super::library_update_operands as lib_updates;
use super::live_erc_operands as live_erc;
use super::part_height_operands as part_heights;
use super::part_operands as part;
use super::placed_operands as placed;
use super::placement_extras_operands as extras;
use super::placement_operands as place;
use super::pour_operands as pour;
use super::repair_reset_operands as repair_reset;
use super::reuse_operands as snippet;
use super::rich_note_operands as rich_note;
use super::selection_filter_operands as filter;
use super::selection_operands as selection;
use super::sheet_swap_operands as sheet_swap;
use super::sheet_sync_operands as sheet_sync;
use super::smart_paste_operands as smart_paste;
use super::start_project_operands as start_rows;
use super::symbol_pin_operands as symbol_pins;
use super::symbol_shape_operands as symbol_shape;
use super::thermal_operands as thermal;
use super::{CommandArgs, CommandOutcome, enablement};
use crate::app::block_diagram as diagram;
use crate::app::board_output as output;
use crate::app::board_reuse as reuse;
use crate::app::board_tools as tools;
use crate::app::gerber_viewer as gerber;
use crate::app::handlers::length_matching as length;
use crate::app::handlers::menu::export::pdf_operands as sheet_pdf;
use crate::app::handlers::pcb_component::part_swap_operands as swap;
use crate::app::handlers::pcb_tune as tune;
use crate::app::notebook_references::commands as notebook;
use crate::app::project_tab as project;
use crate::app::rooms;
use crate::app::state::command_registry::{
    CommandRegistry, CommandRegistryBuilder, CommandRoute, DuplicateCommand, NETS_GUI_ONLY,
};
use crate::app::state::commands::CORE_COMMANDS;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

pub(crate) use super::operand_reasons::needs_operands_reason;

/// What running one command from its operands did, and any follow-up task.
use super::Ran;

/// Runs one command from its parsed operands.
pub(crate) type OperandHandler = fn(&mut Signex, &CommandArgs) -> Ran;

/// Every command that runs its operands, by id. Each needs a click-equivalence
/// test (`operand_handler_tests`, `placement_operand_tests`);
/// `every_operand_command_has_a_handler_or_is_refused`
/// keeps this table and the catalog in step.
const HANDLERS: &[(&str, OperandHandler)] = &[
    (
        "new_project_with_profile",
        crate::app::new_project::new_project_with_profile,
    ),
    ("color_net", doc::color_net),
    ("clear_all_net_colors", doc::clear_all_net_colors),
    ("undo", doc::undo),
    ("redo", doc::redo),
    ("save_document", doc::save),
    ("save_document_as", doc::save_as),
    ("close_active_document", doc::close),
    ("open_document", file::open),
    // #2896: the Gerber Viewer, empty or on the package `path` names.
    (
        "open_gerber_viewer",
        crate::app::gerber_viewer::open_gerber_viewer,
    ),
    // Mockup row 193: the viewer's states, each answered with what it shows.
    ("select_gerber_object", gerber::select_gerber_object),
    ("flip_gerber_view", gerber::flip_gerber_view),
    (
        "show_gerber_drills_on_top",
        gerber::show_gerber_drills_on_top,
    ),
    ("highlight_gerber_net", gerber::highlight_gerber_net),
    ("show_gerber_open_menu", gerber::show_gerber_open_menu),
    // #3310: Measure on the viewer's board.
    ("measure_gerber", gerber::measure_gerber),
    // Mockup row 193d: Compare with board, answered with the compare's state.
    (
        "compare_gerber_with_board",
        gerber::compare_gerber_with_board,
    ),
    ("new_document", file::new_project),
    (
        "new_pcb_document",
        crate::app::document_setup::new_pcb_document,
    ),
    (
        "new_schematic_sheet",
        crate::app::document_setup::new_schematic_sheet,
    ),
    ("assign_net_class", doc::assign_net_class),
    (
        "update_pcb_from_schematic",
        crate::app::update_pcb::update_pcb_from_schematic,
    ),
    // #2470: numbering on the document named, answered with each change.
    (
        "annotate_schematic_quietly",
        crate::app::handlers::erc::annotate_quietly_by_operands,
    ),
    (
        "force_annotate_all_schematics",
        crate::app::handlers::erc::force_annotate_by_operands,
    ),
    (
        "reannotate_board",
        crate::app::board_reannotate::reannotate_board,
    ),
    (
        "back_annotate_schematics",
        crate::app::back_annotate::back_annotate_schematics,
    ),
    // #2462: the Compare Board with Schematic dialog's Apply, by row id.
    (
        "apply_board_schematic_differences",
        crate::app::compare_board::apply_board_schematic_differences,
    ),
    ("apply_edits", agent::apply_edits),
    ("preview_edits", agent::preview_edits),
    ("clear_preview", agent::clear_preview),
    ("revert", agent::revert),
    ("restore_revisions", agent::restore_revisions),
    ("place_net_label", place::net_label),
    ("place_local_net_label", place::net_label),
    ("place_global_label", place::global_label),
    ("place_hierarchical_label", place::hierarchical_label),
    ("place_power_symbol", place::power),
    ("place_no_connect", place::no_connect),
    ("place_junction", place::junction),
    ("place_no_erc", place::no_erc),
    ("place_wire", place::wire),
    ("draw_wire", place::wire),
    ("place_bus", place::bus),
    ("draw_bus", place::bus),
    ("place_text", place::text_note),
    ("place_text_string", place::text_note),
    ("draw_line", place::line),
    ("draw_graphic_line", place::line),
    ("draw_rectangle", place::rectangle),
    // #1267: the curve drawings.
    ("draw_ellipse", curve::ellipse),
    ("draw_elliptical_arc", curve::elliptical_arc),
    ("draw_round_rectangle", curve::round_rectangle),
    // #2836: the dimension tools' three clicks and form.
    ("place_linear_dimension", dimension::linear),
    ("place_aligned_dimension", dimension::aligned),
    ("place_blanket", directive::blanket),
    ("edit_blanket", directive::edit_blanket),
    ("edit_no_erc_rules", directive::edit_no_erc_rules),
    ("place_compile_mask", directive::compile_mask),
    ("place_diff_pair", directive::diff_pair),
    ("place_parameter_set", directive::net_parameters),
    ("autoplace_fields", extras::autoplace_fields),
    ("place_design_block", extras::place_design_block),
    // #1283: snippets, kept per project and in the user's library.
    ("save_snippet", snippet::save_snippet),
    ("place_snippet", snippet::place_snippet),
    ("import_graphics", extras::import_graphics),
    // #1116: an image as a project asset, its fields, Relink and its folder.
    ("place_graphic", super::image_operands::place_graphic),
    ("set_image", super::image_operands::set_image),
    ("relink_image", super::image_operands::relink_image),
    (
        "show_image_in_folder",
        super::image_operands::show_image_in_folder,
    ),
    // #3522 W5: a timing diagram on a sheet, and its Properties.
    (
        "place_timing_diagram",
        super::timing_operands::place_timing_diagram,
    ),
    (
        "set_timing_diagram",
        super::timing_operands::set_timing_diagram,
    ),
    // #2665: the Smart Paste dialog's choices, placed at once.
    ("smart_paste", smart_paste::smart_paste),
    ("place_component", part::place_component),
    ("place_sheet_symbol", hierarchy::place_sheet_symbol),
    ("place_sheet_entry", hierarchy::place_sheet_entry),
    ("sync_sheet_pins", hierarchy::sync_sheet_pins),
    // #1276: bottom-up hierarchy.
    (
        "create_sheet_symbol_from_sheet",
        sheet_sync::create_sheet_symbol_from_sheet,
    ),
    ("sync_sheet_entries", sheet_sync::sync_sheet_entries),
    // #2968: a block diagram from the sheet hierarchy.
    (
        "generate_block_diagram",
        crate::app::block_diagram_sync::generate_block_diagram,
    ),
    (
        "regenerate_block_diagram",
        crate::app::block_diagram_sync::regenerate_block_diagram,
    ),
    ("set_object_position", placed::set_object_position),
    ("set_object_rotation", placed::set_object_rotation),
    ("set_sheet_symbol_size", placed::set_sheet_symbol_size),
    ("set_symbol_parameter", placed::set_symbol_parameter),
    ("set_object_text", placed::set_object_text),
    // #4070: a part's designator, value or parameter text on the sheet.
    ("set_part_text", placed::set_part_text),
    ("set_sheet_variable", placed::set_sheet_variable),
    ("set_text_note_format", placed::set_text_note_format),
    // #1114, mockup row 203: a rich text note and its in-place editor.
    ("set_text_note_frame", rich_note::set_text_note_frame),
    ("set_text_note_size", rich_note::set_text_note_size),
    ("apply_rich_note_edit", rich_note::apply_rich_note_edit),
    ("edit_rich_note", crate::app::rich_note::edit_rich_note),
    (
        "cancel_rich_note_edit",
        crate::app::rich_note::cancel_rich_note_edit,
    ),
    (
        "wrap_rich_note_selection",
        crate::app::rich_note::wrap_rich_note_selection,
    ),
    (
        "open_rich_note_link",
        crate::app::rich_note::open_rich_note_link,
    ),
    (
        "compile_rich_note",
        crate::app::rich_note::compile_rich_note,
    ),
    ("set_net_tie", placed::set_net_tie),
    ("repair_pin_junctions", repair_reset::repair_pin_junctions),
    // #1288: the live ERC preference.
    ("toggle_live_erc", live_erc::toggle_live_erc),
    ("reset_board_origin", repair_reset::reset_board_origin),
    ("reset_layer_colors", repair_reset::reset_layer_colors),
    ("view_rotate", view_rotate),
    ("show_layer_set", strip::show_layer_set),
    ("save_layer_set", strip::save_layer_set),
    ("delete_layer_set", strip::delete_layer_set),
    ("hide_layer", strip::hide_layer),
    ("highlight_layer", strip::highlight_layer),
    ("hide_layer_group", strip::hide_layer_group),
    ("show_layer_group", strip::show_layer_group),
    ("set_layer_tab_names", strip::set_layer_tab_names),
    // #2363: the Layers panel's board view configuration.
    ("set_layer_visible", board_view::set_layer_visible),
    ("set_active_layer", board_view::set_active_layer),
    ("set_layer_color", board_view::set_layer_color),
    ("show_used_layers_only", board_view::show_used_layers_only),
    ("set_object_visible", board_view::set_object_visible),
    (
        "set_object_transparency",
        board_view::set_object_transparency,
    ),
    ("board_report_bom", output::board_report_bom),
    ("board_report_netlist", output::board_report_netlist),
    ("board_report_net_length", output::board_report_net_length),
    ("board_report_components", output::board_report_components),
    ("export_board_report", output::export_board_report),
    ("export_board_pdf", output::export_board_pdf),
    ("export_schematic_pdf", sheet_pdf::export_schematic_pdf),
    ("export_assembly_svg", output::export_assembly_svg),
    ("board_assembly_drawing", output::board_assembly_drawing),
    ("export_board_step", output::export_board_step),
    ("export_board_glb", output::export_board_glb),
    // #1299: the PNG pages of a schematic, and an Export Job run.
    ("export_sheet_png", crate::app::output_job::export_sheet_png),
    ("run_output_job", crate::app::output_job::run_output_job),
    // Mockup row 114: the Export Job tab's actions.
    ("new_output_job", crate::app::output_job::new_output_job),
    ("open_output_job", crate::app::output_job::open_output_job),
    (
        "read_output_job",
        crate::app::output_job::read_output_job_command,
    ),
    ("add_job_output", crate::app::output_job::add_job_output),
    ("set_job_output", crate::app::output_job::set_job_output),
    ("set_job_profile", crate::app::output_job::set_job_profile),
    ("set_job_triggers", crate::app::output_job::set_job_triggers),
    // #1299: a Gerber output's settings.
    (
        "set_job_gerber_units",
        crate::app::output_job::set_job_gerber_units,
    ),
    (
        "set_job_gerber_format",
        crate::app::output_job::set_job_gerber_format,
    ),
    (
        "set_job_gerber_zeros",
        crate::app::output_job::set_job_gerber_zeros,
    ),
    (
        "set_job_gerber_layers",
        crate::app::output_job::set_job_gerber_layers,
    ),
    (
        "set_job_gerber_apertures",
        crate::app::output_job::set_job_gerber_apertures,
    ),
    ("stop_output_job", crate::app::output_job::stop_output_job),
    (
        "view_output_job_run",
        crate::app::output_job::view_output_job_run,
    ),
    // #2796: a block diagram's saved file as SVG or PDF.
    (
        "export_block_diagram",
        crate::app::block_diagram_export::export_block_diagram,
    ),
    // Mockup row 202: the project's notebook as PDF.
    (
        "export_notebook_pdf",
        crate::app::notebook_pdf::export_notebook_pdf,
    ),
    // #2470: the Fabrication Outputs dialog's Generate from operands.
    (
        "fabrication_outputs",
        crate::app::fab_outputs::fabrication_outputs,
    ),
    ("add_board_graphic", graphic::add_board_graphic),
    ("set_board_graphic", graphic::set_board_graphic),
    // #2470: the area tools on the board `document` names.
    ("place_board_fill", area::place_fill),
    ("place_board_region", area::place_region),
    ("place_board_polygon_pour", area::place_polygon_pour),
    ("place_board_keepout", area::place_keepout),
    ("place_board_pour_cutout", area::place_pour_cutout),
    ("set_footprint_text", fp_text::set_footprint_text),
    // #2838: the symbol editor's curve shapes on the symbol named.
    ("symbol_draw_elliptical_arc", symbol_shape::elliptical_arc),
    ("symbol_draw_bezier", symbol_shape::bezier),
    ("symbol_draw_round_rectangle", symbol_shape::round_rectangle),
    ("symbol_draw_pie", symbol_shape::pie),
    // #2817: the Pin table's bulk edit and Paste rows on a symbol file.
    ("edit_symbol_pins", symbol_pins::edit_symbol_pins),
    // #2936, #2937: board footprints by id, and footprint assignment.
    ("set_footprint_position", fp_place::set_footprint_position),
    ("set_footprint_rotation", fp_place::set_footprint_rotation),
    ("set_footprint_side", fp_place::set_footprint_side),
    ("assign_footprint", fp_assign::assign_footprint),
    ("change_footprint", fp_assign::change_footprint),
    // #2470: a dock panel by its layout key.
    (
        "set_dock_panel",
        crate::app::handlers::dock::panel_command::set_dock_panel,
    ),
    // #3013: Move Selection By and Align Selection on named footprint pads.
    ("footprint_move_pads", fp_pads::footprint_move_pads),
    ("footprint_align_pads", fp_pads::footprint_align_pads),
    // #3720: the sketch drag on a named Point or Line.
    ("footprint_sketch_move", fp_sketch::footprint_sketch_move),
    // #3013: the library dialogs' actions (mockup rows 132-138).
    (
        "set_library_document_options",
        lib_dialog::set_library_document_options,
    ),
    ("apply_library_updates", lib_updates::apply_library_updates),
    ("copy_stock_to_library", lib_dialog::copy_stock_to_library),
    ("recover_library", lib_recovery::recover_library),
    ("new_library", lib_dialog::new_library),
    // #2944: the library row writes, committed through the browser's path.
    ("library_add_row", lib_rows::library_add_row),
    ("library_set_row", lib_rows::library_set_row),
    ("library_remove_row", lib_rows::library_remove_row),
    ("library_set_state", lib_rows::library_set_state),
    ("library_set_part", lib_rows::library_set_part),
    // #2696: the Start screen project row actions (mockup row 3).
    ("show_project_in_folder", start_rows::show_project_in_folder),
    ("copy_project_path", start_rows::copy_project_path),
    ("remove_recent_project", start_rows::remove_recent_project),
    ("locate_project", start_rows::locate_project),
    ("set_selection_filters", filter::set_selection_filters),
    (
        "apply_selection_filter_preset",
        filter::apply_selection_filter_preset,
    ),
    ("rules_add", crate::app::rules_tab::rules_add),
    ("rules_set", crate::app::rules_tab::rules_set),
    ("rules_remove", crate::app::rules_tab::rules_remove),
    ("rules_enable", crate::app::rules_tab::rules_enable),
    ("show_drc_violation", board::show_drc_violation),
    // #2939: each part's height and where it came from.
    ("query_part_heights", part_heights::query_part_heights),
    ("waive_drc_violation", board::waive_drc_violation),
    ("unwaive_drc_violation", board::unwaive_drc_violation),
    ("fix_drc_violation", board::fix_drc_violation),
    ("fix_drc", board::fix_drc),
    // #4123: Run DRC on the named board.
    ("run_drc", board::run_drc),
    ("filter_drc_results", board::filter_drc_results),
    ("add_net_class", board::add_net_class),
    ("rename_net_class", board::rename_net_class),
    ("delete_net_class", board::delete_net_class),
    ("set_net_class_rules", board::set_net_class_rules),
    ("assign_board_net_class", board::assign_board_net_class),
    // #2719: the Interactive Routing options, read and set.
    ("route_options", board::route_options),
    ("set_layer_stack", board_edit::set_layer_stack),
    ("lock_board_items", board_edit::lock_board_items),
    ("unlock_board_items", board_edit::unlock_board_items),
    ("set_via_span", board_edit::set_via_span),
    ("set_layer_sizes", board_edit::set_layer_sizes),
    ("set_pad_shape", board_edit::set_pad_shape),
    ("set_pour_corners", pour::set_pour_corners),
    ("set_pour_fill", pour::set_pour_fill),
    // #2580, #2593: a pour's thermal relief and a pad's own values.
    ("set_pour_thermal_relief", thermal::set_pour_thermal_relief),
    ("set_pad_thermal_relief", thermal::set_pad_thermal_relief),
    ("select_board_net", select_board_net),
    ("highlight_board_net", highlight_board_net),
    // #2408, #2409: the board Tools edits on the board `document` names.
    ("stitch_vias", tools::stitch_by_operands),
    ("add_teardrops", tools::add_teardrops_by_operands),
    ("remove_teardrops", tools::remove_teardrops_by_operands),
    // #3499: via and through-hole pad rings on the named board.
    (
        "remove_unused_pad_shapes",
        tools::remove_unused_pad_shapes_by_operands,
    ),
    ("restore_pad_shapes", tools::restore_pad_shapes_by_operands),
    // The board's teardrop rule, a pad's own setting, a pour's fill rules.
    ("set_teardrop_rule", board_rule::set_teardrop_rule),
    ("set_pad_teardrop", board_rule::set_pad_teardrop),
    ("set_pour_properties", board_rule::set_pour_properties),
    ("gloss_selected_routes", tools::gloss_by_operands),
    ("board_shape_from_selection", tools::board_shape_by_operands),
    ("set_board_outline", tools::set_board_outline_by_operands),
    ("keepout_from_selection", tools::keepout_by_operands),
    ("arrange_in_box", tools::arrange_in_box_by_operands),
    // #2470: the routing tools and the via, net by net on a named board.
    ("place_board_via", route::place_board_via),
    ("place_board_track", route::place_board_track),
    ("place_board_route", route::place_board_route),
    ("place_board_diff_pair", route::place_board_diff_pair),
    ("place_board_quick_route", route::place_board_quick_route),
    ("place_board_multi_route", route::place_board_multi_route),
    // #2457, #2941, #2935: rooms on the board `document` names.
    ("place_board_room", rooms::place_room_by_operands),
    ("create_rooms_from_sheets", rooms::create_rooms_by_operands),
    ("arrange_in_room", rooms::arrange_in_room_by_operands),
    ("auto_place", rooms::auto_place_by_operands),
    ("set_board_room", rooms::set_board_room_by_operands),
    (
        "import_dxf",
        crate::app::handlers::pcb_dxf_import::import_dxf,
    ),
    (
        "import_dxf_outline",
        crate::app::handlers::pcb_dxf_import::import_dxf_outline,
    ),
    // Mockup row 199: the notebook's timeline export, Mark still valid and
    // the copy of a file into notebook/attachments/.
    (
        "export_notebook_timeline",
        crate::app::notebook_measurements::export_notebook_timeline,
    ),
    // #3522: a timing block's SVG, given back or written to `path`.
    (
        "notebook_timing_svg",
        crate::app::notebook_measurements::notebook_timing_svg,
    ),
    (
        "mark_notebook_attachment_valid",
        crate::app::notebook_measurements::mark_notebook_attachment_valid,
    ),
    (
        "attach_notebook_file",
        crate::app::notebook_measurements::attach_notebook_file,
    ),
    // #2945, mockup row 201: the design report, answered once it is built.
    (
        "generate_design_notebook",
        crate::app::notebook_generate::generate_design_notebook,
    ),
    ("rules_matrix_set", crate::app::rules_tab::rules_matrix_set),
    ("rules_set_create", crate::app::rules_tab::rules_set_create),
    ("rules_set_edit", crate::app::rules_tab::rules_set_edit),
    ("rules_set_apply", crate::app::rules_tab::rules_set_apply),
    (
        "rules_set_unapply",
        crate::app::rules_tab::rules_set_unapply,
    ),
    (
        "rules_preset_apply",
        crate::app::rules_tab::rules_preset_apply,
    ),
    ("repour_all", crate::app::handlers::pcb_pour::repour_all),
    // #2389: length tuning on a named board.
    ("tune_net_length", tune::tune_net_length),
    ("tune_diff_pair", tune::tune_diff_pair),
    // #2585: a differential pair's track width on a named board.
    (
        "set_diff_pair_width",
        crate::app::handlers::pcb_primitive::set_diff_pair_width,
    ),
    // #2797: a named board's length-matching groups.
    ("length_matching", length::length_matching),
    ("set_length_group", length::set_length_group),
    ("remove_length_group", length::remove_length_group),
    // #4331: a board's mechanical layer pairs.
    (
        "set_mechanical_pair",
        crate::app::handlers::mechanical_pairs::set_mechanical_pair,
    ),
    ("panelize_board", crate::app::board_panel::panelize_board),
    (
        "remove_board_panel",
        crate::app::board_panel::remove_board_panel,
    ),
    ("set_board_panel", crate::app::board_panel::set_board_panel),
    // #2942: one stage of the named board's layout plan.
    ("layout_plan_set", crate::app::layout_plan::layout_plan_set),
    ("swap_pins", swap::swap_pins),
    ("swap_gates", swap::swap_gates),
    // #1261: the same swaps started on the named sheet.
    ("swap_schematic_pins", sheet_swap::swap_schematic_pins),
    ("swap_schematic_gates", sheet_swap::swap_schematic_gates),
    ("save_board_reuse_block", reuse::save_board_reuse_block),
    ("place_board_reuse_block", reuse::place_board_reuse_block),
    // #2326: the drawing order and Delete on the `document` named.
    ("bring_drawings_forward", selection::bring_drawings_forward),
    (
        "bring_drawings_to_front",
        selection::bring_drawings_to_front,
    ),
    ("send_drawings_backward", selection::send_drawings_backward),
    ("send_drawings_to_back", selection::send_drawings_to_back),
    ("delete_selection", selection::delete_selection),
    // #1689-#1693: the Project tab's section edits.
    (
        "project_move_sheet",
        crate::app::project_tab::project_move_sheet,
    ),
    (
        "project_add_variant",
        crate::app::project_tab::project_add_variant,
    ),
    (
        "project_rename_variant",
        crate::app::project_tab::project_rename_variant,
    ),
    (
        "project_remove_variant",
        crate::app::project_tab::project_remove_variant,
    ),
    (
        "project_set_active_variant",
        crate::app::project_tab::project_set_active_variant,
    ),
    (
        "project_set_default_variant",
        crate::app::project_tab::project_set_default_variant,
    ),
    // #3038: the Variant Manager's part edits and Duplicate.
    (
        "project_set_variant_fit",
        crate::app::project_tab::project_set_variant_fit,
    ),
    (
        "project_set_variant_alternate",
        crate::app::project_tab::project_set_variant_alternate,
    ),
    (
        "project_set_variant_override",
        crate::app::project_tab::project_set_variant_override,
    ),
    (
        "project_duplicate_variant",
        crate::app::project_tab::project_duplicate_variant,
    ),
    (
        "project_move_library",
        crate::app::project_tab::project_move_library,
    ),
    (
        "project_set_annotate_undo",
        crate::app::project_tab::project_set_annotate_undo,
    ),
    (
        "project_set_annotate_numbering",
        crate::app::project_tab::project_set_annotate_numbering,
    ),
    (
        "project_set_version_control",
        crate::app::project_tab::project_set_version_control,
    ),
    // #2339: the Project tab's Requirements section.
    (
        "project_add_requirement",
        crate::app::project_tab::project_add_requirement,
    ),
    (
        "project_set_requirement",
        crate::app::project_tab::project_set_requirement,
    ),
    (
        "project_remove_requirement",
        crate::app::project_tab::project_remove_requirement,
    ),
    (
        "project_enable_requirement",
        crate::app::project_tab::project_enable_requirement,
    ),
    // #2943: the project's power rails.
    (
        "project_set_rail",
        crate::app::project_tab::project_set_rail,
    ),
    // #3666: the project's layout rules and modules.
    ("set_net_drawing_policy", project::set_net_drawing_policy),
    ("set_sheet_rule", project::set_sheet_rule),
    ("add_sheet_keepout", project::add_sheet_keepout),
    ("remove_sheet_keepout", project::remove_sheet_keepout),
    ("resize_sheet_keepout", project::resize_sheet_keepout),
    ("create_module", project::create_module),
    ("rename_module", project::rename_module),
    ("set_module_core", project::set_module_core),
    ("add_module_members", project::add_module_members),
    ("remove_module_members", project::remove_module_members),
    ("delete_module", project::delete_module),
    (
        "project_run_requirements",
        crate::app::project_tab::project_run_requirements,
    ),
    // #1291: the Design Checklist tab.
    (
        "project_start_checklist",
        crate::app::project_tab::project_start_checklist,
    ),
    (
        "project_add_checklist_item",
        crate::app::project_tab::project_add_checklist_item,
    ),
    (
        "project_set_checklist_item",
        crate::app::project_tab::project_set_checklist_item,
    ),
    (
        "project_set_checklist_state",
        crate::app::project_tab::project_set_checklist_state,
    ),
    (
        "project_remove_checklist_item",
        crate::app::project_tab::project_remove_checklist_item,
    ),
    (
        "project_run_checklist",
        crate::app::project_tab::project_run_checklist,
    ),
    (
        "project_reset_checklist",
        crate::app::project_tab::project_reset_checklist,
    ),
    (
        "project_checklist_templates",
        crate::app::project_tab::project_checklist_templates,
    ),
    (
        "project_save_checklist_template",
        crate::app::project_tab::project_save_checklist_template,
    ),
    (
        "project_export_checklist_csv",
        crate::app::project_tab::project_export_checklist_csv,
    ),
    (
        "project_import_checklist",
        crate::app::project_tab::project_import_checklist,
    ),
    (
        "project_open_checklist_link",
        crate::app::project_tab::project_open_checklist_link,
    ),
    // #2796: the block diagram document (mockup row 171).
    ("new_block_diagram", diagram::new_block_diagram),
    ("block_add", diagram::block_add),
    ("block_set", diagram::block_set),
    ("block_remove", diagram::block_remove),
    ("block_port_add", diagram::block_port_add),
    ("block_port_remove", diagram::block_port_remove),
    ("block_link", diagram::block_link),
    ("block_link_set", diagram::block_link_set),
    ("block_unlink", diagram::block_unlink),
    ("block_group", diagram::block_group),
    ("block_group_set", diagram::block_group_set),
    ("block_ungroup", diagram::block_ungroup),
    // #2795: the Design Notebook tab, on the project `document` names.
    (
        "notebook_compile",
        crate::app::notebook_tab::notebook_compile,
    ),
    ("notebook_insert", crate::app::notebook_tab::notebook_insert),
    ("notebook_view", crate::app::notebook_tab::notebook_view),
    // #2977: Run cell, Run all and stop on the named project's notebook.
    (
        "run_notebook_cells",
        crate::app::notebook_cells::run_notebook_cells,
    ),
    // Mockup rows 196 and 197: the notebook's references and badges.
    ("notebook_references", notebook::notebook_references),
    ("notebook_reference_card", notebook::notebook_reference_card),
    (
        "notebook_reference_picker",
        notebook::notebook_reference_picker,
    ),
    ("notebook_badges", notebook::notebook_badges),
    ("notebook_fix_reference", notebook::notebook_fix_reference),
    // #1178: the Project tab's Fonts section.
    (
        "project_add_font",
        crate::app::project_tab::project_add_font,
    ),
    (
        "project_remove_font",
        crate::app::project_tab::project_remove_font,
    ),
    (
        "project_set_font_license",
        crate::app::project_tab::project_set_font_license,
    ),
    // #2938: a BOM line's alternates, one General step each.
    (
        "bom_add_alternate",
        crate::app::project_tab::bom_add_alternate,
    ),
    (
        "bom_remove_alternate",
        crate::app::project_tab::bom_remove_alternate,
    ),
    (
        "bom_set_alternate_order",
        crate::app::project_tab::bom_set_alternate_order,
    ),
    // #1297, #2954: the placed part `id` names swapped for a library row,
    // the pins mapped by hand if given.
    (
        "change_component",
        super::change_component_operands::change_component,
    ),
];

/// The turn `view_rotate` asks for: its `degrees`, else a quarter turn
/// clockwise (#2316).
pub(super) fn view_turn_degrees(args: &CommandArgs) -> f32 {
    match args.operand("degrees") {
        Some(super::OperandValue::Angle(degrees)) => *degrees as f32,
        _ => 90.0,
    }
}

/// `view_rotate` from its operands: the message its menu row and Active Bar
/// button send, so the board view turns the same way on every surface. A
/// named `document` turns the window that shows that board and answers its
/// angle (#2550).
fn view_rotate(app: &mut Signex, args: &CommandArgs) -> Ran {
    let degrees = view_turn_degrees(args);
    if let Some(super::OperandValue::Document(target)) = args.operand("document") {
        let entry = match app.resolve_document_target(target) {
            Ok(entry) => entry,
            Err(why) => return refused(why),
        };
        return match app.turn_board_view_of(&entry, degrees) {
            Ok((answer, task)) => (CommandOutcome::Answered(answer), task),
            Err(reason) => (CommandOutcome::Disabled { reason }, Task::none()),
        };
    }
    let turn = crate::app::ViewRotationMsg::TurnedBy(degrees);
    let task = app.update(Message::Pcb(crate::app::PcbMsg::ViewRotation(turn)));
    (CommandOutcome::Ran, task)
}

/// The board net `net` names, for Select Net and Highlight Net (#2403).
pub(super) fn board_net_operand(args: &CommandArgs) -> Option<String> {
    super::queries::text_operand(args, "net").map(str::to_owned)
}

/// The board net `net` names, refused when the board in view has no net of
/// that name; `None` for the net of the selection.
fn named_board_net(app: &Signex, args: &CommandArgs) -> Result<Option<String>, Ran> {
    let Some(name) = board_net_operand(args) else {
        return Ok(None);
    };
    match app.active_pcb() {
        Some(board) if pcb_geom::net_named(board, &name).is_none() => {
            Err(refused(format!("the board has no net named `{name}`")))
        }
        _ => Ok(Some(name)),
    }
}

/// `select_board_net net=..` (#2403): what the Net Inspector row's Select
/// sends.
fn select_board_net(app: &mut Signex, args: &CommandArgs) -> Ran {
    board_net_request(app, args, crate::app::BoardNetMsg::SelectRequested)
}

/// `highlight_board_net net=..` (#2403): what the Net Inspector row's
/// Highlight sends.
fn highlight_board_net(app: &mut Signex, args: &CommandArgs) -> Ran {
    board_net_request(app, args, crate::app::BoardNetMsg::HighlightRequested)
}

/// Send the Net Inspector request `request` makes for the net `args` names.
fn board_net_request(
    app: &mut Signex,
    args: &CommandArgs,
    request: impl FnOnce(Option<String>) -> crate::app::BoardNetMsg,
) -> Ran {
    let name = match named_board_net(app, args) {
        Ok(name) => name,
        Err(refusal) => return refusal,
    };
    let task = app.update(Message::Pcb(crate::app::PcbMsg::Net(request(name))));
    (CommandOutcome::Ran, task)
}

/// How `command` runs its operands, if it does.
pub(crate) fn operand_handler(command: &AppCommandId) -> Option<CommandRoute<OperandHandler>> {
    let id = command.as_str();
    let core = CORE_COMMANDS.iter().find(|(core, _)| *core == id);
    match core {
        Some((_, handler)) => Some(CommandRoute::Core(*handler)),
        None => (HANDLERS.iter().find(|(old, _)| *old == id))
            .map(|(_, handler)| CommandRoute::Handler(*handler)),
    }
}

/// The built-in commands as the app registers them: the window's own, the
/// core's, then every handler of the table above.
pub(crate) fn built_in_commands() -> Result<CommandRegistry<OperandHandler>, DuplicateCommand> {
    CommandRegistryBuilder::new()
        .gui_only(NETS_GUI_ONLY)
        .core(CORE_COMMANDS.iter().copied())
        .handlers(HANDLERS.iter().copied())
        .build()
}

/// Commands a headless run hands to their handler even with no operands:
/// the GUI form opens a setup dialog, the headless form makes the document
/// from the project's own setup (#2232), as it did before the dialog.
/// `create_sheet_symbol_from_sheet` (#1276) goes there too: its GUI form only
/// opens a file picker, which a headless run refuses, so the handler refuses
/// it for the missing `path` rather than the picker's refusal reading as run.
/// `repair_pin_junctions` goes there too, so a headless run on the sheet in
/// view answers how many dots it added (0 when nothing needed one) instead of
/// a bare `Ran`. `open_gerber_viewer` (#2896) and the viewer's state
/// commands (mockup row 193) answer with what the tab shows. `toggle_live_erc`
/// too, so a headless flip answers with the preference it left.
/// `update_pcb_from_schematic` (#2470) goes there so a bare headless run is
/// refused for `apply=true` or `dry_run=true` rather than opening a dialog
/// nobody sees.
pub(crate) fn runs_headless_without_operands(command: &AppCommandId) -> bool {
    matches!(
        command.as_str(),
        "new_pcb_document"
            | "new_schematic_sheet"
            | "create_sheet_symbol_from_sheet"
            | "repair_pin_junctions"
            | "open_gerber_viewer"
            | "select_gerber_object"
            | "flip_gerber_view"
            | "show_gerber_drills_on_top"
            | "highlight_gerber_net"
            | "show_gerber_open_menu"
            | "measure_gerber"
            | "compare_gerber_with_board"
            | "new_block_diagram"
            | "toggle_live_erc"
            | "update_pcb_from_schematic"
    )
}

/// The ids that run their operands.
#[cfg(test)]
pub(super) fn handled_ids() -> impl Iterator<Item = &'static str> {
    let core = CORE_COMMANDS.iter().map(|(id, _)| *id);
    HANDLERS.iter().map(|(id, _)| *id).chain(core)
}

/// Does `command` always name its document (a required `document` operand)?
/// A placement takes an optional one and keeps the active tab's gate without it.
pub(crate) fn names_its_document(command: &AppCommandId) -> bool {
    crate::command::catalog::metadata_for(command).is_some_and(|meta| {
        meta.operands
            .iter()
            .any(|op| op.name == "document" && op.required)
    })
}

/// Does `command`, run from operands without `document`, pick its project
/// itself rather than through the active tab's gate? The catalog says so
/// (`CommandMetadata::picks_own_project`): `update_pcb_from_schematic`
/// (#2470) takes the active project's board, or the one project's when none
/// is active, and refuses with the boards to name otherwise (Caner,
/// 2026-11-25).
pub(crate) fn picks_its_own_project(command: &AppCommandId) -> bool {
    crate::command::catalog::metadata_for(command).is_some_and(|meta| meta.picks_own_project)
}

impl Signex {
    /// Run `command` from the operands in `args`: its registered handler
    /// (`Signex::commands`). A command with no handler, the window's own
    /// included, is refused. One that names its document (`document`) is
    /// run on that document, with ids made unique first and without the
    /// active tab's enablement; one that [picks its own
    /// project](picks_its_own_project) runs without that gate but not past a
    /// full-window surface (#3175); any other is behind the same enablement
    /// gate as a dispatch.
    pub(crate) fn run_operands(&mut self, command: &AppCommandId, args: &CommandArgs) -> Ran {
        run_operands(self, command, args)
    }
}

fn run_operands(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) -> Ran {
    let route = match app.commands.route(command.as_str()) {
        None | Some(CommandRoute::GuiOnly) => return refused(NOT_RUN),
        Some(route) => *route,
    };
    if names_its_document(command) || args.operand("document").is_some() {
        app.reconcile_document_ids();
    } else if picks_its_own_project(command) {
        if let Some(refusal) = app.surface_refusal(command, None) {
            return (refusal, Task::none());
        }
    } else if let Some(reason) = enablement::disabled_reason(command, &app.command_context(None)) {
        let outcome = CommandOutcome::Disabled {
            reason: reason.into(),
        };
        return (outcome, Task::none());
    }
    // A snippet or template named by name is looked up in a listing
    // read first; the command runs again on it (#3756).
    if let Some(listing) = app.list_reuse_first(command, args) {
        return listing;
    }
    // What its checks read from disk is read off the UI thread first, and
    // the command runs when that lands (#2199).
    if let Some(deferred) = app.defer_for_reads(command, args) {
        return deferred;
    }
    app.document_state.agent_edits.project_wanted.set(false);
    // The socket only: a headless run has no person, and its own `undo`
    // refuses a grouped agent step (docs/AGENT_EDITS.md, "Origin").
    let ran = if app.agent.serving && agent::runs_as_one_step(command) {
        agent::run_as_one_step(app, command, args, route, StepOrigin::Socket)
    } else {
        run_route(app, route, args)
    };
    // A check found that it needs the project's closed sheets: it refused
    // with nothing applied; read them and run the command again.
    if app.document_state.agent_edits.project_wanted.take()
        && matches!(ran.0, CommandOutcome::Disabled { .. })
        && let Some(deferred) = app.defer_for_project(command, args)
    {
        return deferred;
    }
    ran
}

pub(crate) fn refused(reason: impl Into<String>) -> Ran {
    (CommandOutcome::disabled(reason), Task::none())
}
