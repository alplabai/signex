//! #4503: a board string's own mirror rides its `[[extras.board.texts]]`
//! table as `mirrored`, written only while set, and needs `snxpcb/1.33`,
//! which an older build opens read-only. A string that follows its layer's
//! side writes no key and keeps its lower token, byte for byte. Policy:
//! `docs/FORMAT_VERSIONS.md`.

use uuid::Uuid;

use super::{SNXPCB_FORMAT_BOARD_TEXT_MIRROR, SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES};
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{BoardText, PcbBoard, Point};
use crate::pcb_text_face::BoardTextFace;

fn string(layer: &str, mirrored: Option<bool>) -> BoardText {
    BoardText {
        uuid: Uuid::from_u128(0x4503),
        text: "LOGO".into(),
        position: Point::new(10.0, 5.0),
        layer: layer.into(),
        font_size: 1.5,
        rotation: 0.0,
        locked: false,
        face: BoardTextFace::default(),
        mirrored,
        drawn_glyphs: None,
    }
}

fn with(text: BoardText) -> PcbBoard {
    let mut board = empty_board();
    board.texts.push(text);
    board
}

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().expect("write")
}

fn load(text: &str) -> PcbBoard {
    SnxPcb::parse(text).expect("parse").board
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.split('"').nth(1))
        .unwrap_or_default()
}

/// A mirror of the string's own, either way, is written once, needs 1.33
/// and reads back the same; a re-save is byte-identical.
#[test]
fn a_strings_own_mirror_round_trips_on_its_token() {
    for (layer, own) in [("BottomSilkscreen", false), ("TopSilkscreen", true)] {
        let text = save(&with(string(layer, Some(own))));
        assert_eq!(token_of(&text), SNXPCB_FORMAT_BOARD_TEXT_MIRROR, "{text}");
        let key = format!("mirrored = {own}");
        assert_eq!(text.matches(&key).count(), 1, "{key}: {text}");
        let back = load(&text);
        assert_eq!(back.texts[0].mirrored, Some(own), "{layer}");
        assert_eq!(save(&back), text, "a re-save is byte-identical");
    }
}

/// A string that follows its side writes no key and keeps the lower token;
/// setting a mirror and returning to the side gives back the same bytes,
/// and a file written before the key reads the string as following it.
#[test]
fn a_string_by_its_side_keeps_its_bytes_and_token() {
    let mut board = with(string("BottomSilkscreen", None));
    let before = save(&board);
    assert_ne!(
        token_of(&before),
        SNXPCB_FORMAT_BOARD_TEXT_MIRROR,
        "{before}"
    );
    assert!(!before.contains("mirrored"), "{before}");
    assert_eq!(load(&before).texts[0].mirrored, None);
    assert_eq!(save(&load(&before)), before, "a re-save is byte-identical");
    board.texts[0].mirrored = Some(false);
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_BOARD_TEXT_MIRROR);
    board.texts[0].mirrored = None;
    assert_eq!(save(&board), before);
}

/// A build that knows only 1.27 (the string faces) or only up to 1.32 (the
/// build just before this one) opens a board with a string's own mirror
/// read-only and refuses its save, so the key is never dropped.
#[test]
fn an_older_build_opens_a_strings_own_mirror_read_only() {
    let text = save(&with(string("BottomSilkscreen", Some(false))));
    let token = token_of(&text);
    for older_current in [SNXPCB_FORMAT_V1_27, SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES] {
        let cut = (SNXPCB_VERSION.readable.iter())
            .position(|token| *token == older_current)
            .expect("the older token is read");
        let older = FormatVersion {
            current: older_current,
            readable: &SNXPCB_VERSION.readable[..=cut],
            ..SNXPCB_VERSION
        };
        assert!(older.read(Some(token)).is_ok(), "{older_current}");
        assert!(older.is_newer_minor(token), "{older_current}");
        assert!(
            older.refuse_save(SNXPCB_FORMAT_BOARD_TEXT_MIRROR).is_err(),
            "{older_current}"
        );
    }
    // The footprint free text (#4582) came after it: this build reads the
    // string mirror token as its own.
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_BOARD_TEXT_MIRROR));
    assert_eq!(
        SNXPCB_VERSION.current,
        super::SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT
    );
}

/// The own mirror is part of the string's equality: a string mirrored
/// against its side is another string.
#[test]
fn the_own_mirror_is_compared() {
    let by_side = string("BottomSilkscreen", None);
    assert_ne!(by_side, string("BottomSilkscreen", Some(false)));
    assert_ne!(by_side, string("BottomSilkscreen", Some(true)));
    assert_eq!(by_side, string("BottomSilkscreen", None));
}

/// A `mirrored` that is not `true` or `false` is a load error, never read
/// as following the side.
#[test]
fn a_mirror_that_is_not_a_switch_is_refused_on_load() {
    let text = save(&with(string("BottomSilkscreen", Some(true))));
    assert_eq!(text.matches("mirrored = true").count(), 1, "{text}");
    for bad in ["mirrored = \"yes\"", "mirrored = 1"] {
        let broken = text.replace("mirrored = true", bad);
        assert!(SnxPcb::parse(&broken).is_err(), "{bad} loaded");
    }
}
