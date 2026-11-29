//! Text-value filter chips, the footprint 2D / 3D switch and the Details
//! document links (#3199, mockup row 52).

use signex_library::templates::ColumnKey;
use signex_library::{DatasheetDoc, DatasheetRef, DistributorListing};

use super::super::tests::library_with;
use super::state::FootprintView;
use super::test_fixture::{capacitor, key_of, parts, show};
use crate::library::messages::ComponentsTableMsg as M;
use crate::library::state::LibraryState;

fn apply(state: &mut LibraryState, msg: M) {
    let _ = state.components_panel.table.apply(msg);
    state.sync_view_caches();
}

fn chip(column: &str, value: &str) -> M {
    M::TextFilterToggled {
        column: column.into(),
        value: value.into(),
    }
}

/// The part numbers that pass the search and the filters, sorted.
fn shown_parts(state: &LibraryState) -> Vec<String> {
    let table = &state.components_panel.table;
    let mut pns: Vec<String> = table
        .cache
        .shown
        .iter()
        .filter_map(|&i| {
            let r = &table.cache.base[i];
            Some(
                r.row(&state.open_libraries)?
                    .internal_pn
                    .as_str()
                    .to_owned(),
            )
        })
        .collect();
    pns.sort();
    pns
}

fn values_of(state: &LibraryState, column: &ColumnKey) -> Vec<(String, usize)> {
    state
        .components_panel
        .table
        .cache
        .text_columns
        .iter()
        .find(|c| c.column == *column)
        .map(|c| c.values.iter().map(|v| (v.key.clone(), v.count)).collect())
        .unwrap_or_default()
}

fn active_count(state: &LibraryState) -> usize {
    state
        .components_panel
        .table
        .filters()
        .map_or(0, |f| f.active_count())
}

/// A text column lists its values with their part counts, "Not set" last;
/// a column with no text, a measurement and the part number are not
/// offered.
#[test]
fn text_columns_list_their_values_and_counts() {
    let mut state = parts();
    show(&mut state, "capacitor");
    assert_eq!(
        values_of(&state, &ColumnKey::param("package")),
        [("0402".into(), 2), ("0603".into(), 2), (String::new(), 1)]
    );
    assert_eq!(
        values_of(&state, &ColumnKey::Manufacturer),
        [("mfr".into(), 5)]
    );
    let offered: Vec<_> = state
        .components_panel
        .table
        .cache
        .text_columns
        .iter()
        .map(|c| c.column.clone())
        .collect();
    assert!(
        !offered.contains(&ColumnKey::param("value")),
        "a measurement"
    );
    assert!(
        !offered.contains(&ColumnKey::param("dielectric")),
        "no text"
    );
    assert!(!offered.contains(&ColumnKey::PartNumber));
}

/// A measured column offers no chips even when some of its cells are
/// unparsed text.
#[test]
fn a_measured_column_with_some_text_cells_offers_no_chips() {
    let mut state = library_with(vec![
        capacitor("C1", 100e-9, 16.0, "0402"),
        super::test_fixture::part(
            "C2",
            "capacitor",
            vec![(
                "value".into(),
                signex_library::ParamValue::Text("open".into()),
            )],
        ),
    ]);
    show(&mut state, "capacitor");
    assert!(values_of(&state, &ColumnKey::param("value")).is_empty());
    assert!(!values_of(&state, &ColumnKey::param("package")).is_empty());
}

/// A rebuild drops the picks the rows no longer hold, and a column left
/// with none; the picks still held stay.
#[test]
fn a_rebuild_drops_the_picked_chips_the_rows_no_longer_hold() {
    let mut state = parts();
    show(&mut state, "capacitor");
    apply(&mut state, chip("package", "0402"));
    apply(&mut state, chip("package", "gone"));
    apply(&mut state, chip("no_such_column", "x"));
    assert_eq!(active_count(&state), 2);

    state.data_version += 1;
    state.sync_view_caches();

    let filters = state.components_panel.table.filters().expect("filters");
    let picks: Vec<(&str, Vec<&str>)> = filters
        .text
        .iter()
        .map(|(c, v)| (c.as_str(), v.iter().map(String::as_str).collect()))
        .collect();
    assert_eq!(picks, [("package", vec!["0402"])]);
    assert_eq!(shown_parts(&state), ["C1", "C2"]);
}

/// Chips of one column are alternatives; the part passes when it holds any
/// of them. Pressing a picked chip again drops it.
#[test]
fn chips_of_a_column_are_alternatives_and_toggle() {
    let mut state = parts();
    show(&mut state, "capacitor");
    assert_eq!(shown_parts(&state).len(), 5);

    apply(&mut state, chip("package", "0402"));
    assert_eq!(shown_parts(&state), ["C1", "C2"]);
    assert_eq!(active_count(&state), 1);

    apply(&mut state, chip("package", "0603"));
    assert_eq!(shown_parts(&state), ["C1", "C2", "C3", "C4"]);
    assert_eq!(
        active_count(&state),
        1,
        "two chips of one column are one filter"
    );

    apply(&mut state, chip("package", ""));
    assert_eq!(shown_parts(&state).len(), 5, "Not set is a chip too");

    apply(&mut state, chip("package", "0402"));
    apply(&mut state, chip("package", "0603"));
    assert_eq!(shown_parts(&state), ["C5"]);

    apply(&mut state, chip("package", ""));
    assert_eq!(active_count(&state), 0);
    assert_eq!(shown_parts(&state).len(), 5);
}

/// Chips of different columns narrow each other; Clear filters drops them
/// all; the chips are kept per category for the session.
#[test]
fn chips_of_two_columns_narrow_and_clear_filters_drops_them() {
    let mut state = parts();
    show(&mut state, "capacitor");
    apply(&mut state, chip("package", "0402"));
    apply(&mut state, chip("row:manufacturer", "mfr"));
    assert_eq!(shown_parts(&state), ["C1", "C2"]);
    assert_eq!(active_count(&state), 2);

    apply(&mut state, chip("row:manufacturer", "nobody"));
    apply(&mut state, chip("row:manufacturer", "mfr"));
    assert!(shown_parts(&state).is_empty());

    show(&mut state, "resistor");
    assert_eq!(shown_parts(&state), ["R1"], "another category has its own");
    show(&mut state, "capacitor");
    assert!(shown_parts(&state).is_empty(), "the chips stayed");

    apply(&mut state, M::FiltersCleared);
    assert_eq!(shown_parts(&state).len(), 5);
}

/// A chip is case-folded and trimmed: two spellings are one chip.
#[test]
fn a_chip_matches_the_text_without_case() {
    let mut state = library_with(vec![
        capacitor("C1", 1e-6, 16.0, "SOT-23 "),
        capacitor("C2", 1e-6, 16.0, "sot-23"),
        capacitor("C3", 1e-6, 16.0, "0402"),
    ]);
    show(&mut state, "capacitor");
    assert_eq!(
        values_of(&state, &ColumnKey::param("package")),
        [("0402".into(), 1), ("sot-23".into(), 2)]
    );
    apply(&mut state, chip("package", "sot-23"));
    assert_eq!(shown_parts(&state), ["C1", "C2"]);
}

#[test]
fn the_footprint_view_switch_is_set_and_defaults_to_2d() {
    let mut state = parts();
    assert_eq!(
        state.components_panel.table.footprint_view,
        FootprintView::Flat
    );
    apply(&mut state, M::FootprintViewPicked(FootprintView::Isometric));
    assert_eq!(
        state.components_panel.table.footprint_view,
        FootprintView::Isometric
    );
    apply(&mut state, M::FootprintViewPicked(FootprintView::Flat));
    assert_eq!(
        state.components_panel.table.footprint_view,
        FootprintView::Flat
    );
}

/// Details lists each document that has a link or file, keyed by its place
/// among the row's documents, and finds the Datasheet and Distributor
/// targets: the primary document, and the first web link a listing has.
#[test]
fn details_find_the_documents_and_the_distributor_page() {
    let mut row = capacitor("C1", 1e-6, 16.0, "0402");
    row.set_documents(vec![
        DatasheetDoc::new("", DatasheetRef::default()),
        DatasheetDoc::new("Package drawing", DatasheetRef::url("https://x.test/p.pdf")),
        DatasheetDoc::new("", DatasheetRef::url("https://x.test/a.pdf")),
    ]);
    let mut script = DistributorListing::new("Shop A", "A-1");
    script.url = Some("javascript:alert(1)".into());
    let mut page = DistributorListing::new("Shop B", "B-1");
    page.url = Some(" https://shop.test/b-1 ".into());
    row.supply = vec![DistributorListing::new("Shop C", "C-1"), script, page];
    let mut state = library_with(vec![row]);
    show(&mut state, "capacitor");
    state.components_panel.selected = Some(key_of(&state, "C1"));
    state.sync_view_caches();
    let details = &state.components_panel.table.cache.details;
    assert!(!details.has_datasheet, "the primary slot is empty");
    let refs: Vec<_> = details
        .references
        .iter()
        .map(|r| (r.index, r.label.as_str()))
        .collect();
    assert_eq!(refs, [(1, "Package drawing"), (2, "https://x.test/a.pdf")]);
    assert_eq!(
        details.distributor_page.as_deref(),
        Some("https://shop.test/b-1")
    );
}
