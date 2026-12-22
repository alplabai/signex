//! Schematic connectivity → the authoritative [`Netlist`].
//!
//! One place derives electrical nets from a `SchematicSheet` (union-find
//! over wires + junctions, named by labels, terminated at component pins).
//! ERC, the net-flood UI, the ratsnest, PCB net assignment, and the netlist
//! exporter are all meant to read this instead of hand-rolling their own
//! union-find (ADR-0001 A3.1). The union-find primitive itself lives in
//! [`uf`], shared with `signex-erc`.
//!
//! [`Netlist`]: signex_types::net::Netlist

pub mod uf;

mod point_hash;
pub use point_hash::{PointMap, PointSet};

pub mod board;

mod parts;
pub use parts::{DesignPart, design_parts, design_parts_named};

pub mod cross_probe;

mod directives;
pub use directives::{
    BlanketCatch, BlanketNet, ClassAssignment, NetClassConflict, NetParametersOn, blanket_nets,
    class_assignments, directive_net_classes, fill_pattern_classes, net_class_conflicts,
    net_parameters,
};
pub use directives::{DiffPair, blanket_net_classes, compile_masked, diff_pairs, power_names};
mod project_classes;
pub use project_classes::{
    ProjectClassConflicts, ProjectNetClassConflict, SheetClassAssignment,
    project_net_class_conflicts,
};
mod diff_pair_classes;
pub use diff_pair_classes::{
    ClassMember, class_members, diff_pairs_with_classes, pair_count, pair_tag_nets,
    pairs_by_every_suffix,
};
mod net_parameters;
pub use net_parameters::{
    NetParamMembers, NetParameterRow, carried_names, is_user_named_net, names_net_globally,
    net_param_members, net_parameter_rows, sheet_net_members,
};
mod diff_pair_partners;
pub use diff_pair_partners::{
    ListedPair, LonePairMember, PairFoundBy, listed_pairs, lone_pair_members,
};

mod net_class;
pub use net_class::{
    assign_net_classes, element_class_styles, element_net_names, label_net_names, netlist_has_net,
    placement_class_styles, placement_label_nets, placement_net_names, wire_at_point,
};

mod build;
mod bus;
mod bus_ends;
pub use bus_ends::dangling_bus_ends;
mod bus_intent;
pub use bus_intent::{BusExtra, BusExtraKind, BusIntent, bus_intent, bus_reaches_other_sheets};
#[cfg(test)]
mod fixtures;
#[cfg(any(test, feature = "test-support"))]
pub mod join_cases;
mod join_rule;
#[cfg(test)]
mod label_port_join_tests;
pub use build::name_choice::unpadded_or;
pub use build::{
    ConnectedPoints, EndSpec, ExtraItem, ExtraKind, FloodElements, IntentNet, JoinedPort,
    NameChange, NetExtent, PinDetach, PlacementIntent, RunEnd, SegmentIndex, SheetConnectivity,
    SheetPinContacts, WireIntent, best_net_name_of, build_netlist, build_netlist_at,
    connected_net_items, connected_points, flood_net_elements, has_connection_anchor,
    is_connection_kind, is_power_flag, label_joins_by_name, logical_connectivity,
    name_carrying_ports, name_carrying_tips, net_extent_at, net_reaches_other_sheets, pin_detach,
    placement_contacts, placement_intent, point_on_segment, pt_key, wire_intent,
};
pub use build::{RenameRegroup, rename_regroup};
pub use bus::{BusAnalysis, BusGeometry, BusGroup, BusLabelName, EntryAttachment, analyse_buses};

mod incremental;
pub use incremental::{NetBase, NetDelta, point_is_occupied};

mod netlist_changes;
/// The nets one edit joined, split or renamed on a sheet (#4074).
pub use netlist_changes::{
    JoinedNets, NetlistChanges, RenamedNet, SplitNet, netlist_changes, sheet_net_changes,
};

mod signature;
pub use signature::{NetSignature, net_members, net_signatures, net_signatures_at};

mod project;
/// A project's sheet set and graph inputs, assembled from parsed sheets.
pub use project::assemble;
pub use project::{
    ChannelDesignators, EntryBuses, build_project_netlist_indexed_named,
    build_project_netlist_named, channel_uuid, multi_named_nets_named, naming_for_design,
    project_name_changes_as_written, project_name_changes_named,
};
pub use project::{
    ComponentPin, ComponentReport, HoverPin, MultiNamedNet, NetAnchor, NetHover, NetIndex,
    NetMember, NetMemberKind, NetMembers, NetNameSource, NumberingIssue, PagePlacement, PlacedPin,
    PlacedSymbol, ProjectGraph, ProjectNetChange, ProjectNetlist, ProjectRoot, SheetKey,
    SheetNumbering, SheetOccurrence, SheetPage, StitchIssue, UnconnectedPin, build_project_netlist,
    build_project_netlist_indexed, instance_entry_designators, is_auto_name, multi_named_nets,
    number_issues, parse_page_number, project_name_changes, project_occurrences, sheet_numbering,
    with_page_number,
};
pub use project::{CrossRefPartner, PortCrossRef};
/// The nets an edit joined or split, by their component pins.
pub use project::{NetJoin, NetRegroups, NetSplit, project_net_regroups};

mod compiled;
#[cfg(test)]
mod compiled_tests;

mod block_diagram;
#[cfg(test)]
mod block_diagram_tests;
pub use block_diagram::derive_block_diagram;
pub use compiled::{
    CompiledDesign, CompiledNet, CompiledPart, CompiledSheet, CompiledSheetNet, CompiledTarget,
    SheetTitle, compile_design,
};

mod miniature;
#[cfg(test)]
mod miniature_tests;
pub use miniature::{MiniatureText, SheetMiniature, sheet_miniature};

mod harness;
#[cfg(test)]
mod harness_fixture;
pub use harness::{
    HarnessBundle, HarnessLeaf, HarnessMismatch, HarnessPort, HarnessSheetEntry, harness_bundles,
    harness_mismatches, harness_segments_touch, on_harness,
};

mod names_in_use;
pub use names_in_use::sheet_net_names;

mod lane_link;
#[cfg(test)]
mod lane_link_tests;
pub use lane_link::{
    LaneHow, LaneLink, NetNames, lane_net_scope, lanes_on_net, link_lanes, project_lane_nets,
    sheet_lane_nets,
};

#[cfg(test)]
mod net_tie_tests;
pub mod power_tree;
