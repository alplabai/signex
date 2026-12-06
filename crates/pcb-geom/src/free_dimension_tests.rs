//! #2906: a dimension is picked by the box of each text it draws, one per
//! point of a baseline and none for a centre mark.

use signex_types::pcb::Point;
use signex_types::pcb_dimension::LinearDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use uuid::Uuid;

use super::*;

fn text_boxes(dimension: &LinearDimension) -> usize {
    dimension_shapes(dimension)
        .expect("shapes")
        .iter()
        .filter(|s| matches!(s, Shape::Rect { .. }))
        .count()
}

fn of_kind(kind: DimensionKind) -> LinearDimension {
    let mut d = LinearDimension::new(
        Uuid::from_u128(1),
        Point::new(0.0, 0.0),
        Point::new(10.0, 0.0),
        2.0,
    );
    d.set_kind(kind);
    d
}

#[test]
fn each_text_a_dimension_draws_is_a_box() {
    assert_eq!(text_boxes(&of_kind(DimensionKind::Aligned)), 1);
    assert_eq!(text_boxes(&of_kind(DimensionKind::CenterMark)), 0);
    let mut baseline = of_kind(DimensionKind::Baseline);
    baseline.points = vec![Point::new(20.0, 0.0), Point::new(30.0, 0.0)];
    assert_eq!(text_boxes(&baseline), 3);
    let mark = of_kind(DimensionKind::CenterMark);
    assert_eq!(
        dimension_shapes(&mark).expect("shapes").len(),
        2,
        "the cross"
    );
}
