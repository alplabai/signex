//! #4299: a pour keeps the board outline clearance when it fills. The
//! board is 20 x 10 mm from (0, 0); the pour is drawn past it on every side.

use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_sketch::{BoardSketch, PcbCutout};
use signex_types::zone_pour::POUR_FILL;
use signex_types::zone_pour_shape::PourFillMode;
use uuid::Uuid;

use super::*;
use crate::tool_fixture::{empty_board, pad_part, zone};
use crate::units::PointNm;
use crate::zone_fill::{ZoneFills, zone_fills, zone_fills_for_output};
use crate::{zone_fills_for_output_keeping_edges, zone_fills_keeping_edges};

const MM: i64 = 1_000_000;
/// The 0.3 mm board outline clearance of the issue.
const GAP: i64 = 300_000;
/// How far a crossing the polygon library rounds to the nm may lie from the
/// true one.
const ROUNDING: i64 = 3;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn at(x: f64, y: f64) -> PointNm {
    PointNm::new((x * MM as f64) as i64, (y * MM as f64) as i64)
}

/// The board with one net-1 pour over (-5, -5)..(25, 15) mm, clearance
/// `clearance` mm.
fn board(clearance: f64) -> PcbBoard {
    let mut b = empty_board();
    b.outline = vec![p(0.0, 0.0), p(20.0, 0.0), p(20.0, 10.0), p(0.0, 10.0)];
    let mut pour = zone(1, 1, POUR_FILL, (-5.0, -5.0, 25.0, 15.0));
    pour.clearance = clearance;
    b.zones = vec![pour];
    b
}

/// `b` with a through cutout over (8, 4)..(12, 6) mm.
fn with_cutout(mut b: PcbBoard) -> PcbBoard {
    let opening = PcbCutout {
        uuid: Uuid::from_u128(50),
        boundary: vec![p(8.0, 4.0), p(12.0, 4.0), p(12.0, 6.0), p(8.0, 6.0)],
        edge_radius: 0.0,
        through: true,
        depth: None,
        side: Default::default(),
    };
    b.sketch = Some(BoardSketch {
        cutouts: vec![opening],
        ..Default::default()
    });
    b
}

/// The gap `gap` for every pour of `b`.
fn gaps(b: &PcbBoard, gap: i64) -> EdgeGaps {
    EdgeGaps::of_pours(b, |_, _| gap)
}

fn pieces(fills: &ZoneFills) -> &[Polygon] {
    &fills.of(0).expect("the pour fills").pieces
}

fn in_fill(fills: &ZoneFills, point: PointNm) -> bool {
    pieces(fills)
        .iter()
        .any(|piece| piece.contains_point(point))
}

/// The least distance from a corner of the fill to the board outline, nm.
fn closest_to_edge(fills: &ZoneFills) -> i64 {
    (pieces(fills).iter())
        .flat_map(|piece| std::iter::once(&piece.outer).chain(&piece.holes))
        .flatten()
        .map(|c| c.x.min(20 * MM - c.x).min(c.y).min(10 * MM - c.y))
        .min()
        .expect("copper")
}

#[test]
fn a_pour_past_the_outline_fills_to_the_edge_gap_inside_it() {
    let b = board(0.2);
    let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
    let closest = closest_to_edge(&fills);
    assert!(closest >= GAP - ROUNDING, "{closest} nm from the edge");
    assert!(
        closest <= GAP + ROUNDING,
        "the fill reaches the gap: {closest}"
    );
    assert!(in_fill(&fills, at(10.0, 0.31)));
    assert!(!in_fill(&fills, at(10.0, 0.29)));
}

/// An inner cutout is kept clear by the larger of the edge gap and the
/// pour's own clearance.
#[test]
fn a_cutout_is_kept_clear_by_the_larger_of_the_edge_gap_and_the_clearance() {
    // The clearance, 0.5 mm, is the larger.
    let b = with_cutout(board(0.5));
    let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
    assert!(!in_fill(&fills, at(12.49, 5.0)));
    assert!(in_fill(&fills, at(12.51, 5.0)));
    assert!(!in_fill(&fills, at(10.0, 3.51)));
    assert!(in_fill(&fills, at(10.0, 3.49)));
    // The edge gap, 0.3 mm, is the larger.
    let b = with_cutout(board(0.1));
    let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
    assert!(!in_fill(&fills, at(12.29, 5.0)));
    assert!(in_fill(&fills, at(12.31, 5.0)));
    // Round a corner the grown cutout is an arc of that radius: a point
    // just past it on the diagonal is copper, one just short of it is not.
    let diagonal = |r: f64| at(12.0 + r / 2f64.sqrt(), 6.0 + r / 2f64.sqrt());
    assert!(!in_fill(&fills, diagonal(0.29)));
    assert!(in_fill(&fills, diagonal(0.31)));
}

/// With no edge rule the fill is the one made before #4299: up to the
/// outline and up to the cutout. This test reads only what trunk has.
#[test]
fn with_no_edge_rule_the_fill_reaches_the_outline_and_the_cutout() {
    let b = with_cutout(board(0.5));
    let fills = zone_fills(&b);
    assert_eq!(closest_to_edge(&fills), 0);
    assert!(in_fill(&fills, at(10.0, 0.01)));
    assert!(in_fill(&fills, at(12.01, 5.0)));
}

/// No gaps, or a gap of 0 for every pour, give the same fill, byte for
/// byte, in both ring orders.
#[test]
fn no_gaps_leave_the_fill_unchanged() {
    let b = with_cutout(board(0.5));
    let zero = gaps(&b, 0);
    assert!(zero.is_empty());
    assert_eq!(zero, EdgeGaps::none());
    for none in [EdgeGaps::none(), zero] {
        assert_eq!(zone_fills_keeping_edges(&b, &none), zone_fills(&b));
        assert_eq!(
            zone_fills_for_output_keeping_edges(&b, &none),
            zone_fills_for_output(&b)
        );
    }
}

/// The gap is the one of the pour's own net: a pour of another net keeps
/// none.
#[test]
fn the_gap_is_the_one_of_the_pours_net() {
    let b = board(0.2);
    let other_net = EdgeGaps::of_pours(&b, |net, _| if net == 7 { GAP } else { 0 });
    assert_eq!(zone_fills_keeping_edges(&b, &other_net), zone_fills(&b));
}

/// A sliver the gap leaves between the edge and another net's pad, thinner
/// than the pour's minimum width, is removed by the minimum-width pass.
#[test]
fn a_sliver_between_the_gap_and_a_pad_is_removed_by_the_minimum_width() {
    // The pad (net 2, 1 mm across at y = 1) is cleared to y = 0.4, so the
    // gap leaves 0.1 mm of copper below it.
    let mut b = board(0.1);
    b.footprints = vec![pad_part(10, (10.0, 1.0), 1.0, 2)];
    let below = at(10.0, 0.35);
    let edged = gaps(&b, GAP);
    assert!(in_fill(&zone_fills_keeping_edges(&b, &edged), below));
    b.zones[0].min_thickness = 0.25;
    assert!(!in_fill(&zone_fills_keeping_edges(&b, &edged), below));
    // Without the gap the strip is 0.4 mm and stays.
    assert!(in_fill(&zone_fills(&b), below));
}

/// A thermal spoke towards the edge stops at the gap, as it stops at other
/// copper.
#[test]
fn a_thermal_spoke_stops_at_the_edge_gap() {
    let mut b = board(0.2);
    b.footprints = vec![pad_part(10, (10.0, 1.0), 1.0, 1)];
    b.zones[0].thermal_relief = true;
    b.zones[0].thermal_gap = 0.3;
    b.zones[0].thermal_width = 0.3;
    let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
    assert!(closest_to_edge(&fills) >= GAP - ROUNDING);
    assert!(!in_fill(&fills, at(10.0, 0.2)), "no spoke in the gap");
}

/// A hatched pour keeps its strokes inside the gap.
#[test]
fn a_hatched_pour_keeps_its_strokes_inside_the_gap() {
    let mut b = board(0.2);
    b.zones[0].fill_mode = PourFillMode::Hatched;
    b.zones[0].hatch_width = 0.3;
    b.zones[0].hatch_gap = 0.7;
    let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
    assert!(!pieces(&fills).is_empty());
    assert!(closest_to_edge(&fills) >= GAP - ROUNDING);
}
