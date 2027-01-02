use std::path::PathBuf;

use super::TabInfo;

pub(crate) mod admitted_writes;
#[cfg(test)]
mod admitted_writes_tests;
mod agent_edits;
mod benches;
mod board_3d;
pub(crate) mod board_faces;
mod board_net_classes;
mod board_project;
mod board_save;
mod board_sketch;
mod board_sketch_dxf;
mod bom_columns;
mod bom_preview;
mod branch_switch_holds;
#[cfg(test)]
mod case_fold_tests;
mod channel_views;
mod checklist_runs;
pub(crate) mod child_sheet_path;
mod client_document;
mod close_unsaved;
mod command_refusal;
pub(crate) mod command_registry;
pub(crate) mod commands;
mod confine;
mod consent;
#[cfg(test)]
mod consent_tests;
mod copy_filing;
pub(crate) mod copy_run;
pub(crate) mod cross_select;
mod default_rule_profile;
mod diagram_save;
mod dirty;
#[cfg(test)]
mod dirty_tests;
mod disk_reload;
pub(crate) mod disk_watch;
mod document;
mod document_close;
mod document_identity;
pub(crate) mod document_kinds;
mod document_landing;
mod document_load;
pub(crate) mod document_memos;
mod document_open;
mod document_view;
#[cfg(test)]
mod draft_ownership_tests;
mod edit_checks;
mod edit_preview;
mod edit_reads;
pub(crate) mod editing_settings;
#[cfg(test)]
mod editing_settings_tests;
mod effect_admission;
mod erc_run;
mod error_notice;
#[cfg(test)]
mod error_notice_tests;
mod exclude_saves;
pub(crate) mod exclusion;
mod extension_drafts;
mod fast_grids;
pub(crate) mod file_rename;
pub(crate) mod file_stem;
mod file_writes;
mod first_reads;
mod footprint_owner;
mod footprint_steps;
mod held_documents;
mod history_restore;
mod interaction;
mod job_drafts;
mod job_save;
mod keymap_recorder;
mod keymap_status;
mod keymap_writing;
mod lane_nets;
pub(crate) mod library_entry;
mod library_hold;
mod link_policy;
mod loose_documents;
mod machine_rules;
#[cfg(test)]
mod machine_rules_tests;
mod menu_row_width;
pub(crate) mod navigator_job;
pub(crate) mod net_class_styles;
pub(crate) mod net_nav;
mod new_documents;
mod new_library_file;
mod notebook_reads;
mod omitted_page;
mod output_job_saves;
mod output_jobs;
pub(crate) mod owed_pictures;
mod owed_sketch;
pub(crate) mod ownership_index;
mod page_save;
mod page_saves;
mod page_writes;
mod pane_canvases;
mod parameter_table;
pub(crate) mod parent_references;
mod paste_numbering;
mod pasted_pictures;
mod path_op_cover;
pub(crate) mod path_op_ends;
mod pcb_board;
mod pcb_board_job;
mod pcb_board_job_slot;
mod pcb_drc;
mod pcb_edge_gaps;
pub(crate) mod pcb_edit;
pub(crate) mod pcb_query;
mod pcb_ratsnest;
mod pcb_revision;
mod pdf_dialog;
mod pdf_page_setup;
mod pdf_preview_raster;
pub(crate) mod pin_refs;
mod placement;
pub(crate) mod placement_checks;
pub(crate) mod pour_report;
mod preview;
mod primitive_landing;
mod primitive_move;
mod primitive_save;
mod primitive_saves;
mod profile_update;
mod profile_writes;
pub(crate) mod project_board_rooms;
mod project_bodies;
pub(crate) mod project_case;
mod project_checklist;
mod project_entries;
mod project_extension_data;
mod project_files;
pub(crate) mod project_fs;
pub(crate) mod project_hierarchy;
mod project_libraries;
mod project_modules;
pub(crate) mod project_names;
mod project_save;
mod project_steps;
mod project_task;
pub(crate) mod queries;
mod quit_profile_writes;
mod quit_unsaved;
mod quit_wait_unsaved;
mod rail_checks;
pub(crate) mod read_document;
pub(crate) mod reads;
mod recovery_install;
mod recovery_landing;
mod reference_policy;
mod reread_landing;
mod restore_landing;
mod revisions;
mod root_binds;
mod row_open;
mod row_retable;
mod row_save_refusals;
mod row_saves;
pub(crate) mod rule_profile_ui;
pub(crate) mod rules_history;
mod save_all;
mod save_as;
mod save_as_landing;
mod save_asked;
mod save_landing;
mod save_plan;
mod save_start;
mod save_step;
pub(crate) mod scope;
mod setup_profile_names;
pub(crate) mod sheet_change;
pub(crate) mod sheet_group;
#[cfg(test)]
mod sheet_in_view_tests;
pub(crate) mod sheet_prefixes;
mod sheet_read;
pub(crate) mod sheet_refs;
mod sheet_save;
pub(crate) mod sheet_stamp;
mod sheet_steps;
mod sheet_symbol_files;
mod spelling_save;
mod step_lease;
mod step_provenance;
mod store_saves;
mod switch_unsaved;
mod tab_placements;
mod text_widths;
mod typed_rules_text;
mod typed_sheet_values;
mod ui;
pub(crate) mod undo_group_step;
mod unsaved_work;
pub(crate) mod untrusted_file;
pub(crate) mod variant_parts;
mod version_commits;
pub(crate) mod volume_case;
mod waited_saves;
mod window_commands;
#[cfg(test)]
mod window_fullscreen_tests;
pub(crate) mod window_hierarchies;
mod window_scales;
mod window_sizes;
mod window_tab;
mod write_start;

pub(crate) use crate::app::core::checks::drc::{DrcDone, DrcInput};
pub use crate::app::core::document_times::DocumentTimes;
pub(crate) use crate::app::core::edit_preview::EditPreview;
pub(crate) use crate::app::core::output_job_saves::WaitedJobSave;
pub(crate) use crate::app::core::unbound_save::UnboundSave;
pub use agent_edits::AgentEdits;
pub(crate) use agent_edits::{CallSteps, EditNeeds, EditSheets};
pub use benches::Benches;
pub use board_3d::{Board3dSession, BuiltScene, CaptureResult, GapInputs, MatteBackdrop};
pub use board_net_classes::BoardNetClassPanelState;
pub(crate) use board_save::{BoardSaveAnswers, BoardSaveWrite};
pub use board_sketch::{BoardSketchRefusalToast, BoardSketchSession, RefusedGap};
pub use board_sketch_dxf::{
    DxfImportMode, DxfLayerTarget, DxfSketchTarget, SketchDxfDialog, SketchDxfMsg,
    SketchDxfProblem, SketchDxfResult, SketchDxfStep,
};
pub use bom_columns::{
    BomColumnSet, ComputedForm, ComputedPreview, NameProblem, TemplateMenu, name_problem,
    stored_expression,
};
pub use bom_preview::{BomIssueLine, BomPreviewState, BomSidebarTab, ColumnResizeState};
pub(crate) use client_document::{
    PersonHolds, check_client_close, check_plain_path, check_unnamed_document,
};
pub(crate) use close_unsaved::{
    AgreedDiscard, CloseAnswer, ConfirmedClose, LibraryAnswers, OfferedAnswer, ReadOnlyOffer,
    RefusedAnswer, SavedClose, ShownClose, ShownLibraryClose,
};
pub(crate) use copy_filing::RefileEnd;
pub(crate) use diagram_save::{DiagramSaveEnd, DiagramSaveWrite};
pub(crate) use disk_reload::DiskReloadEnd;
pub(crate) use document::SheetReadOnly;
pub(crate) use document_close::{TabClose, TabCloseStep};
pub(crate) use document_identity::{WaiverFollow, give_read_project_an_id};
pub(crate) use document_landing::{DocumentLanding, LandingAnswers, WrittenDocument};
pub(crate) use document_load::{ReloadInput, SheetInstall};
pub(crate) use document_open::{
    CompanionOpen, DiagramOpen, DocumentSwitch, FileOpen, NoTabOpen, PrimitiveOpen,
    PrimitiveOpenAnswers, ProjectOpen, SheetStart, TreeOpen, held_by_run, may_switch_document,
};
pub use document_view::DocumentViewState;
pub use error_notice::{ErrorNotice, NoticeAction, NoticeSeverity, untranslated, verbatim};
pub use exclude_saves::ExcludeSaves;
pub(crate) use file_writes::FileWriteLanding;
pub(crate) use first_reads::repair_is_unsaved;
pub(crate) use footprint_owner::FootprintRefusal;
pub use interaction::{ClickedPin, InteractionState};
pub(crate) use job_drafts::EditedJob;
pub(crate) use job_save::{JobSaveStep, JobSaveWrite};
pub use keymap_recorder::KeymapRecorderState;
pub use keymap_status::KeymapStatus;
pub use keymap_writing::{KeymapWriting, WriteEnded, WriteWaited};
pub(crate) use library_hold::{LibraryHold, LibraryWrites};
pub(crate) use new_documents::{
    SecondBoard, SheetNameRefusal, listed_sheet_names, name_new_sheet, named_board_path,
    new_board_path, new_board_target,
};
pub(crate) use new_library_file::{NewFileAnswers, NotCreated};
pub(crate) use notebook_reads::{
    NotebookChange, NotebookFound, NotebookLanded, NotebookReload, NotebookSaveEnd,
};
pub use omitted_page::{OmittedPage, OmittedReason};
pub use page_save::PageFile;
pub(crate) use page_save::{
    HeldPageWrite, NotebookNotSaved, NotebookSave, NotebookSaveAnswers, PageWrite,
};
pub use page_saves::PageExpect;
pub(crate) use page_saves::{HeldPage, ReportTabSave};
pub use page_writes::PageRefused;
pub(crate) use page_writes::{PageEnd, PagesEnded, is_next_page_begun};
pub use pane_canvases::PaneCanvases;
pub use parameter_table::{ClosedSheetCopies, ParameterCell, ParameterTableState};
pub(crate) use paste_numbering::numbers_in;
pub(crate) use pasted_pictures::AfterPastedRead;
pub(crate) use path_op_cover::names_one_of;
#[cfg(test)]
pub(crate) use pcb_board_job::tests::poured_board;
pub(crate) use pcb_board_job::{BoardWorked, Landed};
pub(crate) use pcb_board_job_slot::JobTicket;
pub(crate) use pcb_drc::{DrcAsker, DrcSetup, DrcStart};
pub(crate) use pcb_ratsnest::{DrawnBoard, PcbRatsnest, RatsnestKey, RouteRatsKey};
pub use pdf_dialog::{
    ANGLE_PRESETS, PdfDialogState, PdfSection, WATERMARK_SWATCHES, WatermarkDraft, WatermarkPreset,
    colour_hex,
};
pub(crate) use pdf_dialog::{
    parse_angle as parse_watermark_angle, parse_percent as parse_watermark_opacity,
};
pub use pdf_page_setup::PageSetupInputs;
pub use pdf_preview_raster::{
    PageSetupMemory, RasterOutcome, RasterQueue, RasterSource, RememberedPageSetup,
    forget_page_setup, rekey_page_setup,
};
pub use placement::{
    LastPlacement, PasteCounters, PlacementKind, PlacementSession, SheetPlacementPause,
};
pub use preview::{PdfQuality, PreviewState};
pub(crate) use primitive_move::CopyRolledBack;
pub(crate) use primitive_save::{PrimitiveNotSaved, PrimitiveSaveAnswers, PrimitiveSaveWrite};
pub(crate) use primitive_saves::{PrimitiveRefusal, PrimitiveSnapshot, SaveCause, draft_saved_on};
pub use profile_update::{PendingProfileUpdate, layout_differs};
#[cfg(test)]
pub(crate) use project_bodies::Hoisted;
pub(crate) use project_bodies::RefsOnlySave;
pub(crate) use project_entries::{RenamedFile, SaveAsListing};
#[cfg(test)]
pub(crate) use project_files::register_sheet_entry;
pub(crate) use project_files::{FileListHold, FileListing, MadeSheetPlan, project_entry_name};
pub(crate) use project_libraries::{LibraryRenameEnd, LibraryUndone};
pub(crate) use project_save::{
    LibraryEnd, LibraryLanding, ProjectEnd, ProjectLanding, ProjectLeft, ProjectSaveAnswers,
    ProjectSaveRequest, ProjectSaveWrite, ended_before_libraries,
};
pub(crate) use project_steps::{ProjectStep, TextViewRequest};
pub use quit_profile_writes::{
    Collected, NotSavedAtQuit, ProfileQuitRun, QuitProfileWrite, QuitProfileWrites, ResultSlot,
};
pub(crate) use quit_unsaved::{QuitHolds, QuitUnsaved, ShownQuit};
pub use quit_wait_unsaved::{QuitWaitUnsaved, RowWork};
pub(crate) use recovery_install::{CopyNotTaken, CopyPlace};
pub(crate) use recovery_landing::{CheckEnd, CopyRead, RecoveryAnswer};
pub(crate) use reread_landing::{JobRead, JobReload, SwitchReread};
pub(crate) use restore_landing::{EndedRestore, RestoreEnd};
pub(crate) use row_open::{RowLibrary, RowOpen};
pub(crate) use row_save_refusals::{
    ModelHome, ModelWritePlan, RowHolder, is_table_renaming, mounted_for_model, plan_model_write,
    refuse_held_row,
};
pub(crate) use save_all::{SaveAllEnd, WRITE_STOPPED_REASON};
pub use save_all::{SaveAllNext, SaveAllPlan, SaveAllSettle, SaveAllWrite};
pub(crate) use save_as::{CardSaveAs, CopyAsked, CopyName, TabInView, copy_name};
pub(crate) use save_as_landing::{SheetCopyEnd, settle_copied_sheet};
pub(crate) use save_asked::{
    DraftFile, DraftSave, HeldSave, InView, NamedSave, SavePressed, TabSaveStep, named_save,
    plan_draft_save,
};
pub(crate) use save_landing::{ParentRewrite, ProjectWriteEnd, SaveEnd};
pub(crate) use save_plan::{AdmittedSave, DiskCheck, SaveExpect, SavePlace};
pub(crate) use save_start::{Check, SaveStart, save_order};
pub(crate) use save_step::{
    FileSaveAnswers, FileSaveRequest, LeftFolders, SaveRequest, SaveStep, SaveTurn, StoreAnswers,
};
pub(crate) use sheet_read::SheetUnreadable;
pub use sheet_read::UnreadableCause;
pub(crate) use sheet_save::{PlannedSheetSave, SaveAnswers, SheetSaveWrite, copies_then_write};
pub(crate) use sheet_steps::typed_value_was_the_step;
pub use signex_types::path_key::CaseFold;
pub(crate) use spelling_save::{WaitedSave, names_own_file, waited_save};
pub(crate) use step_lease::{AskLease, StepLease};
pub(crate) use switch_unsaved::SwitchHold;
pub use tab_placements::{TabPlacements, default_placement};
pub(crate) use typed_rules_text::TEXT_UNAPPLIED;
pub(crate) use typed_sheet_values::{DrawingValueEnd, lands_timing_source_first};
pub use ui::{DEFAULT_BOTTOM_PANEL_HEIGHT, UiState};
pub(crate) use unsaved_work::{TypedSheets, UnsavedDocuments};
pub(crate) use waited_saves::{QueuedNext, land_then_queued};
pub(crate) use window_commands::{
    AskingWindow, NotInWindow, WindowClose, WindowCommand, WindowRun,
};
pub(crate) use write_start::{
    FileWritePlan, NotLetIn, PathOpWrite, PlannedFileEdit, PrimitiveAsk, PrimitiveStart, is_below,
    key_in_project, no_store, plan_file_edit,
};

pub struct Signex {
    pub ui_state: UiState,
    pub document_state: DocumentState,
    /// The GUI side of the open documents, kept out of the proto-core
    /// `DocumentState` (ADR-0006 slice 4a).
    pub document_view: DocumentViewState,
    pub interaction_state: InteractionState,
    /// v0.9 Library subsystem state. Borrowed independently of
    /// `document_state` so the library dispatcher can mutate it
    /// without colliding with schematic / PCB engine borrows.
    pub library: crate::library::LibraryState,
    /// The macOS system menu bar built from the menu model; inert elsewhere
    /// (docs/MENU_BAR.md, "Native macOS menu").
    pub(crate) native_menu: crate::menu_bar::native::NativeMenuState,
    /// The local agent listener's runtime state (#1924); inert while the
    /// "Allow agent connections" preference is off.
    pub(crate) agent: crate::app::agent::AgentState,
    /// The bench the process was started for, if any.
    pub(crate) benches: Benches,
    /// The extensions the binary installed (#2495); none in Community.
    pub(crate) extensions: crate::extension::ExtensionHost,
    /// The configurator's one person (ADR-0008 D17): the acting user this
    /// app's own transports stamp on their requests. Adapter state; the core
    /// only sees the subjects stamped with it.
    pub(crate) configured_person: signex_io::ActorId,
    /// The driven ports the configurator installed, which this shell's
    /// effect runner hands to each `perform`; `None` in an app no
    /// configurator set up (a unit test). Never core state.
    pub(crate) effect_ports:
        Option<std::sync::Arc<crate::app::core::ports::effect::InstalledPorts>>,
    /// The file creations waiting for their folder's bind (Stage D of
    /// docs/architecture/write-ledger.md).
    pub(crate) creations_waiting:
        Vec<crate::app::handlers::document_files::store_create::HeldCreation>,
    /// The renames and deletes waiting for the saves of their files.
    pub(crate) held_path_ops: Vec<crate::app::held_path_ops::HeldPathOp>,
    /// The shell's rule-profile write gate (`state/profile_writes.rs`).
    pub(crate) profile_write_gate: std::sync::Arc<rule_profile_ui::WriteGate>,
    /// The registered commands (`state/command_registry/`), filled once
    /// while the app is made; `run_operands` and an edit list take their
    /// handlers from it, and `run_query` its queries.
    pub(crate) commands: crate::app::command::AppCommands,
}

/// Role of a non-main window opened by Signex. Phase 2 adds detached
/// modals; Phase 3 adds `UndockedTab(tab_index)` so a schematic sheet
/// can live in its own OS window.
#[derive(Debug, Clone)]
pub enum WindowKind {
    DetachedModal(ModalId),
    /// Undocked document tab. Stores the tab's file path (unique per
    /// open tab in Signex) so the mapping survives tab reordering or
    /// unrelated tabs closing. The `title` copy is used as the OS
    /// window title without re-reading tabs.
    UndockedTab {
        path: std::path::PathBuf,
        title: String,
    },
    /// Detached dock panel. Opened automatically when the user drags a
    /// floating panel past the main window edge. Closing the OS window
    /// reattaches the panel to its last dock region.
    DetachedPanel(crate::panels::PanelKind),
    /// v0.9-refactor-2 Component Preview — one window per open row.
    /// The preview's state lives in `Signex::document_state.row_drafts` (the
    /// draft) and `Signex::library.editors` (its view), both keyed by
    /// `EditorAddress(library_path, table, row_id)`.
    ComponentEditor {
        library_path: std::path::PathBuf,
        table: String,
        row_id: signex_library::RowId,
    },
}

/// Kind of z-order picker currently armed. Drives the first-click
/// resolve in `handle_canvas_left_click`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReorderPicker {
    /// Move selection to render just above the clicked reference.
    Above,
    /// Move selection to render just below the clicked reference.
    Below,
}

/// Custom net-colour picker state (Active Bar → Net Color → Custom, or a
/// palette row's Custom…).
#[derive(Debug, Clone)]
pub struct NetColorCustomState {
    pub show: bool,
    pub draft: iced::Color,
    /// The draft when the picker opened: Cancel puts it back (#2770).
    pub draft_at_open: iced::Color,
    /// The net the picker colours when it was opened from a palette row;
    /// `None` arms the net-colour pen, as the Active Bar entry does.
    pub net: Option<String>,
    /// The sheet `net` was read on. Use Color refuses when another sheet
    /// is active, so a same-named net elsewhere is never coloured.
    pub sheet: Option<PathBuf>,
    /// The Hex field while the user types in it; `None` shows the draft.
    /// Text that does not parse stays here and the field shows an error.
    pub hex: Option<String>,
}

/// The custom net colour a fresh picker opens on.
pub(crate) const NET_COLOR_SEED: iced::Color = iced::Color::from_rgb(0.40, 0.40, 0.93);

impl Default for NetColorCustomState {
    fn default() -> Self {
        Self {
            show: false,
            draft: NET_COLOR_SEED,
            draft_at_open: NET_COLOR_SEED,
            net: None,
            sheet: None,
            hex: None,
        }
    }
}

/// F5 net colour palette state (#2528): the filter text and the row whose
/// chooser is open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetColorPaletteState {
    pub filter: String,
    /// The net label text whose chooser is open beside its row.
    pub chooser: Option<String>,
    /// The toast after a Clear, while it shows (mockup row 71).
    pub toast: Option<NetColorToast>,
}

/// The net colour palette's toast after a Clear, with its Undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetColorToast {
    pub cleared: NetColorsCleared,
    /// The sheet the clear was made on.
    pub sheet: std::path::PathBuf,
    /// The sheet's engine revision right after the clear. Unique per edit,
    /// so it also tells this toast's timeout from an older one's.
    pub revision: u64,
}

/// What a palette toast says was cleared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetColorsCleared {
    /// Clear all colours took the colour off this many listed nets (named by
    /// a label or a power port).
    Nets(usize),
    /// Clear all colours took colours off nets that no label or power port
    /// names.
    Unlabelled,
    /// A row chooser's Clear took the colour off this net.
    Net(String),
}

/// Transient state for the Move Selection dialog.
/// Deltas are stored as strings so mid-edit partial values (`-`, `2.`)
/// don't panic through number parsing; the Apply handler parses them.
#[derive(Debug, Clone, Default)]
pub struct MoveSelectionState {
    pub open: bool,
    pub dx: String,
    pub dy: String,
    /// The sheet the dialog was opened on: Apply moves that sheet's
    /// selection, not whichever sheet the main window shows (#1910).
    pub sheet: Option<std::path::PathBuf>,
}

pub(crate) use crate::panels::LiveDrawingEdit;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModalId {
    AnnotateDialog,
    AnnotateResetConfirm,
    /// Re-prefix to standard (#1315): the list of changes, to confirm.
    ReprefixConfirm,
    ErcDialog,
    /// Altium-style Move-Selection dialog — numeric ΔX / ΔY inputs.
    MoveSelection,
    /// F5 net-color palette.
    NetColorPalette,
    /// Parameter manager — bulk parameter editor.
    ParameterManager,
    /// Import Parameters (#1295): the changes a CSV file makes, to apply.
    /// Like the Parameter Manager it only ever opens as its own window.
    ParameterImport,
    /// Import Pin Assignments (#1303): the pins a file names, to label.
    /// Like Import Parameters it only ever opens as its own window.
    PinImport,
    // Reserved for future draggable modals — wired in when each dialog's
    // header gets a drag hook.
    Preferences,
    FindReplace,
    /// Rename-sheet dialog (Projects-panel leaf → Rename...).
    RenameDialog,
    /// Remove-from-project dialog (Projects-panel leaf → Remove from Project).
    RemoveDialog,
    /// Print Preview / Export PDF unified modal (File → Print Preview, File → Export PDF).
    PrintPreview,
    /// BOM Export preview modal (File → Export → Bill of Materials…).
    BomPreview,
    /// Enable Version Control confirm modal (Projects-panel root →
    /// Enable Version Control...).
    EnableVersionControl,
    /// v0.18.11 — Cartesian Grid Editor modal (Ctrl+G in a
    /// footprint editor).
    GridProperties,
    /// v0.18.14.1 — Custom Selection Filter modal (8-row checkbox
    /// table; opens from the Properties `Custom…` button).
    SelectionFilterCustom,
    /// File ▸ New Project: the setup dialog (#2277).
    NewProject,
    /// Help ▸ About Signex.
    About,
    /// The keyboard-shortcuts reference sheet (F1).
    KeyboardShortcuts,
    /// Tools ▸ Passive Network Calculator.
    PassiveCalculator,
    /// The first-run onboarding tour.
    FirstRunTour,
    /// "Create Sheet": where to write the file of a sheet symbol (confirm
    /// class).
    CreateChildSheet,
    /// The error card (confirm class): one at a time.
    ErrorNotice,
    /// The netlist-incomplete "export anyway?" prompt (confirm class).
    NetlistIncompletePrompt,
    /// The autosave recovery prompt (confirm class).
    AutosaveRecovery,
    /// "Close Project - Unsaved Edits" (confirm class, on the data-loss path).
    ProjectCloseConfirm,
    /// "Exit Signex - Unsaved Edits" (confirm class, on the data-loss path).
    AppQuitConfirm,
    // Library dialogs. Edit row and delete confirm are bound to ONE library
    // browser per window (`UiState::library_modal_owners`); the rest are
    // single-instance.
    LibraryPicker,
    LibraryEditRow,
    LibraryPrimitivePicker,
    LibraryDocumentOptions,
    LibraryCreateOptions,
    /// Which library receives a copy of a stock primitive (#813).
    LibraryStockCopy,
    LibraryUpdates,
    /// File ▸ Import ▸ Library… (mockup row 211).
    LibraryImport,
    /// Close library with unsaved drafts (confirm class).
    LibraryCloseConfirm,
    /// Delete the selected library row (confirm class).
    LibraryDeleteConfirm,
    /// Library recovery (confirm class); never auto-decided.
    LibraryRecovery,
    /// The custom net colour picker.
    NetColorCustom,
}

pub use signex_types::schematic::AnnotateOrder;

pub use crate::app::core::project_id::ProjectId;

pub use crate::app::core::loaded_project::LoadedProject;

/// #431 — pending "Export anyway (incomplete)?" prompt for netlist export.
///
/// Raised (instead of a dead-end error) when `Tools ▸ Reports ▸ Netlist` derives a
/// netlist that does not cover the whole project. Holds the picked `save_path`
/// and the omitted-page `messages` so the two prompt actions can act without
/// re-deriving: "Export anyway" writes the partial `.net` (a clean file —
/// `.NET` has no comment syntax) and logs these messages as a warning;
/// "Cancel" writes nothing. The
/// refusal stays the default — nothing reaches disk until the user acts.
#[derive(Debug, Clone)]
pub struct NetlistIncompletePrompt {
    /// Where the file dialog said to write the `.net`.
    pub save_path: crate::io_ports::SavePick,
    /// One user-facing line per omitted / uncovered page — the same
    /// `ExportIssues::messages()` logged as a warning when the user exports
    /// anyway.
    pub messages: Vec<String>,
    /// The export scope snapshotted when the prompt was raised. "Export anyway"
    /// writes from THIS, never a fresh re-derivation — so the bytes on disk and
    /// the warning (drawn from `messages`, the same derivation) always
    /// describe the same project state, even if the document changes while the
    /// modal is up (#431 review).
    pub ctx: signex_output::ExportContext,
    /// The prompt's list: one row per page left out of the netlist, from the
    /// same derivation as `messages` (`ExportIssues::omitted_pages`).
    pub omitted: Vec<OmittedPage>,
    /// The sheet asked about and what `ctx` was taken from: after a branch
    /// switch it is taken again.
    pub(crate) taken: Option<(PathBuf, reads::ProjectTaken)>,
}

/// One printed page copy in the export file picker: the sheet file plus the
/// sheet placement it is a copy of (root for a page printed as itself). A
/// child placed twice is two picker rows with one path, so the path alone
/// cannot key a tick.
pub type PageKey = (PathBuf, signex_types::schematic::InstancePath);

/// What the preview modal chose for one PDF export, for the document it was
/// chosen on. Carried inside `ExportMsg::PdfFinished`, so each Export click
/// owns its own copy and overlapping exports cannot clobber each other (#852).
#[derive(Debug, Clone)]
pub struct PdfExportRequest {
    /// The document the export was started from.
    pub source: PathBuf,
    pub options: signex_output::PdfOptions,
    /// Sheet paths to include, from the preview's file picker. An empty set
    /// (after a Clear) means "no files chosen" and the export is rejected.
    pub files: std::collections::HashSet<PageKey>,
    /// The sheet placement `source` was descended into when the export was
    /// requested (#1133), read then because the dialog can outlive the tab.
    pub descended_placement: Option<signex_types::schematic::InstancePath>,
    /// The list `files` was picked from; `None` when the export takes the
    /// pages as they are now.
    pub listed: Option<ListedPages>,
}

/// The pages a picker listed, and the project as it was then.
#[derive(Debug, Clone)]
pub struct ListedPages {
    pub(crate) pages: std::collections::HashSet<PageKey>,
    pub(crate) taken: reads::ProjectTaken,
}

impl ListedPages {
    /// Whether the project was read again since and has other pages now:
    /// `current`. What was picked may leave one of them out (#4445).
    pub(crate) fn is_replaced_by(
        &self,
        current: &std::collections::HashSet<PageKey>,
        docs: &DocumentState,
    ) -> bool {
        !self.taken.still_holds(docs) && self.pages != *current
    }
}

pub struct DocumentState {
    /// Who may act, and the subject step of admission (ADR-0008 D6, D7).
    pub(crate) admission: crate::app::core::ports::admission::Admission,
    /// The open consent tickets (ADR-0008 D7): only this state's ticket
    /// operations (`state/consent.rs`) call them.
    pub(crate) consents: crate::app::core::ports::admission::ConsentTickets,
    /// Document ids a document cannot say itself: project files not loaded,
    /// and the order documents were first seen in (#2172).
    pub document_ids: crate::app::core::document_ids::DocumentIds,
    /// Counts the changes that can alter an ERC finding: an edit to a sheet
    /// (through the engine, or Annotate, Replace, library update and the like),
    /// a project-file change, and a sheet written behind the engines. Each calls
    /// [`DocumentState::note_sheet_edit`], mostly via `mark_document_dirty`, or
    /// [`DocumentState::note_project_edit`] for a project history step.
    /// ERC compares it with the count its results were read at (#1768).
    pub sheet_edit_epoch: u64,
    /// Counts the changes to the sheets' content only: every
    /// [`DocumentState::note_sheet_edit`], never a project history step
    /// (#3135). The Variant Manager's parts read compares it, so a variant
    /// setting edit does not make the read stale.
    pub sheet_content_epoch: u64,
    /// Symbol editors opened so far; see [`DocumentState::next_symbol_history_base`].
    pub symbol_editors_opened: u64,
    /// Off-thread document writes: per-path ordering, in-flight tracking and
    /// quit's wait (#859); see `handlers/document_files/save_async.rs`.
    pub document_saves: crate::persist::DocumentSaves,
    /// A Save All's settle that ran while rows of its batch were still
    /// writing, by batch id; resumed by the last of those writes (#1728).
    pub parked_save_all_settles:
        std::collections::HashMap<u64, crate::app::contracts::SaveAllSettle>,
    /// Opt-in recovery sidecars of dirty schematics (#104); see `crate::autosave`.
    pub autosave: crate::autosave::AutosaveState,
    /// Disk facts behind the project tree's `(missing)` marks (#111).
    pub project_fs: project_fs::ProjectFsCache,
    /// Idle check of open documents against the disk (#1877).
    pub disk_poll: disk_watch::DiskPoll,
    /// Cached sheet-path -> owning-project index, rebuilt when its inputs
    /// change (#1470); see `state/ownership_index.rs`.
    pub(crate) ownership: std::cell::RefCell<Option<ownership_index::OwnershipIndex>>,
    /// The `.snxlib` files of the libraries open in the app, a footprint's
    /// owner reads (#3803, `state/footprint_owner.rs`). Handed over by the
    /// shell at the start of each update and each headless command, and
    /// before the end-of-update revision tracker
    /// (`Signex::sync_open_library_files`).
    pub(crate) open_library_files: Vec<PathBuf>,
    /// Projects already told (once per open) that an ERC run fell back to this
    /// machine's preferences because they store no rule set (#1085).
    pub erc_fallback_noted: std::collections::HashSet<ProjectId>,
    /// Projects already told (once per open) that the profile their rules
    /// were seeded from has changed locally (#1085).
    pub profile_drift_noted: std::collections::HashSet<ProjectId>,
    /// Undo / redo of each project's stored rule set edits (#1085).
    pub rules_history:
        std::collections::HashMap<ProjectId, crate::app::core::rules_history::RulesHistory>,
    /// Undo / redo of each project's General settings (engine-owned).
    pub general_history: std::collections::HashMap<ProjectId, signex_engine::ProjectGeneralHistory>,
    /// The settings the core runs on, supplied by the shell. `undo_depth` is how
    /// many undo steps every history keeps; see
    /// [`Signex::set_undo_depth`](crate::app::Signex::set_undo_depth).
    /// `default_rule_profile` names the profile new projects start from; see
    /// [`Signex::set_default_rule_profile`](crate::app::Signex::set_default_rule_profile).
    /// The annotate scope, the not-fitted cross-out, the PCB dimension
    /// defaults and the paste designators default change only through
    /// `DocumentState::commit_editing_settings` (#4201).
    pub settings: crate::app::core::settings::CoreSettings,
    /// Engines (`Engine::instance_id`) already told, once per open, that an
    /// edit was refused because the sheet is read-only (#1402).
    pub read_only_refusal_noted: std::collections::HashSet<u64>,
    pub tabs: Vec<TabInfo>,
    pub active_tab: usize,
    /// All live schematic engines keyed by their on-disk path. Every
    /// open schematic tab — whether it's the active one in the main
    /// window or parked in an undocked-tab window — has a live entry
    /// here. `active_path` names which entry `active_engine()` resolves
    /// to; undocked windows look up their own entry via
    /// `engine_for_window`. Save-as rekeys an entry via
    /// `rekey_engine(old, new)`.
    pub engines: std::collections::HashMap<PathBuf, signex_engine::Engine>,
    /// The clock and the file times the computed special strings show.
    pub times: DocumentTimes,
    /// Per-tab state for open `.snxsym` document tabs. Keyed by the
    /// file path stored on `TabInfo.path` for matching
    /// `TabKind::SymbolEditor(path)` tabs. Insert on
    /// `Signex::open_primitive`; drop in
    /// `close_tab_at_index` alongside the engine cleanup.
    pub symbol_editors: std::collections::HashMap<PathBuf, super::SymbolDocument>,
    /// Per-tab state for open `.snxfpt` document tabs. Keyed the same
    /// way as `symbol_editors`.
    pub footprint_editors: std::collections::HashMap<PathBuf, super::FootprintDocument>,
    /// The draft of each open Component row, by its address: the one owner
    /// of which rows are open. Each draft's view sits in
    /// `LibraryState::editors` under the same key and follows this map
    /// (`library/state/row_editor.rs`).
    pub row_drafts: crate::library::state::RowDrafts,
    /// The path of the schematic the main window is currently editing.
    /// `active_engine()` reads `engines.get(active_path)`. `None` means
    /// no schematic tab is active (e.g. a PCB tab is active, or nothing
    /// is open).
    pub active_path: Option<PathBuf>,
    /// Every loaded project in the workspace. Order = load order. First
    /// project becomes active on load; subsequent opens append.
    pub projects: Vec<crate::app::core::loaded_project::LoadedProject>,
    /// Which project is "active" for handlers that operate on the workspace
    /// at large (save-all, the Projects panel). Currently tracks the
    /// most-recently-loaded project plus whichever project contains the
    /// active tab; single source of truth for "where am I focused".
    ///
    /// Sticky by design: focusing a tab with no project of its own leaves it
    /// pointing at the last-loaded project. Anything scoped to the *document
    /// set the user is working in* — export, ERC, annotate, child-sheet
    /// resolution — must use [`DocumentState::active_document_project`]
    /// instead, or it silently operates on another project's sheets (#406).
    pub active_project: Option<ProjectId>,
    /// Project paths (or loose root sheets) whose per-placement-designator
    /// load note was already started, so it appears once per load, not once
    /// per opened sheet.
    pub instance_note_scopes: std::collections::HashSet<std::path::PathBuf>,
    /// A schematic tab just opened: the next `finish_update` starts the
    /// per-placement designator note (a no-op once its scope was noted).
    pub instance_note_due: bool,
    /// Schematic tabs opened since the last `update` finished: each needs
    /// its earlier-run recovery copy checked (#1208). `open_schematic_tab`
    /// queues the path, `update` starts the check.
    pub recovery_check_due: Vec<std::path::PathBuf>,
    /// The open sheets of no open project that the person opened, showed
    /// or saved: their folders are bound while one is held
    /// (`loose_binding.rs`; written only in `store_saves.rs`).
    pub(crate) person_loose_documents: std::collections::BTreeSet<std::path::PathBuf>,
    /// Dirty documents that no editor draft holds; see `dirty.rs`, the only
    /// reader and writer. Ask `is_document_dirty`, never this field.
    pub(crate) dirty_docs: crate::app::core::dirty_documents::DirtyDocuments,
    /// Undo/redo of each project's net-class table (#1042). The table is
    /// project data, so it has its own history beside the per-sheet engines.
    pub net_class_history: std::collections::HashMap<ProjectId, signex_engine::NetClassHistory>,
    /// Monotonic counter used to mint `ProjectId` on load. Never reused —
    /// closing a project does not free its id (tabs may hold stale refs,
    /// which we detect by resolving through `projects` and treating None
    /// as "no longer loaded").
    pub next_project_id: u32,
    /// Monotonic counter minting the raw value of [`signex_engine::UndoGroupId`]s for
    /// project-wide undo steps (an annotate run under "One step for the whole
    /// project"). Never reused.
    pub next_undo_group: u64,
    /// Bumped whenever a document is opened, saved or closed, when a project
    /// closes, and when a rename, delete or project-folder move starts and
    /// finishes. A background job that read sheets from disk records it first
    /// and applies its result only if it is unchanged, so it never installs
    /// bytes a later open, save, close, move or delete has already superseded.
    pub documents_epoch: u64,
    /// Designators used on the sheets of the project a part is placed in,
    /// scanned off-thread; see `designator_scan.rs`.
    pub(crate) designator_cache: crate::app::designator_scan::DesignatorCache,
    /// Highest board revision any engine reached; see `state/pcb_revision.rs`.
    pub next_pcb_revision: u64,
    /// Board revision per PCB path (mirror of its engine); a save marks clean only if it matches.
    pub pcb_revisions: std::collections::HashMap<PathBuf, u64>,
    /// The board engine of each open PCB tab, by path, like `engines`; see
    /// `state/pcb_board.rs`, the only reader and writer.
    pub(crate) boards: std::collections::HashMap<PathBuf, signex_engine::pcb::BoardEngine>,
    /// The engines of PCB tabs closed while dirty; see `state/pcb_board.rs`.
    pub(crate) parked_pcb_boards: crate::app::core::parked_boards::ParkedBoards,
    /// The faces board strings are drawn in (#4383); see `state/board_faces.rs`.
    pub(crate) board_faces: crate::app::core::board_faces::BoardFaces,
    /// The sheets each undo group touched. Undo/redo of a
    /// grouped entry consults this to find the sheets that must move with it.
    pub undo_groups: std::collections::HashMap<
        signex_engine::UndoGroupId,
        crate::app::core::undo_groups::UndoGroupSheets,
    >,
    /// Power rail renames waiting on their project's sheets (mockup row 45).
    pub(crate) rail_rename: crate::app::core::rail_rename::RailRenames,
    /// An agent's edit list in progress, and the labels of its undo steps (#2178).
    pub agent_edits: AgentEdits,
    /// The last runs of `check_erc`, for a later run's baseline (#2199).
    pub(crate) check_runs: crate::app::core::check_runs::CheckRuns,
    /// The schematic ERC run in flight and the newest results (#2448);
    /// written through `state/erc_run.rs`.
    pub erc: crate::app::core::checks::erc::ErcRun,
    /// The machine's rule set from the `User Default` profile (#1608,
    /// #2448); written through `state/machine_rules.rs`.
    pub machine_rules: crate::app::core::checks::machine_rules::MachineRules,
    /// The board DRC run in flight and the last report (#2222); written
    /// through `state/pcb_drc.rs`.
    pub pcb_drc: crate::app::core::checks::drc::PcbDrc,
    /// The rule-profile writes in order; written in `state/profile_writes.rs`.
    pub profile_writes: crate::app::core::checks::profile_writes::ProfileWriteOrder,
    /// The last checks run for an edit's answer, reused as the next edit's
    /// check before it (#4139); written through `state/edit_checks.rs`.
    pub(crate) edit_checks: crate::app::core::checks::edit_checks::EditChecks,
    /// The run of each project's checklist checks (#1291); written through
    /// `state/checklist_runs.rs`.
    pub(crate) checklist_runs: crate::app::core::checks::checklist_runs::ChecklistRuns,
    /// Each open project's design reuse blocks, read or saved (#2410).
    pub(crate) reuse_blocks: crate::app::board_reuse::ReuseBlockStore,
    pub compiled_design: crate::app::core::compiled_design::CompiledDesigns,
    /// The project commits asked for and not finished; written through
    /// `state/version_commits.rs`.
    pub version_queue: crate::app::core::version_queue::VersionQueue,
    /// The net names a timing diagram's lanes may link to (#3522, #3626);
    /// written through `state/lane_nets.rs`.
    pub(crate) lane_nets: crate::app::core::schematic::lane_nets::LaneNets,
    /// #478 review — paths whose async schematic/PCB read+parse
    /// (`open_schematic_file` / `open_pcb_file`) has been spawned but
    /// hasn't completed yet. Without this, firing the same open twice
    /// before the first `Task::perform` resolves races two tabs into
    /// existence aliasing one `engines` entry; closing either then
    /// orphans the other. Inserted right before the `Task::perform` is
    /// spawned; cleared in both the `Ok` and `Err` arms of
    /// `FileMsg::SchematicOpenFinished` / `FileMsg::PcbOpenFinished`.
    pub pending_opens: crate::app::document_read::InFlightReads,
    /// What the directory case probes of loose documents reported, and the
    /// opens and saves waiting on one (#1447).
    pub dir_case: crate::app::core::dir_case::DirCases,
    /// The user's saved setup profiles (#2232), loaded from `prefs.json` at
    /// boot and saved on every Save as profile and Remove.
    pub setup_profiles: Vec<signex_types::project::UserProfile>,
    /// Names of the profiles removed this session, by id, so a project that
    /// still names one can say which.
    pub removed_profile_names: std::collections::HashMap<String, String>,
    /// Profile ids a project named and the user did not have, already said
    /// in Messages this session.
    pub missing_profiles_warned: std::collections::HashSet<String>,
    /// #859 — History restores running on a worker, keyed by the document
    /// path. A second restore click for the same document is ignored until
    /// the first completes; closing the project or all documents cancels it.
    pub pending_restores: crate::app::document_read::InFlightReads,
    /// The repository a History branch switch is checking out. Saves and
    /// restores of its files are refused until the switch reports back.
    pub branch_switch: Option<PathBuf>,
    /// Projects whose file a branch switch rewrote and that still hold the
    /// earlier content (#3076). Default-deny: the landing marks every open
    /// project whose `.snxprj` the switch changed, and only its reopen from
    /// the new file (or its close) takes the mark away, so a save is refused
    /// whatever kept it open.
    pub projects_behind_disk: std::collections::HashSet<ProjectId>,
    /// #859 — renames and deletes whose disk work runs on a worker. Saves,
    /// opens, restores and second moves of an overlapping path are refused
    /// until the completion message drops the entry.
    pub pending_path_ops: crate::app::path_ops::PendingPathOps,
    /// New Projects whose folder and files a worker is still writing, by the
    /// chosen `.snxprj`. A quit is held until they land (#2280).
    pub new_project_writes: std::collections::HashSet<PathBuf>,
    /// Why a command request's open or create made no document (#4064).
    pub(crate) command_refusal: crate::app::core::command_refusal::CommandRefusal,
    /// Save All passes whose volume probes still run: their writes start when
    /// `FileMsg::SaveAllProbed` lands, so a branch switch does not start
    /// meanwhile (#3076).
    pub save_all_probes: usize,
    /// The Altium import still running, if any. A second import is
    /// refused while one runs: two converters writing the same output
    /// folder would interleave.
    pub altium_import_running: Option<AltiumImportRun>,
    /// Projects whose folder is being renamed on the blocking pool (#1221).
    /// A second rename of the same project is refused until the first
    /// reports back.
    pub project_folder_renames: std::collections::HashSet<ProjectId>,
    /// Where each write running on the blocking pool lands (an export, Add
    /// New Schematic, the target folder of an Add Existing copy, a new
    /// library file), one entry per write. A folder rename is refused while
    /// one lies under the folder, or the late write would land in the old
    /// folder.
    pub project_writes: Vec<PathBuf>,
    /// Project folders a rename moved away this session. A write a dialog
    /// aimed there before the move is refused, or it would recreate the old
    /// folder as an orphan.
    pub moved_project_dirs: Vec<MovedProjectDir>,
    /// The open block diagrams (mockup row 171); their slice owns them.
    pub block_diagrams: crate::app::core::block_diagram_editor::BlockDiagrams,
    /// Each project's Design Notebook (mockup row 195) as a document being
    /// edited, kept while the project is loaded so a closed tab keeps its
    /// unsaved text. The tab's view of it is `UiState::notebook_tabs`.
    pub notebooks: std::collections::HashMap<ProjectId, signex_notebook::NotebookDocument>,
    /// The design report Generate made in the app (mockup row 201), held
    /// unsaved per project until Save writes it or Discard drops it.
    pub generated_reports:
        std::collections::HashMap<ProjectId, signex_notebook::generate::GeneratedNotebook>,
    /// Export Jobs open as tabs, or closed with unsaved edits (#1299).
    pub output_jobs: std::collections::BTreeMap<PathBuf, signex_types::output_job::OutputJob>,
    /// The writes of Export Jobs that run, and the saves that wait for them.
    pub(crate) output_job_saves: crate::app::core::output_job_saves::OutputJobSaves,
    /// Picked image files waiting to be copied into their project, each when
    /// the sheet that places it is saved (#1116).
    pub image_copies: Vec<signex_types::image_asset::PendingImageCopy>,
    /// The pictures of parts pasted into another project (#4367), to read
    /// off the UI thread before a copy is owed (`images::paste_pictures`).
    pub pasted_pictures: Vec<crate::app::core::pasted_picture::PastedPicture>,
    /// The copies a Save As landed, by its target, until its write lands:
    /// owed again there when the project no longer lists the target (#3275).
    pub save_as_landed_copies: Vec<(PathBuf, signex_types::image_asset::PendingImageCopy)>,
}

/// A project folder a rename moved from `old` to `new`.
#[derive(Debug, Clone)]
pub struct MovedProjectDir {
    pub old: PathBuf,
    pub new: PathBuf,
    pub fold: CaseFold,
}

/// An Altium import on the blocking pool (#1123).
#[derive(Debug, Clone)]
pub struct AltiumImportRun {
    /// The picked Altium file.
    pub input: PathBuf,
    /// Set by Cancel; the converter loop stops the child when it sees it.
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl PartialEq for AltiumImportRun {
    fn eq(&self, other: &Self) -> bool {
        self.input == other.input && std::sync::Arc::ptr_eq(&self.cancel, &other.cancel)
    }
}

/// The bytes a commit records and the order of the write they came from.
/// Saves of one file can report completion out of order; a commit of an
/// older write must never replace, or queue behind, a newer one's.
#[derive(Debug, Clone)]
pub struct CommitBytes {
    pub bytes: crate::persist::SharedBytes,
    /// The write's position in its document-save ledger; `0` is exempt from
    /// ordering (a restore).
    pub sequence: u64,
    /// Who asked for the save, when it carries its asker: what the save
    /// triggers (its commit and that commit's summary read) goes as that
    /// subject. `None`: the window's person.
    pub asked_by: Option<signex_commands::admission::Subject>,
}
