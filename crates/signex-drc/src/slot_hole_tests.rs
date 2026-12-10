//! #3128: an exact slot is checked as the slot it cuts: its annular ring
//! against its own reach and its spacing to other holes from its ends.

use signex_types::pcb::{DrillDef, PadType, PcbBoard, Point};
use signex_types::pcb_drill_slot::DrillSlot;
use signex_types::violation::Severity;

use super::tests::{board, footprint, pad, via};
use super::*;

fn rule(limits: Vec<Limit>) -> UserRule {
    UserRule {
        name: "holes".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits,
    }
}

fn report(b: &PcbBoard, limits: Vec<Limit>) -> DrcReport {
    let rules = DrcRules::new(200_000).with_user_rules(b, &[], vec![rule(limits)]);
    run(b, &rules)
}

/// A 3 x 1.5 mm plated pad with a 0.8 mm drill; `slot` long along x when
/// given, round otherwise.
fn slotted_board(slot: Option<f64>, vias: Vec<signex_types::pcb::Via>) -> PcbBoard {
    let mut p = pad(1, (0.0, 0.0), 1, PadType::Thru, "TopCopper");
    p.size = Point::new(3.0, 1.5);
    p.drill = Some(DrillDef {
        diameter: 0.8,
        shape: if slot.is_some() { "oval" } else { "" }.into(),
        slot: slot.map(|length| DrillSlot {
            length,
            rotation: 0.0,
        }),
    });
    board(vec![footprint(1, vec![p])], vec![], vias)
}

#[test]
fn a_slot_reads_its_annular_ring_at_its_ends() {
    let ring = || vec![Limit::MinAnnularRing(300_000)];
    // Round: (1.5 - 0.8) / 2 = 0.35 mm across, no finding.
    let round = report(&slotted_board(None, vec![]), ring());
    assert_eq!(round.count(ViolationKind::AnnularRing), 0);
    // A 2.6 mm slot leaves 1.5 - 0.9 - 0.4 = 0.2 mm at each end.
    let found = report(&slotted_board(Some(2.6), vec![]), ring());
    let v = found
        .violations
        .iter()
        .find(|v| v.kind == ViolationKind::AnnularRing)
        .expect("the slot's end ring is too thin");
    assert_eq!(v.measured_nm, 200_000);
}

#[test]
fn a_slot_is_spaced_from_other_holes_by_its_ends() {
    let spacing = || vec![Limit::MinHoleToHole(500_000)];
    let near = || vec![via(2, (1.8, 0.0), 2)];
    // Round: the via sits 1.8 - 0.15 - 0.4 = 1.25 mm from the drill.
    let round = report(&slotted_board(None, near()), spacing());
    assert_eq!(round.count(ViolationKind::HoleToHole), 0);
    // The 2.6 mm slot ends 1.3 mm out: 1.8 - 0.15 - 1.3 = 0.35 mm.
    let found = report(&slotted_board(Some(2.6), near()), spacing());
    let v = found
        .violations
        .iter()
        .find(|v| v.kind == ViolationKind::HoleToHole)
        .expect("the via is too near the slot's end");
    assert_eq!(v.measured_nm, 350_000);
}

/// #3764: a via or pad whose drill does not convert is listed as skipped
/// by the hole checks, not left out unsaid.
#[test]
fn a_hole_whose_drill_does_not_convert_is_listed_as_skipped() {
    let mut v = via(2, (5.0, 0.0), 2);
    v.drill = f64::NAN;
    let mut b = slotted_board(None, vec![v]);
    if let Some(drill) = b.footprints[0].pads[0].drill.as_mut() {
        drill.diameter = f64::NAN;
    }
    let found = report(&b, vec![Limit::MinHoleSize(100_000)]);
    let mut skipped: Vec<ItemRef> = found.skipped.iter().map(|r| r.item).collect();
    skipped.sort_unstable();
    let pad = &b.footprints[0];
    let expected = [
        ItemRef::Pad {
            footprint: pad.uuid,
            pad: pad.pads[0].uuid,
        },
        ItemRef::Via(b.vias[0].uuid),
    ];
    assert_eq!(skipped, expected);
}
