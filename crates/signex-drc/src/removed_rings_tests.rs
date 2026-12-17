//! #3499: where Remove Unused Pad Shapes took a via's ring off, the check
//! measures clearance from the plated barrel (the drill's edge) and reads
//! no annular ring on that layer.

use signex_types::pcb::{DrillDef, LayerDef, LayerSizes, PadType, PcbBoard, Point};
use signex_types::violation::Severity;

use super::tests::{board, footprint, pad, track, via};
use super::*;

const RULE: i64 = 200_000;

fn layer(id: u8, name: &str) -> LayerDef {
    LayerDef {
        id,
        name: name.into(),
        layer_type: "signal".into(),
        display_name: String::new(),
    }
}

/// A net-1 via at (5, 0) (ring 0.3 mm, barrel 0.15 mm) and a net-2 track
/// on Inner 1 at y = 0.5 mm, its copper from 0.375 mm: 0.075 mm from the
/// ring, 0.225 mm from the barrel.
fn crowded(removed: &[&str]) -> PcbBoard {
    let mut v = via(1, (5.0, 0.0), 1);
    v.removed_rings = removed.iter().map(|t| t.to_string()).collect();
    let near = track(1, (0.0, 0.5), (10.0, 0.5), 2, "Inner1Copper");
    board(vec![], vec![near], vec![v])
}

#[test]
fn clearance_is_measured_from_the_barrel_where_the_ring_was_removed() {
    let rules = DrcRules::new(RULE);
    let kept = run(&crowded(&[]), &rules);
    assert_eq!(kept.count(ViolationKind::Clearance), 1, "the old ring");
    let v = kept
        .violations
        .iter()
        .find(|v| v.kind == ViolationKind::Clearance)
        .expect("a clearance finding");
    assert!((74_000..=76_000).contains(&v.measured_nm), "{v:?}");
    let bare = run(&crowded(&["Inner1Copper"]), &rules);
    assert!(bare.is_clean(), "0.225 mm from the barrel: {bare:?}");
    // Another layer's ring stays: the same track on Inner 2 is too close.
    let mut other = crowded(&["Inner1Copper"]);
    other.segments[0].layer = "Inner2Copper".into();
    assert_eq!(run(&other, &rules).count(ViolationKind::Clearance), 1);
}

/// A four-layer board with a via whose inner ring is 0.025 mm wide (0.35
/// mm across a 0.3 mm drill) and 0.15 mm outside.
fn thin_inner_ring(removed: &[&str]) -> PcbBoard {
    let mut v = via(1, (5.0, 0.0), 1);
    v.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: 0.6,
        middle: 0.35,
        bottom: 0.6,
    });
    v.removed_rings = removed.iter().map(|t| t.to_string()).collect();
    let mut b = board(vec![], vec![], vec![v]);
    b.layers = vec![
        layer(0, "TopCopper"),
        layer(1, "Inner1Copper"),
        layer(2, "Inner2Copper"),
        layer(31, "BottomCopper"),
    ];
    b
}

fn ring_findings(b: &PcbBoard) -> usize {
    run_rings(b).count(ViolationKind::AnnularRing)
}

fn run_rings(b: &PcbBoard) -> DrcReport {
    let rule = UserRule {
        name: "rings".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![Limit::MinAnnularRing(100_000)],
    };
    let rules = DrcRules::new(RULE).with_user_rules(b, &[], vec![rule]);
    run(b, &rules)
}

#[test]
fn the_annular_ring_is_not_read_on_a_layer_whose_ring_was_removed() {
    assert_eq!(
        ring_findings(&thin_inner_ring(&[])),
        1,
        "the thin inner ring"
    );
    let bare = thin_inner_ring(&["Inner1Copper", "Inner2Copper"]);
    assert_eq!(ring_findings(&bare), 0, "only the outer rings are left");
    let half = thin_inner_ring(&["Inner1Copper"]);
    assert_eq!(ring_findings(&half), 1, "Inner 2 keeps its thin ring");
}

/// A four-layer board with a 1.6 mm through pad on a 0.8 mm drill whose
/// inner copper is 0.9 mm across: a 0.05 mm ring inside, 0.4 mm outside.
fn thin_inner_pad_ring(removed: &[&str]) -> PcbBoard {
    let mut p = pad(1, (0.0, 0.0), 1, PadType::Thru, "TopCopper");
    p.size = Point::new(1.6, 1.6);
    p.drill = Some(DrillDef {
        diameter: 0.8,
        shape: String::new(),
        slot: None,
    });
    p.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: Point::new(1.6, 1.6),
        middle: Point::new(0.9, 0.9),
        bottom: Point::new(1.6, 1.6),
    });
    p.removed_rings = removed.iter().map(|t| t.to_string()).collect();
    let mut b = board(vec![footprint(1, vec![p])], vec![], vec![]);
    b.layers = vec![
        layer(0, "TopCopper"),
        layer(1, "Inner1Copper"),
        layer(2, "Inner2Copper"),
        layer(31, "BottomCopper"),
    ];
    b
}

#[test]
fn a_pad_reads_its_annular_ring_on_its_thinnest_layer() {
    let thin = run_rings(&thin_inner_pad_ring(&[]));
    let v = thin
        .violations
        .iter()
        .find(|v| v.kind == ViolationKind::AnnularRing)
        .expect("the thin inner ring");
    assert_eq!(v.measured_nm, 50_000);
    let bare = thin_inner_pad_ring(&["Inner1Copper", "Inner2Copper"]);
    assert_eq!(ring_findings(&bare), 0, "only the outer rings are left");
}
