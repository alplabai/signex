use super::*;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

#[test]
fn every_cap_reads_back_from_its_token() {
    for cap in EndCap::ALL {
        assert_eq!(EndCap::from_token(cap.token()), Some(cap));
    }
    assert_eq!(EndCap::from_token("butt"), None);
    assert_eq!(EndCap::default(), EndCap::Round);
}

#[test]
fn a_round_stroke_is_one_round_piece_per_pair_as_before() {
    let points = [p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0)];
    let pieces = stroke_pieces(&points, 0.2, EndCap::Round);
    assert_eq!(pieces.len(), 2);
    assert!(pieces.iter().all(|piece| piece.is_round));
    assert_eq!((pieces[0].a, pieces[0].b), (points[0], points[1]));
    let dot = stroke_pieces(&[p(2.0, 2.0)], 0.2, EndCap::Round);
    assert_eq!(dot, vec![round(p(2.0, 2.0), p(2.0, 2.0))]);
}

#[test]
fn a_square_track_reaches_half_its_width_past_each_end() {
    let pieces = stroke_pieces(&[p(0.0, 0.0), p(2.0, 0.0)], 0.4, EndCap::Square);
    assert_eq!(pieces, vec![square(p(-0.2, 0.0), p(2.2, 0.0))]);
}

#[test]
fn a_flat_track_stops_at_its_ends() {
    let pieces = stroke_pieces(&[p(0.0, 0.0), p(0.0, 3.0)], 0.4, EndCap::Flat);
    assert_eq!(pieces, vec![square(p(0.0, 0.0), p(0.0, 3.0))]);
}

#[test]
fn a_bent_stroke_keeps_round_dots_at_its_inner_points() {
    let points = [p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(1.0, 1.0)];
    let pieces = stroke_pieces(&points, 0.2, EndCap::Square);
    assert_eq!(
        pieces,
        vec![
            square(p(-0.1, 0.0), p(1.0, 0.0)),
            square(p(1.0, 0.0), p(1.0, 1.1)),
            round(p(1.0, 0.0), p(1.0, 0.0)),
        ],
        "a repeated point is dropped, the bend keeps a dot"
    );
}

#[test]
fn a_lone_point_is_a_square_or_nothing() {
    let dot = [p(1.0, 1.0)];
    assert_eq!(
        stroke_pieces(&dot, 0.5, EndCap::Square),
        vec![square(p(0.75, 1.0), p(1.25, 1.0))]
    );
    assert!(stroke_pieces(&dot, 0.4, EndCap::Flat).is_empty());
    assert!(stroke_pieces(&[], 0.4, EndCap::Square).is_empty());
}

#[test]
fn a_negative_width_reaches_by_its_magnitude() {
    assert_eq!(EndCap::Square.reach_mm(-0.4), 0.2);
    assert_eq!(EndCap::Round.reach_mm(0.4), 0.2);
    assert_eq!(EndCap::Flat.reach_mm(0.4), 0.0);
}
