//! #2595 — a board sketch cutout's pocket depth and side: written only when
//! set, read back as saved, and a board with one writes `snxpcb/1.14`,
//! which a build that knows only 1.12 opens read-only. A board without one
//! keeps its token, byte for byte.

use uuid::Uuid;

use super::tests::empty_board;
use super::*;
use crate::format_version::FormatVersion;
use crate::pcb::{PcbBoard, Point};
use crate::pcb_sketch::{BoardSketch, PcbCutout};
use crate::sketch::SketchData;
use crate::sketch::attr::{BoardCutoutAttr, PocketSide};
use crate::sketch::entity::{Entity, EntityKind};
use crate::sketch::id::SketchEntityId;
use crate::sketch::plane::{Plane, PlaneId, PlaneKind};

fn square() -> Vec<Point> {
    vec![
        Point::new(0.0, 0.0),
        Point::new(4.0, 0.0),
        Point::new(4.0, 4.0),
        Point::new(0.0, 4.0),
    ]
}

/// A board whose sketch has one cutout edge tagged with `attr` and one
/// baked cutout `cutout`.
fn board_with(attr: BoardCutoutAttr, cutout: PcbCutout) -> PcbBoard {
    let plane = PlaneId::new();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };
    let a = SketchEntityId::new();
    let b = SketchEntityId::new();
    sketch
        .entities
        .push(Entity::new(a, plane, EntityKind::Point { x: 0.0, y: 0.0 }));
    sketch
        .entities
        .push(Entity::new(b, plane, EntityKind::Point { x: 4.0, y: 0.0 }));
    let mut edge = Entity::new(
        SketchEntityId::new(),
        plane,
        EntityKind::Line { start: a, end: b },
    );
    edge.board_cutout = Some(attr);
    sketch.entities.push(edge);
    let mut board = empty_board();
    board.sketch = Some(BoardSketch {
        sketch,
        cutouts: vec![cutout],
        ..BoardSketch::default()
    });
    board
}

fn through() -> (BoardCutoutAttr, PcbCutout) {
    (
        BoardCutoutAttr::default(),
        PcbCutout {
            uuid: Uuid::from_u128(1),
            boundary: square(),
            edge_radius: 0.0,
            through: true,
            depth: None,
            side: PocketSide::Top,
        },
    )
}

fn pocket(side: PocketSide) -> (BoardCutoutAttr, PcbCutout) {
    let (attr, cutout) = through();
    (
        BoardCutoutAttr {
            through: false,
            depth_expr: Some("0.8mm".into()),
            side,
            ..attr
        },
        PcbCutout {
            through: false,
            depth: Some(0.8),
            side,
            ..cutout
        },
    )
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

/// The policy of a build that stops at `snxpcb/1.12`, before pockets.
fn one_twelve() -> FormatVersion {
    FormatVersion {
        current: SNXPCB_FORMAT_V1_12,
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
        ],
        ..SNXPCB_VERSION
    }
}

#[test]
fn a_pocket_depth_writes_snxpcb_1_14_and_round_trips() {
    for side in [PocketSide::Top, PocketSide::Bottom] {
        let (attr, cutout) = pocket(side);
        let board = board_with(attr, cutout);
        let text = save(&board);
        assert_eq!(token_of(&text), SNXPCB_FORMAT_POCKETS, "{text}");
        assert!(text.contains("depth = 0.8"), "{text}");
        assert!(text.contains("depth_expr = \"0.8mm\""), "{text}");
        assert_eq!(
            text.contains("side = \"Bottom\""),
            side == PocketSide::Bottom,
            "{text}"
        );
        let file = SnxPcb::parse(&text).unwrap();
        assert!(!file.is_from_newer_minor(), "this build reads 1.14");
        assert_eq!(file.board.sketch, board.sketch);
        assert_eq!(
            file.write_string().unwrap(),
            text,
            "a re-save is byte-identical"
        );
    }
}

/// A depth on the sketch attribute alone, before any bake, needs 1.14 too.
#[test]
fn a_depth_on_the_sketch_attribute_alone_writes_1_14() {
    let (attr, _) = pocket(PocketSide::Top);
    let (_, cutout) = through();
    assert_eq!(
        snxpcb_token(&board_with(attr, cutout)),
        SNXPCB_FORMAT_POCKETS
    );
}

/// A board with no depth writes no key and keeps its token; clearing the
/// last depth writes the bytes it had before.
#[test]
fn a_board_without_a_pocket_depth_keeps_its_token() {
    let (attr, cutout) = through();
    let mut board = board_with(attr, cutout);
    let before = save(&board);
    for key in ["depth", "side ="] {
        assert!(!before.contains(key), "{key} written: {before}");
    }
    assert_ne!(token_of(&before), SNXPCB_FORMAT_POCKETS);
    let (pocket_attr, pocket_cutout) = pocket(PocketSide::Bottom);
    set_cutout(&mut board, pocket_attr, pocket_cutout);
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_POCKETS);
    let (attr, cutout) = through();
    set_cutout(&mut board, attr, cutout);
    assert_eq!(save(&board), before, "the file is what it was");
}

/// Replace the board's one cutout and its sketch attribute in place.
fn set_cutout(board: &mut PcbBoard, attr: BoardCutoutAttr, cutout: PcbCutout) {
    let stored = board.sketch.as_mut().unwrap();
    stored.cutouts = vec![cutout];
    for e in &mut stored.sketch.entities {
        if e.board_cutout.is_some() {
            e.board_cutout = Some(attr.clone());
        }
    }
}

/// A build whose policy stops at `snxpcb/1.12` sees a board with a pocket
/// as newer: it opens it read-only and refuses its saves instead of cutting
/// the pocket through.
#[test]
fn a_pocket_opens_read_only_in_a_build_that_knows_only_1_12() {
    let (attr, cutout) = pocket(PocketSide::Top);
    let text = save(&board_with(attr, cutout));
    let token = token_of(&text);
    assert_eq!(token, SNXPCB_FORMAT_POCKETS);
    let older = one_twelve();
    assert!(older.is_newer_minor(token), "{token}");
    assert!(older.refuse_save(token).is_err(), "{token}");
}
