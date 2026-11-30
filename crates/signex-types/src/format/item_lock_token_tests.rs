//! #2582 — the lock of a board arc, string, dimension, drawing or copper
//! area: a `locked = true` key written only when on and read back as saved.
//! A board with one writes `snxpcb/1.15` (the batch P1 token, Caner
//! 2026-11-29), which a build that knows only 1.14 opens read-only; a board
//! without one keeps its token, byte for byte.

use uuid::Uuid;

use super::*;
use crate::format::SnxPcb;
use crate::format::tests::empty_board;
use crate::format_version::FormatVersion;
use crate::pcb::{BoardGraphic, BoardText, PcbBoard, Point, Zone};
use crate::pcb_arc::TrackArc;
use crate::pcb_dimension::LinearDimension;

/// A board with one pour, string, drawing, arc and dimension, all unlocked.
fn board() -> PcbBoard {
    let mut board = empty_board();
    let zone: Zone = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0x301), "layer": "TopCopper", "fill_type": "pour",
        "outline": [{"x": 0.0, "y": 0.0}, {"x": 4.0, "y": 0.0}, {"x": 4.0, "y": 3.0}]
    }))
    .unwrap();
    let text: BoardText = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0x401), "text": "rev A", "position": {"x": 5.0, "y": 5.0},
        "layer": "TopSilkscreen", "font_size": 1.0
    }))
    .unwrap();
    let graphic: BoardGraphic = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0x701), "graphic_type": "line", "layer": "TopSilkscreen",
        "width": 0.1, "start": {"x": 0.0, "y": 9.0}, "end": {"x": 5.0, "y": 9.0},
        "center": null
    }))
    .unwrap();
    board.zones.push(zone);
    board.texts.push(text);
    board.graphics.push(graphic);
    board.free.arcs.push(TrackArc {
        uuid: Uuid::from_u128(0x501),
        start: Point::new(10.0, 0.0),
        mid: Point::new(12.0, 2.0),
        end: Point::new(14.0, 0.0),
        width: 0.2,
        layer: "TopSilkscreen".into(),
        net: 0,
        locked: false,
        end_cap: Default::default(),
    });
    board.free.dimensions.push(LinearDimension::new(
        Uuid::from_u128(0x601),
        Point::new(0.0, 20.0),
        Point::new(10.0, 20.0),
        2.0,
    ));
    board
}

/// The lockable kinds of [`board`]: a pour, a string, a drawing, an arc and
/// a dimension, by index.
const KINDS: std::ops::Range<usize> = 0..5;

/// The lock of the item of kind `kind` on `b`.
fn lock_of(b: &mut PcbBoard, kind: usize) -> &mut bool {
    match kind {
        0 => &mut b.zones[0].locked,
        1 => &mut b.texts[0].locked,
        2 => &mut b.graphics[0].locked,
        3 => &mut b.free.arcs[0].locked,
        _ => &mut b.free.dimensions[0].locked,
    }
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

/// The policy of a build that stops at `snxpcb/1.14`, before the locks.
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
fn each_lock_writes_snxpcb_1_15_and_round_trips() {
    for kind in KINDS {
        let mut board = board();
        *lock_of(&mut board, kind) = true;
        assert!(board_has_item_locks(&board));
        let text = save(&board);
        assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_15, "{text}");
        assert!(text.contains("locked = true"), "{text}");
        let mut file = SnxPcb::parse(&text).unwrap();
        assert!(!file.is_from_newer_minor(), "this build reads 1.15");
        assert!(*lock_of(&mut file.board, kind), "the lock reads back");
        assert_eq!(
            file.write_string().unwrap(),
            text,
            "a re-save is byte-identical"
        );
    }
}

/// A board with no lock writes no `locked` key and keeps its token; clearing
/// the last lock writes the bytes it had before.
#[test]
fn a_board_without_a_lock_keeps_its_token_and_bytes() {
    let mut board = board();
    let before = save(&board);
    assert!(!before.contains("locked"), "{before}");
    assert_ne!(token_of(&before), SNXPCB_FORMAT_V1_15);
    for kind in KINDS {
        *lock_of(&mut board, kind) = true;
        assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_15);
        *lock_of(&mut board, kind) = false;
        assert_eq!(save(&board), before, "the file is what it was");
    }
}

/// A build whose policy stops at `snxpcb/1.14` sees a board with a lock as
/// newer: it opens it read-only and refuses its saves, instead of dropping
/// the lock and letting the item be moved.
#[test]
fn a_locked_board_opens_read_only_in_a_build_that_knows_only_1_14() {
    for kind in KINDS {
        let mut board = board();
        *lock_of(&mut board, kind) = true;
        let text = save(&board);
        let token = token_of(&text);
        assert_eq!(token, SNXPCB_FORMAT_V1_15);
        let older = one_fourteen();
        assert!(older.is_newer_minor(token), "{token}");
        assert!(older.refuse_save(token).is_err(), "{token}");
        assert!(
            !older.is_newer_minor(SNXPCB_FORMAT_POCKETS),
            "1.14 is its own"
        );
    }
}
