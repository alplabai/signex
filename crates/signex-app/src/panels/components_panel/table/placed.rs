//! The selected part's placed references for Details (#3283): the symbols
//! of the open project's loaded sheets stamped with the part's `row_id`,
//! grouped by sheet.
//!
//! Built for the selected row only, and rebuilt only when the selection or
//! a loaded sheet's revision changes (`TableCache::sync_placed`, called
//! after each update), never per frame and never for every row. Sheets not
//! loaded are not read: the index covers what is open (docs/DECISIONS.md).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_types::designator::compare_references;
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use super::cache::{TableCache, row_at};
use crate::library::state::{ComponentsPanelRowKey, OpenLibrary};

/// One placed symbol of the selected part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedRef {
    pub symbol: Uuid,
    pub reference: String,
}

/// The placed symbols of the selected part on one sheet, in reference order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedSheet {
    pub path: PathBuf,
    pub parts: Vec<PlacedRef>,
}

/// A loaded sheet of the open project, with the revision its engine is at.
pub(crate) struct LoadedSheet<'a> {
    pub path: &'a Path,
    pub instance: u64,
    pub revision: u64,
    pub sheet: &'a SchematicSheet,
}

/// What the placed index is built from.
pub(crate) struct PlacedSource<'a> {
    pub project_open: bool,
    /// The loaded sheets of the open projects.
    pub sheets: Vec<LoadedSheet<'a>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlacedStamp {
    key: ComponentsPanelRowKey,
    project_open: bool,
    /// Each loaded sheet's engine and revision, sorted.
    sheets: Vec<(u64, u64)>,
}

/// See the module docs.
#[derive(Debug, Clone, Default)]
pub struct PlacedCache {
    /// The part the groups are for.
    pub key: Option<ComponentsPanelRowKey>,
    /// A project is open: with none, Details says so instead of an empty
    /// list.
    pub project_open: bool,
    pub sheets: Vec<PlacedSheet>,
    stamp: Option<PlacedStamp>,
    #[cfg(test)]
    pub passes: usize,
}

impl PlacedCache {
    /// How many symbols the part has in the open project.
    pub fn count(&self) -> usize {
        self.sheets.iter().map(|s| s.parts.len()).sum()
    }
}

/// The symbols of `sheets` placed from the row `row_id` of the library
/// `library_id`, grouped by sheet in path order; a sheet with none is left
/// out. The reverse of `Symbol::row_id`. A reference is listed once per
/// sheet, and it is the symbol's stored one: a child sheet placed twice is
/// one entry, not one per placement (docs/DECISIONS.md, #3283).
pub(crate) fn placed_parts(
    sheets: &[LoadedSheet<'_>],
    library_id: Uuid,
    row_id: Uuid,
) -> Vec<PlacedSheet> {
    let mut out: Vec<PlacedSheet> = sheets
        .iter()
        .filter_map(|loaded| {
            // A multi-unit part is one Symbol per unit under one
            // reference: it lists and counts once, at its first unit.
            let mut seen = HashSet::new();
            let mut parts: Vec<PlacedRef> = loaded
                .sheet
                .symbols
                .iter()
                .filter(|s| s.row_id == Some(row_id) && s.library_id == Some(library_id))
                .filter(|s| seen.insert(s.reference.as_str()))
                .map(|s| PlacedRef {
                    symbol: s.uuid,
                    reference: s.reference.clone(),
                })
                .collect();
            if parts.is_empty() {
                return None;
            }
            parts.sort_by(|a, b| compare_references(&a.reference, &b.reference));
            Some(PlacedSheet {
                path: loaded.path.to_path_buf(),
                parts,
            })
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

impl TableCache {
    /// Bring the placed references up to date for `selected`.
    pub(crate) fn sync_placed(
        &mut self,
        selected: Option<&ComponentsPanelRowKey>,
        libraries: &[OpenLibrary],
        source: &PlacedSource<'_>,
    ) {
        let Some((key, (lib, row))) = selected.and_then(|key| Some((key, row_at(libraries, key)?)))
        else {
            self.placed = PlacedCache::default();
            return;
        };
        let mut revisions: Vec<(u64, u64)> = source
            .sheets
            .iter()
            .map(|s| (s.instance, s.revision))
            .collect();
        revisions.sort_unstable();
        let stamp = PlacedStamp {
            key: key.clone(),
            project_open: source.project_open,
            sheets: revisions,
        };
        if self.placed.stamp.as_ref() == Some(&stamp) {
            return;
        }
        let sheets = if source.project_open {
            placed_parts(&source.sheets, lib.library_id, row.row_id)
        } else {
            Vec::new()
        };
        self.placed = PlacedCache {
            key: Some(key.clone()),
            project_open: source.project_open,
            sheets,
            stamp: Some(stamp),
            #[cfg(test)]
            passes: self.placed.passes + 1,
        };
    }
}
