//! Electrical rule check commands: run the ERC, check it headless, open its
//! dialog and turn live ERC on or off.

use super::{CommandFlags, CommandGroup, CommandMetadata, DocumentKind, Enablement, operands};
use signex_i18n_ids::command_ids;

pub(super) const ERC: &[CommandMetadata] = &[
    CommandMetadata {
        id: "run_erc",
        category: "validation",
        label: command_ids::CMD_RUN_ERC,
        menu_label: Some(command_ids::CMD_MENU_RUN_ERC),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::RUNS_HEADLESS,
        // #4008: Run ERC from the sheet `document` names, in view or not;
        // the sheet in view when left out.
        operands: operands::OPTIONAL_DOCUMENT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "check_erc",
        category: "validation",
        label: command_ids::CMD_CHECK_ERC,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::CHECK_ERC,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "open_erc_dialog",
        category: "validation",
        label: command_ids::CMD_OPEN_ERC_DIALOG,
        menu_label: Some(command_ids::CMD_MENU_OPEN_ERC_DIALOG),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::GUI_ONLY,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // Live ERC (#1288, Caner 2026-11-25): on by default; this turns the
    // preference off and on. `enabled` sets it; without it the command flips it.
    CommandMetadata {
        id: "toggle_live_erc",
        category: "validation",
        label: command_ids::CMD_TOGGLE_LIVE_ERC,
        menu_label: Some(command_ids::CMD_MENU_TOGGLE_LIVE_ERC),
        group: CommandGroup::General,
        enable: Enablement::Always,
        // Writes only the person's preferences (#3686).
        flags: CommandFlags::WRITES_USER_CONFIG,
        operands: operands::TOGGLE_LIVE_ERC,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // A dot on every pin end of the sheet that lies inside a wire with none
    // (2026-11-18); opening a sheet only reports such contacts. A CLI or an
    // agent's edit list names the sheet with `document`.
    CommandMetadata {
        id: "repair_pin_junctions",
        category: "validation",
        label: command_ids::CMD_REPAIR_PIN_JUNCTIONS,
        menu_label: Some(command_ids::CMD_MENU_REPAIR_PIN_JUNCTIONS),
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: operands::OPTIONAL_DOCUMENT,
        ..CommandMetadata::DEFAULT
    },
];
