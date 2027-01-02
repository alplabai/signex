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

/// The marked pour alone, with `sketch` as its board sketch.
fn with_sketch(sketch: signex_types::pcb_sketch::BoardSketch) -> PcbBoard {
    let mut b = board(vec![], vec![], vec![]);
    b.zones = vec![marked_pour()];
    b.sketch = Some(sketch);
    b
}

/// A top copper keepout over `corners` forbidding `forbids`.
fn keepout_over(
    corners: Vec<Point>,
    forbids: signex_types::sketch::attr::KeepoutKinds,
) -> signex_types::pcb_sketch::BoardSketch {
    use signex_types::pcb_layer::{CopperLayer, PcbLayer};
    signex_types::pcb_sketch::BoardSketch {
        keepouts: vec![signex_types::pcb_sketch::PcbKeepout {
            uuid: id(4900),
            boundary: corners,
            layers: vec![PcbLayer::Copper(CopperLayer::Top)],
            forbids,
        }],
        ..Default::default()
    }
}

/// The findings of `kind` that name the marked pour.
fn of_the_pour(b: &PcbBoard, kind: ViolationKind) -> Vec<Violation> {
    let names_it = |v: &Violation| {
        (v.items.iter()).any(|i| matches!(i, ItemRef::Zone { zone, .. } if *zone == id(4001)))
    };
    (report_of(b).violations.into_iter())
        .filter(|v| v.kind == kind && names_it(v))
        .collect()
}

/// #4575: stored copper inside a keepout that forbids pours or copper is a
/// finding; a keepout over the pour's area the stored copper leaves empty
/// is none, and neither is the pour once it fills here, cut by the keepout.
#[test]
fn stored_copper_inside_a_pour_or_copper_keepout_is_a_finding() {
    use signex_types::sketch::attr::KeepoutKinds;
    let pours = KeepoutKinds {
        no_pours: true,
        ..KeepoutKinds::default()
    };
    let copper = KeepoutKinds {
        no_copper: true,
        ..KeepoutKinds::default()
    };
    for forbids in [pours, copper] {
        let over = with_sketch(keepout_over(rect(2.0, 1.0, 5.0, 3.0), forbids));
        let found = of_the_pour(&over, ViolationKind::Keepout);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].keepout, Some(id(4900)));
        let empty = with_sketch(keepout_over(rect(2.0, 6.0, 5.0, 8.0), forbids));
        assert!(of_the_pour(&empty, ViolationKind::Keepout).is_empty());
        let mut poured = over.clone();
        poured.zones[0].source_fill = None;
        assert!(of_the_pour(&poured, ViolationKind::Keepout).is_empty());
    }
}

/// #4575: stored copper over an unplated pad's drill, or nearer to it than
/// the pour's clearance, is a clearance finding naming both; a hole beyond
/// the clearance is none, and so is the pour once it fills here.
#[test]
fn stored_copper_over_an_unplated_pad_hole_is_a_finding() {
    use super::tests::{footprint, pad};
    use signex_types::pcb::{DrillDef, PadType};
    let hole_at = |x: f64, y: f64, drill: f64| {
        let mut p = pad(1, (x, y), 0, PadType::NpThru, "TopCopper");
        p.layers = Vec::new();
        p.drill = Some(DrillDef {
            diameter: drill,
            shape: String::new(),
            slot: None,
        });
        let mut b = board(vec![footprint(1, vec![p])], vec![], vec![]);
        b.zones = vec![marked_pour()];
        b
    };
    let over = of_the_pour(&hole_at(5.0, 2.0, 1.0), ViolationKind::Clearance);
    assert_eq!(over.len(), 1, "{over:?}");
    assert_eq!(over[0].measured_nm, 0);
    assert_eq!(over[0].required_nm, 500_000);
    assert!((over[0].items.iter()).any(|i| matches!(i, ItemRef::Pad { .. })));
    // A 0.2 mm drill 0.3 mm above the stored copper's edge: 0.2 mm apart.
    let near = of_the_pour(&hole_at(5.0, 4.3, 0.2), ViolationKind::Clearance);
    assert_eq!(near.len(), 1, "{near:?}");
    assert!((near[0].measured_nm - 200_000).abs() < 1_000, "{near:?}");
    let far = hole_at(5.0, 6.0, 0.2);
    assert!(of_the_pour(&far, ViolationKind::Clearance).is_empty());
    let mut poured = hole_at(5.0, 2.0, 1.0);
    poured.zones[0].source_fill = None;
    assert!(of_the_pour(&poured, ViolationKind::Clearance).is_empty());
}

/// #4575: stored copper over an unplated mounting hole of the board sketch
/// is a finding naming the pour; a plated hole is not tested here.
#[test]
fn stored_copper_over_an_unplated_mounting_hole_is_a_finding() {
    use signex_types::pcb_sketch::{BoardSketch, PcbHole};
    let hole = |plated: bool| BoardSketch {
        holes: vec![PcbHole {
            uuid: id(4901),
            position: Point::new(5.0, 2.0),
            drill: 1.0,
            plated,
            net: None,
            unknown_columns: Default::default(),
        }],
        ..Default::default()
    };
    let found = of_the_pour(&with_sketch(hole(false)), ViolationKind::Clearance);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].items.len(), 1);
    assert_eq!(found[0].measured_nm, 0);
    let plated = with_sketch(hole(true));
    assert!(of_the_pour(&plated, ViolationKind::Clearance).is_empty());
    let mut poured = with_sketch(hole(false));
    poured.zones[0].source_fill = None;
    assert!(of_the_pour(&poured, ViolationKind::Clearance).is_empty());
}
