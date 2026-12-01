//! #3377: a part on a closed sheet is found in the parts read as the
//! variant settings find a part, so the board decides it from its sheet.

use signex_types::pcb::SymbolLink;
use signex_types::project::PlacedPart;
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::{VariantMatrix, VariantRow};

fn row(designator: &str, link: Option<SymbolLink>, fitted: &[bool]) -> VariantRow {
    VariantRow {
        designator: designator.to_string(),
        link,
        value: String::new(),
        source_value: String::new(),
        footprint: String::new(),
        fitted: fitted.to_vec(),
        parameters: Vec::new(),
        overridden: vec![false; fitted.len()],
        channel: None,
        library_row: None,
    }
}

/// R1 is DNP in Base and Lite; R2 is fitted in Base, left out of Lite.
fn matrix() -> (VariantMatrix, SymbolLink) {
    let r1 = SymbolLink::new(InstancePath::root(), [Uuid::from_u128(1)]);
    let matrix = VariantMatrix {
        variants: vec!["Lite".to_string()],
        rows: vec![
            row("R1", Some(r1.clone()), &[false, false]),
            row("R2", None, &[true, false]),
        ],
    };
    (matrix, r1)
}

#[test]
fn a_part_is_found_by_its_placed_part_and_read_in_the_column() {
    let (matrix, r1) = matrix();
    // A re-annotated footprint still names R1's placed part.
    let placed = PlacedPart::new("R9", Some(&r1));
    assert_eq!(matrix.sheet_fit(placed, 0), Some(false), "DNP in Base");
    assert_eq!(matrix.sheet_fit(placed, 1), Some(false));
}

#[test]
fn a_part_without_a_placed_part_is_found_by_its_designator() {
    let (matrix, _) = matrix();
    assert_eq!(matrix.sheet_fit(PlacedPart::from("R2"), 0), Some(true));
    assert_eq!(matrix.sheet_fit(PlacedPart::from("R2"), 1), Some(false));
}

#[test]
fn another_placed_part_or_an_unread_column_says_nothing() {
    let (matrix, _) = matrix();
    let other = SymbolLink::new(InstancePath::root(), [Uuid::from_u128(7)]);
    assert_eq!(
        matrix.sheet_fit(PlacedPart::new("R1", Some(&other)), 0),
        None
    );
    assert_eq!(matrix.sheet_fit(PlacedPart::from("R3"), 0), None);
    assert_eq!(matrix.sheet_fit(PlacedPart::from("R2"), 2), None);
}
