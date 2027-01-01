//! #4345: the keepout check reads a keepout drawn on the board over the
//! area its zone holds, as picking and the pour fill read it: a
//! self-crossing outline as all it encloses, and its holes open ("a hole is
//! a hole", Caner, 2026-12-27).

use signex_types::pcb::{PcbBoard, Point, Zone};
use signex_types::zone_keepout::KEEPOUT_FILL;

use super::tests::{board, id, via};
use super::*;
use pcb_geom::ItemRef;

const KEEPOUT: u128 = 0x901;

/// A keepout zone on the top keep-out layer with `outline` and `holes`.
fn keepout_zone(outline: &[(f64, f64)], holes: &[&[(f64, f64)]]) -> Zone {
    let ring = |points: &[(f64, f64)]| -> Vec<Point> {
        points.iter().map(|&(x, y)| Point::new(x, y)).collect()
    };
    let mut zone: Zone = serde_json::from_value(serde_json::json!({
        "uuid": id(KEEPOUT), "layer": "TopKeepout", "fill_type": KEEPOUT_FILL
    }))
    .expect("a zone");
    zone.outline = ring(outline);
    zone.holes = holes.iter().map(|hole| ring(hole)).collect();
    zone
}

/// A board with one via at `at` and `zone`.
fn via_and(at: (f64, f64), zone: Zone) -> PcbBoard {
    let mut b = board(vec![], vec![], vec![via(1, at, 0)]);
    b.zones.push(zone);
    b
}

fn keepout_hits(b: &PcbBoard) -> Vec<Violation> {
    run(b, &DrcRules::new(200_000))
        .violations
        .into_iter()
        .filter(|v| v.kind == ViolationKind::Keepout)
        .collect()
}

/// A five-pointed star of radius 10 about (20, 20), each corner joined to
/// the second one on: its centre is enclosed twice.
fn star() -> Vec<(f64, f64)> {
    let corner = |k: usize| {
        let angle = (90.0 + 144.0 * k as f64).to_radians();
        (20.0 + 10.0 * angle.cos(), 20.0 + 10.0 * angle.sin())
    };
    (0..5).map(corner).collect()
}

const SQUARE: [(f64, f64); 4] = [(20.0, 20.0), (30.0, 20.0), (30.0, 30.0), (20.0, 30.0)];
const HOLE: [(f64, f64); 4] = [(23.0, 23.0), (27.0, 23.0), (27.0, 27.0), (23.0, 27.0)];

/// A via in the overlap of a self-crossing keepout's lobes is inside the
/// keepout, as picking reads it. Before, the outline was tested even-odd
/// and the overlap was outside.
#[test]
fn a_via_in_the_lobe_overlap_of_a_self_crossing_keepout_is_reported() {
    let hits = keepout_hits(&via_and((20.0, 20.0), keepout_zone(&star(), &[])));
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].items, vec![ItemRef::Via(id(3001))]);
    assert_eq!(hits[0].keepout, Some(id(KEEPOUT)));
}

/// A via wholly inside a keepout's hole is not in the keepout. Before, the
/// hole was dropped and the via was reported.
#[test]
fn a_via_inside_a_keepouts_hole_is_not_reported() {
    let hits = keepout_hits(&via_and((25.0, 25.0), keepout_zone(&SQUARE, &[&HOLE])));
    assert!(hits.is_empty(), "{hits:?}");
}

/// A via on the keepout's copper around the hole, and one inside a plain
/// keepout with no hole, are reported as before.
#[test]
fn a_via_in_the_keepout_around_a_hole_or_in_a_plain_keepout_is_reported() {
    let around = keepout_hits(&via_and((21.5, 25.0), keepout_zone(&SQUARE, &[&HOLE])));
    assert_eq!(around.len(), 1, "{around:?}");
    let plain = keepout_hits(&via_and((25.0, 25.0), keepout_zone(&SQUARE, &[])));
    assert_eq!(plain.len(), 1, "{plain:?}");
    assert_eq!(plain[0].items, vec![ItemRef::Via(id(3001))]);
}

/// A via that touches the hole's edge meets the keepout: the hole's edge
/// is the keepout's.
#[test]
fn a_via_touching_the_holes_edge_is_reported() {
    let hits = keepout_hits(&via_and((23.1, 25.0), keepout_zone(&SQUARE, &[&HOLE])));
    assert_eq!(hits.len(), 1, "{hits:?}");
}

/// A keepout drawn flat (its corners on one line) encloses no area, and no
/// area holds no copper: it keeps nothing out, so a via on it is not
/// reported, and the run says it was not checked, naming the keepout
/// (Caner, 2026-12-27: "off, with a note"). Before, the line was a thin
/// barrier and the via was reported.
#[test]
fn a_keepout_with_no_area_keeps_nothing_out_and_is_noted() {
    use signex_i18n::RenderTranslatable as _;

    let line = [(20.0, 25.0), (25.0, 25.0), (30.0, 25.0)];
    let report = run(
        &via_and((25.0, 25.0), keepout_zone(&line, &[])),
        &DrcRules::new(200_000),
    );

    let hits: Vec<_> = (report.violations.iter())
        .filter(|v| v.kind == ViolationKind::Keepout)
        .collect();
    assert!(hits.is_empty(), "{hits:?}");
    assert_eq!(
        report.skipped_keepouts,
        vec![SkippedKeepout {
            keepout: id(KEEPOUT),
            reason: crate::KeepoutGap::Geometry(pcb_geom::GeomError::NoArea),
        }]
    );
    let notes: Vec<String> = (super::findings::run_notes(&report).iter())
        .map(|note| note.render_en_us())
        .collect();
    let named = id(KEEPOUT).to_string();
    assert!(
        notes
            .iter()
            .any(|note| note.contains(&named) && note.contains("encloses no area")),
        "{notes:?}"
    );
}
