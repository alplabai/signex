//! #3228: a placed pad's own mask and paste expansion rides the optional
//! `mask_expansion` pad column and the board's rule the
//! `[board_options.mask_expansion]` table; either writes `snxpcb/1.17`, and
//! a board with neither re-saves byte for byte.

use super::tests::empty_board;
use super::*;
use crate::pcb::{Footprint, Pad, PadShape, PadType, Point as PcbPoint};
use crate::pcb_pad_mask::{MaskKind, MaskValue, PadMask};
use uuid::Uuid;

fn board_with(mask: PadMask) -> crate::pcb::PcbBoard {
    let mut board = empty_board();
    let pad = Pad {
        unknown_columns: Default::default(),
        unknown: Default::default(),
        uuid: Uuid::from_u128(101),
        number: "1".into(),
        pad_type: PadType::Smd,
        shape: PadShape::Rect,
        position: PcbPoint { x: 0.0, y: 0.0 },
        size: PcbPoint { x: 1.0, y: 0.5 },
        drill: None,
        layers: vec!["TopCopper".into()],
        net: None,
        roundrect_ratio: 0.0,
        trapezoid_delta: Default::default(),
        custom_outline: Vec::new(),
        rotation: 0.0,
        layer_sizes: None,
        removed_rings: Vec::new(),
        net_locked: false,
        thermal: Default::default(),
        mask,
    };
    board.footprints.push(Footprint {
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown_columns: Default::default(),
        unknown: Default::default(),
        uuid: Uuid::from_u128(1),
        reference: "R1".into(),
        value: String::new(),
        footprint_id: "x.snxfpt".into(),
        position: PcbPoint { x: 0.0, y: 0.0 },
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: vec![pad],
        graphics: Vec::new(),
        properties: Vec::new(),
    });
    board
}

fn save(board: &crate::pcb::PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().unwrap()
}

fn paste_40() -> PadMask {
    PadMask {
        solder: None,
        paste: Some(MaskValue::Percent { pct: -40.0 }),
    }
}

#[test]
fn a_board_without_any_expansion_keeps_its_bytes_and_token() {
    let board = board_with(PadMask::RULE);
    let before = save(&board);
    assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_V1);
    assert!(!before.contains("mask_expansion"), "{before}");
    let mut set = board.clone();
    set.footprints[0].pads[0].mask = paste_40();
    assert_ne!(save(&set), before);
    set.footprints[0].pads[0].mask = PadMask::RULE;
    assert_eq!(save(&set), before, "the file is what it was");
}

#[test]
fn a_pad_value_and_the_rule_round_trip_under_1_17() {
    let mut board = board_with(paste_40());
    board.options.mask_expansion.solder = MaskValue::Length { mm: 0.05 };
    assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_V1_17);
    let text = save(&board);
    assert!(text.contains(";-40%"), "{text}");
    assert!(text.contains("[board_options.mask_expansion]"), "{text}");
    let back = SnxPcb::parse(&text).unwrap();
    assert!(!back.is_from_newer_minor());
    assert_eq!(back.board.footprints[0].pads[0].mask, paste_40());
    assert_eq!(
        back.board.options.mask_expansion,
        board.options.mask_expansion
    );
    assert_eq!(back.write_string().unwrap(), text, "a re-save is identical");
    let pad = &back.board.footprints[0].pads[0];
    assert_eq!(
        back.board.pad_mask_value(pad, MaskKind::Solder),
        MaskValue::Length { mm: 0.05 }
    );
}

/// The rule alone, with no pad value, also needs 1.17.
#[test]
fn the_rule_alone_raises_the_token() {
    let mut board = board_with(PadMask::RULE);
    board.options.mask_expansion.paste = MaskValue::Percent { pct: -10.0 };
    assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_V1_17);
}

#[test]
fn a_mask_cell_this_build_cannot_read_fails_naming_it() {
    let text = save(&board_with(paste_40()));
    let err = SnxPcb::parse(&text.replace(";-40%", ";-400%"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("mask_expansion"), "{err}");
}

/// A free pad has no mask key: its own value is refused on save rather
/// than dropped.
#[test]
fn a_free_pad_with_its_own_value_is_refused_on_save() {
    let mut board = empty_board();
    let mut pad = board_with(paste_40()).footprints[0].pads[0].clone();
    pad.uuid = Uuid::from_u128(7);
    board.free.pads.push(pad);
    let err = SnxPcb::new(board).write_string().unwrap_err().to_string();
    assert!(err.contains("mask_expansion"), "{err}");
}
