//! Details' Placed index (#3283): the reverse lookup from a library row to
//! its placed symbols, and when it is rebuilt.

use std::path::{Path, PathBuf};

use signex_types::schematic::{SchematicSheet, Symbol};
use uuid::Uuid;

use super::placed::{LoadedSheet, PlacedSource, placed_parts};
use super::test_fixture::{key_of, parts};

fn symbol(id: u128, reference: &str, library: Uuid, row: Option<Uuid>) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(id),
        reference: reference.to_owned(),
        library_id: Some(library),
        row_id: row,
        ..Symbol::default()
    }
}

fn sheet_of(symbols: Vec<Symbol>) -> SchematicSheet {
    SchematicSheet {
        symbols,
        ..SchematicSheet::default()
    }
}

fn loaded<'a>(path: &'a Path, revision: u64, sheet: &'a SchematicSheet) -> LoadedSheet<'a> {
    LoadedSheet {
        path,
        instance: revision,
        revision,
        sheet,
    }
}

#[test]
fn the_index_groups_the_rows_symbols_by_sheet_in_reference_order() {
    let (lib, row, other) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
    let a = sheet_of(vec![
        symbol(10, "R10", lib, Some(row)),
        symbol(11, "R2", lib, Some(row)),
        symbol(12, "R3", lib, Some(other)),
        symbol(13, "R4", lib, None),
        symbol(14, "R5", Uuid::from_u128(9), Some(row)),
    ]);
    let b = sheet_of(vec![symbol(20, "R1", lib, Some(row))]);
    let c = sheet_of(vec![symbol(30, "C1", lib, Some(other))]);
    let (pa, pb, pc) = (
        PathBuf::from("b.snxsch"),
        PathBuf::from("a.snxsch"),
        PathBuf::from("c.snxsch"),
    );
    let sheets = [loaded(&pa, 1, &a), loaded(&pb, 1, &b), loaded(&pc, 1, &c)];

    let found = placed_parts(&sheets, lib, row);

    let shown: Vec<(&str, Vec<&str>)> = found
        .iter()
        .map(|s| {
            let refs = s.parts.iter().map(|p| p.reference.as_str()).collect();
            (s.path.to_str().unwrap(), refs)
        })
        .collect();
    assert_eq!(
        shown,
        [("a.snxsch", vec!["R1"]), ("b.snxsch", vec!["R2", "R10"])],
        "sheets in path order, references naturally, other rows and a sheet with none left out"
    );
    assert_eq!(found[1].parts[0].symbol, Uuid::from_u128(11));
}

#[test]
fn a_multi_unit_part_is_listed_and_counted_once_per_sheet() {
    let (lib, row) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let mut unit_b = symbol(11, "U1", lib, Some(row));
    unit_b.unit = 2;
    let a = sheet_of(vec![
        symbol(10, "U1", lib, Some(row)),
        unit_b,
        symbol(12, "U2", lib, Some(row)),
    ]);
    let b = sheet_of(vec![symbol(20, "U1", lib, Some(row))]);
    let (pa, pb) = (PathBuf::from("a.snxsch"), PathBuf::from("b.snxsch"));
    let sheets = [loaded(&pa, 1, &a), loaded(&pb, 1, &b)];

    let found = placed_parts(&sheets, lib, row);

    let refs: Vec<Vec<&str>> = found
        .iter()
        .map(|s| s.parts.iter().map(|p| p.reference.as_str()).collect())
        .collect();
    assert_eq!(
        refs,
        [vec!["U1", "U2"], vec!["U1"]],
        "U1's two units are one"
    );
    assert_eq!(
        found[0].parts[0].symbol,
        Uuid::from_u128(10),
        "its first unit"
    );
    let total: usize = found.iter().map(|s| s.parts.len()).sum();
    assert_eq!(total, 3, "U1 and U2 on a, U1 on b");
}

#[test]
fn the_index_is_rebuilt_only_for_a_new_selection_or_a_changed_sheet() {
    let mut state = parts();
    let key = key_of(&state, "R1");
    let other = key_of(&state, "C1");
    let library = state.open_libraries[0].library_id;
    let placed = sheet_of(vec![symbol(5, "R7", library, Some(key.row_id.0))]);
    let path = PathBuf::from("top.snxsch");
    let source = |revision: u64, project_open: bool| PlacedSource {
        project_open,
        sheets: vec![loaded(&path, revision, &placed)],
    };
    let cache = &mut state.components_panel.table.cache;
    let libraries = &state.open_libraries;

    cache.sync_placed(Some(&key), libraries, &source(1, true));
    assert_eq!(cache.placed.count(), 1);
    assert_eq!(cache.placed.passes, 1);

    // A sync with nothing changed (any other update) reuses it.
    cache.sync_placed(Some(&key), libraries, &source(1, true));
    assert_eq!(cache.placed.passes, 1);

    // A sheet edit rebuilds it, once.
    cache.sync_placed(Some(&key), libraries, &source(2, true));
    assert_eq!(cache.placed.passes, 2);

    // Another part is a new selection.
    cache.sync_placed(Some(&other), libraries, &source(2, true));
    assert_eq!(cache.placed.key.as_ref(), Some(&other));
    assert_eq!(cache.placed.count(), 0, "nothing is placed from C1");

    // No project open: the section says so, and lists nothing.
    cache.sync_placed(Some(&key), libraries, &source(2, false));
    assert!(!cache.placed.project_open);
    assert_eq!(cache.placed.count(), 0);

    // Nothing selected clears it.
    cache.sync_placed(None, libraries, &source(2, true));
    assert!(cache.placed.key.is_none());
}
