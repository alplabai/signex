//! Rule: LocalLabelMissesGlobalNet, project-wide (#4051).
//!
//! A local net label joins the same-name power ports, power labels and Ports
//! of its own sheet only (#4046). A local `GND` on a sheet with none of them
//! is its sheet's own net, even when another sheet has a `GND` power port,
//! and the user is told so. Whether the label reaches that net another way
//! (a sheet entry, for example) is read from the stitched project netlist
//! (`signex_net::build_project_netlist_indexed`), never from the names. Rule
//! text: `docs/ERC_RULES.md`, "Labels".
//!
//! Each finding is filed under the label's own sheet, once per sheet and
//! name however many labels or placements of the sheet miss the net. A sheet checked on its own has
//! no other sheet, so only the project run reports the rule.

use std::collections::{BTreeSet, HashMap, HashSet};

use signex_net::{NetMember, NetMemberKind, ProjectGraph, SheetKey};
use signex_types::schematic::{LabelType, Point, SchematicSheet, SelectedKind, net_join_key};

use crate::context::no_erc_directive_at;
use crate::diagnostic::Diagnostic;
use crate::{RuleId, RuleKind, Violation, sel};

/// Every local label of `graph` that misses the same-name global net, with
/// the key of the sheet it is filed under.
pub fn project_local_labels_off_global_nets(graph: &ProjectGraph) -> Vec<(SheetKey, Violation)> {
    let candidates = candidate_names(graph.sheets);
    if candidates.is_empty() {
        return Vec::new();
    }
    let (_, index) = signex_net::build_project_netlist_indexed(graph);
    let nets: Vec<&[NetMember]> = (0..index.net_count())
        .filter_map(|i| index.net(i).map(|n| n.members.as_slice()))
        .collect();
    let carriers = carriers_by_name(&nets, &candidates);
    let rule = RuleId::builtin(RuleKind::LocalLabelMissesGlobalNet);
    // All local labels of one name on a sheet are one net there (#4046), in
    // every placement of the sheet: one finding, on the first of them.
    let mut seen: HashSet<(&SheetKey, &str)> = HashSet::new();
    let mut out = Vec::new();
    for (net, &members) in nets.iter().enumerate() {
        for label in members
            .iter()
            .filter(|m| m.kind == NetMemberKind::Label(LabelType::Net))
        {
            let Some(name) = net_join_key(&label.text) else {
                continue;
            };
            let Some(carrier) = carriers.get(name) else {
                continue;
            };
            // The label's net is the named net: it reaches it some other way.
            if carrier.nets.contains(&net) {
                continue;
            }
            let Some(sheet) = graph.sheets.get(&label.sheet) else {
                continue;
            };
            if carries(sheet, name) {
                continue;
            }
            let elsewhere: Vec<&SheetKey> = (carrier.sheets.iter())
                .copied()
                .filter(|s| **s != label.sheet)
                .collect();
            // A silenced label leaves the finding to the next label of the name.
            if elsewhere.is_empty()
                || seen.contains(&(&label.sheet, name))
                || silenced(sheet, label.at, rule.as_str())
            {
                continue;
            }
            seen.insert((&label.sheet, name));
            out.push((
                label.sheet.clone(),
                Violation::from(finding(label, name, &elsewhere)),
            ));
        }
    }
    out
}

/// Where one global name is carried: the nets and the sheets of its power
/// ports, power labels and Ports.
#[derive(Default)]
struct Carrier<'a> {
    nets: HashSet<usize>,
    sheets: BTreeSet<&'a SheetKey>,
}

/// A member that carries its name across sheets: a power port, a power
/// label or a Port (global label).
fn is_carrier(member: &NetMember) -> bool {
    member.names_power_net() || member.kind == NetMemberKind::Label(LabelType::Global)
}

fn carriers_by_name<'a>(
    nets: &[&'a [NetMember]],
    candidates: &HashSet<&str>,
) -> HashMap<&'a str, Carrier<'a>> {
    let mut out: HashMap<&'a str, Carrier<'a>> = HashMap::new();
    for (net, &members) in nets.iter().enumerate() {
        for member in members.iter().filter(|m| is_carrier(m)) {
            let Some(name) = net_join_key(&member.text) else {
                continue;
            };
            if !candidates.contains(name) {
                continue;
            }
            let carrier = out.entry(name).or_default();
            carrier.nets.insert(net);
            carrier.sheets.insert(&member.sheet);
        }
    }
    out
}

/// Whether `sheet` holds a power port, power label or Port named `name`: a
/// local label of that name joins it there (#4046).
fn carries(sheet: &SchematicSheet, name: &str) -> bool {
    carried_names(sheet).contains(name)
}

/// The names `sheet` carries as the netlist reads it: with its Compile Masks
/// applied, and only the power ports that name a net
/// (`signex_net::name_carrying_ports`: no flag, no blank value, no port
/// that only touches a port of another value).
fn carried_names(sheet: &SchematicSheet) -> HashSet<String> {
    let compiled = signex_net::compile_masked(sheet);
    let labels = (compiled.labels.iter())
        .filter(|l| matches!(l.label_type, LabelType::Global | LabelType::Power))
        .map(|l| l.text.as_str());
    let ports = signex_net::name_carrying_ports(&compiled);
    let names: HashSet<String> = (labels.chain(ports.into_iter().map(|(_, value)| value)))
        .filter_map(net_join_key)
        .map(str::to_string)
        .collect();
    names
}

/// The names worth the stitch: a local label's name that its own sheet does
/// not carry while another sheet does. Without one the rule has nothing to
/// find, so the project netlist is not built.
fn candidate_names(sheets: &HashMap<SheetKey, SchematicSheet>) -> HashSet<&str> {
    let carried: Vec<HashSet<String>> = sheets.values().map(carried_names).collect();
    let mut out = HashSet::new();
    for (at, sheet) in sheets.values().enumerate() {
        let local = (sheet.labels.iter())
            .filter(|l| l.label_type == LabelType::Net)
            .filter_map(|l| net_join_key(&l.text));
        for name in local {
            let elsewhere = (carried.iter().enumerate()).any(|(i, c)| i != at && c.contains(name));
            if !carried[at].contains(name) && elsewhere {
                out.insert(name);
            }
        }
    }
    out
}

/// Whether a No-ERC directive at `at`, a Compile Mask or a Blanket that
/// excludes the rule silences the finding there, as on a sheet's own run.
pub(crate) fn silenced(sheet: &SchematicSheet, at: Point, rule: &str) -> bool {
    let directives = (sheet.no_erc_directives.iter()).map(|d| (&d.position, d.rules.as_slice()));
    no_erc_directive_at(directives, &at, rule)
        || crate::engine::directives_suppress(&sheet.directives, at, rule)
}

fn finding(label: &NetMember, name: &str, elsewhere: &[&SheetKey]) -> Diagnostic {
    let sheets: Vec<String> = elsewhere.iter().map(|s| format!("'{s}'")).collect();
    Diagnostic::new(
        RuleKind::LocalLabelMissesGlobalNet,
        format!(
            "Net label '{name}' is local to its sheet, and this sheet has no '{name}' power port, power label or Port: it is a separate net from the '{name}' on {}. Add a '{name}' power port or Port on this sheet, or rename the label",
            sheets.join(", ")
        ),
        label.at,
    )
    .with_primary(sel(label.id, SelectedKind::Label))
}
