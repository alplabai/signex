//! #4311: a custom pad's opening is its outline offset by its expansion.

use signex_types::pcb::{LayerSize, LayerSizes, Pad, PadShape, PcbBoard, Point};
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_pad_mask::{MaskKind, MaskValue};
use signex_types::pcb_pad_shape::outline_fault;

use super::{pad_openings_on, simple_pieces};
use crate::rect::RectNm;
use crate::region::Polygon;
use crate::shape::Shape;
use crate::tool_fixture::{empty_board, pad_part};
use crate::transform::pad_shape;
use crate::units::PointNm;

fn outline(corners: &[(f64, f64)]) -> Vec<Point> {
    corners.iter().map(|&(x, y)| Point::new(x, y)).collect()
}

/// The 1 x 1 mm square about the pad's centre.
fn square() -> Vec<Point> {
    outline(&[(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)])
}

/// Two 1 x 1 mm squares, centres 2 mm apart, joined by a 0.1 mm wide neck.
fn dumbbell() -> Vec<Point> {
    outline(&[
        (-1.5, -0.5),
        (-0.5, -0.5),
        (-0.5, -0.05),
        (0.5, -0.05),
        (0.5, -0.5),
        (1.5, -0.5),
        (1.5, 0.5),
        (0.5, 0.5),
        (0.5, 0.05),
        (-0.5, 0.05),
        (-0.5, 0.5),
        (-1.5, 0.5),
    ])
}

/// An L of 0.2 mm wide arms in a 2 x 2 mm box.
fn thin_l() -> Vec<Point> {
    outline(&[
        (-1.0, -1.0),
        (1.0, -1.0),
        (1.0, -0.8),
        (-0.8, -0.8),
        (-0.8, 1.0),
        (-1.0, 1.0),
    ])
}

/// A board and its one custom pad of box `size` with `corners`, its own
/// solder expansion `mm`.
fn custom(corners: Vec<Point>, size: (f64, f64), mm: f64) -> (PcbBoard, Pad) {
    let mut part = pad_part(1, (0.0, 0.0), 1.0, 1);
    let pad = &mut part.pads[0];
    pad.shape = PadShape::Custom;
    pad.size = Point::new(size.0, size.1);
    pad.custom_outline = corners;
    pad.mask.solder = Some(MaskValue::Length { mm });
    let pad = pad.clone();
    let mut board = empty_board();
    board.footprints.push(part);
    (board, pad)
}

/// #4429: the corner radius, nm, of the opening a 1.4 x 2.6 mm rounded
/// rectangle at ratio 0.25 (r 0.35 mm) grown by 0.1016 mm draws on `face`,
/// with `sizes` per layer, as the outputs draw it.
fn round_rect_opening_radius(sizes: Option<LayerSizes<Point>>, face: CopperLayer) -> i64 {
    let mut part = pad_part(1, (0.0, 0.0), 1.0, 1);
    let pad = &mut part.pads[0];
    pad.shape = PadShape::RoundRect;
    pad.size = Point::new(1.4, 2.6);
    pad.roundrect_ratio = 0.25;
    pad.layer_sizes = sizes;
    pad.mask.solder = Some(MaskValue::Length { mm: 0.1016 });
    let pad = pad.clone();
    let mut board = empty_board();
    board.footprints.push(part);
    let opened = pad_openings_on(&board, &pad, MaskKind::Solder, face);
    let [opening] = opened.as_slice() else {
        panic!("one opening: {opened:?}");
    };
    match pad_shape(&board.footprints[0], &opening.sized_on(face)).unwrap() {
        Shape::RoundRect { radius, .. } => radius,
        other => panic!("a rounded rectangle: {other:?}"),
    }
}

/// The opening's radius is the copper's plus the expansion (0.4516 mm), not
/// the ratio of the grown box (0.25 x 1.6032 = 0.4008 mm).
#[test]
fn a_round_rect_opens_with_its_radius_grown_by_the_expansion() {
    assert_eq!(round_rect_opening_radius(None, CopperLayer::Top), 451_600);
}

/// With per-layer sizes the radius is the face's: a 1 x 1 mm bottom size
/// has r 0.25 mm, so its opening's is 0.3516 mm, whether the sizes are
/// given top, middle and bottom or per listed layer.
#[test]
fn a_round_rect_opens_with_the_radius_of_the_faces_size() {
    let bottom = Point::new(1.0, 1.0);
    let three = LayerSizes::TopMiddleBottom {
        top: Point::new(1.4, 2.6),
        middle: Point::new(1.4, 2.6),
        bottom,
    };
    let face = CopperLayer::Bottom;
    assert_eq!(round_rect_opening_radius(Some(three), face), 351_600);
    let listed = LayerSizes::Full {
        layers: vec![LayerSize {
            layer: "BottomCopper".into(),
            size: bottom,
        }],
    };
    assert_eq!(round_rect_opening_radius(Some(listed), face), 351_600);
}

fn openings(board: &PcbBoard, pad: &Pad) -> Vec<Pad> {
    pad_openings_on(board, pad, MaskKind::Solder, CopperLayer::Top)
}

fn bounds(pad: &Pad) -> RectNm {
    let ring = pad
        .custom_outline
        .iter()
        .map(|&p| PointNm::from_mm(p, "test").unwrap());
    RectNm::bounding(ring).unwrap()
}

fn rect(half_w: i64, half_h: i64) -> RectNm {
    RectNm::around(PointNm::ORIGIN, half_w, half_h)
}

#[test]
fn a_positive_expansion_grows_the_outline_outward() {
    let (board, pad) = custom(square(), (1.0, 1.0), 0.1);
    let open = openings(&board, &pad);
    assert_eq!(open.len(), 1);
    assert_eq!(bounds(&open[0]), rect(600_000, 600_000));
    // Rounded corners: more corners than the square's four.
    assert!(open[0].custom_outline.len() > 4);
}

#[test]
fn a_negative_expansion_shrinks_the_outline() {
    let (board, pad) = custom(square(), (1.0, 1.0), -0.1);
    let open = openings(&board, &pad);
    assert_eq!(open.len(), 1);
    assert_eq!(bounds(&open[0]), rect(400_000, 400_000));
}

#[test]
fn an_outline_shrunk_apart_opens_every_piece() {
    let (board, pad) = custom(dumbbell(), (3.0, 1.0), -0.1);
    let mut open = openings(&board, &pad);
    assert_eq!(open.len(), 2);
    open.sort_by_key(|p| bounds(p).min.x);
    let (left, right) = (bounds(&open[0]), bounds(&open[1]));
    // Each square pulled in 0.1 mm; the neck's corners round its inner
    // side a little, so only the outer edges are exact.
    assert_eq!(left.min, PointNm::new(-1_400_000, -400_000));
    assert_eq!(right.max, PointNm::new(1_400_000, 400_000));
    assert!(left.max.x < 0 && right.min.x > 0, "{left:?} {right:?}");
}

/// The box (2 x 2 mm) stays open under -0.15 mm, but the 0.2 mm arms
/// vanish: no opening.
#[test]
fn an_outline_shrunk_to_nothing_opens_nothing() {
    let (board, pad) = custom(thin_l(), (2.0, 2.0), -0.15);
    let boxed = board.pad_box_opening_on(&pad, MaskKind::Solder, CopperLayer::Top);
    assert!(boxed.is_some());
    assert!(openings(&board, &pad).is_empty());
}

#[test]
fn a_zero_expansion_keeps_the_outline_as_drawn() {
    let (board, pad) = custom(dumbbell(), (3.0, 1.0), 0.0);
    let open = openings(&board, &pad);
    assert_eq!(open, [pad]);
    assert_eq!(open[0].custom_outline, dumbbell());
}

/// Per-layer sizes decide whether a face opens; they do not move the
/// outline.
#[test]
fn a_layer_size_does_not_change_a_custom_outline() {
    let (board, mut pad) = custom(square(), (1.0, 1.0), 0.1);
    pad.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: Point::new(3.0, 3.0),
        middle: Point::new(1.0, 1.0),
        bottom: Point::new(1.0, 1.0),
    });
    let open = openings(&board, &pad);
    assert_eq!(open.len(), 1);
    assert_eq!(bounds(&open[0]), rect(600_000, 600_000));
}

/// A sized shape opens once, as `pad_box_opening_on` sizes it.
#[test]
fn a_sized_pad_opens_as_its_grown_copper() {
    let (board, mut pad) = custom(Vec::new(), (1.0, 1.0), 0.1);
    pad.shape = PadShape::Rect;
    let open = openings(&board, &pad);
    let grown = board.pad_box_opening_on(&pad, MaskKind::Solder, CopperLayer::Top);
    assert_eq!(open.len(), 1);
    assert_eq!(open, grown.into_iter().collect::<Vec<_>>());
}

/// The 3 x 1 mm rectangle about the pad's centre.
fn bar() -> Vec<Point> {
    outline(&[(-1.5, -0.5), (1.5, -0.5), (1.5, 0.5), (-1.5, 0.5)])
}

/// `custom` with a percentage expansion `pct` instead of a length.
fn custom_percent(corners: Vec<Point>, size: (f64, f64), pct: f64) -> (PcbBoard, Pad) {
    let (board, mut pad) = custom(corners, size, 0.0);
    pad.mask.solder = Some(MaskValue::Percent { pct });
    (board, pad)
}

/// 40 % of a 3 x 1 mm box grows the edges 0.6 and 0.2 mm; the outline
/// moves by the one nearest zero, 0.2 mm.
#[test]
fn a_positive_percentage_grows_by_its_smaller_edge_movement() {
    let (board, pad) = custom_percent(bar(), (3.0, 1.0), 40.0);
    let open = openings(&board, &pad);
    assert_eq!(open.len(), 1);
    assert_eq!(bounds(&open[0]), rect(1_700_000, 700_000));
}

/// -40 % of a 3 x 1 mm box pulls the edges in 0.6 and 0.2 mm, and a
/// rectangle pad of that box opens 1.8 x 0.6 mm: the outline shrinks by
/// 0.2 mm, the movement nearest zero, and stays open.
#[test]
fn a_negative_percentage_shrinks_by_its_smaller_edge_movement() {
    let (board, pad) = custom_percent(bar(), (3.0, 1.0), -40.0);
    let open = openings(&board, &pad);
    assert_eq!(open.len(), 1);
    assert_eq!(bounds(&open[0]), rect(1_300_000, 300_000));
}

/// A piece that is no simple outline (two lobes meeting at one corner) is
/// left out; a simple one is kept.
#[test]
fn a_pinched_piece_is_left_out() {
    let mm = 1_000_000;
    let nm = |x: i64, y: i64| PointNm::new(x * mm, y * mm);
    let pinched = Polygon::new(
        vec![nm(0, 0), nm(2, 0), nm(1, 1), nm(2, 2), nm(0, 2), nm(1, 1)],
        Vec::new(),
    );
    let simple = Polygon::new(vec![nm(5, 0), nm(6, 0), nm(6, 1), nm(5, 1)], Vec::new());
    let kept = simple_pieces(vec![pinched, simple]);
    let square = outline(&[(5.0, 0.0), (6.0, 0.0), (6.0, 1.0), (5.0, 1.0)]);
    assert_eq!(kept, [square]);
}

/// Every piece an offset gives is a simple outline, also where a neck
/// shrinks to exactly nothing and the pieces would touch.
#[test]
fn a_neck_shrunk_to_a_line_gives_only_simple_pieces() {
    let (board, pad) = custom(dumbbell(), (3.0, 1.0), -0.05);
    let open = openings(&board, &pad);
    assert!(!open.is_empty());
    for piece in &open {
        assert_eq!(outline_fault(&piece.custom_outline), None);
    }
}

/// A C whose 0.2 mm mouth closes under 0.15 mm: one opening, and since a
/// pad holds one ring, it opens over the C's inner gap too (documented).
#[test]
fn a_grown_c_that_closes_opens_over_its_gap() {
    let c = outline(&[
        (-1.0, -1.0),
        (1.0, -1.0),
        (1.0, -0.1),
        (0.6, -0.1),
        (0.6, -0.6),
        (-0.6, -0.6),
        (-0.6, 0.6),
        (0.6, 0.6),
        (0.6, 0.1),
        (1.0, 0.1),
        (1.0, 1.0),
        (-1.0, 1.0),
    ]);
    let (board, pad) = custom(c, (2.0, 2.0), 0.15);
    let open = openings(&board, &pad);
    assert_eq!(open.len(), 1);
    let ring = (open[0].custom_outline.iter())
        .map(|&p| PointNm::from_mm(p, "test").unwrap())
        .collect();
    assert!(Polygon::new(ring, Vec::new()).contains_point(PointNm::ORIGIN));
}
