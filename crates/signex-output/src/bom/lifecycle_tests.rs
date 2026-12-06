//! #1297: a part's library lifecycle reaches the Lifecycle column of every
//! writer; a grouped line shows its worst part and a part with no library
//! row reads Unknown.

use uuid::Uuid;

use super::tests::{context_with, unit_of};
use super::*;
use signex_bom::{LifecycleBook, library_row_key};

const LIBRARY: u128 = 0xA;
const ACTIVE_ROW: u128 = 0xB;
const EOL_ROW: u128 = 0xC;

fn key(row: u128) -> String {
    library_row_key(
        &Uuid::from_u128(LIBRARY).to_string(),
        &Uuid::from_u128(row).to_string(),
    )
}

fn placed(reference: &str, lib_ref: &str, row: u128) -> Symbol {
    Symbol {
        library_id: Some(Uuid::from_u128(LIBRARY)),
        row_id: Some(Uuid::from_u128(row)),
        ..unit_of(reference, lib_ref, 1)
    }
}

fn book() -> LifecycleBook {
    let mut book = LifecycleBook::default();
    book.by_row.insert(key(ACTIVE_ROW), "Active".into());
    book.by_row.insert(key(EOL_ROW), "EOL".into());
    book
}

fn csv_lines(ctx: &ExportContext, opts: &BomOptions) -> Vec<String> {
    let (table, _) = rollup_with_validation(ctx, opts);
    let csv = String::from_utf8(csv_emit(&table, &opts.columns).unwrap()).unwrap();
    csv.trim_start_matches('\u{feff}')
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn the_csv_shows_each_lines_lifecycle_and_unknown_without_a_row() {
    let ctx = context_with(vec![
        placed("R1", "Device:R", ACTIVE_ROW),
        placed("D1", "Device:D", EOL_ROW),
        unit_of("C1", "Device:C", 1),
    ]);
    let opts = BomOptions {
        columns: vec![BomColumn::Designator, BomColumn::Lifecycle],
        lifecycle_book: book(),
        ..BomOptions::default()
    };
    let lines = csv_lines(&ctx, &opts);
    assert_eq!(lines[0], "Designator,Lifecycle");
    assert!(lines.contains(&"R1,Active".to_string()), "{lines:?}");
    assert!(lines.contains(&"D1,EOL".to_string()), "{lines:?}");
    assert!(lines.contains(&"C1,Unknown".to_string()), "{lines:?}");
}

#[test]
fn a_grouped_line_shows_the_worst_state_of_its_parts() {
    // Same part, two library rows: one line, the worse state wins.
    let ctx = context_with(vec![
        placed("R1", "Device:R", ACTIVE_ROW),
        placed("R2", "Device:R", EOL_ROW),
    ]);
    let opts = BomOptions {
        columns: vec![BomColumn::Designator, BomColumn::Lifecycle],
        lifecycle_book: book(),
        ..BomOptions::default()
    };
    let lines = csv_lines(&ctx, &opts);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[1], "\"R1, R2\",EOL");
}

#[test]
fn lifecycle_is_not_in_the_default_columns_and_every_writer_takes_it() {
    assert!(
        !BomOptions::default()
            .columns
            .contains(&BomColumn::Lifecycle)
    );
    let ctx = context_with(vec![placed("R1", "Device:R", ACTIVE_ROW)]);
    let opts = BomOptions {
        columns: vec![BomColumn::Lifecycle],
        lifecycle_book: book(),
        ..BomOptions::default()
    };
    let (table, _) = rollup_with_validation(&ctx, &opts);
    let html = String::from_utf8(html_emit(&table, &opts.columns).unwrap()).unwrap();
    assert!(html.contains("Active"), "{html}");
    assert!(!xlsx_emit(&table, &opts.columns).unwrap().is_empty());
}
