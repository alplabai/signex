//! Carry chains (#2657, #4374): the sides a harness meets through sheets
//! that only pass it on, and through Global harness port names. The netlist
//! joins their leaves path by path ([`join_through_carries`]); ERC's Global
//! port check reads the same chains (`global::global_peer_paths`). Rule
//! text: `docs/SIGNAL_HARNESSES.md`, "Connectivity".

use std::collections::{BTreeMap, HashMap, HashSet};

use uuid::Uuid;

use super::{Leaves, SheetHarnessNets, Topology, global, root_leaves};
use crate::uf::{Key, find, union};

/// A typed sheet entry or a harness port where a harness leaves its sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BundleEnd {
    /// The entry's or port's name.
    pub(crate) name: String,
    /// The port's label; `None` for a typed sheet entry.
    pub(crate) label: Option<Uuid>,
    /// The bundle it lies on, by its union-find class.
    pub(crate) bundle: Key,
    /// The bundle's leaves.
    pub(crate) leaves: Leaves,
    /// The bundle's leaf paths as entry names, sorted: `["UART", "TX"]`.
    pub(crate) paths: Vec<Vec<String>>,
}

impl BundleEnd {
    /// The end `name` (with its port `label`) on the bundle `class`, its
    /// leaves sampled from `parent`.
    pub(super) fn on_bundle(
        topo: &mut Topology<'_>,
        class: Key,
        parent: &mut HashMap<Key, Key>,
        name: &str,
        label: Option<Uuid>,
    ) -> Self {
        let mut paths: Vec<Vec<String>> = (topo.leaves(class, &mut HashSet::new()).into_iter())
            .map(|(path, _)| path)
            .collect();
        paths.sort();
        paths.dedup();
        Self {
            name: name.to_string(),
            label,
            bundle: class,
            leaves: root_leaves(topo, class, parent),
            paths,
        }
    }
}

/// One carry of one occurrence: `(occurrence, index in its carries)`.
pub(crate) type CarryId = (usize, usize);

/// The end one side brings to a carry: `(occurrence, end)`.
pub(crate) type Side<'a> = (usize, &'a BundleEnd);

/// The net roots a carried harness joins, per harness path.
type PathRoots<'a> = BTreeMap<&'a str, Vec<(usize, Key)>>;

/// Join every side a chain of carries meets ([`carry_chains`]): the sides'
/// leaves of the same path are one net.
pub(super) fn join_through_carries<'a>(
    l2: &mut HashMap<(usize, Key), (usize, Key)>,
    edges: &[(usize, usize, usize)],
    occurrences: usize,
    harness_of: &impl Fn(usize) -> &'a SheetHarnessNets,
) {
    for sides in carry_chains(edges, occurrences, harness_of).into_values() {
        // Path -> the net roots of that path, in a fixed order.
        let mut paths: PathRoots<'_> = BTreeMap::new();
        for (_, (occ, end)) in sides {
            for (path, root) in &end.leaves {
                paths.entry(path.as_str()).or_default().push((occ, *root));
            }
        }
        for nodes in paths.values() {
            let Some((&first, rest)) = nodes.split_first() else {
                continue;
            };
            for &node in rest {
                union(l2, first, node);
            }
        }
    }
}

/// Every side a chain of carries meets, by chain, each with the carry it is
/// attached to (#2657). Carries that face each other across an edge are one
/// carry; each side with leaves (a parent's typed entry or a child's port on
/// a bundle with connectors) is attached to it. A Global port's name is one
/// more node of the chains (#4374): every carry and every side holding that
/// name meets there. The one rule the netlist and ERC's Global port check
/// read.
pub(crate) fn carry_chains<'a>(
    edges: &[(usize, usize, usize)],
    occurrences: usize,
    harness_of: &impl Fn(usize) -> &'a SheetHarnessNets,
) -> BTreeMap<CarryId, Vec<(CarryId, Side<'a>)>> {
    let mut chains: HashMap<CarryId, CarryId> = HashMap::new();
    let mut sides: Vec<(CarryId, Side<'a>)> = Vec::new();
    for &(parent_occ, cs_index, child_occ) in edges {
        let up = harness_of(parent_occ);
        let down = harness_of(child_occ);
        let up_carries = carry_pins(up, cs_index);
        let down_carries = carry_ports(down);
        for &(ci, name) in &up_carries {
            for &(cj, _) in down_carries.iter().filter(|(_, n)| *n == name) {
                union(&mut chains, (parent_occ, ci), (child_occ, cj));
            }
            for port in down.ports.iter().filter(|port| port.name == name) {
                sides.push(((parent_occ, ci), (child_occ, port)));
            }
        }
        let Some(pins) = up.pins.get(cs_index) else {
            continue;
        };
        for &(cj, name) in &down_carries {
            for pin in pins.iter().filter(|pin| pin.name == name) {
                sides.push(((child_occ, cj), (parent_occ, pin)));
            }
        }
    }
    global::join_global_names(&mut chains, &mut sides, occurrences, harness_of);
    let mut out: BTreeMap<CarryId, Vec<(CarryId, Side<'a>)>> = BTreeMap::new();
    for (carry, side) in sides {
        out.entry(find(&mut chains, carry))
            .or_default()
            .push((carry, side));
    }
    out
}

/// `(carry index, entry name)` of each carry's typed entry on the sheet
/// symbol `cs_index`.
fn carry_pins(h: &SheetHarnessNets, cs_index: usize) -> Vec<(usize, &str)> {
    h.carries
        .iter()
        .enumerate()
        .flat_map(|(i, c)| {
            c.pins
                .iter()
                .filter(move |(cs, _)| *cs == cs_index)
                .map(move |(_, name)| (i, name.as_str()))
        })
        .collect()
}

/// `(carry index, port name)` of each carry's harness port.
fn carry_ports(h: &SheetHarnessNets) -> Vec<(usize, &str)> {
    h.carries
        .iter()
        .enumerate()
        .flat_map(|(i, c)| c.ports.iter().map(move |name| (i, name.as_str())))
        .collect()
}
