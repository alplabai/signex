//! #4311: the solder mask openings the mask and silkscreen checks read give
//! a custom pad its outline offset by its expansion, as the mask Gerber
//! flashes it.

use pcb_geom::{PointNm, RectNm};
use signex_types::pcb::{PadShape, PadType, PcbBoard, Point};
use signex_types::pcb_pad_mask::MaskValue;

use super::silk::pad_mask_openings;
use super::tests::{board, footprint, pad};

/// U1 with one custom pad on top at the origin, outline `corners`, its own
/// solder expansion `mm`.
fn with_custom_pad(corners: &[(f64, f64)], mm: f64) -> PcbBoard {
    let mut custom = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    custom.shape = PadShape::Custom;
    custom.size = Point::new(3.0, 1.0);
    custom.custom_outline = corners.iter().map(|&(x, y)| Point::new(x, y)).collect();
    custom.mask.solder = Some(MaskValue::Length { mm });
    board(vec![footprint(1, vec![custom])], vec![], vec![])
}

/// The bounds of each opening, left to right.
fn opening_bounds(board: &PcbBoard) -> Vec<RectNm> {
    let mut out: Vec<RectNm> = (pad_mask_openings(board).iter())
        .filter_map(|piece| RectNm::bounding(piece.shape.outline(8)))
        .collect();
    out.sort_by_key(|r| r.min.x);
    out
}

const SQUARE: [(f64, f64); 4] = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];

/// Two 1 x 1 mm squares joined by a 0.1 mm neck.
const DUMBBELL: [(f64, f64); 12] = [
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
];

#[test]
fn a_custom_pad_opens_its_grown_outline() {
    let half = |nm| RectNm::around(PointNm::ORIGIN, nm, nm);
    let drawn = opening_bounds(&with_custom_pad(&SQUARE, 0.0));
    assert_eq!(drawn, [half(500_000)]);
    let grown = opening_bounds(&with_custom_pad(&SQUARE, 0.1));
    assert_eq!(grown, [half(600_000)]);
}

#[test]
fn a_custom_pad_shrunk_apart_opens_both_pieces() {
    let pieces = opening_bounds(&with_custom_pad(&DUMBBELL, -0.1));
    assert_eq!(pieces.len(), 2);
    assert_eq!(pieces[0].min, PointNm::new(-1_400_000, -400_000));
    assert_eq!(pieces[1].max, PointNm::new(1_400_000, 400_000));
}
