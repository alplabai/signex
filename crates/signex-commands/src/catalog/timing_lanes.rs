//! The timing lane commands (#3522): bind a lane of a sheet timing diagram
//! to a net, and the sheet's diagrams with each lane's net. Placing and
//! editing a diagram are `place_timing_diagram` and `set_timing_diagram`.

use super::operands::{optional, required};
use super::{
    CommandFlags, CommandGroup, CommandMetadata, DocumentKind, Enablement, Operand, OperandKind,
};
use signex_i18n_ids::command_ids;

/// `bind_timing_lane`: lane `lane` (its index, from 0, spacers counted) of
/// the diagram `id` bound to `net`, a net or a bus member's name; no
/// `net`, or an empty one, removes the binding. One undo step, as a pick
/// in Properties ▸ Lanes and nets.
pub const BIND_TIMING_LANE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    required("lane", OperandKind::Text),
    optional("net", OperandKind::Text),
];
/// `query_timing_diagrams`: the diagrams of the named sheet.
pub const QUERY_TIMING_DIAGRAMS: &[Operand] = &[required("document", OperandKind::Document)];

pub(super) const TIMING_LANES: &[CommandMetadata] = &[
    CommandMetadata {
        id: "bind_timing_lane",
        category: "edit",
        label: command_ids::CMD_BIND_TIMING_LANE,
        menu_label: None,
        group: CommandGroup::Schematic,
        enable: Enablement::RequiresDocument(DocumentKind::Schematic),
        flags: CommandFlags::MUTATES,
        operands: BIND_TIMING_LANE,
        write_footprint: Some(crate::write_footprint::WriteFootprint::NamedDocument),
        ..CommandMetadata::DEFAULT
    },
    CommandMetadata {
        id: "query_timing_diagrams",
        category: "file",
        label: command_ids::CMD_QUERY_TIMING_DIAGRAMS,
        menu_label: None,
        group: CommandGroup::General,
        enable: Enablement::Always,
        flags: CommandFlags::NONE,
        operands: QUERY_TIMING_DIAGRAMS,
        capability: Some(crate::capability::Capability::Read),
        ..CommandMetadata::DEFAULT
    },
];
