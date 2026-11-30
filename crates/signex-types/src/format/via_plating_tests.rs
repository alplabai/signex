//! #2587 — the via plating thickness of the layer stack's finish: written
//! only when set, read back as saved, and a board with one writes
//! `snxpcb/1.15`, which a build that knows only 1.14 opens read-only. A
//! board without one keeps its token, byte for byte.

use super::tests::empty_board;
use super::*;
use crate::format_version::FormatVersion;
use crate::pcb::PcbBoard;
use crate::pcb_stack::{BoardFinish, LayerStack};

/// A board whose stack stores a finish with `plating`.
fn board_with(plating: Option<f64>) -> PcbBoard {
    let mut board = empty_board();
    let mut stack = LayerStack::derived(&[], 1.6);
    stack.finish = Some(BoardFinish {
        plating_mm: plating,
        ..BoardFinish::default()
    });
    board.stackup = Some(stack);
    board
}

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().unwrap()
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.split('"').nth(1))
        .unwrap_or_default()
}

#[test]
fn a_via_plating_writes_snxpcb_1_15_and_round_trips() {
    let board = board_with(Some(0.03));
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_15, "{text}");
    assert!(text.contains("plating_thickness = 0.03"), "{text}");
    let file = SnxPcb::parse(&text).unwrap();
    assert!(!file.is_from_newer_minor(), "this build reads 1.15");
    assert_eq!(file.board.stackup, board.stackup);
    assert_eq!(
        file.board.stackup.as_ref().and_then(LayerStack::plating_mm),
        Some(0.03)
    );
    assert_eq!(
        file.write_string().unwrap(),
        text,
        "a re-save is byte-identical"
    );
}

/// A finish without a plating writes no key and keeps its token; clearing
/// the plating writes the bytes the board had before.
#[test]
fn a_board_without_a_via_plating_keeps_its_token_and_bytes() {
    let mut board = board_with(None);
    let before = save(&board);
    assert!(!before.contains("plating_thickness"), "{before}");
    assert_eq!(token_of(&before), SNXPCB_FORMAT_V1_10, "a finish alone");
    board_finish(&mut board).plating_mm = Some(0.02);
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_15);
    board_finish(&mut board).plating_mm = None;
    assert_eq!(save(&board), before, "the file is what it was");
}

fn board_finish(board: &mut PcbBoard) -> &mut BoardFinish {
    board
        .stackup
        .as_mut()
        .and_then(|s| s.finish.as_mut())
        .unwrap()
}

/// The policy of a build that stops at `snxpcb/1.14`, before batch P1.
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

/// A build whose policy stops at `snxpcb/1.14` sees a board with a via
/// plating as newer: it opens it read-only and refuses its saves, instead
/// of dropping the plating from `[stackup.finish]`.
#[test]
fn a_via_plating_opens_read_only_in_a_build_that_knows_only_1_14() {
    let text = save(&board_with(Some(0.03)));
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
