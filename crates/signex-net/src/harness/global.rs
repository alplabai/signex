//! Global harness ports join by name (#4374): the one rule behind both
//! levels. Within a sheet, [`join_global_ports`] joins the same-path leaf
//! entries of every Global port of one name, as the sheet's own derive and
//! the incremental one read it (`entry_joins`). Across sheets and placements,
//! [`join_global_names`] puts each Global port name in the stitcher's carry
//! chains. Rule text: `docs/SIGNAL_HARNESSES.md`, "Connectivity".

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use signex_types::schematic::LabelType;
use uuid::Uuid;

use super::chains::{CarryId, Side, carry_chains};
use super::{SheetHarnessNets, Topology, by_path, port_labels};
use crate::build::pt_key;
use crate::uf::{Key, find, union};

impl Topology<'_> {
    /// The name and bundle of each Global harness port: a Global label on a
    /// harness wire with a name, in the bundle the wire is part of.
    fn global_port_classes(&mut self) -> Vec<(String, Key)> {
        let sheet = self.sheet;
        let mut out = Vec::new();
        for label in port_labels(sheet).filter(|l| l.label_type == LabelType::Global) {
            if !self.index.contains(pt_key(&label.position)) {
                continue;
            }
            let (Some(name), Some(class)) = (label.port_name(), self.class_at(label.position))
            else {
                continue;
            };
            out.push((name.to_string(), class));
        }
        out
    }
}

/// Join, in `joins` (entry point to the point it is joined to), the leaf
/// entries of one path across every Global port of one name on the sheet.
/// A bundle with no connector has no leaves, so its port joins nothing.
pub(super) fn join_global_ports(topo: &mut Topology<'_>, joins: &mut HashMap<Key, Key>) {
    let mut sets: BTreeMap<(String, String), Vec<Key>> = BTreeMap::new();
    for (name, class) in topo.global_port_classes() {
        for (path, keys) in by_path(topo.leaves(class, &mut HashSet::new())) {
            sets.entry((name.clone(), path)).or_default().extend(keys);
        }
    }
    for keys in sets.into_values() {
        let Some((&first, rest)) = keys.split_first() else {
            continue;
        };
        find(joins, first);
        for &k in rest {
            union(joins, first, k);
        }
    }
}

/// The occurrence of the chain nodes that stand for a Global port name, not
/// for a carry: no real occurrence has this index.
const NAME_NODE: usize = usize::MAX;

/// Put each Global harness port name of the `occurrences` in the chains: a
/// carry holding the Global port `N` joins the chain of `N`, and a port with
/// leaves attaches them to it. Names compare as the ports hold them, already
/// by join key. A port with no connector and no typed entry is neither a
/// carry nor has leaves, so it never gets here.
pub(super) fn join_global_names<'a>(
    chains: &mut HashMap<CarryId, CarryId>,
    sides: &mut Vec<(CarryId, Side<'a>)>,
    occurrences: usize,
    harness_of: &impl Fn(usize) -> &'a SheetHarnessNets,
) {
    let mut names: BTreeMap<&'a str, usize> = BTreeMap::new();
    for occ in 0..occurrences {
        let nets = harness_of(occ);
        for (index, carry) in nets.carries.iter().enumerate() {
            for name in &carry.global_ports {
                let next = names.len();
                let node = *names.entry(name.as_str()).or_insert(next);
                union(chains, (occ, index), (NAME_NODE, node));
            }
        }
        for end in &nets.global_ports {
            let next = names.len();
            let node = *names.entry(end.name.as_str()).or_insert(next);
            sides.push(((NAME_NODE, node), (occ, end)));
        }
    }
}

/// The leaf paths, as entry names, each Global harness port meets by its
/// name, keyed by the port's `(place_of(occurrence), label)`: the leaves of
/// every other side of its name's chain ([`carry_chains`]), so a peer
/// reached through sheets that only pass the harness on counts as one
/// reached directly. A side of the port's own bundle, in any occurrence of
/// the same place, is not a peer.
pub(crate) fn global_peer_paths<'a, P: Ord + Clone>(
    edges: &[(usize, usize, usize)],
    occurrences: usize,
    harness_of: &impl Fn(usize) -> &'a SheetHarnessNets,
    place_of: impl Fn(usize) -> P,
) -> BTreeMap<(P, Uuid), BTreeSet<Vec<String>>> {
    let mut out: BTreeMap<(P, Uuid), BTreeSet<Vec<String>>> = BTreeMap::new();
    for sides in carry_chains(edges, occurrences, harness_of).into_values() {
        for &((attached, _), (occ, end)) in &sides {
            // Only `join_global_names` attaches a side to a name node.
            let (NAME_NODE, Some(label)) = (attached, end.label) else {
                continue;
            };
            let place = place_of(occ);
            let far = out.entry((place.clone(), label)).or_default();
            for &(_, (peer_occ, peer)) in &sides {
                if peer.bundle == end.bundle && place_of(peer_occ) == place {
                    continue;
                }
                far.extend(peer.paths.iter().cloned());
            }
        }
    }
    out
}
