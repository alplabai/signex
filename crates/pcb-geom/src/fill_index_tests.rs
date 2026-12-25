use super::*;
use crate::workers::OneWorker;

const MM: i64 = 1_000_000;

fn ring(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<PointNm> {
    vec![
        PointNm::new(x0 * MM, y0 * MM),
        PointNm::new(x1 * MM, y0 * MM),
        PointNm::new(x1 * MM, y1 * MM),
        PointNm::new(x0 * MM, y1 * MM),
    ]
}

/// A 10 mm square on layer bit 0 with a 2 mm square hole at (4, 4).
fn holed() -> Vec<Polygon> {
    vec![Polygon::new(ring(0, 0, 10, 10), vec![ring(4, 4, 6, 6)])]
}

fn disc(x: i64, y: i64, radius: i64) -> Shape {
    Shape::Disc {
        center: PointNm::new(x, y),
        radius,
    }
}

#[test]
fn a_shape_deep_inside_a_piece_touches_it_with_no_edge_in_reach() {
    let fill = holed();
    let index = FillIndex::new([(1, fill.as_slice())], &OneWorker);
    let gaps = index.near_shape(&disc(2 * MM, 2 * MM, MM / 10), 1, MM / 10, |_| true);
    assert_eq!(gaps.len(), 1);
    assert!(gaps[0].touches && gaps[0].separation.is_none(), "{gaps:?}");
    assert_eq!(gaps[0].at, PointNm::new(2 * MM, 2 * MM));
}

#[test]
fn a_shape_in_a_hole_is_measured_to_the_holes_edge() {
    let fill = holed();
    let index = FillIndex::new([(1, fill.as_slice())], &OneWorker);
    // 0.5 mm round the hole's centre: 0.5 mm from its edges.
    let gaps = index.near_shape(&disc(5 * MM, 5 * MM, MM / 2), 1, MM, |_| true);
    assert_eq!(gaps.len(), 1);
    assert!(!gaps[0].touches);
    let gap = gaps[0].separation.expect("a gap");
    assert_eq!(gap.distance_nm(), MM / 2);
    // Another layer, or a fill the caller does not want, is not looked at.
    assert!(
        index
            .near_shape(&disc(5 * MM, 5 * MM, MM / 2), 2, MM, |_| true)
            .is_empty()
    );
    assert!(
        index
            .near_shape(&disc(5 * MM, 5 * MM, MM / 2), 1, MM, |_| false)
            .is_empty()
    );
}

#[test]
fn a_shape_across_an_edge_touches() {
    let fill = holed();
    let index = FillIndex::new([(1, fill.as_slice())], &OneWorker);
    let gaps = index.near_shape(&disc(10 * MM, 3 * MM, MM / 10), 1, 0, |_| true);
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    assert!(gaps[0].touches, "{gaps:?}");
    assert_eq!(gaps[0].at, PointNm::new(10 * MM, 3 * MM));
}

/// The query shape is reduced once for all edges (#4137): the gap, the
/// point it is measured at and which of two equally near edges wins stay
/// those of measuring each edge on its own with [`Shape::separation`].
#[test]
fn each_shape_is_measured_as_edge_by_edge() {
    let fill = holed();
    let index = FillIndex::new([(1, fill.as_slice())], &OneWorker);
    let p = |x: i64, y: i64| PointNm::new(x * MM / 10, y * MM / 10);
    // An L (not convex), each corner of it the nearest at some place.
    let l = |x: i64, y: i64, radius: i64| Shape::Polygon {
        ring: vec![
            p(x, y),
            p(x + 9, y),
            p(x + 9, y + 3),
            p(x + 3, y + 3),
            p(x + 3, y + 9),
            p(x, y + 9),
        ]
        .into(),
        radius,
    };
    let rect = |x: i64, y: i64| Shape::Rect {
        center: p(x, y),
        half_w: MM / 4,
        half_h: MM / 3,
        rotation_deg: 30.0,
    };
    let (mut touching, mut apart) = (0, 0);
    for x in (-20..=115).step_by(5) {
        for y in (-20..=115).step_by(5) {
            for shape in [
                l(x, y, 0),
                l(x, y, MM / 20),
                rect(x, y),
                disc(x * MM / 10, y * MM / 10, MM / 5),
            ] {
                let query = envelope_of(&shape.aabb().inflate(MM));
                let mut nearest: Option<(Separation, PointNm, bool)> = None;
                for edge in index.fills[0].edges.locate_in_envelope_intersecting(&query) {
                    let gap = shape.separation(&edge.shape());
                    let touches = shape.overlaps(&edge.shape());
                    let at = if touches {
                        closest_on_segment(edge.a, edge.b, point_on(&shape))
                    } else {
                        gap.midpoint()
                    };
                    let is_better = nearest.is_none_or(|(held, held_at, _)| {
                        gap.is_nearer_than(&held) || (!held.is_nearer_than(&gap) && at < held_at)
                    });
                    if is_better {
                        nearest = Some((gap, at, touches));
                    }
                }
                let gaps = index.near_shape(&shape, 1, MM, |_| true);
                let found = gaps.first().and_then(|g| g.separation);
                assert_eq!(found, nearest.map(|(gap, ..)| gap), "{shape:?}");
                let Some((_, at, touches)) = nearest else {
                    continue;
                };
                if touches {
                    touching += 1;
                    assert!(gaps[0].touches && gaps[0].at == at, "{shape:?}");
                } else if !gaps[0].touches {
                    apart += 1;
                    assert_eq!(gaps[0].at, at, "{shape:?}");
                }
            }
        }
    }
    assert!(touching > 100 && apart > 100, "{touching} {apart}");
}

/// A row of pads 0.2 mm above a track, each equally near: the gap is placed
/// at the leftmost, whatever order the fill's pieces are in and whatever
/// copper it has far away. The tree that finds the edges depends on both
/// (#4138).
#[test]
fn of_equally_near_places_the_leftmost_is_named() {
    let square = |x: i64, y: i64| {
        let p = |dx: i64, dy: i64| PointNm::new((x + dx) * MM / 10, (y + dy) * MM / 10);
        Polygon::new(vec![p(0, 0), p(5, 0), p(5, 5), p(0, 5)], Vec::new())
    };
    let row: Vec<Polygon> = (0..40).map(|i| square(i * 10, 2)).collect();
    let reversed: Vec<Polygon> = row.iter().rev().cloned().collect();
    let far = (0..100).map(|i| square(i * 7, 500 + i * 3));
    let with_far: Vec<Polygon> = far.chain(row.iter().cloned()).collect();
    let bar = [Polygon::new(ring(-5, -3, 60, 0), Vec::new())];
    let track = Shape::Capsule {
        a: PointNm::new(-5 * MM, -MM / 10),
        b: PointNm::new(60 * MM, -MM / 10),
        radius: MM / 10,
    };
    for (name, fill) in [("row", row), ("reversed", reversed), ("with far", with_far)] {
        let index = FillIndex::new([(1, fill.as_slice()), (1, bar.as_slice())], &OneWorker);
        let beside = index.near_shape(&track, 1, MM, |at| at == 0);
        assert_eq!(beside.len(), 1, "{name}");
        assert_eq!(beside[0].at, PointNm::new(0, MM / 20), "{name}: a track");
        let pairs = index.near_pairs(MM, |_, _| true, &OneWorker);
        assert_eq!(pairs.len(), 1, "{name}");
        assert_eq!(pairs[0].1.at, PointNm::new(0, MM / 10), "{name}: a fill");
    }
}

#[test]
fn pairs_of_fills_report_overlap_containment_and_gaps() {
    let a = vec![Polygon::new(ring(0, 0, 10, 10), Vec::new())];
    let crossing = vec![Polygon::new(ring(8, 2, 20, 4), Vec::new())];
    let inside = vec![Polygon::new(ring(2, 2, 3, 3), Vec::new())];
    let apart = vec![Polygon::new(ring(11, 0, 20, 1), Vec::new())];
    let other_layer = vec![Polygon::new(ring(0, 0, 10, 10), Vec::new())];
    let index = FillIndex::new(
        [
            (1, a.as_slice()),
            (1, crossing.as_slice()),
            (1, inside.as_slice()),
            (1, apart.as_slice()),
            (2, other_layer.as_slice()),
        ],
        &OneWorker,
    );
    let pairs = index.near_pairs(2 * MM, |first, _| first == 0, &OneWorker);
    let found: Vec<(usize, usize, bool)> =
        pairs.iter().map(|(a, g)| (*a, g.fill, g.touches)).collect();
    assert_eq!(found, [(0, 1, true), (0, 2, true), (0, 3, false)]);
    let crossed = pairs[0].1.at;
    assert_eq!(crossed.x, 10 * MM, "on the edge they cross at");
    let apart_gap = pairs[2].1.separation.expect("a gap");
    assert_eq!(apart_gap.distance_nm(), MM);
}

/// A plane with a smaller fill in its hole, one beside it and one out of
/// reach, listed in either order: each pair has the gap of measuring every
/// edge of the one against every edge of the other (#4139).
#[test]
fn pairs_of_a_plane_and_small_fills_are_measured_as_edge_by_edge() {
    let plane = holed();
    let small = |x: i64, y: i64| {
        let at = |dx: i64, dy: i64| PointNm::new(x + dx * MM / 2, y + dy * MM / 2);
        vec![Polygon::new(
            vec![at(0, 0), at(1, 0), at(1, 1), at(0, 1)],
            Vec::new(),
        )]
    };
    let in_hole = small(5 * MM - MM / 10, 5 * MM);
    let beside = small(10 * MM + MM / 5, 3 * MM);
    let far = small(30 * MM, 30 * MM);
    let edges = |fill: &[Polygon]| -> Vec<Shape> {
        (fill.iter())
            .flat_map(|p| std::iter::once(&p.outer).chain(&p.holes))
            .flat_map(|ring| {
                (0..ring.len()).map(|i| Shape::Capsule {
                    a: ring[i],
                    b: ring[(i + 1) % ring.len()],
                    radius: 0,
                })
            })
            .collect()
    };
    let least = |one: &[Polygon], two: &[Polygon]| {
        let (one, two) = (edges(one), edges(two));
        (one.iter())
            .flat_map(|a| two.iter().map(|b| a.separation(b).distance_nm()))
            .min()
            .expect("edges")
    };
    let first = [&plane, &in_hole, &beside, &far];
    let last = [&far, &beside, &in_hole, &plane];
    for (fills, pairs_of) in [(first, [(0, 1), (0, 2)]), (last, [(1, 3), (2, 3)])] {
        let index = FillIndex::new(fills.iter().map(|f| (1, f.as_slice())), &OneWorker);
        let pairs = index.near_pairs(MM, |_, _| true, &OneWorker);
        let found: Vec<(usize, usize)> = pairs.iter().map(|(a, g)| (*a, g.fill)).collect();
        assert_eq!(found, pairs_of);
        for (a, gap) in &pairs {
            let measured = gap.separation.expect("a gap").distance_nm();
            assert_eq!(measured, least(fills[*a], fills[gap.fill]));
            assert!(!gap.touches);
        }
    }
}

/// The second fill starts 0.8 nm above the first fill's diagonal.
/// Its displayed gap is 0 nm, but the edges have no point in common.
#[test]
fn a_positive_sub_nm_fill_gap_is_not_contact() {
    let p = PointNm::new;
    let a = [Polygon::new(
        vec![p(0, 0), p(3 * MM, 0), p(3 * MM, 4 * MM)],
        vec![],
    )];
    for (dx, touches) in [(-1, false), (0, true), (1, true)] {
        let b = [Polygon::new(
            vec![
                p(1_500_000 + dx, 2 * MM),
                p(1_500_000, 3 * MM),
                p(MM, 3 * MM),
            ],
            vec![],
        )];
        for (one, two) in [(&a, &b), (&b, &a)] {
            let index = FillIndex::new([(1, one.as_slice()), (1, two.as_slice())], &OneWorker);
            let pairs = index.near_pairs(10, |_, _| true, &OneWorker);
            assert_eq!(pairs.len(), 1);
            assert_eq!(pairs[0].1.touches, touches, "dx = {dx}");
            assert!(pairs[0].1.separation.unwrap().is_under(1));
        }
    }
}
