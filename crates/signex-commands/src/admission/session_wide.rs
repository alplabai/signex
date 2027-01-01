//! The session-wide commands (ADR-0008 D13, l.409), by id until the catalog
//! carries a flag: they need the ceiling's session-wide flag. Where D13
//! leaves the extent open, the list takes the fail-closed reading (ADR-0008
//! l.3): every catalog command that writes what `project_settings` answers
//! with, or a rule. Branch switch, project move and History restore have no
//! catalog command yet (#3729).

/// Save All; the project's settings, section by section as
/// `project_settings` answers them; and every rule of the project and its
/// boards.
pub const SESSION_WIDE: &[&str] = &[
    "save_all",
    // Sheets: the project's sheet list and order.
    "project_move_sheet",
    "new_schematic_sheet",
    "create_sheet_from_sheet_symbol",
    "add_table_of_contents",
    // Variants.
    "project_add_variant",
    "project_rename_variant",
    "project_remove_variant",
    "project_set_active_variant",
    "project_set_default_variant",
    "project_set_variant_fit",
    "project_set_variant_alternate",
    "project_set_variant_override",
    "project_duplicate_variant",
    "toggle_part_fit",
    // Libraries.
    "project_move_library",
    "new_library",
    "import_library",
    // Annotation and version control.
    "project_set_annotate_undo",
    "project_set_annotate_numbering",
    "project_set_version_control",
    // The board coordinate limit of every board of the project (#4227).
    "project_set_board_coordinate_limit",
    // Requirements.
    "project_add_requirement",
    "project_set_requirement",
    "project_remove_requirement",
    "project_enable_requirement",
    // Fonts.
    "project_add_font",
    "project_remove_font",
    "project_set_font_license",
    // Design rules and constraint sets.
    "rules_add",
    "rules_set",
    "rules_remove",
    "rules_enable",
    "rules_matrix_set",
    "rules_set_create",
    "rules_set_edit",
    "rules_set_apply",
    "rules_set_unapply",
    "rules_preset_apply",
    // Net classes and their rules.
    "add_net_class",
    "rename_net_class",
    "delete_net_class",
    "set_net_class_rules",
    "assign_net_class",
    "assign_board_net_class",
    // Power rails.
    "project_set_rail",
    // Schematic layout rules: sheet rules and keepouts, net drawing
    // policies, modules.
    "set_sheet_rule",
    "add_sheet_keepout",
    "remove_sheet_keepout",
    "resize_sheet_keepout",
    "set_net_drawing_policy",
    "create_module",
    "rename_module",
    "set_module_core",
    "add_module_members",
    "remove_module_members",
    "delete_module",
    // Board rules: teardrops and length matching.
    "set_teardrop_rule",
    "set_length_group",
    "remove_length_group",
    // Exceptions to the checks' rules, and the directives that set rules on
    // a sheet: No ERC, net parameters, net ties, and the #2420 directives
    // (`docs/SCHEMATIC_DIRECTIVES.md`): a Net Blanket's net class and ERC
    // exclusions, a Compile Mask taking its contents out of the netlist and
    // ERC, a Differential Pair's diff-pair class. Deleting such a directive
    // with the generic `delete` also changes a rule, which an id list cannot
    // see (#3729).
    "waive_drc_violation",
    "unwaive_drc_violation",
    "edit_no_erc_rules",
    "place_no_erc",
    "place_parameter_set",
    "set_net_tie",
    "place_blanket",
    "edit_blanket",
    "place_compile_mask",
    "place_diff_pair",
];

pub fn is_session_wide(id: &str) -> bool {
    SESSION_WIDE.contains(&id)
}
