//! #3201 — a placed part's own cutouts and pockets: written in its
//! `[extras.footprints.<uuid>]` table only when it has any, read back as
//! saved, and a board with one writes `snxpcb/1.16`, which a build that
//! knows only 1.14 opens read-only. A board without one keeps its token,
//! byte for byte. `snxpcb/1.15` is #3323's token (the P1 batch); 1.16
//! follows it.

use uuid::Uuid;

use super::tests::empty_board;
use super::*;
use crate::format_version::FormatVersion;
use crate::pcb::{Footprint, PcbBoard, Point};
use crate::pcb_sketch::PcbCutout;
use crate::pcb_stack::{BoardFinish, LayerStack};
use crate::sketch::attr::PocketSide;

const PCB_ID: &str = "pcb_id = \"00000000-0000-0000-0000-000000000000\"\n";

fn square() -> Vec<Point> {
    vec![
        Point::new(-1.0, -0.5),
        Point::new(1.0, -0.5),
        Point::new(1.0, 0.5),
        Point::new(-1.0, 0.5),
    ]
}

fn pocket(side: PocketSide) -> PcbCutout {
    PcbCutout {
        uuid: Uuid::from_u128(0x31),
        boundary: square(),
        edge_radius: 0.2,
        through: false,
        depth: Some(0.8),
        side,
    }
}

fn footprint(layer: &str, cutouts: Vec<PcbCutout>) -> Footprint {
    Footprint {
        uuid: Uuid::from_u128(0x10),
        reference: "J1".into(),
        value: String::new(),
        footprint_id: "USB_C".into(),
        position: Point::new(12.0, 8.0),
        rotation: 90.0,
        layer: layer.into(),
        locked: false,
        pads: Vec::new(),
        graphics: Vec::new(),
        cutouts,
        keepouts: Vec::new(),
        properties: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

fn board_with(cutouts: Vec<PcbCutout>) -> PcbBoard {
    let mut board = empty_board();
    board.footprints.push(footprint("TopCopper", cutouts));
    board
}

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().unwrap()
}

fn token_of(text: &str) -> &str {
    let first = text.lines().next().unwrap_or_default();
    first
        .strip_prefix("format = \"")
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_default()
}

/// The policy of a build that stops at `snxpcb/1.14`, before footprint
/// cutouts.
fn one_fourteen() -> FormatVersion {
    FormatVersion {
        current: SNXPCB_FORMAT_POCKETS,
        readable: &[
            "snxpcb/1",
            "snxpcb/1.1",
            "snxpcb/1.2",
            "snxpcb/1.3",
            SNXPCB_FORMAT_V1,
            SNXPCB_FORMAT_LAYER_COLORS,
            SNXPCB_FORMAT_ROOMS,
            SNXPCB_FORMAT_BOARD_SKETCH_TARGETS,
            SNXPCB_FORMAT_V1_8,
            SNXPCB_FORMAT_V1_9,
            SNXPCB_FORMAT_V1_10,
            SNXPCB_FORMAT_V1_11,
            SNXPCB_FORMAT_V1_12,
            SNXPCB_FORMAT_V1_13,
            SNXPCB_FORMAT_POCKETS,
        ],
        ..SNXPCB_VERSION
    }
}

#[test]
fn a_footprint_pocket_writes_snxpcb_1_16_and_round_trips() {
    for side in [PocketSide::Top, PocketSide::Bottom] {
        let through = PcbCutout {
            uuid: Uuid::from_u128(0x32),
            through: true,
            depth: None,
            ..pocket(PocketSide::Top)
        };
        let board = board_with(vec![pocket(side), through]);
        let text = save(&board);
        assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_16, "{text}");
        assert!(text.contains("depth = 0.8"), "{text}");
        assert_eq!(
            text.contains("side = \"Bottom\""),
            side == PocketSide::Bottom,
            "{text}"
        );
        let file = SnxPcb::parse(&text).unwrap();
        assert!(!file.is_from_newer_minor(), "this build reads 1.16");
        assert_eq!(
            file.board.footprints[0].cutouts,
            board.footprints[0].cutouts
        );
        assert_eq!(
            file.write_string().unwrap(),
            text,
            "a re-save is byte-identical"
        );
    }
}

/// A plain through cutout of a part needs 1.16 too: a 1.14 build would
/// keep it on save but never cut it.
#[test]
fn a_footprint_through_cutout_alone_writes_1_16() {
    let through = PcbCutout {
        through: true,
        depth: None,
        ..pocket(PocketSide::Top)
    };
    assert_eq!(
        snxpcb_token(&board_with(vec![through])),
        SNXPCB_FORMAT_V1_16
    );
}

/// A board whose footprints carry no cutout writes no key and keeps its
/// token; taking the last cutout away writes the bytes it had before.
#[test]
fn a_board_without_footprint_cutouts_keeps_its_token_byte_for_byte() {
    let mut board = board_with(Vec::new());
    let before = save(&board);
    assert!(!before.contains("cutouts"), "{before}");
    assert_eq!(token_of(&before), SNXPCB_FORMAT_V1);
    board.footprints[0].cutouts.push(pocket(PocketSide::Top));
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_16);
    board.footprints[0].cutouts.clear();
    assert_eq!(save(&board), before, "the file is what it was");
}

/// A build that stops at `snxpcb/1.14` sees a board with a footprint
/// pocket as newer: it opens it read-only and refuses its saves, naming the
/// token, instead of dropping the pocket from its outputs.
#[test]
fn a_footprint_pocket_opens_read_only_in_a_build_that_knows_only_1_14() {
    let text = save(&board_with(vec![pocket(PocketSide::Top)]));
    let token = token_of(&text);
    assert_eq!(token, SNXPCB_FORMAT_V1_16);
    let older = one_fourteen();
    assert!(older.is_newer_minor(token), "{token}");
    let err = older.refuse_save(token).unwrap_err();
    assert!(err.to_string().contains("snxpcb/1.16"), "{err}");
    assert!(
        !older.is_newer_minor(SNXPCB_FORMAT_POCKETS),
        "1.14 is its own"
    );
}

/// A token newer than this build's newest (1.22, the board angle step) opens
/// read-only here and its save is refused by name.
#[test]
fn a_newer_snxpcb_token_is_refused_by_name() {
    let newer = SnxPcb::parse(&format!("format = \"snxpcb/1.99\"\n{PCB_ID}")).unwrap();
    assert!(newer.is_from_newer_minor());
    let err = newer.write_string().unwrap_err();
    assert!(err.to_string().contains("snxpcb/1.99"), "{err}");
    assert!(snxpcb_opens_read_only("snxpcb/1.99"));
    assert!(!snxpcb_opens_read_only(SNXPCB_FORMAT_V1_16));
}

/// A 1.15 board (a via plating, #3323's P1 content) opens for editing and
/// keeps 1.15 on save while its parts carry no cutout; a footprint cutout
/// raises it to 1.16, and taking the cutout away writes the 1.15 bytes
/// again.
#[test]
fn a_1_15_board_keeps_1_15_until_a_footprint_cutout_raises_it_to_1_16() {
    let mut board = board_with(Vec::new());
    let mut stack = LayerStack::derived(&[], 1.6);
    stack.finish = Some(BoardFinish {
        plating_mm: Some(0.03),
        ..BoardFinish::default()
    });
    board.stackup = Some(stack);
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_15, "{text}");
    let file = SnxPcb::parse(&text).unwrap();
    assert!(!file.is_from_newer_minor(), "this build edits 1.15");
    assert_eq!(token_of(&file.write_string().unwrap()), SNXPCB_FORMAT_V1_15);
    board.footprints[0].cutouts.push(pocket(PocketSide::Top));
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_16);
    board.footprints[0].cutouts.clear();
    assert_eq!(save(&board), text, "the file is what it was");
}

/// A bottom-side part stores its pocket's side as the board face; the
/// footprint row's layer and the cutout side both round-trip.
#[test]
fn a_bottom_side_part_keeps_its_pocket_side_through_a_save() {
    let mut board = empty_board();
    board
        .footprints
        .push(footprint("BottomCopper", vec![pocket(PocketSide::Bottom)]));
    let file = SnxPcb::parse(&save(&board)).unwrap();
    let fp = &file.board.footprints[0];
    assert_eq!(fp.layer, "BottomCopper");
    assert_eq!(fp.cutouts[0].side, PocketSide::Bottom);
}
