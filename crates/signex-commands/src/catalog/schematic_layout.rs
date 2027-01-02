//! The schematic layout commands (#3666): read and set the project's layout
//! rules (net drawing policies, sheet rules and their keepouts) and its
//! modules. The project is named by `document` (the `.snxprj` or any of its
//! documents); every edit is one undo step of the project and takes
//! `dry_run=true` to answer the change without making it. Shapes:
//! `docs/CLI.md`, "Schematic layout rules and modules".

use super::operands::{optional, required};
use super::{CommandFlags, CommandGroup, CommandMetadata, Enablement, Operand, OperandKind};
use signex_i18n_ids::command_ids;

/// The project's layout rules and modules, or its modules alone.
pub const LAYOUT_DOCUMENT: &[Operand] = &[required("document", OperandKind::Document)];
/// `target` is `net:<name>`, `class:<name>` or `default`; `policy` is
/// `none`, `direct`, `label`, `power` or `port`.
pub const SET_NET_DRAWING_POLICY: &[Operand] = &[
    required("document", OperandKind::Document),
    required("target", OperandKind::Text),
    required("policy", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];
/// `applies` is `template:<id>`, `size:<paper>` or `other`; `min_spacing`
/// is mm above 0, or `none`.
pub const SET_SHEET_RULE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("applies", OperandKind::Text),
    required("min_spacing", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];
/// A keepout of the `applies` rule: mm from the frame's inner border, `w`
/// and `h` above 0.
pub const ADD_SHEET_KEEPOUT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("applies", OperandKind::Text),
    required("name", OperandKind::Text),
    required("x", OperandKind::Text),
    required("y", OperandKind::Text),
    required("w", OperandKind::Text),
    required("h", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];
/// The keepout `name` of the `applies` rule placed anew, as a grip drop on
/// the canvas places it: the same fields as `add_sheet_keepout`.
pub const RESIZE_SHEET_KEEPOUT: &[Operand] = ADD_SHEET_KEEPOUT;
pub const REMOVE_SHEET_KEEPOUT: &[Operand] = &[
    required("document", OperandKind::Document),
    required("applies", OperandKind::Text),
    required("name", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];
/// `members` is a comma list of designators; `core` one of them.
pub const CREATE_MODULE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("title", OperandKind::Text),
    required("members", OperandKind::Text),
    optional("core", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];
pub const RENAME_MODULE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    required("title", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];
/// `core` is a member's designator, or `none`.
pub const SET_MODULE_CORE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    required("core", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];
pub const MODULE_MEMBERS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    required("members", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];
pub const DELETE_MODULE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];

/// The reads have no flags; each edit is one undo step of the project.
pub(super) const SCHEMATIC_LAYOUT: &[CommandMetadata] = &[
    CommandMetadata {
        id: "get_schematic_layout_rules",
        category: "design",
        label: command_ids::CMD_GET_SCHEMATIC_LAYOUT_RULES,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: LAYOUT_DOCUMENT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "set_net_drawing_policy",
        label: command_ids::CMD_SET_NET_DRAWING_POLICY,
        operands: SET_NET_DRAWING_POLICY,
        category: "design",
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "set_sheet_rule",
        label: command_ids::CMD_SET_SHEET_RULE,
        operands: SET_SHEET_RULE,
        category: "design",
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "add_sheet_keepout",
        label: command_ids::CMD_ADD_SHEET_KEEPOUT,
        operands: ADD_SHEET_KEEPOUT,
        category: "design",
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "remove_sheet_keepout",
        label: command_ids::CMD_REMOVE_SHEET_KEEPOUT,
        operands: REMOVE_SHEET_KEEPOUT,
        category: "design",
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "resize_sheet_keepout",
        label: command_ids::CMD_RESIZE_SHEET_KEEPOUT,
        operands: RESIZE_SHEET_KEEPOUT,
        category: "design",
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "list_modules",
        category: "design",
        label: command_ids::CMD_LIST_MODULES,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: LAYOUT_DOCUMENT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "create_module",
        label: command_ids::CMD_CREATE_MODULE,
        operands: CREATE_MODULE,
        category: "design",
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "rename_module",
        label: command_ids::CMD_RENAME_MODULE,
        operands: RENAME_MODULE,
        category: "design",
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "set_module_core",
        label: command_ids::CMD_SET_MODULE_CORE,
        operands: SET_MODULE_CORE,
        category: "design",
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "add_module_members",
        label: command_ids::CMD_ADD_MODULE_MEMBERS,
        operands: MODULE_MEMBERS,
        category: "design",
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "remove_module_members",
        label: command_ids::CMD_REMOVE_MODULE_MEMBERS,
        operands: MODULE_MEMBERS,
        category: "design",
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "delete_module",
        label: command_ids::CMD_DELETE_MODULE,
        operands: DELETE_MODULE,
        category: "design",
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
];
