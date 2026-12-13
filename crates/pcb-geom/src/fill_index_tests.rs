use super::*;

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
    let index = FillIndex::new([(1, fill.as_slice())]);
    let gaps = index.near_shape(&disc(2 * MM, 2 * MM, MM / 10), 1, MM / 10, |_| true);
    assert_eq!(gaps.len(), 1);
    assert!(gaps[0].touches && gaps[0].separation.is_none(), "{gaps:?}");
    assert_eq!(gaps[0].at, PointNm::new(2 * MM, 2 * MM));
}

#[test]
fn a_shape_in_a_hole_is_measured_to_the_holes_edge() {
    let fill = holed();
    let index = FillIndex::new([(1, fill.as_slice())]);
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
    let index = FillIndex::new([(1, fill.as_slice())]);
    let gaps = index.near_shape(&disc(10 * MM, 3 * MM, MM / 10), 1, 0, |_| true);
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    assert!(gaps[0].touches, "{gaps:?}");
    assert_eq!(gaps[0].at, PointNm::new(10 * MM, 3 * MM));
}

#[test]
fn pairs_of_fills_report_overlap_containment_and_gaps() {
    let a = vec![Polygon::new(ring(0, 0, 10, 10), Vec::new())];
    let crossing = vec![Polygon::new(ring(8, 2, 20, 4), Vec::new())];
    let inside = vec![Polygon::new(ring(2, 2, 3, 3), Vec::new())];
    let apart = vec![Polygon::new(ring(11, 0, 20, 1), Vec::new())];
    let other_layer = vec![Polygon::new(ring(0, 0, 10, 10), Vec::new())];
    let index = FillIndex::new([
        (1, a.as_slice()),
        (1, crossing.as_slice()),
        (1, inside.as_slice()),
        (1, apart.as_slice()),
        (2, other_layer.as_slice()),
    ]);
    let pairs = index.near_pairs(2 * MM, |first, _| first == 0);
    let found: Vec<(usize, usize, bool)> =
        pairs.iter().map(|(a, g)| (*a, g.fill, g.touches)).collect();
    assert_eq!(found, [(0, 1, true), (0, 2, true), (0, 3, false)]);
    let crossed = pairs[0].1.at;
    assert_eq!(crossed.x, 10 * MM, "on the edge they cross at");
    let apart_gap = pairs[2].1.separation.expect("a gap");
    assert_eq!(apart_gap.distance_nm(), MM);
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
            let index = FillIndex::new([(1, one.as_slice()), (1, two.as_slice())]);
            let pairs = index.near_pairs(10, |_, _| true);
            assert_eq!(pairs.len(), 1);
            assert_eq!(pairs[0].1.touches, touches, "dx = {dx}");
            assert!(pairs[0].1.separation.unwrap().is_under(1));
        }
    }
}
