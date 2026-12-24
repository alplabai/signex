//! #4139: the gap between pours, measured edge to edge and not with the
//! polygon library that made them. A pour keeps its whole clearance from
//! each pour filled before it, and the ring grown round a fill for it stays
//! in the band the clearance and the chord sag of a rounded corner allow.
//! Every ring grown inside that band is a sound one, so two ways to grow a
//! fill differ by the band's width at most.

use rstar::primitives::Line;
use rstar::{PointDistance, RTree};
use signex_types::format::SnxPcb;
use signex_types::pcb::{PcbBoard, Zone};
use signex_types::zone_pour::POUR_FILL;

use super::*;
use crate::mm_to_nm;
use crate::tool_fixture::{empty_board, pad_part, track, zone};
use crate::zone_fill::{ZoneFills, pour_fill_order, zone_fills};

/// How far a crossing the library rounds to the nm may lie from the true
/// one, over the two steps that make a ring.
const ROUNDING_NM: f64 = 3.0;

type Edge = Line<[f64; 2]>;

fn lines(pieces: &[Polygon]) -> Vec<Edge> {
    let at = |p: PointNm| [p.x as f64, p.y as f64];
    (pieces.iter())
        .flat_map(|piece| std::iter::once(&piece.outer).chain(&piece.holes))
        .flat_map(|ring| {
            (0..ring.len()).map(move |i| Line::new(at(ring[i]), at(ring[(i + 1) % ring.len()])))
        })
        .collect()
}

fn distance(edges: &RTree<Edge>, point: [f64; 2]) -> f64 {
    let nearest = edges.nearest_neighbor(&point).expect("an edge");
    nearest.distance_2(&point).sqrt()
}

/// The least distance between two areas that do not cross: it is found at a
/// corner of one of them.
fn gap(a: &[Polygon], b: &[Polygon]) -> f64 {
    let from_corners = |from: &[Edge], to: &RTree<Edge>| {
        (from.iter())
            .map(|line| distance(to, line.from))
            .fold(f64::MAX, f64::min)
    };
    let (a, b) = (lines(a), lines(b));
    from_corners(&a, &RTree::bulk_load(b.clone())).min(from_corners(&b, &RTree::bulk_load(a)))
}

/// The least and the greatest distance from each of `pieces` to the border
/// of the area it grows to, at that border's corners and the middles of its
/// edges.
fn border_distances(pieces: &[Polygon], by: i64) -> (f64, f64) {
    let bounds = RectNm::bounding(pieces.iter().flat_map(|p| p.outer.iter().copied()));
    let everywhere = bounds.expect("copper").inflate(by);
    let grown = GrownFills::default();
    let mut span = (f64::MAX, 0.0_f64);
    for piece in pieces {
        let edges = RTree::bulk_load(lines(std::slice::from_ref(piece)));
        for line in lines(&grown.piece(piece, by, &everywhere)) {
            let middle = [0, 1].map(|i| f64::midpoint(line.from[i], line.to[i]));
            for point in [line.from, middle] {
                let far = distance(&edges, point);
                span = (span.0.min(far), span.1.max(far));
            }
        }
    }
    span
}

/// Each pour of `board` with a pour of another net filled before it on its
/// layer: the earlier pour, the later one and the later one's clearance.
fn pairs(board: &PcbBoard, fills: &ZoneFills) -> Vec<(usize, usize, i64)> {
    let order: Vec<usize> = (pour_fill_order(board).into_iter())
        .filter(|&index| fills.of(index).is_some_and(|fill| !fill.pieces.is_empty()))
        .collect();
    let mut out = Vec::new();
    for (place, &later) in order.iter().enumerate() {
        let zone = &board.zones[later];
        let clearance = mm_to_nm(zone.pour_clearance_mm(board), "clearance").expect("a length");
        for &earlier in &order[..place] {
            let first = &board.zones[earlier];
            if first.layer == zone.layer && (zone.net == 0 || first.net != zone.net) {
                out.push((earlier, later, clearance));
            }
        }
    }
    out
}

/// Checks every pair of pours of `board`: how many it has, and the most any
/// border grown for them is past a clearance of 0.1 mm or more, as a share
/// of it in percent. Under that the 2 nm margin alone is a large share.
fn check(name: &str, board: &PcbBoard) -> (usize, f64) {
    let fills = zone_fills(board);
    let pieces = |index: usize| &fills.of(index).expect("filled").pieces;
    let pairs = pairs(board, &fills);
    for &(earlier, later, clearance) in &pairs {
        let least = gap(pieces(earlier), pieces(later));
        assert!(
            least >= clearance as f64,
            "{name}: pour {later} is {least} nm from pour {earlier}, its clearance is {clearance}"
        );
    }
    let mut grown: Vec<(usize, i64)> = pairs.iter().map(|&(e, _, by)| (e, by)).collect();
    grown.sort_unstable();
    grown.dedup();
    let mut past = 0.0_f64;
    for (earlier, clearance) in grown {
        let by = clearance + chord_sag(clearance) + 2;
        let (least, most) = border_distances(pieces(earlier), by);
        assert!(
            least >= clearance as f64 && most <= by as f64 + ROUNDING_NM,
            "{name}: pour {earlier} grown by {by} nm has its border {least} to {most} nm away"
        );
        if clearance >= 100_000 {
            past = past.max(100.0 * (most - clearance as f64) / clearance as f64);
        }
    }
    (pairs.len(), past)
}

/// A plane cut by pads and slanted tracks, a second one over it that fills
/// after it, and a third after both.
#[test]
fn a_pour_keeps_its_clearance_from_the_pours_before_it() {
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
    assert_eq!(check("made", &board).0, 3);
}

/// Every board of the routing corpus; one whose Git LFS object was not
/// fetched is skipped.
#[test]
#[ignore = "long: every corpus board; run in release"]
fn every_corpus_board_keeps_the_clearance_between_its_pours() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/routing-corpus");
    let (mut boards, mut checked, mut past) = (0, 0, 0.0_f64);
    for entry in std::fs::read_dir(dir).expect("the corpus") {
        let path = entry.expect("a file").path();
        if path.extension().is_none_or(|ext| ext != "snxpcb") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a board");
        if text.starts_with("version https://git-lfs") {
            continue;
        }
        let board = SnxPcb::parse(&text).expect("a board").board;
        boards += 1;
        let (pairs, most) = check(&path.display().to_string(), &board);
        checked += pairs;
        past = past.max(most);
    }
    eprintln!(
        "{checked} pairs of pours on {boards} boards, a grown border at most \
         {past:.4} % past a clearance of 0.1 mm or more"
    );
}
