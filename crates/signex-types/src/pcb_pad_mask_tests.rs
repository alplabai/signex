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
