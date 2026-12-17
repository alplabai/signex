//! The search-word parser and its matching, moved from the Components
//! panel's `query_tests.rs` (#3032).

use signex_i18n::I18n;
use signex_library::{ComponentRow, InternalPn, ManufacturerPart, ParamValue};
use signex_types::quantity::Unit;

use super::*;

fn i18n() -> std::sync::Arc<I18n> {
    I18n::en_us()
}

fn kind(word: &str) -> WordKind {
    let query = SearchQuery::parse(&i18n(), word);
    assert_eq!(query.words().len(), 1, "{word:?} is one word");
    query.words()[0].kind.clone()
}

fn value(word: &str) -> ValueWord {
    match kind(word) {
        WordKind::Value(v) => v,
        other => panic!("{word:?} should be a value word, got {other:?}"),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
}

fn fixture_row(pn: &str, mpn: &str, mfr: &str) -> ComponentRow {
    let mut row = crate::library::component_preview::test_row();
    row.internal_pn = InternalPn::new(pn);
    row.primary_mpn = ManufacturerPart::draft(mfr, mpn);
    row.description = String::new();
    row.parameters.clear();
    row
}

/// A part with `params` as measurements `(name, base value, unit token)`.
fn part(pn: &str, params: &[(&str, f64, &str)]) -> ComponentRow {
    let mut row = fixture_row(pn, "", "");
    for (name, base, unit) in params {
        row.parameters.insert(
            (*name).to_owned(),
            ParamValue::Measurement {
                value: *base,
                unit: (*unit).to_owned(),
            },
        );
    }
    row
}

fn matches(row: &ComponentRow, query: &str) -> bool {
    let i18n = i18n();
    let keys = SearchKeys::of(&i18n, row);
    SearchQuery::parse(&i18n, query)
        .words()
        .iter()
        .all(|w| keys.matches(w))
}

/// The parser stays free of window code and of the panel module, so a
/// headless command can use it.
#[test]
fn the_module_source_has_no_window_toolkit_and_no_panel_import() {
    let source = include_str!("search_words.rs");
    for toolkit in ["iced::", "use iced", "signex_widgets"] {
        assert!(
            !source.contains(toolkit),
            "search_words names the toolkit: {toolkit}"
        );
    }
    assert!(
        !source.contains("crate::panels"),
        "search_words reaches into the panel module"
    );
}

#[test]
fn numbers_with_a_prefix_or_unit_read_as_base_values() {
    for (word, base, unit) in [
        ("100n", 100e-9, None),
        ("0.1u", 0.1e-6, None),
        ("0.1µ", 0.1e-6, None),
        ("100nF", 100e-9, Some(Unit::Farad)),
        ("4k7", 4700.0, None),
        ("4R7", 4.7, Some(Unit::Ohm)),
        ("16V", 16.0, Some(Unit::Volt)),
        ("10%", 10.0, Some(Unit::Percent)),
        ("1M", 1e6, None),
        ("1m", 1e-3, None),
    ] {
        let v = value(word);
        assert!(close(v.base, base), "{word:?}: {} != {base}", v.base);
        assert_eq!(v.unit, unit, "{word:?}");
    }
}

#[test]
fn a_number_and_a_unit_word_join_into_one_value() {
    let query = SearchQuery::parse(&i18n(), "0.1 µF X7R");
    let words = query.words();
    assert_eq!(words.len(), 2);
    assert_eq!(words[0].text, "0.1µF");
    match &words[0].kind {
        WordKind::Value(v) => {
            assert!(close(v.base, 0.1e-6));
            assert_eq!(v.unit, Some(Unit::Farad));
        }
        other => panic!("0.1 µF should be a value word, got {other:?}"),
    }
    assert_eq!(words[1].kind, WordKind::Text);
}

#[test]
fn bare_numbers_and_names_keep_their_kinds() {
    assert_eq!(kind("100"), WordKind::Bare(100.0));
    assert_eq!(kind("0603"), WordKind::Bare(603.0));
    for word in ["ERA", "R-10K", "2N2222", "C-100N", "1.2.3", "-"] {
        assert_eq!(kind(word), WordKind::Text, "{word:?}");
    }
}

#[test]
fn a_value_word_finds_the_same_base_value_in_any_prefix() {
    let cap = part(
        "C1",
        &[("capacitance", 100e-9, "F"), ("voltage", 50.0, "V")],
    );
    for query in [
        "100n", "0.1u", "0.1 µF", "100nF", "100.4n", "50V", "100n 50V",
    ] {
        assert!(matches(&cap, query), "{query:?} should find 100 nF 50 V");
    }
    for query in ["101n", "100nV", "50F", "100p"] {
        assert!(
            !matches(&cap, query),
            "{query:?} should not find 100 nF 50 V"
        );
    }
}

#[test]
fn prefixes_are_case_sensitive() {
    let res = part("R1", &[("resistance", 1e6, "ohm")]);
    assert!(matches(&res, "1M"));
    assert!(matches(&res, "1MΩ"));
    assert!(!matches(&res, "1m"), "1m is milli, not mega");
}

#[test]
fn a_bare_number_matches_every_prefix_and_the_names() {
    let pico = part("C-A", &[("capacitance", 100e-12, "F")]);
    let nano = part("C-B", &[("capacitance", 100e-9, "F")]);
    let micro = part("C-C", &[("capacitance", 10e-6, "F")]);
    let named = part("CAP-0100", &[]);
    assert!(matches(&pico, "100"));
    assert!(matches(&nano, "100"));
    assert!(!matches(&micro, "100"), "10 µF does not show 100");
    assert!(matches(&named, "100"), "the part number holds 100");
}

#[test]
fn text_words_must_all_match() {
    let mut row = fixture_row("C-100N", "GRM21", "Murata");
    row.description = "Ceramic capacitor".into();
    assert!(matches(&row, "murata grm"));
    assert!(matches(&row, "ceramic"), "the description is searched");
    // "tdk" is in no field ("era" was, inside "Ceramic").
    assert!(!matches(&row, "murata tdk"));
}

/// A bare number compares with the number a value displays, through the
/// domain's `Quantity::displayed_number` and `approx_equal` (the search
/// used its own copies before, #2785): the sign is part of it and the
/// 0.5 % tolerance applies, so `-40` finds −40 °C, `40` does not, and
/// `100.4` still finds 100 nF.
#[test]
fn a_bare_number_reads_the_displayed_number_with_its_sign() {
    let row = part(
        "IF-1",
        &[
            ("temp_min", -40.0, "degC"),
            ("temp_max", 125.0, "degC"),
            ("capacitance", 100e-9, "F"),
        ],
    );
    assert!(matches(&row, "-40"));
    assert!(!matches(&row, "40"));
    assert!(matches(&row, "125"));
    assert!(matches(&row, "100.4"));
    assert!(!matches(&row, "101"));
}
