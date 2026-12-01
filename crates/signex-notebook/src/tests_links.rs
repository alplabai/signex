//! #3097, mockup row 198: the Issue a failing Measurement opens, titled
//! from its failing row, for the Measurements the caller wants.

use crate::{BlockId, IsoDate, LimitSide, failing_row, open_failing_measurements_where, scan};

const RAILS: &str = "= Rails\n\
    #measurement(id: \"MEAS-1.1\", title: [Rails], rows: ((net(\"VBUS\"), 5.00, 5%, 4.70), (net(\"+3V3\"), (max: 3.4), 3.5)), unit: \"V\")\n\
    #measurement(id: \"MEAS-1.2\", title: [Ripple], rows: ((\"VIN ripple\", (max: 30), 41),), unit: \"mV\")\n\
    #measurement(id: \"MEAS-1.3\", title: [Fine], rows: ((net(\"VIN\"), 12.0, 5%, 12.0),), unit: \"V\")\n";

fn id(text: &str) -> BlockId {
    BlockId::parse(text).expect("an id")
}

fn today() -> IsoDate {
    IsoDate::parse("2026-11-27").expect("a date")
}

#[test]
fn the_failing_row_names_the_issue_and_the_side_of_its_limit() {
    let (found, _) = scan(RAILS);
    assert_eq!(
        failing_row(&found[0]),
        Some(("VBUS".to_string(), LimitSide::Below)),
        "the first failing row"
    );
    assert_eq!(
        failing_row(&found[1]),
        Some(("VIN ripple".to_string(), LimitSide::Above))
    );
    assert_eq!(failing_row(&found[2]), None, "nothing fails");
}

#[test]
fn only_the_wanted_measurements_open_an_issue_and_each_is_named() {
    let title = |_: &crate::Annotation| "x".to_string();
    let none = open_failing_measurements_where(RAILS, today(), title, |_| false);
    assert_eq!(none, None, "nothing wanted, nothing written");
    let skip_first = |m: &crate::Annotation| m.id != Some(id("MEAS-1.1"));
    let (text, opened) =
        open_failing_measurements_where(RAILS, today(), title, skip_first).expect("one opened");
    assert_eq!(opened, [(id("MEAS-1.2"), id("ISS-1.1"))]);
    let (after, _) = scan(&text);
    let issues: Vec<_> = after
        .iter()
        .filter(|a| a.kind == crate::AnnotationKind::Issue)
        .collect();
    assert_eq!(issues.len(), 1);
    assert!(text.contains("from: \"MEAS-1.2\""), "{text}");
    assert!(!text.contains("from: \"MEAS-1.1\""), "{text}");
}
