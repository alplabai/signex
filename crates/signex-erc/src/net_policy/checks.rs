//! The four net drawing policies (#3666), each judged on one stitched
//! project net, sheet occurrence by sheet occurrence. Readings and why:
//! `docs/ERC_RULES.md`, "Layout policy rules".

use std::collections::HashSet;

use signex_net::uf::Key;
use signex_net::{NetMember, NetMemberKind, NetMembers, SheetKey};
use signex_types::schematic::{InstancePath, LabelType, SelectedKind};

use super::Findings;
use super::trees::{ProjectTrees, SheetTrees};
use crate::diagnostic::Diagnostic;
use crate::{RuleKind, sel};

/// One sheet occurrence of a net and its members there, in walk order.
struct Occurrence<'a> {
    sheet: &'a SheetKey,
    path: &'a InstancePath,
    members: Vec<&'a NetMember>,
}

fn occurrences(net: &NetMembers) -> Vec<Occurrence<'_>> {
    let mut out: Vec<Occurrence<'_>> = Vec::new();
    for m in &net.members {
        match out
            .iter_mut()
            .find(|o| *o.sheet == m.sheet && *o.path == m.occurrence)
        {
            Some(o) => o.members.push(m),
            None => out.push(Occurrence {
                sheet: &m.sheet,
                path: &m.occurrence,
                members: vec![m],
            }),
        }
    }
    out
}

/// Direct: on each sheet the net's wires are one tree. A second tree is
/// joined only by a name; the finding sits on the second tree's first wire.
pub(super) fn direct(net: &NetMembers, name: &str, trees: &mut ProjectTrees, out: &mut Findings) {
    for occ in occurrences(net) {
        let Some(sheet) = trees.of(occ.sheet) else {
            continue;
        };
        let mut wires: Vec<(usize, Key, &NetMember)> = (occ.members.iter())
            .filter(|m| m.kind == NetMemberKind::Wire)
            .filter_map(|m| sheet.of_wire(m.id).map(|(root, i)| (i, root, *m)))
            .collect();
        wires.sort_by_key(|(i, ..)| *i);
        let mut roots: Vec<Key> = Vec::new();
        let mut second = None;
        for (_, root, wire) in wires {
            if !roots.contains(&root) {
                roots.push(root);
                if roots.len() == 2 {
                    second = Some(wire);
                }
            }
        }
        let Some(wire) = second else {
            continue;
        };
        let message = format!(
            "Net {name} is drawn as {} separate wire trees on sheet {}; its policy is Direct",
            roots.len(),
            occ.sheet
        );
        let d = Diagnostic::new(RuleKind::NetPolicyDirect, message, wire.at)
            .with_primary(sel(wire.id, SelectedKind::Wire))
            .tagged(name);
        out.push(occ.sheet, d);
    }
}

/// Label or Power: each pin of the net reaches it through a member of its
/// own wire tree (a label of the net or a power port for Label, a power
/// port for Power). A tree serves one pin, the first by designator; a pin
/// on a tree with no such member, or behind another pin on one, is a
/// finding at the pin.
pub(super) fn per_pin(
    kind: RuleKind,
    net: &NetMembers,
    name: &str,
    trees: &mut ProjectTrees,
    out: &mut Findings,
) {
    for occ in occurrences(net) {
        let Some(sheet) = trees.of(occ.sheet) else {
            continue;
        };
        let mut served = serving_trees(kind, &occ, sheet);
        let mut pins: Vec<(&str, &str, &NetMember)> = (occ.members.iter())
            .filter(|m| !sheet.is_power(m.id))
            .filter_map(|m| match &m.kind {
                NetMemberKind::Pin { reference, pin } => {
                    Some((reference.as_str(), pin.as_str(), *m))
                }
                _ => None,
            })
            .collect();
        pins.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
        for (reference, number, member) in pins {
            if served.remove(&sheet.of_tip(&member.at)) {
                continue;
            }
            let pin = format!("{reference}.{number}");
            let message = match kind {
                RuleKind::NetPolicyLabel => {
                    format!("Pin {pin} on net {name} has no {name} label; its policy is Label")
                }
                _ => format!(
                    "Net {name} reaches {pin} by a wire, not a power port; its policy is Power"
                ),
            };
            let d = Diagnostic::new(kind, message, member.at)
                .with_primary(sel(member.id, SelectedKind::Symbol))
                .at_pin_number(number);
            out.push(occ.sheet, d);
        }
    }
}

/// The trees of `occ` holding a member that serves a pin under `kind`.
fn serving_trees(kind: RuleKind, occ: &Occurrence<'_>, sheet: &mut SheetTrees) -> HashSet<Key> {
    let mut served = HashSet::new();
    for m in &occ.members {
        let root = match m.kind {
            NetMemberKind::PowerPort => sheet.of_tip(&m.at),
            NetMemberKind::Label(_) if kind == RuleKind::NetPolicyLabel => sheet.of_label(&m.at),
            _ => continue,
        };
        served.insert(root);
    }
    served
}

/// Port: the net reaches every sheet it is on from its first one through
/// sheet ports: a child's hierarchical label meeting a sheet pin of the
/// sheet that places it. A sheet reached otherwise (a global label, a power
/// port) is a finding there, on its first global label or power port.
pub(super) fn port(net: &NetMembers, name: &str, out: &mut Findings) {
    let occs = occurrences(net);
    if occs.len() < 2 {
        return;
    }
    let mut group: Vec<usize> = (0..occs.len()).collect();
    for (child, occ) in occs.iter().enumerate() {
        let has = |o: &Occurrence<'_>, wanted: fn(&NetMemberKind) -> bool| {
            o.members.iter().any(|m| wanted(&m.kind))
        };
        if !has(occ, |k| *k == NetMemberKind::Label(LabelType::Hierarchical)) {
            continue;
        }
        let Some(parent_path) = occ.path.parent() else {
            continue;
        };
        for (parent, p) in occs.iter().enumerate() {
            if *p.path == parent_path && has(p, |k| matches!(k, NetMemberKind::SheetPin { .. })) {
                join(&mut group, child, parent);
            }
        }
    }
    let home = find(&mut group, 0);
    for (i, occ) in occs.iter().enumerate().skip(1) {
        if find(&mut group, i) == home {
            continue;
        }
        let crossing = (occ.members.iter())
            .find(|m| {
                matches!(
                    m.kind,
                    NetMemberKind::Label(LabelType::Global) | NetMemberKind::PowerPort
                )
            })
            .unwrap_or(&occ.members[0]);
        let message = format!(
            "Net {name} crosses to sheet {} without a sheet port; its policy is Port",
            occ.sheet
        );
        let d = Diagnostic::new(RuleKind::NetPolicyPort, message, crossing.at)
            .with_primary(sel(crossing.id, crossing.selected_kind()))
            .tagged(name);
        out.push(occ.sheet, d);
    }
}

fn find(group: &mut [usize], i: usize) -> usize {
    let mut root = i;
    while group[root] != root {
        root = group[root];
    }
    group[i] = root;
    root
}

fn join(group: &mut [usize], a: usize, b: usize) {
    let (a, b) = (find(group, a), find(group, b));
    group[a.max(b)] = a.min(b);
}
