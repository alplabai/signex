//! #4383: a board string's face keys ride its own `[[extras.board.texts]]`
//! table, written only while set, and need `snxpcb/1.27`, which an older
//! build opens read-only. A board whose strings set none keeps its lower
//! token, byte for byte; the derived glyphs are never written. Policy:
//! `docs/FORMAT_VERSIONS.md`.

use std::sync::Arc;

use uuid::Uuid;

use super::SNXPCB_FORMAT_V1_27;
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{BoardText, PcbBoard, Point};
use crate::pcb_text_face::{BoardTextFace, DrawnGlyphs, GlyphRegion, GlyphSource};

fn string(face: BoardTextFace) -> BoardText {
    BoardText {
        uuid: Uuid::from_u128(0x4383),
        text: "REV A".into(),
        position: Point::new(10.0, 5.0),
        layer: "TopOverlay".into(),
        font_size: 1.5,
        rotation: 0.0,
        locked: false,
        face,
        mirrored: None,
        drawn_glyphs: None,
    }
}

fn truetype() -> BoardTextFace {
    BoardTextFace {
        font: Some("Sans Demo".into()),
        bold: true,
        italic: true,
        inverted: true,
        inverted_margin: Some(0.25),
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

/// Every face key is written once, needs 1.27, and reads back the same; a
/// re-save is byte-identical.
#[test]
fn a_strings_face_round_trips_on_1_27() {
    let board = with(string(truetype()));
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_27, "{text}");
    for key in [
        "font = \"Sans Demo\"",
        "bold = true",
        "italic = true",
        "inverted = true",
        "inverted_margin = 0.25",
    ] {
        assert_eq!(text.matches(key).count(), 1, "{key}: {text}");
    }
    let back = load(&text);
    assert_eq!(back.texts[0].face, truetype());
    assert_eq!(save(&back), text, "a re-save is byte-identical");
}

/// Inverted stroke text alone needs the token too.
#[test]
fn inverted_stroke_text_needs_1_27() {
    let face = BoardTextFace {
        inverted: true,
        ..Default::default()
    };
    let text = save(&with(string(face)));
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_27, "{text}");
    assert!(!text.contains("font ="), "{text}");
}

/// A string with no face key writes none and keeps the lower token, and a
/// file written before the keys reads it as stroke text; setting a key and
/// clearing it again gives back the same bytes.
#[test]
fn a_plain_string_keeps_its_bytes_and_token() {
    let mut board = with(string(BoardTextFace::default()));
    let before = save(&board);
    assert_ne!(token_of(&before), SNXPCB_FORMAT_V1_27, "{before}");
    for key in ["font", "bold", "italic", "inverted"] {
        assert!(!before.contains(&format!("{key} =")), "{key}: {before}");
    }
    assert!(load(&before).texts[0].face.is_default());
    board.texts[0].face.font = Some("Sans Demo".into());
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_27);
    board.texts[0].face.font = None;
    assert_eq!(save(&board), before);
}

/// The derived glyphs are never written and leave the bytes unchanged.
#[test]
fn drawn_glyphs_are_never_saved() {
    let mut board = with(string(truetype()));
    let before = save(&board);
    let drawn_for = GlyphSource::of(&board.texts[0]).expect("a family");
    board.texts[0].drawn_glyphs = Some(Arc::new(DrawnGlyphs {
        drawn_for,
        regions: vec![GlyphRegion {
            outline: vec![
                Point::new(0.0, 0.0),
                Point::new(1.0, 0.0),
                Point::new(1.0, 1.0),
            ],
            holes: Vec::new(),
        }],
        width_mm: 1.0,
        drawn_from: None,
        miss: None,
    }));
    assert_eq!(save(&board), before);
    assert!(load(&before).texts[0].drawn_glyphs.is_none());
}

/// A build that reads up to the token before opens a 1.27 board read-only
/// and refuses its save, so the keys are never dropped.
#[test]
fn an_older_build_opens_a_1_27_board_read_only() {
    let text = save(&with(string(truetype())));
    let older = FormatVersion {
        current: SNXPCB_FORMAT_V1_23,
        readable: &SNXPCB_VERSION.readable[..SNXPCB_VERSION.readable.len() - 1],
        ..SNXPCB_VERSION
    };
    let token = token_of(&text);
    assert!(older.read(Some(token)).is_ok());
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(SNXPCB_FORMAT_V1_27).is_err());
    // Later tokens came after it, the board string mirror (#4503) last:
    // this build reads 1.27 as its own.
    assert_eq!(
        SNXPCB_VERSION.current,
        super::SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT
    );
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_V1_27));
}
