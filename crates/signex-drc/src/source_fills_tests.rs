//! #4540: a pour that holds its source file's fill is checked with that
//! copper as it is; the run names it as a caution, apart from the failed
//! fills, and stays clean.

use signex_i18n::RenderTranslatable;
use signex_types::pcb::{PcbBoard, Point, Zone};
use signex_types::zone_source_fill::SourceFillPiece;

use super::findings::{NoteLevel, run_is_complete, run_notes_by_level};
use super::tests::{board, id, track};
use super::*;

const RULE: i64 = 200_000;

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    vec![
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ]
}

/// A net-1 pour over (0,0)..(10,10) on the top copper whose stored copper
/// is its lower half, (0,0)..(10,4).
fn marked_pour() -> Zone {
    let mut zone: Zone = serde_json::from_value(serde_json::json!({
        "uuid": id(4001), "net": 1, "layer": "TopCopper", "fill_type": "pour",
        "clearance": 0.5,
        "outline": [{"x": 0.0, "y": 0.0}, {"x": 10.0, "y": 0.0}, {"x": 10.0, "y": 10.0}, {"x": 0.0, "y": 10.0}],
    }))
    .expect("a pour");
    zone.source_fill = Some(vec![SourceFillPiece {
        outline: rect(0.0, 0.0, 10.0, 4.0),
        holes: Vec::new(),
    }]);
    zone
}

/// The marked pour and a net-2 track across its upper half, where its own
/// fill would have copper but the stored copper has none.
fn crossed_board() -> PcbBoard {
    let mut b = board(
        vec![],
        vec![track(1, (2.0, 8.0), (8.0, 8.0), 2, "TopCopper")],
        vec![],
    );
    b.zones = vec![marked_pour()];
    b
}

fn report_of(b: &PcbBoard) -> DrcReport {
    run(b, &DrcRules::new(RULE))
}

#[test]
fn a_marked_pour_is_named_as_a_caution_and_the_run_stays_clean() {
    let report = report_of(&crossed_board());
    assert_eq!(report.source_fills, [id(4001)]);
    assert!(report.failed_fills.is_empty());
    assert!(report.is_clean(), "{:?}", report.violations);
    assert_eq!(report.items_not_checked(), 0);
    assert!(run_is_complete(&report));
    let cautions: Vec<String> = (run_notes_by_level(&report).into_iter())
        .filter(|(level, _)| *level == NoteLevel::Caution)
        .map(|(_, note)| note.render_en_us())
        .collect();
    assert_eq!(cautions.len(), 1, "{cautions:?}");
    assert!(cautions[0].contains(&id(4001).to_string()), "{cautions:?}");
    assert!(cautions[0].contains("Repour"), "{cautions:?}");
}

/// The copper check reads the stored copper: a track over the stored
/// copper is a short, one beside it is clear of the pour.
#[test]
fn the_copper_check_reads_the_stored_copper_as_it_is() {
    let b = crossed_board();
    assert!(
        report_of(&b).violations.is_empty(),
        "no stored copper there"
    );
    let mut over = b.clone();
    over.segments[0] = track(1, (2.0, 2.0), (8.0, 2.0), 2, "TopCopper");
    let kinds: Vec<ViolationKind> = report_of(&over).violations.iter().map(|v| v.kind).collect();
    assert!(kinds.contains(&ViolationKind::Short), "{kinds:?}");
    let mut poured = b.clone();
    poured.zones[0].source_fill = None;
    let report = report_of(&poured);
    assert!(report.source_fills.is_empty());
}
