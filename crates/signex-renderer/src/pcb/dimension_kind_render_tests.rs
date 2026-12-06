//! #2906: the diameter, centre mark, angular and baseline kinds on the
//! canvas — their strokes, arcs and texts.

use signex_types::pcb::Point;
use signex_types::pcb_dimension_drawing::ARC_STEP_DEG;
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_layer::TechnicalLayer;
use uuid::Uuid;

use super::*;
use crate::pcb::PcbSnapshot;

const DIMENSIONS: PcbLayer = PcbLayer::Technical(TechnicalLayer::Dimensions);

/// A board holding `dimension` alone.
fn drawn(dimension: LinearDimension) -> PcbSnapshot {
    let mut board: PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": Uuid::from_u128(1) })).unwrap();
    board.free.dimensions.push(dimension);
    PcbSnapshot::from_board_with_view(&board, &PcbLayerView::default())
}

/// A dimension of `kind` from `start` to `end`, standing `offset` off.
fn of_kind(kind: DimensionKind, start: Point, end: Point, offset: f64) -> LinearDimension {
    let mut d = LinearDimension::new(Uuid::from_u128(2), start, end, offset);
    d.set_kind(kind);
    d
}

fn lines(snapshot: &PcbSnapshot) -> Vec<&GraphicInput> {
    let line = |g: &&GraphicInput| matches!(g.shape, GraphicShapeInput::Line { .. });
    snapshot
        .graphics
        .iter()
        .filter(|g| g.layer == DIMENSIONS)
        .filter(line)
        .collect()
}

#[test]
fn a_diameter_draws_its_line_across_and_reads_its_sign() {
    let d = of_kind(
        DimensionKind::Diameter,
        Point::new(10.0, 10.0),
        Point::new(15.0, 10.0),
        0.0,
    );
    let snapshot = drawn(d);
    assert_eq!(lines(&snapshot).len(), 5, "the line and four open wings");
    let GraphicShapeInput::Line { p0, p1 } = lines(&snapshot)[0].shape else {
        unreachable!("filtered to lines");
    };
    assert_eq!((p0, p1), ([5.0, 10.0], [15.0, 10.0]));
    assert_eq!(snapshot.texts.len(), 1);
    assert!(snapshot.texts[0].content.starts_with('⌀'));
}

#[test]
fn a_centre_mark_is_a_cross_with_no_text() {
    let d = of_kind(
        DimensionKind::CenterMark,
        Point::new(0.0, 0.0),
        Point::new(5.0, 0.0),
        0.0,
    );
    let snapshot = drawn(d);
    assert_eq!(lines(&snapshot).len(), 2);
    assert!(snapshot.texts.is_empty(), "{:?}", snapshot.texts);
}

#[test]
fn an_angular_dimension_draws_its_arc_as_strokes_and_reads_degrees() {
    let mut d = of_kind(
        DimensionKind::Angular,
        Point::new(10.0, 0.0),
        Point::new(0.0, 10.0),
        5.0,
    );
    d.vertex = Some(Point::new(0.0, 0.0));
    d.style.extension_width = 0.3;
    let snapshot = drawn(d);
    let arc = (90.0 / ARC_STEP_DEG) as usize;
    let lines = lines(&snapshot);
    assert_eq!(lines.len(), 2 + arc + 4, "extensions, arc, wings");
    assert!(lines[..2].iter().all(|g| (g.width_mm - 0.3).abs() < 1e-6));
    for g in &lines[2..2 + arc] {
        let GraphicShapeInput::Line { p0, .. } = g.shape else {
            unreachable!("filtered to lines");
        };
        assert!((p0[0].hypot(p0[1]) - 5.0).abs() < 1e-4, "{p0:?} on the arc");
    }
    assert_eq!(snapshot.texts.len(), 1);
    assert!(snapshot.texts[0].content.ends_with('°'));
}

#[test]
fn a_baseline_draws_a_value_per_point() {
    let mut d = of_kind(
        DimensionKind::Baseline,
        Point::new(0.0, 0.0),
        Point::new(10.0, 0.0),
        5.0,
    );
    d.points = vec![Point::new(20.0, 0.0), Point::new(35.0, 0.0)];
    let snapshot = drawn(d.clone());
    let texts: Vec<_> = snapshot.texts.iter().map(|t| t.content.clone()).collect();
    assert_eq!(texts, d.value_texts());
}
