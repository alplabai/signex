//! Rules: NetPolicyDirect, NetPolicyLabel, NetPolicyPower and NetPolicyPort
//! (#3666), project-wide. A net's drawing policy is the project's
//! (`rules.layout.net_policies`, read through `LayoutRules::policy_for`:
//! the net's own, else its class's, else the default); a net with the
//! default `none` is not checked, so a project without policies has no
//! finding. The nets are the stitched project netlist's, read through its
//! member index (`signex_net::build_project_netlist_indexed_named`), so a
//! net is followed through the hierarchy as the export follows it; this
//! pass only reads it.
//!
//! A net is looked up by its exported name, then by every name a member
//! gives it (labels, power ports, sheet pins), so a child net is found by
//! its port name. Each finding is filed under the sheet it is on, once per
//! sheet however many times that sheet is placed. A finding a No-ERC
//! directive, a Compile Mask or a Blanket excluding the rule silences there
//! is dropped, as the per-sheet run drops it.

use std::collections::{BTreeSet, HashMap, HashSet};

use signex_net::{NetMemberKind, NetMembers, ProjectGraph, SheetKey};
use signex_types::net::NetId;
use signex_types::net_class::{NetClass, first_matching_class};
use signex_types::project::{ChannelNaming, NetPolicies, NetPolicy};
use signex_types::schematic::net_label_name;
use uuid::Uuid;

use crate::context::no_erc_directive_at;
use crate::diagnostic::Diagnostic;
use crate::engine::directives_suppress;
use crate::{RuleKind, Violation};

mod checks;
mod trees;

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;

/// Every net policy finding of `graph`, with the key of the sheet each is
/// filed under. `classes` is the project's net-class table.
pub fn project_net_policies(
    graph: &ProjectGraph,
    naming: &ChannelNaming,
    policies: &NetPolicies,
    classes: &[NetClass],
) -> Vec<(SheetKey, Violation)> {
    if !sets_a_policy(policies) || graph.roots.is_empty() {
        return Vec::new();
    }
    let (project, index) = signex_net::build_project_netlist_indexed_named(graph, naming);
    let class_of: HashMap<NetId, &str> = (project.netlist.nets.iter())
        .filter_map(|n| n.class.as_ref().map(|c| (n.id, c.0.as_str())))
        .collect();
    let mut trees = trees::ProjectTrees::new(graph.sheets);
    let mut found = Findings::default();
    for i in 0..index.net_count() {
        let Some(net) = index.net(i) else {
            continue;
        };
        let names = names_of(net);
        let name = names.first().copied().unwrap_or_default();
        match policy_of(net, &names, &class_of, policies, classes) {
            NetPolicy::None => {}
            NetPolicy::Direct => checks::direct(net, name, &mut trees, &mut found),
            NetPolicy::Label => {
                checks::per_pin(RuleKind::NetPolicyLabel, net, name, &mut trees, &mut found)
            }
            NetPolicy::Power => {
                checks::per_pin(RuleKind::NetPolicyPower, net, name, &mut trees, &mut found)
            }
            NetPolicy::Port => checks::port(net, name, &mut found),
        }
    }
    (found.list.into_iter())
        .filter(|(key, d)| !is_silenced(graph, key, d))
        .map(|(key, d)| (key, Violation::from(d)))
        .collect()
}

/// Whether any net can have a policy other than `none`.
fn sets_a_policy(policies: &NetPolicies) -> bool {
    let set = |p: &NetPolicy| !p.is_unchecked();
    set(&policies.default) || policies.classes.values().any(set) || policies.nets.values().any(set)
}

/// The net's exported name, then every other name its members give it,
/// sorted. The first is the name a finding says. A blank member text names
/// nothing (`net_label_name`, #3676); a name is looked up trimmed.
fn names_of(net: &NetMembers) -> Vec<&str> {
    let mut others: BTreeSet<&str> = (net.members.iter())
        .filter(|m| {
            matches!(
                m.kind,
                NetMemberKind::Label(_) | NetMemberKind::PowerPort | NetMemberKind::SheetPin { .. }
            )
        })
        .filter_map(|m| net_label_name(&m.text).map(str::trim))
        .collect();
    let exported = net.name.trim();
    others.remove(exported);
    let mut names: Vec<&str> = Vec::with_capacity(others.len() + 1);
    if !exported.is_empty() {
        names.push(exported);
    }
    names.extend(others);
    names
}

/// The policy of `net`: the first of its names with an entry of its own,
/// else its class's (the class the netlist gives it, else the first class
/// of the project's table holding one of its names), else the default.
fn policy_of(
    net: &NetMembers,
    names: &[&str],
    class_of: &HashMap<NetId, &str>,
    policies: &NetPolicies,
    classes: &[NetClass],
) -> NetPolicy {
    let own = (names.iter())
        .find(|n| policies.nets.contains_key(**n))
        .or(names.first())
        .copied()
        .unwrap_or_default();
    let class = (net.net.and_then(|id| class_of.get(&id).copied())).or_else(|| {
        (names.iter()).find_map(|n| first_matching_class(classes, n).map(|c| c.name.as_str()))
    });
    policies.policy_for(own, class)
}

/// The findings so far, each once per sheet: a sheet placed twice gives the
/// same finding on the same object twice.
#[derive(Default)]
struct Findings {
    list: Vec<(SheetKey, Diagnostic)>,
    seen: HashSet<(SheetKey, RuleKind, Option<Uuid>, Option<String>)>,
}

impl Findings {
    fn push(&mut self, sheet: &SheetKey, d: Diagnostic) {
        let anchor = d.anchor_pin.clone().or_else(|| d.tag.clone());
        let key = (
            sheet.clone(),
            d.rule_kind,
            d.primary.map(|p| p.uuid),
            anchor,
        );
        if self.seen.insert(key) {
            self.list.push((sheet.clone(), d));
        }
    }
}

/// Whether a No-ERC directive at the finding, a Compile Mask over it or a
/// Blanket excluding its rule silences it on its sheet.
fn is_silenced(graph: &ProjectGraph, key: &SheetKey, d: &Diagnostic) -> bool {
    let Some(sheet) = graph.sheets.get(key) else {
        return false;
    };
    let rule = d.rule_id.as_str();
    let no_erc = no_erc_directive_at(
        (sheet.no_erc_directives.iter()).map(|n| (&n.position, n.rules.as_slice())),
        &d.location,
        rule,
    );
    no_erc || directives_suppress(&sheet.directives, d.location, rule)
}
