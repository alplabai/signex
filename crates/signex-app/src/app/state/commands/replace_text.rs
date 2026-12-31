//! The replace rule on a sheet: which commands put a new text in place of
//! the matches the caller names, read from the sheet as it is now. Pure: a
//! match says where it is, never what it said.

use std::collections::HashSet;

use signex_engine::{Command, DesignatorScope, Engine, FindHit, FindQuery};
use signex_types::schematic::{InstancePath, SchematicSheet, SelectedItem};

use crate::app::core::locked_items::locked_items_pruned;

/// What is looked for, and the text that takes its place.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Replacement<'a> {
    pub(crate) query: &'a FindQuery,
    pub(crate) text: &'a str,
}

/// Which match on its sheet, across a rescan: the object and the placement a
/// designator was read at.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct HitKey {
    item: SelectedItem,
    placement: Option<InstancePath>,
}

impl HitKey {
    pub(crate) fn of(hit: &FindHit) -> Self {
        Self {
            item: hit.item,
            placement: hit.placement.clone(),
        }
    }
}

/// What a replace does on one sheet.
#[derive(Debug)]
pub(crate) struct SheetReplace {
    pub(crate) commands: Vec<Command>,
    /// The matches `commands` rewrite.
    pub(crate) replaced: usize,
    /// The matches asked for that are gone or no longer match.
    pub(crate) left_alone: usize,
    /// The locked objects skipped, by name.
    pub(crate) locked: Vec<String>,
}

/// The commands that replace at `hits`. A designator is written at the
/// placement its hit carries, and as the only one when the hit says
/// `single`. The run skips and names the locked objects.
pub(crate) fn replace_at<'a>(
    sheet: &SchematicSheet,
    hits: impl IntoIterator<Item = &'a FindHit>,
    with: Replacement<'_>,
) -> Vec<Command> {
    hits.into_iter()
        .flat_map(|hit| signex_engine::replace_commands(sheet, hit, with.query, with.text))
        .collect()
}

/// Search the sheet of `engine` again, its designators at `scope`, and
/// replace the hits that are in `wanted`. Locked objects are left out and
/// named.
pub(crate) fn replace_found_again(
    engine: &Engine,
    wanted: &HashSet<HitKey>,
    with: Replacement<'_>,
    scope: &DesignatorScope,
) -> SheetReplace {
    let sheet = engine.document();
    let mut commands = Vec::new();
    let mut replaced = 0;
    let mut locked = Vec::new();
    let mut still_there = HashSet::new();
    for hit in signex_engine::scan_sheet(sheet, with.query, scope) {
        let key = HitKey::of(&hit);
        if !wanted.contains(&key) {
            continue;
        }
        // A hit whose rewrite is a no-op (already the new spelling) is done,
        // not stale.
        still_there.insert(key);
        let (kept, skipped) = locked_items_pruned(engine, replace_at(sheet, [&hit], with));
        locked.extend(skipped);
        if !kept.is_empty() {
            replaced += 1;
            commands.extend(kept);
        }
    }
    locked.sort();
    locked.dedup();
    SheetReplace {
        commands,
        replaced,
        left_alone: wanted.len().saturating_sub(still_there.len()),
        locked,
    }
}

#[cfg(test)]
#[path = "replace_text_tests.rs"]
mod tests;
