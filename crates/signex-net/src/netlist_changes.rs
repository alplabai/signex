//! What one edit did to a sheet's nets (#4074): the nets it joined, split or
//! renamed, read from the netlist before and after it. A net is known by its
//! component pins, as the PCB sync matches nets (#402), so a net keeps its
//! identity when the geometry around it moves. Names are the netlist's own,
//! auto names (`N$3`) included. Rules: `docs/PROVENANCE.md`, "Net changes".

use std::collections::{BTreeMap, BTreeSet, HashMap};

use signex_types::net::{Netlist, Terminal};
use signex_types::schematic::{InstancePath, SchematicSheet};
use uuid::Uuid;

use crate::{build_netlist, is_auto_name};

/// Nets that were apart before the edit and are one after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinedNets {
    /// The name of the one net they are now.
    pub into: String,
    /// The nets' names before the edit, in netlist order.
    pub from: Vec<String>,
}

/// A net whose pins are on two or more nets after the edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitNet {
    /// The net's name before the edit.
    pub from: String,
    /// The nets its pins are on now, in netlist order.
    pub into: Vec<String>,
}

/// A net that kept its pins together and changed its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedNet {
    pub from: String,
    pub to: String,
}

/// The nets an edit joined, split and renamed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetlistChanges {
    pub joined: Vec<JoinedNets>,
    pub split: Vec<SplitNet>,
    pub renamed: Vec<RenamedNet>,
}

impl NetlistChanges {
    /// Whether the edit changed no net.
    pub fn is_empty(&self) -> bool {
        self.joined.is_empty() && self.split.is_empty() && self.renamed.is_empty()
    }
}

/// One component pin: its part, its pin and the sheet placement it is on.
type PinKey<'a> = (Uuid, &'a str, &'a InstancePath);

fn pin_key(terminal: &Terminal) -> PinKey<'_> {
    (terminal.symbol, terminal.pin.as_str(), &terminal.occurrence)
}

/// The nets the edit that turned `before` into `after` joined, split and
/// renamed, each net by its component pins. A pin added or removed by the
/// edit counts on neither side. A net whose auto name only moved (`N$3` to
/// `N$4`, the numbering following the geometry) is no rename.
pub fn netlist_changes(before: &Netlist, after: &Netlist) -> NetlistChanges {
    let mut was: HashMap<PinKey<'_>, usize> = HashMap::new();
    for (index, net) in before.nets.iter().enumerate() {
        was.extend(net.terminals.iter().map(|t| (pin_key(t), index)));
    }
    // For each net after, the nets before its pins were on; for each net
    // before, the nets after its pins are on.
    let mut sources: Vec<BTreeSet<usize>> = Vec::with_capacity(after.nets.len());
    let mut targets: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (index, net) in after.nets.iter().enumerate() {
        let from: BTreeSet<usize> = (net.terminals.iter())
            .filter_map(|t| was.get(&pin_key(t)).copied())
            .collect();
        for &old in &from {
            targets.entry(old).or_default().insert(index);
        }
        sources.push(from);
    }
    let name_before = |i: usize| before.nets[i].name.clone();
    let name_after = |i: usize| after.nets[i].name.clone();
    let mut out = NetlistChanges::default();
    for (index, from) in sources.iter().enumerate() {
        if from.len() > 1 {
            out.joined.push(JoinedNets {
                into: name_after(index),
                from: from.iter().map(|&i| name_before(i)).collect(),
            });
            continue;
        }
        let Some(&old) = from.first() else {
            continue;
        };
        let kept_together = targets.get(&old).is_some_and(|into| into.len() == 1);
        let (was_named, now_named) = (name_before(old), name_after(index));
        let renumbered = is_auto_name(&was_named) && is_auto_name(&now_named);
        if kept_together && was_named != now_named && !renumbered {
            out.renamed.push(RenamedNet {
                from: was_named,
                to: now_named,
            });
        }
    }
    out.split = (targets.into_iter())
        .filter(|(_, into)| into.len() > 1)
        .map(|(old, into)| SplitNet {
            from: name_before(old),
            into: into.into_iter().map(name_after).collect(),
        })
        .collect();
    out
}

/// [`netlist_changes`] of two versions of one sheet. Two netlist builds: run
/// it when the changes are asked for, not on each edit.
pub fn sheet_net_changes(before: &SchematicSheet, after: &SchematicSheet) -> NetlistChanges {
    netlist_changes(&build_netlist(before), &build_netlist(after))
}

#[cfg(test)]
#[path = "netlist_changes_tests.rs"]
mod tests;
