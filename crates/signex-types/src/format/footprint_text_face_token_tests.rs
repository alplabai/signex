//! #4383: a footprint's designator or comment takes the same face keys as a
//! board string, in its own property table, written only while set; a key
//! needs its own token, after the string faces' 1.27 (a 1.27 build would
//! drop it). A footprint whose texts set none keeps the lower token, byte
//! for byte; the derived glyphs are never written. Policy:
//! `docs/FORMAT_VERSIONS.md`.

use std::sync::Arc;

use uuid::Uuid;

use super::{SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES, SNXPCB_FORMAT_V1_27};
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{BoardText, Footprint, PcbBoard, Point};
use crate::pcb_text_face::{BoardTextFace, DrawnGlyphs, GlyphRegion, GlyphSource};
use crate::property::PcbProperty;

fn designator(face: BoardTextFace) -> PcbProperty {
    PcbProperty {
        key: "Reference".into(),
        value: "R1".into(),
        font_size: Some(1.2),
        face,
        ..Default::default()
    }
}

fn with(property: PcbProperty) -> PcbBoard {
    let mut board = empty_board();
    board.footprints.push(Footprint {
        uuid: Uuid::from_u128(0x4383),
        reference: "R1".into(),
        value: String::new(),
        footprint_id: String::new(),
        position: Point::new(1.0, 2.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: Vec::new(),
        graphics: Vec::new(),
        properties: vec![property],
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

fn truetype() -> BoardTextFace {
    BoardTextFace {
        font: Some("Sans Demo".into()),
        bold: true,
        italic: false,
        inverted: true,
        inverted_margin: Some(0.3),
    }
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

/// A designator's face keys are written once each, need their own token
/// and read back the same; a re-save is byte-identical.
#[test]
fn a_designators_face_round_trips_on_its_token() {
    let text = save(&with(designator(truetype())));
    assert_eq!(
        token_of(&text),
        SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES,
        "{text}"
    );
    for key in [
        "font = \"Sans Demo\"",
        "bold = true",
        "inverted = true",
        "inverted_margin = 0.3",
    ] {
        assert_eq!(text.matches(key).count(), 1, "{key}: {text}");
    }
    assert!(!text.contains("italic"), "an unset key is not written");
    let back = load(&text);
    assert_eq!(back.footprints[0].properties[0].face, truetype());
    assert_eq!(save(&back), text, "a re-save is byte-identical");
}

/// A designator with no face key writes none and keeps the lower token;
/// setting a key and clearing it again gives back the same bytes.
#[test]
fn a_plain_designator_keeps_its_bytes_and_token() {
    let mut board = with(designator(BoardTextFace::default()));
    let plain = save(&board);
    assert_ne!(
        token_of(&plain),
        SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES,
        "{plain}"
    );
    assert_ne!(token_of(&plain), SNXPCB_FORMAT_V1_27, "{plain}");
    assert!(!plain.contains("font ="), "{plain}");
    board.footprints[0].properties[0].face.inverted = true;
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES);
    board.footprints[0].properties[0].face.inverted = false;
    assert_eq!(save(&board), plain);
}

fn string_with_face() -> BoardText {
    BoardText {
        uuid: Uuid::from_u128(0x4395),
        text: "REV A".into(),
        position: Point::new(10.0, 5.0),
        layer: "TopOverlay".into(),
        font_size: 1.5,
        rotation: 0.0,
        locked: false,
        face: truetype(),
        mirrored: None,
        drawn_glyphs: None,
    }
}

/// A board whose only face keys are a string's (part 1) stays on 1.27,
/// byte for byte: a designator face set and cleared again gives back the
/// same 1.27 bytes, and while it is set the board writes the footprint
/// token.
#[test]
fn string_faces_alone_stay_on_1_27_byte_for_byte() {
    let mut board = with(designator(BoardTextFace::default()));
    board.texts.push(string_with_face());
    let strings_only = save(&board);
    assert_eq!(
        token_of(&strings_only),
        SNXPCB_FORMAT_V1_27,
        "{strings_only}"
    );
    assert_eq!(save(&load(&strings_only)), strings_only, "re-save");
    board.footprints[0].properties[0].face = truetype();
    let with_designator = save(&board);
    assert_eq!(
        token_of(&with_designator),
        SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES,
        "{with_designator}"
    );
    board.footprints[0].properties[0].face = BoardTextFace::default();
    assert_eq!(save(&board), strings_only);
}

/// A build that knows only 1.27, or only up to 1.31, opens a board with a designator face
/// read-only and refuses its save, so the keys are never dropped.
#[test]
fn an_older_build_opens_a_designator_face_read_only() {
    let text = save(&with(designator(truetype())));
    let token = token_of(&text);
    // 1.27 (board string faces) and 1.31 (the build just before this one).
    for older_current in [SNXPCB_FORMAT_V1_27, super::SNXPCB_FORMAT_PAD_CONNECT] {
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
            older
                .refuse_save(SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES)
                .is_err(),
            "{older_current}"
        );
    }
    // The board string mirror (#4503) came after it: this build reads the
    // footprint text faces token as its own.
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES));
    assert_eq!(
        SNXPCB_VERSION.current,
        super::SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT
    );
    assert_eq!(
        SNXPCB_VERSION.readable.last(),
        Some(&super::SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT)
    );
}

/// The derived glyphs are not written and do not make two texts differ.
#[test]
fn a_designators_drawn_glyphs_are_never_saved() {
    let mut board = with(designator(truetype()));
    let before = save(&board);
    let property = &board.footprints[0].properties[0];
    let drawn_for = GlyphSource::of_property(property).expect("a family");
    let plain = property.clone();
    board.footprints[0].properties[0].drawn_glyphs = Some(Arc::new(DrawnGlyphs {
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
    let drawn = &board.footprints[0].properties[0];
    assert!(drawn.glyphs().is_some(), "drawn for what it holds");
    assert_eq!(*drawn, plain, "the glyphs are not compared");
    assert_eq!(save(&board), before);
    let back = load(&before);
    assert!(back.footprints[0].properties[0].drawn_glyphs.is_none());
}

/// Glyphs drawn for another value are not read.
#[test]
fn glyphs_drawn_for_another_value_are_ignored() {
    let mut property = designator(truetype());
    let drawn_for = GlyphSource::of_property(&property).expect("a family");
    property.drawn_glyphs = Some(Arc::new(DrawnGlyphs {
        drawn_for,
        regions: Vec::new(),
        width_mm: 1.0,
        drawn_from: None,
        miss: None,
    }));
    property.value = "R2".into();
    assert!(property.glyphs().is_none());
}
