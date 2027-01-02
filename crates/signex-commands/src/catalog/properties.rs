//! Object property commands: edit an object's properties, designator,
//! value, footprint field and text, place its fields, open its datasheet,
//! swap the component and open the parameter manager.

use super::{CommandFlags, CommandGroup, CommandMetadata, DocumentKind, Enablement, operands};
use signex_i18n_ids::command_ids;

pub(super) const PROPERTIES: &[CommandMetadata] = &[
    CommandMetadata {
        id: "edit_object_properties",
        category: "edit",
        label: command_ids::CMD_EDIT_OBJECT_PROPERTIES,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::MUTATES,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "edit_selected_object_properties",
        category: "edit",
        label: command_ids::CMD_EDIT_SELECTED_OBJECT_PROPERTIES,
        menu_label: Some(command_ids::CMD_MENU_EDIT_SELECTED_OBJECT_PROPERTIES),
        group: CommandGroup::General,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::MUTATES,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "edit_reference_designator",
        category: "edit",
        label: command_ids::CMD_EDIT_REFERENCE_DESIGNATOR,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::MUTATES,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "edit_value",
        category: "edit",
        label: command_ids::CMD_EDIT_VALUE,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::MUTATES,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "edit_footprint_field",
        category: "edit",
        label: command_ids::CMD_EDIT_FOOTPRINT_FIELD,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::MUTATES,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "edit_text_in_place",
        category: "edit",
        label: command_ids::CMD_EDIT_TEXT_IN_PLACE,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::MUTATES,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "autoplace_fields",
        category: "edit",
        label: command_ids::CMD_AUTOPLACE_FIELDS,
        menu_label: Some(command_ids::CMD_MENU_AUTOPLACE_FIELDS),
        group: CommandGroup::General,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::MUTATES,
        operands: operands::PART_ON_DOCUMENT,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "open_datasheet",
        category: "edit",
        label: command_ids::CMD_OPEN_DATASHEET,
        menu_label: Some(command_ids::CMD_MENU_OPEN_DATASHEET),
        group: CommandGroup::General,
        enable: Enablement::RequiresSelection,
        flags: CommandFlags::NONE,
        // It opens the datasheet's address in the system browser.
        needs_network: true,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "change_component",
        category: "edit",
        label: command_ids::CMD_CHANGE_COMPONENT,
        menu_label: Some(command_ids::CMD_MENU_CHANGE_COMPONENT),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresSelection,
        // Without operands it opens the dialog on the selected part; with
        // them it swaps the part `id` names on the sheet `document` names, as
        // the dialog's Change does (#1297, #2954, docs/CLI.md).
        flags: CommandFlags::MUTATES,
        operands: super::bom::CHANGE_COMPONENT,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "open_parameter_manager",
        category: "design",
        label: command_ids::CMD_OPEN_PARAMETER_MANAGER,
        menu_label: Some(command_ids::CMD_MENU_OPEN_PARAMETER_MANAGER),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #1295: the Parameter Manager footer's Export… and Import… (no key, no
    // menu row). Import opens a preview; its Apply is the undo step.
    CommandMetadata {
        id: "export_parameters",
        category: "design",
        label: command_ids::CMD_EXPORT_PARAMETERS,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::GUI_ONLY,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "import_parameters",
        category: "design",
        label: command_ids::CMD_IMPORT_PARAMETERS,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::GUI_ONLY,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "set_symbol_parameter",
        category: "edit",
        label: command_ids::CMD_SET_SYMBOL_PARAMETER,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::SYMBOL_PARAMETER,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    // #2953: the Object List's inline edits run this, as Properties' rows
    // run the same engine edit. No default key.
    CommandMetadata {
        id: "set_object_text",
        category: "edit",
        label: command_ids::CMD_SET_OBJECT_TEXT,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::OBJECT_TEXT,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    // #4070: a part's designator, value or parameter text on the sheet,
    // shown or hidden and placed, for command clients. No default key.
    CommandMetadata {
        id: "set_part_text",
        category: "edit",
        label: command_ids::CMD_SET_PART_TEXT,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::part_text::PART_TEXT,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    // A sheet variable `${NAME}` and expressions resolve; the Properties
    // panel's Sheet Variables rows run this too.
    CommandMetadata {
        id: "set_sheet_variable",
        category: "edit",
        label: command_ids::CMD_SET_SHEET_VARIABLE,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::SHEET_VARIABLE,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    // #1114, mockup row 203: a text note's Format row, Plain or Rich text.
    CommandMetadata {
        id: "set_text_note_format",
        category: "edit",
        label: command_ids::CMD_SET_TEXT_NOTE_FORMAT,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::TEXT_NOTE_FORMAT,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    // #1114, mockup row 203: a rich note's Frame and Size sections, Apply of
    // its in-place editor and the editor's actions (open, Cancel, a toolbar
    // button, Ctrl+click on a link), and its compile with what it found.
    CommandMetadata {
        id: "set_text_note_frame",
        category: "edit",
        label: command_ids::CMD_SET_TEXT_NOTE_FRAME,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::TEXT_NOTE_FRAME,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "set_text_note_size",
        category: "edit",
        label: command_ids::CMD_SET_TEXT_NOTE_SIZE,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::TEXT_NOTE_SIZE,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    // #3522, mockup #m231: a timing diagram's Properties (Source, Template,
    // Scale, Rotation, Name) from operands, one undo step with the size it
    // draws at.
    CommandMetadata {
        id: "set_timing_diagram",
        category: "edit",
        label: command_ids::CMD_SET_TIMING_DIAGRAM,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::SET_TIMING_DIAGRAM,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "apply_rich_note_edit",
        category: "edit",
        label: command_ids::CMD_APPLY_RICH_NOTE_EDIT,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::RICH_NOTE_APPLY,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "edit_rich_note",
        category: "edit",
        label: command_ids::CMD_EDIT_RICH_NOTE,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        operands: operands::RICH_NOTE_EDIT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "cancel_rich_note_edit",
        category: "edit",
        label: command_ids::CMD_CANCEL_RICH_NOTE_EDIT,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        operands: operands::RICH_NOTE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "wrap_rich_note_selection",
        category: "edit",
        label: command_ids::CMD_WRAP_RICH_NOTE_SELECTION,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        operands: operands::RICH_NOTE_WRAP,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "open_rich_note_link",
        category: "edit",
        label: command_ids::CMD_OPEN_RICH_NOTE_LINK,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        operands: operands::RICH_NOTE_LINK,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "compile_rich_note",
        category: "edit",
        label: command_ids::CMD_COMPILE_RICH_NOTE,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::NONE,
        operands: operands::RICH_NOTE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #1277: a part joins two named nets on purpose. No Properties row yet
    // (no mockup row); the CLI, an agent and placement from a Net Tie
    // library symbol set it.
    CommandMetadata {
        id: "set_net_tie",
        category: "edit",
        label: command_ids::CMD_SET_NET_TIE,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::NET_TIE,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    // #2407, #2582: lock or unlock the selected tracks, vias, arcs, strings,
    // dimensions, drawings and copper areas (the board menu's rows), or the
    // ones `ids` names on `document`. One undo step.
    CommandMetadata {
        id: "lock_board_items",
        category: "modify",
        label: command_ids::CMD_LOCK_BOARD_ITEMS,
        menu_label: Some(command_ids::CMD_MENU_LOCK_BOARD_ITEMS),
        group: CommandGroup::Pcb,
        enable: Enablement::RequiresDocument(DocumentKind::Pcb),
        flags: CommandFlags::MUTATES,
        operands: super::operands::BOARD_ITEMS,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "unlock_board_items",
        category: "modify",
        label: command_ids::CMD_UNLOCK_BOARD_ITEMS,
        menu_label: Some(command_ids::CMD_MENU_UNLOCK_BOARD_ITEMS),
        group: CommandGroup::Pcb,
        enable: Enablement::RequiresDocument(DocumentKind::Pcb),
        flags: CommandFlags::MUTATES,
        operands: super::operands::BOARD_ITEMS,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
];
