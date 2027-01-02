//! The board footprint swap (#2366): one replace per footprint, pad nets
//! carried by number, the old pads with no match listed, a lock refused.

use std::collections::BTreeSet;

use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::pcb_sketch::PcbKeepout;
use signex_types::pcb_text_face::{BoardTextFace, FreeTextStyle};
use uuid::Uuid;

use super::*;
use crate::pcb::placement::PlacementRefusal;

const U1: Uuid = Uuid::from_u128(0xa);
const U2: Uuid = Uuid::from_u128(0xb);

fn pad(number: &str, x: f64, net: Option<(u32, &str)>) -> serde_json::Value {
    serde_json::json!({
        "uuid": Uuid::now_v7(), "number": number, "pad_type": "smd", "shape": "rect",
        "position": {"x": x, "y": 0.0}, "size": {"x": 0.6, "y": 1.1}, "drill": null,
        "layers": ["TopCopper"],
        "net": net.map(|(number, name)| serde_json::json!({"number": number, "name": name}))
    })
}

/// U1 and U2 with pads 1 (GND) and 2 (VCC), U2 turned 90° on the bottom.
fn board() -> PcbBoard {
    let footprint = |uuid: Uuid, reference: &str, layer: &str, rotation: f64| {
        serde_json::json!({
            "uuid": uuid, "reference": reference, "value": "10k", "footprint_id": "R_0603",
            "position": {"x": 5.0, "y": 7.5}, "rotation": rotation, "layer": layer,
            "pads": [pad("1", -1.0, Some((1, "GND"))), pad("2", 1.0, Some((2, "VCC")))]
        })
    };
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 1, "name": "GND"}, {"number": 2, "name": "VCC"}],
        "footprints": [
            footprint(U1, "R1", "TopCopper", 0.0),
            footprint(U2, "R2", "BottomCopper", 90.0),
        ]
    }))
    .unwrap()
}

/// A library footprint with pads 1 and 3.
fn template() -> Footprint {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0x99), "footprint_id": "R_0805", "layer": "TopCopper",
        "position": {"x": 0.0, "y": 0.0},
        "pads": [pad("1", -1.5, None), pad("3", 1.5, None)]
    }))
    .unwrap()
}

fn ids(list: &[Uuid]) -> BTreeSet<Uuid> {
    list.iter().copied().collect()
}

fn fp(board: &PcbBoard, id: Uuid) -> &Footprint {
    board.footprints.iter().find(|f| f.uuid == id).unwrap()
}

#[test]
fn the_swap_keeps_the_place_and_carries_nets_by_pad_number() {
    let mut b = board();
    let swap = swap_commands(&b, &ids(&[U1]), &template()).unwrap();
    assert_eq!(swap.commands.len(), 1);
    for command in swap.commands {
        command.apply(&mut b).unwrap();
    }
    let r1 = fp(&b, U1);
    assert_eq!(r1.footprint_id, "R_0805");
    assert_eq!((r1.position.x, r1.position.y, r1.rotation), (5.0, 7.5, 0.0));
    assert_eq!(r1.reference, "R1");
    let nets: Vec<(&str, Option<&str>)> = r1
        .pads
        .iter()
        .map(|p| (p.number.as_str(), p.net.as_ref().map(|n| n.name.as_str())))
        .collect();
    assert_eq!(nets, [("1", Some("GND")), ("3", None)]);
}

#[test]
fn an_old_pad_with_no_match_is_listed_with_its_net() {
    let b = board();
    let swap = swap_commands(&b, &ids(&[U1]), &template()).unwrap();
    assert_eq!(
        swap.unmatched,
        [UnmatchedPad {
            reference: "R1".into(),
            number: "2".into(),
            net: Some("VCC".into()),
        }]
    );
}

#[test]
fn several_footprints_get_their_own_pad_uuids_and_a_bottom_one_stays_on_the_bottom() {
    let mut b = board();
    let swap = swap_commands(&b, &ids(&[U1, U2]), &template()).unwrap();
    assert_eq!(swap.unmatched.len(), 2);
    for command in swap.commands {
        command.apply(&mut b).unwrap();
    }
    let pads: BTreeSet<Uuid> = b
        .footprints
        .iter()
        .flat_map(|f| f.pads.iter().map(|p| p.uuid))
        .collect();
    assert_eq!(pads.len(), 4, "every pad uuid is its own");
    let r2 = fp(&b, U2);
    assert_eq!(r2.layer, "BottomCopper");
    assert_eq!(r2.rotation, 90.0);
}

#[test]
fn a_locked_footprint_is_refused() {
    let mut b = board();
    b.footprints[0].locked = true;
    let refused = swap_commands(&b, &ids(&[U1]), &template()).unwrap_err();
    assert_eq!(
        refused,
        ComponentRefusal::Placement(PlacementRefusal::Locked(vec!["R1".into()]))
    );
}

#[test]
fn fewer_pads_of_a_number_holding_a_net_are_refused() {
    let b = board();
    let mut one_pad = template();
    one_pad.pads.truncate(1);
    one_pad.pads[0].number = "2".into();
    // R1 with two pads numbered 2, both on VCC: one new pad 2 cannot take both.
    let mut doubled = board();
    let mut extra = doubled.footprints[0].pads[1].clone();
    extra.uuid = Uuid::now_v7();
    doubled.footprints[0].pads.push(extra);
    assert!(swap_commands(&b, &ids(&[U1]), &one_pad).is_ok());
    let refused = swap_commands(&doubled, &ids(&[U1]), &one_pad).unwrap_err();
    assert!(matches!(
        refused,
        ComponentRefusal::Command(crate::pcb::BoardCommandError::PadCountMismatch { .. })
    ));
}

/// A keepout of `layers` with uuid `n` over the part's local unit square.
fn own_keepout(n: u128, layers: Vec<signex_types::pcb_layer::PcbLayer>) -> PcbKeepout {
    use signex_types::pcb::Point;
    PcbKeepout {
        uuid: Uuid::from_u128(n),
        boundary: vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(1.0, 1.0),
        ],
        layers,
        forbids: Default::default(),
    }
}

/// #4355: the new footprint holds no keepouts, so a swapped part keeps its
/// own, with fresh uuids, on its own side: a top part on the top, a bottom
/// part on the bottom, and a mechanical layer stays the one it was, not
/// its pair partner.
#[test]
fn a_swap_keeps_each_parts_own_keepouts_on_its_side() {
    use signex_types::pcb_layer::{CopperLayer, MechanicalLayer, PcbLayer};
    let mech = |n| PcbLayer::Mechanical(MechanicalLayer::new(n).unwrap());
    let mut b = board();
    b.options.mechanical_pairs =
        signex_types::pcb_mechanical_pairs::MechanicalPairs::try_from(vec![(1, 2)]).unwrap();
    let top = vec![PcbLayer::Copper(CopperLayer::Top)];
    let bottom = vec![PcbLayer::Copper(CopperLayer::Bottom), mech(1)];
    b.footprints[0].keepouts = vec![own_keepout(0x41, top.clone())];
    b.footprints[1].keepouts = vec![own_keepout(0x42, bottom.clone())];

    let swap = swap_commands(&b, &ids(&[U1, U2]), &template()).unwrap();
    for command in swap.commands {
        command.apply(&mut b).unwrap();
    }
    let r1 = &fp(&b, U1).keepouts;
    assert_eq!(r1.len(), 1);
    assert_eq!(r1[0].layers, top);
    assert_ne!(r1[0].uuid, Uuid::from_u128(0x41), "a fresh uuid");
    let r2 = &fp(&b, U2).keepouts;
    assert_eq!(r2.len(), 1);
    assert_eq!(r2[0].layers, bottom);
    assert_ne!(r2[0].uuid, Uuid::from_u128(0x42), "a fresh uuid");
}

/// A text drawing on `layer` at (x, 0), with `style`.
fn free_text(
    text: &str,
    layer: &str,
    x: f64,
    style: signex_types::pcb_text_face::FreeTextStyle,
) -> signex_types::pcb::FpGraphic {
    serde_json::from_value::<signex_types::pcb::FpGraphic>(serde_json::json!({
        "graphic_type": "text", "layer": layer, "text": text, "font_size": 1.0,
        "position": {"x": x, "y": 0.0}
    }))
    .map(|graphic| signex_types::pcb::FpGraphic {
        text_style: style,
        ..graphic
    })
    .unwrap()
}

/// An inverted look in `font` with the own mirror `mirrored`.
fn styled(font: &str, mirrored: Option<bool>) -> FreeTextStyle {
    FreeTextStyle {
        face: BoardTextFace {
            font: Some(font.into()),
            inverted: true,
            ..Default::default()
        },
        mirrored,
        drawn_glyphs: None,
    }
}

/// Swap R1 alone for `library` and hand back its free texts' looks.
fn swapped_looks(b: &mut PcbBoard, library: &Footprint) -> (usize, Vec<FreeTextStyle>) {
    let swap = swap_commands(b, &ids(&[U1]), library).unwrap();
    let lost = swap.lost_looks.iter().map(|(_, n)| n).sum();
    for command in swap.commands {
        command.apply(b).unwrap();
    }
    let looks = fp(b, U1).graphics.iter().map(|g| g.text_style.clone());
    (lost, looks.collect())
}

/// r8: two texts of the same words on one layer keep their own looks when
/// the library lists them the other way round: each goes to the text
/// nearest its place, not to the first in the list.
#[test]
fn reordered_duplicate_free_texts_keep_their_own_looks() {
    let mut b = board();
    b.footprints[0].graphics = vec![
        free_text("J5", "TopSilkscreen", 1.0, styled("Roboto", Some(true))),
        free_text("J5", "TopSilkscreen", 9.0, styled("Arial", None)),
    ];
    let mut library = template();
    library.graphics = vec![
        free_text("J5", "TopSilkscreen", 9.2, FreeTextStyle::default()),
        free_text("J5", "TopSilkscreen", 1.1, FreeTextStyle::default()),
    ];
    let (lost, looks) = swapped_looks(&mut b, &library);
    assert_eq!(looks, [styled("Arial", None), styled("Roboto", Some(true))]);
    assert_eq!(lost, 0);
}

/// r8: a library that inserts a third text of the same words before the
/// two the board had leaves the new one plain and the old two their looks.
#[test]
fn an_inserted_duplicate_free_text_takes_no_old_look() {
    let mut b = board();
    b.footprints[0].graphics = vec![
        free_text("J5", "TopSilkscreen", 1.0, styled("Roboto", Some(true))),
        free_text("J5", "TopSilkscreen", 9.0, styled("Arial", None)),
    ];
    let mut library = template();
    library.graphics = vec![
        free_text("J5", "TopSilkscreen", 5.0, FreeTextStyle::default()),
        free_text("J5", "TopSilkscreen", 1.0, FreeTextStyle::default()),
        free_text("J5", "TopSilkscreen", 9.0, FreeTextStyle::default()),
    ];
    let (lost, looks) = swapped_looks(&mut b, &library);
    assert!(looks[0].is_default(), "the inserted text");
    assert_eq!(looks[1], styled("Roboto", Some(true)));
    assert_eq!(looks[2], styled("Arial", None));
    assert_eq!(lost, 0);
}

/// #4582: a swapped part keeps the look its free texts were given. Each
/// template text takes the style of an old text of the same words and
/// layer, the nearest in the footprint's frame, on either side; the
/// template brings the place; a text with no match keeps the template's
/// own look, and the old look it drops is counted.
#[test]
fn a_swap_keeps_the_look_of_each_matching_free_text() {
    let mut b = board();
    for (fp, layer) in [(0, "TopSilkscreen"), (1, "BottomSilkscreen")] {
        b.footprints[fp].graphics = vec![
            free_text("J5", layer, 4.0, styled("Roboto", Some(false))),
            free_text("J5", layer, 5.0, styled("Arial", None)),
            free_text("Q", layer, 6.0, styled("Arial", Some(true))),
        ];
    }
    let mut library = template();
    library.graphics = vec![
        free_text("J5", "TopSilkscreen", 4.0, FreeTextStyle::default()),
        free_text("J5", "TopSilkscreen", 5.0, FreeTextStyle::default()),
        free_text("R", "TopSilkscreen", 6.0, FreeTextStyle::default()),
    ];
    let swap = swap_commands(&b, &ids(&[U1, U2]), &library).unwrap();
    let lost = vec![("R1".to_string(), 1), ("R2".to_string(), 1)];
    assert_eq!(swap.lost_looks, lost, "the Q of each part has no match");
    for command in swap.commands {
        command.apply(&mut b).unwrap();
    }
    for id in [U1, U2] {
        let texts = &fp(&b, id).graphics;
        assert_eq!(texts[0].text_style, styled("Roboto", Some(false)), "{id}");
        assert_eq!(texts[1].text_style, styled("Arial", None), "{id}");
        assert!(texts[2].text_style.is_default(), "{id}: no old R");
        let xs: Vec<f64> = texts.iter().map(|t| t.position.unwrap().x.abs()).collect();
        assert_eq!(xs, [4.0, 5.0, 6.0], "{id}: the template's place");
    }
}
