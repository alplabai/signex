//! #3201 (footprint-owned, Caner 2026-11-30): a placed part's own cutouts
//! and pockets move, turn and flip with it, an update from the library
//! replaces them, and every placement carries them with uuids of its own.

use signex_types::pcb::{Footprint, PcbBoard, Point};
use signex_types::pcb_sketch::PcbCutout;
use signex_types::sketch::attr::PocketSide;
use uuid::Uuid;

use super::part_place::PartToPlace;
use super::tests::{FP_A, FP_B, board, id, snapshot};
use super::*;

/// A library footprint in its top-side form with one pocket (0.6 mm deep,
/// cut from its own face) and one through cutout.
fn template(depth: f64) -> Footprint {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0xe0), "footprint_id": "USB_C_Receptacle",
        "position": {"x": 0.0, "y": 0.0}, "rotation": 0.0, "layer": "TopCopper",
        "cutouts": [
            {"uuid": Uuid::from_u128(0xe1),
             "boundary": [{"x": 1.0, "y": 0.0}, {"x": 3.0, "y": 0.0},
                          {"x": 3.0, "y": 1.0}, {"x": 1.0, "y": 1.0}],
             "through": false, "depth": depth},
            {"uuid": Uuid::from_u128(0xe2),
             "boundary": [{"x": -2.0, "y": -1.0}, {"x": -1.0, "y": -1.0},
                          {"x": -1.0, "y": 1.0}],
             "through": true}
        ],
        "properties": [{"key": "Reference", "value": ""}, {"key": "Value", "value": ""}]
    }))
    .unwrap()
}

/// The board's cutouts as owned values, board coordinates.
fn placed(board: &PcbBoard) -> Vec<PcbCutout> {
    board
        .cutouts()
        .into_iter()
        .map(|c| c.into_owned())
        .collect()
}

fn first_corner(board: &PcbBoard) -> Point {
    placed(board)[0].boundary[0]
}

/// The test board with footprint A carrying the template's cutouts.
fn board_with_pockets() -> PcbBoard {
    let mut b = board();
    b.footprints[0].cutouts = template(0.6).cutouts;
    b.footprints[0].rotation = 0.0;
    b
}

fn near(a: Point, x: f64, y: f64) -> bool {
    (a.x - x).abs() < 1e-9 && (a.y - y).abs() < 1e-9
}

#[test]
fn moving_a_part_moves_its_pockets() {
    let mut b = board_with_pockets();
    let at = b.footprints[0].position;
    assert!(near(first_corner(&b), at.x + 1.0, at.y), "{at:?}");
    BoardCommand::MoveFootprint {
        footprint: id(FP_A),
        to: Point::new(30.0, 5.0),
    }
    .apply(&mut b)
    .unwrap();
    assert!(near(first_corner(&b), 31.0, 5.0));
    assert_eq!(
        b.footprints[0].cutouts,
        template(0.6).cutouts,
        "stored local"
    );
}

#[test]
fn rotating_a_part_turns_its_pockets() {
    let mut b = board_with_pockets();
    let at = b.footprints[0].position;
    BoardCommand::Rotate {
        footprint: id(FP_A),
        degrees: 90.0,
    }
    .apply(&mut b)
    .unwrap();
    // (1, 0) turned a quarter counter-clockwise is (0, 1).
    assert!(near(first_corner(&b), at.x, at.y + 1.0));
}

#[test]
fn flipping_a_part_mirrors_its_pockets_and_cuts_them_from_the_other_face() {
    let mut b = board_with_pockets();
    let before = snapshot(&b);
    let at = b.footprints[0].position;
    let flipped = BoardCommand::Flip {
        footprint: id(FP_A),
    }
    .apply(&mut b)
    .unwrap();
    let pockets = placed(&b);
    assert_eq!(pockets[0].side, PocketSide::Bottom);
    assert_eq!(
        pockets[1].side,
        PocketSide::Top,
        "a through cutout has no face"
    );
    // Mirrored about the part's vertical axis; the order reverses so the
    // winding stays, which puts (1, 0) last.
    let last = *pockets[0].boundary.last().unwrap();
    assert!(near(last, at.x - 1.0, at.y), "{last:?}");
    flipped.inverse.apply(&mut b).unwrap();
    assert_eq!(snapshot(&b), before, "undo restores the faces exactly");
}

#[test]
fn an_update_from_the_library_refreshes_a_parts_pockets() {
    let mut b = board_with_pockets();
    let mut newer = template(0.9);
    newer.cutouts.truncate(1);
    BoardCommand::ReplaceFootprint {
        footprint: id(FP_A),
        with: Box::new(newer.clone()),
    }
    .apply(&mut b)
    .unwrap();
    assert_eq!(b.footprints[0].cutouts, newer.cutouts);
    assert_eq!(placed(&b)[0].depth, Some(0.9));

    // On the bottom the template is flipped, pockets included.
    BoardCommand::ReplaceFootprint {
        footprint: id(FP_B),
        with: Box::new(template(0.6)),
    }
    .apply(&mut b)
    .unwrap();
    let bottom = &b.footprints[1];
    assert_eq!(bottom.layer, "BottomCopper");
    assert_eq!(bottom.cutouts[0].side, PocketSide::Bottom);
}

#[test]
fn a_placed_part_carries_its_pockets_with_uuids_of_its_own() {
    let mut part = PartToPlace::new(template(0.6), "J", "USB-C").unwrap();
    let a = part.footprint_at(
        Uuid::from_u128(0x100),
        Point::new(5.0, 5.0),
        "J1",
        &Default::default(),
    );
    let b = part.footprint_at(
        Uuid::from_u128(0x200),
        Point::new(9.0, 5.0),
        "J2",
        &Default::default(),
    );
    assert_eq!(a.cutouts.len(), 2);
    assert_eq!(a.cutouts[0].depth, Some(0.6));
    let uuids = |fp: &Footprint| fp.cutouts.iter().map(|c| c.uuid).collect::<Vec<_>>();
    assert!(uuids(&a).iter().all(|u| !uuids(&b).contains(u)));
    assert!(!uuids(&a).contains(&Uuid::from_u128(0xe1)));

    part.flip();
    let under = part.footprint_at(
        Uuid::from_u128(0x300),
        Point::new(5.0, 5.0),
        "J3",
        &Default::default(),
    );
    assert_eq!(under.layer, "BottomCopper");
    assert_eq!(under.cutouts[0].side, PocketSide::Bottom);
}
