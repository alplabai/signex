use super::*;

const MM: i64 = 1_000_000;

fn square(x0: i64, y0: i64, side: i64) -> Vec<PointNm> {
    vec![
        PointNm::new(x0, y0),
        PointNm::new(x0 + side, y0),
        PointNm::new(x0 + side, y0 + side),
        PointNm::new(x0, y0 + side),
    ]
}

fn solid(ring: Vec<PointNm>) -> Polygon {
    Polygon::new(ring, Vec::new())
}

fn total_twice_area(polygons: &[Polygon]) -> i128 {
    polygons.iter().map(Polygon::twice_area).sum()
}

#[test]
fn overlapping_squares_unite_into_one_polygon() {
    let a = solid(square(0, 0, 10 * MM));
    let b = solid(square(5 * MM, 5 * MM, 10 * MM));
    let united = union(&[a], &[b]);
    assert_eq!(united.len(), 1);
    assert!(united[0].holes.is_empty());
    let side = i128::from(10 * MM);
    let overlap = i128::from(5 * MM) * i128::from(5 * MM);
    assert_eq!(united[0].twice_area(), 2 * (2 * side * side - overlap));
}

#[test]
fn a_difference_inside_leaves_a_hole_wound_against_the_outer_ring() {
    let outer = solid(square(0, 0, 10 * MM));
    let inner = solid(square(4 * MM, 4 * MM, 2 * MM));
    let cut = difference(&[outer], &[inner]);
    assert_eq!(cut.len(), 1);
    assert_eq!(cut[0].holes.len(), 1);
    assert!(
        twice_signed_area(&cut[0].outer) > 0,
        "outer counter-clockwise"
    );
    assert!(twice_signed_area(&cut[0].holes[0]) < 0, "hole clockwise");
    let expected = 2 * (i128::from(10 * MM).pow(2) - i128::from(2 * MM).pow(2));
    assert_eq!(cut[0].twice_area(), expected);
}

#[test]
fn a_cut_across_splits_a_polygon_in_two() {
    let outer = solid(square(0, 0, 10 * MM));
    let bar = solid(vec![
        PointNm::new(4 * MM, -MM),
        PointNm::new(6 * MM, -MM),
        PointNm::new(6 * MM, 11 * MM),
        PointNm::new(4 * MM, 11 * MM),
    ]);
    assert_eq!(difference(&[outer], &[bar]).len(), 2);
}

#[test]
fn the_winding_of_an_input_does_not_matter() {
    let ccw = square(0, 0, 10 * MM);
    let cw: Vec<PointNm> = ccw.iter().rev().copied().collect();
    let hole = square(4 * MM, 4 * MM, 2 * MM);
    let hole_ccw = Polygon::new(ccw.clone(), vec![hole.clone()]);
    let hole_cw = Polygon::new(cw, vec![hole.iter().rev().copied().collect()]);
    let other = solid(square(8 * MM, 8 * MM, 4 * MM));
    assert_eq!(
        union(&[hole_ccw], std::slice::from_ref(&other)),
        union(&[hole_cw], &[other])
    );
}

#[test]
fn a_hole_stays_open_where_another_polygon_of_the_same_operand_is_absent() {
    let with_hole = Polygon::new(square(0, 0, 10 * MM), vec![square(4 * MM, 4 * MM, 2 * MM)]);
    let beside = solid(square(20 * MM, 0, MM));
    let both = union(&[with_hole, beside], &[]);
    assert_eq!(both.len(), 2);
    assert_eq!(both.iter().map(|p| p.holes.len()).sum::<usize>(), 1);
}

#[test]
fn intersection_keeps_only_the_shared_part() {
    let a = solid(square(0, 0, 10 * MM));
    let b = solid(square(5 * MM, 5 * MM, 10 * MM));
    let shared = intersection(&[a], &[b]);
    assert_eq!(total_twice_area(&shared), 2 * i128::from(5 * MM).pow(2));
}

#[test]
fn offset_grows_with_round_corners_and_shrinks_with_square_ones() {
    let side = 10 * MM;
    let by = MM;
    let grown = offset(&[solid(square(0, 0, side))], by);
    assert_eq!(grown.len(), 1);
    let bounds = grown[0].bounds().expect("bounds");
    assert_eq!(
        (bounds.min, bounds.max),
        (PointNm::new(-by, -by), PointNm::new(side + by, side + by))
    );
    // The square grown by 1 mm: the sides plus four quarter circles, the
    // arcs a little short of the true circle (chords).
    let exact = (side + 2 * by) as f64 * (side + 2 * by) as f64
        - (4.0 - std::f64::consts::PI) * (by as f64) * (by as f64);
    let area = grown[0].twice_area() as f64 / 2.0;
    assert!(
        area <= exact && exact - area < 0.001 * exact,
        "{area} vs {exact}"
    );

    let shrunk = offset(&[solid(square(0, 0, side))], -by);
    assert_eq!(shrunk.len(), 1);
    assert_eq!(shrunk[0].twice_area(), 2 * i128::from(side - 2 * by).pow(2));
}

#[test]
fn offset_shrinks_the_holes_of_what_it_grows() {
    let with_hole = Polygon::new(square(0, 0, 10 * MM), vec![square(3 * MM, 3 * MM, 4 * MM)]);
    let grown = offset(&[with_hole], MM / 2);
    assert_eq!(grown.len(), 1);
    assert_eq!(grown[0].holes.len(), 1);
    let hole = RectNm::bounding(grown[0].holes[0].iter().copied()).expect("hole");
    assert_eq!(
        (hole.min, hole.max),
        (
            PointNm::new(3 * MM + MM / 2, 3 * MM + MM / 2),
            PointNm::new(7 * MM - MM / 2, 7 * MM - MM / 2)
        )
    );
}

#[test]
fn offset_corners_stay_on_or_inside_the_true_arc_by_at_most_the_sag() {
    let by = 2 * MM;
    let grown = offset(&[solid(square(0, 0, 10 * MM))], by);
    let corner = PointNm::new(10 * MM, 10 * MM);
    for p in &grown[0].outer {
        if p.x > corner.x && p.y > corner.y {
            let d = (p.distance_sq(corner) as f64).sqrt();
            assert!(d <= by as f64 + 2.0, "vertex {p:?} at {d}");
            assert!(
                d >= (by - chord_sag(by)) as f64 - 2.0,
                "vertex {p:?} at {d}"
            );
        }
    }
    assert!(chord_sag(by) > 0 && chord_sag(by) < by / 500);
    assert_eq!(chord_sag(-5), 0);
}

/// #899: a point is in a polygon when it is in the outer ring and in no
/// hole; a hole's edge counts as the hole, a malformed hole as nothing.
#[test]
fn a_point_in_a_hole_is_not_in_the_polygon() {
    let p = |x: i64, y: i64| PointNm::new(x * MM, y * MM);
    let area = Polygon::new(square(0, 0, 10 * MM), vec![square(4 * MM, 4 * MM, 2 * MM)]);
    assert!(area.contains_point(p(2, 2)), "on the copper");
    assert!(area.contains_point(p(0, 5)), "on the outer edge");
    assert!(!area.contains_point(p(5, 5)), "in the hole");
    assert!(!area.contains_point(p(4, 5)), "on the hole's edge");
    assert!(!area.contains_point(p(11, 5)), "outside");
    let degenerate = Polygon::new(square(0, 0, 10 * MM), vec![vec![p(4, 4), p(6, 6)]]);
    assert!(
        degenerate.contains_point(p(5, 5)),
        "a two-point hole cuts nothing"
    );
    assert!(
        !Polygon::default().contains_point(p(0, 0)),
        "an empty polygon holds nothing"
    );
}

/// A five-pointed star of radius `radius` round the origin, drawn as one
/// self-crossing ring: each corner joined to the second one on.
fn star(radius: i64) -> Vec<PointNm> {
    (0..5)
        .map(|k| {
            let angle = (90.0 + 144.0 * f64::from(k)).to_radians();
            let at = |v: f64| (radius as f64 * v).round() as i64;
            PointNm::new(at(angle.cos()), at(angle.sin()))
        })
        .collect()
}

/// #4155: the star's centre is enclosed twice, so a crossing count calls
/// it outside; normalised, the star is its outline, centre included.
#[test]
fn a_self_crossing_star_normalised_is_its_outline_with_the_centre_inside() {
    let drawn = solid(star(10 * MM));
    let centre = PointNm::new(0, 0);
    assert!(!drawn.contains_point(centre), "the ring as drawn");
    let pieces = normalised(vec![drawn]);
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    assert_eq!(pieces[0].outer.len(), 10, "{pieces:?}");
    assert!(pieces[0].holes.is_empty(), "{pieces:?}");
    assert!(pieces[0].contains_point(centre), "{pieces:?}");
}

/// A plain outline with a hole comes back as drawn, start vertex and
/// winding included, so the files written from it do not change (unless
/// it has repeated or collinear corners).
#[test]
fn a_plain_polygon_normalised_is_returned_as_drawn() {
    let cw: Vec<PointNm> = square(0, 0, 10 * MM).into_iter().rev().collect();
    let drawn = Polygon::new(cw, vec![square(4 * MM, 4 * MM, 2 * MM)]);
    assert_eq!(normalised(vec![drawn.clone()]), vec![drawn]);
}

/// Three corners on one line enclose nothing: no copper comes back.
#[test]
fn an_outline_with_no_area_normalised_is_nothing() {
    let line = vec![
        PointNm::new(0, 0),
        PointNm::new(5 * MM, 0),
        PointNm::new(10 * MM, 0),
    ];
    assert!(normalised(vec![solid(line)]).is_empty());
}

/// A point `(x, y)` in tenths of a mm.
fn tenths(x: i64, y: i64) -> PointNm {
    PointNm::new(x * MM / 10, y * MM / 10)
}

/// The rectangle `(x0, y0)..(x1, y1)` in tenths of a mm, counter-clockwise.
fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<PointNm> {
    vec![
        tenths(x0, y0),
        tenths(x1, y0),
        tenths(x1, y1),
        tenths(x0, y1),
    ]
}

/// An uneven figure-eight: (0, 0), (10, 8), (10, 0), (0, 4) mm, crossing
/// near (3.33, 2.67). Wound by its total area, its smaller left lobe
/// counts -1.
fn figure_eight() -> Vec<PointNm> {
    vec![tenths(0, 0), tenths(100, 80), tenths(100, 0), tenths(0, 40)]
}

/// Whether any of `pieces` holds `p`.
fn held(pieces: &[Polygon], p: PointNm) -> bool {
    pieces.iter().any(|piece| piece.contains_point(p))
}

/// #4155 review: a hole drawn in the smaller lobe is a cut-out, whatever
/// the lobe's winding; the rest of both lobes is copper.
#[test]
fn a_hole_in_the_smaller_lobe_of_a_figure_eight_stays_open() {
    let drawn = Polygon::new(figure_eight(), vec![rect(3, 12, 13, 24)]);
    let pieces = normalised(vec![drawn]);
    assert!(!held(&pieces, tenths(8, 18)), "the hole: {pieces:?}");
    assert!(held(&pieces, tenths(1, 10)), "the left lobe: {pieces:?}");
    assert!(held(&pieces, tenths(80, 30)), "the right lobe: {pieces:?}");
}

/// One ring that runs twice round the square S, (0, 0)..(12, 12) mm, then
/// out to and once the other way round T, (6, 2)..(18, 10) mm, which
/// overlaps it, and back. S alone winds 2, the overlap 1, T alone -1: its
/// winding-weighted area, 2 x 144 - 96 = 192 square mm, is the area of S
/// and T together, 144 + 96 - 48, as one piece with no hole.
fn twice_round_then_back() -> Vec<PointNm> {
    let s = rect(0, 0, 120, 120);
    // Back to its first corner, so the way in from (0, 0) and the way out
    // to it cancel.
    let t_backwards = [
        tenths(60, 20),
        tenths(60, 100),
        tenths(180, 100),
        tenths(180, 20),
        tenths(60, 20),
    ];
    let back = [tenths(0, 0)];
    (s.iter().chain(&s).chain(&back).chain(&t_backwards))
        .copied()
        .collect()
}

/// #4339: a crossing ring whose winding-weighted area matches the area it
/// encloses is no plain outline: the union gains the corners where T's
/// edges cross S's, so the pieces are read, as `normalised` reads them.
/// Kept as drawn before, on the area match alone.
#[test]
fn a_crossing_ring_whose_area_matches_its_union_reads_as_its_pieces() {
    let drawn = solid(twice_round_then_back());
    let pieces = normalised(vec![drawn.clone()]);
    assert_eq!(pieces.len(), 1, "{pieces:?}");
    assert_eq!(pieces[0].holes.len(), 0);
    assert_eq!(
        pieces[0].twice_area(),
        drawn.twice_area(),
        "the areas match"
    );

    assert_eq!(changed_area(&drawn), Some(pieces.clone()));
    assert_eq!(drawn_or_normalised(drawn), pieces);
    assert!(held(&pieces, tenths(150, 50)), "T beside S: {pieces:?}");
}

/// A plain outline with a collinear corner is still kept as drawn: its
/// union only loses that corner, and gains none.
#[test]
fn a_plain_outline_with_a_collinear_corner_is_kept_as_drawn() {
    let drawn = solid(vec![
        tenths(0, 0),
        tenths(50, 0),
        tenths(100, 0),
        tenths(100, 60),
        tenths(0, 60),
    ]);
    assert_eq!(changed_area(&drawn), None);
    assert_eq!(drawn_or_normalised(drawn.clone()), vec![drawn]);
}

/// #4155 review: where another polygon of the net overlaps the smaller
/// lobe, the two are copper, not a winding count of zero.
#[test]
fn a_polygon_over_the_smaller_lobe_of_a_figure_eight_is_copper_where_they_overlap() {
    let pieces = normalised(vec![solid(figure_eight()), solid(rect(-50, 10, 10, 30))]);
    assert!(held(&pieces, tenths(5, 20)), "the overlap: {pieces:?}");
    assert!(held(&pieces, tenths(-20, 20)), "the rectangle: {pieces:?}");
}
