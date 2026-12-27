//! The Project document tab (#1202, epic #1084): edits the project's
//! `.snxprj` like any other document. Design and the rule that keeps it from
//! clobbering the other `.snxprj` writers:
//! `docs/superpowers/specs/2026-10-26-project-tab-shell-design.md`.
//!
//! The tab holds no copy of the project: it edits `LoadedProject::data` in
//! place, through `update`, and its undo history covers only the fields its
//! sections own. The project name is the file stem and is not a document
//! edit: Rename… runs the project-tree Rename flow. The tab is docked only
//! (an undocked window would take the main window's shortcuts). One module
//! per section (`general`, `sheets`, `variants`, ...); the shell (`view`)
//! lays out the section list beside the selected section, and `commands`
//! is the catalog surface of the sections (#1689-#1693).

mod agent_journals;
mod bom_alternates;
mod checklist;
mod commands;
#[cfg(test)]
mod draft_reset_tests;
mod erc_annotation;
mod extension_sections;
#[cfg(test)]
mod extension_sections_tests;
mod fonts;
mod general;
mod layout;
mod libraries;
mod look;
mod open;
mod parameters;
pub(crate) mod pin;
mod preview_ui;
mod rails;
mod requirements;
mod row_drag;
mod schematic_defaults;
mod section_list;
mod setup;
mod sheets;
mod table;
mod update;
mod variants;
mod version_control;
mod view;

#[cfg(test)]
mod agent_journals_tests;
#[cfg(test)]
mod bom_alternates_tests;
#[cfg(test)]
mod commands_tests;
#[cfg(test)]
mod held_section_tests;
#[cfg(test)]
mod layout_modules_tests;
#[cfg(test)]
mod layout_rules_tests;
#[cfg(test)]
mod open_command_tests;
#[cfg(test)]
mod pin_tests;
#[cfg(test)]
mod save_point_tests;
#[cfg(test)]
mod schematic_defaults_tests;
#[cfg(test)]
mod section_list_tests;
#[cfg(test)]
mod sections_tests;
#[cfg(test)]
mod setup_tests;
#[cfg(test)]
mod undo_routing_tests;

pub(crate) use bom_alternates::{bom_add_alternate, bom_remove_alternate, bom_set_alternate_order};
pub use checklist::{ChecklistMsg, ChecklistTabState};
pub(crate) use checklist::{
    project_add_checklist_item, project_checklist_templates, project_export_checklist_csv,
    project_import_checklist, project_open_checklist_link, project_remove_checklist_item,
    project_reset_checklist, project_run_checklist, project_save_checklist_template,
    project_set_checklist_item, project_set_checklist_state, project_start_checklist,
};
pub(crate) use commands::{
    project_add_variant, project_move_library, project_move_sheet, project_remove_variant,
    project_rename_variant, project_set_active_variant, project_set_annotate_numbering,
    project_set_annotate_undo, project_set_default_variant, project_set_version_control,
};
pub use fonts::{FontsTabState, ProjectFontsMsg};
#[cfg(test)]
pub(super) use fonts::{font_collection, spare_font};
pub(crate) use fonts::{project_add_font, project_remove_font, project_set_font_license};
pub use general::ProjectGeneralFacts;
pub(crate) use layout::{
    add_module_members, add_sheet_keepout, create_module, delete_module, remove_module_members,
    remove_sheet_keepout, rename_module, resize_sheet_keepout, set_module_core,
    set_net_drawing_policy, set_sheet_rule,
};
pub use parameters::ParameterGroup;
#[cfg(test)]
pub(crate) use preview_ui::PreviewPopup;
pub use preview_ui::{ProjectPreviewMsg, ProjectPreviewUi};
pub(crate) use rails::project_set_rail;
pub use requirements::{RequirementsMsg, RequirementsTabState};
pub(crate) use requirements::{
    project_add_requirement, project_enable_requirement, project_remove_requirement,
    project_run_requirements, project_set_requirement,
};
pub use row_drag::RowDragMsg;
pub(crate) use sheets::sheet_thumbnail;
pub use variants::VariantManagerMsg;
pub(crate) use variants::{PartsRead, WholeReadError, read_failed, read_whole_parts};
pub(crate) use variants::{
    alternate_parameters, parts_read_holds, project_duplicate_variant,
    project_set_variant_alternate, project_set_variant_fit, project_set_variant_override,
    variant_parameters_command,
};

use crate::app::state::ProjectId;
pub use row_drag::RowDrag;

/// A section of the Project tab, in list order (#1084).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProjectSection {
    #[default]
    General,
    /// Project parameters the sheets inherit (#1080).
    Parameters,
    /// Page order and what a new sheet starts from (#1689).
    Sheets,
    /// Variant definitions and the active variant (#1690).
    Variants,
    /// Mounted libraries, their state and order (#1691).
    Libraries,
    /// The project's ERC rules and annotate undo choice (#1692).
    ErcAnnotation,
    /// Widths and sizes of unset schematic items (#2026).
    SchematicDefaults,
    /// Font files carried in `assets/fonts/` (#1178).
    Fonts,
    /// What new PCBs and sheets start from (#2232).
    Setup,
    /// The project's repository and commit on save (#1693).
    VersionControl,
    /// The project's requirements and their checks (#2339).
    Requirements,
    /// A section an installed extension added (#3073), by its key, with
    /// its name. Not in [`Self::ALL`]: listed under Extensions after the
    /// built-in groups.
    Extension {
        key: &'static str,
        title: signex_i18n::MessageId,
    },
}

impl ProjectSection {
    /// Every section, in list order.
    pub const ALL: [ProjectSection; 11] = [
        ProjectSection::General,
        ProjectSection::Parameters,
        ProjectSection::Sheets,
        ProjectSection::Variants,
        ProjectSection::Libraries,
        ProjectSection::ErcAnnotation,
        ProjectSection::SchematicDefaults,
        ProjectSection::Fonts,
        ProjectSection::Setup,
        ProjectSection::VersionControl,
        ProjectSection::Requirements,
    ];

    /// The section's name in the list.
    pub fn title(self) -> signex_i18n::MessageId {
        use signex_i18n::ids;
        match self {
            ProjectSection::General => ids::PROJECT_SECTION_GENERAL,
            ProjectSection::Parameters => ids::PROJECT_SECTION_PARAMETERS,
            ProjectSection::Sheets => ids::PROJECT_SECTION_SHEETS,
            ProjectSection::Variants => ids::PROJECT_SECTION_VARIANTS,
            ProjectSection::Libraries => ids::PROJECT_SECTION_LIBRARIES,
            ProjectSection::ErcAnnotation => ids::PROJECT_SECTION_ERC_ANNOTATION,
            ProjectSection::VersionControl => ids::PROJECT_SECTION_VERSION_CONTROL,
            ProjectSection::SchematicDefaults => ids::PROJECT_SECTION_SCHEMATIC_DEFAULTS,
            ProjectSection::Fonts => ids::PROJECT_SECTION_FONTS,
            ProjectSection::Setup => ids::PROJECT_SECTION_SETUP,
            ProjectSection::Requirements => ids::PROJECT_SECTION_REQUIREMENTS,
            ProjectSection::Extension { title, .. } => title,
        }
    }
}

/// A variant name being typed over in the Variants section (#1690): the
/// variant it renames and the text so far, committed on Enter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantRenameDraft {
    pub from: String,
    pub text: String,
}

/// Per-project Project tab state. Lives as long as the project is loaded,
/// not as long as the tab: a closed tab with unsaved edits is parked like
/// any other document, and reopening it brings its undo history back.
#[derive(Debug, Clone, Default)]
pub struct ProjectTabState {
    pub section: ProjectSection,
    /// The name typed for a new custom parameter, not yet added.
    pub new_parameter_name: String,
    /// Schematic default fields as typed, until the next undo, redo or
    /// section switch shows the stored values again.
    pub default_drafts:
        std::collections::HashMap<signex_types::project::SchematicDefaultField, String>,
    /// The Project setup section as edited (#2232), until the next undo,
    /// redo or section switch shows the stored values again.
    pub setup_draft: Option<crate::app::NewProjectState>,
    /// The agent journal line cap as typed (#2253), until the next undo, redo
    /// or section switch shows the stored value again.
    pub journal_lines_draft: Option<String>,
    /// The project's Rules tab (#2398): sub-tab, search, the cell being
    /// typed in, the text view and the cached flags.
    pub rules: crate::app::RulesTabState,
    /// The variant name being typed over, until Enter renames it.
    pub variant_rename: Option<VariantRenameDraft>,
    /// Why the last variant edit was refused; cleared by the next edit.
    pub variant_problem: Option<signex_types::project::VariantProblem>,
    /// The variant clicked in the Variants list (#1293), Base by its name;
    /// `None` follows the active variant. Never the active variant itself.
    pub variant_selected: Option<String>,
    /// The parts filter as typed in the Variants top bar.
    pub variant_filter: String,
    /// Only rows that differ: the matrix hides parts every variant fits as
    /// Base does.
    pub variants_only_differ: bool,
    /// The parts by variants matrix last read, or why it could not be read.
    pub variant_parts:
        Option<std::sync::Arc<Result<signex_output::VariantMatrix, variants::PartsReadError>>>,
    /// `DocumentState::sheet_content_epoch` when `variant_parts` was read.
    pub variant_parts_epoch: u64,
    /// The project inputs the newest parts read was read with (parameters,
    /// #1986; sheet list, root, channel naming, #3135); other inputs make
    /// the read not current.
    pub variant_parts_inputs: Option<variants::PartsReadInputs>,
    /// The newest parts read started; an older one's result is dropped.
    pub variant_parts_generation: u64,
    /// A parts read is running.
    pub variant_parts_reading: bool,
    /// The sheets the last parts read reached and could not take (#4221),
    /// each with why: their parts are not in `variant_parts`, so an edit of
    /// the whole list (Duplicate, every channel) is refused while any is.
    pub variant_parts_unread: std::sync::Arc<Vec<variants::WholeReadError>>,
    /// The whole-list edit last refused for those sheets, shown under the
    /// variant list until the next draft clear.
    pub variant_unread_refused: Option<variants::UnreadEdit>,
    /// The Variant Manager tab's selected cell and typed value (mockup row
    /// 32).
    pub variant_manager: variants::VariantManagerUi,
    /// The Requirements section's drafts, refusal and last run (#2339).
    pub requirements: RequirementsTabState,
    /// The Design Checklist tab's filter, selection, drafts and last run
    /// (#1291).
    pub checklist: ChecklistTabState,
    /// The Fonts section's license drafts, refusal and add in progress
    /// (#1178).
    pub fonts: FontsTabState,
    /// The Parameters filter as typed (mockup row 30).
    pub parameter_filter: String,
    /// The Parameters Title block group is folded shut.
    pub parameter_title_block_closed: bool,
    /// The Parameters Variables group is folded shut.
    pub parameter_variables_closed: bool,
    /// A variable name being typed over, `(from, text)`, until Enter
    /// renames it.
    pub parameter_rename: Option<(String, String)>,
    /// Enter refused the typed variable name; the reason is read again
    /// from the draft. Cleared by the next keystroke.
    pub parameter_rename_refused: bool,
    /// A Sheets or Libraries row held by its grip (mockup rows 31 and 33).
    pub row_drag: Option<RowDrag>,
    /// The tab is pinned (mockup row 5): it stays first on the strip, before
    /// every unpinned tab, and shows a pin in place of its close cross.
    /// Session only; kept while the tab is closed, so it reopens pinned.
    pub pinned: bool,
}

impl ProjectTabState {
    /// Forget what was typed: the boxes show the stored values again. Run
    /// by a section switch and by an undo or redo.
    pub(crate) fn clear_drafts(&mut self) {
        self.default_drafts.clear();
        self.setup_draft = None;
        self.journal_lines_draft = None;
        self.variant_rename = None;
        self.variant_problem = None;
        self.variant_unread_refused = None;
        self.parameter_rename = None;
        self.parameter_rename_refused = false;
        self.fonts.clear_drafts();
    }
}

/// Messages of a Project tab, namespaced under `ProjectMsg::Tab`. Each
/// carries the project it was produced for, so an edit can never land on a
/// project that replaced it.
#[derive(Debug, Clone)]
pub enum ProjectTabMsg {
    SectionSelected {
        project_id: ProjectId,
        section: ProjectSection,
    },
    /// An extension's section sent its new value (#3073): stored as the
    /// extension's project data, one undo step.
    ExtensionDataEdited {
        project_id: ProjectId,
        extension: String,
        value: serde_json::Value,
    },
    DescriptionEdited {
        project_id: ProjectId,
        text: String,
    },
    /// The designator standard picked in the General section (#1232);
    /// `None` is "Library designator" (no standard).
    DesignatorStandardPicked {
        project_id: ProjectId,
        standard: Option<signex_types::designator::DesignatorStandard>,
    },
    /// A parameter's value as typed in the Parameters section (#1080).
    ParameterEdited {
        project_id: ProjectId,
        name: String,
        value: String,
    },
    /// Enter in a parameter's value: the project variables that do not
    /// evaluate are reported in Messages (#1987).
    ParameterSubmitted {
        project_id: ProjectId,
    },
    ParameterRemoved {
        project_id: ProjectId,
        name: String,
    },
    NewParameterNameEdited {
        project_id: ProjectId,
        text: String,
    },
    /// Add the typed custom parameter, with an empty value.
    ParameterAdded {
        project_id: ProjectId,
    },
    /// The Parameters filter as typed (mockup row 30).
    ParameterFilterEdited {
        project_id: ProjectId,
        text: String,
    },
    /// A Parameters group header clicked: fold the group or open it.
    ParameterGroupToggled {
        project_id: ProjectId,
        group: ParameterGroup,
    },
    /// A variable's name as typed over in its row.
    ParameterRenameEdited {
        project_id: ProjectId,
        from: String,
        text: String,
    },
    /// Enter in a variable's name box: rename it to what was typed.
    ParameterRenameSubmitted {
        project_id: ProjectId,
    },
    /// A schematic default as typed (#2026); empty clears it.
    SchematicDefaultEdited {
        project_id: ProjectId,
        field: signex_types::project::SchematicDefaultField,
        text: String,
    },
    /// The schematic default font as typed (#2026); empty clears it.
    SchematicDefaultFontEdited {
        project_id: ProjectId,
        text: String,
    },
    /// The wire line style default picked (#2026); `None` is built-in.
    SchematicDefaultLineStylePicked {
        project_id: ProjectId,
        line: Option<signex_types::net_class::NetLineStyle>,
    },
    /// The shape fill default picked (#2026); `None` is built-in.
    SchematicDefaultShapeFillPicked {
        project_id: ProjectId,
        fill: Option<signex_types::schematic::FillType>,
    },
    /// An edit in the Project setup section (#2232), in the New Project
    /// dialog's own message words.
    SetupEdited {
        project_id: ProjectId,
        msg: crate::app::NewProjectMsg,
    },
    /// A checkbox of the Agent journals group (#2253), with the settings it
    /// leads to.
    AgentJournalPicked {
        project_id: ProjectId,
        settings: signex_types::agent_journal::AgentJournalSettings,
    },
    /// The agent journal line cap as typed (#2253).
    AgentJournalLinesEdited {
        project_id: ProjectId,
        text: String,
    },
    /// Rename… in the General section: the project-tree Rename flow.
    RenameRequested {
        project_id: ProjectId,
    },
    /// Explore in the General section's files card: the project folder in
    /// the system file manager.
    ExploreRequested {
        project_id: ProjectId,
    },
    /// A Move up / Move down button of the Sheets table (#1689).
    SheetMoved {
        project_id: ProjectId,
        filename: String,
        step: signex_types::project::ListMove,
    },
    /// Add New ▸ Schematic in an empty Sheets section (mockup row 31): the
    /// project tree's New Schematic flow for the project.
    AddSchematicRequested {
        project_id: ProjectId,
    },
    /// A variant's name as typed over in its row.
    VariantRenameEdited {
        project_id: ProjectId,
        from: String,
        text: String,
    },
    /// Enter in a variant's name box: rename it to what was typed.
    VariantRenameSubmitted {
        project_id: ProjectId,
    },
    VariantRemoved {
        project_id: ProjectId,
        name: String,
    },
    /// The Active variant picked in the Variants top bar; `None` is Base.
    ActiveVariantPicked {
        project_id: ProjectId,
        name: Option<String>,
    },
    /// `+` or New variant from Base (#1293): the first free "Variant N" is
    /// added and its name opens for typing.
    NewVariantRequested {
        project_id: ProjectId,
    },
    /// A variant clicked in the Variants list; `None` is Base. Selecting is
    /// not picking the active variant.
    VariantSelected {
        project_id: ProjectId,
        name: Option<String>,
    },
    /// Rename, or a double-click on a variant's name: the name opens for
    /// typing in its row.
    VariantRenameStarted {
        project_id: ProjectId,
        name: String,
    },
    /// The parts filter as typed.
    VariantFilterEdited {
        project_id: ProjectId,
        text: String,
    },
    /// Only rows that differ, turned on or off.
    VariantDifferingToggled {
        project_id: ProjectId,
    },
    /// Read again: the parts matrix is read anew.
    VariantPartsReadRequested {
        project_id: ProjectId,
    },
    /// The Variant Manager tab's cell edits, Duplicate and Set as default
    /// (mockup row 32).
    VariantManager {
        project_id: ProjectId,
        msg: VariantManagerMsg,
    },
    /// A parts read finished: read `generation`, started at the sheet edit
    /// count `epoch`.
    VariantPartsRead {
        project_id: ProjectId,
        generation: u64,
        epoch: u64,
        parts: std::sync::Arc<Result<signex_output::VariantMatrix, variants::PartsReadError>>,
        /// The sheets the read could not take (#4221).
        unread: std::sync::Arc<Vec<variants::WholeReadError>>,
    },
    /// A Move up / Move down button of the Libraries table (#1691), with the
    /// library's path as the project stores it.
    LibraryMoved {
        project_id: ProjectId,
        path: std::path::PathBuf,
        step: signex_types::project::ListMove,
    },
    /// A Sheets or Libraries row's grip was pressed, dragged or let go.
    RowDragged {
        project_id: ProjectId,
        msg: RowDragMsg,
    },
    /// Locate… on a Missing library row (mockup row 33): the file picker
    /// for the library that resolved to `missing`.
    LibraryLocateRequested {
        project_id: ProjectId,
        missing: std::path::PathBuf,
    },
    /// The Locate… picker answered (`None`: cancelled).
    LibraryLocatePicked {
        project_id: ProjectId,
        missing: std::path::PathBuf,
        picked: Option<std::path::PathBuf>,
    },
    /// The annotate undo choice (#1692); `None` follows Preferences.
    AnnotateUndoPicked {
        project_id: ProjectId,
        choice: Option<signex_types::project::AnnotateUndo>,
    },
    /// "Store ERC rules in this project": a copy of this machine's rules.
    ErcRulesStoreRequested {
        project_id: ProjectId,
    },
    /// Open Electrical Rules Check…: the ERC dialog for this project, its
    /// Project tab brought to the front first.
    ErcDialogRequested {
        project_id: ProjectId,
    },
    /// The Commit every save check (#1693).
    VersionControlToggled {
        project_id: ProjectId,
        on: bool,
    },
    /// Enable Version Control…: the project tree's dialog.
    EnableVersionControlRequested {
        project_id: ProjectId,
    },
    /// The Requirements section (#2339).
    Requirements {
        project_id: ProjectId,
        msg: RequirementsMsg,
    },
    /// The Design Checklist tab (#1291, mockup row 206).
    Checklist {
        project_id: ProjectId,
        msg: ChecklistMsg,
    },
    /// Project ▸ Design Checklist: the tab of `project`, else of the active
    /// document's project, as Design ▸ Rules picks it.
    ChecklistOpenRequested {
        project: Option<ProjectId>,
    },
    /// The Fonts section (#1178).
    Fonts {
        project_id: ProjectId,
        msg: ProjectFontsMsg,
    },
    /// A preview's value label, drag handle or larger window (mockup rows
    /// 31 and 36).
    PreviewActed {
        project_id: ProjectId,
        msg: ProjectPreviewMsg,
    },
}
