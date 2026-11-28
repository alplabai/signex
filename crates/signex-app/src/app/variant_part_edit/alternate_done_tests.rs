//! #3139: the Messages line after an alternate is applied names the part by
//! its part number, else by its value and its row's internal number, else by
//! its value alone; it never leaves the part out.

use super::update::alternate_done;
use super::update_tests::alternate;

fn line(mpn: &str, internal_pn: &str, value: &str) -> String {
    let mut candidate = alternate(mpn);
    candidate.internal_pn = internal_pn.to_string();
    candidate.value = value.to_string();
    alternate_done(
        signex_i18n::I18n::en_us_ref(),
        "R1",
        &candidate,
        "Variant 1",
    )
    .replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn a_part_with_a_part_number_is_named_by_it() {
    assert_eq!(
        line("ERJ-2RKF1002X", "RES-0402-10K", "10k"),
        "R1 uses ERJ-2RKF1002X in Variant 1."
    );
}

#[test]
fn a_row_without_a_part_number_is_named_by_its_value_and_row() {
    assert_eq!(
        line("", "RES-0402-10K", "10k"),
        "R1 uses 10k (row RES-0402-10K) in Variant 1."
    );
    assert_eq!(
        line("  ", "RES-0402-10K", ""),
        "R1 uses row RES-0402-10K in Variant 1."
    );
}

#[test]
fn a_row_without_a_part_number_or_internal_number_is_named_by_its_value() {
    assert_eq!(line("", "", "10k"), "R1 uses 10k in Variant 1.");
}

/// Caner (2026-11-28): with no part number, internal number or value the
/// line still says what happened.
#[test]
fn a_row_with_no_part_number_internal_number_or_value_is_the_alternate_part() {
    assert_eq!(
        line(" ", "", " "),
        "R1 uses the alternate part in Variant 1."
    );
}
