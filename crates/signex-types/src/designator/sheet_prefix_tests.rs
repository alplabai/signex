use super::*;

fn pwr() -> SheetPrefixes {
    SheetPrefixes::new(["PWR".to_owned(), "MCU".to_owned(), "CH2".to_owned()])
}

#[test]
fn a_typed_prefix_is_letters_and_digits_upper_cased() {
    assert_eq!(normalize_sheet_prefix(" pwr "), Ok("PWR".to_owned()));
    assert_eq!(normalize_sheet_prefix("PWR_"), Ok("PWR".to_owned()));
    assert_eq!(normalize_sheet_prefix("ch2"), Ok("CH2".to_owned()));
    assert_eq!(normalize_sheet_prefix(""), Ok(String::new()));
    assert_eq!(normalize_sheet_prefix("  _ "), Ok(String::new()));
    assert_eq!(
        normalize_sheet_prefix("2A"),
        Err(SheetPrefixProblem::NoLeadingLetter)
    );
    for bad in ["P W", "P-1", "A_B", "#PWR", "\u{e9}t"] {
        assert!(normalize_sheet_prefix(bad).is_err(), "{bad:?}");
    }
    assert_eq!(
        normalize_sheet_prefix("ABCDEFGHI"),
        Err(SheetPrefixProblem::TooLong)
    );
    assert_eq!(
        normalize_sheet_prefix("ABCDEFGH"),
        Ok("ABCDEFGH".to_owned())
    );
}

#[test]
fn a_sheet_prefix_is_told_apart_from_a_second_section() {
    assert_eq!(split_sheet_prefix("PWR_R5"), Some(("PWR", "R5")));
    assert_eq!(split_sheet_prefix("CH2_U?"), Some(("CH2", "U?")));
    for none in ["R5", "U1_2", "#PWR_1", "_R1", "PWR_", "2A_R1", "R?"] {
        assert_eq!(split_sheet_prefix(none), None, "{none:?}");
    }
}

/// Caner (2026-12-02): only a stored prefix is read as a sheet prefix, and
/// only under the scheme; `None` answers as the plain helpers do.
#[test]
fn only_a_stored_prefix_under_the_scheme_is_a_sheet_prefix() {
    let p = pwr();
    assert_eq!(p.split("PWR_R5"), Some(("PWR", "R5")));
    assert_eq!(p.split("LED_D1"), None, "LED is not a stored prefix");
    assert_eq!(class_letters("PWR_R5", Some(&p)), "R");
    assert_eq!(class_letters("PWR_R?", Some(&p)), "R");
    assert_eq!(class_letters("LED_D?", Some(&p)), "LED");
    assert_eq!(class_letters("QAC12", Some(&p)), "QAC");
    // Trunk's answers without the scheme.
    assert_eq!(class_letters("PWR_R5", None), "PWR");
    assert_eq!(class_letters("R_TOP", None), "R");
    assert_eq!(class_letters("LED_D?", None), "LED");
}

#[test]
fn a_prefixed_designator_counts_under_its_whole_prefix() {
    let p = pwr();
    assert_eq!(
        split_counted_reference("PWR_R5", Some(&p)),
        ("PWR_R", Some(5))
    );
    assert_eq!(split_counted_reference("PWR_R?", Some(&p)), ("PWR_R", None));
    assert_eq!(split_counted_reference("R12", Some(&p)), ("R", Some(12)));
    assert_eq!(split_counted_reference("U1_2", Some(&p)), ("U", None));
    assert_eq!(split_counted_reference("PWR_R5", None), ("PWR", None));
    assert_eq!(counted_prefix("PWR", "R"), "PWR_R");
    assert_eq!(counted_prefix("", "R"), "R");
    let seeded = seed_counted_prefixes(
        ["PWR_R5", "PWR_R2", "R7", "MCU_C1", "R?", "#PWR4", "LED_D3"],
        Some(&p),
    );
    assert_eq!(seeded.get("PWR_R"), Some(&5));
    assert_eq!(seeded.get("R"), Some(&7));
    assert_eq!(seeded.get("MCU_C"), Some(&1));
    assert_eq!(seeded.len(), 3);
    assert_eq!(p.of_unit(0), "");
    let p = p.with_units(vec!["PWR".to_owned()]);
    assert_eq!((p.of_unit(0), p.of_unit(1)), ("PWR", ""));
}

/// Without the scheme the seed is the plain seed exactly.
#[test]
fn without_the_scheme_the_seed_is_the_plain_seed() {
    let refs = ["R1", "R7", "C3", "R?", "#PWR4", "U1A", "U1_2", "PWR_R5"];
    assert_eq!(
        seed_counted_prefixes(refs, None),
        super::super::seed_counters(refs)
    );
}
