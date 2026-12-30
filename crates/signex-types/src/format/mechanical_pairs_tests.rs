//! #4331: mechanical layer pairs round-trip in
//! `[[extras.board.mechanical_pairs]]` with no new token; a board without
//! one writes as before, and a build that does not know the key keeps it.

use super::tests::empty_board;
use super::*;
use crate::pcb::PcbBoard;
use crate::pcb_mechanical_pairs::MechanicalPairs;

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().unwrap()
}

fn with_pairs(numbers: &[(u8, u8)]) -> PcbBoard {
    let mut board = empty_board();
    board.options.mechanical_pairs =
        MechanicalPairs::from_numbers(numbers.iter().copied()).unwrap();
    board
}

#[test]
fn pairs_round_trip_without_a_new_token() {
    let board = with_pairs(&[(15, 13), (1, 2)]);
    let text = save(&board);
    assert_eq!(snxpcb_token(&board), snxpcb_token(&empty_board()));
    assert!(
        text.contains("[[extras.board.mechanical_pairs]]\nfirst = 1\nsecond = 2"),
        "{text}"
    );
    assert!(text.contains("first = 13\nsecond = 15"), "{text}");
    assert!(!text.contains("[board_options]"), "pairs alone: {text}");
    let file = SnxPcb::parse(&text).unwrap();
    assert!(!file.is_from_newer_minor());
    assert_eq!(
        file.board.options.mechanical_pairs,
        board.options.mechanical_pairs
    );
    assert!(file.board.unknown.extras.is_empty(), "owned, not unknown");
    assert_eq!(file.write_string().unwrap(), text, "re-save is identical");
}

#[test]
fn clearing_the_last_pair_writes_the_board_as_before() {
    let before = save(&empty_board());
    let mut board = with_pairs(&[(1, 2)]);
    board.options.mechanical_pairs = MechanicalPairs::default();
    assert_eq!(save(&board), before);
    assert!(!before.contains("mechanical_pairs"), "{before}");
}

/// What a build without the key does with it: an `[extras.board]` key it
/// does not recognise, array of tables included, is kept and written back.
#[test]
fn a_build_that_does_not_know_a_board_extras_key_keeps_it() {
    let text = save(&with_pairs(&[(1, 2)]));
    let foreign = text.replace("mechanical_pairs", "later_pairs");
    let file = SnxPcb::parse(&foreign).unwrap();
    assert!(file.board.options.mechanical_pairs.is_empty());
    assert!(!file.board.unknown.extras.is_empty(), "kept as unknown");
    let resaved = file.write_string().unwrap();
    assert!(
        resaved.contains("[[extras.board.later_pairs]]\nfirst = 1\nsecond = 2"),
        "{resaved}"
    );
}

#[test]
fn a_pair_this_build_cannot_hold_refuses_the_file() {
    let text = save(&with_pairs(&[(1, 2), (3, 4)]));
    for (from, to) in [
        ("first = 1\n", "first = 33\n"),
        ("second = 2\n", "second = 1\n"),
        ("first = 3\n", "first = 2\n"),
        ("second = 4\n", "second = 0\n"),
    ] {
        let broken = text.replacen(from, to, 1);
        assert_ne!(broken, text, "{from} is in {text}");
        assert!(
            matches!(
                SnxPcb::parse(&broken),
                Err(FormatError::TsvFieldParse { .. })
            ),
            "{to}"
        );
    }
    let huge = text.replacen("first = 1\n", "first = 300\n", 1);
    assert!(SnxPcb::parse(&huge).is_err());
}

/// As a room's unknown key does (#4209): a key in a pair row that this
/// build does not know refuses the board, naming the row and the key, so
/// no save can drop it.
#[test]
fn a_pair_row_with_a_key_this_build_does_not_know_refuses_the_board() {
    let text = save(&with_pairs(&[(1, 2), (3, 4)]));
    let foreign = text.replacen("second = 4\n", "second = 4\nside = \"bottom\"\n", 1);
    assert_ne!(foreign, text);
    match SnxPcb::parse(&foreign) {
        Err(FormatError::TsvFieldParse {
            block, row, field, ..
        }) => {
            assert_eq!(block, "extras.board.mechanical_pairs");
            assert_eq!((row, field.as_str()), (1, "side"));
        }
        other => panic!("not refused by the key: {:?}", other.err()),
    }
}
