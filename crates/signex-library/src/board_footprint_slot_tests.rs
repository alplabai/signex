//! Slotted drills on placement (#3128): carried exactly, never refused or
//! rounded, unless the slot cannot be cut.

use signex_types::object_id::UuidV7Ids;
use signex_types::part::FootprintResolveError;
use signex_types::pcb::{self, PadType};
use signex_types::pcb_drill_slot::DrillSlot;

use super::*;

fn slotted(length: f64, hole_rotation: Option<f64>) -> Pad {
    Pad {
        number: "1".into(),
        kind: PadKind::Tht,
        shape: PadShape::Oval,
        size: [3.0, 1.6],
        position: [2.54, 0.0],
        rotation: 90.0,
        layers: vec![LayerId::new("*.Cu"), LayerId::new("*.Mask")],
        drill: Some(Drill {
            diameter: 0.8,
            slot_length: Some(length),
        }),
        hole_rotation_deg: hole_rotation,
        ..Pad::default()
    }
}

fn place(pad: Pad) -> Result<pcb::Pad, FootprintResolveError> {
    let mut fp = Footprint::empty("CONN-SLOT");
    fp.pads = vec![pad];
    board_footprint(&fp, &mut UuidV7Ids).map(|fp| fp.pads.into_iter().next().unwrap())
}

#[test]
fn a_slotted_drill_is_placed_with_its_exact_length_and_hole_rotation() {
    let board = place(slotted(2.0, Some(15.0))).expect("a slotted pad places");
    assert_eq!(board.pad_type, PadType::Thru);
    assert_eq!(
        board.drill,
        Some(pcb::DrillDef {
            diameter: 0.8,
            shape: "oval".into(),
            slot: Some(DrillSlot {
                length: 2.0,
                rotation: 15.0,
            }),
        })
    );
    // The pad itself is carried as before: size, place and turn.
    assert_eq!(board.size, Point { x: 3.0, y: 1.6 });
    assert_eq!(board.rotation, 90.0);
}

#[test]
fn a_slot_without_a_hole_rotation_runs_along_the_pads_own_x_axis() {
    let board = place(slotted(2.0, None)).unwrap();
    assert_eq!(
        board.drill.and_then(|d| d.slot).map(|s| s.rotation),
        Some(0.0)
    );
}

#[test]
fn a_slot_that_cannot_be_cut_is_refused_naming_it() {
    for (length, what) in [
        (0.5, "slotted drill shorter than its width"),
        (f64::NAN, "slotted drill value that is not a number"),
    ] {
        match place(slotted(length, None)) {
            Err(FootprintResolveError::Unconvertible { what: got, value }) => {
                assert_eq!(got, what);
                assert!(value.starts_with("pad 1:"), "{value}");
            }
            other => panic!("expected a refusal for {length}, got {other:?}"),
        }
    }
    let mut turned = slotted(2.0, Some(f64::INFINITY));
    turned.number = "7".into();
    assert!(matches!(
        place(turned),
        Err(FootprintResolveError::Unconvertible {
            what: "slotted drill value that is not a number",
            ..
        })
    ));
}

#[test]
fn a_placed_slot_saves_and_reopens_unchanged() {
    use signex_types::format::SnxPcb;
    let mut board = pcb::PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        unknown: Default::default(),
        uuid: uuid::Uuid::nil(),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: vec![],
        layers: vec![],
        setup: None,
        nets: vec![],
        footprints: vec![],
        segments: vec![],
        vias: vec![],
        zones: vec![],
        graphics: vec![],
        texts: vec![],
        free: Default::default(),
    };
    let mut fp = board_footprint(
        &{
            let mut fp = Footprint::empty("CONN-SLOT");
            fp.pads = vec![slotted(2.0, Some(15.0))];
            fp
        },
        &mut UuidV7Ids,
    )
    .unwrap();
    fp.reference = "J1".into();
    board.footprints.push(fp);
    let text = SnxPcb::new(board.clone()).write_string().unwrap();
    assert!(text.contains("snxpcb/1.16"), "{text}");
    assert!(text.contains("2000000;15"), "{text}");
    let back = SnxPcb::parse(&text).unwrap().board;
    assert_eq!(
        back.footprints[0].pads[0].drill,
        board.footprints[0].pads[0].drill
    );
    let again = SnxPcb::new(back).write_string().unwrap();
    assert_eq!(again, text, "a re-save is byte for byte");
}
