//! #4585: an inverted text's saved box size rides its face as
//! `inverted_box`, written only while set, and needs `snxpcb/1.35`, which
//! an older build opens read-only. It is the same key on a board string, a
//! footprint's designator or comment and a footprint's free text. A face
//! without it keeps its lower token, byte for byte. Policy:
//! `docs/FORMAT_VERSIONS.md`.

use uuid::Uuid;

use super::{SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT, SNXPCB_FORMAT_INVERTED_BOX, SNXPCB_FORMAT_V1_27};
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{BoardText, Footprint, FpGraphic, PcbBoard, Point};
use crate::pcb_text_face::{BoardTextFace, FreeTextStyle, InvertedBox};
use crate::property::PcbProperty;

/// The box the source saves for a short label: 75 by 50 mil.
const SAVED: InvertedBox = InvertedBox {
    width: 1.905,
    height: 1.27,
};

fn string(face: BoardTextFace) -> BoardText {
    BoardText {
        uuid: Uuid::from_u128(0x4585),
        text: "60".into(),
        position: Point::new(10.0, 5.0),
        layer: "TopOverlay".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face,
        mirrored: None,
        drawn_glyphs: None,
    }
}

fn inverted(inverted_box: Option<InvertedBox>) -> BoardTextFace {
    BoardTextFace {
        inverted: true,
        inverted_box,
        ..BoardTextFace::default()
    }
}

fn with(text: BoardText) -> PcbBoard {
    let mut board = empty_board();
    board.texts.push(text);
    board
}

fn free_text(face: BoardTextFace) -> FpGraphic {
    FpGraphic {
        graphic_type: "text".into(),
        layer: "TopSilkscreen".into(),
        width: 0.0,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: "1".into(),
        font_size: 1.0,
        position: Some(Point::new(0.0, 0.0)),
        rotation: 0.0,
        fill: String::new(),
        text_style: FreeTextStyle {
            face,
            ..FreeTextStyle::default()
        },
    }
}

fn with_footprint(graphics: Vec<FpGraphic>, properties: Vec<PcbProperty>) -> PcbBoard {
    let mut board = empty_board();
    board.footprints.push(Footprint {
        uuid: Uuid::from_u128(0x4585),
        reference: "J1".into(),
        value: String::new(),
        footprint_id: String::new(),
        position: Point::new(1.0, 2.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: Vec::new(),
        graphics,
        properties,
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    });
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

/// A string's saved box is written once, needs 1.35 and reads back the
/// same; a re-save is byte-identical.
#[test]
fn a_strings_saved_box_round_trips_on_its_token() {
    let board = with(string(inverted(Some(SAVED))));
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_INVERTED_BOX, "{text}");
    assert_eq!(text.matches("inverted_box").count(), 1, "{text}");
    assert_eq!(text.matches("width = 1.905").count(), 1, "{text}");
    assert_eq!(text.matches("height = 1.27").count(), 1, "{text}");
    let back = load(&text);
    assert_eq!(back.texts[0].face, inverted(Some(SAVED)));
    assert_eq!(save(&back), text, "a re-save is byte-identical");
}

/// The token is chosen only when a box is set: a designator's or a free
/// text's box needs it as a string's does, and a face without one keeps
/// the token its other keys need.
#[test]
fn the_token_is_chosen_only_when_a_box_is_set() {
    assert_eq!(
        token_of(&save(&with(string(inverted(None))))),
        SNXPCB_FORMAT_V1_27
    );
    let designator = |face| PcbProperty {
        key: "Reference".into(),
        value: "J1".into(),
        face,
        ..Default::default()
    };
    let boxed = with_footprint(Vec::new(), vec![designator(inverted(Some(SAVED)))]);
    let text = save(&boxed);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_INVERTED_BOX, "{text}");
    let back = load(&text);
    assert_eq!(
        back.footprints[0].properties[0].face.inverted_box,
        Some(SAVED)
    );
    assert_eq!(save(&back), text, "a designator re-save is byte-identical");
    // The free text's face goes through serde(flatten): it round trips too.
    let boxed = with_footprint(vec![free_text(inverted(Some(SAVED)))], Vec::new());
    let text = save(&boxed);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_INVERTED_BOX, "{text}");
    let back = load(&text);
    assert_eq!(
        back.footprints[0].graphics[0].text_style.face.inverted_box,
        Some(SAVED)
    );
    assert_eq!(save(&back), text, "a free text re-save is byte-identical");
    let plain = with_footprint(vec![free_text(inverted(None))], Vec::new());
    assert_eq!(token_of(&save(&plain)), SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT);
}

/// A face without a box writes no key; setting one and clearing it gives
/// back the same bytes and the lower token.
#[test]
fn a_face_without_a_box_keeps_its_bytes_and_token() {
    let mut board = with(string(inverted(None)));
    let before = save(&board);
    assert!(!before.contains("inverted_box"), "{before}");
    assert_eq!(save(&load(&before)), before, "a re-save is byte-identical");
    board.texts[0].face.inverted_box = Some(SAVED);
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_INVERTED_BOX);
    board.texts[0].face.inverted_box = None;
    assert_eq!(save(&board), before);
}

/// A build that knows only up to 1.34 (the build just before this one)
/// opens a board with a saved box read-only and refuses its save, so the
/// box is never dropped.
#[test]
fn an_older_build_opens_a_saved_box_read_only() {
    let text = save(&with(string(inverted(Some(SAVED)))));
    let token = token_of(&text);
    let cut = (SNXPCB_VERSION.readable.iter())
        .position(|token| *token == SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT)
        .expect("the older token is read");
    let older = FormatVersion {
        current: SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT,
        readable: &SNXPCB_VERSION.readable[..=cut],
        ..SNXPCB_VERSION
    };
    assert!(older.read(Some(token)).is_ok());
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(SNXPCB_FORMAT_INVERTED_BOX).is_err());
    assert_eq!(SNXPCB_VERSION.current, SNXPCB_FORMAT_INVERTED_BOX);
    assert_eq!(
        SNXPCB_VERSION.readable.last(),
        Some(&SNXPCB_FORMAT_INVERTED_BOX)
    );
}

/// The box is part of the face's equality, so undo, the dirty mark and
/// the pour refill see a change to it alone.
#[test]
fn a_box_change_makes_two_strings_unequal() {
    let saved = string(inverted(Some(SAVED)));
    assert_ne!(saved, string(inverted(None)));
    let wider = InvertedBox {
        width: 2.54,
        ..SAVED
    };
    assert_ne!(saved, string(inverted(Some(wider))));
    assert_eq!(saved, string(inverted(Some(SAVED))));
}

/// A box with a side missing, a side that is not a number, or a key it
/// does not know beside both sides is a load error, never read as no box
/// or with the key dropped.
#[test]
fn a_box_that_is_not_a_size_is_refused_on_load() {
    let text = save(&with(string(inverted(Some(SAVED)))));
    assert!(
        text.contains(".inverted_box]\nwidth = 1.905\nheight = 1.27\n"),
        "{text}"
    );
    for bad in [
        "depth = 1.27",
        "height = \"1.27\"",
        // Width and height kept, a third key beside them: the box is its
        // own sub-table, as a text's position is.
        "height = 1.27\ndepth = 1.0",
    ] {
        let broken = text.replace("height = 1.27", bad);
        assert_ne!(broken, text, "{bad}: the key is not in the file");
        assert!(SnxPcb::parse(&broken).is_err(), "{bad} loaded");
    }
}
