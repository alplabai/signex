//! #4155: a solid zone's copper is the area its outline encloses under the
//! non-zero rule, as the Gerbers write it. A five-pointed star drawn as one
//! self-crossing ring encloses its centre twice; a crossing count would
//! call the centre outside and miss a short there.

use pcb_geom::layer_mask;
use serde_json::json;
use signex_types::pcb::{PcbBoard, Point, Zone};

use super::solid_zone_tests::{copper_findings, is_solid, naming, solid, with_zones};
use super::tests::{board, id, via};
use super::*;

const RULE: i64 = 200_000;

/// The corners of a five-pointed star of radius `radius` mm round the
/// origin, in drawing order: each corner joined to the second one on, so
/// the ring crosses itself and encloses the centre twice.
fn star_corners(radius: f64) -> Vec<(f64, f64)> {
    (0..5)
        .map(|k| {
            let angle = (90.0 + 144.0 * f64::from(k)).to_radians();
            (radius * angle.cos(), radius * angle.sin())
        })
        .collect()
}

/// A Solid Region of `net` on top with the corners `corners`, zone `n`.
fn region(n: u128, net: u32, corners: &[(f64, f64)]) -> Zone {
    let outline: Vec<_> = (corners.iter())
        .map(|&(x, y)| json!({"x": x, "y": y}))
        .collect();
    serde_json::from_value(json!({
        "uuid": id(5000 + n), "net": net, "layer": "TopCopper", "fill_type": "solid",
        "outline": outline,
    }))
    .expect("a solid region")
}

/// A star of `star_net` (1 is GND) and radius 10 mm, zone 1, round a via
/// of `via_net` at its centre, and the zones `more`.
fn star_round_a_via(star_net: u32, via_net: u32, more: Vec<Zone>) -> PcbBoard {
    let mut zones = vec![region(1, star_net, &star_corners(10.0))];
    zones.extend(more);
    with_zones(
        board(vec![], vec![], vec![via(1, (0.0, 0.0), via_net)]),
        zones,
    )
}

/// The one short of `report`, between the via and the star; it fails when
/// there is none or more than one.
fn the_via_short(report: &DrcReport) -> &Violation {
    let shorts = naming(report, ViolationKind::Short, 1);
    assert_eq!(shorts.len(), 1, "{:?}", report.violations);
    let short = shorts[0];
    assert!(short.items.contains(&ItemRef::Via(id(3001))), "{short:?}");
    assert_eq!(short.layers, layer_mask(std::iter::once("TopCopper")));
    short
}

/// A second GND Fill on the layer, as a board with more GND copper has it:
/// the Gerbers merge the two and fill the star's centre over the via.
#[test]
fn a_gnd_star_with_a_second_gnd_fill_shorts_a_vcc_via_at_its_centre() {
    let fill = solid(2, 1, "TopCopper", (20.0, 20.0, 24.0, 24.0));
    let report = run(&star_round_a_via(1, 2, vec![fill]), &DrcRules::new(RULE));
    let short = the_via_short(&report);
    // Items in `ItemRef` order, a via before a zone; the nets follow them.
    assert_eq!(short.nets, (2, 1), "{short:?}");
    assert!(is_solid(&short.items[1], 1), "{short:?}");
    assert_eq!(copper_findings(&report), 1, "{:?}", report.violations);
}

#[test]
fn a_gnd_star_alone_shorts_a_vcc_via_at_its_centre() {
    let report = run(&star_round_a_via(1, 2, Vec::new()), &DrcRules::new(RULE));
    assert_eq!(the_via_short(&report).nets, (2, 1));
    assert_eq!(copper_findings(&report), 1, "{:?}", report.violations);
}

/// A star of no net is paired as other copper of no net is: with a via of
/// a net, a short; with a via of no net, nothing (#2515).
#[test]
fn a_star_with_no_net_shorts_a_vcc_via_at_its_centre_and_not_a_via_of_no_net() {
    let report = run(&star_round_a_via(0, 2, Vec::new()), &DrcRules::new(RULE));
    assert_eq!(the_via_short(&report).nets, (2, 0));
    assert_eq!(copper_findings(&report), 1, "{:?}", report.violations);

    let report = run(&star_round_a_via(0, 0, Vec::new()), &DrcRules::new(RULE));
    assert_eq!(copper_findings(&report), 0, "{:?}", report.violations);
}

/// Corners on one line enclose no copper and the Gerbers write none: a
/// via of another net on that line is no finding, and the zone is not
/// listed among the items not checked, since it converts.
#[test]
fn a_zone_whose_corners_lie_on_one_line_is_no_finding_and_not_listed_as_not_checked() {
    let line = region(1, 1, &[(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)]);
    let b = with_zones(
        board(vec![], vec![], vec![via(1, (5.0, 0.0), 2)]),
        vec![line],
    );
    let report = run(&b, &DrcRules::new(RULE));
    assert_eq!(copper_findings(&report), 0, "{:?}", report.violations);
    let listed = report.skipped.iter().filter(|s| is_solid(&s.item, 1));
    assert_eq!(listed.count(), 0, "{:?}", report.skipped);
}

/// #4155 review: a GND figure-eight (0, 0), (10, 8), (10, 0), (0, 4) mm,
/// its smaller left lobe wound against its total area, with a hole
/// (0.3, 1.2)..(1.3, 2.4) in that lobe, round a VCC via at `at`.
fn figure_eight_round_a_via(at: (f64, f64)) -> PcbBoard {
    let corners = [(0.0, 0.0), (10.0, 8.0), (10.0, 0.0), (0.0, 4.0)];
    let mut zone = region(1, 1, &corners);
    zone.holes = vec![
        [(0.3, 1.2), (1.3, 1.2), (1.3, 2.4), (0.3, 2.4)]
            .map(|(x, y)| Point::new(x, y))
            .to_vec(),
    ];
    with_zones(board(vec![], vec![], vec![via(1, at, 2)]), vec![zone])
}

/// The hole is a cut-out, as drawn: a via of another net inside it is no
/// short. Elsewhere in the lobe the zone is copper and shorts the via.
#[test]
fn a_hole_in_the_smaller_lobe_of_a_figure_eight_zone_stays_open() {
    let report = run(&figure_eight_round_a_via((0.8, 1.8)), &DrcRules::new(RULE));
    let shorts = naming(&report, ViolationKind::Short, 1);
    assert!(shorts.is_empty(), "{:?}", report.violations);

    let report = run(&figure_eight_round_a_via((1.0, 3.0)), &DrcRules::new(RULE));
    assert_eq!(the_via_short(&report).nets, (2, 1));
}
