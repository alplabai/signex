//! #3257 (Caner 2026-11-28, option A): Close up is a footprint-only choice.
//! A board sketch never writes `suppressed_pads`, and its token is the one
//! it would have without it. Policy: `docs/FORMAT_VERSIONS.md`.

use super::tests::empty_board;
use super::*;
use crate::pcb::PcbBoard;
use crate::pcb_sketch::BoardSketch;
use crate::sketch::SketchData;
use crate::sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme, SuppressedPads};
use crate::sketch::entity::{Entity, EntityKind};
use crate::sketch::id::SketchEntityId;
use crate::sketch::plane::{Plane, PlaneId, PlaneKind};

/// A board whose sketch holds one point and a linear pattern of it.
fn board_with(suppressed_pads: SuppressedPads) -> PcbBoard {
    let plane = PlaneId::new();
    let source = SketchEntityId::new();
    let mut sketch = SketchData::default();
    sketch.planes.push(Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    });
    sketch.entities.push(Entity::new(
        source,
        plane,
        EntityKind::Point { x: 1.0, y: 1.0 },
    ));
    sketch.arrays.push(Array {
        id: ArrayId::new(),
        kind: ArrayKind::Linear {
            source,
            count_expr: "3".into(),
            dx_expr: "2mm".into(),
            dy_expr: "0mm".into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads,
    });
    let mut board = empty_board();
    board.sketch = Some(BoardSketch {
        sketch,
        ..BoardSketch::default()
    });
    board
}

fn write(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().expect("write")
}

#[test]
fn a_board_pattern_never_writes_suppressed_pads_nor_changes_its_token() {
    // One board, so both files carry the same entity ids.
    let board = board_with(SuppressedPads::Skip);
    let skip = write(&board);
    let mut closed = board;
    if let Some(sketch) = closed.sketch.as_mut() {
        sketch.sketch.arrays[0].suppressed_pads = SuppressedPads::CloseUp;
    }
    let close_up = write(&closed);
    assert!(!close_up.contains("suppressed_pads"), "{close_up}");
    assert_eq!(
        close_up, skip,
        "the board file is the Skip file, byte for byte"
    );
}

#[test]
fn a_board_read_back_holds_no_close_up() {
    let text = write(&board_with(SuppressedPads::CloseUp));
    let file = SnxPcb::parse(&text).expect("parses");
    let sketch = file.board.sketch.expect("sketch").sketch;
    assert!(!sketch.has_close_up_pattern());
}
