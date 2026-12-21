//! How a rename regroups the nets of one sheet (#4068): renaming a label or a
//! power port leaves the geometry alone, so the only connectivity it changes
//! is which nets share a name. The caller applies the rename to a copy of the
//! sheet and passes both; the nets are compared point by point, as
//! [`crate::placement_intent()`] compares a placement. Rules: `docs/CLI.md`,
//! "Editing placed objects".

use std::collections::{BTreeMap, BTreeSet};

use signex_types::schematic::SchematicSheet;

use super::placement_intent::point_roots;
use super::wire_intent::net_names_of_root;
use crate::uf::Key;

/// The nets a rename joins and splits, each net by its names, sorted.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RenameRegroup {
    /// Nets of the sheet before that end up as one: the names of each.
    pub joined: Vec<Vec<Vec<String>>>,
    /// A net of the sheet before that ends up as several: its names, and
    /// the names of each part after.
    pub split: Vec<(Vec<String>, Vec<Vec<String>>)>,
}

impl RenameRegroup {
    /// Whether the rename changes which nets are joined.
    pub fn is_empty(&self) -> bool {
        self.joined.is_empty() && self.split.is_empty()
    }
}

/// Compare `before` with `after`, the same sheet with one text renamed.
pub fn rename_regroup(before: &SchematicSheet, after: &SchematicSheet) -> RenameRegroup {
    let (pairs, mut b, mut a) = point_roots(before, after);
    let mut into: BTreeMap<Key, BTreeSet<Key>> = BTreeMap::new();
    let mut from: BTreeMap<Key, BTreeSet<Key>> = BTreeMap::new();
    for &(was, now) in &pairs {
        into.entry(now).or_default().insert(was);
        from.entry(was).or_default().insert(now);
    }
    let mut names_before = |root: Key| sorted(net_names_of_root(before, &mut b.parent, root).all());
    let mut regroup = RenameRegroup::default();
    let mut joined: Vec<Vec<Vec<String>>> = into
        .values()
        .filter(|was| was.len() > 1)
        .map(|was| was.iter().map(|&r| names_before(r)).collect())
        .collect();
    let mut split: Vec<(Vec<String>, Vec<Vec<String>>)> = Vec::new();
    for (&was, now) in from.iter().filter(|(_, now)| now.len() > 1) {
        let mut parts: Vec<Vec<String>> = now
            .iter()
            .map(|&r| sorted(net_names_of_root(after, &mut a.parent, r).all()))
            .collect();
        parts.sort();
        split.push((names_before(was), parts));
    }
    for sets in &mut joined {
        sets.sort();
    }
    joined.sort();
    split.sort();
    regroup.joined = joined;
    regroup.split = split;
    regroup
}

fn sorted(names: BTreeSet<String>) -> Vec<String> {
    names.into_iter().collect()
}

#[cfg(test)]
#[path = "rename_regroup_tests.rs"]
mod tests;
