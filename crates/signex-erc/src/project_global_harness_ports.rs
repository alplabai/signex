//! Global harness ports across the project (#4374).
//!
//! A Global harness port joins every same-named Global port of the project,
//! leaf by leaf (`signex_net`; `docs/NET_NAMING.md`, "Net scope (fixed)"), on
//! other sheets and in other placements of its own. Three findings need the
//! whole project: an entry one port's harness has and its peers' lack
//! (`harness_entry_mismatch`), two harness types under one name
//! (`harness_type_conflict`) and, for one release, the ports that are now
//! joined (`harness_port_joined`). A port with nothing to join is found per
//! sheet (`rules::harness_port_unjoined`). A sheet checked alone has no peer,
//! so only the project run reports these. Which harnesses a port meets comes
//! from `signex_net::global_harness_peer_paths`, the netlist's own joins.
//! Texts: `docs/ERC_RULES.md`.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use signex_net::{HarnessBundle, HarnessLeaf, ProjectGraph, SheetKey, harness_bundles};
use signex_types::schematic::{LabelType, Point, SchematicSheet, SelectedKind};
use uuid::Uuid;

use crate::diagnostic::Diagnostic;
use crate::project_local_labels::silenced;
use crate::rules::{FarSide, compare_with_far};
use crate::{RuleKind, Violation, sel};

/// One Global harness port that joins something: its harness has a
/// connector or a typed sheet entry.
struct PortAt<'g> {
    key: &'g SheetKey,
    sheet: &'g SchematicSheet,
    bundle: HarnessBundle,
    name: String,
    label: Uuid,
    at: Point,
    /// How many times the project places the sheet.
    placements: usize,
}

/// Every Global harness finding of `graph`, each with the key of the sheet it
/// is filed under.
pub fn project_global_harness_ports(graph: &ProjectGraph) -> Vec<(SheetKey, Violation)> {
    let ports = global_ports(graph);
    if ports.is_empty() {
        return Vec::new();
    }
    let mut by_name: BTreeMap<&str, Vec<&PortAt<'_>>> = BTreeMap::new();
    for port in &ports {
        by_name.entry(port.name.as_str()).or_default().push(port);
    }
    // What each port meets, as the netlist joins it (carries included).
    let reach = signex_net::global_harness_peer_paths(graph);
    let mut out = Vec::new();
    for (name, group) in by_name {
        // One port, placed once, has no peer.
        let total: usize = group.iter().map(|p| p.placements).sum();
        if total < 2 {
            continue;
        }
        joined(name, total, &group, &mut out);
        type_conflicts(name, &group, &mut out);
        peer_mismatches(name, &group, &reach, &mut out);
    }
    out
}

/// The Global harness ports of the sheets the project places, once per port
/// and bundle, with the Compile Masks of their sheet applied.
fn global_ports<'g>(graph: &ProjectGraph<'g>) -> Vec<PortAt<'g>> {
    let mut placements: BTreeMap<SheetKey, usize> = BTreeMap::new();
    for occurrence in signex_net::project_occurrences(graph) {
        *placements.entry(occurrence.key).or_default() += 1;
    }
    let mut out = Vec::new();
    for (key, &count) in &placements {
        let Some((key, sheet)) = graph.sheets.get_key_value(key) else {
            continue;
        };
        if sheet.harness.connectors.is_empty() && sheet.harness.wires.is_empty() {
            continue;
        }
        let masked = signex_net::compile_masked(sheet);
        for bundle in harness_bundles(&masked) {
            if bundle.connectors.is_empty() && bundle.sheet_entries.is_empty() {
                continue;
            }
            let mut named: HashSet<&str> = HashSet::new();
            for port in bundle
                .ports
                .iter()
                .filter(|p| p.label_type == LabelType::Global)
            {
                let Some(label) = sheet.labels.iter().find(|l| l.uuid == port.label) else {
                    continue;
                };
                if !named.insert(port.name.as_str()) {
                    continue;
                }
                out.push(PortAt {
                    key,
                    sheet,
                    bundle: bundle.clone(),
                    name: port.name.clone(),
                    label: label.uuid,
                    at: label.position,
                    placements: count,
                });
            }
        }
    }
    out
}

/// File `finding` under the sheet of `port`, unless a No-ERC directive or a
/// Blanket silences it there.
fn file(out: &mut Vec<(SheetKey, Violation)>, port: &PortAt<'_>, finding: Diagnostic) {
    if silenced(port.sheet, finding.location, finding.rule_id.as_str()) {
        return;
    }
    out.push((port.key.clone(), Violation::from(finding)));
}

/// The one-release list: each port of a name that `total` ports and
/// placements share is joined with the others.
fn joined(name: &str, total: usize, group: &[&PortAt<'_>], out: &mut Vec<(SheetKey, Violation)>) {
    let sheets: BTreeSet<String> = group.iter().map(|p| format!("'{}'", p.key)).collect();
    let places = sheets.into_iter().collect::<Vec<_>>().join(", ");
    let others = total - 1;
    let plural = if others == 1 { "" } else { "s" };
    for port in group {
        let message = format!(
            "Global harness port {name} is joined by name with {others} other Global harness port{plural}, on {places}"
        );
        let finding = Diagnostic::new(RuleKind::HarnessPortJoined, message, port.at)
            .with_primary(sel(port.label, SelectedKind::Label));
        file(out, port, finding);
    }
}

/// Ports of one name whose harnesses are of two or more types. A port whose
/// own harness mixes types is already named by the sheet's own finding.
fn type_conflicts(name: &str, group: &[&PortAt<'_>], out: &mut Vec<(SheetKey, Violation)>) {
    let types: BTreeSet<&str> = group
        .iter()
        .flat_map(|p| p.bundle.types.iter().map(String::as_str))
        .collect();
    if types.len() < 2 {
        return;
    }
    let listed = types.into_iter().collect::<Vec<_>>().join(" and ");
    for port in group.iter().filter(|p| p.bundle.types.len() < 2) {
        let message = format!("Global harness port {name} joins harnesses of types {listed}");
        let finding = Diagnostic::new(RuleKind::HarnessTypeConflict, message, port.at)
            .with_primary(sel(port.label, SelectedKind::Label));
        file(out, port, finding);
    }
}

/// Each connector of a port's harness against the leaves its name meets
/// (`reach`, from `signex_net`): what only one side carries is named on this
/// side's connector, as for a harness that leaves through a sheet entry. A
/// peer that only passes the harness on counts with the harnesses it leads
/// to.
fn peer_mismatches(
    name: &str,
    group: &[&PortAt<'_>],
    reach: &BTreeMap<(SheetKey, Uuid), BTreeSet<String>>,
    out: &mut Vec<(SheetKey, Violation)>,
) {
    let mut done: HashSet<(&SheetKey, &[Uuid])> = HashSet::new();
    for port in group {
        if !done.insert((port.key, port.bundle.connectors.as_slice())) {
            continue;
        }
        let far: Vec<HarnessLeaf> = (reach.get(&(port.key.clone(), port.label)).into_iter())
            .flatten()
            .map(String::as_str)
            .map(far_leaf)
            .collect();
        if far.is_empty() {
            continue;
        }
        for id in &port.bundle.connectors {
            let Some(connector) = port.sheet.harness.connector(*id) else {
                continue;
            };
            let near: Vec<&HarnessLeaf> = (port.bundle.leaves.iter())
                .filter(|leaf| leaf.connector == connector.uuid)
                .collect();
            let mut found = Vec::new();
            compare_with_far(connector, &near, &far, FarSide::Peers { name }, &mut found);
            for finding in found {
                file(out, port, finding);
            }
        }
    }
}

/// A far leaf as `compare_with_far` reads it: only its path counts, so it
/// names no connector or entry.
fn far_leaf(dotted: &str) -> HarnessLeaf {
    HarnessLeaf {
        connector: Uuid::nil(),
        entry: Uuid::nil(),
        path: dotted.split('.').map(str::to_string).collect(),
    }
}
