//! Design rule check commands: run the DRC on the board in view and check
//! it headless; check the project's requirements headless; and answer its
//! rail budget.

use super::operands::{optional, required};
use super::{
    CommandFlags, CommandGroup, CommandMetadata, DocumentKind, Enablement, Operand, OperandKind,
    operands,
};
use signex_i18n_ids::command_ids;

/// `fix_drc_violation` (#2940): one finding of the named board, by its
/// waiver key; `dry_run` answers with the planned fix and changes nothing;
/// `libraries` are the `.snxlib` files the parts' 3D models are read from
/// (#3032), the open libraries when left out.
const FIX_DRC_VIOLATION: &[Operand] = &[
    required("document", OperandKind::Document),
    required("violation", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
    optional("libraries", OperandKind::Text),
];
/// `fix_drc` (#2940): every finding of one rule kind (`clearance`,
/// `track_width`, ...), or of every kind with a fix when left out;
/// `libraries` as in `fix_drc_violation`.
const FIX_DRC: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("rule", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
    optional("libraries", OperandKind::Text),
];

/// `run_drc` (#4123): the open board `document` names, in view or not; the
/// board in view when left out.
const RUN_DRC: &[Operand] = &[optional("document", OperandKind::Document)];

pub(super) const DRC: &[CommandMetadata] = &[
    // Read-only: the report goes to the Messages panel, the board is not touched.
    CommandMetadata {
        id: "run_drc",
        category: "pcb",
        label: command_ids::CMD_RUN_DRC,
        menu_label: Some(command_ids::CMD_MENU_RUN_DRC),
        group: CommandGroup::Pcb,
        enable: Enablement::RequiresDocument(DocumentKind::Pcb),
        flags: CommandFlags::RUNS_HEADLESS,
        operands: RUN_DRC,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "check_drc",
        category: "validation",
        label: command_ids::CMD_CHECK_DRC,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::CHECK_DRC,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #2939: each part's height and where it came from, read-only.
    CommandMetadata {
        id: "query_part_heights",
        category: "validation",
        label: command_ids::CMD_QUERY_PART_HEIGHTS,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::PART_HEIGHTS,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #2339: the project's requirements list run as checks, headless.
    CommandMetadata {
        id: "check_requirements",
        category: "validation",
        label: command_ids::CMD_CHECK_REQUIREMENTS,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::CHECK_REQUIREMENTS,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #2943: every rail of the project against its parts; changes nothing.
    CommandMetadata {
        id: "query_rail_budget",
        category: "validation",
        label: command_ids::CMD_QUERY_RAIL_BUDGET,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::DOCUMENT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #2399: the DRC results panel and what it does. A violation is named by
    // its waiver key (`id`), the same in every run. No default keys.
    CommandMetadata {
        id: "open_drc_panel",
        category: "pcb",
        label: command_ids::CMD_OPEN_DRC_PANEL,
        menu_label: Some(command_ids::CMD_MENU_OPEN_DRC_PANEL),
        group: CommandGroup::Pcb,
        enable: Enablement::RequiresDocument(DocumentKind::Pcb),
        flags: CommandFlags::NONE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "show_drc_violation",
        category: "pcb",
        label: command_ids::CMD_SHOW_DRC_VIOLATION,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::RequiresDocument(DocumentKind::Pcb),
        flags: CommandFlags::NONE,
        operands: operands::DRC_VIOLATION,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "waive_drc_violation",
        category: "pcb",
        label: command_ids::CMD_WAIVE_DRC_VIOLATION,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::RequiresDocument(DocumentKind::Pcb),
        flags: CommandFlags::MUTATES,
        operands: operands::WAIVE_DRC_VIOLATION,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "unwaive_drc_violation",
        category: "pcb",
        label: command_ids::CMD_UNWAIVE_DRC_VIOLATION,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::RequiresDocument(DocumentKind::Pcb),
        flags: CommandFlags::MUTATES,
        operands: operands::DRC_VIOLATION,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    // #2940: fix findings by rule kind, never waiving one and never
    // changing a locked item; each run is one board undo step.
    CommandMetadata {
        id: "fix_drc_violation",
        category: "pcb",
        label: command_ids::CMD_FIX_DRC_VIOLATION,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::RequiresDocument(DocumentKind::Pcb),
        flags: CommandFlags::MUTATES,
        operands: FIX_DRC_VIOLATION,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "fix_drc",
        category: "pcb",
        label: command_ids::CMD_FIX_DRC,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::RequiresDocument(DocumentKind::Pcb),
        flags: CommandFlags::MUTATES,
        operands: FIX_DRC,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "filter_drc_results",
        category: "pcb",
        label: command_ids::CMD_FILTER_DRC_RESULTS,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::RequiresDocument(DocumentKind::Pcb),
        flags: CommandFlags::NONE,
        operands: operands::DRC_FILTER,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "open_rules",
        category: "design",
        label: command_ids::CMD_OPEN_RULES,
        menu_label: Some(command_ids::CMD_MENU_OPEN_RULES),
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_list",
        category: "validation",
        label: command_ids::CMD_RULES_LIST,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::RULES_LIST,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_get",
        category: "validation",
        label: command_ids::CMD_RULES_GET,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::RULES_ONE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_add",
        category: "design",
        label: command_ids::CMD_RULES_ADD,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        operands: operands::RULES_ADD,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_set",
        category: "design",
        label: command_ids::CMD_RULES_SET,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        operands: operands::RULES_SET,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_remove",
        category: "design",
        label: command_ids::CMD_RULES_REMOVE,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        operands: operands::RULES_ONE,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_enable",
        category: "design",
        label: command_ids::CMD_RULES_ENABLE,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        operands: operands::RULES_ENABLE,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_effective",
        category: "validation",
        label: command_ids::CMD_RULES_EFFECTIVE,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::RULES_EFFECTIVE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_explain",
        category: "validation",
        label: command_ids::CMD_RULES_EXPLAIN,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::RULES_EXPLAIN,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_conflicts",
        category: "validation",
        label: command_ids::CMD_RULES_CONFLICTS,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::DOCUMENT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // Steps 5 and 6: the class matrix, named rule sets and presets.
    CommandMetadata {
        id: "rules_matrix_get",
        category: "validation",
        label: command_ids::CMD_RULES_MATRIX_GET,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::DOCUMENT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_matrix_set",
        category: "design",
        label: command_ids::CMD_RULES_MATRIX_SET,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        operands: operands::RULES_MATRIX_SET,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_set_create",
        category: "design",
        label: command_ids::CMD_RULES_SET_CREATE,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        operands: operands::RULES_SET_CREATE,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_set_edit",
        category: "design",
        label: command_ids::CMD_RULES_SET_EDIT,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        operands: operands::RULES_SET_EDIT,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_set_apply",
        category: "design",
        label: command_ids::CMD_RULES_SET_APPLY,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        operands: operands::RULES_SET_APPLY,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_set_unapply",
        category: "design",
        label: command_ids::CMD_RULES_SET_UNAPPLY,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        operands: operands::RULES_SET_APPLY,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_preset_diff",
        category: "validation",
        label: command_ids::CMD_RULES_PRESET_DIFF,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::RULES_PRESET,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rules_preset_apply",
        category: "design",
        label: command_ids::CMD_RULES_PRESET_APPLY,
        menu_label: None,
        group: CommandGroup::Pcb,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        operands: operands::RULES_PRESET,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
];
