//! #4311: the solder mask openings the mask and silkscreen checks read give
//! a custom pad its outline offset by its expansion, as the mask Gerber
//! flashes it.

use pcb_geom::{PointNm, RectNm};
use signex_types::pcb::{PadShape, PadType, PcbBoard, Point};
use signex_types::pcb_layer::BoardSide;
use signex_types::pcb_pad_mask::MaskValue;
use signex_types::violation::Severity;

use super::silk::{exposed_pads, pad_mask_openings};
use super::tests::{board, footprint, pad};
use super::*;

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

/// A 2 x 1 mm rectangle off the pad's centre (x 0 to 2), on a bottom
/// footprint at (5, 3) turned 90° with the pad turned 90° more: its grown
/// opening is its copper grown 0.1 mm on every side, wherever the
/// placement puts it.
#[test]
fn a_turned_bottom_custom_pad_opens_round_its_placed_copper() {
    let mut custom = pad(1, (1.0, 0.5), 1, PadType::Smd, "BottomCopper");
    custom.shape = PadShape::Custom;
    custom.size = Point::new(2.0, 1.0);
    custom.rotation = 90.0;
    custom.custom_outline = [(0.0, -0.5), (2.0, -0.5), (2.0, 0.5), (0.0, 0.5)]
        .map(|(x, y)| Point::new(x, y))
        .to_vec();
    custom.mask.solder = Some(MaskValue::Length { mm: 0.1 });
    let mut part = footprint(1, vec![custom]);
    part.layer = "BottomCopper".into();
    part.position = Point::new(5.0, 3.0);
    part.rotation = 90.0;
    let b = board(vec![part], vec![], vec![]);
    let copper = exposed_pads(&b);
    let grown = pad_mask_openings(&b);
    assert_eq!((copper.len(), grown.len()), (1, 1));
    assert_eq!(grown[0].side, BoardSide::Bottom);
    let bounds = |shape: &pcb_geom::Shape| RectNm::bounding(shape.outline(8)).unwrap();
    let placed = bounds(&copper[0].shape);
    assert_eq!(bounds(&grown[0].shape), placed.inflate(100_000));
    assert!(!placed.contains_point(PointNm::ORIGIN), "off the origin");
}

/// Two 1 x 1 mm squares 0.2 mm apart, joined by a 0.1 mm neck.
const NECKED: [(f64, f64); 12] = [
    (-1.1, -0.5),
    (-0.1, -0.5),
    (-0.1, -0.05),
    (0.1, -0.05),
    (0.1, -0.5),
    (1.1, -0.5),
    (1.1, 0.5),
    (0.1, 0.5),
    (0.1, 0.05),
    (-0.1, 0.05),
    (-0.1, 0.5),
    (-1.1, 0.5),
];

fn mask_slivers(b: &PcbBoard) -> Vec<Violation> {
    let rule = UserRule {
        name: "mask".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![Limit::MinMaskSliver(400_000)],
    };
    let rules = DrcRules::new(200_000).with_user_rules(b, &[], vec![rule]);
    (run(b, &rules).violations.into_iter())
        .filter(|v| v.kind == ViolationKind::MaskSliver)
        .collect()
}

/// Pulled in 0.06 mm, the neck vanishes and the squares open apart with
/// 0.27 to 0.32 mm of mask between them (the neck's corners round in),
/// under the 0.4 mm rule: one sliver, naming the pad once. Drawn, the pad
/// is one opening with no web.
#[test]
fn the_web_between_two_pieces_of_one_pad_is_a_sliver() {
    let split = mask_slivers(&with_custom_pad(&NECKED, -0.06));
    assert_eq!(split.len(), 1, "{split:?}");
    assert_eq!(split[0].items.len(), 1);
    assert!(mask_slivers(&with_custom_pad(&NECKED, 0.0)).is_empty());
}
