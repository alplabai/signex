use super::*;

fn p(x: i64, y: i64) -> PointNm {
    PointNm::new(x, y)
}

fn square(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<PointNm> {
    vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
}

/// The answer by trying every edge against every edge.
fn exhaustive(a: &[PointNm], b: &[PointNm]) -> bool {
    let edge = |r: &[PointNm], i: usize| (r[i], r[(i + 1) % r.len()]);
    (0..a.len()).any(|i| {
        (0..b.len()).any(|j| {
            let ((p, q), (r, s)) = (edge(a, i), edge(b, j));
            segments_intersect(p, q, r, s)
        })
    })
}

/// A repeatable stream of numbers below `below` (splitmix64).
fn numbers(mut state: u64) -> impl FnMut(i64) -> i64 {
    move |below| {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % below as u64) as i64
    }
}

fn check(a: &[PointNm], b: &[PointNm], expected: bool) {
    assert_eq!(exhaustive(a, b), expected, "expectation: {a:?} {b:?}");
    assert_eq!(rings_cross(a, b), expected, "{a:?} {b:?}");
    assert_eq!(rings_cross(b, a), expected, "swapped: {a:?} {b:?}");
}

#[test]
fn contact_at_one_point_or_along_an_edge_counts_and_a_1_nm_gap_does_not() {
    let a = square(0, 0, 10, 10);
    check(&a, &square(5, 5, 15, 15), true);
    // Edges that only share the end of their x or y range.
    check(&a, &square(10, 0, 20, 10), true);
    check(&a, &square(10, 10, 20, 20), true);
    check(&a, &square(0, 10, 10, 20), true);
    check(&a, &square(11, 0, 20, 10), false);
    check(&a, &square(0, 11, 10, 20), false);
    // A corner on the middle of an edge, from each side.
    check(&a, &[p(10, 5), p(20, 0), p(20, 9)], true);
    check(&a, &[p(5, 10), p(0, 20), p(9, 20)], true);
    check(&a, &[p(0, 5), p(-9, 0), p(-9, 9)], true);
}

#[test]
fn a_ring_wholly_inside_another_crosses_none_of_its_edges() {
    let a = square(0, 0, 10, 10);
    check(&a, &square(2, 2, 4, 4), false);
    check(&a, &square(0, 2, 4, 4), true); // on its edge
}

#[test]
fn an_edge_far_along_the_sweep_is_still_found() {
    // One long edge under many short ones; only the last tooth reaches it.
    let mut comb: Vec<PointNm> = (0..100)
        .flat_map(|i| [p(i * 10, 50), p(i * 10 + 5, 10)])
        .collect();
    comb.extend([p(1000, 50), p(1000, 90), p(0, 90)]);
    let bar = square(-5, 0, 1005, 5);
    check(&comb, &bar, false);
    comb[199] = p(995, 5);
    check(&comb, &bar, true);
}

#[test]
fn empty_and_one_point_rings() {
    let a = square(0, 0, 10, 10);
    check(&a, &[], false);
    check(&a, &[p(10, 5)], true);
    check(&a, &[p(5, 5)], false);
}

/// Small coordinates make shared corners, collinear and repeated edges
/// common; the wide ones cover the general case and large magnitudes.
#[test]
fn the_sweep_answers_as_trying_every_pair_does() {
    let mut next = numbers(4137);
    let (mut met, mut apart) = (0, 0);
    for round in 0..20_000 {
        let span = [4, 12, 60, 4_000_000_000][round % 4];
        let mut ring = |shift: i64| -> Vec<PointNm> {
            let corners = 1 + next(12);
            let (dx, dy) = (shift * next(span), shift * next(span));
            (0..corners)
                .map(|_| p(next(span) + dx - span / 2, next(span) + dy - span / 2))
                .collect()
        };
        let (a, b) = (ring(0), ring(1));
        let expected = exhaustive(&a, &b);
        if expected {
            met += 1
        } else {
            apart += 1
        }
        assert_eq!(rings_cross(&a, &b), expected, "{a:?} {b:?}");
        assert_eq!(rings_cross(&b, &a), expected, "swapped: {a:?} {b:?}");
    }
    assert!(met > 2_000 && apart > 2_000, "met {met}, apart {apart}");
}
