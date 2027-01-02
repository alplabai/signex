//! Query and edit-batch commands: read a document, its pins and its
//! objects without a window, and apply a batch of edits.

use super::{CommandFlags, CommandGroup, CommandMetadata, Enablement, operands};
use signex_i18n_ids::command_ids;

pub(super) const QUERY: &[CommandMetadata] = &[
    // #1988: the BOM lines of a sheet's project, with a template's columns
    // (computed ones included), as JSON. No menu row: the dialog is File ▸
    // Export ▸ Export BOM…. A query that writes no file: the `file` category
    // of the other queries, so the CLI grants it as a read.
    CommandMetadata {
        id: "bom_lines",
        category: "file",
        label: command_ids::CMD_BOM_LINES,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::BOM_LINES,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #2326: how a command is called and what it answers, as JSON schemas.
    CommandMetadata {
        id: "describe",
        category: "file",
        label: command_ids::CMD_DESCRIBE,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::DESCRIBE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "document_info",
        path_keys: super::path_keys::DOCUMENT_INFO,
        category: "file",
        label: command_ids::CMD_DOCUMENT_INFO,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::DOCUMENT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "list_documents",
        path_keys: super::path_keys::DOCUMENT_LIST,
        category: "file",
        label: command_ids::CMD_LIST_DOCUMENTS,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::DOCUMENT_FILTERS,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "read_document",
        path_keys: super::path_keys::READ_DOCUMENT,
        category: "file",
        label: command_ids::CMD_READ_DOCUMENT,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::READ_DOCUMENT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #3075: a sheet or a board drawn to a PNG carried in the answer; it
    // changes no document and answers with the image, the document drawn
    // (judged by the CLI's scrub, #3516) and the view bounds.
    CommandMetadata {
        id: "render_view",
        path_keys: super::path_keys::ANSWERED_DOCUMENT,
        category: "view",
        label: command_ids::CMD_RENDER_VIEW,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::RENDER_VIEW,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "query_pins",
        category: "file",
        label: command_ids::CMD_QUERY_PINS,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::QUERY_PINS,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #1273: each Global label of a sheet with the pages and zones its net
    // continues on, as the canvas and the PDF print them.
    CommandMetadata {
        id: "query_cross_references",
        category: "file",
        label: command_ids::CMD_QUERY_CROSS_REFERENCES,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::DOCUMENT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #1313: the project's power tree and the budget per sheet; changes
    // nothing.
    CommandMetadata {
        id: "query_power_tree",
        category: "design",
        label: command_ids::CMD_QUERY_POWER_TREE,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::QUERY_POWER_TREE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #1277: the net ties of a sheet, with the nets each joins, or of a
    // board, with the nets each tie footprint's pads bridge.
    CommandMetadata {
        id: "query_net_ties",
        category: "file",
        label: command_ids::CMD_QUERY_NET_TIES,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::DOCUMENT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #3067: who made each applied undo step of a document.
    CommandMetadata {
        id: "query_provenance",
        path_keys: super::path_keys::ANSWERED_DOCUMENT,
        category: "file",
        label: command_ids::CMD_QUERY_PROVENANCE,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::QUERY_PROVENANCE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #4147: whether a document is editable here and, if not, what holds
    // it. Changes nothing.
    CommandMetadata {
        id: "query_document_holders",
        category: "file",
        label: command_ids::CMD_QUERY_DOCUMENT_HOLDERS,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::DOCUMENT,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // #2944: the rows of an open library as the app holds them; reads no
    // file and reaches no library server, so it does not need the network.
    CommandMetadata {
        id: "query_library",
        category: "library",
        label: command_ids::CMD_QUERY_LIBRARY,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::QUERY_LIBRARY,
        path_keys: super::path_keys::LIBRARY_ROWS,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "resolve",
        path_keys: super::path_keys::RESOLVE,
        category: "file",
        label: command_ids::CMD_RESOLVE,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::RESOLVE,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    // Mockup row 198: the review records of the project's Design Notebook,
    // cited by typed id.
    CommandMetadata {
        id: "list_annotations",
        category: "design",
        label: command_ids::CMD_LIST_ANNOTATIONS,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::LIST_ANNOTATIONS,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "apply_edits",
        path_keys: super::path_keys::SHEETS,
        category: "edit",
        label: command_ids::CMD_APPLY_EDITS,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::MUTATES,
        operands: operands::APPLY_EDITS,
        write_footprint: Some(crate::write_footprint::WriteFootprint::WholeProject),
        ..CommandMetadata::DEFAULT
    },
    // A read: the document, its history and its revision stay as they are.
    CommandMetadata {
        id: "preview_edits",
        category: "edit",
        label: command_ids::CMD_PREVIEW_EDITS,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::PREVIEW_EDITS,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "clear_preview",
        category: "edit",
        label: command_ids::CMD_CLEAR_PREVIEW,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: operands::CLEAR_PREVIEW,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
];
