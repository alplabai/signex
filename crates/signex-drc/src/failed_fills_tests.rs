//! #4013: a pour whose fill could not be computed has no copper to check,
//! so the run names it with its reason and is not clean. A shelved or
//! unfilled pour, and a fill that computed and holds no copper, are not
//! failures and leave the run as it was.

use std::collections::BTreeMap;

use pcb_geom::{FailedFill, Unfilled};
use serde_json::{Map, json};
use signex_i18n::{I18n, RenderTranslatable};
use signex_types::output_job::ValidateOutcome;
use signex_types::pcb::{PcbBoard, Point, Zone};

use super::findings::{NoteLevel, check_report, run_notes, run_notes_by_level};
use super::tests::{board, id};
use super::*;

const RULE: i64 = 200_000;

/// A net-1 pour on `layer` over `(x0, y0)..(x1, y1)` mm.
fn pour(n: u128, layer: &str, rect: (f64, f64, f64, f64)) -> Zone {
    let (x0, y0, x1, y1) = rect;
    serde_json::from_value(json!({
        "uuid": id(4000 + n), "net": 1, "layer": layer, "fill_type": "pour",
        "clearance": 0.5,
        "outline": [{"x": x0, "y": y0}, {"x": x1, "y": y0}, {"x": x1, "y": y1}, {"x": x0, "y": y1}],
    }))
    .expect("a pour")
}

/// `zone` hatched finer than the fill draws (as `zone_fill::shape_tests`
/// does it): its fill fails with `Unfilled::Hatch`.
fn too_fine(zone: Zone) -> Zone {
    Zone {
        fill_mode: signex_types::zone_pour_shape::PourFillMode::Hatched,
        hatch_width: 0.000_001,
        hatch_gap: 0.000_001,
        ..zone
    }
}

/// A pour whose outline has two corners: its fill fails with
/// `Unfilled::Outline`.
fn no_outline(zone: Zone) -> Zone {
    Zone {
        outline: zone.outline[..2].to_vec(),
        ..zone
    }
}

fn failed(n: u128, why: Unfilled) -> FailedFill {
    FailedFill {
        zone: id(4000 + n),
        why,
    }
}

fn with_zones(zones: Vec<Zone>) -> PcbBoard {
    let mut b = board(vec![], vec![], vec![]);
    b.zones = zones;
    b
}

fn report_of(b: &PcbBoard) -> DrcReport {
    run(b, &DrcRules::new(RULE))
}

#[test]
fn a_failed_hatch_pour_alone_leaves_the_run_not_clean_and_names_it() {
    let b = with_zones(vec![too_fine(pour(1, "TopCopper", (0.0, 0.0, 10.0, 10.0)))]);
    let report = report_of(&b);
    assert_eq!(report.failed_fills, [failed(1, Unfilled::Hatch)]);
    assert!(!report.is_clean());
    assert_eq!(report.items_not_checked(), 1);
    let said: Vec<String> = (run_notes_by_level(&report).into_iter())
        .filter(|(level, _)| *level == NoteLevel::Incomplete)
        .map(|(_, note)| note.render_en_us())
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains(&id(4001).to_string()), "{said:?}");
    assert!(said[0].contains("hatch"), "{said:?}");
}

#[test]
fn a_failed_hatch_pour_beside_a_solid_zone_still_leaves_the_run_not_clean() {
    let b = with_zones(vec![
        pour(1, "TopCopper", (0.0, 0.0, 10.0, 10.0)),
        too_fine(pour(2, "BottomCopper", (0.0, 0.0, 10.0, 10.0))),
    ]);
    let report = report_of(&b);
    assert_eq!(report.failed_fills, [failed(2, Unfilled::Hatch)]);
    assert!(!report.is_clean());
}

#[test]
fn every_failed_pour_is_listed_and_the_filled_ones_are_not() {
    let b = with_zones(vec![
        pour(1, "TopCopper", (0.0, 0.0, 10.0, 10.0)),
        too_fine(pour(2, "BottomCopper", (0.0, 0.0, 10.0, 10.0))),
        pour(3, "BottomCopper", (20.0, 0.0, 30.0, 10.0)),
        no_outline(pour(4, "TopCopper", (20.0, 0.0, 30.0, 10.0))),
    ]);
    let report = report_of(&b);
    assert_eq!(
        report.failed_fills,
        [failed(2, Unfilled::Hatch), failed(4, Unfilled::Outline)]
    );
    assert_eq!(run_notes(&report).len(), 2);
}

#[test]
fn a_shelved_or_unfilled_pour_is_no_failure_and_the_run_stays_clean() {
    let shelved = Zone {
        shelved: true,
        ..too_fine(pour(1, "TopCopper", (0.0, 0.0, 10.0, 10.0)))
    };
    let unfilled = Zone {
        unfilled: true,
        ..too_fine(pour(2, "BottomCopper", (0.0, 0.0, 10.0, 10.0)))
    };
    let report = report_of(&with_zones(vec![shelved, unfilled]));
    assert!(report.failed_fills.is_empty(), "{:?}", report.failed_fills);
    assert!(report.is_clean(), "{report:?}");
}

/// A pour outside the board outline fills, with no copper: that is a
/// computed result, not a failure.
#[test]
fn a_fill_that_computed_and_holds_no_copper_is_no_failure() {
    let mut b = with_zones(vec![
        pour(1, "TopCopper", (60.0, 60.0, 70.0, 70.0)),
        too_fine(pour(2, "TopCopper", (10.0, 10.0, 20.0, 20.0))),
    ]);
    b.outline = vec![
        Point::new(0.0, 0.0),
        Point::new(50.0, 0.0),
        Point::new(50.0, 50.0),
        Point::new(0.0, 50.0),
    ];
    let fills = pcb_geom::zone_fills(&b);
    assert!(fills.of(0).is_some_and(|f| f.pieces.is_empty()), "empty");
    assert_eq!(fills.unfilled(1), Some(Unfilled::Hatch), "failed");
    let report = report_of(&b);
    assert_eq!(report.failed_fills, [failed(2, Unfilled::Hatch)]);
}

/// Validate (and `check_drc`, `signex-batch`): the failed pour is an
/// incomplete note, so the DRC fails Validate as a check that did not
/// cover the board.
#[test]
fn validate_fails_a_run_with_a_failed_fill() {
    let b = with_zones(vec![too_fine(pour(1, "TopCopper", (0.0, 0.0, 10.0, 10.0)))]);
    let check = check_report(
        &report_of(&b),
        &b,
        &BTreeMap::new(),
        "/p/board.snxpcb",
        Vec::new(),
        Map::new(),
        &*I18n::en_us(),
    );
    assert!(check.findings.is_empty());
    assert_eq!(check.warnings.len(), 1, "{:?}", check.warnings);
    assert!(check.warnings[0].contains(&id(4001).to_string()));
    // #4141: the same note, typed by its catalog id for an edit's answer.
    assert_eq!(check.gaps.len(), 1, "{:?}", check.gaps);
    assert_eq!(check.gaps[0].code, "drc-note-pour-not-filled");
    assert_eq!(check.gaps[0].message, check.warnings[0]);
    let mut outcome = ValidateOutcome::default();
    outcome.add("drc", "DRC", check);
    outcome.finish();
    assert_eq!(outcome.failing, vec!["drc"], "{outcome:?}");
}

/// A board whose pours all fill: no failure, the same clean run.
#[test]
fn a_board_whose_fills_all_compute_reports_as_before() {
    let b = with_zones(vec![pour(1, "TopCopper", (0.0, 0.0, 10.0, 10.0))]);
    let report = report_of(&b);
    assert!(report.failed_fills.is_empty());
    assert!(report.is_clean(), "{report:?}");
}
