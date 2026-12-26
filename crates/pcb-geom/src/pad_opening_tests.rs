//! #4311: a custom pad's opening is its outline offset by its expansion.

use signex_types::pcb::{LayerSizes, Pad, PadShape, PcbBoard, Point};
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_pad_mask::{MaskKind, MaskValue};

use super::pad_openings_on;
use crate::rect::RectNm;
use crate::tool_fixture::{empty_board, pad_part};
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
    let boxed = board.pad_opening_on(&pad, MaskKind::Solder, CopperLayer::Top);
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

/// A sized shape opens once, as `pad_opening_on` sizes it.
#[test]
fn a_sized_pad_opens_as_its_grown_copper() {
    let (board, mut pad) = custom(Vec::new(), (1.0, 1.0), 0.1);
    pad.shape = PadShape::Rect;
    let open = openings(&board, &pad);
    let grown = board.pad_opening_on(&pad, MaskKind::Solder, CopperLayer::Top);
    assert_eq!(open.len(), 1);
    assert_eq!(open, grown.into_iter().collect::<Vec<_>>());
}
