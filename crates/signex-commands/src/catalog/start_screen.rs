//! The Start screen project row actions (#2696, mockup row 3): Show in
//! Folder, Copy Path, Remove from Recent and Locate… on a recent or pinned
//! project, named by its `path` as the recent and pinned lists spell it.

use super::operands::{optional, required};
use super::{CommandFlags, CommandGroup, CommandMetadata, Enablement, Operand, OperandKind};
use signex_i18n_ids::command_ids;

/// A recent or pinned project, as the lists spell it.
const LISTED_PROJECT: &[Operand] = &[required("path", OperandKind::Path)];

/// Locate…: the listed project and the `.snxprj` it moved to. Without
/// `located`, a window asks for the file.
const LOCATE_PROJECT: &[Operand] = &[
    required("path", OperandKind::Path),
    optional("located", OperandKind::Path),
];

pub(super) const START_SCREEN: &[CommandMetadata] = &[
    CommandMetadata {
        id: "show_project_in_folder",
        category: "file",
        label: command_ids::CMD_SHOW_PROJECT_IN_FOLDER,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: LISTED_PROJECT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "copy_project_path",
        category: "file",
        label: command_ids::CMD_COPY_PROJECT_PATH,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: LISTED_PROJECT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "remove_recent_project",
        capability: Some(crate::capability::Capability::Save),
        category: "file",
        label: command_ids::CMD_REMOVE_RECENT_PROJECT,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: LISTED_PROJECT,
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "locate_project",
        capability: Some(crate::capability::Capability::Save),
        category: "file",
        label: command_ids::CMD_LOCATE_PROJECT,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: LOCATE_PROJECT,
        ..CommandMetadata::DEFAULT
    },
];
