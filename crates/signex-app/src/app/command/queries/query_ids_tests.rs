//! Which ids are queries, pinned. A query is refused in a window, open to an
//! agent and may name no document, so an id that joins or leaves this set
//! changes who can reach it. The checks among them are pinned by the `check`
//! rows of `command/parity/testdata/parity.golden.tsv`.

use super::query_command_ids;

/// Sorted.
const QUERIES: [&str; 55] = [
    "board_panel",
    "board_status",
    "bom_lines",
    "check_board_against_schematic",
    "check_drc",
    "check_erc",
    "check_requirements",
    "compare_variants",
    "describe",
    "document_info",
    "find_items",
    "find_similar_items",
    "get_schematic_layout_rules",
    "layout_plan_get",
    "layout_plan_status",
    "list_annotations",
    "list_diff_pairs",
    "list_documents",
    "list_image_assets",
    "list_modules",
    "list_snippets",
    "list_templates",
    "measure_board",
    "notebook_attachments",
    "notebook_measurements",
    "notebook_timeline",
    "project_checklist",
    "project_checklist_link_choices",
    "project_settings",
    "query_block_diagram",
    "query_board_nets",
    "query_bom",
    "query_cross_references",
    "query_document_holders",
    "query_footprint_assignments",
    "query_library",
    "query_net_ties",
    "query_pins",
    "query_power_tree",
    "query_provenance",
    "query_rail_budget",
    "query_timing_diagrams",
    "query_unrouted_connections",
    "read_document",
    "render_view",
    "resolve",
    "rules_conflicts",
    "rules_effective",
    "rules_explain",
    "rules_get",
    "rules_list",
    "rules_matrix_get",
    "rules_preset_diff",
    "search_parts",
    "variant_bom",
];

#[test]
fn the_query_ids_are_these() {
    let mut ids: Vec<&str> = query_command_ids().collect();
    ids.sort_unstable();
    assert_eq!(ids, QUERIES);
}
