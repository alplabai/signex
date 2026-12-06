//! #2906: the edges an angular dimension measures, where they cross, the
//! angle a click picks and the refit when an edge moves.

use super::*;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

fn line(id: u128, start: Point, end: Point) -> MeasuredLine {
    MeasuredLine {
        uuid: Uuid::from_u128(id),
        start,
        end,
    }
}

#[test]
fn two_edges_cross_where_their_lines_meet_and_parallel_ones_nowhere() {
    let across = line(1, p(2.0, 0.0), p(10.0, 0.0));
    let up = line(2, p(0.0, 3.0), p(0.0, 9.0));
    let at = crossing(&across, &up).expect("they cross");
    assert!(close(at, p(0.0, 0.0)), "beyond both pieces: {at:?}");
    let level = line(3, p(0.0, 5.0), p(10.0, 5.0));
    assert_eq!(crossing(&across, &level), None);
    assert_eq!(crossing(&across, &across), None, "an edge with itself");
}

/// Edges under 0.1° apart cross far off any board: they count as parallel,
/// so a refit onto them leaves the dimension where it is.
#[test]
fn nearly_parallel_edges_meet_nowhere() {
    let across = line(1, p(0.0, 0.0), p(10.0, 0.0));
    let rise = |degrees: f64| 1.0 + 10.0 * degrees.to_radians().tan();
    let shallow = line(2, p(0.0, 1.0), p(10.0, rise(0.05)));
    assert_eq!(crossing(&across, &shallow), None, "0.05°");
    let steep = line(2, p(0.0, 1.0), p(10.0, rise(0.2)));
    assert!(crossing(&across, &steep).is_some(), "0.2°");

    let up = line(2, p(0.0, 0.0), p(0.0, 10.0));
    let (vertex, start, end) = angular_points(&across, &up, p(3.0, 4.0)).unwrap();
    let mut d = LinearDimension::new(Uuid::from_u128(9), start, end, 5.0);
    d.set_kind(DimensionKind::Angular);
    d.vertex = Some(vertex);
    assert_eq!(
        refit_angular(&d, &across, &shallow),
        None,
        "left where it is"
    );
}

#[test]
fn a_line_is_near_a_click_by_its_piece_not_its_whole_line() {
    let across = line(1, p(0.0, 0.0), p(10.0, 0.0));
    assert!((across.distance(p(5.0, 0.4)) - 0.4).abs() < 1e-12);
    assert!(
        (across.distance(p(13.0, 4.0)) - 5.0).abs() < 1e-12,
        "past its end"
    );
}

/// The click for the arc picks one of the four angles the edges make and
/// sets the radius.
#[test]
fn the_arc_click_picks_the_angle_it_is_in() {
    let across = line(1, p(0.0, 0.0), p(10.0, 0.0));
    let up = line(2, p(0.0, 0.0), p(0.0, 10.0));
    for (toward, start, end) in [
        (p(3.0, 4.0), p(5.0, 0.0), p(0.0, 5.0)),
        (p(-3.0, 4.0), p(-5.0, 0.0), p(0.0, 5.0)),
        (p(-3.0, -4.0), p(-5.0, 0.0), p(0.0, -5.0)),
        (p(3.0, -4.0), p(5.0, 0.0), p(0.0, -5.0)),
    ] {
        let (vertex, s, e) = angular_points(&across, &up, toward).expect("an angle");
        assert!(close(vertex, p(0.0, 0.0)));
        assert!(close(s, start) && close(e, end), "{toward:?}: {s:?} {e:?}");
    }
    assert_eq!(angular_points(&across, &up, p(0.0, 0.0)), None, "no radius");
}

#[test]
fn an_angular_dimension_follows_its_edges_keeping_radius_and_side() {
    let across = line(1, p(0.0, 0.0), p(10.0, 0.0));
    let up = line(2, p(0.0, 0.0), p(0.0, 10.0));
    let (vertex, start, end) = angular_points(&across, &up, p(-3.0, 4.0)).unwrap();
    let mut d = LinearDimension::new(Uuid::from_u128(9), start, end, 0.0);
    d.set_kind(DimensionKind::Angular);
    d.vertex = Some(vertex);
    assert_eq!(refit_angular(&d, &across, &up), None, "on its edges");
    // The upright edge moves 4 mm right: the vertex goes with it.
    let moved = line(2, p(4.0, 0.0), p(4.0, 10.0));
    let fitted = refit_angular(&d, &across, &moved).expect("off its edges");
    assert!(close(fitted.vertex.unwrap(), p(4.0, 0.0)));
    assert!(close(fitted.start, p(-1.0, 0.0)), "{:?}", fitted.start);
    assert!(close(fitted.end, p(4.0, 5.0)), "{:?}", fitted.end);
    let parallel = line(2, p(0.0, 3.0), p(10.0, 3.0));
    assert_eq!(refit_angular(&d, &across, &parallel), None, "no vertex");
    let mut aligned = d.clone();
    aligned.set_kind(DimensionKind::Aligned);
    assert_eq!(refit_angular(&aligned, &across, &moved), None);
}
