//! Mask and paste margins on placement (#4263): carried to the board pad's
//! own expansions, or refused by name where the board has no place for them.

use signex_types::object_id::UuidV7Ids;
use signex_types::part::FootprintResolveError;
use signex_types::pcb;
use signex_types::pcb_pad_mask::{MaskValue, PadMask};

use super::*;

fn pad(kind: PadKind, layers: &[&str]) -> Pad {
    Pad {
        number: "7".into(),
        kind,
        shape: PadShape::Rect,
        size: [2.0, 2.0],
        layers: layers.iter().map(|l| LayerId::new(*l)).collect(),
        ..Pad::default()
    }
}

fn top_pad() -> Pad {
    pad(PadKind::Smd, &["F.Cu", "F.Mask", "F.Paste"])
}

fn both_sides() -> Pad {
    pad(PadKind::Smd, &["*.Cu", "*.Mask", "*.Paste"])
}

fn place(pad: Pad) -> Result<pcb::Pad, FootprintResolveError> {
    let mut fp = Footprint::empty("QFN");
    fp.pads = vec![pad];
    board_footprint(&fp, &mut UuidV7Ids).map(|fp| fp.pads.into_iter().next().unwrap())
}

fn length(mm: f64) -> Option<MaskValue> {
    Some(MaskValue::Length { mm })
}

fn refusal(pad: Pad) -> (&'static str, String) {
    match place(pad) {
        Err(FootprintResolveError::Unconvertible { what, value }) => (what, value),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_pads_own_margins_are_carried_and_an_unset_one_follows_the_rule() {
    let mut p = top_pad();
    assert_eq!(place(p.clone()).unwrap().mask, PadMask::RULE);
    p.paste_margin = Some(-0.3);
    let paste_only = PadMask {
        solder: None,
        paste: length(-0.3),
    };
    assert_eq!(place(p.clone()).unwrap().mask, paste_only);
    // An explicit zero is a value of the pad's own, not the rule.
    p.solder_mask_margin = Some(0.0);
    assert_eq!(place(p).unwrap().mask.solder, length(0.0));
}

#[test]
fn a_sides_own_margin_wins_and_a_side_without_an_opening_is_not_read() {
    let mut p = top_pad();
    p.solder_mask_margin = Some(0.05);
    p.mask_margin_top = Some(0.1);
    p.paste_margin_top = Some(-0.1);
    p.paste_margin_bottom = Some(0.2);
    let expected = PadMask {
        solder: length(0.1),
        paste: length(-0.1),
    };
    assert_eq!(place(p.clone()).unwrap().mask, expected);
    // A pad that lists no mask or paste layer opens on its own side.
    p.layers = vec![LayerId::new("F.Cu")];
    assert_eq!(place(p.clone()).unwrap().mask, expected);
    p.layers = ["B.Cu", "B.Mask", "B.Paste"].map(LayerId::new).to_vec();
    let bottom = PadMask {
        solder: length(0.05),
        paste: length(0.2),
    };
    assert_eq!(place(p).unwrap().mask, bottom);
}

#[test]
fn a_through_hole_pad_keeps_its_mask_margin_and_has_no_paste() {
    for layers in [&["*.Cu", "*.Mask"][..], &["*.Cu"]] {
        let mut p = pad(PadKind::Tht, layers);
        p.solder_mask_margin = Some(0.05);
        p.paste_margin = Some(-0.1);
        let expected = PadMask {
            solder: length(0.05),
            paste: None,
        };
        assert_eq!(place(p).unwrap().mask, expected, "{layers:?}");
    }
}

#[test]
fn open_sides_with_one_margin_place_and_with_two_refuse_naming_the_pad() {
    let mut same = both_sides();
    same.mask_margin_top = Some(0.1 + 0.2);
    same.mask_margin_bottom = Some(0.3);
    assert!(place(same).is_ok(), "the same length once saved");

    let mut mask = both_sides();
    mask.mask_margin_top = Some(0.1);
    mask.mask_margin_bottom = Some(0.2);
    assert_eq!(
        refusal(mask),
        (
            "pad solder mask margins that differ between top and bottom",
            "pad 7: 0.1 mm, 0.2 mm".to_string()
        )
    );
    // One side on the board's rule differs from one with its own value.
    let mut paste = both_sides();
    paste.paste_margin_top = Some(-0.1);
    assert_eq!(
        refusal(paste),
        (
            "pad paste margins that differ between top and bottom",
            "pad 7: -0.1 mm, board rule".to_string()
        )
    );
}

#[test]
fn a_margin_the_board_file_cannot_store_is_refused_naming_the_pad() {
    let mut mask = top_pad();
    mask.solder_mask_margin = Some(f64::NAN);
    assert_eq!(
        refusal(mask),
        ("pad solder mask margin", "pad 7: NaN".to_string())
    );
    let mut paste = top_pad();
    paste.paste_margin = Some(f64::INFINITY);
    assert_eq!(
        refusal(paste),
        ("pad paste margin", "pad 7: inf".to_string())
    );
}

/// #4328 refuses such an opening at fabrication output; placement names it
/// first. The same margin on a rectangle, and one that closes the opening,
/// place.
#[test]
fn a_margin_that_shrinks_a_trapezoid_past_its_delta_is_refused_naming_the_pad() {
    let mut p = top_pad();
    p.paste_margin = Some(-0.8);
    assert!(place(p.clone()).is_ok(), "a rectangle");
    p.shape = PadShape::Trapezoid { delta: [1.0, 0.0] };
    let (what, value) = refusal(p.clone());
    assert_eq!(what, "pad paste opening");
    assert!(value.starts_with("pad 7: "), "{value}");
    p.paste_margin = Some(-0.1);
    assert!(place(p.clone()).is_ok(), "still a trapezoid");
    p.paste_margin = Some(-1.0);
    assert!(place(p).is_ok(), "no opening at all");
}
