//! #2581: a track's tenting per side is written only when set, reads back
//! as saved, and a board with a tented track writes `snxpcb/1.17`, which a
//! build that knows only 1.16 opens read-only. A board without one keeps
//! its token, byte for byte.

use uuid::Uuid;

use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{MaskExpansion, PcbBoard, Point, Segment, TrackAttributes};

fn track(layer: &str, attributes: TrackAttributes) -> Segment {
    Segment {
        uuid: Uuid::from_u128(1),
        start: Point::new(0.0, 0.0),
        end: Point::new(5.0, 0.0),
        width: 0.25,
        layer: layer.into(),
        net: 0,
        locked: false,
        attributes,
        unknown_columns: Default::default(),
    }
}

fn manual() -> TrackAttributes {
    TrackAttributes {
        solder_mask: MaskExpansion::Manual { mm: 0.05 },
        ..TrackAttributes::default()
    }
}

fn board_with(attributes: TrackAttributes) -> PcbBoard {
    let mut board = empty_board();
    board.segments.push(track("TopCopper", attributes));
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

/// The policy of a build that stops at `snxpcb/1.16`, before track tenting.
fn one_sixteen() -> FormatVersion {
    let at = SNXPCB_VERSION
        .readable
        .iter()
        .position(|t| *t == SNXPCB_FORMAT_V1_16)
        .expect("1.16 is readable");
    FormatVersion {
        current: SNXPCB_FORMAT_V1_16,
        readable: &SNXPCB_VERSION.readable[..=at],
        ..SNXPCB_VERSION
    }
}

#[test]
fn each_tented_side_writes_snxpcb_1_17_and_round_trips() {
    for (top, bottom) in [(true, false), (false, true), (true, true)] {
        let attributes = TrackAttributes {
            tented_top: top,
            tented_bottom: bottom,
            ..manual()
        };
        let text = save(&board_with(attributes));
        assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_17, "{text}");
        let file = SnxPcb::parse(&text).unwrap();
        assert!(!file.is_from_newer_minor(), "this build reads 1.17");
        assert_eq!(file.board.segments[0].attributes, attributes);
        assert!(file.board.segments[0].unknown_columns.is_empty());
        assert_eq!(
            file.write_string().unwrap(),
            text,
            "a re-save is byte-identical"
        );
    }
}

/// A board with no tented track writes no tenting cell and keeps its
/// token; untenting the last track writes the bytes it had before.
#[test]
fn a_board_without_tented_tracks_keeps_its_token_byte_for_byte() {
    let open = board_with(manual());
    let before = save(&open);
    assert!(!before.contains("tented"), "{before}");
    assert_eq!(token_of(&before), SNXPCB_FORMAT_V1);
    let tented = board_with(TrackAttributes {
        tented_top: true,
        ..manual()
    });
    assert_eq!(token_of(&save(&tented)), SNXPCB_FORMAT_V1_17);
    assert_eq!(save(&open), before, "the file is what it was");
}

/// A build whose policy stops at `snxpcb/1.16` sees a board with a tented
/// track as newer: it opens it read-only and refuses its saves instead of
/// opening the mask over the track.
#[test]
fn a_tented_track_opens_read_only_in_a_build_that_knows_only_1_16() {
    let text = save(&board_with(TrackAttributes {
        tented_bottom: true,
        ..TrackAttributes::default()
    }));
    let token = token_of(&text);
    assert_eq!(token, SNXPCB_FORMAT_V1_17);
    let older = one_sixteen();
    assert!(older.is_newer_minor(token), "{token}");
    assert!(older.refuse_save(token).is_err(), "{token}");
    assert!(
        !older.is_newer_minor(SNXPCB_FORMAT_V1_16),
        "1.16 is its own"
    );
}
