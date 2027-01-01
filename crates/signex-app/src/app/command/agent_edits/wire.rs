//! Which commands may be in the edit list of `apply_edits` (#2178). The list
//! as text is `signex_commands::agent`.

use crate::app::Signex;
use crate::app::command::operand_handlers::{AppCommands, operand_route};
use crate::app::state::commands::sheet_table::EMPTY_TABLE;
use crate::command::catalog::{CommandMetadata, NETWORK_READ_GRANT, OperandKind};
use crate::keymap::AppCommandId;

/// Commands that edit a sheet and still may not be in the list, and why.
/// Everything else is derived from the catalog (`edit_refusal`).
const PROJECT_WIDE: &[(&str, &str)] = &[
    (
        "assign_net_class",
        "it writes the project's net classes, which no sheet's undo step covers",
    ),
    (
        "update_pcb_from_schematic",
        "it edits the project's board, which no sheet's undo step covers; run it as its own command",
    ),
    // #4418 (Hakan, 2026-12-30).
    ("add_sheet_table", EMPTY_TABLE),
    // #2470: numbering runs over the whole project or its board.
    (
        "annotate_schematic_quietly",
        "it numbers the whole project, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "force_annotate_all_schematics",
        "it numbers the whole project, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "back_annotate_schematics",
        "it edits the project's sheets from its board, which no sheet's undo step covers; run it as its own command",
    ),
    ("reannotate_board", BOARD_EDIT),
    ("flip_selection", BOARD_EDIT),
    // #2462: one board step and one schematic undo group of its own.
    (
        "apply_board_schematic_differences",
        "it edits the project's board and sheets, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "rules_add",
        "it writes the project's rule set, which no sheet's undo step covers",
    ),
    (
        "rules_set",
        "it writes the project's rule set, which no sheet's undo step covers",
    ),
    (
        "rules_remove",
        "it writes the project's rule set, which no sheet's undo step covers",
    ),
    (
        "rules_enable",
        "it writes the project's rule set, which no sheet's undo step covers",
    ),
    // #2400: the board Net Classes panel's edits of the project table.
    (
        "add_net_class",
        "it writes the project's net classes, which no sheet's undo step covers",
    ),
    (
        "rename_net_class",
        "it writes the project's net classes, which no sheet's undo step covers",
    ),
    (
        "delete_net_class",
        "it writes the project's net classes, which no sheet's undo step covers",
    ),
    (
        "set_net_class_rules",
        "it writes the project's net classes, which no sheet's undo step covers",
    ),
    (
        "assign_board_net_class",
        "it writes the project's net classes, which no sheet's undo step covers",
    ),
    // #2399: a waiver is board data; no sheet's undo step covers it.
    (
        "waive_drc_violation",
        "it edits the board, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "unwaive_drc_violation",
        "it edits the board, which no sheet's undo step covers; run it as its own command",
    ),
    // #2940: the DRC fixes are one step of their own on the board.
    ("fix_drc_violation", BOARD_EDIT),
    ("fix_drc", BOARD_EDIT),
    // #2401, #2407: board edits, each its own step on the board it names.
    ("set_layer_stack", BOARD_EDIT),
    ("lock_board_items", BOARD_EDIT),
    ("unlock_board_items", BOARD_EDIT),
    ("set_via_span", BOARD_EDIT),
    // #2585, #2797: a pair's width and the length-matching groups.
    ("set_diff_pair_width", BOARD_EDIT),
    ("set_length_group", BOARD_EDIT),
    ("remove_length_group", BOARD_EDIT),
    // #4331: a board's mechanical layer pairs.
    ("set_mechanical_pair", BOARD_EDIT),
    ("set_layer_sizes", BOARD_EDIT),
    ("set_pad_shape", BOARD_EDIT),
    ("set_pour_corners", BOARD_EDIT),
    ("set_pour_fill", BOARD_EDIT),
    ("set_pour_thermal_relief", BOARD_EDIT),
    ("set_pad_thermal_relief", BOARD_EDIT),
    // #2408, #2409: the board Tools edits are board steps of their own.
    ("stitch_vias", BOARD_EDIT),
    ("add_teardrops", BOARD_EDIT),
    ("remove_teardrops", BOARD_EDIT),
    ("remove_unused_pad_shapes", BOARD_EDIT),
    ("restore_pad_shapes", BOARD_EDIT),
    ("set_teardrop_rule", BOARD_EDIT),
    ("set_pad_teardrop", BOARD_EDIT),
    ("set_pour_properties", BOARD_EDIT),
    ("gloss_selected_routes", BOARD_EDIT),
    // Layer colours are saved with the board (2026-11-18): a board step.
    ("set_layer_color", BOARD_EDIT),
    ("reset_layer_colors", BOARD_EDIT),
    ("reset_board_origin", BOARD_EDIT),
    // #4418: the edits of the board's click tools, each a board step.
    ("add_board_arc", BOARD_EDIT),
    ("add_board_dimension", BOARD_EDIT),
    ("add_board_pad", BOARD_EDIT),
    ("add_board_string", BOARD_EDIT),
    ("move_board_origin", BOARD_EDIT),
    ("slice_board_pours", BOARD_EDIT),
    ("board_shape_from_selection", BOARD_EDIT),
    ("set_board_outline", BOARD_EDIT),
    ("keepout_from_selection", BOARD_EDIT),
    ("arrange_in_box", BOARD_EDIT),
    // #2506: it refills the board's unfilled pours as one board step.
    ("repour_all", BOARD_EDIT),
    // #2470: each route or via from operands is one step on the board.
    ("place_board_via", BOARD_EDIT),
    ("place_board_track", BOARD_EDIT),
    ("place_board_route", BOARD_EDIT),
    ("place_board_diff_pair", BOARD_EDIT),
    ("place_board_quick_route", BOARD_EDIT),
    ("place_board_multi_route", BOARD_EDIT),
    // #2470: each area tool adds one zone as a board step of its own.
    ("place_board_fill", BOARD_EDIT),
    ("place_board_region", BOARD_EDIT),
    ("place_board_polygon_pour", BOARD_EDIT),
    ("place_board_keepout", BOARD_EDIT),
    ("place_board_pour_cutout", BOARD_EDIT),
    (
        "rules_matrix_set",
        "it writes the project's rule set, which no sheet's undo step covers",
    ),
    (
        "rules_set_create",
        "it writes the project's rule set, which no sheet's undo step covers",
    ),
    (
        "rules_set_edit",
        "it writes the project's rule set, which no sheet's undo step covers",
    ),
    (
        "rules_set_apply",
        "it writes the project's rule set, which no sheet's undo step covers",
    ),
    (
        "rules_set_unapply",
        "it writes the project's rule set, which no sheet's undo step covers",
    ),
    (
        "rules_preset_apply",
        "it writes the project's rule set, which no sheet's undo step covers",
    ),
    (
        "add_board_graphic",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "set_board_graphic",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "set_board_string",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "set_footprint_text",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    // #2838: a symbol has its own editor's undo stack.
    ("symbol_draw_elliptical_arc", SYMBOL_EDIT),
    ("symbol_draw_bezier", SYMBOL_EDIT),
    ("symbol_draw_round_rectangle", SYMBOL_EDIT),
    ("symbol_draw_pie", SYMBOL_EDIT),
    // #2817: one undo step on the symbol file it names.
    (
        "edit_symbol_pins",
        "it edits a library symbol, which no sheet's undo step covers; run it as its own command",
    ),
    // #2936: a footprint placed by id; a list form (`ids`) is one board step.
    (
        "set_footprint_position",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "set_footprint_rotation",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "set_footprint_side",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    // #2937: the swap edits the board and its linked sheets together; an
    // assignment reads the footprint's pads from its library first.
    (
        "change_footprint",
        "it edits the board and its sheet together; run it as its own command",
    ),
    (
        "assign_footprint",
        "it reads the footprint from its library first; run it as its own command",
    ),
    // #2457, #2941: each rooms command is one step on the board.
    ("place_board_room", BOARD_EDIT),
    ("create_rooms_from_sheets", BOARD_EDIT),
    ("arrange_in_room", BOARD_EDIT),
    ("auto_place", BOARD_EDIT),
    ("set_board_room", BOARD_EDIT),
    // #3013: a footprint's pads, on the footprint's own undo stack.
    ("footprint_move_pads", FOOTPRINT_EDIT),
    ("footprint_align_pads", FOOTPRINT_EDIT),
    // #3720: a sketch drag owes its solve, which an edit list cannot wait on.
    ("footprint_sketch_move", FOOTPRINT_EDIT),
    // #3013: the update lands when the library symbols are read, one step
    // per updated symbol.
    (
        "apply_library_updates",
        "it reads the libraries off the UI thread and lands later, one step per symbol; run it as its own command",
    ),
    // #2389: length tuning lands on the named board's own undo stack.
    (
        "tune_net_length",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "tune_diff_pair",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "panelize_board",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "remove_board_panel",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "set_board_panel",
        "it edits a board, which no sheet's undo step covers; run it as its own command",
    ),
    // #2942: the layout plan is board data, a board step of its own.
    ("layout_plan_set", BOARD_EDIT),
    (
        "swap_pins",
        "it edits the board and its sheet together; run it as its own command",
    ),
    (
        "swap_gates",
        "it edits the board and its sheet together; run it as its own command",
    ),
    (
        "place_board_reuse_block",
        "it edits the project's board, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "project_move_sheet",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_add_variant",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_rename_variant",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_remove_variant",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_active_variant",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_default_variant",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_variant_fit",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_variant_alternate",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_variant_override",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_duplicate_variant",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_move_library",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_annotate_undo",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_annotate_numbering",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_board_coordinate_limit",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_version_control",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_add_requirement",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_requirement",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_remove_requirement",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_enable_requirement",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_start_checklist",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_add_checklist_item",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_checklist_item",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_checklist_state",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_remove_checklist_item",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_reset_checklist",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    // #2665: the copy it pastes is the person's in this window, not the
    // agent's.
    (
        "smart_paste",
        "it pastes the person's copy in this window, which a command client did not make",
    ),
    // #2795: the insert lands in the notebook tab's text, not on a sheet.
    (
        "notebook_insert",
        "it edits the project's Design Notebook, which no sheet's undo step covers; run it as its own command",
    ),
    // Mockup row 196: a reference fix edits the notebook tab's text too.
    (
        "notebook_fix_reference",
        "it edits the project's Design Notebook, which no sheet's undo step covers; run it as its own command",
    ),
    (
        "project_remove_font",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_font_license",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "project_set_rail",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    // #3666: the layout rules are the project's rule set, the modules its
    // settings.
    ("set_net_drawing_policy", LAYOUT_RULE_EDIT),
    ("set_sheet_rule", LAYOUT_RULE_EDIT),
    ("add_sheet_keepout", LAYOUT_RULE_EDIT),
    ("remove_sheet_keepout", LAYOUT_RULE_EDIT),
    ("resize_sheet_keepout", LAYOUT_RULE_EDIT),
    ("create_module", MODULE_EDIT),
    ("rename_module", MODULE_EDIT),
    ("set_module_core", MODULE_EDIT),
    ("add_module_members", MODULE_EDIT),
    ("remove_module_members", MODULE_EDIT),
    ("delete_module", MODULE_EDIT),
    // #2938: a BOM line's alternates are project settings.
    (
        "bom_add_alternate",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "bom_remove_alternate",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
    (
        "bom_set_alternate_order",
        "it writes the project's settings, which no sheet's undo step covers",
    ),
];

const BOARD_EDIT: &str =
    "it edits a board, which no sheet's undo step covers; run it as its own command";

const SYMBOL_EDIT: &str =
    "it edits a symbol, which no sheet's undo step covers; run it as its own command";

const FOOTPRINT_EDIT: &str =
    "it edits a footprint, which no sheet's undo step covers; run it as its own command";

const LAYOUT_RULE_EDIT: &str =
    "it writes the project's rule set, which no sheet's undo step covers";

const MODULE_EDIT: &str = "it writes the project's settings, which no sheet's undo step covers";

/// Commands an agent runs as their own labelled step but an edit list does
/// not carry yet: whether a list may carry them is not decided
/// (docs/DECISIONS.md).
const NOT_YET_IN_LISTS: &[&str] = &[
    // #1261: a schematic swap is its own step until a list is decided.
    "swap_schematic_pins",
    "swap_schematic_gates",
    // #1114: a rich note's Apply runs as its own step until a list carrying
    // it is decided (Caner, 2026-11-27).
    "apply_rich_note_edit",
];

/// The commands of a list whose handler has not moved to the core, each with
/// what it writes. A preview runs them through that handler on the copy of its
/// sheet; they make no plan, so `CopyRun::takes` cannot look at one. Every row
/// needs a case in `old_handlers_tests.rs`, and goes when its command moves.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the run on a copy refuses every other old handler next (#2326)"
    )
)]
pub(super) const OLD_HANDLERS_ON_A_COPY: &[(&str, &str)] = &[
    ("change_component", "the part on the sheet"),
    ("place_component", "a part on the sheet"),
    (
        "place_sheet_symbol",
        "a sheet symbol on the sheet, not its file",
    ),
    ("place_snippet", "the snippet's objects on the sheet"),
    (
        "set_object_position",
        "the object and the wires that follow it",
    ),
    (
        "set_object_rotation",
        "the object and the wires that follow it",
    ),
    ("set_object_text", "the object's text"),
    ("set_part_text", "how a part's text is shown"),
    ("set_sheet_variable", "the sheet's variables"),
    ("set_symbol_parameter", "the part's parameter"),
    (
        "sync_sheet_entries",
        "the sheet symbol's entries; or the ports of its child sheet, which joins the step, so a preview is refused and the child rolled back",
    ),
];

/// Commands a list carries on a sheet that also edit a board their
/// `document` names (#2877): a list step naming a board is refused.
const SHEET_OR_BOARD: &[&str] = &[
    "align_bottom",
    "align_horizontal_centers",
    "align_left",
    "align_right",
    "align_to_grid",
    "align_top",
    "align_vertical_centers",
    "delete_selection",
    "distribute_horizontally",
    "distribute_vertically",
    "flip_selected_x",
    "flip_selected_y",
    "mirror_x",
    "mirror_y",
    "rotate_clockwise",
    "rotate_counterclockwise",
    "rotate_selection",
    "rotate_selection_cw",
];

/// Why a list step of `command` whose `document` names a board is refused,
/// or `None` when the command acts on sheets only (the sheet check then
/// refuses the board in its own words).
pub(super) fn board_step_refusal(command: &AppCommandId) -> Option<String> {
    let id = command.as_str();
    SHEET_OR_BOARD
        .contains(&id)
        .then(|| format!("`{id}` on a board is refused in edits: {BOARD_EDIT}"))
}

/// Why `command` may not be one of the edits of a list `app` runs, or `None`
/// when it may: it must be an undoable edit of a document that runs headless
/// through an operand handler the app registered, and touch nothing outside
/// that one sheet's engine.
pub fn edit_refusal(app: &Signex, command: &AppCommandId) -> Option<String> {
    list_refusal(&app.commands, command)
}

/// [`edit_refusal`] for the commands registered in `commands`.
pub(in crate::app::command) fn list_refusal(
    commands: &AppCommands,
    command: &AppCommandId,
) -> Option<String> {
    let id = command.as_str();
    step_refusal(commands, command).or_else(|| {
        NOT_YET_IN_LISTS
            .contains(&id)
            .then(|| format!("`{id}` runs as its own command; an edit list does not carry it yet"))
    })
}

/// Why an agent's run of `command` is not one labelled undo step, or `None`
/// when it is: [`edit_refusal`] without the commands a list does not carry
/// yet.
pub(super) fn step_refusal(commands: &AppCommands, command: &AppCommandId) -> Option<String> {
    let id = command.as_str();
    // The row of an extension's command declares no edit and no operands, and
    // the list may be a socket client's, which is not told whether the
    // extension is installed.
    let row = commands.row(id).filter(|_| !command.is_extension());
    let Some(meta) = row else {
        return Some(format!("`{id}` is not a command"));
    };
    if id == "apply_edits" {
        return Some("`apply_edits` cannot be one of its own edits".to_string());
    }
    if let Some(why) = flag_refusal(meta) {
        return Some(why);
    }
    if operand_route(commands, command).is_none() {
        return Some(format!("`{id}` has no operand form yet"));
    }
    // An edit list comes from an agent, which has no file read for it
    // (`place_design_block`, `import_graphics`, #1667).
    if meta.operands.iter().any(|op| op.kind == OperandKind::Path) {
        return Some(format!(
            "`{id}` takes a file path; an edit list does not read a file it names"
        ));
    }
    PROJECT_WIDE
        .iter()
        .find(|(held, _)| *held == id)
        .map(|(_, why)| format!("`{id}` is refused in edits: {why}"))
}

/// Why the catalog flags of `meta` keep it out of an agent's labelled step,
/// or `None`. A step never reaches the network (#3065): an edit carries no
/// grants of its own, so the request path's `network-read` check cannot run
/// per step.
fn flag_refusal(meta: &CommandMetadata) -> Option<String> {
    let id = meta.id;
    if meta.is_gui_only() {
        return Some(format!("`{id}` is not runnable headless"));
    }
    if signex_commands::capability::reaches_network(meta) {
        return Some(format!(
            "`{id}` reads from the network; an edit list does not carry it (run it as its own command with the `{NETWORK_READ_GRANT}` grant)"
        ));
    }
    if !meta.flags.mutates_doc {
        return Some(format!(
            "`{id}` does not edit a document in memory (queries, save, open and close run as their own commands)"
        ));
    }
    if !meta.flags.undoable {
        return Some(format!(
            "`{id}` steps the history; a command client takes back its own step with `revert`"
        ));
    }
    None
}

/// The ids an edit list may carry, in catalog order.
#[cfg(test)]
pub(crate) fn editable_ids(commands: &AppCommands) -> Vec<&'static str> {
    crate::command::catalog::all_command_ids()
        .filter(|id| AppCommandId::new(*id).is_ok_and(|id| list_refusal(commands, &id).is_none()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::command::built_in_commands;

    fn id(name: &str) -> AppCommandId {
        AppCommandId::new(name).unwrap()
    }

    fn built_in() -> AppCommands {
        built_in_commands().expect("no built-in id is registered twice")
    }

    /// #3065: an undoable edit that reads from the network is never a step of
    /// an edit list, whose edits carry no `network-read` grant; the same edit
    /// offline is let through by the flags.
    #[test]
    fn an_edit_that_reads_from_the_network_is_not_a_step() {
        let online = CommandMetadata {
            id: "network_edit",
            category: "edit",
            flags: crate::command::catalog::CommandFlags::MUTATES,
            needs_network: true,
            ..CommandMetadata::DEFAULT
        };
        let why = flag_refusal(&online).expect("refused");
        assert!(
            why.contains("`network_edit` reads from the network"),
            "{why}"
        );
        assert!(why.contains("`network-read`"), "{why}");
        let offline = CommandMetadata {
            needs_network: false,
            ..online
        };
        assert_eq!(flag_refusal(&offline), None);
    }

    /// The set is derived from the catalog; this pins it so a command that
    /// gains an operand handler is decided here, not by accident.
    #[test]
    fn the_editable_commands_are_the_sheet_placements_and_net_colours() {
        let expected = [
            // #4418: the edits of the sheet's click tools.
            "add_bus_entry",
            "add_harness_connector",
            "add_harness_entry",
            "add_harness_wire",
            "add_sheet_drawing",
            // #2326; a step naming a board is refused (`board_step_refusal`).
            "align_bottom",
            "align_horizontal_centers",
            "align_left",
            "align_right",
            "align_to_grid",
            "align_top",
            "align_vertical_centers",
            "autoplace_fields",
            // #3522: a timing lane bound to a net, by diagram `uuid`.
            "bind_timing_lane",
            // #2796: the block diagram edits (DECISIONS, "Block diagram
            // tab", point 8).
            "block_add",
            "block_group",
            "block_group_set",
            "block_link",
            "block_link_set",
            "block_port_add",
            "block_port_remove",
            "block_remove",
            "block_set",
            "block_ungroup",
            "block_unlink",
            // #2877: the drawing order and Delete, by explicit `ids`.
            "bring_drawings_forward",
            "bring_drawings_to_front",
            // #2326: the drawing order of any objects, by explicit `ids`.
            "bring_to_front",
            // #1297: its library row is read with the list, as for
            // `place_component`.
            "change_component",
            "clear_all_net_colors",
            "color_net",
            // #2877; a step naming a board is refused (`board_step_refusal`).
            "delete_selection",
            "distribute_horizontally",
            "distribute_vertically",
            "draw_bus",
            // #1267: the curve drawings, placements like the rectangle.
            "draw_ellipse",
            "draw_elliptical_arc",
            "draw_graphic_line",
            "draw_line",
            "draw_rectangle",
            "draw_round_rectangle",
            "draw_wire",
            "edit_blanket",
            "edit_no_erc_rules",
            "flip_selected_x",
            "flip_selected_y",
            "mirror_x",
            "mirror_y",
            "move_to_front",
            // #2836: the dimension tools from their operands.
            "place_aligned_dimension",
            "place_blanket",
            "place_bus",
            "place_compile_mask",
            "place_component",
            "place_diff_pair",
            "place_global_label",
            "place_hierarchical_label",
            "place_junction",
            // #2836: the dimension tools from their operands, as the other
            // sheet placements.
            "place_linear_dimension",
            "place_local_net_label",
            "place_net_label",
            "place_no_connect",
            "place_no_erc",
            "place_parameter_set",
            "place_power_symbol",
            "place_sheet_entry",
            "place_sheet_symbol",
            // #1283: a saved snippet by name, its file read with the list's.
            "place_snippet",
            "place_text",
            "place_text_string",
            // #3522 W5: a timing diagram and its Properties, one step each.
            "place_timing_diagram",
            "place_wire",
            // The sheet's bare pin touches get their dots.
            "repair_pin_junctions",
            "rotate_clockwise",
            "rotate_counterclockwise",
            "rotate_selection",
            "rotate_selection_cw",
            "send_drawings_backward",
            "send_drawings_to_back",
            "send_to_back",
            // #1116: one field of a placed image.
            "set_image",
            // #1277: a part made a net tie or an ordinary part.
            "set_net_tie",
            "set_object_position",
            "set_object_rotation",
            // #2953: a designator only on the sheet in view.
            "set_object_text",
            // #4070: a part's designator, value or parameter text.
            "set_part_text",
            "set_sheet_symbol_size",
            "set_sheet_variable",
            "set_symbol_parameter",
            // #1114: a text note's Format row.
            "set_text_note_format",
            // #1114: a rich note's Frame and Size sections.
            "set_text_note_frame",
            "set_text_note_size",
            "set_timing_diagram",
            "split_wire",
            // #1276; `to_sheet` brings the child into the list's step (#2501).
            "sync_sheet_entries",
            "sync_sheet_pins",
        ];
        let mut found = editable_ids(&built_in());
        found.sort_unstable();
        assert_eq!(found, expected);
    }

    /// #1261: an agent's own run of a schematic swap is one labelled undo
    /// step, though a list does not carry it yet.
    #[test]
    fn the_swaps_run_as_one_step_outside_a_list() {
        let commands = built_in();
        for command in NOT_YET_IN_LISTS {
            assert!(
                super::super::runs_as_one_step(&commands, &id(command)),
                "{command}"
            );
            assert!(list_refusal(&commands, &id(command)).is_some(), "{command}");
        }
    }

    /// #2877: an agent's own run of the drawing order or Delete is one
    /// labelled undo step, and a list carries them too; Delete also acts on
    /// a board, as the commands beside it do, which a list step may not name.
    #[test]
    fn the_drawing_order_and_delete_run_as_one_step_in_a_list_too() {
        let commands = built_in();
        for command in [
            "bring_drawings_forward",
            "bring_drawings_to_front",
            "send_drawings_backward",
            "send_drawings_to_back",
            "bring_to_front",
            "move_to_front",
            "send_to_back",
            "delete_selection",
        ] {
            assert!(
                super::super::runs_as_one_step(&commands, &id(command)),
                "{command}"
            );
            assert_eq!(list_refusal(&commands, &id(command)), None, "{command}");
            let board = board_step_refusal(&id(command));
            assert_eq!(board.is_some(), command == "delete_selection", "{command}");
        }
        for command in SHEET_OR_BOARD {
            assert!(
                super::super::runs_as_one_step(&commands, &id(command)),
                "{command}"
            );
            let reason = board_step_refusal(&id(command)).unwrap();
            assert!(reason.contains(BOARD_EDIT), "{reason}");
        }
        assert_eq!(board_step_refusal(&id("place_junction")), None);
    }

    #[test]
    fn queries_history_files_and_project_data_are_refused_with_a_reason() {
        let commands = built_in();
        for (command, needle) in [
            ("read_document", "does not edit a document"),
            ("undo", "steps the history"),
            ("redo", "steps the history"),
            ("revert", "steps the history"),
            ("save_document", "does not edit a document"),
            ("close_active_document", "does not edit a document"),
            ("open_document", "does not edit a document"),
            ("apply_edits", "its own edits"),
            ("assign_net_class", "net classes"),
            ("update_pcb_from_schematic", "edits the project's board"),
            ("tune_net_length", "edits a board"),
            ("tune_diff_pair", "edits a board"),
            ("toggle_properties_panel", "not runnable headless"),
            ("place_design_block", "takes a file path"),
            ("import_graphics", "takes a file path"),
            ("create_sheet_symbol_from_sheet", "takes a file path"),
            ("set_layer_color", "edits a board"),
            ("reset_layer_colors", "edits a board"),
            ("reset_board_origin", "edits a board"),
            ("repour_all", "edits a board"),
            ("place_board_route", "edits a board"),
            ("place_board_via", "edits a board"),
            ("set_board_origin", "not runnable headless"),
            // #2817: a symbol file's pins, on its own undo stack.
            ("edit_symbol_pins", "edits a library symbol"),
            // #1261: a schematic swap runs on its own.
            ("swap_schematic_pins", "does not carry it yet"),
            ("swap_schematic_gates", "does not carry it yet"),
            // #2665: the copy is the person's.
            ("smart_paste", "the person's copy"),
            ("add_sheet_table", "no command fills its cells"),
        ] {
            let reason =
                list_refusal(&commands, &id(command)).unwrap_or_else(|| panic!("{command}"));
            assert!(reason.contains(needle), "{command}: {reason}");
        }
    }
}
