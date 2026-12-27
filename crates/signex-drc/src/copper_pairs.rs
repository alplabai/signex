//! Shorts and clearance between pieces of copper of different nets, for a
//! whole board or for what changed on it (#4139). See
//! `docs/architecture/pcb-drc.md`, "Checking an edit".
//!
//! A pair's finding is made from its two items, the rules and the net ties,
//! and always with the pieces in list order, so it is the same whichever
//! item the search started from.

use std::collections::{HashMap, HashSet};

use pcb_geom::{CheckedCopper, CopperItem, ItemRef, PieceIndex, Shape};
use uuid::Uuid;

use crate::check::{Findings, check_pair, is_tie_bridge};
use crate::{DrcRules, Violation};

/// A board's copper as the pair search reads it: the pieces of no net
/// (#2883, #2515, #2912), then the netted ones. Two pieces of no net are
/// one net, so never a pair.
struct Pieces<'a> {
    list: Vec<&'a CopperItem>,
    index: PieceIndex,
    rules: &'a DrcRules,
    /// The footprints whose own copper may touch itself (#1277).
    ties: &'a HashSet<Uuid>,
}

/// Every pair finding of `copper`.
pub(crate) fn all(
    copper: &CheckedCopper,
    rules: &DrcRules,
    ties: &HashSet<Uuid>,
) -> Vec<Violation> {
    let pieces = Pieces::new(copper, rules, ties);
    // A pair too far for one side's rule is found from the other side.
    pieces.findings(0..pieces.list.len(), |net| rules.reach_of(net))
}

/// Every pair finding of `after`, from `found`, those of `before` with the
/// same rules and net ties: a pair of two unchanged items keeps its finding,
/// and the pairs of each changed item are looked at again.
///
/// The items both boards hold must be in the same order on both.
pub(crate) fn after(
    before: &CheckedCopper,
    found: &[Violation],
    after: &CheckedCopper,
    rules: &DrcRules,
    ties: &HashSet<Uuid>,
) -> Vec<Violation> {
    let pieces = Pieces::new(after, rules, ties);
    let changed = changed_items(&in_order(before), &pieces.list);
    let kept = (found.iter())
        .filter(|v| !v.items.iter().any(|item| changed.contains(item)))
        .cloned();
    // The other side of a pair is not searched from, so the search reaches
    // as far as the rule of any net asks.
    let nets: HashSet<u32> = pieces.list.iter().map(|piece| piece.net).collect();
    let widest = (nets.into_iter())
        .map(|net| rules.reach_of(net))
        .max()
        .unwrap_or(0);
    let from = (0..pieces.list.len()).filter(|&at| changed.contains(&pieces.list[at].item));
    kept.chain(pieces.findings(from, |_| widest)).collect()
}

fn in_order(copper: &CheckedCopper) -> Vec<&CopperItem> {
    copper.no_net.iter().chain(&copper.netted).collect()
}

/// The net, layers and shape of each piece of an item, in list order.
type ItemCopper<'a> = Vec<(u32, u32, &'a Shape)>;

fn by_item<'a>(pieces: &[&'a CopperItem]) -> HashMap<ItemRef, ItemCopper<'a>> {
    let mut items: HashMap<ItemRef, ItemCopper<'a>> = HashMap::new();
    for piece in pieces {
        let copper = (piece.net, piece.layers, &piece.shape);
        items.entry(piece.item).or_default().push(copper);
    }
    items
}

/// The items whose copper is not the same in `before` and `after`, those
/// only one of them has included.
fn changed_items(before: &[&CopperItem], after: &[&CopperItem]) -> HashSet<ItemRef> {
    let (before, after) = (by_item(before), by_item(after));
    (before.keys().chain(after.keys()))
        .filter(|item| before.get(item) != after.get(item))
        .copied()
        .collect()
}

impl<'a> Pieces<'a> {
    fn new(copper: &'a CheckedCopper, rules: &'a DrcRules, ties: &'a HashSet<Uuid>) -> Self {
        let list = in_order(copper);
        Self {
            index: PieceIndex::new(list.iter().copied()),
            list,
            rules,
            ties,
        }
    }

    /// The findings of the pairs of each piece in `from` with what lies
    /// within the `reach` of its net: per pair of items the worst, of
    /// equals the first in list order.
    fn findings(
        &self,
        from: impl Iterator<Item = usize>,
        reach: impl Fn(u32) -> i64,
    ) -> Vec<Violation> {
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for at in from {
            let piece = self.list[at];
            let near = piece.shape.aabb().inflate(reach(piece.net));
            let others = (self.index.meeting(&near)).filter(|&other| self.is_pair(at, other));
            pairs.extend(others.map(|other| (at.min(other), at.max(other))));
        }
        pairs.sort_unstable();
        pairs.dedup();
        let mut found = Findings::default();
        for (first, second) in pairs {
            found.keep(check_pair(self.list[first], self.list[second], self.rules));
        }
        found.found
    }

    /// Whether the pieces are of two nets, share a layer and are not one
    /// net tie's own copper.
    fn is_pair(&self, a: usize, b: usize) -> bool {
        let (a, b) = (self.list[a], self.list[b]);
        a.net != b.net && a.layers & b.layers != 0 && !is_tie_bridge(a.item, b.item, self.ties)
    }
}
