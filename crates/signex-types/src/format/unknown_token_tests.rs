//! #3755: a label kind, pad type or via type this build does not know is a
//! load error naming the field and the value, not a default that a save
//! writes back (a global label read as local splits its net).

use uuid::Uuid;

use super::tests::{empty_board, empty_sheet};
use super::*;
use crate::pcb::{Footprint, Pad, PadShape, PadType, Point as PcbPoint, Via, ViaType};
use crate::schematic::{Label, LabelType, Point};

/// `text` with `from` replaced by `to` on the one line holding `marker`.
fn swap_in_row(text: &str, marker: &str, from: &str, to: &str) -> String {
    let mut swapped = false;
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            if line.contains(marker) && line.contains(from) {
                swapped = true;
                line.replacen(from, to, 1)
            } else {
                line.to_string()
            }
        })
        .collect();
    assert!(swapped, "no row held {marker} and {from}");
    lines.join("\n")
}

fn assert_refused(err: &FormatError, field: &str, token: &str) {
    assert!(
        matches!(err, FormatError::TsvFieldParse { field: f, row: 0, .. } if f == field),
        "{err}"
    );
    assert!(err.to_string().contains(token), "{err}");
}

#[test]
fn an_unknown_label_kind_is_refused_on_load() {
    let label_id = Uuid::from_u128(0x3755_0001);
    let mut sheet = empty_sheet();
    sheet.labels.push(Label::with_id(
        label_id,
        "VBUS",
        Point::new(1.0, 2.0),
        LabelType::Global,
    ));
    let text = SnxSchematic::new(sheet).write_string().unwrap();
    let broken = swap_in_row(&text, &label_id.to_string(), "global", "galactic");
    let err = SnxSchematic::parse(&broken).unwrap_err();
    assert_refused(&err, "kind", "galactic");
}

fn board_with_pad_and_via() -> crate::pcb::PcbBoard {
    let mut board = empty_board();
    board.footprints.push(Footprint {
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown_columns: Default::default(),
        unknown: Default::default(),
        uuid: Uuid::from_u128(1),
        reference: "U1".into(),
        value: String::new(),
        footprint_id: "x.snxfpt".into(),
        position: PcbPoint { x: 0.0, y: 0.0 },
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: vec![Pad {
            unknown_columns: Default::default(),
            unknown: Default::default(),
            uuid: Uuid::from_u128(0x3755_0002),
            number: "1".into(),
            pad_type: PadType::Smd,
            shape: PadShape::Rect,
            position: PcbPoint { x: 1.0, y: 2.0 },
            size: PcbPoint { x: 1.5, y: 1.0 },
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
            mask: Default::default(),
        }],
        graphics: Vec::new(),
        properties: Vec::new(),
    });
    board.vias.push(Via {
        attributes: Default::default(),
        unknown_columns: Default::default(),
        uuid: Uuid::from_u128(0x3755_0003),
        position: PcbPoint { x: 5.0, y: 5.0 },
        diameter: 0.6,
        drill: 0.3,
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: 0,
        locked: false,
        layer_sizes: None,
        removed_rings: Vec::new(),
        via_type: ViaType::Blind,
    });
    board
}

#[test]
fn an_unknown_pad_type_is_refused_on_load() {
    let text = SnxPcb::new(board_with_pad_and_via())
        .write_string()
        .unwrap();
    let marker = Uuid::from_u128(0x3755_0002).to_string();
    let broken = swap_in_row(&text, &marker, "smd", "glued");
    let err = SnxPcb::parse(&broken).unwrap_err();
    assert_refused(&err, "pad_type", "glued");
}

#[test]
fn an_unknown_via_type_is_refused_on_load() {
    let text = SnxPcb::new(board_with_pad_and_via())
        .write_string()
        .unwrap();
    let marker = Uuid::from_u128(0x3755_0003).to_string();
    let broken = swap_in_row(&text, &marker, "blind", "buried");
    let err = SnxPcb::parse(&broken).unwrap_err();
    assert_refused(&err, "via_type", "buried");
}

#[test]
fn every_known_label_pad_and_via_token_still_loads() {
    let text = SnxPcb::new(board_with_pad_and_via())
        .write_string()
        .unwrap();
    let board = SnxPcb::parse(&text).unwrap().board;
    assert_eq!(board.footprints[0].pads[0].pad_type, PadType::Smd);
    assert_eq!(board.vias[0].via_type, ViaType::Blind);
    let mut sheet = empty_sheet();
    for kind in [
        LabelType::Net,
        LabelType::Global,
        LabelType::Hierarchical,
        LabelType::Power,
    ] {
        sheet
            .labels
            .push(Label::new("N", Point::new(1.0, 2.0), kind));
    }
    let text = SnxSchematic::new(sheet.clone()).write_string().unwrap();
    let back = SnxSchematic::parse(&text).unwrap().sheet;
    let kinds: Vec<LabelType> = back.labels.iter().map(|l| l.label_type).collect();
    let want: Vec<LabelType> = sheet.labels.iter().map(|l| l.label_type).collect();
    assert_eq!(kinds, want);
}
