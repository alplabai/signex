//! Signal harness joins in the incremental derive (#2657).
//!
//! The full derive joins the nets wired to same-path entries of a bundle
//! (`crate::harness::join_entry_nets`). Here each cluster carries the joins of
//! the entry points on it, and level two joins clusters by them as it joins
//! them by name. Why a cluster away from the change keeps its joins:
//! `docs/INCREMENTAL_NETS.md`, "Signal harnesses".

use std::collections::HashMap;

use super::NetBase;
use super::level1::Cluster;
use crate::uf::{Key, find};
use crate::{PointMap, PointSet};

/// Entry point -> the least entry point it is joined to
/// (`crate::harness::entry_joins`).
pub(super) type Joins = HashMap<Key, Key>;

/// Put each `(entry point, join)` on the cluster `root` gives for the point,
/// making an empty cluster where there is none: a bare wire, or the point
/// alone, is still part of the joined net, and its root can be the net's id.
pub(super) fn tag(
    clusters: &mut PointMap<Key, Cluster>,
    joins: impl IntoIterator<Item = (Key, Key)>,
    mut root: impl FnMut(Key) -> Key,
) {
    let mut touched: PointSet<Key> = PointSet::default();
    for (point, join) in joins {
        let at = root(point);
        clusters.entry(at).or_default().harness.push(join);
        touched.insert(at);
    }
    for at in touched {
        if let Some(cluster) = clusters.get_mut(&at) {
            cluster.harness.sort_unstable();
            cluster.harness.dedup();
        }
    }
}

/// The entry points whose join differs between `base` and `cand`: gone, new,
/// or joined to another set.
pub(super) fn changed<'a>(base: &'a Joins, cand: &'a Joins) -> impl Iterator<Item = Key> + 'a {
    let gone = base
        .iter()
        .filter(|(point, join)| cand.get(*point) != Some(*join))
        .map(|(point, _)| *point);
    let came = cand
        .iter()
        .filter(|(point, join)| base.get(*point) != Some(*join))
        .map(|(point, _)| *point);
    gone.chain(came)
}

impl NetBase {
    /// Tag the rebuilt `clusters` (union-find `parent`) with the joins of the
    /// candidate's entry points that lie in `region`. The entry points outside
    /// it have the base's joins (`changed` points are dirty), which the base
    /// clusters already carry.
    pub(super) fn tag_rebuilt(
        &self,
        joins: &Joins,
        region: &PointSet<Key>,
        parent: &mut PointMap<Key, Key>,
        clusters: &mut PointMap<Key, Cluster>,
    ) {
        let inside = joins
            .iter()
            .filter(|(point, _)| region.contains(&self.root_of(**point)))
            .map(|(point, join)| (*point, *join));
        tag(clusters, inside, |point| find(parent, point));
    }
}
