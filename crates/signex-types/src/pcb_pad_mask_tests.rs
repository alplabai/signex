//! The pad mask and paste resolver (#3228): the pad's own value, then the
//! board's rule, then none; and the opening each gives. The file side is
//! `format/pcb_pad_mask_tests.rs`.

use super::*;

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

#[test]
fn the_pad_value_wins_over_the_rule_and_the_rule_over_none() {
    let rule = MaskExpansionRule {
        solder: MaskValue::Length { mm: 0.05 },
        paste: MaskValue::Percent { pct: -40.0 },
    };
    let own = PadMask {
        solder: Some(MaskValue::Length { mm: 0.1 }),
        paste: None,
    };
    assert_eq!(
        resolve(&rule, &own, MaskKind::Solder),
        MaskValue::Length { mm: 0.1 }
    );
    assert_eq!(
        resolve(&rule, &own, MaskKind::Paste),
        MaskValue::Percent { pct: -40.0 }
    );
    let none = MaskExpansionRule::default();
    assert_eq!(
        resolve(&none, &PadMask::RULE, MaskKind::Solder),
        MaskValue::ZERO
    );
}

#[test]
fn a_value_that_cannot_be_stored_reads_as_none() {
    let own = PadMask {
        solder: Some(MaskValue::Length { mm: f64::NAN }),
        paste: Some(MaskValue::Percent { pct: 400.0 }),
    };
    let rule = MaskExpansionRule::default();
    assert_eq!(resolve(&rule, &own, MaskKind::Solder), MaskValue::ZERO);
    assert_eq!(resolve(&rule, &own, MaskKind::Paste), MaskValue::ZERO);
    assert!(!own.is_valid());
}

#[test]
fn a_length_moves_every_edge_and_a_percentage_scales_each_axis() {
    let size = Point::new(2.0, 1.0);
    assert!(close(
        MaskValue::Length { mm: 0.05 }.opening(size),
        Point::new(2.1, 1.1)
    ));
    assert!(close(
        MaskValue::Percent { pct: -40.0 }.opening(size),
        Point::new(1.2, 0.6)
    ));
    assert!(close(
        MaskValue::Length { mm: -2.0 }.opening(size),
        Point::new(0.0, 0.0)
    ));
    assert!((MaskValue::Percent { pct: 10.0 }.edge_mm(size) - 0.05).abs() < 1e-12);
}

/// #4298: an opening shrunk to nothing on either axis opens nothing; any
/// other is the opening itself.
#[test]
fn an_opening_shrunk_to_nothing_opens_nothing() {
    let size = Point::new(2.0, 1.0);
    assert_eq!(MaskValue::Percent { pct: -100.0 }.opens(size), None);
    assert_eq!(
        MaskValue::Length { mm: -0.5 }.opens(size),
        None,
        "the short side"
    );
    let some = MaskValue::Length { mm: -0.25 }
        .opens(size)
        .expect("an opening");
    assert!(close(some, Point::new(1.5, 0.5)));
    assert_eq!(MaskValue::ZERO.opens(size), Some(size));
}

#[test]
fn a_pad_opens_on_the_layers_it_lists_else_on_its_types_default() {
    use TechnicalLayer::{PasteBottom, PasteTop, SolderMaskBottom, SolderMaskTop};
    let pad = |pad_type, layers: &[&str]| -> Pad {
        let mut pad: Pad = serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::nil(), "number": "1", "pad_type": "smd", "shape": "rect",
            "position": {"x": 0.0, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
        }))
        .unwrap();
        pad.pad_type = pad_type;
        pad.layers = layers.iter().map(|l| (*l).to_string()).collect();
        pad
    };
    let copper = &["TopCopper"][..];
    let (top, bottom) = (BoardSide::Top, BoardSide::Bottom);
    let both = vec![SolderMaskTop, SolderMaskBottom];
    for (pad_type, side, expected) in [
        (PadType::Smd, top, vec![SolderMaskTop, PasteTop]),
        (PadType::Smd, bottom, vec![SolderMaskBottom, PasteBottom]),
        (PadType::Connect, top, vec![SolderMaskTop]),
        (PadType::Connect, bottom, vec![SolderMaskBottom]),
        (PadType::Thru, top, both.clone()),
        (PadType::NpThru, bottom, both),
    ] {
        assert_eq!(pad(pad_type, copper).opening_layers(side), expected);
    }
    // One listed layer is the whole answer, whatever the type and side.
    let layer = crate::format::pcb_layer_token(PcbLayer::Technical(PasteBottom));
    let listed = pad(PadType::Thru, &["TopCopper", &layer]);
    assert_eq!(listed.opening_layers(top), [PasteBottom]);
}

/// A rounded rectangle of `size` mm at corner `ratio`.
fn round_rect(size: Point, ratio: f64) -> Pad {
    let mut pad: Pad = serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::nil(), "number": "1", "pad_type": "smd", "shape": "round_rect",
        "position": {"x": 0.0, "y": 0.0}, "size": {"x": size.x, "y": size.y},
    }))
    .unwrap();
    pad.roundrect_ratio = ratio;
    pad
}

/// The corner radius, mm, `pad` grown by `value` opens with on `face`.
fn opened_radius(pad: &Pad, value: MaskValue, face: CopperLayer) -> f64 {
    let mut opening = pad.clone();
    opening.size = value.opening(pad.size);
    if let Some(LayerSizes::TopMiddleBottom {
        top,
        middle,
        bottom,
    }) = opening.layer_sizes.as_mut()
    {
        for size in [top, middle, bottom] {
            *size = value.opening(*size);
        }
    }
    let sized = opening.size_on(face);
    grown_ratio(pad, &opening, value, face) * sized.x.min(sized.y)
}

/// #4429: growing a rounded rectangle by e grows its corner radius by e,
/// as the copper outline offset by e does; the ratio alone would give
/// 0.25 x 1.6032 = 0.4008 mm here.
#[test]
fn a_round_rect_opening_grows_its_corner_radius_by_the_expansion() {
    let pad = round_rect(Point::new(1.4, 2.6), 0.25);
    let top = CopperLayer::Top;
    let grown = opened_radius(&pad, MaskValue::Length { mm: 0.1016 }, top);
    assert!((grown - 0.4516).abs() < 1e-9, "{grown}");
    // No movement keeps the copper's ratio; a shrink past the radius gives
    // sharp corners.
    let same = grown_ratio(&pad, &pad, MaskValue::ZERO, top);
    assert_eq!(same, 0.25);
    let sharp = opened_radius(&pad, MaskValue::Length { mm: -0.5 }, top);
    assert_eq!(sharp, 0.0);
    // A fully rounded short edge stays fully rounded, no more.
    let full = round_rect(Point::new(1.4, 2.6), 0.5);
    let capped = opened_radius(&full, MaskValue::Length { mm: 0.1 }, top);
    assert!((capped - 0.8).abs() < 1e-9, "{capped}");
    // A percentage grows the radius by the edge movement nearest zero.
    let pct = opened_radius(&pad, MaskValue::Percent { pct: 10.0 }, top);
    assert!((pct - (0.35 + 0.07)).abs() < 1e-9, "{pct}");
}

/// The radius is taken from the sizes on the face the opening is drawn on.
#[test]
fn a_round_rect_opening_takes_its_radius_from_the_faces_size() {
    let mut pad = round_rect(Point::new(1.4, 2.6), 0.25);
    pad.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: Point::new(1.4, 2.6),
        middle: Point::new(1.4, 2.6),
        bottom: Point::new(1.0, 1.0),
    });
    let value = MaskValue::Length { mm: 0.1 };
    let bottom = opened_radius(&pad, value, CopperLayer::Bottom);
    assert!((bottom - 0.35).abs() < 1e-9, "{bottom}");
    let top = opened_radius(&pad, value, CopperLayer::Top);
    assert!((top - 0.45).abs() < 1e-9, "{top}");
}

/// A size a board file may hold that has no short edge (negative, not a
/// number) keeps its ratio rather than panicking.
#[test]
fn a_round_rect_with_no_short_edge_keeps_its_ratio() {
    let value = MaskValue::Length { mm: 0.1 };
    // `f64::min` skips one NaN, so only two give no short edge.
    for size in [Point::new(-1.0, 2.6), Point::new(f64::NAN, f64::NAN)] {
        // Set after the JSON, which writes NaN as null.
        let mut pad = round_rect(Point::new(1.0, 1.0), 0.25);
        pad.size = size;
        let mut opening = pad.clone();
        opening.size = Point::new(1.0, 1.0);
        let ratio = grown_ratio(&pad, &opening, value, CopperLayer::Top);
        assert_eq!(ratio, 0.25, "{size:?}");
    }
}

/// Any other shape keeps its ratio.
#[test]
fn a_rectangle_opening_keeps_its_ratio() {
    let mut pad = round_rect(Point::new(1.4, 2.6), 0.25);
    pad.shape = PadShape::Rect;
    let value = MaskValue::Length { mm: 0.1 };
    assert_eq!(grown_ratio(&pad, &pad, value, CopperLayer::Top), 0.25);
}
