//! #3096, mockup row 199: a `#measurement` written with `rows:` gives one
//! reading per row, read by the record's row reader, so the timeline, the
//! lane counts and the badges see each row.

use std::path::Path;

use crate::measurement::{Limit, Tolerance, Verdict, changed_saved_readings, readings};
use crate::report::{measurements_report, timeline_report};
use crate::{BlockId, NotebookSources, Reference};

/// Two rails in the `rows:` form, as mockup row 198 draws a Measurement.
const RAILS: &str = r#"#measurement(
  id: "MEAS-3.1",
  title: [Rails at 2 A load],
  date: "2026-11-17",
  operator: "j.berg",
  rows: (
    (net("+5V"), 5.00, 5%, 4.98),
    (net("+3V3"), 3.300, 2%, 3.310),
  ),
  unit: "V",
)
"#;

fn net(name: &str) -> Reference {
    Reference::Net(name.into())
}

fn power_stage() -> NotebookSources {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../signex-types/tests/corpus/notebook/power-stage.snxnbk");
    let text = std::fs::read_to_string(path).expect("the power-stage fixture");
    NotebookSources::new("power-stage.snxnbk", text)
}

#[test]
fn each_row_is_a_reading_with_its_target_band_and_verdict() {
    let (found, problems) = readings(RAILS);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(found.len(), 2, "one per row, none for the block: {found:?}");
    let id = BlockId::parse("MEAS-3.1");
    for (row, reading) in found.iter().enumerate() {
        assert_eq!(reading.id, id);
        assert_eq!(
            reading.row as usize,
            row + 1,
            "numbered in the order written"
        );
        assert!(reading.in_block);
        assert_eq!(reading.operator, "j.berg", "the block's fields");
        assert_eq!(reading.unit, "V");
        assert_eq!(reading.check().map(|c| c.verdict), Some(Verdict::Pass));
    }
    assert_eq!(found[0].targets, [net("+5V")]);
    assert_eq!(found[1].targets, [net("+3V3")]);
    assert_eq!(
        found[0].limit,
        Some(Limit::Nominal {
            nominal: 5.0,
            tolerance: Tolerance::Percent(5.0),
        })
    );
    assert_eq!(
        found[1].limit,
        Some(Limit::Nominal {
            nominal: 3.3,
            tolerance: Tolerance::Percent(2.0),
        })
    );
    assert_eq!(found[0].value, Some(4.98));
    assert_eq!(found[1].value_text, "3.310", "kept as written");
}

#[test]
fn a_limit_row_follows_the_blocks_own_value_and_names_its_quantity() {
    let text = r#"#measurement(id: "MEAS-2.1", target: net("VBUS"), value: 5.01,
  nominal: 5.0, tolerance: 5%, rows: (("VIN ripple", (max: 30), 41),), unit: "mV")"#;
    let (found, problems) = readings(text);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].row, found[1].row), (1, 2));
    assert_eq!(found[1].quantity, "VIN ripple");
    assert_eq!(found[1].targets, [net("VBUS")], "the block's target");
    assert_eq!(found[1].limit, Some(Limit::Max { max: 30.0 }));
    assert_eq!(found[1].check().map(|c| c.verdict), Some(Verdict::Fail));
    assert!(found.iter().all(|r| r.in_block));
}

#[test]
fn a_planned_block_with_no_rows_stays_one_unchecked_reading() {
    let text = "#measurement(id: \"MEAS-1.1\", status: \"planned\", rows: ())";
    let (found, _) = readings(text);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].value, None);
    assert!(!found[0].in_block, "a reading on its own");
}

#[test]
fn the_measurements_answer_reads_every_row_of_the_fixture() {
    let sources = power_stage();
    let report = measurements_report(&sources);
    let s = report.summary;
    assert_eq!(
        (s.readings, s.pass, s.warn, s.fail, s.unchecked),
        (3, 2, 1, 0, 0),
        "VBUS 4.78 V is 0.03 V inside its 5 % band: Warn"
    );
    let timeline = timeline_report(&sources, &net("VOUT_3V3"), None).timeline;
    assert_eq!(timeline.entries.len(), 1);
    let entry = &timeline.entries[0];
    assert_eq!(entry.value_text, "3.310");
    assert_eq!(entry.unit, "V");
    assert_eq!((entry.row, entry.in_block), (2, true));
    assert_eq!(entry.id, BlockId::parse("MEAS-3.2"));
}

#[test]
fn a_new_reading_beside_a_saved_one_does_not_change_it() {
    let five = "(net(\"+5V\"), 5.00, 5%, 4.98)";
    let three = "(net(\"+3V3\"), 3.300, 2%, 3.310)";
    let block = |rows: &str| format!("#measurement(id: \"MEAS-3.1\", rows: ({rows}), unit: \"V\")");
    let (saved, _) = readings(&block(&format!("{five},")));
    assert!(!saved[0].in_block);
    let (edited, _) = readings(&block(&format!("{five}, {three}")));
    assert!(edited[0].in_block);
    let changed = changed_saved_readings(&saved, &edited);
    assert!(changed.is_empty(), "{changed:?}");
}
