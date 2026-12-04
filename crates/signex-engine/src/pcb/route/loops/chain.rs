//! The old run of one net a route duplicates: from the route's two end
//! pads or vias, the plain chains of copper between them (#3498).

use std::collections::BTreeSet;

use pcb_geom::{NetGraph, NodeKind, UnionFind, nodes_touch};

use super::LoopRemoval;

/// Most items a dead-ended stub may hold and still be taken as one.
const MAX_STUB: usize = 256;

/// The items of `net` to take off: every chain between the route's two
/// ends, with its stubs when `options.net_antennas`. `None` when the route
/// of `net` has no two pad or via ends, does not join them by itself, or
/// no chain joins them.
pub(super) fn net_removal(
    graph: &NetGraph,
    route: &BTreeSet<usize>,
    net: u32,
    options: LoopRemoval,
) -> Option<BTreeSet<usize>> {
    let own: BTreeSet<usize> = (route.iter().copied())
        .filter(|&i| graph.nodes[i].net == net)
        .collect();
    let (a, b) = ends(graph, &own)?;
    if !route_alone_joins(graph, &own, a, b) {
        return None;
    }
    let walk = Walk {
        graph,
        route,
        ends: (a, b),
        options,
    };
    let mut removed = BTreeSet::new();
    for &start in &graph.neighbours[a] {
        if route.contains(&start) || start == b {
            continue;
        }
        if let Some(found) = walk.chain_from(start) {
            removed.extend(found);
        }
    }
    (!removed.is_empty()).then_some(removed)
}

/// The two pads or vias, not the route's own, the route's copper touches:
/// `None` unless there are exactly two (a route ending on a track, or
/// touching a third pad, duplicates nothing).
fn ends(graph: &NetGraph, own: &BTreeSet<usize>) -> Option<(usize, usize)> {
    let mut found = BTreeSet::new();
    for &i in own {
        for &j in &graph.neighbours[i] {
            let kind = graph.nodes[j].kind;
            if !own.contains(&j) && matches!(kind, NodeKind::Pad | NodeKind::Via) {
                found.insert(j);
            }
        }
    }
    let ends: Vec<usize> = found.into_iter().collect();
    match ends[..] {
        [a, b] => Some((a, b)),
        _ => None,
    }
}

/// Whether the route's own copper joins `a` and `b` with nothing else.
fn route_alone_joins(graph: &NetGraph, own: &BTreeSet<usize>, a: usize, b: usize) -> bool {
    let members: Vec<usize> = own.iter().copied().chain([a, b]).collect();
    let mut sets = UnionFind::new(members.len());
    for (x, &i) in members.iter().enumerate() {
        for (y, &j) in members.iter().enumerate().skip(x + 1) {
            if nodes_touch(&graph.nodes[i], &graph.nodes[j]) {
                sets.union(x, y);
            }
        }
    }
    let last = members.len() - 1;
    sets.find(last - 1) == sets.find(last)
}

/// The chain walk of one net.
struct Walk<'a> {
    graph: &'a NetGraph,
    route: &'a BTreeSet<usize>,
    ends: (usize, usize),
    options: LoopRemoval,
}

impl Walk<'_> {
    /// Whether node `i` may be taken off: a track or arc (a via only with
    /// vias, and never one into a plane), unlocked, on no zone, not the
    /// route's and not an end. Copper of no net near it is checked on the
    /// whole set ([`NetGraph::touches_foreign`]).
    fn removable(&self, i: usize) -> bool {
        let node = &self.graph.nodes[i];
        let kind = match node.kind {
            NodeKind::Track | NodeKind::Arc => true,
            NodeKind::Via => self.options.with_vias && !node.on_plane,
            NodeKind::Pad => false,
        };
        kind && !node.locked
            && !self.graph.on_zone[i]
            && !self.route.contains(&i)
            && i != self.ends.0
            && i != self.ends.1
    }

    /// The chain from the start end through `start` to the other end, with
    /// its stubs: each item touches only the one before and the one after
    /// (and stubs, when they go too); only the first and last may touch
    /// the route, and only route copper on their end.
    fn chain_from(&self, start: usize) -> Option<BTreeSet<usize>> {
        let (a, b) = self.ends;
        let mut chain = BTreeSet::new();
        let (mut prev, mut cur) = (a, start);
        loop {
            if !self.removable(cur) || !chain.insert(cur) {
                return None;
            }
            let near = &self.graph.neighbours[cur];
            let at_end = near.contains(&b);
            // Copper that meets this item on the end pad or via it touches
            // (the route, another track ending there) joins through it:
            // only where every contact lies in that end's copper.
            let graph = self.graph;
            let on_end = |n: usize| {
                let its = &graph.neighbours[n];
                let on = |end: usize| its.contains(&end) && graph.touch_within(n, cur, end);
                (prev == a && on(a)) || (at_end && on(b))
            };
            let mut next = None;
            for &n in near {
                if n == prev || n == b || on_end(n) {
                    continue;
                }
                if n == a || chain.contains(&n) || self.route.contains(&n) {
                    return None;
                }
                if let Some(stub) = self.stub(n, cur) {
                    chain.extend(stub);
                } else if next.replace(n).is_some() {
                    return None;
                }
            }
            match (at_end, next) {
                (true, None) => return Some(chain),
                (false, Some(n)) => (prev, cur) = (cur, n),
                _ => return None,
            }
        }
    }

    /// The dead-ended stub hanging off `from` at `root`, when antennas go
    /// too: every item reachable from `root` without passing `from`, all
    /// removable and touching nothing else.
    fn stub(&self, root: usize, from: usize) -> Option<BTreeSet<usize>> {
        if !self.options.net_antennas {
            return None;
        }
        let mut stub = BTreeSet::from([root]);
        let mut open = vec![root];
        while let Some(i) = open.pop() {
            if !self.removable(i) || stub.len() > MAX_STUB {
                return None;
            }
            for &n in &self.graph.neighbours[i] {
                if n != from && stub.insert(n) {
                    open.push(n);
                }
            }
        }
        Some(stub)
    }
}
