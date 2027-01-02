//! #4503: a board string's own mirror reaches the fab output through the
//! one placement rule: a bottom string that is not mirrored is written as
//! it reads from the top, the same marks a top string writes.

use signex_types::pcb::{BoardText, PcbBoard};
use signex_types::pcb_text_face::BoardTextFace;
use uuid::Uuid;

use super::fixture::{fixture_board, p};
use crate::fab::FabExtras;
use crate::fab::collect;
use crate::fab::layers::{CopperStack, FabLayer};
use crate::fab::marks::Mark;
use crate::fab::notes::Tally;

fn string(layer: &str, mirrored: Option<bool>) -> BoardText {
    BoardText {
        uuid: Uuid::from_u128(0x4503),
        // No symmetry across the vertical: a mirror shows.
        text: "FL7".into(),
        position: p(3.0, 3.0),
        layer: layer.into(),
        font_size: 1.5,
        rotation: 0.0,
        locked: false,
        face: BoardTextFace::default(),
        mirrored,
        drawn_glyphs: None,
    }
}

fn marks(board: &PcbBoard, layer: FabLayer) -> Vec<Mark> {
    let extras = FabExtras::default();
    let stack = CopperStack::of(board, collect::used_copper(board, &extras).into_iter());
    let mut tally = Tally::default();
    let images = collect::collect(board, &extras, &stack, &mut tally);
    assert_eq!(tally.skipped, 0);
    images.get(&layer).cloned().unwrap_or_default()
}

/// The marks the string alone adds to its layer's image.
fn marks_of(layer: &str, mirrored: Option<bool>) -> Vec<Mark> {
    let fab_layer = FabLayer::of_token(layer).expect("a fab layer");
    let mut board = fixture_board();
    board.texts.clear();
    let before = marks(&board, fab_layer);
    board.texts.push(string(layer, mirrored));
    let added: Vec<Mark> = (marks(&board, fab_layer).into_iter())
        .filter(|mark| !before.contains(mark))
        .collect();
    assert!(
        !added.is_empty(),
        "{layer} {mirrored:?}: the string is written"
    );
    added
}

/// A bottom string with `mirrored: Some(false)` is written reading left to
/// right from the top, exactly as the same string on the top legend; one
/// that follows its side is written mirrored, and a top string mirrored
/// of its own is written as the bottom one by its side.
#[test]
fn a_bottom_string_not_mirrored_is_written_as_it_reads_from_the_top() {
    let top = marks_of("TopSilkscreen", None);
    let bottom_plain = marks_of("BottomSilkscreen", Some(false));
    assert_eq!(bottom_plain, top);
    let bottom_by_side = marks_of("BottomSilkscreen", None);
    assert_ne!(
        bottom_by_side, top,
        "by its side a bottom string is mirrored"
    );
    assert_eq!(marks_of("TopSilkscreen", Some(true)), bottom_by_side);
    assert_eq!(marks_of("BottomSilkscreen", Some(true)), bottom_by_side);
}
