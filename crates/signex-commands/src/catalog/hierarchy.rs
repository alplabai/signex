//! Sheet hierarchy commands: sheet symbols and entries, child sheets,
//! sheet numbering and navigation between the sheets of a project.

use super::{CommandFlags, CommandGroup, CommandMetadata, DocumentKind, Enablement, operands};
use signex_i18n_ids::command_ids;

pub(super) const HIERARCHY: &[CommandMetadata] = &[
    CommandMetadata {
        id: "draw_hierarchical_sheet",
        category: "place",
        label: command_ids::CMD_DRAW_HIERARCHICAL_SHEET,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "place_sheet_symbol",
        category: "place",
        label: command_ids::CMD_PLACE_SHEET_SYMBOL,
        menu_label: Some(command_ids::CMD_MENU_PLACE_SHEET_SYMBOL),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::SHEET_SYMBOL,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "place_sheet_entry",
        category: "place",
        label: command_ids::CMD_PLACE_SHEET_ENTRY,
        menu_label: Some(command_ids::CMD_MENU_PLACE_SHEET_ENTRY),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::SHEET_ENTRY,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "place_device_sheet_symbol",
        category: "place",
        label: command_ids::CMD_PLACE_DEVICE_SHEET_SYMBOL,
        menu_label: Some(command_ids::CMD_MENU_PLACE_DEVICE_SHEET_SYMBOL),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::GUI_MUTATES,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "create_sheet_from_sheet_symbol",
        category: "design",
        label: command_ids::CMD_CREATE_SHEET_FROM_SHEET_SYMBOL,
        menu_label: Some(command_ids::CMD_MENU_CREATE_SHEET_FROM_SHEET_SYMBOL),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::GUI_ONLY,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "sync_sheet_pins",
        category: "design",
        label: command_ids::CMD_SYNC_SHEET_PINS,
        menu_label: Some(command_ids::CMD_MENU_SYNC_SHEET_PINS),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::MUTATES,
        operands: operands::SYNC_SHEET,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    // #1276: bottom-up hierarchy. In a window they pick a file or show a
    // preview first; with operands they run at once.
    CommandMetadata {
        id: "create_sheet_symbol_from_sheet",
        category: "design",
        label: command_ids::CMD_CREATE_SHEET_SYMBOL_FROM_SHEET,
        menu_label: Some(command_ids::CMD_MENU_CREATE_SHEET_SYMBOL_FROM_SHEET),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::SHEET_SYMBOL_FROM_SHEET,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "sync_sheet_entries",
        category: "design",
        label: command_ids::CMD_SYNC_SHEET_ENTRIES,
        menu_label: Some(command_ids::CMD_MENU_SYNC_SHEET_ENTRIES),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::MUTATES,
        operands: operands::SYNC_SHEET_ENTRIES,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "number_schematic_sheets",
        category: "design",
        label: command_ids::CMD_NUMBER_SCHEMATIC_SHEETS,
        menu_label: Some(command_ids::CMD_MENU_NUMBER_SCHEMATIC_SHEETS),
        group: CommandGroup::Schematic,
        // A project sheet, not the active tab, is what it needs: the root
        // sheet stands in with no document open, so the gate is
        // `Needs::ProjectSheet` (`app/command/needs.rs`).
        enable: Enablement::Always,
        flags: CommandFlags::GUI_ONLY,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // Compile the project for the Compiled Design panel and the channel
    // tabs of repeated sheets (#1279, #1308); gated like the sheet numbers.
    CommandMetadata {
        id: "compile_project",
        category: "design",
        label: command_ids::CMD_COMPILE_PROJECT,
        menu_label: Some(command_ids::CMD_MENU_COMPILE_PROJECT),
        group: CommandGroup::Schematic,
        enable: Enablement::Always,
        flags: CommandFlags::GUI_ONLY,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // A block diagram from the sheet hierarchy, and that diagram brought in
    // line with it again (#2968, mockup row 171); gated like the compile.
    // Each writes a `.snxblk`, not an open document.
    CommandMetadata {
        id: "generate_block_diagram",
        capability: Some(crate::capability::Capability::Save),
        category: "design",
        label: command_ids::CMD_GENERATE_BLOCK_DIAGRAM,
        menu_label: Some(command_ids::CMD_MENU_GENERATE_BLOCK_DIAGRAM),
        group: CommandGroup::Schematic,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::GENERATE_BLOCK_DIAGRAM,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "regenerate_block_diagram",
        capability: Some(crate::capability::Capability::Save),
        category: "design",
        label: command_ids::CMD_REGENERATE_BLOCK_DIAGRAM,
        menu_label: Some(command_ids::CMD_MENU_REGENERATE_BLOCK_DIAGRAM),
        group: CommandGroup::Schematic,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::REGENERATE_BLOCK_DIAGRAM,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "open_child_sheet",
        category: "navigation",
        label: command_ids::CMD_OPEN_CHILD_SHEET,
        menu_label: Some(command_ids::CMD_MENU_OPEN_CHILD_SHEET),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::NONE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "leave_sheet",
        category: "navigation",
        label: command_ids::CMD_LEAVE_SHEET,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "navigate_up_hierarchy",
        category: "navigation",
        label: command_ids::CMD_NAVIGATE_UP_HIERARCHY,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "next_sheet",
        category: "navigation",
        label: command_ids::CMD_NEXT_SHEET,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "previous_sheet",
        category: "navigation",
        label: command_ids::CMD_PREVIOUS_SHEET,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "sheet_navigation_back",
        category: "navigation",
        label: command_ids::CMD_SHEET_NAVIGATION_BACK,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "sheet_navigation_forward",
        category: "navigation",
        label: command_ids::CMD_SHEET_NAVIGATION_FORWARD,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "set_sheet_symbol_size",
        category: "edit",
        label: command_ids::CMD_SET_SHEET_SYMBOL_SIZE,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::SHEET_SYMBOL_SIZE,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    // #1300: writes contents.snxsch and adds it to the project.
    CommandMetadata {
        id: "add_table_of_contents",
        category: "design",
        label: command_ids::CMD_ADD_TABLE_OF_CONTENTS,
        menu_label: Some(command_ids::CMD_MENU_ADD_TABLE_OF_CONTENTS),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::GUI_ONLY,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
];
