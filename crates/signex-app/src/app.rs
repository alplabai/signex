//! Main Iced application — module root, update loop, view tree.

use iced::{Task, Theme};
use signex_types::coord::Unit;
use signex_types::theme::ThemeId;

use crate::canvas::CanvasEvent;
use crate::dock::PanelPosition;
use crate::menu_bar::{self, MenuMessage};
use crate::tab_bar::{self, TabMessage};
use crate::toolbar::ToolMessage;

mod actions;
pub(crate) mod agent;
pub(crate) mod agreed_discards;
pub(crate) mod answer_guard;
pub(crate) mod assign_footprints;
pub(crate) mod back_annotate;
// Mockup row 171: the block diagram document tab.
pub mod block_diagram;
pub use block_diagram::{BlockDiagramMsg, BlockDiagrams};
pub(crate) mod block_diagram_export;
pub(crate) mod block_diagram_sync;
pub use block_diagram_sync::BlockDiagramSyncMsg;
pub(crate) mod board_limit_report;
#[cfg(test)]
mod board_limit_report_tests;
pub(crate) mod board_output;
pub(crate) mod board_pad_shapes;
pub(crate) mod board_panel;
pub(crate) mod board_reannotate;
pub(crate) mod board_reuse;
pub(crate) mod board_tools;
// #2793: the BOM Studio page tab.
pub(crate) mod bom_tab;
mod bootstrap;
#[cfg(any(test, feature = "__internal_tests"))]
pub(crate) use bootstrap::desktop_admission;
pub(crate) use bootstrap::standalone_journal::{read_access_journal, read_edit_journal};
pub(crate) mod branch_checkout;
pub(crate) mod channel_view;
pub(crate) mod command;
pub(crate) mod command_export;
#[cfg(test)]
mod command_export_tests;
pub mod command_palette;
pub(crate) mod commit_waits;
pub(crate) mod compare_board;
pub(crate) mod compiled_design;
pub mod contracts;
pub(crate) mod converter_port;
pub(crate) mod core;
mod dir_listing;
pub(crate) mod dispatch;
mod document;
pub mod document_ids;
mod document_lease;
pub mod document_read;
mod documents;
pub(crate) mod edge_pan;
pub(crate) mod engine_ids;
pub(crate) mod engine_notices;
pub(crate) mod fab_outputs;
pub(crate) mod full_window;
pub use full_window::FullWindowMsg;
// #1282: Design ▸ Differential Pair Classes….
pub(crate) mod diff_pair_classes;
pub use diff_pair_classes::{
    DiffPairClassesMsg, DiffPairClassesState, PairClassField, PairClassProblem, PairMemberRow,
};
mod export_stamp;
pub(crate) mod file_extension;
pub(crate) mod folder_export;
#[cfg(test)]
mod folder_export_tests;
pub(crate) mod folder_listing;
mod library_folder_check;
#[cfg(test)]
mod library_folder_check_tests;
#[cfg(test)]
mod library_kind_folder_tests;
// #3401: a missing font's notice and Replace across the project.
pub(crate) mod font_notices;
pub use font_notices::{FontReplaces, MissingFontMsg};
// #3401 Q13: the Font list's Add installed font... picker.
pub(crate) mod installed_fonts;
pub use installed_fonts::{InstalledFontPicker, InstalledFontPickerMsg};
pub mod gerber_read;
// Mockup rows 193 and 193f: the Gerber Viewer tab.
pub mod gerber_viewer;
pub use gerber_viewer::{GerberViewerMsg, GerberViewerState};
pub(crate) mod handle_fs;
mod handlers;
pub(crate) mod held_path_ops;
#[cfg(test)]
pub(crate) mod hierarchy_fixture;
// #1116: images placed on a sheet as project assets.
pub(crate) mod images;
pub use images::ImagesMsg;
mod layer_stack_tab;
pub(crate) mod layout_plan;
mod length_matching_tab;
mod library_delete;
mod load_gateway;
mod loose_binding;
mod mutation_gateway;
pub(crate) mod new_project;
pub(crate) mod output_job;
// #2945, mockup row 201: Generate design notebook.
pub(crate) mod notebook_generate;
pub use notebook_generate::{NotebookGenerateMsg, NotebookGenerateUi};
// #2977, mockup row 200: the notebook tab's Python cells.
pub mod notebook_cells;
pub(crate) mod notebook_measurements;
// Mockup row 202: Export Design Notebook PDF and `export_notebook_pdf`.
pub(crate) mod notebook_pdf;
pub use notebook_pdf::{NotebookPdfMsg, NotebookPdfState};
pub(crate) mod notebook_project;
pub mod notebook_references;
// Mockup row 195: the Design Notebook tab.
pub mod notebook_tab;
pub use notebook_tab::NotebookMsg;
// #3845: objects outside the sheet border, as the canvas cues them.
pub(crate) mod off_sheet;
pub(crate) mod pad_align;
pub(crate) mod page_tab;
pub(crate) mod parameter_io;
pub mod parent_reference_disk;
mod parked_sheets;
pub mod path_op_jobs;
pub mod path_ops;
mod picked_file;
#[cfg(test)]
mod picked_file_tests;
pub(crate) mod pin_import;
pub(crate) mod pin_junction_repair;
mod pin_table_tab;
mod polygon_manager_tab;
// #1313: the power tree run behind `query_power_tree`.
mod power_tree;
pub(crate) mod project_bodies;
mod project_bom;
pub mod project_entry_disk;
pub(crate) mod project_git;
pub(crate) mod project_open_notes;
pub(crate) mod project_save_as;
mod project_tab;
pub(crate) mod projector;
pub(crate) mod rail_rename;
pub use rail_rename::RailRenameMsg;
pub(crate) mod distributor_port;
mod history_port;
pub(crate) mod recovery_copies;
#[cfg(test)]
mod recovery_copies_tests;
mod repository_port;
#[cfg(test)]
mod repository_port_tests;
pub(crate) mod reserved_variables;
pub(crate) mod root_binding;
#[cfg(test)]
mod root_binding_tests;
mod store_failure;
mod tree_symbol_read;
#[cfg(test)]
mod tree_symbol_read_tests;
pub(crate) mod unnamed_net_parameters;
// Mockup row 203 (#1114): rich text notes, their compiles and the editor.
pub mod rich_note;
// #3522, mockup #m231: timing diagrams on a sheet, drawn in tasks.
pub mod timing;
pub use timing::TimingMsg;
mod quit_end;
pub(crate) mod rooms;
mod row_editors;
mod rules_tab;
pub(crate) mod running_exports;
pub(crate) mod sch_tables;
// #3666: the Layout page of the ERC dialog, the Modules panel, keepouts.
pub mod schematic_layout;
pub(crate) mod sheet_frame_notes;
mod sheet_in_view;
pub(crate) mod sheet_numbering;
pub(crate) mod sheet_repairs;
pub(crate) mod sheet_swap;
pub(crate) mod sheet_sync;
// #3510: the frame templates Page Options picks from.
pub(crate) mod sheet_templates;
// #4540: the open note on pours that hold their source file's fill.
pub(crate) mod sheet_write;
pub mod snippets_panel;
pub(crate) mod source_fill_notes;
// #3739: the stand-in font texts the canvas marks, worked out in `update`.
pub(crate) mod stand_in_texts;
pub(crate) mod symbol_repairs;
pub mod todo_panel;
pub mod unions;
pub use project_git::ProjectGitMsg;
pub use project_save_as::{SaveProjectAsMsg, SaveProjectAsState};
pub use project_tab::{ProjectGeneralFacts, ProjectSection, ProjectTabMsg, ProjectTabState};
pub use rules_tab::{RulesTabMsg, RulesTabState};
pub use sch_tables::TablesMsg;
pub(crate) mod design_read;
pub(crate) mod design_reuse;
pub(crate) mod designator_scan;
// #3511: Device Sheet Symbol, the picker and the tool.
pub(crate) mod device_sheet;
pub use device_sheet::DeviceSheetMsg;
#[cfg(test)]
mod designator_scan_tests;
pub(crate) mod document_setup;
#[cfg(test)]
mod edit_tail_seam_tests;
#[cfg(test)]
mod edit_tail_tests;
#[cfg(test)]
mod effect_clock_tests;
#[cfg(test)]
pub(in crate::app) mod headless_run_tests;
pub mod palette_index;
#[cfg(test)]
mod palette_index_tests;
pub(crate) mod pcb_bar_groups;
mod pcb_dirty_adapter;
pub(crate) mod pcb_tools;
pub(crate) mod project_sheets;
pub(crate) mod read_only_project;
mod read_only_refusal;
pub mod restore_job;
mod runtime;
pub(crate) mod saved_channel_naming;
mod selection_request;
pub(crate) mod sheet_hierarchy;
mod state;
pub mod window_geometry;
pub(crate) mod worker_join;
pub(crate) use state::library_entry;
pub(crate) use state::net_nav::ProjectNetData;
pub(crate) use state::rule_profile_ui;
pub(crate) use state::scope::{deepest_owner, deepest_owners, path_key_with};
pub(crate) use state::untrusted_file;
// The editor's zoom-to-selection box, which the document viewer frames with.
pub(crate) use handlers::canvas::fit_view::fit_rect;
// The Harness Connector tool's preview is the connector its click places.
pub(crate) use handlers::canvas::place_harness::previewed_connector;
// The two-click tools' previews are the objects their clicks place (#4142).
pub(crate) use handlers::canvas::{
    arc_drawing, blanket_directive, circle_drawing, compile_mask_directive, line_drawing,
    polyline_drawing, previewed_child_sheet, previewed_polyline, rect_drawing,
};
// A one-point tool's ghost is the object its click places.
pub(crate) use handlers::canvas::point_preview::point_preview;
pub(crate) use state::volume_case::{probe_directory_case, probe_folder_case};
// The Library dialogs' window-size tests name the modal they open.
#[cfg(test)]
pub(crate) use state::ModalId;
// The extension tests (#3034) build a sheet the way the app's own tests do.
#[cfg(test)]
pub(crate) use handlers::editing_commands::net_color_driver::add_sheet_with;
// Tests that read a board's fills land its board job first (#3984).
#[cfg(test)]
pub(crate) use handlers::pcb_board_job_tests::land_board_work;
pub(crate) mod cross_refs;
#[cfg(test)]
mod draft_save_point_tests;
#[cfg(test)]
mod footprint_content_tests;
pub(crate) mod footprint_draft;
#[cfg(test)]
pub(crate) mod footprint_fixture_tests;
mod footprint_history;
pub(crate) mod footprint_pad;
#[cfg(test)]
mod footprint_paths_tests;
mod footprint_provenance;
#[cfg(test)]
mod footprint_save_sync_tests;
#[cfg(test)]
mod footprint_selection_undo_tests;
pub(crate) mod footprint_solve;
#[cfg(test)]
mod footprint_split_tests;
pub(crate) mod stitched_netlist;
mod symbol_draft;
pub(crate) mod symbol_edit;
mod symbol_history;
#[cfg(test)]
mod symbol_selection_undo_tests;
#[cfg(test)]
mod symbol_split_tests;
// The shared toast surface (#3350).
pub(crate) mod toast;
pub use toast::ToastMsg;
mod default_rule_profile;
mod undo_depth;
mod undo_groups;
pub(crate) mod unread_sheets;
pub(crate) mod update_pcb;
pub use undo_groups::{UndoGroupKind, UndoGroupSheets};
// Mockup rows 208 and 209: a part changed in one variant from the canvas.
pub(crate) mod variant_part_edit;
pub use variant_part_edit::VariantPartEditMsg;
pub(crate) mod view;

pub use assign_footprints::{
    AssignFilter, AssignFootprintsMsg, AssignFootprintsState, AssignProblem, FootprintOffer,
    FootprintPart, PartAccess, TickedBar,
};
pub use back_annotate::{BackAnnotateMsg, BackAnnotateState};
pub use block_diagram_export::BlockDiagramExportMsg;
pub use board_output::{
    BoardOutputDialog, BoardOutputMsg, BoardOutputState, BoardPrintFlag, BoardPrintState,
    BoardReportsState,
};
pub use board_pad_shapes::{PadShapesMsg, PadShapesState};
pub use board_panel::BoardPanelMsg;
pub use board_reannotate::{BoardReannotateMsg, BoardReannotateState, ReannotateProblem};
pub use board_reuse::ReuseBlockMsg;
pub use compare_board::{CompareBoardMsg, CompareBoardState, CompareRead, JumpSide};
pub use compiled_design::CompiledDesignMsg;
pub use contracts::Board3dShot;
pub use contracts::BomColumnSetMsg;
pub use contracts::ErcProfileAction;
pub use contracts::PaneMsg;
pub use contracts::{
    AnnotateMsg, AppQuitConfirmState, Board3dGesture, Board3dModelsRead, Board3dMsg, BoardNetMsg,
    BoardSketchMsg, BoardToolsMsg, BomPreviewMsg, CommandPaletteMsg, ContextAction, ContextMenuMsg,
    ContextMenuState, ContextSubmenu, CrossProbeMsg, DragTarget, DrcRunResult, DxfImportMsg,
    EditMsg, EnableVersionControlMsg, EnableVersionControlOutcome, EnableVersionControlState,
    ErcMsg, ExcludeDirtyChoice, ExportMsg, FileMsg, FootprintSwapMsg, GitCommitFailure,
    GridPickerState, GridPropertiesMsg, GridPropertiesState, InputMsg, KeymapModMigration,
    LayerSetCard, LayerSetMenu, LayerSetMenuMsg, LayerSetMsg, LayerStripMsg, LayerTabMenu,
    LayerTabMenuMsg, LayerTabSubmenu, LibraryRowRef, Message, MoveSelectionMsg, NetColorMsg,
    NetNavMsg, OverlayMsg, ParameterManagerMsg, PartSwapMsg, PasteIntent, PasteRequest, PcbBarMenu,
    PcbBarMsg, PcbMsg, PcbViewMsg, PdfOptionMsg, PlacementExtrasMsg, PreferencesMsg,
    PrintPreviewMsg, ProjectCloseChoice, ProjectCloseConfirmState, ProjectMsg, ProjectRenameJob,
    ProjectTreeAction, ProjectTreeContextMenuState, RemoveChoice, RemoveDialogState, RemoveMsg,
    RenameDialogState, RenameMsg, SelectionFilterCustomState, SelectionFilterMsg, StatusBarRequest,
    TabContextAction, TabContextMenuState, TextEditMsg, TextEditState, TextEditTarget, TrackItem,
    TuneMsg, UiMsg, VersionControlScope, ViewAngleEntry, ViewRotationMsg, WindowMsg,
};
pub(crate) use document::{Document, DocumentKey};
pub use document_setup::{
    DocumentSetupMsg, DocumentSetupState, SetupKind, SheetChoice, TemplateSheetAsked,
};
pub use documents::{
    ComponentEditorTab, FootprintDocument, FootprintEditorView, FootprintHistorySnapshot,
    GraphicFillPicker, LocalColorPicker, LocalColorSlot, SymbolDocument, SymbolEditorView,
    SymbolViewRequest, TabInfo, TabKind, Tool,
};
pub use fab_outputs::{BoardNote, FabOutput, FabOutputsMsg, FabOutputsState, FabProblem};
// The Annotations panel's view model, for the panel's own layout tests.
// Only the unix-only held-project import test reaches these (#3076).
#[cfg(all(test, unix))]
pub(crate) use document_lease::tests::{
    hold as test_hold_lease, holder_host as test_lease_holder_host,
};
#[cfg(test)]
pub(crate) use handlers::annotations::build_view as build_annotations_view;
// A workspace with one project, for the Import Library dialog's tests.
pub use footprint_draft::FootprintDraft;
pub use footprint_pad::FootprintContent;
pub(crate) use handlers::document_files::{PortSaveMsg, is_pcb_path};
#[cfg(test)]
pub(crate) use handlers::menu::export::tests::app_workspace;
pub(crate) use handlers::pcb_tool::{
    RouteField, RouteSection, RouteToggle, RouteToggles, RoutingPrefs,
};
pub(crate) use handlers::selection_workflow::passes_filter;
pub use handlers::window_geometry_events::GeometryReadout;
pub use handlers::window_tiling::{Tile, TileLayout, TilePlan, grid_tiles, linear_tiles, tiles};
pub use new_project::{NewProjectMsg, NewProjectState, ProfileUndo};
pub use output_job::{
    AutoMsg, Built, CheckCounts, JobDocMsg, JobRead, JobReport, JobTabMsg, JobWritten, ListPurpose,
    NamingMode, OutputJobMsg, Packaged, RunAsk, RunMsg, TabPage, ValidateOutcome, WrittenOutput,
};
pub use sheet_numbering::{NumberingProblem, SheetNumberingMsg, SheetNumberingState};
pub use sheet_swap::SheetSwapMsg;
pub use sheet_sync::{SheetSyncMsg, SheetSyncProblem, SheetSyncState};
pub use sheet_templates::{SheetTemplates, SheetTemplatesMsg};
pub use signex_history::History;
pub(crate) use signex_history::SavePoint;
#[cfg(test)]
pub(crate) use state::BoardSketchSession;
pub(crate) use state::SheetReadOnly;
pub(crate) use state::WindowKind;
pub use state::net_class_styles::{ResolveFailed, ResolvedStyles};
pub use state::pcb_edit::{BoardEditError, CheckedStep};
pub use state::project_case::CaseProbeOutcome;
pub(crate) use state::project_case::undecided_identity_fold;
pub use state::{
    CaseFold, DocumentState, DocumentViewState, InteractionState, KeymapRecorderState,
    KeymapStatus, KeymapWriting, LoadedProject, PageSetupInputs, PreviewState, ProjectId,
    QuitWaitUnsaved, Signex, UiState,
};
pub use symbol_draft::SymbolDraft;
pub use symbol_history::SymbolHistorySnapshot;
pub use update_pcb::{RowAction, RowFilter, TableGroup, UpdatePcbMsg, UpdatePcbState};

// Re-exported so modal dialogs outside `state` can reference the type.
pub use state::AnnotateOrder;

impl Signex {
    pub fn update(&mut self, message: Message) -> Task<Message> {
        let _probe = crate::frame_probe::span_with("update", || {
            crate::frame_probe::message_name(&format!("{message:?}"))
        });
        // While a branch switch's checkout runs the app is modal: only what
        // `branch_checkout::during_checkout` lets through runs now (#3076).
        let Some(message) = self.admit_during_checkout(message) else {
            return Task::none();
        };
        // A timing draft's refusal is said once per message (#3579).
        self.reset_timing_refusals_said();
        // Messages that complete a save, delete, rename or library write may
        // have changed the disk under an unchanged path set; the probe below
        // then runs now instead of at the next 2 s tick.
        if state::project_fs::message_touches_disk(&message) {
            self.document_state.project_fs.invalidate();
        }
        let before = self.active_tab_path();
        let popover = self.watch_grid_snap_popover();
        self.ui_state.command_replay.enter_update();
        // A footprint's owner reads the open libraries (#3803).
        self.sync_open_library_files();
        // Owed work meets admission again before the message runs (ADR-0008
        // D9).
        self.readmit_owed_solves_before(&message);
        let mut tasks = vec![self.dispatch_update(message)];
        // The 3D view's pour edge gaps follow the board and its rules here,
        // never in the view (#4382).
        self.sync_board_3d_edge_gaps();
        if self.ui_state.command_replay.leave_update() {
            self.expire_replay_pending();
        }
        // A close or quit that waited behind a card asks now, before the
        // hooks below follow up on what it closed (#3579).
        tasks.push(self.resume_held_drafts_wait());
        // A queued File Changed on Disk card reads its file before it shows.
        tasks.push(self.start_disk_card_recheck());
        // A row view exists exactly when its draft does (#2326 slice 4a).
        self.reconcile_row_views();
        // A row whose tab closed gives up its library-server edit lock (#3425).
        tasks.push(self.sync_row_edit_locks());
        // Text typed into a note that is no longer selected (another pick, a
        // tab switch) goes to its own sheet as one edit.
        self.settle_owed_note_drafts();
        // So is a timing diagram's Source draft, one undo step (#3522 W5).
        self.settle_timing_drafts();
        // So is a label rename typed in Properties: its net parameters follow.
        self.settle_typed_label_renames();
        // A power port's rename in a project reads its closed sheets first.
        tasks.push(self.start_rail_rename());
        // Once written, its project's nets are compared off the UI thread.
        tasks.push(rail_rename::start_rail_net_checks(self));
        // So do a missing font's notice, counted across the project, and its
        // Replace with another font... (#3401).
        tasks.push(self.start_missing_font_counts());
        tasks.push(self.start_font_replace());
        // So does a drawing value still typed when its field's drawing goes.
        self.settle_live_drawing_edit();
        self.drop_line_width_text_of_another_symbol();
        // The Grid & Snap popover goes with its sheet or under a new dialog.
        self.sync_grid_snap_popover(popover);
        // Cross select follows whatever this message selected, and a Cross
        // Probe asked for runs once its target is open (#1312).
        tasks.push(self.sync_cross_select());
        // An Update PCB waiting for its board starts reading once it opened.
        tasks.push(self.sync_update_pcb());
        tasks.push(self.sync_back_annotate());
        // The Annotations panel reads the notebook when shown or when the
        // project in view changes (mockup row 165).
        tasks.push(self.sync_annotations_panel());
        // The Snippets panel reads its folders when shown or when the
        // project in view changes (#3141).
        tasks.push(self.sync_snippets_panel());
        // The frame templates are read again when a project opens or the
        // open libraries change (#3510).
        tasks.push(self.sync_sheet_templates());
        // A device sheet symbol on a sheet that opened is checked against
        // its library sheet, read off the update thread (#3511).
        tasks.push(self.sync_device_sheets());
        // The Parameter Manager's closed-sheet copies follow the tabs and
        // the active project.
        tasks.push(self.sync_closed_parameter_sheets());
        tasks.push(self.sync_compare_board());
        // Rich text notes show their cached compile; a missing one compiles
        // in a task (#1114, mockup row 203).
        tasks.push(self.sync_rich_notes());
        // Timing diagrams likewise: a missing drawing is made in a task (#3522).
        tasks.push(self.sync_timing_diagrams());
        // A board that opened takes its kept view; a changed view is saved
        // soon (#2480).
        tasks.push(self.sync_pcb_layer_views());
        // A corner picked on a board, and the routing page's mode and
        // switches, are saved for later sessions (#3495, #3497).
        tasks.push(self.save_board_corner());
        // A sheet edit starts live ERC's wait (#1288); its timer is a
        // subscription, so this update returns no task for it.
        self.sync_live_erc();
        // A Properties draft of a board no window shows any more goes (#1312).
        self.prune_pcb_footprint_draft();
        self.prune_pcb_component_draft();
        // A New PCB / New Schematic dialog of a closed project closes (#2232).
        self.drop_document_setup_of_closed_project();
        // The Rules tab in view re-reads its flags when its rules changed (#2398).
        self.sync_rules_analysis();
        self.sync_undo_depth();
        // A sheet's or a library draft's step this message made moves its
        // revision, whichever path made it (ADR-0008 D7), kept with the
        // owner the libraries this message opened or closed give (#3803).
        self.sync_open_library_files();
        self.document_state.track_document_revisions();
        // A sketch move whose owed solve landed is answered (ADR-0008 D9).
        self.answer_landed_solves();
        // The canvas marks read each shown sheet's stand-in font texts,
        // walked again only when the sheet or the fonts changed (#3739).
        self.refresh_stand_in_texts();
        // So is each status bar's notebook segment: walked again only when
        // its sheet, selection or the notebook read changed (#3470, #3946).
        self.sync_notebook_status();
        // The Start screen's time column reads its clock from the Model.
        self.sync_start_screen_clock();
        // The project hint reads its recent documents each time it shows.
        tasks.push(self.sync_hint_recent_documents());
        // The folders of the person's sheets outside every project follow
        // what is open (write-ledger.md, B7).
        tasks.push(self.sync_loose_folder_binds());
        // A Save All waits for the store's answer to each of its sheets.
        tasks.push(self.resume_parked_save_alls());
        // A rename or delete waits for the saves of its files.
        tasks.push(self.start_held_path_ops());
        // A resize, a dock collapsed or expanded, or a panel docked into an
        // empty side all change the room beside the canvas (#2347).
        self.fit_side_docks_to_window();
        // A Save completed behind the quit prompt must not leave it listing
        // files that are no longer unsaved (#1833).
        tasks.push(self.prune_settled_quit_confirm());
        tasks.extend(self.sync_detached_modals());
        // Any activation path (select, open, close-neighbour, Ctrl+Tab)
        // ends here: scroll the tab strip to the newly active tab.
        if self.active_tab_path() != before {
            let docs = &self.document_state;
            tasks.push(tab_bar::reveal_active_tab(docs.active_tab, docs.tabs.len()));
        }
        // Every schematic open queued a look for an earlier run's recovery
        // copy; start them whichever path opened the tab (#1208).
        let checks = self.start_due_recovery_checks();
        tasks.push(checks);
        // `refresh_panel_ctx` only records what the project tree needs from
        // the disk; the probe that fetches it starts here (#111).
        if let Some(probe) = self.start_project_fs_probe(false) {
            tasks.push(probe);
        }
        // Likewise the Navigator hierarchy: the refresh records the request,
        // the sheet reads run here off-thread (#1470).
        if let Some(assembly) = self.start_navigator_assembly() {
            tasks.push(assembly);
        }
        tasks.extend(self.start_window_hierarchy_assemblies());
        // And the symbol and footprint summaries of the selected library row.
        if let Some(read) = self.start_row_summary_read() {
            tasks.push(read);
        }
        // The projects an agent can reach are listed in the registry (#1924).
        if let Some(registry) = self.sync_agent_registry() {
            tasks.push(registry);
        }
        // The admission lines this message's decisions left (ADR-0008 D7).
        tasks.push(self.start_admission_lines());
        // Board strings in a project font get their glyphs first, so the
        // board job below works on the copper they draw (#4383).
        tasks.push(self.sync_board_glyphs());
        // The board in view owes its fills and ratsnest: worked out off
        // this thread, one job per board revision (#3971).
        tasks.push(self.sync_board_work());
        // The extensions hear of a changed project, document or selection
        // at the next frame (#3085).
        self.sync_extension_context();
        // Their view hooks read which of their panels and which surface are
        // on screen (#4039).
        self.sync_extension_chrome();
        self.reset_timing_refusals_said();
        if tasks.len() == 1 {
            return tasks.pop().expect("one task");
        }
        Task::batch(tasks)
    }
}
