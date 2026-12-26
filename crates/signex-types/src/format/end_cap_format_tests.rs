//! #2575: a track's, arc's and board line's end cap is written only when
//! not Round, reads back as saved, and a board with one writes
//! `snxpcb/1.15`, which a build that knows only 1.14 opens read-only. A
//! board whose every cap is Round keeps its token, byte for byte.

use uuid::Uuid;

use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{BoardGraphic, PcbBoard, Point, Segment, TrackAttributes};
use crate::pcb_arc::TrackArc;
use crate::pcb_end_cap::EndCap;

fn track(cap: EndCap) -> Segment {
    Segment {
        uuid: Uuid::from_u128(1),
        start: Point::new(0.0, 0.0),
        end: Point::new(5.0, 0.0),
        width: 0.25,
        layer: "TopCopper".into(),
        net: 0,
        locked: false,
        attributes: TrackAttributes {
            end_cap: cap,
            ..TrackAttributes::default()
        },
        unknown_columns: Default::default(),
    }
}

fn arc(cap: EndCap) -> TrackArc {
    TrackArc {
        uuid: Uuid::from_u128(2),
        start: Point::new(0.0, 0.0),
        mid: Point::new(1.0, 1.0),
        end: Point::new(2.0, 0.0),
        width: 0.2,
        layer: "TopCopper".into(),
        net: 0,
        locked: false,
        end_cap: cap,
    }
}

fn line(cap: EndCap) -> BoardGraphic {
    BoardGraphic {
        uuid: Uuid::from_u128(3),
        graphic_type: "line".into(),
        layer: "TopSilkscreen".into(),
        width: 0.15,
        start: Some(Point::new(0.0, 2.0)),
        end: Some(Point::new(4.0, 2.0)),
        center: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        locked: false,
        end_cap: cap,
        filled: false,
    }
}

/// A board with one track, one arc and one line, each ending in its cap.
fn board_with(track_cap: EndCap, arc_cap: EndCap, line_cap: EndCap) -> PcbBoard {
    let mut board = empty_board();
    board.segments.push(track(track_cap));
    board.free.arcs.push(arc(arc_cap));
    board.graphics.push(line(line_cap));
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

/// The policy of a build that stops at `snxpcb/1.14`, before end caps.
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
fn each_end_cap_writes_snxpcb_1_15_and_round_trips() {
    use EndCap::{Flat, Round, Square};
    for (track_cap, arc_cap, line_cap) in [
        (Square, Round, Round),
        (Round, Flat, Round),
        (Round, Round, Square),
        (Flat, Square, Flat),
    ] {
        let board = board_with(track_cap, arc_cap, line_cap);
        let text = save(&board);
        assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_15, "{text}");
        let file = SnxPcb::parse(&text).unwrap();
        assert!(!file.is_from_newer_minor(), "this build reads 1.15");
        assert_eq!(file.board.segments[0].attributes.end_cap, track_cap);
        assert!(file.board.segments[0].unknown_columns.is_empty());
        assert_eq!(file.board.free.arcs[0].end_cap, arc_cap);
        assert_eq!(file.board.graphics[0].end_cap, line_cap);
        assert_eq!(
            file.write_string().unwrap(),
            text,
            "a re-save is byte-identical"
        );
    }
}

/// A board whose caps are all Round writes no cap and keeps its token;
/// setting the last cap back to Round writes the bytes it had before.
#[test]
fn a_board_of_round_ends_keeps_its_token_byte_for_byte() {
    let round = board_with(EndCap::Round, EndCap::Round, EndCap::Round);
    let before = save(&round);
    assert!(!before.contains("end_cap"), "{before}");
    assert_eq!(token_of(&before), SNXPCB_FORMAT_V1);
    let square = board_with(EndCap::Square, EndCap::Round, EndCap::Round);
    assert_eq!(token_of(&save(&square)), SNXPCB_FORMAT_V1_15);
    assert_eq!(save(&round), before, "the file is what it was");
}

/// A build whose policy stops at `snxpcb/1.14` sees a board with an end cap
/// as newer: it opens it read-only and refuses its saves instead of
/// dropping the caps.
#[test]
fn an_end_cap_opens_read_only_in_a_build_that_knows_only_1_14() {
    let text = save(&board_with(EndCap::Flat, EndCap::Round, EndCap::Round));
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
