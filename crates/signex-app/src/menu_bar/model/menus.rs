//! The content of each root menu. Labels, order, gating and messages are the
//! menu contract pinned by `testdata/menu_bar.golden.tsv`.

use super::items::{
    cmd, cmd_item, cmd_item_gated, cmd_item_gated_as, cmd_toggle, cmd_toggle_gated, header, item,
    item_if, item_if_command, item_named, item_toggle_if, panel_item, submenu, unavailable,
    with_icon, with_preview,
};
use super::{MenuEntry, MenuIcon, MenuMessage};
use crate::app::command::enablement::{new_part_menu_enabled, remove_part_menu_enabled};
use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::update_pcb::PcbSyncLabel;
use crate::menu_bar::{MenuContext, enabled};
use crate::panels::PanelKind;
use signex_i18n::{ids, menu_ids};

const SEP: MenuEntry = MenuEntry::Separator;

pub(super) fn file(ctx: &MenuContext) -> Vec<MenuEntry> {
    vec![
        cmd_item(ctx, cmd("new_document", "Mod+N")),
        // A sheet through its setup dialog (#2232), a board from the project
        // setup or, beside it, through the New PCB dialog (#3475), or a block
        // diagram (mockup row 171); greyed with no project.
        submenu(
            ctx,
            menu_ids::MENU_FILE_NEW,
            vec![
                cmd_item_gated(ctx, cmd("new_schematic_sheet", "")),
                cmd_item_gated(ctx, cmd("new_pcb_document", "")),
                cmd_item_gated(ctx, cmd("new_pcb_with_different_setup", "")),
                cmd_item_gated(ctx, cmd("new_block_diagram", "")),
            ],
        ),
        cmd_item(ctx, cmd("open_document", "Mod+O")),
        submenu(ctx, menu_ids::MENU_FILE_OPEN_RECENT, open_recent(ctx)),
        SEP,
        cmd_item_gated(ctx, cmd("close_active_document", "Ctrl+F4")),
        SEP,
        // Save gating: docs/MENU_BAR.md#file-save
        cmd_item_gated(ctx, cmd("save_document", "Mod+S")),
        cmd_item_gated(ctx, cmd("save_document_as", "Mod+Shift+S")),
        // Greyed when nothing is unsaved; runs the shared Save All flow.
        cmd_item_gated(ctx, cmd("save_all", "Mod+Alt+S")),
        // #2908: a copy of the project in a new folder; greyed with no project.
        cmd_item_gated(ctx, cmd("save_project_as", "")),
        SEP,
        // No New Component row here: docs/MENU_BAR.md#file-library
        submenu(ctx, menu_ids::MENU_FILE_LIBRARY, library(ctx)),
        SEP,
        submenu(
            ctx,
            menu_ids::MENU_FILE_IMPORT,
            vec![
                item(
                    ctx,
                    menu_ids::MENU_FILE_IMPORT_ALTIUM,
                    MenuMessage::ImportAltium,
                ),
                // #3117: a library made in another tool, through the
                // Import Library dialog.
                cmd_item(ctx, cmd("import_library", "")),
                // #1303: MCU/FPGA pin assignments as net labels; greyed
                // without a schematic in view.
                cmd_item_gated(ctx, cmd("import_pin_assignments", "")),
                // #2410: a DXF drawing onto the board in view; greyed
                // without one.
                cmd_item_gated(ctx, cmd("import_dxf", "")),
                cmd_item_gated(ctx, cmd("import_dxf_outline", "")),
            ],
        ),
        // Export > PDF and File > Print open the same modal; only Print shows Mod+P: docs/MENU_BAR.md#file-export-pdf
        submenu(ctx, menu_ids::MENU_FILE_EXPORT, export(ctx)),
        // The board's fabrication files (#2388); greyed without a board in view.
        cmd_item_gated(ctx, cmd("fabrication_outputs", "")),
        cmd_item_gated(ctx, cmd("print", "Mod+P")),
        SEP,
        item(ctx, menu_ids::MENU_FILE_EXIT, MenuMessage::Exit),
    ]
}

/// File ▸ Open Recent: the file name of each project, newest first. A project
/// that has vanished since is still listed; choosing it drops it with a
/// notice (`handle_open_recent_project`).
fn open_recent(ctx: &MenuContext) -> Vec<MenuEntry> {
    let mut entries: Vec<MenuEntry> = ctx
        .recent_projects
        .iter()
        .map(|path| {
            let label = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            item_named(label, MenuMessage::OpenRecentProject(path.clone()))
        })
        .collect();
    if entries.is_empty() {
        entries.push(unavailable(ctx, ids::START_NO_RECENT_TITLE));
    }
    entries.push(SEP);
    entries.push(item_if(
        ctx,
        menu_ids::MENU_FILE_CLEAR_RECENT,
        MenuMessage::ClearRecentProjects,
        !ctx.recent_projects.is_empty(),
    ));
    entries
}

fn library(ctx: &MenuContext) -> Vec<MenuEntry> {
    vec![
        item(
            ctx,
            menu_ids::MENU_FILE_OPEN_LIBRARY,
            MenuMessage::LibraryOpenLibrary,
        ),
        SEP,
        item_if(
            ctx,
            menu_ids::MENU_FILE_PLACE_COMPONENT,
            MenuMessage::LibraryPlaceComponent,
            ctx.commands.has_schematic,
        ),
    ]
}

fn export(ctx: &MenuContext) -> Vec<MenuEntry> {
    vec![
        // No shortcut: Ctrl+P is shown on File > Print, which opens this
        // same modal. Gated like Print.
        item_if(
            ctx,
            menu_ids::MENU_FILE_EXPORT_PDF,
            MenuMessage::ExportPdf,
            enabled(ctx, "print"),
        ),
        // The BOM template dialog (#112), named by its result (mockup row
        // 112); Tools ▸ Reports ▸ Bill of Materials… opens BOM Studio.
        item_if(
            ctx,
            menu_ids::MENU_FILE_EXPORT_BOM,
            MenuMessage::ExportBom,
            ctx.commands.has_schematic,
        ),
        // The board and its parts as a STEP model (#2488); greyed without
        // a board in view.
        cmd_item_gated(ctx, cmd("export_board_step", "")),
        // The project's Design Notebook as PDF (mockup row 202).
        cmd_item_gated(ctx, cmd("export_notebook_pdf", "")),
    ]
}

pub(super) fn edit(ctx: &MenuContext) -> Vec<MenuEntry> {
    let mut rows = vec![
        cmd_item_gated(ctx, cmd("undo", "Mod+Z")),
        cmd_item_gated(ctx, cmd("redo", "Ctrl+Y")),
        SEP,
        cmd_item_gated(ctx, cmd("cut", "Mod+X")),
        cmd_item_gated(ctx, cmd("copy", "Mod+C")),
        cmd_item_gated(ctx, cmd("paste", "Mod+V")),
        // Trunk spelling kept (not `Mod+`): the fallback is never shown while a keymap is active.
        cmd_item_gated(ctx, cmd("smart_paste", "Shift+Ctrl+V")),
        cmd_item_gated(ctx, cmd("duplicate", "Mod+D")),
        cmd_item_gated(ctx, cmd("delete_selection", "Del")),
        submenu(ctx, menu_ids::MENU_EDIT_MOVE, move_menu(ctx)),
    ];
    // Arrange orders schematic drawings only, so a board has no such row
    // (#2405).
    if !ctx.commands.pcb.shown {
        rows.push(submenu(ctx, menu_ids::MENU_EDIT_ARRANGE, arrange(ctx)));
    }
    // Where the board counts from (2026-11-18); greyed without an editable
    // board.
    rows.push(submenu(ctx, menu_ids::MENU_EDIT_ORIGIN, origin_menu(ctx)));
    rows.extend([
        SEP,
        cmd_item_gated(ctx, cmd("select_all", "Mod+A")),
        SEP,
        cmd_item_gated(ctx, cmd("find", "Mod+F")),
        cmd_item_gated(ctx, cmd("find_and_replace", "Ctrl+H")),
        // #2416: seeds from the object under the cursor or the one selected.
        cmd_item_gated(ctx, cmd("find_similar_objects", "")),
    ]);
    rows
}

/// Edit ▸ Move: move, turn and mirror the selection, on a sheet and on a
/// board (#2240). Flip Selection puts footprints on the other board side.
/// Gated by the commands, so a locked footprint greys the board rows.
fn move_menu(ctx: &MenuContext) -> Vec<MenuEntry> {
    vec![
        cmd_item_gated(ctx, cmd("move_object", "")),
        cmd_item_gated(ctx, cmd("move_selection", "")),
        SEP,
        cmd_item_gated(ctx, cmd("rotate_counterclockwise", "Space")),
        cmd_item_gated(ctx, cmd("rotate_clockwise", "Shift+Space")),
        cmd_item_gated(ctx, cmd("mirror_x", "X")),
        cmd_item_gated(ctx, cmd("mirror_y", "Y")),
        cmd_item_gated(ctx, cmd("flip_selection", "")),
    ]
}

/// Edit ▸ Origin (2026-11-18): set the board origin at a click, reset it to
/// the bottom-left of the board, or snap it to the outline corner nearest
/// the pointer.
fn origin_menu(ctx: &MenuContext) -> Vec<MenuEntry> {
    vec![
        cmd_item_gated(ctx, cmd("set_board_origin", "")),
        cmd_item_gated(ctx, cmd("reset_board_origin", "")),
        cmd_item_gated(ctx, cmd("snap_board_origin_to_corner", "")),
    ]
}

/// Edit ▸ Arrange: order the selected drawings. Circuit elements in the
/// selection are ignored, and with no drawing selected the rows are greyed.
/// No default shortcut, so these are plain rows gated by their commands; a
/// binding the user adds in the keymap still runs the command.
fn arrange(ctx: &MenuContext) -> Vec<MenuEntry> {
    let row = |command: &str, action: MenuMessage| {
        item_if_command(ctx, command, action, enabled(ctx, command))
    };
    vec![
        row("bring_drawings_to_front", MenuMessage::BringDrawingsToFront),
        row("send_drawings_to_back", MenuMessage::SendDrawingsToBack),
        row("bring_drawings_forward", MenuMessage::BringDrawingsForward),
        row("send_drawings_backward", MenuMessage::SendDrawingsBackward),
    ]
}

/// View with View ▸ Extensions, the installed extensions' panels, after the
/// built-in panel rows (#2495). With no extension panel the menu is the
/// built-in one, row for row.
pub(super) fn view(ctx: &MenuContext) -> Vec<MenuEntry> {
    let mut entries = view_built_in(ctx);
    if ctx.extension_panels.is_empty() {
        return entries;
    }
    let panels = ctx
        .extension_panels
        .iter()
        .map(|&kind| {
            panel_item(
                ctx,
                kind.title(),
                PanelKind::Extension(kind),
                MenuMessage::OpenExtensionPanel(kind),
            )
        })
        .collect();
    // Before the last separator, which ends the panel rows (the Window
    // submenu follows it); found by value, not by its place from the end.
    let at = entries
        .iter()
        .rposition(|entry| matches!(entry, MenuEntry::Separator))
        .unwrap_or(entries.len());
    entries.insert(at, submenu(ctx, ids::PANELS_LIST_GROUP_EXTENSIONS, panels));
    entries
}

fn view_built_in(ctx: &MenuContext) -> Vec<MenuEntry> {
    vec![
        cmd_item_gated(ctx, cmd("zoom_in_at_cursor", "Ctrl+=")),
        cmd_item_gated(ctx, cmd("zoom_out_at_cursor", "Ctrl+-")),
        cmd_item_gated(ctx, cmd("zoom_to_fit", "Home")),
        // Rotation 0°, Flip off, Fit (mockup row 194); no default key.
        cmd_item_gated(ctx, cmd("home_view", "")),
        SEP,
        // Trunk spelling kept (not `Mod+`): the fallback is never shown while a keymap is active.
        cmd_item_gated(ctx, cmd("toggle_visible_grid", "Shift+Ctrl+G")),
        cmd_item_gated(ctx, cmd("next_grid", "")),
        cmd_item_gated(ctx, cmd("toggle_auto_focus", "F9")),
        // Mockup row 197: the sheet's Notebook badges, on by default; greyed
        // with no sheet in view.
        cmd_toggle_gated(ctx, cmd("toggle_notebook_badges", "B"), ctx.notebook_badges),
        // #3666: the dashed sheet keepouts, off at launch, for this session;
        // greyed with no sheet in view, as Notebook Badges is.
        item_toggle_if(
            ctx,
            menu_ids::MENU_VIEW_SHOW_SHEET_KEEPOUTS,
            MenuMessage::ToggleSheetKeepouts,
            ctx.commands.has_schematic,
            ctx.sheet_keepouts,
        ),
        SEP,
        // The board view: greyed unless a PCB is open.
        cmd_item_gated(ctx, cmd("toggle_ratsnest", "")),
        cmd_item_gated(ctx, cmd("toggle_origin_marker", "")),
        cmd_item_gated(ctx, cmd("next_layer", "")),
        cmd_item_gated(ctx, cmd("prev_layer", "")),
        cmd_item_gated(ctx, cmd("next_signal_layer", "")),
        cmd_item_gated(ctx, cmd("toggle_single_layer_mode", "")),
        cmd_item_gated(ctx, cmd("toggle_layer_visibility", "")),
        cmd_item_gated(ctx, cmd("show_all_layers", "")),
        // The layer tabs' numbers (#2394).
        cmd_item_gated(ctx, cmd("toggle_layer_numbers", "")),
        // The board view's turn on screen (#2316); greyed without a PCB.
        cmd_item_gated(ctx, cmd("view_rotate", "")),
        cmd_item_gated(ctx, cmd("view_rotate_ccw", "")),
        cmd_item_gated(ctx, cmd("view_rotate_180", "")),
        cmd_item_gated(ctx, cmd("view_rotate_reset", "")),
        // The board seen from below (#2394); greyed without a PCB.
        cmd_item_gated(ctx, cmd("flip_board_view", "")),
        // The board in 3D, or flat again (#2390); greyed without a PCB.
        cmd_item_gated(ctx, cmd("view_board_3d", "")),
        // The 3D view's viewpoints the bar does not show, and its lighting
        // (D18, Caner 2026-12-03); greyed until the 3D view is shown.
        cmd_item_gated(ctx, cmd("view_board_3d_angled", "")),
        cmd_item_gated(ctx, cmd("view_board_3d_bottom", "")),
        cmd_item_gated(ctx, cmd("view_board_3d_left", "")),
        cmd_item_gated(ctx, cmd("view_board_3d_right", "")),
        cmd_item_gated(ctx, cmd("cycle_board_3d_lighting", "")),
        SEP,
        // Panels work without an active document (they show an empty
        // state), so these are always available.
        panel_item(
            ctx,
            ids::PANELS_KIND_PROJECTS,
            PanelKind::Projects,
            MenuMessage::OpenProjectsPanel,
        ),
        panel_item(
            ctx,
            ids::PANELS_KIND_COMPONENTS,
            PanelKind::Components,
            MenuMessage::OpenComponentsPanel,
        ),
        panel_item(
            ctx,
            ids::PANELS_KIND_NAVIGATOR,
            PanelKind::Navigator,
            MenuMessage::OpenNavigatorPanel,
        ),
        // Mockup row 165: docs/MENU_BAR.md#view-annotations
        panel_item(
            ctx,
            ids::PANELS_KIND_ANNOTATIONS,
            PanelKind::Annotations,
            MenuMessage::OpenAnnotationsPanel,
        ),
        panel_item(
            ctx,
            ids::PANELS_KIND_PROPERTIES,
            PanelKind::Properties,
            MenuMessage::OpenPropertiesPanel,
        ),
        panel_item(
            ctx,
            ids::PANELS_KIND_ERC,
            PanelKind::Erc,
            MenuMessage::OpenErcPanel,
        ),
        panel_item(
            ctx,
            ids::PANELS_KIND_MESSAGES,
            PanelKind::Messages,
            MenuMessage::OpenMessagesPanel,
        ),
        // #2458: docs/MENU_BAR.md#view-command-log
        panel_item(
            ctx,
            ids::PANELS_KIND_COMMAND_LOG,
            PanelKind::CommandLog,
            MenuMessage::OpenCommandLogPanel,
        ),
        panel_item(
            ctx,
            ids::PANELS_KIND_LAYERS,
            PanelKind::Layers,
            MenuMessage::OpenLayersPanel,
        ),
        // Mockup row 158: the Unions panel (every dock panel is listed,
        // DECISIONS 2026-11-19).
        panel_item(
            ctx,
            ids::PANELS_KIND_UNIONS,
            PanelKind::Unions,
            MenuMessage::OpenUnionsPanel,
        ),
        // #3666, mockup row m234: the project's modules.
        panel_item(
            ctx,
            ids::PANELS_KIND_MODULES,
            PanelKind::Modules,
            MenuMessage::OpenModulesPanel,
        ),
        // #2416: the Net Inspector panel (docs/MENU_BAR.md#view-net-inspector),
        // and the Active Bar's selection filter of the sheet in view.
        cmd_item_gated(ctx, cmd("open_net_inspector", "")),
        // The Compiled Design panel (#1308, docs/MENU_BAR.md#view-compiled-design).
        cmd_item_gated(ctx, cmd("open_compiled_design", "")),
        cmd_item_gated(ctx, cmd("open_selection_filter", "")),
        SEP,
        // The old Window root, rows unchanged (#2524): docs/MENU_BAR.md#root-menus
        submenu(ctx, menu_ids::MENU_WINDOW, window(ctx)),
    ]
}

/// Place follows the document in view: a board's tools on a board (#2360),
/// a sheet's everywhere else.
pub(super) fn place(ctx: &MenuContext) -> Vec<MenuEntry> {
    if ctx.commands.pcb.shown {
        board_place(ctx)
    } else {
        sheet_place(ctx)
    }
}

/// Place on a board: the board placement tools, each running the command its
/// PCB Active Bar button runs (one table, #2352, #2373, #2505), with the
/// Dimension submenu of the dimension kinds after String (#2507), the
/// Graphics submenu of drawings on non-copper layers (#2424), then Board
/// Sketch, which draws the outline, cutouts and keepouts.
fn board_place(ctx: &MenuContext) -> Vec<MenuEntry> {
    let row = |tool: BoardPlaceTool| cmd_item_gated(ctx, cmd(tool.command(), ""));
    let mut rows: Vec<MenuEntry> = Vec::new();
    for tool in BoardPlaceTool::PLACE_MENU {
        rows.push(row(tool));
        if tool == BoardPlaceTool::TextString {
            let kinds = BoardPlaceTool::DIMENSION_MENU
                .into_iter()
                .map(row)
                .collect();
            rows.push(submenu(ctx, menu_ids::MENU_PLACE_DIMENSION, kinds));
        }
    }
    let graphics = BoardPlaceTool::GRAPHICS_MENU.into_iter().map(row).collect();
    rows.extend([
        submenu(ctx, menu_ids::MENU_PLACE_GRAPHICS, graphics),
        SEP,
        cmd_item_gated(ctx, cmd("board_sketch", "")),
    ]);
    rows
}

/// Place on a sheet: the wiring, part and text rows, then every other
/// placement tool of the Active Bar in its group (#2415).
fn sheet_place(ctx: &MenuContext) -> Vec<MenuEntry> {
    let mut rows = vec![
        cmd_item_gated(ctx, cmd("place_wire", "W")),
        cmd_item_gated(ctx, cmd("place_bus", "B")),
        cmd_item_gated(ctx, cmd("place_bus_entry", "")),
        cmd_item_gated(ctx, cmd("place_net_label", "L")),
        SEP,
        cmd_item_gated(ctx, cmd("open_components_panel", "P")),
        cmd_item_gated(ctx, cmd("place_power_symbol", "P")),
        cmd_item_gated(ctx, cmd("place_junction", "J")),
        SEP,
        item_if(
            ctx,
            menu_ids::MENU_PLACE_TEXT,
            MenuMessage::PlaceText,
            ctx.commands.has_schematic,
        ),
        cmd_item_gated(ctx, cmd("place_text_frame", "")),
        // #3522 W5, mockup #m231: one row, the timing skeleton on the cursor.
        cmd_item_gated(ctx, cmd("place_timing_diagram", "")),
        cmd_item_gated(ctx, cmd("place_note", "")),
        // Runs `place_no_connect`, so the row shows its key (#2416); the
        // command has no menu text of its own.
        cmd_item_gated_as(
            ctx,
            cmd("place_no_connect", ""),
            ctx.i18n
                .message(menu_ids::MENU_PLACE_NO_CONNECT, &[])
                .into_string(),
        ),
        cmd_item_gated(ctx, cmd("place_sheet_entry", "")),
        SEP,
        // #1667: another sheet's content, or a DXF drawing, on the cursor.
        cmd_item_gated(ctx, cmd("place_design_block", "")),
        cmd_item_gated(ctx, cmd("import_graphics", "")),
        SEP,
    ];
    rows.extend(super::sheet_place::tool_groups(ctx));
    rows
}

pub(super) fn design(ctx: &MenuContext) -> Vec<MenuEntry> {
    vec![
        update_pcb_row(ctx),
        update_schematics_row(ctx),
        // #2234: enter or leave the sketch of the board in view; greyed
        // with no PCB.
        cmd_item_gated(ctx, cmd("board_sketch", "")),
        // #2401: the layer stack manager of the board in view.
        cmd_item_gated(ctx, cmd("board_layer_stack", "")),
        // #2457: rooms of the board in view; greyed without a project.
        submenu(
            ctx,
            menu_ids::MENU_DESIGN_ROOMS,
            vec![cmd_item_gated(ctx, cmd("create_rooms_from_sheets", ""))],
        ),
        SEP,
        cmd_item_gated(ctx, cmd("open_parameter_manager", "")),
        // #2416: the project's net-class table, in its own panel.
        cmd_item_gated(ctx, cmd("open_net_classes", "")),
        // #1282: the project's differential pair classes, in a dialog.
        cmd_item_gated(ctx, cmd("open_diff_pair_classes", "")),
        // #2398: the project's design rules as a document tab; greyed with
        // no project open.
        cmd_item_gated(ctx, cmd("open_rules", "")),
        // #3666: the ERC dialog's Layout page, its keepout tool, modules.
        item_if(
            ctx,
            menu_ids::MENU_DESIGN_SCHEMATIC_LAYOUT_RULES,
            MenuMessage::OpenSchematicLayoutRules,
            ctx.commands.has_open_project,
        ),
        submenu(
            ctx,
            menu_ids::MENU_DESIGN_SCHEMATIC_LAYOUT,
            vec![item_if(
                ctx,
                menu_ids::MENU_DESIGN_DRAW_KEEPOUT,
                MenuMessage::DrawSheetKeepout,
                ctx.commands.has_schematic,
            )],
        ),
        submenu(
            ctx,
            menu_ids::MENU_DESIGN_MODULES,
            vec![item_if(
                ctx,
                menu_ids::MENU_DESIGN_NEW_MODULE,
                MenuMessage::NewModuleFromSelection,
                ctx.commands.has_schematic,
            )],
        ),
        SEP,
        // #1276: bottom-up hierarchy; greyed with no sheet in view.
        cmd_item_gated(ctx, cmd("create_sheet_symbol_from_sheet", "")),
        cmd_item_gated(ctx, cmd("sync_sheet_entries", "")),
    ]
}

/// Design ▸ Update PCB Document `<board>` on a schematic, Import Changes
/// From `<project>` on a board (#1312): one command, worded for the
/// document in view.
fn update_pcb_row(ctx: &MenuContext) -> MenuEntry {
    use signex_i18n::{ids, t};
    let i18n = &ctx.i18n;
    let label = match &ctx.pcb_sync {
        Some(PcbSyncLabel::UpdateBoard(Some(board))) => {
            t!(i18n, ids::UPDATE_PCB_MENU_UPDATE_BOARD, "board" => board.as_str())
        }
        Some(PcbSyncLabel::ImportFrom(project)) => {
            t!(i18n, ids::UPDATE_PCB_MENU_IMPORT, "project" => project.as_str())
        }
        Some(PcbSyncLabel::UpdateBoard(None)) | None => t!(i18n, ids::UPDATE_PCB_MENU_UPDATE),
    };
    cmd_item_gated_as(
        ctx,
        cmd("update_pcb_from_schematic", ""),
        label.into_string(),
    )
}

/// Design ▸ Update Schematics in `<project>` (#1312): Back Annotate, the
/// board-side mirror of the row above. The project is named on a board.
fn update_schematics_row(ctx: &MenuContext) -> MenuEntry {
    use signex_i18n::{ids, t};
    let i18n = &ctx.i18n;
    let label = match &ctx.pcb_sync {
        Some(PcbSyncLabel::ImportFrom(project)) => {
            t!(i18n, ids::BACK_ANNOTATE_MENU_UPDATE_IN, "project" => project.as_str())
        }
        _ => t!(i18n, ids::BACK_ANNOTATE_MENU_UPDATE),
    };
    cmd_item_gated_as(
        ctx,
        cmd("back_annotate_schematics", ""),
        label.into_string(),
    )
}

pub(super) fn project(ctx: &MenuContext) -> Vec<MenuEntry> {
    vec![
        // F8 (`run_erc`) runs ERC at once; this row opens the dialog.
        cmd_item_gated(ctx, cmd("open_erc_dialog", "")),
        // #1300: writes contents.snxsch and adds it to the project.
        cmd_item_gated(ctx, cmd("add_table_of_contents", "")),
        // #2462: the report of every difference between the schematic and
        // the board, gated like Update PCB.
        cmd_item_gated(ctx, cmd("compare_board_with_schematic", "")),
        SEP,
        // Mockup rows 195 and 201: docs/MENU_BAR.md#project-design-notebook
        submenu(
            ctx,
            menu_ids::MENU_PROJECT_DESIGN_NOTEBOOK,
            vec![
                cmd_item_gated(ctx, cmd("open_design_notebook", "")),
                cmd_item_gated(ctx, cmd("generate_design_notebook", "")),
            ],
        ),
        // Mockup row 171 (#3178): docs/MENU_BAR.md#project-block-diagram
        submenu(
            ctx,
            menu_ids::MENU_PROJECT_BLOCK_DIAGRAM,
            vec![
                cmd_item_gated(ctx, cmd("generate_block_diagram", "")),
                cmd_item_gated(ctx, cmd("regenerate_block_diagram", "")),
            ],
        ),
        SEP,
        // Gated like Close Project: with no project there is no tab to open.
        item_if_command(
            ctx,
            "open_project_options",
            MenuMessage::OpenProjectOptions,
            ctx.commands.has_open_project,
        ),
        // #1291 (mockup row 206): the project's checklist as a document tab;
        // greyed with no project open.
        cmd_item_gated(ctx, cmd("open_design_checklist", "")),
        SEP,
        item_if(
            ctx,
            menu_ids::MENU_PROJECT_CLOSE,
            MenuMessage::CloseProject,
            ctx.commands.has_open_project,
        ),
    ]
}

/// Tools ▸ Reports: every output of the open schematic, then the board's
/// reports. The BOM row opens the BOM Studio tab (#2793); the BOM template
/// dialog is File ▸ Export ▸ BOM….
fn reports(ctx: &MenuContext) -> Vec<MenuEntry> {
    let has_schematic = ctx.commands.has_schematic;
    vec![
        item_if(
            ctx,
            menu_ids::MENU_REPORTS_BOM,
            MenuMessage::OpenBomStudio,
            has_schematic,
        ),
        item_if(
            ctx,
            menu_ids::MENU_REPORTS_NETLIST,
            MenuMessage::ExportNetlist,
            has_schematic,
        ),
        item_if(
            ctx,
            menu_ids::MENU_REPORTS_ERC,
            MenuMessage::ExportErcReport,
            has_schematic,
        ),
        SEP,
        // The board's reports (#2404), greyed without a board in view, in
        // mockup row 4's order: Board Print, the report tables, Net
        // Lengths and its CSV (#2923, Caner 2026-11-30), then the rest.
        cmd_item_gated(ctx, cmd("board_print", "")),
        cmd_item_gated(ctx, cmd("board_report_bom", "")),
        cmd_item_gated(ctx, cmd("board_report_netlist", "")),
        cmd_item_gated(ctx, cmd("board_report_net_length", "")),
        cmd_item_gated(ctx, cmd("export_net_lengths_csv", "")),
        cmd_item_gated(ctx, cmd("board_report_components", "")),
        cmd_item_gated(ctx, cmd("export_board_report", "")),
        // #2486: the assembly drawings as SVG files.
        cmd_item_gated(ctx, cmd("export_assembly_svg", "")),
    ]
}

/// Tools ▸ Annotation. The first three rows need an open schematic:
/// annotating without one is meaningless.
fn annotation(ctx: &MenuContext) -> Vec<MenuEntry> {
    let has_schematic = ctx.commands.has_schematic;
    vec![
        item_if(
            ctx,
            menu_ids::MENU_TOOLS_ANNOTATE,
            MenuMessage::Annotate,
            has_schematic,
        ),
        item_if(
            ctx,
            menu_ids::MENU_TOOLS_RESET_DESIGNATORS,
            MenuMessage::AnnotateReset,
            has_schematic,
        ),
        item_if(
            ctx,
            menu_ids::MENU_TOOLS_RESET_DUPLICATE_DESIGNATORS,
            MenuMessage::AnnotateResetDuplicates,
            has_schematic,
        ),
        SEP,
        cmd_item_gated(ctx, cmd("annotate_schematic_quietly", "Alt+A")),
        cmd_item_gated(ctx, cmd("force_annotate_all_schematics", "Shift+Alt+A")),
        SEP,
        // Back Annotate: docs/MENU_BAR.md#back-annotate
        cmd_item_gated(ctx, cmd("back_annotate_schematics", "")),
        // The editable numbering dialog: docs/MENU_BAR.md#number-schematic-sheets
        cmd_item_gated(ctx, cmd("number_schematic_sheets", "")),
    ]
}

pub(super) fn tools(ctx: &MenuContext) -> Vec<MenuEntry> {
    vec![
        submenu(ctx, menu_ids::MENU_TOOLS_ANNOTATION, annotation(ctx)),
        // The old Reports root, rows unchanged: docs/MENU_BAR.md#root-menus
        submenu(ctx, menu_ids::MENU_REPORTS, reports(ctx)),
        SEP,
        // The project's parts and their row's footprints:
        // docs/MENU_BAR.md#tools-assign-footprints
        cmd_item_gated(ctx, cmd("assign_footprints", "")),
        // A dot on every bare pin touch of the sheet in view:
        // docs/MENU_BAR.md#tools-repair-pin-junctions
        cmd_item_gated(ctx, cmd("repair_pin_junctions", "")),
        // Opens or focuses a Library Browser tab: docs/MENU_BAR.md#tools-library-editor
        cmd_item_gated(ctx, cmd("open_library_browser", "")),
        SEP,
        // Runs `run_drc` on the PCB in view; greyed with no PCB open.
        cmd_item_gated(ctx, cmd("run_drc", "")),
        // The DRC results and board Net Classes panels (#2399, #2400):
        // docs/MENU_BAR.md#tools-drc-results
        cmd_item_gated(ctx, cmd("open_drc_panel", "")),
        cmd_item_gated(ctx, cmd("open_net_classes_panel", "")),
        // Positional Re-Annotate of the PCB in view (#1312):
        // docs/MENU_BAR.md#tools-reannotate-board
        cmd_item_gated(ctx, cmd("reannotate_board", "")),
        // #2216: docs/MENU_BAR.md#tools-repour
        cmd_item_gated(ctx, cmd("repour_selected", "")),
        cmd_item_gated(ctx, cmd("repour_all", "")),
        // #2506: docs/MENU_BAR.md#tools-repour
        cmd_item_gated(ctx, cmd("unfill_selected", "")),
        // Mockup row 178: docs/MENU_BAR.md#tools-repour
        cmd_item_gated(ctx, cmd("polygon_manager", "")),
        SEP,
        // #2408, #2409: the board edits on the board in view and its
        // selection: docs/MENU_BAR.md#tools-board-edits
        cmd_item_gated(ctx, cmd("stitch_vias", "")),
        cmd_item_gated(ctx, cmd("add_teardrops", "")),
        cmd_item_gated(ctx, cmd("remove_teardrops", "")),
        // #3499: each opens its dialog with a preview.
        cmd_item_gated(ctx, cmd("remove_unused_pad_shapes", "")),
        cmd_item_gated(ctx, cmd("restore_pad_shapes", "")),
        cmd_item_gated(ctx, cmd("gloss_selected_routes", "")),
        cmd_item_gated(ctx, cmd("board_shape_from_selection", "")),
        cmd_item_gated(ctx, cmd("keepout_from_selection", "")),
        cmd_item_gated(ctx, cmd("arrange_in_box", "")),
        // #2410: array the board in view into a panel, or make it single
        // again; one undo step each. docs/PANELISATION.md
        cmd_item_gated(ctx, cmd("panelize_board", "")),
        cmd_item_gated(ctx, cmd("remove_board_panel", "")),
        SEP,
        // #1312: Cross Probe shows the selection on the other side; Cross
        // Select Mode (checked while on) mirrors every selection there.
        cmd_item_gated(ctx, cmd("cross_probe", "")),
        cmd_toggle(
            ctx,
            cmd("toggle_cross_select_mode", "Mod+Shift+X"),
            ctx.cross_select,
        ),
        SEP,
        item_if(
            ctx,
            menu_ids::MENU_TOOLS_UP_HIERARCHY,
            MenuMessage::AscendToParentSheet,
            enabled(ctx, "navigate_up_hierarchy"),
        ),
        SEP,
        // Multi-part flow: acts only on a `.snxsym` editor tab, and Remove
        // Part only on a part after the first.
        item_if(
            ctx,
            menu_ids::MENU_TOOLS_NEW_PART,
            MenuMessage::ToolsNewPart,
            new_part_menu_enabled(&ctx.commands),
        ),
        item_if(
            ctx,
            menu_ids::MENU_TOOLS_REMOVE_PART,
            MenuMessage::ToolsRemovePart,
            remove_part_menu_enabled(&ctx.commands),
        ),
        SEP,
        // The STEP model of the footprint being edited (#3132):
        // docs/MENU_BAR.md#tools-attach-step-model
        cmd_item_gated(ctx, cmd("footprint_attach_step", "")),
        // Opens the options of the library the active editor tab is in.
        item_if(
            ctx,
            menu_ids::MENU_TOOLS_DOCUMENT_OPTIONS,
            MenuMessage::ToolsDocumentOptions,
            ctx.commands.has_library_editor,
        ),
        SEP,
        item(
            ctx,
            menu_ids::MENU_TOOLS_PASSIVE_CALCULATOR,
            MenuMessage::OpenPassiveCalculator,
        ),
        SEP,
        cmd_item(ctx, cmd("open_preferences", "Mod+,")),
    ]
    .into_iter()
    .chain(external_tools(ctx))
    .collect()
}

/// Tools ▸ External Tools: one row per tool listed in `prefs.json`, below
/// one separator at the end of Tools; nothing at all while none is listed.
/// docs/MENU_BAR.md#tools-external-tools
fn external_tools(ctx: &MenuContext) -> Vec<MenuEntry> {
    if ctx.external_tools.is_empty() {
        return Vec::new();
    }
    let rows = ctx
        .external_tools
        .iter()
        .enumerate()
        .map(|(index, name)| item_named(name.clone(), MenuMessage::RunExternalTool(index)))
        .collect();
    vec![SEP, submenu(ctx, menu_ids::MENU_TOOLS_EXTERNAL_TOOLS, rows)]
}

/// View ▸ Window: the document panes of the main window (#2249) and the
/// undocked document windows.
fn window(ctx: &MenuContext) -> Vec<MenuEntry> {
    let previews = &ctx.tile_previews;
    let tile = |id, preview| with_preview(cmd_item_gated(ctx, cmd(id, "")), preview);
    vec![
        // Untile is live while tiled: docs/MENU_BAR.md#window-tile. Each
        // tile row previews its panes while hovered (mockup row 207).
        tile("tile_windows_horizontally", previews.horizontal.as_ref()),
        tile("tile_windows_vertically", previews.vertical.as_ref()),
        tile("tile_windows_grid", previews.grid.as_ref()),
        cmd_item_gated(ctx, cmd("untile_documents", "")),
        // Mockup row 207: docs/MENU_BAR.md#window-split
        cmd_item_gated(ctx, cmd("split_pane_right", "")),
        cmd_item_gated(ctx, cmd("split_pane_down", "")),
        cmd_item_gated(ctx, cmd("open_second_view", "")),
        SEP,
        // Mockup row 166: docs/MENU_BAR.md#window-layouts
        submenu(ctx, menu_ids::MENU_WINDOW_LAYOUTS, layouts(ctx)),
        cmd_item_gated(ctx, cmd("close_all_documents", "")),
    ]
}

/// View ▸ Window ▸ Layouts (mockup row 166): the built-ins (the active one checked),
/// your layouts, each group under its header caption, then Save Layout…,
/// Manage Layouts… and, while the active built-in carries your edit, its
/// Reset row.
fn layouts(ctx: &MenuContext) -> Vec<MenuEntry> {
    use crate::workspace_layouts::BuiltinLayout;
    let menu = &ctx.layouts;
    let mut rows = vec![header(ctx, menu_ids::MENU_WINDOW_LAYOUTS_BUILTIN)];
    for (row, builtin) in [
        (cmd("apply_layout_schematic", ""), BuiltinLayout::Schematic),
        (cmd("apply_layout_board", ""), BuiltinLayout::Layout),
        (cmd("apply_layout_review", ""), BuiltinLayout::Review),
        (cmd("apply_layout_notebook", ""), BuiltinLayout::Notebook),
    ] {
        rows.push(cmd_toggle(ctx, row, menu.active_builtin == Some(builtin)));
    }
    if !menu.user.is_empty() {
        rows.push(header(ctx, menu_ids::MENU_WINDOW_LAYOUTS_YOURS));
        for layout in &menu.user {
            rows.push(MenuEntry::Item(super::MenuItem {
                label: layout.name.clone(),
                shortcut: None,
                state: super::ItemState::Live {
                    action: MenuMessage::WorkspaceLayoutChosen(layout.id.clone()),
                    is_enabled: true,
                },
                checked: Some(layout.active),
                icon: None,
                preview: None,
            }));
        }
    }
    rows.push(SEP);
    // Mockup row 166: the save and undo glyphs on Save Layout… and Reset.
    rows.push(with_icon(
        cmd_item(ctx, cmd("save_workspace_layout", "")),
        MenuIcon::Save,
    ));
    rows.push(cmd_item(ctx, cmd("manage_workspace_layouts", "")));
    if let Some(name) = &menu.resettable {
        let label = ctx.i18n.message_plain(
            menu_ids::MENU_WINDOW_LAYOUTS_RESET,
            &[("name", signex_i18n::Arg::from(name.as_str()))],
        );
        rows.push(with_icon(
            cmd_item_gated_as(ctx, cmd("reset_workspace_layout", ""), label),
            MenuIcon::Reset,
        ));
    }
    rows
}

pub(super) fn help(ctx: &MenuContext) -> Vec<MenuEntry> {
    vec![
        item(ctx, menu_ids::MENU_HELP_ABOUT, MenuMessage::OpenAbout),
        item(
            ctx,
            menu_ids::MENU_HELP_DOCUMENTATION,
            MenuMessage::OpenDocumentation,
        ),
        item(
            ctx,
            menu_ids::MENU_HELP_REPORT_ISSUE,
            MenuMessage::ReportIssue,
        ),
        item(ctx, ids::START_OPEN_SAMPLE, MenuMessage::OpenSampleProject),
        SEP,
        cmd_item(ctx, cmd("show_current_command_hotkeys", "F1")),
        // Mockup row 14: the first-run card again, from Help.
        item(
            ctx,
            menu_ids::MENU_HELP_WELCOME_TIPS,
            MenuMessage::OpenWelcomeTips,
        ),
    ]
}
