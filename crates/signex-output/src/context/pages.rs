//! The printed pages of an export scope, and which sheet placements its
//! netlist walks.
//!
//! The `.NET` file keys every component on its designator, and a sheet file
//! placed twice can carry a different designator per placement (#829), so the
//! exporter needs one entry per placement, not one per file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_net::assemble::sheet_key_with;
use signex_net::{ChannelDesignators, SheetKey, SheetOccurrence};
use signex_types::net::SheetPlacement;
use signex_types::path_key::CaseFold;
use signex_types::project::ProjectData;
use signex_types::schematic::SchematicSheet;

use crate::SheetSnapshot;

/// One page per project sheet entry, in list order, each read from `loaded`
/// (the assembled `path → sheet` set). `pages` are the entries' absolute
/// paths. An entry with no sheet in `loaded` is skipped and listed in
/// `skipped` as `(entry name, path)`.
pub(super) fn owned_pages(
    data: &ProjectData,
    pages: &[PathBuf],
    loaded: &HashMap<PathBuf, SchematicSheet>,
    skipped: &mut Vec<(String, PathBuf)>,
) -> Vec<SheetSnapshot> {
    let total = data.sheets.len().max(1);
    data.sheets
        .iter()
        .zip(pages)
        .enumerate()
        .filter_map(|(i, (entry, abs_path))| {
            let Some(schematic) = loaded.get(abs_path) else {
                skipped.push((entry.name.clone(), abs_path.clone()));
                return None;
            };
            Some(SheetSnapshot {
                path: abs_path.clone(),
                schematic: schematic.clone(),
                sheet_name: entry.name.clone(),
                sheet_number: i + 1,
                sheet_count: total,
                placement: Default::default(),
            })
        })
        .collect()
}

/// One [`SheetPlacement`] per occurrence the stitcher walked, indexed into
/// `keys` (the export's sheet list, in key order) and ordered by that index
/// then walk order, so a project whose files are each placed once exports its
/// components in the same order as before. A sheet the walk never reached gets
/// no placement, so the BOM counts it zero (#730).
pub fn netlist_placements(
    keys: &[SheetKey],
    occurrences: Vec<SheetOccurrence>,
) -> Vec<SheetPlacement> {
    let index: HashMap<&SheetKey, usize> = keys.iter().enumerate().map(|(i, k)| (k, i)).collect();
    let mut placements: Vec<SheetPlacement> = occurrences
        .into_iter()
        .filter_map(|occ| {
            Some(SheetPlacement {
                sheet_index: *index.get(&occ.key)?,
                instance_path: occ.instance_path,
            })
        })
        .collect();
    // Stable: equal indices keep their walk order.
    placements.sort_by_key(|p| p.sheet_index);
    placements
}

/// Give the export's own copies of `sheets` their channel designators at each
/// of `placements`, so the BOM and the netlist file read them through
/// `Symbol::designator_in` (#2740). `sheets` is what `placements` index.
pub fn stamp_channel_designators(
    sheets: &mut [SchematicSheet],
    placements: &[SheetPlacement],
    channels: &ChannelDesignators,
) {
    for placement in placements {
        if let Some(sheet) = sheets.get_mut(placement.sheet_index) {
            channels.stamp(sheet, &placement.instance_path);
        }
    }
}

/// The printed pages, one copy per placement of each page's sheet (#829).
///
/// A page whose sheet the walk reached once prints as that placement, with its
/// designators and net names resolved there; one reached N times prints N
/// copies, each titled with its sheet-symbol name chain (a singly placed page
/// keeps its own name). A page the walk never
/// reached stays as it is (root placement). When a page gained copies the pages
/// are renumbered in order; that is the numbering a loose document keeps. A
/// project's pages are then renumbered from the hierarchy
/// (`ScopeNumbering::numbered_pages`, #1081).
pub(super) fn page_copies(
    pages: Vec<SheetSnapshot>,
    occurrences: &[SheetOccurrence],
    base_dir: Option<&Path>,
    fold: CaseFold,
    channels: &ChannelDesignators,
) -> Vec<SheetSnapshot> {
    let mut out: Vec<SheetSnapshot> = Vec::with_capacity(pages.len());
    let mut added_copies = false;
    for page in pages {
        let key = sheet_key_with(&page.path, base_dir, fold);
        let here: Vec<&SheetOccurrence> = occurrences.iter().filter(|o| o.key == key).collect();
        if here.is_empty() {
            out.push(page);
            continue;
        }
        added_copies |= here.len() > 1;
        // Only a file with several copies needs telling apart; a singly
        // placed child keeps its own name (bookmarks, picker rows).
        let many = here.len() > 1;
        for occ in here {
            let label = if many {
                occ.name_chain.join("/")
            } else {
                String::new()
            };
            let mut copy = page.clone();
            channels.stamp(&mut copy.schematic, &occ.instance_path);
            out.push(copy.for_placement(occ.instance_path.clone(), &label));
        }
    }
    if added_copies {
        let count = out.len();
        for (i, page) in out.iter_mut().enumerate() {
            page.sheet_number = i + 1;
            page.sheet_count = count;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use signex_types::schematic::InstancePath;

    use super::*;

    fn key(s: &str) -> SheetKey {
        SheetKey::new(s)
    }

    fn occ(k: &SheetKey, chain: &[u128]) -> SheetOccurrence {
        SheetOccurrence {
            key: k.clone(),
            instance_path: InstancePath::from_chain(
                chain.iter().map(|n| uuid::Uuid::from_u128(*n)).collect(),
            ),
            name_chain: Vec::new(),
        }
    }

    #[test]
    fn a_twice_placed_file_gets_two_placements_and_an_unreached_one_none() {
        let (a, b, c) = (key("a"), key("b"), key("c"));
        let keys = vec![a.clone(), b.clone(), c.clone()];
        let got = netlist_placements(&keys, vec![occ(&a, &[]), occ(&b, &[1]), occ(&b, &[2])]);
        let shape: Vec<(usize, String)> = got
            .iter()
            .map(|p| (p.sheet_index, p.instance_path.to_string()))
            .collect();
        assert_eq!(shape.len(), 3);
        assert_eq!((shape[0].0, shape[1].0, shape[2].0), (0, 1, 1));
        assert_ne!(shape[1].1, shape[2].1);
    }
}
