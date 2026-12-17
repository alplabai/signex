//! Characterization of the main menu bar's content.
//!
//! `testdata/menu_bar.golden.tsv` pins every menu, submenu, row, separator,
//! label, shortcut, message and enablement of the bar, per context variant.
//! It is the contract of the menu-model refactor: it must not change.
//!
//! The fixture's labels and shortcuts are checked against the live helpers,
//! every enablement bit against the live predicates (the `gate` column names
//! the rule the row was built with), and the model must reproduce it all.

use super::{MenuContext, cmd_label, enabled, shortcut_for};
use crate::app::command::CommandContext;
use crate::app::command::enablement::{new_part_menu_enabled, remove_part_menu_enabled};

const GOLDEN: &str = include_str!("testdata/menu_bar.golden.tsv");
const RECENT_GOLDEN: &str = include_str!("testdata/menu_bar_recent.golden.tsv");

/// Context variants, in the order of the `enabled[...]` column.
pub(super) fn variants() -> Vec<MenuContext<'static>> {
    let with = |commands: CommandContext| MenuContext {
        commands,
        ..MenuContext::default()
    };
    let base = CommandContext::default();
    vec![
        with(base),
        with(CommandContext {
            has_schematic: true,
            document_is_schematic: true,
            has_pcb: true,
            has_sheets: true,
            has_selection: true,
            can_undo: true,
            can_redo: true,
            project_dirty: true,
            document_has_file: true,
            has_dirty_documents: true,
            has_document: true,
            has_open_project: true,
            has_parent_sheet: true,
            has_active_path: true,
            has_open_library: true,
            has_project_sheet: true,
            ..base
        }),
        with(CommandContext {
            has_pcb: true,
            // Turned, so Reset View Rotation is live (#2316).
            pcb_view_turned: true,
            has_document: true,
            // An unlocked footprint selected and a board copy on the
            // clipboard, so the board's rows are live.
            pcb: crate::app::command::enablement::PcbTargets {
                shown: true,
                any: true,
                placeable: true,
                deletable: true,
                copyable: true,
                pasteable: true,
                part_in_hand: false,
                routing: false,
                lockable: false,
                unlockable: false,
                read_only: false,
                footprints: 1,
                pad_pair: false,
                one_footprint: true,
                routes: false,
                hovered: false,
                net: false,
                sketching: false,
            },
            ..base
        }),
        with(CommandContext {
            has_symbol_editor: true,
            document_is_editor: true,
            can_remove_part: true,
            has_document: true,
            ..base
        }),
        with(CommandContext {
            has_sheets: true,
            has_open_project: true,
            has_project_sheet: true,
            ..base
        }),
        with(CommandContext {
            undocked_has_canvas: true,
            can_tile_windows: true,
            is_tiled: true,
            ..base
        }),
        with(CommandContext {
            has_footprint_editor: true,
            document_is_editor: true,
            has_document: true,
            ..base
        }),
        with(CommandContext {
            project_dirty: true,
            document_has_file: true,
            has_dirty_documents: true,
            has_open_project: true,
            ..base
        }),
    ]
}

fn eval_gate(gate: &str, ctx: &MenuContext) -> bool {
    match gate {
        "always" => true,
        "never" => false,
        "sch" => ctx.commands.has_schematic,
        "dirty" => ctx.commands.has_dirty_documents,
        "project" => ctx.commands.has_open_project,
        "newpart" => new_part_menu_enabled(&ctx.commands),
        "removepart" => remove_part_menu_enabled(&ctx.commands),
        "libeditor" => ctx.commands.has_library_editor,
        other => {
            let id = other.strip_prefix("cmd:").expect("known gate");
            enabled(ctx, id)
        }
    }
}

fn rows() -> Vec<Vec<&'static str>> {
    GOLDEN
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| l.split('\t').collect())
        .collect()
}

/// Place on a board lists the board's rows (#2360), so the sheet's Place
/// rows are not in that variant's bar; `menu_bar_place_board.golden.tsv`
/// pins the board's. Edit ▸ Arrange orders schematic drawings, so a board
/// has none (#2405).
fn omits_row(ctx: &MenuContext, path: &str) -> bool {
    ctx.commands.pcb.shown
        && (path.starts_with("Place/")
            || path == "Edit/Arrange"
            || path.starts_with("Edit/Arrange/"))
}

#[test]
fn golden_enablement_matches_live_predicates() {
    let ctxs = variants();
    for row in rows() {
        let (path, bits, gate) = (row[0], row[6], row[7]);
        if matches!(row[1], "menu" | "submenu" | "separator") {
            continue;
        }
        let got: String = ctxs
            .iter()
            .map(|c| {
                if omits_row(c, path) {
                    '-'
                } else if eval_gate(gate, c) {
                    '1'
                } else {
                    '0'
                }
            })
            .collect();
        assert_eq!(got, bits, "enablement of {path} (gate {gate})");
    }
}

#[test]
fn golden_labels_and_shortcuts_match_helpers() {
    let ctx = MenuContext::default();
    for row in rows() {
        let (label, id, shortcut) = (row[2], row[3], row[4]);
        if id == "-" {
            continue;
        }
        assert_eq!(cmd_label(&ctx.i18n, id, label), label, "label of {id}");
        let expected = (shortcut != "-").then(|| shown_on_host(shortcut));
        assert_eq!(
            shortcut_for(&ctx, id, shortcut),
            expected,
            "shortcut of {id}"
        );
    }
}

/// A fixture fallback as this OS shows it. Only a `Mod` spelling is a
/// platform chord; every other spelling must come out exactly as written, so
/// a literal that drifts from the fixture fails on every OS.
fn shown_on_host(shortcut: &str) -> String {
    if is_mod_spelled(shortcut) {
        crate::keymap::shown(shortcut)
    } else {
        shortcut.to_string()
    }
}

fn is_mod_spelled(shortcut: &str) -> bool {
    shortcut.split('+').any(|part| part == "Mod")
}

/// The fixture spells exactly the standard-set rows with `Mod` (so a revert
/// to `Ctrl+N` fails here on Linux too), and on macOS each shows as Apple
/// symbols.
#[test]
fn golden_mod_fallbacks_are_the_standard_set_and_show_apple_symbols_on_macos() {
    use crate::keymap::{Platform, ShortcutTrigger};
    let mod_rows: Vec<(&str, &str)> = rows()
        .into_iter()
        .filter(|row| is_mod_spelled(row[4]))
        .map(|row| (row[3], row[4]))
        .collect();
    let ids: Vec<&str> = mod_rows.iter().map(|(id, _)| *id).collect();
    assert_eq!(
        ids,
        [
            "new_document",
            "open_document",
            "save_document",
            "save_document_as",
            "save_all",
            "print",
            "undo",
            "cut",
            "copy",
            "paste",
            "duplicate",
            "select_all",
            "find",
            "toggle_cross_select_mode",
            "open_preferences",
        ]
    );
    for (id, spelling) in mod_rows {
        let shown = ShortcutTrigger::parse(spelling)
            .unwrap()
            .display_text_for(Platform::MacOs);
        assert!(
            shown.contains('\u{2318}') && !shown.contains('+'),
            "{id}: {shown}"
        );
    }
}

/// Whitespace and trailing commas removed, so a call rustfmt wrapped over
/// several lines still matches.
fn squash(text: &str) -> String {
    text.split_whitespace()
        .collect::<String>()
        .replace(",)", ")")
}

/// The model resolves labels through the command catalog (the label lives in
/// `commands.ftl`, no longer as a literal in the model), so the fixture
/// label alone would not notice a changed catalog text: pin each fixture row
/// twice. The catalog must render the fixture label for the id (no fallback
/// applies), and the `cmd(id, shortcut)` call in the model source must carry
/// the fixture shortcut.
#[test]
fn golden_fallback_literals_are_pinned_in_the_model_source() {
    let source = squash(include_str!("model/menus.rs"));
    let mut pinned = 0;
    for row in rows() {
        let (label, id, shortcut) = (row[2], row[3], row[4]);
        if id == "-" {
            continue;
        }
        assert_eq!(
            cmd_label(signex_i18n::I18n::en_us_ref(), id, "<missing>"),
            label,
            "the catalog text of {id} differs from the fixture"
        );
        let call = squash(&format!("cmd(\"{id}\", \"{shortcut}\")"));
        assert!(source.contains(&call), "fallbacks of {id} differ: {call}");
        pinned += 1;
    }
    assert!(pinned >= 30, "only {pinned} command rows pinned");
}

// ─── The declarative model reproduces the golden fixture ────────────────

use super::MenuMessage;
use super::model::{ItemState, Menu, MenuEntry, menu_bar_model};

/// Every row that carries a command id publishes `Command(id)` (#1922), and
/// the fixture names each row by a stable message-like name: the message it
/// sent before, or a new name for a row added since (`OpenErcDialog`, #1991).
/// This maps the id back to that name, so the fixture stays stable and still
/// pins which row runs which command.
const COMMAND_ROW_NAMES: &[(&str, &str)] = &[
    ("new_document", "NewProject"),
    // #1312: fixture names only, like #2247's.
    ("new_pcb_document", "NewPcb"),
    // #3475: File ▸ New ▸ PCB with Different Setup…, fixture name only.
    ("new_pcb_with_different_setup", "NewPcbWithDifferentSetup"),
    ("new_schematic_sheet", "NewSchematic"),
    // #2796: File ▸ New ▸ Block Diagram, fixture name only.
    ("new_block_diagram", "NewBlockDiagram"),
    ("update_pcb_from_schematic", "UpdatePcb"),
    // #2462: Project ▸ Compare Board with Schematic…, fixture name only.
    ("compare_board_with_schematic", "CompareBoardWithSchematic"),
    // #2234: Design ▸ Board Sketch.
    ("board_sketch", "BoardSketch"),
    // #2388: File ▸ Fabrication Outputs.
    ("fabrication_outputs", "FabricationOutputs"),
    // #2401: Design ▸ Layer Stack Manager.
    ("board_layer_stack", "BoardLayerStack"),
    // #2457: Design ▸ Rooms and Place ▸ Room on a board.
    ("create_rooms_from_sheets", "CreateRoomsFromSheets"),
    ("place_board_room", "PlaceBoardRoom"),
    // #2373: Place on a board, fixture names only.
    ("place_board_via", "PlaceBoardVia"),
    ("place_board_track", "PlaceBoardTrack"),
    ("place_board_fill", "PlaceBoardFill"),
    ("place_board_region", "PlaceBoardRegion"),
    ("place_board_polygon_pour", "PlaceBoardPolygonPour"),
    ("place_board_pour_cutout", "PlaceBoardPourCutout"),
    ("place_board_slice_pour", "PlaceBoardSlicePour"),
    ("place_board_keepout", "PlaceBoardKeepout"),
    ("place_board_route", "PlaceBoardRoute"),
    // #2410: File ▸ Import, fixture names only.
    ("import_dxf", "ImportDxf"),
    ("import_dxf_outline", "ImportDxfOutline"),
    // #2505: Place ▸ Component on a board, fixture name only.
    ("place_board_component", "PlaceBoardComponent"),
    ("place_board_pad", "PlaceBoardPad"),
    ("place_board_arc", "PlaceBoardArc"),
    ("place_board_string", "PlaceBoardString"),
    ("place_board_dimension", "PlaceBoardDimension"),
    // #2507: Place ▸ Dimension on a board, fixture names only.
    (
        "place_board_dimension_horizontal",
        "PlaceBoardDimensionHorizontal",
    ),
    (
        "place_board_dimension_vertical",
        "PlaceBoardDimensionVertical",
    ),
    ("place_board_dimension_radial", "PlaceBoardDimensionRadial"),
    // #2906: the further dimension kinds, fixture names only.
    (
        "place_board_dimension_diameter",
        "PlaceBoardDimensionDiameter",
    ),
    (
        "place_board_dimension_angular",
        "PlaceBoardDimensionAngular",
    ),
    (
        "place_board_dimension_baseline",
        "PlaceBoardDimensionBaseline",
    ),
    ("place_board_dimension_datum", "PlaceBoardDimensionDatum"),
    ("place_board_dimension_leader", "PlaceBoardDimensionLeader"),
    (
        "place_board_dimension_center_mark",
        "PlaceBoardDimensionCenterMark",
    ),
    // #2424: Place ▸ Graphics on a board, fixture names only.
    ("place_board_line", "PlaceBoardLine"),
    ("place_board_graphic_arc", "PlaceBoardGraphicArc"),
    ("place_board_circle", "PlaceBoardCircle"),
    ("place_board_rectangle", "PlaceBoardRectangle"),
    ("place_board_text_frame", "PlaceBoardTextFrame"),
    // #2389: the other routing tools.
    ("place_board_diff_pair", "PlaceBoardDiffPair"),
    ("place_board_quick_route", "PlaceBoardQuickRoute"),
    ("place_board_multi_route", "PlaceBoardMultiRoute"),
    ("open_document", "OpenProject"),
    ("close_active_document", "CloseDocument"),
    ("save_document", "Save"),
    ("save_document_as", "SaveAs"),
    ("save_all", "SaveAll"),
    // #2908: File ▸ Save Project As…, fixture name only.
    ("save_project_as", "SaveProjectAs"),
    // #3117: File ▸ Import ▸ Library…, fixture name only.
    ("import_library", "ImportLibrary"),
    // #1303: File ▸ Import ▸ Pin Assignments…, fixture name only.
    ("import_pin_assignments", "ImportPinAssignments"),
    ("print", "Print"),
    ("undo", "Undo"),
    ("redo", "Redo"),
    ("cut", "Cut"),
    ("copy", "Copy"),
    ("paste", "Paste"),
    ("smart_paste", "SmartPaste"),
    ("duplicate", "Duplicate"),
    ("delete_selection", "Delete"),
    ("move_object", "MoveObject"),
    ("move_selection", "MoveSelection"),
    ("rotate_counterclockwise", "Rotate"),
    ("rotate_clockwise", "RotateClockwise"),
    ("mirror_x", "MirrorX"),
    ("mirror_y", "MirrorY"),
    ("flip_selection", "FlipSelection"),
    ("select_all", "SelectAll"),
    ("find", "Find"),
    ("find_and_replace", "Replace"),
    ("zoom_in_at_cursor", "ZoomIn"),
    ("zoom_out_at_cursor", "ZoomOut"),
    ("zoom_to_fit", "ZoomFit"),
    // Mockup row 194: fixture name only.
    ("home_view", "HomeView"),
    ("toggle_visible_grid", "ToggleGrid"),
    ("toggle_auto_focus", "ToggleAutoFocus"),
    ("toggle_ratsnest", "ToggleRatsnest"),
    ("toggle_origin_marker", "ToggleOriginMarker"),
    ("next_layer", "NextLayer"),
    ("prev_layer", "PreviousLayer"),
    ("next_signal_layer", "NextSignalLayer"),
    ("toggle_single_layer_mode", "ToggleSingleLayerMode"),
    ("toggle_layer_visibility", "ToggleLayerVisibility"),
    ("show_all_layers", "ShowAllLayers"),
    // #2394: fixture names only.
    ("toggle_layer_numbers", "ToggleLayerNumbers"),
    ("flip_board_view", "FlipBoardView"),
    // 2026-11-18: Edit ▸ Origin, fixture names only.
    ("set_board_origin", "SetBoardOrigin"),
    ("reset_board_origin", "ResetBoardOrigin"),
    ("snap_board_origin_to_corner", "SnapBoardOriginToCorner"),
    ("view_rotate", "RotateView"),
    ("view_rotate_ccw", "RotateViewCounterClockwise"),
    ("view_rotate_180", "RotateView180"),
    ("view_rotate_reset", "ResetViewRotation"),
    ("view_board_3d", "ViewBoard3d"),
    // D18: fixture names only.
    ("view_board_3d_angled", "ViewBoard3dAngled"),
    ("view_board_3d_bottom", "ViewBoard3dBottom"),
    ("view_board_3d_left", "ViewBoard3dLeft"),
    ("view_board_3d_right", "ViewBoard3dRight"),
    ("cycle_board_3d_lighting", "CycleBoard3dLighting"),
    ("place_wire", "PlaceWire"),
    ("place_bus", "PlaceBus"),
    ("place_net_label", "PlaceLabel"),
    ("open_components_panel", "PlaceComponent"),
    ("place_power_symbol", "PlacePowerPort"),
    ("place_junction", "PlaceJunction"),
    // #2247: fixture names only; no `MenuMessage` variant carries these.
    ("place_sheet_entry", "PlaceSheetEntry"),
    ("open_library_browser", "OpenLibraryEditor"),
    ("close_all_documents", "CloseAllDocuments"),
    ("number_schematic_sheets", "NumberSchematicSheets"),
    ("tile_windows_horizontally", "TileHorizontally"),
    ("tile_windows_vertically", "TileVertically"),
    // Mockup row 207: fixture name only.
    ("tile_windows_grid", "TileGrid"),
    // #2249: fixture name only.
    ("untile_documents", "UntileDocuments"),
    // Mockup row 207: fixture names only.
    ("split_pane_right", "SplitPaneRight"),
    ("split_pane_down", "SplitPaneDown"),
    ("open_second_view", "OpenSecondView"),
    // Mockup row 166: View ▸ Window ▸ Layouts, fixture names only.
    ("apply_layout_schematic", "ApplyLayoutSchematic"),
    ("apply_layout_board", "ApplyLayoutBoard"),
    ("apply_layout_review", "ApplyLayoutReview"),
    ("apply_layout_notebook", "ApplyLayoutNotebook"),
    ("save_workspace_layout", "SaveWorkspaceLayout"),
    ("manage_workspace_layouts", "ManageWorkspaceLayouts"),
    ("reset_workspace_layout", "ResetWorkspaceLayout"),
    ("next_grid", "CycleGrid"),
    ("open_erc_dialog", "OpenErcDialog"),
    ("run_drc", "RunDrc"),
    ("open_drc_panel", "OpenDrcPanel"),
    ("open_net_classes_panel", "OpenNetClassesPanel"),
    ("repour_selected", "RepourSelected"),
    ("repour_all", "RepourAll"),
    // #2506: fixture name only.
    ("unfill_selected", "UnfillSelected"),
    // Mockup row 178: Tools ▸ Polygon Manager..., fixture name only.
    ("polygon_manager", "PolygonManager"),
    ("reannotate_board", "ReannotateBoard"),
    // #2410: fixture names only.
    ("panelize_board", "PanelizeBoard"),
    ("remove_board_panel", "RemoveBoardPanel"),
    // #2404: the board reports.
    ("board_report_bom", "BoardReportBom"),
    ("board_report_netlist", "BoardReportNetlist"),
    ("board_report_net_length", "BoardReportNetLength"),
    ("board_report_components", "BoardReportComponents"),
    ("export_board_report", "ExportBoardReport"),
    // #2486: fixture name only.
    ("export_assembly_svg", "ExportAssemblySvg"),
    ("export_board_step", "ExportBoardStep"),
    // #2923, mockup row 4: fixture names only.
    ("board_print", "BoardPrint"),
    ("export_net_lengths_csv", "ExportNetLengthsCsv"),
    ("back_annotate_schematics", "BackAnnotate"),
    ("cross_probe", "CrossProbe"),
    ("toggle_cross_select_mode", "ToggleCrossSelectMode"),
    ("open_parameter_manager", "OpenParameterManager"),
    ("open_rules", "OpenRules"),
    // #1291: Project ▸ Design Checklist, fixture name only.
    ("open_design_checklist", "OpenDesignChecklist"),
    // The Design Notebook (mockup rows 195, 197, 201, 202): fixture names only.
    ("open_design_notebook", "OpenDesignNotebook"),
    ("generate_design_notebook", "GenerateDesignNotebook"),
    ("export_notebook_pdf", "ExportNotebookPdf"),
    ("toggle_notebook_badges", "ToggleNotebookBadges"),
    // #3178: Project ▸ Block Diagram (mockup row 171), fixture names only.
    ("generate_block_diagram", "GenerateBlockDiagram"),
    ("regenerate_block_diagram", "RegenerateBlockDiagram"),
    // #2248 / #1269: fixture names only.
    ("assign_footprints", "AssignFootprints"),
    ("repair_pin_junctions", "RepairPinJunctions"),
    // #3132: fixture name only.
    ("footprint_attach_step", "FootprintAttachStep"),
    ("open_net_inspector", "OpenNetInspector"),
    // #1308: fixture name only.
    ("open_compiled_design", "OpenCompiledDesign"),
    // #2408, #2409: fixture names only.
    ("stitch_vias", "StitchVias"),
    ("add_teardrops", "AddTeardrops"),
    ("remove_teardrops", "RemoveTeardrops"),
    // #3499: fixture names only.
    ("remove_unused_pad_shapes", "RemoveUnusedPadShapes"),
    ("restore_pad_shapes", "RestorePadShapes"),
    ("gloss_selected_routes", "GlossSelectedRoutes"),
    ("board_shape_from_selection", "BoardShapeFromSelection"),
    ("keepout_from_selection", "KeepoutFromSelection"),
    ("arrange_in_box", "ArrangeInBox"),
    ("annotate_schematic_quietly", "AnnotateQuietly"),
    ("force_annotate_all_schematics", "AnnotateForceAll"),
    ("open_preferences", "OpenPreferences"),
    ("show_current_command_hotkeys", "OpenKeyboardShortcuts"),
    // #2415: the sheet's Place tools, fixture names only.
    ("place_bus_entry", "PlaceBusEntry"),
    ("place_text_frame", "PlaceTextFrame"),
    // #3522 W5: fixture name only.
    ("place_timing_diagram", "PlaceTimingDiagram"),
    ("place_note", "PlaceNote"),
    ("place_port", "PlacePort"),
    ("place_off_sheet_connector", "PlaceOffSheetConnector"),
    ("place_sheet_symbol", "PlaceSheetSymbol"),
    ("place_device_sheet_symbol", "PlaceDeviceSheetSymbol"),
    ("place_no_erc", "PlaceNoErc"),
    ("draw_arc", "DrawArc"),
    ("draw_full_circle", "DrawFullCircle"),
    ("draw_line", "DrawLine"),
    ("draw_rectangle", "DrawRectangle"),
    ("draw_polygon", "DrawPolygon"),
    // #2416: No Connect runs its command now, under the name it had.
    ("place_no_connect", "PlaceNoConnect"),
    // #2416: fixture names only.
    ("find_similar_objects", "FindSimilarObjects"),
    ("open_selection_filter", "OpenSelectionFilter"),
    ("open_net_classes", "OpenNetClasses"),
    // #1667: fixture names only.
    ("place_design_block", "PlaceDesignBlock"),
    ("import_graphics", "ImportGraphics"),
    // #1276: fixture names only.
    (
        "create_sheet_symbol_from_sheet",
        "CreateSheetSymbolFromSheet",
    ),
    ("sync_sheet_entries", "SyncSheetEntries"),
    // #2420: the directive tools, fixture names only.
    ("place_blanket", "PlaceBlanket"),
    ("place_compile_mask", "PlaceCompileMask"),
    ("place_diff_pair", "PlaceDiffPair"),
    // #1267, #1300: the Bezier, table and dimension tools, and the contents
    // sheet, fixture names only.
    ("draw_bezier", "DrawBezier"),
    ("draw_elliptical_arc", "DrawEllipticalArc"),
    ("draw_ellipse", "DrawEllipse"),
    ("draw_round_rectangle", "DrawRoundRectangle"),
    ("place_table", "PlaceTable"),
    ("place_linear_dimension", "PlaceLinearDimension"),
    ("place_aligned_dimension", "PlaceAlignedDimension"),
    ("add_table_of_contents", "AddTableOfContents"),
    // #1280: the harness tools, fixture names only.
    ("place_signal_harness", "PlaceSignalHarness"),
    ("place_harness_connector", "PlaceHarnessConnector"),
    ("place_harness_entry", "PlaceHarnessEntry"),
    // #1489, #1282: Net Parameters goes live; the diff-pair class dialog.
    ("place_parameter_set", "PlaceParameterSet"),
    ("open_diff_pair_classes", "OpenDiffPairClasses"),
    // #1116: Graphic... goes live, fixture name only.
    ("place_graphic", "PlaceGraphic"),
    // #3512: Reuse Block... goes live, fixture name only.
    ("place_reuse_block", "PlaceReuseBlock"),
];

fn action_name(action: &MenuMessage) -> String {
    match action {
        MenuMessage::Command(id) => COMMAND_ROW_NAMES
            .iter()
            .find(|(command, _)| *command == id.as_str())
            .unwrap_or_else(|| panic!("command row {id:?} is not in COMMAND_ROW_NAMES"))
            .1
            .to_string(),
        other => format!("{other:?}"),
    }
}

/// One fixture row per entry, columns `path kind label command_id shortcut
/// action` plus the entry's enablement as `1` / `0` (`-` for containers).
fn flatten(menu: &Menu, parent: Option<&str>, out: &mut Vec<(String, char)>) {
    let path = parent.map_or(menu.title.clone(), |p| format!("{p}/{}", menu.title));
    let kind = if parent.is_some() { "submenu" } else { "menu" };
    out.push((format!("{path}\t{kind}\t{}\t-\t-\t-", menu.title), '-'));
    for entry in &menu.entries {
        match entry {
            MenuEntry::Separator => out.push((format!("{path}/---\tseparator\t-\t-\t-\t-"), '-')),
            MenuEntry::Submenu(sub) => flatten(sub, Some(&path), out),
            MenuEntry::Item(item) => {
                let (kind, action) = match &item.state {
                    ItemState::Placeholder { .. } | ItemState::Unavailable => {
                        ("stub", "-".to_string())
                    }
                    ItemState::Header => ("header", "-".to_string()),
                    ItemState::Live { action, .. } => ("item", action_name(action)),
                };
                let (id, text) = item
                    .shortcut
                    .as_ref()
                    .map_or(("-", "-"), |s| (s.command_id.as_str(), s.text.as_str()));
                let cols = format!(
                    "{path}/{}\t{kind}\t{}\t{id}\t{text}\t{action}",
                    item.label, item.label
                );
                out.push((cols, if item.is_enabled() { '1' } else { '0' }));
            }
        }
    }
}

fn flat_rows(ctx: &MenuContext) -> Vec<(String, char)> {
    let mut out = Vec::new();
    for menu in &menu_bar_model(ctx).menus {
        flatten(menu, None, &mut out);
    }
    out
}

const RECENT_PREFIX: &str = "File/Open Recent/";

/// The path column of a flattened row.
fn row_path(cols: &str) -> &str {
    cols.split('\t').next().unwrap_or(cols)
}

const PLACE_BOARD_GOLDEN: &str = include_str!("testdata/menu_bar_place_board.golden.tsv");

/// #2360, #2505: Place on a board lists the board's tools, each live, then
/// Board Sketch.
#[test]
fn model_reproduces_golden_board_place_menu() {
    let ctxs = variants();
    let board = ctxs
        .iter()
        .find(|ctx| ctx.commands.pcb.shown)
        .expect("a board variant");
    let got: Vec<String> = flat_rows(board)
        .into_iter()
        .filter(|(cols, _)| row_path(cols).starts_with("Place/"))
        .map(|(cols, bit)| format!("{cols}\t{bit}"))
        .collect();
    let want: Vec<&str> = PLACE_BOARD_GOLDEN
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .collect();
    assert_eq!(got, want);
}

#[test]
fn model_reproduces_golden_menu_bar() {
    let ctxs = variants();
    // Each variant's rows, less Open Recent and the rows `omits_row` leaves
    // out of that variant.
    let mut per_variant: Vec<std::vec::IntoIter<(String, char)>> = ctxs
        .iter()
        .map(|ctx| {
            flat_rows(ctx)
                .into_iter()
                .filter(|(cols, _)| {
                    !cols.starts_with(RECENT_PREFIX) && !omits_row(ctx, row_path(cols))
                })
                .collect::<Vec<_>>()
                .into_iter()
        })
        .collect();
    let first: Vec<(String, char)> = flat_rows(&ctxs[0])
        .into_iter()
        .filter(|(cols, _)| !cols.starts_with(RECENT_PREFIX))
        .collect();
    assert!(
        !omits_row(&ctxs[0], "Place/"),
        "the first variant has every row"
    );
    let mut got = String::new();
    for (cols, _) in &first {
        let bits: String = per_variant
            .iter_mut()
            .zip(&ctxs)
            .map(|(rows, ctx)| {
                if omits_row(ctx, row_path(cols)) {
                    return '-';
                }
                let (other, bit) = rows.next().expect("same shape");
                assert_eq!(&other, cols, "row shape must not depend on context");
                bit
            })
            .collect();
        let bits = if bits.chars().all(|c| c == '-') {
            "-"
        } else {
            &bits
        };
        got.push_str(&format!("{cols}\t{bits}\n"));
    }
    // The fixture spells a fallback hint (`Mod+N`); the model shows it as
    // this OS writes it.
    let want: String = rows()
        .iter()
        .map(|r| {
            let mut cols: Vec<String> = r[..7].iter().map(|c| c.to_string()).collect();
            if cols[4] != "-" {
                cols[4] = shown_on_host(&cols[4]);
            }
            format!("{}\n", cols.join("\t"))
        })
        .collect();
    assert_eq!(got, want);
}

#[test]
fn model_reproduces_golden_recent_projects() {
    let mut want: Vec<(&str, Vec<String>)> = Vec::new();
    for line in RECENT_GOLDEN
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        if let Some(name) = line.strip_prefix("@variant ") {
            want.push((name, Vec::new()));
        } else {
            want.last_mut()
                .expect("variant header")
                .1
                .push(line.to_string());
        }
    }
    for (name, expected) in want {
        let recent: Vec<std::path::PathBuf> = name
            .strip_prefix("paths=")
            .map(|p| p.split(',').map(Into::into).collect())
            .unwrap_or_default();
        let ctx = MenuContext {
            recent_projects: &recent,
            ..MenuContext::default()
        };
        let got: Vec<String> = flat_rows(&ctx)
            .into_iter()
            .filter(|(cols, _)| cols.starts_with(RECENT_PREFIX))
            .map(|(cols, bit)| format!("{cols}\t{bit}"))
            .collect();
        assert_eq!(got, expected, "Open Recent for {name}");
    }
}

#[test]
fn model_shortcuts_follow_the_active_keymap() {
    let keymap = crate::keymap::ShortcutProfileSet::built_ins()
        .expect("built-in profiles")
        .compile_active();
    let ctx = MenuContext {
        active_keymap: Some(std::sync::Arc::new(keymap)),
        ..MenuContext::default()
    };
    let mut checked = 0;
    for menu in &menu_bar_model(&ctx).menus {
        check_shortcuts(menu, &ctx, &mut checked);
    }
    // Edit ▸ Move adds Move, Rotate, Rotate Clockwise, Mirror X and Mirror Y (#2240).
    // View ▸ Next Layer and Previous Layer add two more (#2223).
    // Tools ▸ Cross Select Mode adds Ctrl+Shift+X (#1312).
    // View ▸ Next Signal Layer and Single Layer Mode add two more (#2357).
    // #2415 / #2416: Place ▸ Bus Entry, Port, Off Sheet Connector, Sheet
    // Symbol, No Connect and Generic No ERC, Edit ▸ Find Similar Objects,
    // View ▸ Net Inspector and Tools ▸ Cross Probe add nine.
    // View ▸ Window ▸ Tile Horizontally, Tile Vertically and Untile (#2249), Design ▸
    // Board Sketch, Tools ▸ Design Rule Check, Edit ▸ Flip Selection, View ▸
    // Toggle Ratsnest and 3D Board (#2390, #2403, #2405) and Place ▸ Compile
    // Mask (#2420) add nine. Edit ▸ Origin ▸ Set adds `E O S` (2026-11-18).
    // File ▸ Save All adds `Mod+Alt+S` (#2844). View ▸ Notebook Badges
    // adds `B` (mockup row 197). View ▸ Next Grid adds `G`, bound on
    // boards in Signex Standard (#3062). View ▸ 3D Lighting shows its `H`
    // (D18, Caner 2026-12-03).
    assert_eq!(checked, 63, "the default profile labels 63 menu rows");
}

fn check_shortcuts(menu: &Menu, ctx: &MenuContext, checked: &mut usize) {
    for entry in &menu.entries {
        match entry {
            MenuEntry::Submenu(sub) => check_shortcuts(sub, ctx, checked),
            MenuEntry::Item(item) => {
                let Some(sc) = &item.shortcut else { continue };
                let keymap = ctx.active_keymap.as_ref().expect("keymap");
                let command = sc.command_id.clone();
                // With an active keymap a row shows the keymap's label or
                // no shortcut at all, never the catalog fallback (#1378).
                assert_eq!(
                    keymap.shortcut_label(&command).as_deref(),
                    Some(sc.text.as_str()),
                    "shortcut of {}",
                    sc.command_id
                );
                *checked += 1;
            }
            MenuEntry::Separator => {}
        }
    }
}

/// The chrome clamps its search bar with this width; it is derived from the
/// model's root titles and must follow the root titles (39 label chars, 8 roots).
#[test]
fn approx_menu_bar_width_is_unchanged() {
    let titles: Vec<String> = menu_bar_model(&MenuContext::default())
        .menus
        .into_iter()
        .map(|menu| menu.title)
        .collect();
    assert_eq!(titles, super::model::ROOT_TITLES);
    assert_eq!(
        super::model::ROOT_TITLES,
        [
            "File", "Edit", "View", "Project", "Place", "Design", "Tools", "Help"
        ]
    );
    assert_eq!(
        super::approx_menu_bar_width(&signex_i18n::I18n::en_us()),
        500.5
    );
}

/// The entry titles of `menu`, `---` for a separator and `title>` for a
/// submenu.
fn entry_titles(menu: &Menu) -> Vec<String> {
    menu.entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Item(item) => item.label.clone(),
            MenuEntry::Submenu(sub) => format!("{}>", sub.title),
            MenuEntry::Separator => "---".to_owned(),
        })
        .collect()
}

/// #2524 and the 2026-11-19 decisions: Reports is the submenu right under
/// Tools ▸ Annotation, and Window the last entry of View after a separator,
/// with every old root row in it in the old order.
#[test]
fn reports_and_window_are_submenus_of_tools_and_view() {
    let model = menu_bar_model(&MenuContext::default());
    let root = |title: &str| {
        model
            .menus
            .iter()
            .find(|menu| menu.title == title)
            .unwrap_or_else(|| panic!("no root {title}"))
    };
    let submenu = |menu: &Menu, title: &str| {
        menu.entries
            .iter()
            .find_map(|entry| match entry {
                MenuEntry::Submenu(sub) if sub.title == title => Some(sub.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no submenu {title} in {}", menu.title))
    };
    let tools = entry_titles(root("Tools"));
    assert_eq!(tools[..3], ["Annotation>", "Reports>", "---"]);
    let view = entry_titles(root("View"));
    assert_eq!(view[view.len() - 2..], ["---", "Window>"]);
    assert_eq!(
        entry_titles(&submenu(root("Tools"), "Reports")),
        [
            "Bill of Materials…",
            "Netlist (.NET)…",
            "ERC Report…",
            "---",
            // #2923, mockup row 4 (Caner 2026-11-30): Board Print first,
            // the net lengths CSV after Net Lengths.
            "Board Print…",
            "Board BOM",
            "Board Netlist",
            "Net Lengths…",
            "Export Net Lengths (CSV)…",
            "Components",
            "Export Report as CSV…",
            "Assembly SVG",
        ]
    );
    assert_eq!(
        entry_titles(&submenu(root("View"), "Window")),
        [
            "Tile Horizontally",
            "Tile Vertically",
            // Mockup row 207: Tile Grid beside the other tile rows.
            "Tile Grid",
            "Untile",
            // Mockup row 207: the pane rows after the tiling rows.
            "Split Right",
            "Split Down",
            "Open Second View",
            "---",
            // Mockup row 166: the Layouts submenu joins the old Window rows.
            "Layouts>",
            "Close All Documents",
        ]
    );
    // Mockup row 166: View ▸ Window ▸ Layouts with no layouts of your own and no
    // edited built-in.
    let window = submenu(root("View"), "Window");
    assert_eq!(
        entry_titles(&submenu(&window, "Layouts")),
        [
            "BUILT-IN",
            "Schematic",
            "Layout",
            "Review",
            "Notebook",
            "---",
            "Save Layout…",
            "Manage Layouts…",
        ]
    );
}

/// The estimate counts the titles the bar draws: under the pseudolocale the
/// titles are longer, and the width grows by exactly that many glyphs.
#[test]
fn approx_menu_bar_width_follows_the_catalog_titles() {
    let xa = signex_i18n::I18n::new(&signex_i18n::LanguagePref::Locale("en-XA".into()));
    let en = signex_i18n::I18n::en_us();
    let drawn = |i18n: &signex_i18n::I18n| {
        super::model::root_titles(i18n)
            .iter()
            .map(|title| title.chars().count())
            .sum::<usize>()
    };
    assert!(drawn(&xa) > drawn(&en), "en-XA titles are longer");
    let grown = super::approx_menu_bar_width(&xa) - super::approx_menu_bar_width(&en);
    assert_eq!(grown, (drawn(&xa) - drawn(&en)) as f32 * 7.5);
}
