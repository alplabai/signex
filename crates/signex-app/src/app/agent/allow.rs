//! Which commands the agent channel accepts (#1924), derived from the command
//! catalog: the #2172 queries, and a command that names its document with the
//! `document` operand and no file path (`apply_edits` and `revert` are two of
//! them), plus the window-layout commands (#2249), the writers whose path
//! stays inside the project (#2470) and the open of a project document
//! (#4147). Everything else is refused with the reason. See
//! `docs/AGENT_SOCKET.md`, "Allowlist".

use crate::app::command::AppCommands;
use crate::app::state::commands::sheet_table::EMPTY_TABLE;
use crate::command::catalog::{
    CatalogTextExt, CommandMetadata, NETWORK_READ_GRANT, OperandKind, names_its_objects_or_none,
};
use crate::keymap::AppCommandId;

/// Commands that name a document and are still the person's: their undo
/// stack is theirs, and an agent takes back its own step with `revert`.
/// `consistency` in the tests keeps this list to ids the catalog has.
pub(super) const PERSON_ONLY: &[&str] = &["undo", "redo"];

/// The window-layout commands (#2249, #2470): they name no document and act
/// on the main window's layout, its view or its dock, open to agents by the
/// maintainer's rule that everything is AI-controllable. Each answers with
/// what it left (`window_layout.rs`). `view_rotate` turns the view of the
/// board it names in the window that shows it (#2550, Caner 2026-11-27).
pub(super) const WINDOW_LAYOUT: &[&str] = &[
    "tile_windows_horizontally",
    "tile_windows_vertically",
    "untile_documents",
    // Mockup row 207: the document area's panes.
    "split_pane_right",
    "split_pane_down",
    "open_second_view",
    "tile_windows_grid",
    "move_tab_to_other_pane",
    "close_pane",
    "sync_pane_zoom",
    "equalize_panes",
    "zoom_to_fit",
    "set_dock_panel",
    "view_rotate",
];

/// Commands whose `document` is optional in the catalog, for a script's old
/// call, but which the channel takes only with it named: the agent gate
/// (`check_agent_document`) refuses them without one. `update_pcb_from_schematic`
/// takes the active project's board elsewhere (Caner, 2026-11-25), never here.
/// `run_drc` runs on the board in view elsewhere, and on the channel only on
/// the board it names (#4123).
pub(super) const DOCUMENT_NAMED_ON_CHANNEL: &[&str] = &[
    "update_pcb_from_schematic",
    "annotate_schematic_quietly",
    "run_drc",
];

/// The one query that may name an open project file as its `document`
/// (#3067): a project's own undo steps are on no sheet of it. Every other
/// command names a project by one of its documents.
pub(super) const NAMES_PROJECT_FILE: &[&str] = &["query_provenance"];

/// Commands that write files into a `path` (#2470): on the channel the path
/// must lie inside the folder of the named document's project
/// (`write_target.rs`), and the write is confined there again when it runs.
pub(super) const WRITES_IN_PROJECT: &[&str] = &[
    "export_board_pdf",
    "export_board_report",
    "fabrication_outputs",
];

/// The command whose `path` names an existing sheet or board of an open
/// project to open, behind the person's tab unless it says `behind=false`
/// (#4147). The gate resolves the path as it resolves a `document`
/// (`document_gate.rs`), so nothing outside the open projects is read.
pub(super) const OPENS_IN_PROJECT: &[&str] = &["open_document"];

/// A window-only command and the form the channel takes in its place.
const CHANNEL_FORM: &[(&str, &str)] = &[("annotate_schematic", "annotate_schematic_quietly")];

/// Why an extension's command is refused on the agent channel.
pub(super) const EXTENSION_COMMANDS_CLOSED: &str =
    "extension commands are not open to the agent socket in version 1";

/// Is `command` one of [`WINDOW_LAYOUT`]?
pub(in crate::app) fn is_window_layout(command: &AppCommandId) -> bool {
    WINDOW_LAYOUT.contains(&command.as_str())
}

/// Does the window-layout `command` name its document (the board whose view
/// it turns), so the document gate checks it like any other (#2550)?
pub(super) fn names_its_view(command: &AppCommandId) -> bool {
    command.as_str() == "view_rotate"
}

/// Is `id` a window-layout command, which the channel takes though it only
/// works in a window? `signex-cli run --attach` lets it through (#2470).
pub fn is_agent_window_command(id: &str) -> bool {
    WINDOW_LAYOUT.contains(&id)
}

/// Does the channel take `id` only with its optional `document` named
/// ([`DOCUMENT_NAMED_ON_CHANNEL`], and the commands that act on the selection
/// or on the objects named)? `signex-cli run --attach` then sends it as a
/// command, not as an edit of `apply_edits`.
pub fn names_document_on_channel(id: &str) -> bool {
    DOCUMENT_NAMED_ON_CHANNEL.contains(&id) || names_its_objects_or_none(id)
}

/// Does `id` write into its `path` inside the project ([`WRITES_IN_PROJECT`])?
pub(super) fn writes_in_project(id: &str) -> bool {
    WRITES_IN_PROJECT.contains(&id)
}

/// Does `id` open the project document its `path` names
/// ([`OPENS_IN_PROJECT`])?
pub(super) fn opens_in_project(id: &str) -> bool {
    OPENS_IN_PROJECT.contains(&id)
}

/// Why `command` is not on the agent channel, or `None` when it is. Its row,
/// and whether it is a query, are what `commands` says.
pub(super) fn refusal(commands: &AppCommands, command: &AppCommandId) -> Option<String> {
    let id = command.as_str();
    // Installed or not (#2495, `docs/EXTENSION_API.md`, "Catalog commands").
    if command.is_extension() {
        return Some(EXTENSION_COMMANDS_CLOSED.to_string());
    }
    let Some(meta) = commands.row(id) else {
        return Some(format!(
            "unknown command `{id}`{}",
            commands.catalog().did_you_mean_built_in(id)
        ));
    };
    if PERSON_ONLY.contains(&id) {
        return Some(format!(
            "`{id}` is the person's own; a command client takes back its step with `revert`"
        ));
    }
    // Hakan, 2026-12-30 (#4418).
    if id == "add_sheet_table" {
        return Some(format!("`{id}` is not open to agents: {EMPTY_TABLE}"));
    }
    // The catalog row's flag (#3250, #3686): the person's own config.
    if meta.flags.writes_user_config {
        return Some(format!(
            "`{id}` writes the person's own config, shared by all their projects, so it is not on the agent channel"
        ));
    }
    if commands.is_query(id) || is_window_layout(command) {
        return None;
    }
    if let Some((_, form)) = CHANNEL_FORM.iter().find(|(window, _)| *window == id) {
        return Some(format!(
            "`{id}` opens a dialog; on the agent channel send `{form}` with its `document`"
        ));
    }
    // The channel is a window's: a command that needs one to show what it
    // does passes on to the checks below.
    if !meta.is_shown_in_a_window()
        && let Some(reason) = meta.headless_refusal()
    {
        return Some(reason);
    }
    if opens_in_project(id) {
        return None;
    }
    if !writes_in_project(id) && meta.operands.iter().any(|op| op.kind == OperandKind::Path) {
        return Some(format!(
            "`{id}` takes a file path; the agent channel does not read or write a path it names"
        ));
    }
    // A required `document`: a placement's optional one does not open it, so a
    // placement stays reachable only through `apply_edits` (#2199). One of a
    // command the channel takes only with it named counts as required here.
    let names_document = meta.operands.iter().any(|op| {
        op.name == "document"
            && op.kind == OperandKind::Document
            && (op.required || names_document_on_channel(id))
    });
    if !names_document {
        return Some(format!(
            "`{id}` does not name a document, so it is not on the agent channel"
        ));
    }
    None
}

/// Why `meta`, a command that reaches the network, is refused, or `None`.
/// [`NETWORK_READ_GRANT`] is the person's grant (#3686): `person_grants`
/// says whether they gave it for the request's project. The request's
/// `claimed_rights` (#3065, as `signex-cli --allow network-read` sends them)
/// can only narrow it: both must name it, so the channel stays offline
/// unless the person and the client both opt in.
pub(super) fn network_refusal(
    meta: &CommandMetadata,
    person_grants: impl FnOnce() -> bool,
    claimed_rights: &[String],
) -> Option<String> {
    if !signex_commands::capability::reaches_network(meta) {
        return None;
    }
    let id = meta.id;
    if !person_grants() {
        return Some(format!(
            "`{id}` reads from the network; the person has not granted `{NETWORK_READ_GRANT}` to agents on its project"
        ));
    }
    if claimed_rights
        .iter()
        .any(|grant| grant == NETWORK_READ_GRANT)
    {
        return None;
    }
    Some(format!(
        "`{id}` reads from the network; the rights the request claims must name `{NETWORK_READ_GRANT}`"
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::app::Signex;
    use crate::app::command::queries::ShellQueryHandler;
    use crate::app::command::{CommandArgs, CommandOutcome, Ran, built_in_commands};
    use crate::app::state::command_registry::{CommandRegistryBuilder, ShellQuery};
    use crate::command::catalog::{CommandFlags, InstalledCatalog, built_in_catalog, metadata_for};

    fn network_query() -> CommandMetadata {
        CommandMetadata {
            id: "network_query",
            category: "library",
            flags: crate::command::catalog::CommandFlags::RUNS_HEADLESS,
            needs_network: true,
            ..CommandMetadata::DEFAULT
        }
    }

    /// #3065, #3686: a command that reads from the network runs only when
    /// the person granted `network-read` and the client names it too; an
    /// offline command needs neither, and no catalog command is affected
    /// today.
    #[test]
    fn a_network_command_needs_the_network_read_grant() {
        let query = network_query();
        let granted = ["read".to_string(), NETWORK_READ_GRANT.to_string()];
        assert_eq!(network_refusal(&query, || true, &granted), None);
        let why = network_refusal(&query, || true, &["read".into(), "edit".into()])
            .expect("refused without the client's grant");
        assert!(
            why.contains("the rights the request claims must name `network-read`"),
            "{why}"
        );
        assert_eq!(network_refusal(&query, || true, &[]), Some(why));
        let offline = CommandMetadata {
            needs_network: false,
            ..query
        };
        assert_eq!(network_refusal(&offline, || false, &[]), None);
        for name in crate::command::catalog::all_command_ids() {
            let meta = metadata_for(&id(name)).unwrap();
            assert_eq!(network_refusal(meta, || false, &[]), None, "{name}");
        }
    }

    /// #3686: the client's own `network-read` claim does not widen what the
    /// person granted: without the person's grant it is refused.
    #[test]
    fn a_clients_network_read_claim_without_the_persons_grant_is_refused() {
        let claimed = [NETWORK_READ_GRANT.to_string()];
        let why = network_refusal(&network_query(), || false, &claimed)
            .expect("refused without the person's grant");
        assert!(
            why.contains("the person has not granted `network-read`"),
            "{why}"
        );
    }

    /// #3686: a person who granted `network-read` is narrowed by a client
    /// that does not claim it: the request is refused.
    #[test]
    fn a_client_that_does_not_claim_network_read_narrows_the_persons_grant() {
        let why = network_refusal(&network_query(), || true, &["read".into()])
            .expect("the client narrowed the grant");
        assert!(
            why.contains("the rights the request claims must name"),
            "{why}"
        );
    }

    /// The person's grant is only asked for a command that reaches the
    /// network, so an offline request never resolves its project for it.
    #[test]
    fn the_persons_grant_is_asked_only_for_a_network_command() {
        let offline = CommandMetadata {
            needs_network: false,
            ..network_query()
        };
        let asked = std::cell::Cell::new(false);
        assert_eq!(network_refusal(&offline, || asked.replace(true), &[]), None);
        assert!(!asked.get());
    }

    fn id(name: &str) -> AppCommandId {
        AppCommandId::new(name).expect("a valid id")
    }

    /// The built-in commands, made once: some tests ask for every id.
    fn built_in() -> &'static AppCommands {
        static BUILT_IN: std::sync::LazyLock<AppCommands> = std::sync::LazyLock::new(|| {
            built_in_commands().expect("no built-in id is registered twice")
        });
        &BUILT_IN
    }

    /// The channel's answer in an app with the built-in commands.
    fn refusal(command: &AppCommandId) -> Option<String> {
        super::refusal(built_in(), command)
    }

    fn answers_nothing(_: &mut Signex, _: &AppCommandId, _: &CommandArgs) -> Ran {
        (CommandOutcome::Answered(json!({})), iced::Task::none())
    }

    /// The registry alone says what a query is: `duplicate` is refused as the
    /// command it is, and open once it is registered as a query.
    #[test]
    fn a_query_registered_only_at_construction_is_on_the_channel() {
        let duplicate = id("duplicate");
        assert!(refusal(&duplicate).is_some());
        let query = ShellQuery {
            answer: answers_nothing as ShellQueryHandler,
            is_check: false,
            reads: None,
        };
        let commands: AppCommands = CommandRegistryBuilder::new(built_in_catalog())
            .shell_queries([("duplicate", query)])
            .build()
            .expect("one id");
        assert_eq!(super::refusal(&commands, &duplicate), None);
    }

    /// A row only the app's own registry holds is judged by its flags like a
    /// built-in one; without it the id is no command.
    #[test]
    fn a_row_installed_only_at_construction_is_judged_by_its_flags() {
        static ROW: CommandMetadata = CommandMetadata {
            id: "keep_my_colours",
            flags: CommandFlags {
                writes_user_config: true,
                ..CommandFlags::RUNS_HEADLESS
            },
            ..CommandMetadata::DEFAULT
        };
        let keeps = id("keep_my_colours");
        assert!(refusal(&keeps).is_some_and(|why| why.starts_with("unknown command")));
        let catalog = InstalledCatalog::new([&ROW]).expect("one row");
        let commands: AppCommands = CommandRegistryBuilder::new(catalog)
            .build()
            .expect("no route");
        let why = super::refusal(&commands, &keeps).expect("the person's own");
        assert!(why.contains("writes the person's own config"), "{why}");
        // Its id is offered for a typo as well.
        assert_eq!(
            super::refusal(&commands, &id("keep_my_colour")).as_deref(),
            Some("unknown command `keep_my_colour`; did you mean `keep_my_colours`?")
        );
    }

    fn allowed() -> Vec<&'static str> {
        let mut ids: Vec<&str> = crate::command::catalog::all_command_ids()
            .filter(|name| refusal(&id(name)).is_none())
            .collect();
        ids.sort_unstable();
        ids
    }

    /// The accepted set, pinned: a catalog row that joins it (or leaves it)
    /// is a decision for the maintainer, so it shows up here.
    #[test]
    fn the_allowlist_is_the_queries_and_the_document_commands() {
        assert_eq!(
            allowed(),
            [
                // #4418: the edits of the board's click tools, on the named
                // board.
                "add_board_arc",
                "add_board_dimension",
                // #2424: a drawing added to, or a field of one set on, the
                // named board.
                "add_board_graphic",
                "add_board_pad",
                "add_board_string",
                // #4418: the edits of the sheet's click tools, on the named
                // sheet; `add_sheet_table` is refused.
                "add_bus_entry",
                "add_harness_connector",
                "add_harness_entry",
                "add_harness_wire",
                // #3666: the named project's layout rules and modules.
                "add_module_members",
                "add_net_class",
                "add_sheet_drawing",
                "add_sheet_keepout",
                "add_teardrops",
                // #2326: objects of the named sheet or footprints of the
                // named board lined up, by `ids`.
                "align_bottom",
                "align_horizontal_centers",
                "align_left",
                "align_right",
                "align_to_grid",
                "align_top",
                "align_vertical_centers",
                // #2470: numbering on the named sheet's project.
                "annotate_schematic_quietly",
                // #2462: Compare Board with Schematic's Apply, by row id.
                "apply_board_schematic_differences",
                "apply_edits",
                // #3013: Library Updates' Update Selected on the named sheet.
                "apply_library_updates",
                "arrange_in_box",
                // #2457, #2941: the rooms commands, on the named board.
                "arrange_in_room",
                "assign_board_net_class",
                // #2937: a part's footprint on the named sheet.
                "assign_footprint",
                "assign_net_class",
                "auto_place",
                "autoplace_fields",
                // #2470: Back Annotate and Re-Annotate Board on the named
                // project or board.
                "back_annotate_schematics",
                // #3522: a timing lane bound to a net on the named sheet.
                "bind_timing_lane",
                // #2796: the block diagram edits, on the named diagram.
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
                "board_assembly_drawing",
                "board_panel",
                "board_report_bom",
                "board_report_components",
                "board_report_net_length",
                "board_report_netlist",
                "board_shape_from_selection",
                // #2460: the board status bar's counters, as JSON.
                "board_status",
                // #2938: a BOM line's alternates, on the named project.
                "bom_add_alternate",
                // #1988: the BOM lines of the named sheet's project, a query.
                "bom_lines",
                "bom_remove_alternate",
                "bom_set_alternate_order",
                // #2326 slice 6.P2b: the drawing order and Delete, on the
                // items `ids` names on the named sheet (or board, Delete).
                "bring_drawings_forward",
                "bring_drawings_to_front",
                // #2326: the drawing order of any objects of the named sheet.
                "bring_to_front",
                // #1297: the part `id` names swapped, on the named sheet.
                "change_component",
                // #2937: a footprint swap on the named board.
                "change_footprint",
                // #2462: Compare Board with Schematic as a query.
                "check_board_against_schematic",
                "check_drc",
                "check_erc",
                "check_requirements",
                "clear_all_net_colors",
                // The edit preview's ghost, taken off the named sheet.
                "clear_preview",
                "close_active_document",
                // Mockup row 207: the pane commands, as the window layout.
                "close_pane",
                "color_net",
                // #2949: the Variant Manager's top bar actions.
                "compare_variants",
                "create_module",
                "create_rooms_from_sheets",
                "delete_module",
                "delete_net_class",
                "delete_selection",
                // #2326: a command's operands and answer, as JSON schemas.
                "describe",
                "distribute_horizontally",
                "distribute_vertically",
                "document_info",
                // #2817: the pins of the named symbol file, one undo step.
                "edit_symbol_pins",
                "equalize_panes",
                // #2470: the board writers, into a path inside the project.
                "export_board_pdf",
                "export_board_report",
                "fabrication_outputs",
                "filter_drc_results",
                "find_items",
                "find_similar_items",
                // #2940: the DRC fixes, on the named board.
                "fix_drc",
                "fix_drc_violation",
                // #2326: objects of the named sheet or footprints of the
                // named board turned, mirrored or flipped, by `ids`.
                "flip_selected_x",
                "flip_selected_y",
                "flip_selection",
                // #3013: Move Selection By and Align Selection on the named
                // footprint's pads.
                "footprint_align_pads",
                "footprint_move_pads",
                // #3720: the sketch drag on the named footprint.
                "footprint_sketch_move",
                // #2945: the design report of the named project.
                "generate_design_notebook",
                "get_schematic_layout_rules",
                "gloss_selected_routes",
                // #2394: the board view's layers, on the named board.
                "hide_layer",
                "hide_layer_group",
                "highlight_layer",
                "keepout_from_selection",
                // #2942: the named board's layout plan.
                "layout_plan_get",
                "layout_plan_set",
                "layout_plan_status",
                // #2797: the named board's length-matching groups.
                "length_matching",
                // Mockup row 198: the notebook's review records, by typed id.
                "list_annotations",
                // #2952: a query.
                "list_diff_pairs",
                "list_documents",
                // #1116: a query, the named sheet's project's image assets.
                "list_image_assets",
                "list_modules",
                // #1283: the snippets and templates in view, as JSON.
                "list_snippets",
                "list_templates",
                "lock_board_items",
                // Mockup row 199: the notebook's measurements, timelines and
                // attachments, and Mark still valid, on the named project.
                "mark_notebook_attachment_valid",
                "measure_board",
                "mirror_x",
                "mirror_y",
                "move_board_origin",
                "move_tab_to_other_pane",
                "move_to_front",
                // #2795, mockup rows 195-199: the Design Notebook tab, its
                // references, badges and measurements, on the named project.
                "notebook_attachments",
                "notebook_badges",
                "notebook_compile",
                "notebook_fix_reference",
                "notebook_insert",
                "notebook_measurements",
                "notebook_reference_card",
                "notebook_reference_picker",
                "notebook_references",
                "notebook_timeline",
                "notebook_view",
                // #4147: a sheet or board of an open project, behind the
                // person's tab unless the client asks otherwise.
                "open_document",
                // Mockup row 207: the panes, as the window layout.
                "open_second_view",
                "panelize_board",
                // #2470: the routing tools, the via and the area tools, on
                // the named board.
                "place_board_diff_pair",
                "place_board_fill",
                "place_board_keepout",
                "place_board_multi_route",
                "place_board_polygon_pour",
                "place_board_pour_cutout",
                "place_board_quick_route",
                "place_board_region",
                // #2410: pin and gate swap and design reuse, on the named board.
                "place_board_reuse_block",
                "place_board_room",
                "place_board_route",
                "place_board_track",
                "place_board_via",
                // An edit list run on a copy of the sheet, shown as a ghost.
                "preview_edits",
                // #1291: the Design Checklist's read, edits and run.
                "project_add_checklist_item",
                // #2339: the Requirements section's edits and run.
                "project_add_requirement",
                "project_add_variant",
                "project_checklist",
                "project_checklist_link_choices",
                "project_checklist_templates",
                // #3038: the Variant Manager's part edits and Duplicate.
                "project_duplicate_variant",
                "project_enable_requirement",
                "project_move_library",
                "project_move_sheet",
                "project_open_checklist_link",
                "project_remove_checklist_item",
                // #1178: the Fonts section's edits; `project_add_font`
                // takes a file path, so it is not on the agent channel.
                "project_remove_font",
                "project_remove_requirement",
                "project_remove_variant",
                "project_rename_variant",
                "project_reset_checklist",
                "project_run_checklist",
                "project_run_requirements",
                "project_set_active_variant",
                "project_set_annotate_numbering",
                "project_set_annotate_undo",
                // #4227: how far the named project's boards may reach.
                "project_set_board_coordinate_limit",
                "project_set_checklist_item",
                "project_set_checklist_state",
                "project_set_default_variant",
                "project_set_font_license",
                // #2943: the project's rails and their budget.
                "project_set_rail",
                "project_set_requirement",
                "project_set_variant_alternate",
                "project_set_variant_fit",
                "project_set_variant_override",
                "project_set_version_control",
                "project_settings",
                "project_start_checklist",
                // #2796: a block diagram as JSON.
                "query_block_diagram",
                "query_board_nets",
                // #2938: the priced BOM of the named project.
                "query_bom",
                // #1273: a sheet's off-sheet cross references, as JSON.
                "query_cross_references",
                // #4147: what holds a document.
                "query_document_holders",
                "query_footprint_assignments",
                // #2944, #2939: an open library's rows; each part's height.
                "query_library",
                // #1277: a sheet's or a board's net ties, as JSON.
                "query_net_ties",
                "query_part_heights",
                "query_pins",
                // #1313: the project's power tree.
                "query_power_tree",
                // #3067: who made each applied undo step.
                "query_provenance",
                "query_rail_budget",
                // #3522: a query, the named sheet's timing diagrams.
                "query_timing_diagrams",
                // The ratsnest's lines, each with its net and both pads.
                "query_unrouted_connections",
                "read_document",
                "reannotate_board",
                "remove_board_panel",
                "remove_length_group",
                "remove_module_members",
                "remove_sheet_keepout",
                "remove_teardrops",
                // #3499: the pad rings of the named board.
                "remove_unused_pad_shapes",
                "rename_module",
                "rename_net_class",
                // #3075: a sheet or a board drawn to a PNG, a query; without
                // `document` it reads the person's active tab (read only).
                "render_view",
                // #2216: each pour's fill of the named board, as JSON.
                "repour_all",
                // The Reset rows of the board menus, on the named board.
                "reset_board_origin",
                "reset_layer_colors",
                "resize_sheet_keepout",
                "resolve",
                "restore_pad_shapes",
                // #3894 (Caner 2026-12-13): the named documents put back to
                // a revision as one undo step.
                "restore_revisions",
                "revert",
                "rotate_clockwise",
                "rotate_counterclockwise",
                "rotate_selection",
                "rotate_selection_cw",
                // #2719: the routing options on the named board.
                "route_options",
                "rules_add",
                "rules_conflicts",
                "rules_effective",
                "rules_enable",
                "rules_explain",
                "rules_get",
                "rules_list",
                "rules_matrix_get",
                "rules_matrix_set",
                "rules_preset_apply",
                "rules_preset_diff",
                "rules_remove",
                "rules_set",
                "rules_set_apply",
                "rules_set_create",
                "rules_set_edit",
                "rules_set_unapply",
                // #4123: Run DRC on the named board, kept as its last run.
                "run_drc",
                // #2977 (DECISIONS 2026-11-27, Q66): on the named project,
                // refused unless Preferences ▸ Notebook lets agents run cells.
                "run_notebook_cells",
                "save_board_reuse_block",
                "save_document",
                "save_layer_set",
                // #1297: the parametric part search, a query.
                "search_parts",
                "send_drawings_backward",
                "send_drawings_to_back",
                "send_to_back",
                // #2363: the Layers panel's board view configuration.
                "set_active_layer",
                "set_board_graphic",
                // #4092: the outline of the named board from its corners.
                "set_board_outline",
                "set_board_panel",
                // A room moved, reshaped or locked on the named board.
                "set_board_room",
                // #4383: a string's face on the named board.
                "set_board_string",
                // #2585: a differential pair's track width.
                "set_diff_pair_width",
                // #2470: a dock panel opened, closed, collapsed or expanded.
                "set_dock_panel",
                // #2936: a footprint placed by id on the named board.
                "set_footprint_position",
                "set_footprint_rotation",
                "set_footprint_side",
                "set_footprint_text",
                "set_layer_color",
                "set_layer_sizes",
                "set_layer_stack",
                "set_layer_visible",
                "set_length_group",
                // #4331: a board's mechanical layer pairs.
                "set_mechanical_pair",
                "set_module_core",
                "set_net_class_rules",
                "set_net_drawing_policy",
                "set_object_transparency",
                "set_object_visible",
                "set_pad_shape",
                // #2578, #2579, #2580, #2593: pour shape, fill rules and
                // thermal relief, and a pad's own teardrop and relief
                // settings, on the named board.
                "set_pad_teardrop",
                "set_pad_thermal_relief",
                "set_pour_corners",
                "set_pour_fill",
                "set_pour_properties",
                "set_pour_thermal_relief",
                "set_sheet_rule",
                // The board's teardrop rule.
                "set_teardrop_rule",
                "set_via_span",
                "show_drc_violation",
                "show_layer_group",
                "show_layer_set",
                "show_used_layers_only",
                "slice_board_pours",
                "split_pane_down",
                "split_pane_right",
                "split_wire",
                "stitch_vias",
                "swap_gates",
                "swap_pins",
                // #1261: the same swaps started on the named sheet.
                "swap_schematic_gates",
                "swap_schematic_pins",
                // #2838: a curve shape drawn on the symbol named.
                "symbol_draw_bezier",
                "symbol_draw_elliptical_arc",
                "symbol_draw_pie",
                "symbol_draw_round_rectangle",
                "sync_pane_zoom",
                // #2249: the window layout, by the maintainer's rule that
                // everything is AI-controllable.
                "tile_windows_grid",
                "tile_windows_horizontally",
                "tile_windows_vertically",
                // #2389: length tuning on the named board.
                "tune_diff_pair",
                "tune_net_length",
                "unlock_board_items",
                "untile_documents",
                "unwaive_drc_violation",
                // #2470: Update PCB for the project of the named document,
                // answered with the change list.
                "update_pcb_from_schematic",
                "variant_bom",
                // #2550: the view of the named board, in the window that
                // shows it.
                "view_rotate",
                "waive_drc_violation",
                // #2470: Fit on the main window's view.
                "zoom_to_fit",
            ]
        );
    }

    /// #2470: the Annotate dialog is refused with the form the channel
    /// takes, and a file path is refused unless the command writes inside
    /// the project.
    #[test]
    fn the_dialog_names_its_channel_form_and_only_the_project_writers_take_a_path() {
        let why = refusal(&id("annotate_schematic")).expect("refused");
        assert!(why.contains("`annotate_schematic_quietly`"), "{why}");
        for name in WRITES_IN_PROJECT {
            let meta = metadata_for(&id(name)).expect("in the catalog");
            assert!(
                meta.operands
                    .iter()
                    .any(|op| op.name == "path" && op.kind == OperandKind::Path),
                "`{name}` takes no path, so it needs no entry here"
            );
            assert!(
                meta.operands
                    .iter()
                    .any(|op| op.name == "document" && op.required),
                "`{name}` must name its document"
            );
        }
        for name in [
            "export_assembly_svg",
            "export_block_diagram",
            "export_board_step",
            "export_board_glb",
            "save_document_as",
        ] {
            let why = refusal(&id(name)).unwrap_or_else(|| panic!("`{name}` was accepted"));
            assert!(why.contains("takes a file path"), "{name}: {why}");
        }
    }

    /// #4147: the open the channel takes names its document by `path`, can
    /// be asked to come to the front, and reads as a read in the catalog.
    #[test]
    fn the_open_on_the_channel_takes_a_path_and_a_behind_flag_and_reads() {
        for name in OPENS_IN_PROJECT {
            let meta = metadata_for(&id(name)).expect("in the catalog");
            let operand = |wanted: &str, kind| {
                meta.operands
                    .iter()
                    .any(|op| op.name == wanted && op.kind == kind)
            };
            assert!(operand("path", OperandKind::Path), "{name}");
            assert!(operand("behind", OperandKind::Bool), "{name}");
            let capability = signex_commands::capability::capability_of(meta);
            assert_eq!(
                capability.map(|c| c.permission_class()),
                Some(signex_commands::permission::PermissionClass::Read),
                "{name}"
            );
            assert_eq!(refusal(&id(name)), None, "{name}");
        }
    }

    fn writes_user_config() -> Vec<&'static str> {
        let mut ids: Vec<&str> = crate::command::catalog::all_command_ids()
            .filter(|name| {
                metadata_for(&id(name)).is_some_and(|meta| meta.flags.writes_user_config)
            })
            .collect();
        ids.sort_unstable();
        ids
    }

    /// #3250, #3686: a command whose row writes the person's own config (a
    /// checklist template, the layer strip's names and sets, a preference)
    /// is not on the channel, whether or not it names a document.
    #[test]
    fn a_command_that_writes_the_users_config_is_off_the_channel() {
        for name in writes_user_config() {
            let why = refusal(&id(name)).unwrap_or_else(|| panic!("`{name}` was accepted"));
            assert!(why.contains("the person's own config"), "{name}: {why}");
        }
        let why = refusal(&id("project_save_checklist_template")).expect("refused");
        assert!(why.contains("the person's own config"), "{why}");
    }

    /// #3686: the flag replaced the hand-kept `WRITES_USER_CONFIG` list, so
    /// every row that list held keeps the flag, and the flagged set is
    /// pinned: a row that joins or leaves it is a maintainer decision.
    #[test]
    fn the_user_config_rows_hold_the_old_list_and_are_pinned() {
        let flagged = writes_user_config();
        // The list as it stood before the flag (#3250): one row.
        assert!(
            flagged.contains(&"project_save_checklist_template"),
            "the old list's row lost the flag"
        );
        assert_eq!(
            flagged,
            [
                // The workspace layouts they apply are saved to the
                // person's preferences (#3686 ruling).
                "apply_layout_board",
                "apply_layout_notebook",
                "apply_layout_review",
                "apply_layout_schematic",
                // The layer strip's per-user names and sets (#3686 ruling).
                "delete_layer_set",
                "project_save_checklist_template",
                // Workspace layouts, written to the person's preferences.
                "reset_workspace_layout",
                "set_layer_tab_names",
                // The live ERC preference.
                "toggle_live_erc",
            ]
        );
    }

    /// #2495: no extension command is on the agent channel in version 1,
    /// with a reason that says so rather than "unknown command".
    #[test]
    fn an_extension_command_is_refused_as_closed_to_the_socket() {
        for name in ["ext.sample.say_hello", "ext.other.read_notes"] {
            assert_eq!(
                refusal(&id(name)).as_deref(),
                Some(EXTENSION_COMMANDS_CLOSED),
                "{name}"
            );
        }
    }

    #[test]
    fn the_person_only_list_names_catalog_commands_that_would_otherwise_pass() {
        for name in PERSON_ONLY {
            let meta = metadata_for(&id(name)).expect("in the catalog");
            assert!(
                meta.operands
                    .iter()
                    .any(|op| op.kind == OperandKind::Document),
                "`{name}` names no document, so it needs no entry here"
            );
            assert!(meta.headless_refusal().is_none(), "`{name}` is window-only");
        }
    }

    /// Each [`DOCUMENT_NAMED_ON_CHANNEL`] id takes an optional `document`:
    /// a required one needs no entry.
    #[test]
    fn the_named_on_channel_list_names_commands_with_an_optional_document() {
        for name in DOCUMENT_NAMED_ON_CHANNEL {
            let meta = metadata_for(&id(name)).expect("in the catalog");
            assert!(
                meta.operands.iter().any(|op| op.name == "document"
                    && op.kind == OperandKind::Document
                    && !op.required),
                "`{name}` takes no optional document, so it needs no entry here"
            );
        }
    }

    /// Each [`NAMES_PROJECT_FILE`] id is a catalog query, so naming a
    /// project file there reads it and never edits it.
    #[test]
    fn the_project_file_list_names_queries_only() {
        for name in NAMES_PROJECT_FILE {
            assert!(
                metadata_for(&id(name)).is_some(),
                "`{name}` is in the catalog"
            );
            assert!(built_in().is_query(name), "`{name}` is a query");
        }
    }

    /// A placement takes an optional `document` (#2199); that does not put it
    /// on the agent channel, where it stays reachable through `apply_edits`.
    #[test]
    fn the_placements_stay_off_the_channel_though_they_take_a_document() {
        for name in [
            "place_net_label",
            "place_local_net_label",
            "place_global_label",
            "place_hierarchical_label",
            "place_power_symbol",
            "place_no_connect",
            "place_junction",
            "place_no_erc",
            "place_wire",
            "draw_wire",
            "place_bus",
            "draw_bus",
            "place_text",
            "place_text_string",
            "draw_line",
            "draw_graphic_line",
            "draw_rectangle",
            "draw_ellipse",
            "draw_elliptical_arc",
            "draw_round_rectangle",
        ] {
            let meta = metadata_for(&id(name)).expect("in the catalog");
            assert!(
                meta.operands
                    .iter()
                    .any(|op| op.name == "document" && !op.required),
                "`{name}` takes an optional document"
            );
            let why = refusal(&id(name)).unwrap_or_else(|| panic!("`{name}` was accepted"));
            assert!(why.contains("does not name a document"), "{name}: {why}");
        }
    }

    #[test]
    fn undo_tools_views_and_window_commands_are_refused_with_a_reason() {
        for (name, wanted) in [
            ("undo", "the person's own"),
            ("redo", "the person's own"),
            ("save_document_as", "takes a file path"),
            ("new_document", "takes a file path"),
            ("open_erc_dialog", "only works in a window"),
            ("place_wire", "does not name a document"),
            ("next_grid", "only works in a window"),
            ("select_all", "does not name a document"),
            ("move_selection", "only works in a window"),
        ] {
            let why = refusal(&id(name)).unwrap_or_else(|| panic!("`{name}` was accepted"));
            assert!(why.contains(wanted), "{name}: {why}");
        }
        assert!(
            refusal(&id("not_a_command"))
                .unwrap()
                .contains("unknown command")
        );
    }

    /// #2326: a command refused without a window is not refused on the channel
    /// for that: an attached client runs one that names a document or lays
    /// the window out, and any other is refused for the document it misses.
    #[test]
    fn a_command_shown_in_a_window_is_on_the_channel_if_it_names_a_document() {
        use signex_commands::catalog::window_only::SHOWN_IN_A_WINDOW;
        for name in SHOWN_IN_A_WINDOW.iter().copied().flatten().copied() {
            let command = id(name);
            let meta = metadata_for(&command).expect("a catalog row");
            let names_document = (meta.operands.iter())
                .any(|op| op.name == "document" && op.kind == OperandKind::Document && op.required);
            let expected = (!names_document && !is_window_layout(&command)).then(|| {
                format!("`{name}` does not name a document, so it is not on the agent channel")
            });
            assert_eq!(refusal(&command), expected, "{name}");
        }
    }

    /// #2326: what the channel says of the commands the shell registers, each
    /// refusal in its exact words. The ids it takes are pinned with the rest
    /// of the channel's list above.
    #[test]
    fn the_channel_answers_the_shells_commands_as_before() {
        let taken: &[&str] = &[
            "highlight_layer",
            "set_object_transparency",
            "show_used_layers_only",
            "notebook_view",
            "set_dock_panel",
            "hide_layer",
            "hide_layer_group",
            "show_layer_group",
            "show_layer_set",
            "save_layer_set",
            "set_layer_visible",
            "set_active_layer",
            "set_object_visible",
            "view_rotate",
            "show_drc_violation",
            "filter_drc_results",
            "route_options",
        ];
        let no_document: &[&str] = &[
            "set_selection_filters",
            "apply_selection_filter_preset",
            "select_gerber_object",
            "flip_gerber_view",
            "show_gerber_drills_on_top",
            "highlight_gerber_net",
            "show_gerber_open_menu",
            "measure_gerber",
            "show_image_in_folder",
            "open_rich_note_link",
            "select_board_net",
            "highlight_board_net",
            "select_all",
            "unselect_all",
            "cancel_rich_note_edit",
            "wrap_rich_note_selection",
        ];
        let file_path: &[&str] = &[
            "open_gerber_viewer",
            "compare_gerber_with_board",
            "view_output_job_run",
            "show_project_in_folder",
            "copy_project_path",
            "remove_recent_project",
            "locate_project",
        ];
        let own_config: &[&str] = &["delete_layer_set", "set_layer_tab_names"];
        let refused = [
            (
                no_document,
                "does not name a document, so it is not on the agent channel",
            ),
            (
                file_path,
                "takes a file path; the agent channel does not read or write a path it names",
            ),
            (
                own_config,
                "writes the person's own config, shared by all their projects, so it is not on the agent channel",
            ),
        ];
        for name in taken {
            assert_eq!(refusal(&id(name)), None, "{name}");
        }
        for (names, why) in refused {
            for name in names {
                assert_eq!(refusal(&id(name)), Some(format!("`{name}` {why}")));
            }
        }
    }

    /// #2326: a command an agent can run, headless or on the channel, answers
    /// with a type `describe` serves the schema of, or is on the shrink-only
    /// `scripts/untyped-replies.txt`.
    #[test]
    fn every_command_an_agent_can_run_is_typed_or_listed() {
        use std::collections::BTreeSet;
        const LIST: &str = include_str!("../../../../../scripts/untyped-replies.txt");
        let listed: BTreeSet<&str> = LIST
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        let typed: BTreeSet<&str> = signex_commands::reply::typed_command_ids().collect();
        let untyped: BTreeSet<&str> = crate::command::catalog::all_command_ids()
            .filter(|name| {
                let command = id(name);
                let headless =
                    metadata_for(&command).is_some_and(|m| m.headless_refusal().is_none());
                headless || refusal(&command).is_none()
            })
            .filter(|name| !typed.contains(name))
            .collect();
        let stale: Vec<_> = listed.difference(&untyped).collect();
        let unlisted: Vec<_> = untyped.difference(&listed).collect();
        assert!(
            stale.is_empty() && unlisted.is_empty(),
            "scripts/untyped-replies.txt: remove {stale:?}; give {unlisted:?} a reply type"
        );
    }
}
