//! #4139: the ring grown round an earlier fill stays in the band the
//! clearance and the chord sag of a rounded corner allow, measured edge to
//! edge and not with the polygon library that made it. Every ring grown
//! inside that band is a sound one, so two ways to grow a fill differ by the
//! band's width at most. The gap between finished pours is measured on real
//! boards by `signex-engine`'s `tests/routing/pour_clearance_corpus.rs`.

use rstar::primitives::Line;
use rstar::{PointDistance, RTree};
use signex_types::pcb::{PcbBoard, Zone};
use signex_types::zone_pour::POUR_FILL;

use super::*;
use crate::tool_fixture::{empty_board, pad_part, track, zone};
use crate::zone_fill::{splice, zone_fills, zone_fills_for_output};
use crate::{FillIndex, OneWorker};

/// How far a crossing the library rounds to the nm may lie from the true
/// one, over the two steps that make a ring.
const ROUNDING_NM: f64 = 3.0;

fn lines(pieces: &[Polygon]) -> Vec<Line<[f64; 2]>> {
    let at = |p: PointNm| [p.x as f64, p.y as f64];
    (pieces.iter())
        .flat_map(|piece| std::iter::once(&piece.outer).chain(&piece.holes))
        .flat_map(|ring| {
            (0..ring.len()).map(move |i| Line::new(at(ring[i]), at(ring[(i + 1) % ring.len()])))
        })
        .collect()
}

/// The least and the greatest distance from `piece` to the border of the
/// area it grows to, at that border's corners and the middles of its edges.
fn border_distances(piece: &Polygon, by: i64) -> (f64, f64) {
    let everywhere = piece.bounds().expect("copper").inflate(by);
    let edges = RTree::bulk_load(lines(std::slice::from_ref(piece)));
    let border = lines(&GrownFills::default().piece(piece, by, &everywhere));
    assert!(!border.is_empty(), "a piece grows into an area");
    (border.iter())
        .flat_map(|line| {
            let middle = [0, 1].map(|i| f64::midpoint(line.from[i], line.to[i]));
            [line.from, middle]
        })
        .map(|point| {
            let nearest = edges.nearest_neighbor(&point).expect("an edge");
            nearest.distance_2(&point).sqrt()
        })
        .fold((f64::MAX, 0.0), |(least, most), far| {
            (least.min(far), most.max(far))
        })
}

/// A plane cut by pads and slanted tracks, a second one over it that fills
/// after it, and a third after both: 0.2, 0.25 and 0.3 mm clear.
fn three_pours() -> PcbBoard {
    let mut board = empty_board();
    let pour = |n: u32, rect| Zone {
        priority: 4 - n,
        clearance: 0.15 + 0.05 * f64::from(n),
        min_thickness: 0.2,
        ..zone(u128::from(n), n, POUR_FILL, rect)
    };
    board.zones.push(pour(1, (0.0, 0.0, 20.0, 20.0)));
    board.zones.push(pour(2, (-5.0, -5.0, 25.0, 15.0)));
    board.zones.push(pour(3, (-9.0, -9.0, 29.0, 29.0)));
    for n in 0..16_u32 {
        let (x, y) = (f64::from(n % 4), f64::from(n / 4));
        let at = (x * 5.3 + 1.7, y * 4.9 + 0.8);
        let net = 2 + n % 3;
        let id = 100 + 10 * u128::from(n);
        board.footprints.push(pad_part(id, at, 1.0, net));
        let to = (at.0 + 2.9 - x * 0.7, at.1 + 1.1 + y * 0.6);
        board.segments.push(track(id + 5, at, to, net));
    }
    board
}

#[test]
fn a_grown_fill_ends_between_the_clearance_and_its_chord_sag() {
    let fills = zone_fills(&three_pours());
    let pieces: Vec<&Polygon> = (fills.of(0).into_iter().chain(fills.of(1)))
        .flat_map(|fill| &fill.pieces)
        .collect();
    assert!(pieces.iter().any(|piece| piece.holes.len() > 3));
    for clearance in [100_000, 200_000, 500_000] {
        let by = clearance + chord_sag(clearance) + 2;
        for piece in &pieces {
            let (least, most) = border_distances(piece, by);
            assert!(
                least >= clearance as f64 && most <= by as f64 + ROUNDING_NM,
                "grown by {by} nm the border lies {least} to {most} nm away"
            );
            // The share docs/architecture/pcb-drc.md states.
            assert!(most <= clearance as f64 * 1.0013, "{most} for {clearance}");
        }
    }
}

#[test]
fn a_pour_keeps_its_clearance_from_the_pours_before_it() {
    let fills = zone_fills(&three_pours());
    let copper = [0, 1, 2].map(|at| fills.of(at).expect("a fill"));
    let index = FillIndex::new(
        copper.map(|fill| (fill.layers, fill.pieces.as_slice())),
        &OneWorker,
    );
    let near = index.near_pairs(400_000, |_, _| true, &OneWorker);
    assert_eq!(near.len(), 3, "each pour comes near both others");
    for (earlier, gap) in near {
        let clearance = 200_000 + 50_000 * gap.fill as i64;
        let apart = gap.separation.expect("edges in reach");
        assert!(
            !gap.touches && !apart.is_under(clearance),
            "pour {} is {} nm from pour {earlier}",
            gap.fill,
            apart.distance_nm()
        );
    }
}

/// The exports write the copper the check judges; only the order of its
/// pieces and rings differs.
#[test]
fn the_fills_for_output_are_the_checked_ones() {
    let board = three_pours();
    let (checked, output) = (zone_fills(&board), zone_fills_for_output(&board));
    for at in 0..3 {
        let checked = checked.of(at).expect("a fill").pieces.clone();
        let output = output.of(at).expect("a fill").pieces.clone();
        assert_eq!(splice::ordered(output), checked, "pour {at}");
    }
}

#[test]
fn a_hair_is_closed_and_a_narrow_slot_stays() {
    let slot = |y: i64, wide: i64| {
        [(1_000, 0), (1_000, wide), (1_001_000, wide), (1_001_000, 0)]
            .map(|(x, up)| PointNm::new(x, y + up))
            .to_vec()
    };
    let outer = [(0, 0), (2_000_000, 0), (2_000_000, 90_000), (0, 90_000)]
        .map(|(x, y)| PointNm::new(x, y))
        .to_vec();
    let area = Polygon::new(outer, vec![slot(10_000, 3), slot(50_000, 1_000)]);
    let kept = without_remnants(vec![area.clone(), Polygon::new(slot(0, 3), Vec::new())]);
    assert_eq!(kept, [Polygon::new(area.outer, vec![slot(50_000, 1_000)])]);
}

/// #4266: a solid zone of another net drawn as one uneven figure-eight
/// ring. Its lobes wind opposite ways, and the offset fills by the positive
/// rule, so grown as drawn the smaller lobe was lost and the pour flooded
/// it. The pour keeps its clearance from both lobes.
#[test]
fn a_pour_keeps_its_clearance_from_both_lobes_of_a_figure_eight() {
    let mut board = empty_board();
    board.zones.push(Zone {
        clearance: 0.5,
        ..zone(1, 1, POUR_FILL, (0.0, 0.0, 40.0, 20.0))
    });
    // The crossing is near (19.7, 8.9): a lobe of 73.5 mm² on the left, one
    // of 36 mm² on the right.
    let mut eight = zone(2, 2, "solid", (0.0, 0.0, 1.0, 1.0));
    eight.outline = [(5.0, 5.0), (30.0, 15.0), (30.0, 8.0), (5.0, 15.0)]
        .map(|(x, y)| signex_types::pcb::Point::new(x, y))
        .to_vec();
    board.zones.push(eight);
    let fills = zone_fills(&board);
    let pieces = &fills.of(0).expect("the pour fills").pieces;
    let mm = |x: f64, y: f64| PointNm::new((x * 1e6) as i64, (y * 1e6) as i64);
    for (point, what) in [
        (mm(28.0, 11.0), "inside the small lobe"),
        (mm(30.3, 11.0), "within the clearance of the small lobe"),
        (mm(8.0, 10.0), "inside the large lobe"),
    ] {
        assert!(
            !pieces.iter().any(|piece| piece.contains_point(point)),
            "the pour covers a point {what}"
        );
    }
    assert!(
        pieces
            .iter()
            .any(|piece| piece.contains_point(mm(35.0, 3.0))),
        "the pour still fills clear of the zone"
    );
}
