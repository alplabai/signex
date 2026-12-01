//! #3136, mockup row 59 (d): the cost of one board of a variant, priced from
//! the BOM's price book at the board quantity; mixed currencies are not
//! added up and parts with no cached price are counted.

use signex_bom::{PriceBook, PriceQuote};
use signex_types::project::{MPN_PARAMETER, RequirementEntry, VariantPart, VariantSettings};
use signex_types::schematic::{InstancePath, SchematicSheet, Symbol};
use uuid::Uuid;

use super::*;
use crate::{ExportContext, ProjectMetadata, SheetSnapshot};

fn quote(currency: &str, breaks: &[(u32, f64)]) -> Vec<PriceQuote> {
    vec![PriceQuote {
        distributor: "D".into(),
        currency: currency.into(),
        stock: Some(10_000),
        breaks: breaks.to_vec(),
        age: "1 d ago".into(),
    }]
}

/// A part fitted in Base and Lite as `fitted` says, placed from
/// `library_row` and listing `mpn`.
fn row(designator: &str, fitted: [bool; 2], library_row: Option<&str>, mpn: &str) -> VariantRow {
    VariantRow {
        designator: designator.into(),
        link: None,
        value: "10k".into(),
        source_value: "10k".into(),
        footprint: "R_0603".into(),
        fitted: fitted.to_vec(),
        parameters: if mpn.is_empty() {
            Vec::new()
        } else {
            vec![("MPN".to_string(), mpn.to_string())]
        },
        overridden: vec![false, false],
        channel: None,
        library_row: library_row.map(str::to_string),
    }
}

fn matrix(rows: Vec<VariantRow>) -> VariantMatrix {
    VariantMatrix {
        variants: vec!["Lite".to_string()],
        rows,
    }
}

/// R1 and R2 from one library row (R2 not fitted in Lite), U1 by its MPN;
/// Lite fits U1 as another MPN through its settings.
fn priced() -> (VariantMatrix, VariantSettings, PriceBook) {
    let matrix = matrix(vec![
        row("R1", [true, true], Some("lib/r"), ""),
        row("R2", [true, false], Some("lib/r"), ""),
        row("U1", [true, true], None, "PART-A"),
    ]);
    let settings = VariantSettings {
        parts: vec![VariantPart {
            variant: "Lite".into(),
            designator: "U1".into(),
            parameters: [("MPN".to_string(), "PART-B".to_string())].into(),
            ..VariantPart::default()
        }],
        ..VariantSettings::default()
    };
    let mut book = PriceBook::default();
    book.by_row
        .insert("lib/r".into(), quote("USD", &[(1, 0.10), (100, 0.04)]));
    book.by_mpn
        .insert(mpn_key("PART-A"), quote("USD", &[(1, 2.00), (50, 1.40)]));
    book.by_mpn
        .insert(mpn_key("PART-B"), quote("USD", &[(1, 1.00)]));
    (matrix, settings, book)
}

fn mpn_key(mpn: &str) -> String {
    signex_bom::mpn_key(mpn)
}

fn per_board(cost: &VariantCost) -> (f64, &str, usize) {
    match cost {
        VariantCost::Priced {
            per_board,
            currency,
            unpriced,
        } => (*per_board, currency.as_str(), *unpriced),
        other => panic!("expected a priced cost, got {other:?}"),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// What a board of `variant` costs at `boards` boards; the variant was read.
fn cost_of(
    (matrix, settings, book): (&VariantMatrix, &VariantSettings, &PriceBook),
    variant: Option<&str>,
    boards: u32,
) -> VariantCost {
    let cost = matrix.cost(settings, variant, book, boards);
    cost.expect("the variant was read")
}

/// 50 boards buy 100 of the R line (the 100 break) and 50 of U1 (the 50
/// break): 4.00 + 70.00 for the build, 1.48 a board. Lite buys 50 of the R
/// line (the 1 break) and its own MPN for U1: 5.00 + 50.00, 1.10 a board.
#[test]
fn a_board_is_priced_at_the_board_quantity() {
    let (matrix, settings, book) = priced();
    let read = (&matrix, &settings, &book);
    let base = cost_of(read, None, 50);
    let (cost, currency, unpriced) = per_board(&base);
    assert!(close(cost, 1.48), "{cost}");
    assert_eq!((currency, unpriced), ("USD", 0));

    let lite = cost_of(read, Some("lite"), 50);
    let (cost, _, _) = per_board(&lite);
    assert!(close(cost, 1.10), "{cost}");

    // One board buys at the first breaks: 2 × 0.10 + 2.00.
    let one = cost_of(read, None, 1);
    assert!(close(per_board(&one).0, 2.20));
    // No boards still prices one.
    assert_eq!(cost_of(read, None, 0), one);
}

#[test]
fn parts_priced_in_two_currencies_are_mixed_not_summed() {
    let (matrix, settings, mut book) = priced();
    book.by_mpn
        .insert(mpn_key("PART-A"), quote("EUR", &[(1, 2.00)]));
    let read = (&matrix, &settings, &book);
    assert_eq!(cost_of(read, None, 1), VariantCost::Mixed { unpriced: 0 });
    // Lite prices U1 as PART-B, in USD like the R line: one currency again.
    assert_eq!(per_board(&cost_of(read, Some("Lite"), 1)).1, "USD");
}

#[test]
fn a_part_with_no_cached_price_is_counted_and_left_out() {
    let (mut matrix, settings, book) = priced();
    matrix.rows.push(row("C1", [true, true], None, "NO-PRICE"));
    matrix.rows.push(row("C2", [true, false], None, ""));
    let read = (&matrix, &settings, &book);
    let base = cost_of(read, None, 1);
    let (cost, _, unpriced) = per_board(&base);
    assert!(close(cost, 2.20), "the priced parts only: {cost}");
    assert_eq!(unpriced, 2, "C1 and C2");
    let lite = cost_of(read, Some("Lite"), 1);
    assert_eq!(per_board(&lite).2, 1, "Lite does not fit C2");

    let empty = PriceBook::default();
    assert_eq!(
        cost_of((&matrix, &settings, &empty), None, 1),
        VariantCost::Unpriced { unpriced: 5 }
    );
}

#[test]
fn a_variant_the_matrix_was_not_read_for_has_no_cost() {
    let (matrix, settings, book) = priced();
    assert_eq!(
        matrix.cost(&settings, Some("Gone"), &book, 1),
        Err(CompareProblem::Unknown("Gone".into()))
    );
}

#[test]
fn the_board_quantity_is_the_first_enabled_bom_cost_requirement() {
    assert_eq!(board_quantity(&[]), 1);
    let off = RequirementEntry::read(serde_json::json!({
        "id": "off", "kind": "bom_cost", "enabled": false,
        "quantity": 10, "currency": "USD", "max_unit_cost": 5
    }));
    let on = RequirementEntry::read(serde_json::json!({
        "id": "cost", "kind": "bom_cost",
        "quantity": 250, "currency": "USD", "max_unit_cost": 5
    }));
    assert_eq!(board_quantity(std::slice::from_ref(&off)), 1);
    assert_eq!(board_quantity(&[off, on]), 250);
}

/// The matrix keeps the library row a part was placed from, keyed as the
/// BOM keys it, so a cost finds the BOM's price.
#[test]
fn a_matrix_row_keeps_the_library_row_of_its_part() {
    let (library, library_row) = (Uuid::from_u128(0x3136), Uuid::from_u128(0x3137));
    let placed = Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: "R1".into(),
        value: "10k".into(),
        library_id: Some(library),
        row_id: Some(library_row),
        ..Default::default()
    };
    let loose = Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: "R2".into(),
        value: "10k".into(),
        ..Default::default()
    };
    let ctx = ExportContext {
        sheets: vec![SheetSnapshot {
            path: "main.snxsch".into(),
            schematic: SchematicSheet {
                symbols: vec![placed, loose],
                ..Default::default()
            },
            sheet_name: "Main".to_string(),
            sheet_number: 1,
            sheet_count: 1,
            placement: InstancePath::root(),
        }],
        metadata: ProjectMetadata::default(),
        netlist: None,
        netlist_sheets: Vec::new(),
        netlist_placements: Vec::new(),
        current_sheet: None,
    };
    let read = variant_matrix(&ctx, &[]);
    let key = signex_bom::library_row_key(&library.to_string(), &library_row.to_string());
    assert_eq!(read.rows[0].library_row.as_deref(), Some(key.as_str()));
    assert_eq!(read.rows[1].library_row, None);
}

// The Variants panel's cost line (#3153) is this cost: its cases follow.

/// R1 (part A) and R2 (part B), by MPN only; Lite leaves R2 out.
fn two_parts() -> VariantMatrix {
    matrix(vec![
        row("R1", [true, true], None, "A"),
        row("R2", [true, false], None, "B"),
    ])
}

fn mpn_book(quotes: &[(&str, Vec<PriceQuote>)]) -> PriceBook {
    let mut book = PriceBook::default();
    for (mpn, quote) in quotes {
        book.by_mpn.insert(mpn_key(mpn), quote.clone());
    }
    book
}

#[test]
fn one_currency_adds_up_the_fitted_parts() {
    let book = mpn_book(&[
        ("A", quote("EUR", &[(1, 0.10)])),
        ("B", quote("EUR", &[(1, 0.25)])),
    ]);
    let (matrix, settings) = (two_parts(), VariantSettings::default());
    let read = (&matrix, &settings, &book);
    let base = cost_of(read, None, 1);
    let (base, currency, unpriced) = per_board(&base);
    assert_eq!((currency, unpriced), ("EUR", 0));
    assert!(close(base, 0.35), "{base}");
    let lite = cost_of(read, Some("Lite"), 1);
    let (lite, _, _) = per_board(&lite);
    assert!(close(lite, 0.10), "{lite}");
}

#[test]
fn two_currencies_are_mixed_and_not_added() {
    let book = mpn_book(&[
        ("A", quote("EUR", &[(1, 0.10)])),
        ("B", quote("USD", &[(1, 0.25)])),
    ]);
    let (matrix, settings) = (two_parts(), VariantSettings::default());
    let read = (&matrix, &settings, &book);
    assert_eq!(cost_of(read, None, 1), VariantCost::Mixed { unpriced: 0 });
    // Lite leaves the USD part out, so it is in one currency.
    assert_eq!(per_board(&cost_of(read, Some("Lite"), 1)).1, "EUR");
}

#[test]
fn no_cached_price_is_no_price() {
    let (matrix, settings) = (two_parts(), VariantSettings::default());
    let empty = PriceBook::default();
    assert_eq!(
        cost_of((&matrix, &settings, &empty), None, 1),
        VariantCost::Unpriced { unpriced: 2 }
    );
}

#[test]
fn a_part_without_a_price_is_counted_as_unpriced() {
    let mut matrix = two_parts();
    matrix.rows.push(row("R3", [true, true], None, ""));
    let book = mpn_book(&[("A", quote("EUR", &[(1, 0.10)]))]);
    let settings = VariantSettings::default();
    let base = cost_of((&matrix, &settings, &book), None, 1);
    let (base, _, unpriced) = per_board(&base);
    // R2 has no cached price and R3 no part number.
    assert_eq!(unpriced, 2);
    assert!(close(base, 0.10), "{base}");
}

/// The board quantity picks the price break: 100 boards buy 100 of part A
/// at the 100 break.
#[test]
fn the_board_quantity_picks_the_price_break() {
    let book = mpn_book(&[("A", quote("EUR", &[(1, 0.10), (100, 0.04)]))]);
    let (matrix, settings) = (two_parts(), VariantSettings::default());
    let read = (&matrix, &settings, &book);
    let one = per_board(&cost_of(read, Some("Lite"), 1)).0;
    let hundred = per_board(&cost_of(read, Some("Lite"), 100)).0;
    assert!(close(one, 0.10), "{one}");
    assert!(close(hundred, 0.04), "{hundred}");
}

/// An alternate part set for the variant is priced by its own part number.
#[test]
fn an_alternate_part_is_priced_by_its_own_part_number() {
    let book = mpn_book(&[
        ("A", quote("EUR", &[(1, 0.10)])),
        ("C", quote("EUR", &[(1, 0.50)])),
    ]);
    let settings = VariantSettings {
        parts: vec![VariantPart {
            variant: "Lite".into(),
            designator: "R1".into(),
            parameters: [(MPN_PARAMETER.to_string(), "C".to_string())].into(),
            ..VariantPart::default()
        }],
        ..VariantSettings::default()
    };
    let matrix = two_parts();
    let lite = cost_of((&matrix, &settings, &book), Some("Lite"), 1);
    let (lite, _, _) = per_board(&lite);
    assert!(close(lite, 0.50), "{lite}");
}

/// The panel shows a variant's cost against Base's only when both are
/// priced in one currency.
#[test]
fn the_difference_from_base_needs_one_currency_on_both_sides() {
    let priced = |per_board: f64, currency: &str| VariantCost::Priced {
        per_board,
        currency: currency.into(),
        unpriced: 0,
    };
    let lite = priced(1.20, "EUR");
    let difference = lite.more_than(&priced(2.30, "eur"));
    assert!(
        difference.is_some_and(|d| close(d, -1.10)),
        "{difference:?}"
    );
    assert_eq!(lite.more_than(&priced(2.30, "USD")), None);
    assert_eq!(lite.more_than(&VariantCost::Mixed { unpriced: 0 }), None);
    assert_eq!(VariantCost::Unpriced { unpriced: 1 }.more_than(&lite), None);
}

/// A side with a part left out for want of a price has no difference from
/// Base: the sum it would be told against is not the whole board.
#[test]
fn a_side_with_an_unpriced_part_has_no_difference_from_base() {
    let priced = |per_board: f64, unpriced: usize| VariantCost::Priced {
        per_board,
        currency: "EUR".into(),
        unpriced,
    };
    assert_eq!(priced(1.20, 1).more_than(&priced(2.30, 0)), None);
    assert_eq!(priced(1.20, 0).more_than(&priced(2.30, 2)), None);
    assert!(priced(1.20, 0).more_than(&priced(2.30, 0)).is_some());
}
