//! The sheet grid in the `.snxsch` header (#2874): operand placements snap to
//! it. Written only when it is not the default, so a sheet that never set one
//! re-saves byte for byte (the corpus pins that:
//! `round_trip_corpus::corpus_round_trips_byte_for_byte`).

use super::tests::empty_sheet;
use super::*;
use crate::schematic::{DEFAULT_SHEET_GRID_MM, SchematicSheet};

fn load(text: &str) -> Result<SchematicSheet, FormatError> {
    SnxSchematic::parse(text).map(|file| file.sheet)
}

fn save(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

#[test]
fn a_sheet_grid_other_than_the_default_round_trips() {
    let mut sheet = empty_sheet();
    sheet.grid_mm = 2.54;
    let text = save(&sheet);
    assert!(text.contains("grid_mm = 2.54"), "{text}");
    let again = load(&text).unwrap();
    assert_eq!(again.grid_mm, 2.54);
    assert!(again.unknown.manifest.is_empty(), "{:?}", again.unknown);
    assert_eq!(save(&again), text, "a second save is byte-identical");
}

#[test]
fn the_default_sheet_grid_writes_no_key() {
    let sheet = empty_sheet();
    assert_eq!(sheet.grid_mm, DEFAULT_SHEET_GRID_MM);
    let text = save(&sheet);
    assert!(!text.contains("grid_mm"), "{text}");
}

#[test]
fn a_file_without_a_sheet_grid_reads_as_the_default_grid() {
    let text = save(&empty_sheet());
    let sheet = load(&text).unwrap();
    assert_eq!(sheet.grid_mm, DEFAULT_SHEET_GRID_MM);
    assert_eq!(DEFAULT_SHEET_GRID_MM, 1.27);
}

#[test]
fn a_sheet_grid_of_zero_or_less_does_not_load() {
    let text = save(&empty_sheet());
    for bad in ["0", "0.0", "-1.27"] {
        let with = text.replacen(
            "root_sheet_page",
            &format!("grid_mm = {bad}\nroot_sheet_page"),
            1,
        );
        assert!(with.contains("grid_mm"), "{with}");
        let err = load(&with).expect_err(bad);
        assert!(err.to_string().contains("grid_mm"), "{bad}: {err}");
    }
}
