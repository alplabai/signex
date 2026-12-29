//! #4327: a percentage expansion moves a custom pad's edge by one answer
//! (`MaskValue::edge_mm`), read by its outline and the expansion limits
//! alike; a box pad keeps its smaller per-edge growth.

use signex_types::pcb::{PadShape, PadType, PcbBoard, Point};
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_pad_mask::{MaskKind, MaskValue};
use signex_types::violation::Severity;

use super::tests::{board, footprint, pad};
use super::*;

/// U1 with one 3 x 1 mm custom pad on top at the origin, its own paste
/// expansion -40 %.
fn custom_at_minus_40() -> PcbBoard {
    let mut custom = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    custom.shape = PadShape::Custom;
    custom.size = Point::new(3.0, 1.0);
    custom.custom_outline = [(-1.5, -0.5), (1.5, -0.5), (1.5, 0.5), (-1.5, 0.5)]
        .iter()
        .map(|&(x, y)| Point::new(x, y))
        .collect();
    custom.mask.paste = Some(MaskValue::Percent { pct: -40.0 });
    board(vec![footprint(1, vec![custom])], vec![], vec![])
}

fn paste_findings(b: &PcbBoard, min_nm: i64) -> Vec<Violation> {
    let rule = UserRule {
        name: "paste".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![Limit::MinPasteExpansion(min_nm)],
    };
    let rules = DrcRules::new(200_000).with_user_rules(b, &[], vec![rule]);
    (run(b, &rules).violations.into_iter())
        .filter(|v| v.kind == ViolationKind::PasteExpansion)
        .collect()
}

/// The outline moves in by 0.2 mm (the movement nearest zero of 0.6 and
/// 0.2), and the limit measures the same 0.2 mm: -0.3 mm is no fault,
/// -0.1 mm is one, measured at -0.2 mm.
#[test]
fn a_percentage_moves_the_edge_the_same_for_the_outline_and_the_limit() {
    let b = custom_at_minus_40();
    let pad = &b.footprints[0].pads[0];
    let value = b.pad_mask_value(pad, MaskKind::Paste);
    assert!((value.edge_mm(pad.size) + 0.2).abs() < 1e-12);
    let openings = pcb_geom::pad_openings_on(&b, pad, MaskKind::Paste, CopperLayer::Top);
    let [opening] = openings.as_slice() else {
        panic!("{openings:?}")
    };
    let xs = opening.custom_outline.iter().map(|p| p.x);
    let width = xs.clone().fold(f64::MIN, f64::max) - xs.fold(f64::MAX, f64::min);
    assert!((width - 2.6).abs() < 1e-6, "{width}");
    assert!(paste_findings(&b, -300_000).is_empty());
    let found = paste_findings(&b, -100_000);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].measured_nm, -200_000);
}

/// A 3 x 1 mm rectangle at -40 % opens 1.8 x 0.6 mm: its short ends sit
/// 0.6 mm in, so a -0.3 mm limit still reports it, measured at -0.6 mm
/// (#3228, unchanged by #4327).
#[test]
fn a_box_pad_keeps_its_smaller_per_edge_growth() {
    let mut b = custom_at_minus_40();
    let pad = &mut b.footprints[0].pads[0];
    pad.shape = PadShape::Rect;
    pad.custom_outline.clear();
    let found = paste_findings(&b, -300_000);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].measured_nm, -600_000);
}

/// The custom pad 3 x 1 mm on top and 6 x 2 mm on the bottom: at -40 % its
/// top outline moves 0.2 mm in, its bottom one 0.4 mm.
fn sized_custom(b: &mut PcbBoard) -> &mut signex_types::pcb::Pad {
    let pad = &mut b.footprints[0].pads[0];
    pad.layer_sizes = Some(signex_types::pcb::LayerSizes::TopMiddleBottom {
        top: Point::new(3.0, 1.0),
        middle: Point::new(3.0, 1.0),
        bottom: Point::new(6.0, 2.0),
    });
    pad
}

/// #4335: a custom surface pad with no copper token is on its footprint's
/// side (top), so the limit reads its top size: -0.3 mm is no fault.
#[test]
fn a_custom_pad_without_a_copper_token_is_measured_on_its_footprints_side() {
    let mut b = custom_at_minus_40();
    sized_custom(&mut b).layers = vec!["TopPaste".into()];
    assert!(paste_findings(&b, -300_000).is_empty());
}

/// #4335: a drilled custom pad is measured on each face: the bottom's
/// 0.4 mm breaks a -0.3 mm limit, the top's 0.2 mm does not.
#[test]
fn a_drilled_custom_pad_is_measured_on_each_face() {
    let found = paste_findings(&drilled_sized_custom(), -300_000);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].measured_nm, -400_000);
}

/// The drilled custom pad of [`a_drilled_custom_pad_is_measured_on_each_face`].
fn drilled_sized_custom() -> PcbBoard {
    let mut b = custom_at_minus_40();
    let pad = sized_custom(&mut b);
    pad.pad_type = PadType::Thru;
    pad.drill = Some(signex_types::pcb::DrillDef {
        diameter: 0.3,
        shape: "circle".into(),
        slot: None,
    });
    b
}

/// #4335 review: when both faces break the limit (-0.2 and -0.4 mm against
/// -0.1 mm) the pad gets one row, at the face that breaks it worst, not two
/// rows that read alike.
#[test]
fn both_faces_breaking_a_limit_give_one_row_at_the_worst_face() {
    let found = paste_findings(&drilled_sized_custom(), -100_000);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].measured_nm, -400_000);
}
