//! #3153: the Variants panel's cost line prices the fitted parts from the
//! BOM's price book at the board quantity, and says "mixed" rather than
//! adding up two currencies (Caner, 2026-11-30).

use std::collections::BTreeMap;

use signex_output::bom::{PriceBook, PriceQuote, mpn_key};
use signex_output::{VariantMatrix, VariantRow};
use signex_types::project::{MPN_PARAMETER, VariantPart, VariantSettings};

use super::{VariantCost, variant_cost};

/// A part fitted per column (Base, Lite), with `mpn` in its MPN field.
fn part(designator: &str, mpn: Option<&str>, fitted: [bool; 2]) -> VariantRow {
    VariantRow {
        designator: designator.into(),
        link: None,
        value: "10k".into(),
        source_value: "10k".into(),
        footprint: "R_0603".into(),
        fitted: fitted.to_vec(),
        parameters: mpn
            .map(|mpn| vec![("MPN".to_string(), mpn.to_string())])
            .unwrap_or_default(),
        overridden: vec![false; 2],
        channel: None,
    }
}

/// R1 (part A) and R2 (part B) fitted in Base; Lite leaves R2 out.
fn matrix() -> VariantMatrix {
    VariantMatrix {
        variants: vec!["Lite".into()],
        rows: vec![
            part("R1", Some("A"), [true, true]),
            part("R2", Some("B"), [true, false]),
        ],
    }
}

fn quote(currency: &str, breaks: &[(u32, f64)]) -> PriceQuote {
    PriceQuote {
        distributor: "DigiKey".into(),
        currency: currency.into(),
        stock: None,
        breaks: breaks.to_vec(),
        age: String::new(),
    }
}

fn book(quotes: &[(&str, PriceQuote)]) -> PriceBook {
    let mut book = PriceBook::default();
    for (mpn, quote) in quotes {
        book.by_mpn.insert(mpn_key(mpn), vec![quote.clone()]);
    }
    book
}

fn known(cost: Option<VariantCost>) -> (String, f64, usize) {
    match cost {
        Some(VariantCost::Known {
            currency,
            per_board,
            unpriced,
        }) => (currency, per_board, unpriced),
        other => panic!("not a known cost: {other:?}"),
    }
}

#[test]
fn one_currency_adds_up_the_fitted_parts() {
    let book = book(&[
        ("A", quote("EUR", &[(1, 0.10)])),
        ("B", quote("EUR", &[(1, 0.25)])),
    ]);
    let settings = VariantSettings::default();
    let (currency, base, unpriced) = known(variant_cost(&matrix(), &settings, None, &book, 1));
    assert_eq!((currency.as_str(), unpriced), ("EUR", 0));
    assert!((base - 0.35).abs() < 1e-9, "{base}");
    let (_, lite, _) = known(variant_cost(&matrix(), &settings, Some("Lite"), &book, 1));
    assert!((lite - 0.10).abs() < 1e-9, "{lite}");
}

#[test]
fn two_currencies_are_mixed_and_not_added() {
    let book = book(&[
        ("A", quote("EUR", &[(1, 0.10)])),
        ("B", quote("USD", &[(1, 0.25)])),
    ]);
    let settings = VariantSettings::default();
    assert_eq!(
        variant_cost(&matrix(), &settings, None, &book, 1),
        Some(VariantCost::Mixed)
    );
    // Lite leaves the USD part out, so it is in one currency.
    let (currency, _, _) = known(variant_cost(&matrix(), &settings, Some("Lite"), &book, 1));
    assert_eq!(currency, "EUR");
}

#[test]
fn no_cached_price_is_no_price() {
    let settings = VariantSettings::default();
    assert_eq!(
        variant_cost(&matrix(), &settings, None, &PriceBook::default(), 1),
        Some(VariantCost::NoPrice)
    );
}

#[test]
fn a_part_without_a_price_is_counted_as_unpriced() {
    let mut matrix = matrix();
    matrix.rows.push(part("R3", None, [true, true]));
    let book = book(&[("A", quote("EUR", &[(1, 0.10)]))]);
    let settings = VariantSettings::default();
    let (_, base, unpriced) = known(variant_cost(&matrix, &settings, None, &book, 1));
    // R2 has no cached price and R3 no part number.
    assert_eq!(unpriced, 2);
    assert!((base - 0.10).abs() < 1e-9, "{base}");
}

/// The board quantity picks the price break: 100 boards buy 100 of part A
/// at the 100 break.
#[test]
fn the_board_quantity_picks_the_price_break() {
    let book = book(&[("A", quote("EUR", &[(1, 0.10), (100, 0.04)]))]);
    let settings = VariantSettings::default();
    let (_, one, _) = known(variant_cost(&matrix(), &settings, Some("Lite"), &book, 1));
    let (_, hundred, _) = known(variant_cost(&matrix(), &settings, Some("Lite"), &book, 100));
    assert!((one - 0.10).abs() < 1e-9, "{one}");
    assert!((hundred - 0.04).abs() < 1e-9, "{hundred}");
}

/// An alternate part set for the variant is priced by its own part number.
#[test]
fn an_alternate_part_is_priced_by_its_own_part_number() {
    let book = book(&[
        ("A", quote("EUR", &[(1, 0.10)])),
        ("C", quote("EUR", &[(1, 0.50)])),
    ]);
    let settings = VariantSettings {
        parts: vec![VariantPart {
            variant: "Lite".into(),
            designator: "R1".into(),
            parameters: BTreeMap::from([(MPN_PARAMETER.to_string(), "C".to_string())]),
            ..VariantPart::default()
        }],
        ..VariantSettings::default()
    };
    let (_, lite, _) = known(variant_cost(&matrix(), &settings, Some("Lite"), &book, 1));
    assert!((lite - 0.50).abs() < 1e-9, "{lite}");
}
