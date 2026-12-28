//! #4299: a pour keeps the board outline clearance when it fills. The
//! board is 20 x 10 mm from (0, 0) unless a test draws another outline; the
//! pour is drawn past it on every side. Gaps are measured edge to edge in
//! f64 against the true outline and cutout, never with the polygon library
//! that made the fill.

use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_sketch::{BoardSketch, PcbCutout};
use signex_types::zone_pour::POUR_FILL;
use signex_types::zone_pour_shape::PourFillMode;
use uuid::Uuid;

use super::*;
use crate::region::chord_sag;
use crate::tool_fixture::{empty_board, pad_part, zone};
use crate::units::PointNm;
use crate::zone_fill::{ZoneFills, zone_fills, zone_fills_for_output};
use crate::{zone_fills_for_output_keeping_edges, zone_fills_keeping_edges};

const MM: i64 = 1_000_000;
/// The 0.3 mm board outline clearance of the issue.
const GAP: i64 = 300_000;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn at(x: f64, y: f64) -> PointNm {
    PointNm::new(
        (x * MM as f64).round() as i64,
        (y * MM as f64).round() as i64,
    )
}

const RECT: [(f64, f64); 4] = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)];
/// An L: the corner at (10, 5) is reflex.
const L_SHAPE: [(f64, f64); 6] = [
    (0.0, 0.0),
    (20.0, 0.0),
    (20.0, 10.0),
    (10.0, 10.0),
    (10.0, 5.0),
    (0.0, 5.0),
];
/// A side from (20, 0) to (15, 10) that is neither horizontal nor vertical.
const SLANTED: [(f64, f64); 4] = [(0.0, 0.0), (20.0, 0.0), (15.0, 10.0), (0.0, 10.0)];
const CUTOUT: [(f64, f64); 4] = [(8.0, 4.0), (12.0, 4.0), (12.0, 6.0), (8.0, 6.0)];

/// A board outlined by `outline` with one net-1 pour over (-5, -5)..(25,
/// 15) mm, clearance `clearance` mm.
fn board_in(outline: &[(f64, f64)], clearance: f64) -> PcbBoard {
    let mut b = empty_board();
    b.outline = outline.iter().map(|&(x, y)| p(x, y)).collect();
    let mut pour = zone(1, 1, POUR_FILL, (-5.0, -5.0, 25.0, 15.0));
    pour.clearance = clearance;
    b.zones = vec![pour];
    b
}

fn board(clearance: f64) -> PcbBoard {
    board_in(&RECT, clearance)
}

/// `b` with a through cutout over [`CUTOUT`].
fn with_cutout(mut b: PcbBoard) -> PcbBoard {
    let opening = PcbCutout {
        uuid: Uuid::from_u128(50),
        boundary: CUTOUT.iter().map(|&(x, y)| p(x, y)).collect(),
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

/// A segment between two points, nm.
type Span = ([f64; 2], [f64; 2]);

/// The edges of a closed ring of mm points, in nm.
fn ring_segments(ring: &[(f64, f64)]) -> Vec<Span> {
    let nm = |(x, y): (f64, f64)| [x * MM as f64, y * MM as f64];
    (0..ring.len())
        .map(|i| (nm(ring[i]), nm(ring[(i + 1) % ring.len()])))
        .collect()
}

/// The edges of every ring of the fill, in nm.
fn fill_segments(fills: &ZoneFills) -> Vec<Span> {
    let f = |p: PointNm| [p.x as f64, p.y as f64];
    (pieces(fills).iter())
        .flat_map(|piece| std::iter::once(&piece.outer).chain(&piece.holes))
        .flat_map(|ring| (0..ring.len()).map(move |i| (f(ring[i]), f(ring[(i + 1) % ring.len()]))))
        .collect()
}

fn point_to_segment(p: [f64; 2], (a, b): Span) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx * dx + dy * dy;
    let t = match len > 0.0 {
        true => (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len).clamp(0.0, 1.0),
        false => 0.0,
    };
    let (x, y) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
    (x * x + y * y).sqrt()
}

/// The least distance between the fill's border and `ring`, nm: between two
/// segments that do not cross it is at an end of one of them.
fn gap_to(fills: &ZoneFills, ring: &[(f64, f64)]) -> f64 {
    let (fill, ring) = (fill_segments(fills), ring_segments(ring));
    assert!(!fill.is_empty(), "the pour holds copper");
    let mut least = f64::INFINITY;
    for &f in &fill {
        for &r in &ring {
            for d in [
                point_to_segment(f.0, r),
                point_to_segment(f.1, r),
                point_to_segment(r.0, f),
                point_to_segment(r.1, f),
            ] {
                least = least.min(d);
            }
        }
    }
    least
}

/// The fill keeps at least `gap` from `ring` and reaches no further than
/// the allowance the fill grows by, plus the nm the library rounds to.
fn keeps_exactly(fills: &ZoneFills, ring: &[(f64, f64)], gap: i64) {
    let least = gap_to(fills, ring);
    assert!(least >= gap as f64, "{least} nm, less than {gap}");
    let most = (gap + chord_sag(gap) + 4) as f64;
    assert!(least <= most, "{least} nm: the fill stops short of the gap");
}

#[test]
fn a_pour_past_the_outline_fills_to_the_edge_gap_inside_it() {
    let b = board(0.2);
    let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
    keeps_exactly(&fills, &RECT, GAP);
    assert!(in_fill(&fills, at(10.0, 0.31)));
    assert!(!in_fill(&fills, at(10.0, 0.29)));
}

/// At a reflex corner the cut-back outline is a rounded corner, whose
/// chords would fall inside the true arc without the chord sag allowance.
#[test]
fn an_l_shaped_outline_keeps_the_gap_at_its_reflex_corner() {
    let b = board_in(&L_SHAPE, 0.2);
    let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
    keeps_exactly(&fills, &L_SHAPE, GAP);
}

#[test]
fn a_slanted_side_keeps_the_gap() {
    let b = board_in(&SLANTED, 0.2);
    let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
    keeps_exactly(&fills, &SLANTED, GAP);
}

/// An inner cutout is kept clear by the larger of the edge gap and the
/// pour's own clearance, round its corners too.
#[test]
fn a_cutout_is_kept_clear_by_the_larger_of_the_edge_gap_and_the_clearance() {
    // The clearance, 0.5 mm, is the larger.
    let b = with_cutout(board(0.5));
    let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
    keeps_exactly(&fills, &CUTOUT, 500_000);
    keeps_exactly(&fills, &RECT, GAP);
    // The edge gap, 0.3 mm, is the larger.
    let b = with_cutout(board(0.1));
    let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
    keeps_exactly(&fills, &CUTOUT, GAP);
}

/// With no edge rule the fill reaches the outline and the cutout. This
/// reads only what trunk has; that the fill is the same byte for byte rests
/// on the zone fill, nearby and plan tests that run unchanged.
#[test]
fn with_no_edge_rule_the_fill_reaches_the_outline_and_the_cutout() {
    let b = with_cutout(board(0.5));
    let fills = zone_fills(&b);
    assert!(in_fill(&fills, at(10.0, 0.01)));
    assert!(in_fill(&fills, at(12.01, 5.0)));
}

/// No gaps, or a gap of 0 for every pour, give the same fill as the
/// entry points without gaps, in both ring orders.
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
    assert!(gap_to(&fills, &RECT) >= GAP as f64);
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
    assert!(gap_to(&fills, &RECT) >= GAP as f64);
}

/// A refill from the fills of the board before an edit keeps the gaps as a
/// whole fill does (the canvas's and the check's path after an edit), and
/// so does the board job's pass.
#[test]
fn a_refill_keeps_the_edge_gap_as_a_whole_fill_does() {
    let mut before = with_cutout(board(0.2));
    before.footprints = vec![pad_part(10, (4.0, 5.0), 1.0, 2)];
    let mut after = before.clone();
    after.footprints[0].position = p(16.0, 5.0);
    let edged = gaps(&before, GAP);
    let whole = zone_fills_keeping_edges(&after, &edged);
    let base = zone_fills_keeping_edges(&before, &edged);
    let refilled = crate::zone_fills_after_keeping_edges(&before, &base, &after, &edged);
    assert_eq!(refilled, whole);
    keeps_exactly(&refilled, &RECT, GAP);
    let pass = crate::fills_and_rats_keeping_edges_on(
        &after,
        Some((&before, &base)),
        &edged,
        &crate::OneWorker,
    );
    assert_eq!(pass.fills, whole);
    // Without the gaps the refill is the one before #4299.
    let plain = crate::zone_fills_after(&before, &zone_fills(&before), &after);
    assert_eq!(plain, zone_fills(&after));
    assert_ne!(plain, whole);
}

/// #4382: the fills of a few nets, which loop removal's island check
/// reads, keep the edge gap as the whole board's do; without the gaps they
/// reach the outline.
#[test]
fn the_fills_of_some_nets_keep_the_edge_gap() {
    let b = board(0.2);
    let nets = std::collections::BTreeSet::from([1]);
    let fills = crate::zone_fills_of_nets_keeping_edges(&b, &nets, &gaps(&b, GAP));
    keeps_exactly(&fills, &RECT, GAP);
    let plain = crate::zone_fills_of_nets(&b, &nets);
    assert!(in_fill(&plain, at(10.0, 0.1)), "no gap without the rule");
}

/// The fixture board with its pour's own edge clearance `mm` (#4380).
fn with_own_edge(mm: Option<f64>) -> PcbBoard {
    let mut b = board(0.2);
    b.zones[0].edge_clearance = mm;
    b
}

/// #4380: a pour's own edge clearance is the gap it keeps where the board
/// has no edge rule.
#[test]
fn a_pours_own_edge_clearance_keeps_its_gap_with_no_rule() {
    let b = with_own_edge(Some(0.5));
    let fills = zone_fills_keeping_edges(&b, &EdgeGaps::none());
    keeps_exactly(&fills, &RECT, 500_000);
    let plain = zone_fills_keeping_edges(&with_own_edge(None), &EdgeGaps::none());
    assert!(in_fill(&plain, at(10.0, 0.1)), "unset: no gap");
}

/// #4380: the pour's own value takes the rule's place, larger or smaller,
/// and 0 keeps no gap though the rule sets one.
#[test]
fn a_pours_own_edge_clearance_takes_the_rules_place() {
    for (own, kept) in [(0.5, 500_000), (0.1, 100_000)] {
        let b = with_own_edge(Some(own));
        let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
        keeps_exactly(&fills, &RECT, kept);
    }
    let b = with_own_edge(Some(0.0));
    let fills = zone_fills_keeping_edges(&b, &gaps(&b, GAP));
    assert!(in_fill(&fills, at(10.0, 0.1)), "0: up to the outline");
    let ruled = with_own_edge(None);
    let fills = zone_fills_keeping_edges(&ruled, &gaps(&ruled, GAP));
    keeps_exactly(&fills, &RECT, GAP);
}

/// #4380: `EdgeGaps::of_zone` reads the pour's own value first.
#[test]
fn the_gap_of_a_zone_is_its_own_value_else_the_rules() {
    let b = with_own_edge(Some(0.5));
    let rule = gaps(&b, GAP);
    let layers = crate::copper::layer_mask(std::iter::once("TopCopper"));
    assert_eq!(rule.of_zone(&b.zones[0], layers), 500_000);
    assert_eq!(rule.of_zone(&with_own_edge(None).zones[0], layers), GAP);
    assert_eq!(EdgeGaps::none().of_zone(&b.zones[0], layers), 500_000);
}
